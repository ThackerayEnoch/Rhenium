use axum::extract::Multipart;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ErrorCode, RequestContext};
use rhenium_infra::{
    db::PgPool,
    storage::{resolve_safe_write_path, StoragePaths, UploadCategory},
};
use tokio::io::AsyncWriteExt;

use super::dto::ProblemImageDto;

pub(super) async fn read_problem_image(
    storage: &StoragePaths,
    mut multipart: Multipart,
) -> AppResult<ProblemImageDto> {
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::biz(ErrorCode::BadRequest, "上传内容无效"))?
    {
        if field.name() != Some("file") {
            continue;
        }
        let filename = field.file_name().unwrap_or_default().to_owned();
        let mime = field.content_type().map(str::to_owned);
        let mut bytes = Vec::new();
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|_| AppError::biz(ErrorCode::BadRequest, "上传内容无效"))?
        {
            if chunk.len() > storage.max_image_bytes().saturating_sub(bytes.len()) {
                return Err(AppError::biz(
                    ErrorCode::ValidationFailed,
                    "图片超过大小限制",
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        return store_problem_image(storage, &filename, mime.as_deref(), &bytes).await;
    }
    Err(AppError::biz(ErrorCode::BadRequest, "缺少 file 字段"))
}

pub async fn store_problem_image(
    storage: &StoragePaths,
    original_filename: &str,
    mime: Option<&str>,
    bytes: &[u8],
) -> AppResult<ProblemImageDto> {
    let format = storage.validate_image_upload(original_filename, mime, bytes)?;
    let filename = format!("{}.{}", uuid::Uuid::new_v4(), format.extension());
    let directory = storage.upload_dir(UploadCategory::Problem);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(AppError::internal)?;
    let path = resolve_safe_write_path(&directory, &filename)?;
    let temp_path = directory.join(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let mut file = tokio::fs::File::create_new(&temp_path)
        .await
        .map_err(AppError::internal)?;
    if let Err(error) = file.write_all(bytes).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(AppError::internal(error));
    }
    if let Err(error) = file.sync_all().await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(AppError::internal(error));
    }
    drop(file);
    if let Err(error) = tokio::fs::rename(&temp_path, &path).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(AppError::internal(error));
    }
    Ok(ProblemImageDto {
        url: format!("/api/uploads/problem/{filename}"),
        filename,
        content_type: format.mime_type().to_owned(),
        size_bytes: bytes.len() as u64,
    })
}

pub async fn remove_problem_image(storage: &StoragePaths, filename: &str) {
    let directory = storage.upload_dir(UploadCategory::Problem);
    if let Ok(path) = rhenium_infra::storage::resolve_existing_file_within(&directory, filename) {
        let _ = tokio::fs::remove_file(path).await;
    }
}

pub(super) async fn audit_upload(
    pool: &PgPool,
    actor: &AuthSession,
    context: &RequestContext,
    filename: &str,
) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    rhenium_auth::authz::CompositePolicy::ProblemUpload
        .require_in_transaction(&mut tx, actor)
        .await?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "UPLOAD",
        "problem_image",
        None,
        "上传题目图片",
        Some(&serde_json::json!({"filename":filename})),
        context,
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)
}
