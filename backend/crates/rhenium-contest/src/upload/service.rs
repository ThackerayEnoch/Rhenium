use axum::extract::Multipart;
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::storage::{resolve_safe_write_path, StoragePaths, UploadCategory};
use sqlx::PgPool;
use tokio::io::AsyncWriteExt;

use super::dto::ContestImageDto;
use crate::shared::{record_admin_operation, validation_error, Audit};

pub(super) async fn upload(
    pool: &PgPool,
    storage: &StoragePaths,
    audit: Audit<'_>,
    multipart: Multipart,
) -> AppResult<ContestImageDto> {
    let image = read_image(storage, multipart).await?;
    let audit_result = async {
        let mut tx = pool.begin().await.map_err(AppError::internal)?;
        rhenium_auth::authz::CompositePolicy::ContestUpload
            .require_in_transaction(&mut tx, audit.actor)
            .await?;
        record_admin_operation(
            &mut tx,
            audit,
            "CREATE",
            "CONTEST_IMAGE",
            None,
            "上传竞赛图片",
            Some(serde_json::json!({"filename": image.filename})),
        )
        .await?;
        tx.commit().await.map_err(AppError::internal)
    }
    .await;
    if let Err(error) = audit_result {
        remove_contest_image(storage, &image.filename).await;
        return Err(error);
    }
    Ok(image)
}

pub(crate) async fn read_image(
    storage: &StoragePaths,
    mut multipart: Multipart,
) -> AppResult<ContestImageDto> {
    let mut image = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| invalid_multipart())?
    {
        if field.name().is_some_and(|name| name.contains('\0')) {
            return Err(invalid_multipart());
        }
        if field.name() != Some("file") {
            continue;
        }
        if image.is_some() {
            return Err(invalid_multipart());
        }
        let filename = field.file_name().ok_or_else(invalid_multipart)?.to_owned();
        let mime = field.content_type().map(str::to_owned);
        let mut bytes = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(|_| invalid_multipart())? {
            if chunk.len() > storage.max_image_bytes().saturating_sub(bytes.len()) {
                return Err(validation_error("图片超过大小限制"));
            }
            bytes.extend_from_slice(&chunk);
        }
        image = Some((filename, mime, bytes));
    }
    let (filename, mime, bytes) = image.ok_or_else(invalid_multipart)?;
    store_contest_image(storage, &filename, mime.as_deref(), &bytes).await
}

fn invalid_multipart() -> AppError {
    AppError::biz(ErrorCode::BadRequest, "上传内容无效")
}

pub async fn store_contest_image(
    storage: &StoragePaths,
    original_filename: &str,
    mime: Option<&str>,
    bytes: &[u8],
) -> AppResult<ContestImageDto> {
    if original_filename.contains('\0') || mime.is_some_and(|mime| mime.contains('\0')) {
        return Err(validation_error("图片元数据包含无效字符"));
    }
    let format = storage.validate_image_upload(original_filename, mime, bytes)?;
    let filename = format!("{}.{}", uuid::Uuid::new_v4(), format.extension());
    let directory = storage.upload_dir(UploadCategory::Contest);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(AppError::internal)?;
    let path = resolve_safe_write_path(&directory, &filename)?;
    let mut file = tokio::fs::File::create_new(&path)
        .await
        .map_err(AppError::internal)?;
    let write = async {
        file.write_all(bytes).await?;
        file.sync_all().await
    }
    .await;
    drop(file);
    if let Err(error) = write {
        remove_contest_image(storage, &filename).await;
        return Err(AppError::internal(error));
    }
    Ok(ContestImageDto {
        url: format!("/api/uploads/contest/{filename}"),
        filename,
        content_type: format.mime_type().to_owned(),
        size_bytes: bytes.len() as u64,
    })
}

pub async fn remove_contest_image(storage: &StoragePaths, filename: &str) {
    let Ok(path) = resolve_safe_write_path(&storage.upload_dir(UploadCategory::Contest), filename)
    else {
        return;
    };
    if let Err(error) = tokio::fs::remove_file(path).await {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(%error, %filename, "Failed to remove contest image");
        }
    }
}
