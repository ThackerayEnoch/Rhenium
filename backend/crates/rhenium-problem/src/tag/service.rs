use rhenium_auth::AuthSession;
use rhenium_core::RequestContext;
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::db::{is_unique_violation, PgPool};

use super::dto::{AdminTagDto, TagDto, TagWrite};

pub fn validate_tag(input: &TagWrite) -> AppResult<(String, Option<String>, Option<String>)> {
    let name = input.name.trim();
    let color = input
        .color
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let description = input.description.as_deref().map(str::trim);
    if name.is_empty()
        || name.chars().count() > 32
        || name.contains('\0')
        || color.is_some_and(|value| {
            value.len() != 7
                || !value.starts_with('#')
                || !value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
        })
        || description.is_some_and(|value| value.chars().count() > 128 || value.contains('\0'))
    {
        return Err(crate::shared::validation_error("invalid tag fields"));
    }
    Ok((
        name.to_owned(),
        color.map(str::to_owned),
        description
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
    ))
}

pub(super) async fn list(
    pool: &PgPool,
    keyword: Option<&str>,
    enabled_only: bool,
) -> AppResult<Vec<TagDto>> {
    let keyword = crate::shared::keyword_pattern(keyword)?;
    sqlx::query_as::<_, TagDto>("SELECT id, name, color, description FROM tag WHERE ($1::boolean = FALSE OR is_enabled = TRUE) AND ($2::text IS NULL OR name ILIKE $2 ESCAPE E'\\\\') ORDER BY name ASC, id ASC")
        .bind(enabled_only).bind(keyword).fetch_all(pool).await.map_err(AppError::internal)
}

pub(super) async fn list_admin(
    pool: &PgPool,
    keyword: Option<&str>,
) -> AppResult<Vec<AdminTagDto>> {
    let keyword = crate::shared::keyword_pattern(keyword)?;
    sqlx::query_as::<_, AdminTagDto>(
        "SELECT id, name, color, description, is_enabled FROM tag WHERE ($1::text IS NULL OR name ILIKE $1 ESCAPE E'\\\\') ORDER BY name ASC, id ASC",
    )
    .bind(keyword)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)
}

fn duplicate(error: sqlx::Error) -> AppError {
    if is_unique_violation(&error, Some("uk_tag_name")) {
        AppError::biz(ErrorCode::TagAlreadyExists, "标签名称已存在")
    } else {
        AppError::internal(error)
    }
}

pub(super) async fn create(
    pool: &PgPool,
    actor: &AuthSession,
    context: &RequestContext,
    request: TagWrite,
) -> AppResult<AdminTagDto> {
    let (name, color, description) = validate_tag(&request)?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    rhenium_auth::authz::tx_check::require(&mut tx, actor, rhenium_auth::perm::TAG_MANAGE).await?;
    let row = sqlx::query_as::<_, AdminTagDto>("INSERT INTO tag (name,color,description,is_enabled) VALUES ($1,$2,$3,$4) RETURNING id,name,color,description,is_enabled")
        .bind(name).bind(color).bind(description).bind(request.is_enabled).fetch_one(&mut *tx).await.map_err(duplicate)?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "CREATE",
        "tag",
        Some(row.id),
        "创建标签",
        None,
        context,
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(row)
}

pub(super) async fn update(
    pool: &PgPool,
    actor: &AuthSession,
    context: &RequestContext,
    id: i64,
    request: TagWrite,
) -> AppResult<AdminTagDto> {
    let (name, color, description) = validate_tag(&request)?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query_scalar::<_, i64>("SELECT id FROM tag WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    rhenium_auth::authz::tx_check::require(&mut tx, actor, rhenium_auth::perm::TAG_MANAGE).await?;
    let row = sqlx::query_as::<_, AdminTagDto>("UPDATE tag SET name=$1,color=$2,description=$3,is_enabled=$4 WHERE id=$5 RETURNING id,name,color,description,is_enabled")
        .bind(name).bind(color).bind(description).bind(request.is_enabled).bind(id).fetch_optional(&mut *tx).await.map_err(duplicate)?
        .ok_or_else(|| AppError::biz(ErrorCode::TagNotFound, "标签不存在"))?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "UPDATE",
        "tag",
        Some(id),
        "更新标签",
        None,
        context,
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(row)
}

pub(super) async fn remove(
    pool: &PgPool,
    actor: &AuthSession,
    context: &RequestContext,
    id: i64,
) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM tag WHERE id=$1 FOR UPDATE)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(AppError::internal)?;
    if !exists {
        return Err(AppError::biz(ErrorCode::TagNotFound, "标签不存在"));
    }
    rhenium_auth::authz::tx_check::require(&mut tx, actor, rhenium_auth::perm::TAG_MANAGE).await?;
    sqlx::query("DELETE FROM problem_tag WHERE tag_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    sqlx::query("DELETE FROM issue_tag WHERE tag_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    sqlx::query("DELETE FROM tag WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "DELETE",
        "tag",
        Some(id),
        "删除标签",
        None,
        context,
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)
}
