use super::dto::UploadMediaDto;
use crate::config::{is_profile_policy_exempt, require_feature, Feature};
use crate::shared::{validation_error, AdminOperationContext};
use axum::extract::{FromRef, FromRequest, Multipart, Request};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use rhenium_auth::{authz::tx_check, AuthSession};
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};
use rhenium_infra::storage::{
    resolve_existing_file_within, resolve_safe_write_path, ImageFormat, StoragePaths,
    UploadCategory,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

pub fn extract_local_avatar_filename(url: &str) -> Option<&str> {
    let filename = url.strip_prefix("/api/uploads/avatar/")?;
    rhenium_infra::storage::validate_safe_filename(filename).ok()?;
    ImageFormat::from_extension(filename.rsplit_once('.')?.1).map(|_| filename)
}

async fn remove_upload(
    storage: StoragePaths,
    category: UploadCategory,
    filename: &str,
) -> AppResult<()> {
    let directory = storage.upload_dir(category);
    let name = filename.to_owned();
    let path = tokio::task::spawn_blocking(move || resolve_existing_file_within(&directory, &name))
        .await
        .map_err(AppError::internal)??;
    tokio::fs::remove_file(path)
        .await
        .map_err(AppError::internal)
}
async fn write_upload(
    storage: StoragePaths,
    category: UploadCategory,
    original: &str,
    mime: Option<&str>,
    bytes: Vec<u8>,
) -> AppResult<UploadMediaDto> {
    let format = storage.validate_image_upload(original, mime, &bytes)?;
    let filename = format!("{}.{}", Uuid::new_v4(), format.extension());
    let directory = storage.upload_dir(category);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(AppError::internal)?;
    let name = filename.clone();
    let path = tokio::task::spawn_blocking(move || resolve_safe_write_path(&directory, &name))
        .await
        .map_err(AppError::internal)??;
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .await
        .map_err(AppError::internal)?;
    let written = async {
        file.write_all(&bytes).await?;
        file.flush().await
    }
    .await;
    if let Err(error) = written {
        drop(file);
        let _ = tokio::fs::remove_file(path).await;
        return Err(AppError::internal(error));
    }
    Ok(UploadMediaDto {
        url: format!("/api/uploads/{}/{}", category.as_dir_name(), filename),
        filename,
        content_type: format.mime_type().to_owned(),
        size_bytes: bytes.len(),
    })
}
pub(super) async fn read_upload(
    storage: StoragePaths,
    category: &str,
    filename: &str,
) -> AppResult<(Vec<u8>, ImageFormat)> {
    let extension = filename
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .unwrap_or_default();
    let format = ImageFormat::from_extension(extension)
        .ok_or_else(|| AppError::biz(ErrorCode::FilePathInvalid, "图片格式无效"))?;
    let category = UploadCategory::parse(category)?;
    let directory = storage.upload_dir(category);
    let name = filename.to_owned();
    let path = tokio::task::spawn_blocking(move || {
        rhenium_infra::storage::validate_safe_filename(&name)?;
        match std::fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(AppError::biz(ErrorCode::FileNotFound, "文件不存在"));
            }
            Err(error) => return Err(AppError::internal(error)),
            Ok(metadata) if !metadata.is_dir() => {
                return Err(AppError::biz(ErrorCode::FilePathInvalid, "上传目录无效"));
            }
            Ok(_) => {}
        }
        resolve_existing_file_within(&directory, &name)
    })
    .await
    .map_err(AppError::internal)??;
    let bytes = tokio::fs::read(path).await.map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::biz(ErrorCode::FileNotFound, "文件不存在")
        } else {
            AppError::internal(error)
        }
    })?;
    if rhenium_infra::storage::detect_image_format(&bytes) != Some(format) {
        return Err(validation_error("图片内容无效"));
    }
    Ok((bytes, format))
}

pub struct ImageUpload {
    storage: StoragePaths,
    filename: String,
    mime: Option<String>,
    bytes: Vec<u8>,
}

impl<S> FromRequest<S> for ImageUpload
where
    S: Send + Sync,
    StoragePaths: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let storage = StoragePaths::from_ref(state);
        let mut multipart = Multipart::from_request(request, state)
            .await
            .map_err(|error| multipart_error(error.status()))?;
        let mut file = None;
        while let Some(mut field) = multipart
            .next_field()
            .await
            .map_err(|error| multipart_error(error.status()))?
        {
            if field.name() != Some("file") {
                return Err(
                    AppError::biz(ErrorCode::BadRequest, "上传字段必须为 file").into_response()
                );
            }
            let Some(filename) = field.file_name().map(str::to_owned) else {
                return Err(AppError::biz(ErrorCode::BadRequest, "上传文件名无效").into_response());
            };
            if file.is_some() {
                return Err(validation_error("一次请求只能上传一个文件").into_response());
            }
            let mime = field.content_type().map(str::to_owned);
            let mut bytes = Vec::new();
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|error| multipart_error(error.status()))?
            {
                if bytes.len().saturating_add(chunk.len()) > storage.max_image_bytes() {
                    return Err(validation_error("图片超过存储大小限制").into_response());
                }
                bytes.extend_from_slice(&chunk);
            }
            file = Some((filename, mime, bytes));
        }
        let (filename, mime, bytes) =
            file.ok_or_else(|| validation_error("缺少上传文件").into_response())?;
        Ok(Self {
            storage,
            filename,
            mime,
            bytes,
        })
    }
}

impl ImageUpload {
    pub(super) async fn store(self, category: UploadCategory) -> AppResult<UploadMediaDto> {
        write_upload(
            self.storage,
            category,
            &self.filename,
            self.mime.as_deref(),
            self.bytes,
        )
        .await
    }
}

fn multipart_error(status: StatusCode) -> Response {
    let message = if status == StatusCode::PAYLOAD_TOO_LARGE {
        "请求体超过大小限制"
    } else {
        "多部分请求格式无效"
    };
    let mut response = AppError::biz(ErrorCode::BadRequest, message).into_response();
    if status == StatusCode::PAYLOAD_TOO_LARGE {
        *response.status_mut() = status;
    }
    response
}

pub(super) async fn upload_site(
    pool: PgPool,
    actor: AuthSession,
    upload: ImageUpload,
    ip_address: Option<String>,
) -> AppResult<UploadMediaDto> {
    let storage = upload.storage.clone();
    let result = upload.store(UploadCategory::Site).await?;
    let filename = result.filename.clone();
    let audit = in_transaction(&pool, move |transaction| {
        Box::pin(async move {
            rhenium_auth::authz::CompositePolicy::SiteUpload
                .require_in_transaction(transaction, &actor)
                .await?;
            crate::shared::record_admin_operation(
                transaction,
                actor.user_id,
                "upload.site",
                "upload",
                None,
                AdminOperationContext {
                    summary: "上传站点图片",
                    detail: Some(&serde_json::json!({"filename": filename})),
                    ip_address: ip_address.as_deref(),
                },
            )
            .await
        })
    })
    .await;
    if let Err(error) = audit {
        let _ = remove_upload(storage, UploadCategory::Site, &result.filename).await;
        return Err(error);
    }
    Ok(result)
}

pub(super) async fn upload_avatar(
    pool: PgPool,
    cache: CacheClient,
    actor: AuthSession,
    upload: ImageUpload,
) -> AppResult<UploadMediaDto> {
    {
        let mut connection = pool.acquire().await.map_err(AppError::internal)?;
        let committed = tx_check::actor(&mut connection, &actor).await?;
        if !is_profile_policy_exempt(&committed.roles) {
            require_feature(&mut *connection, Feature::AvatarUpload).await?;
        }
    }
    let storage = upload.storage.clone();
    let result = upload.store(UploadCategory::Avatar).await?;
    let url = result.url.clone();
    let user_id = actor.user_id;
    let prior = in_transaction(&pool, move |transaction| {
        Box::pin(async move {
            let prior: Option<Option<String>> =
                sqlx::query_scalar("SELECT avatar_url FROM user_account WHERE id = $1 FOR UPDATE")
                    .bind(user_id)
                    .fetch_optional(&mut **transaction)
                    .await
                    .map_err(AppError::internal)?;
            let prior =
                prior.ok_or_else(|| AppError::biz(ErrorCode::UserNotFound, "用户不存在"))?;
            let fresh = tx_check::actor(transaction, &actor).await?;
            if !is_profile_policy_exempt(&fresh.roles) {
                require_feature(&mut **transaction, Feature::AvatarUpload).await?;
            }
            sqlx::query("UPDATE user_account SET avatar_url = $2 WHERE id = $1")
                .bind(user_id)
                .bind(url)
                .execute(&mut **transaction)
                .await
                .map_err(AppError::internal)?;
            bump_cache_epoch(transaction, "user_profile", user_id.get()).await?;
            Ok(prior)
        })
    })
    .await;
    let prior = match prior {
        Ok(prior) => prior,
        Err(error) => {
            let _ = remove_upload(storage.clone(), UploadCategory::Avatar, &result.filename).await;
            return Err(error);
        }
    };
    cache
        .invalidate_many(&[rhenium_infra::cache::RedisKey::UserProfile(user_id)])
        .await;
    if let Some(filename) = prior.as_deref().and_then(extract_local_avatar_filename) {
        let _ = remove_upload(storage, UploadCategory::Avatar, filename).await;
    }
    Ok(result)
}

#[cfg(test)]
mod upload_unit_tests {
    use super::write_upload;
    use rhenium_infra::storage::{StoragePaths, UploadCategory};
    #[tokio::test]
    async fn shared_storage_writes_all_media_categories_and_rejects_bad_images() {
        let root = std::env::temp_dir().join(format!("rhenium-group-b-{}", uuid::Uuid::new_v4()));
        let storage = StoragePaths::with_max_image_bytes(root.clone(), 8)
            .expect("temp storage root is valid");
        let png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        for category in [
            UploadCategory::Avatar,
            UploadCategory::Issue,
            UploadCategory::Site,
        ] {
            let upload = write_upload(
                storage.clone(),
                category,
                "image.png",
                Some("image/png"),
                png.clone(),
            )
            .await
            .expect("valid PNG should be stored");
            assert!(storage
                .upload_dir(category)
                .join(&upload.filename)
                .is_file());
            assert_eq!(
                upload.url,
                format!(
                    "/api/uploads/{}/{}",
                    category.as_dir_name(),
                    upload.filename
                )
            );
        }
        assert!(write_upload(
            storage.clone(),
            UploadCategory::Issue,
            "bad.png",
            Some("image/png"),
            b"not png".to_vec()
        )
        .await
        .is_err());
        assert!(write_upload(
            storage.clone(),
            UploadCategory::Issue,
            "large.png",
            Some("image/png"),
            vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0]
        )
        .await
        .is_err());
        tokio::fs::remove_dir_all(root)
            .await
            .expect("temp directory should be removed");
    }

    #[test]
    fn old_avatar_parser_accepts_only_safe_local_image_names() {
        use super::extract_local_avatar_filename as extract;
        assert_eq!(
            extract("/api/uploads/avatar/abc-123.png"),
            Some("abc-123.png")
        );
        for value in [
            "https://example.org/avatar.png",
            "/api/uploads/avatar/../secret.png",
            "/api/uploads/avatar/a/b.png",
            "/api/uploads/avatar/unsafe.svg",
        ] {
            assert_eq!(extract(value), None);
        }
    }
}
