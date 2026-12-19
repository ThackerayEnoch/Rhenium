use std::collections::BTreeMap;

use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::cache::{Block1CacheFamily, CacheClient, RedisKey};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::dto::{AuthPolicy, HomeBanners, SiteBasic, SystemConfigDto, UpdateSystemConfigRequest};
use crate::shared::{record_admin_operation, validation_error, AdminOperationContext};

fn parse_config<T: DeserializeOwned>(value: &Value) -> AppResult<T> {
    T::deserialize(value).map_err(|_| validation_error("配置项结构无效"))
}

fn http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn safe_url_text(url: &str) -> bool {
    !url.contains('\\')
        && !url
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn contains_nul(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains('\0'),
        Value::Array(items) => items.iter().any(contains_nul),
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| key.contains('\0') || contains_nul(value)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

pub fn validate_system_config_value(key: &str, value: &Value) -> AppResult<()> {
    if contains_nul(value) {
        return Err(validation_error("配置值包含无效字符"));
    }
    match key {
        "site.basic" => {
            let basic: SiteBasic = parse_config(value)?;
            if basic.site_name.trim().is_empty()
                || basic.site_name.chars().count() > 64
                || basic
                    .subtitle
                    .is_some_and(|text| text.chars().count() > 128)
                || basic.footer.is_some_and(|text| text.chars().count() > 256)
            {
                return Err(validation_error("站点基本信息长度无效"));
            }
        }
        "auth.policy" => {
            parse_config::<AuthPolicy>(value)?;
        }
        "home.banners" => {
            let banners: HomeBanners = parse_config(value)?;
            if banners.items.len() > 20
                || banners.items.iter().any(|banner| {
                    let image = &banner.image_url;
                    image.is_empty()
                        || image.chars().count() > 255
                        || !safe_url_text(image)
                        || !(image.starts_with("/api/uploads/site/") || http_url(image))
                        || banner.link_url.as_deref().is_some_and(|link| {
                            !link.is_empty()
                                && (!safe_url_text(link)
                                    || !(http_url(link)
                                        || (link.starts_with('/') && !link.starts_with("//"))))
                        })
                })
            {
                return Err(validation_error("首页横幅数量或地址无效"));
            }
        }
        _ if !value.is_object() => return Err(validation_error("配置值必须是 JSON 对象")),
        _ => {}
    }
    Ok(())
}

pub(super) async fn list_public(
    pool: PgPool,
    cache: CacheClient,
) -> AppResult<BTreeMap<String, Value>> {
    cache
        .get_or_load_versioned(
            &pool,
            &[("config_public", 0)],
            Block1CacheFamily::SystemConfigPublic.tag_prefix(),
            600_000,
            (ErrorCode::ConfigNotFound, "公开配置不存在"),
            |conn| {
                Box::pin(async move {
                    let rows: Vec<(String, Value)> = sqlx::query_as(
                        "SELECT key, value FROM system_config WHERE is_public = TRUE",
                    )
                    .fetch_all(conn)
                    .await
                    .map_err(AppError::internal)?;
                    Ok(Some(rows.into_iter().collect()))
                })
            },
        )
        .await
}

pub(super) async fn list_admin(pool: PgPool) -> AppResult<Vec<SystemConfigDto>> {
    sqlx::query_as("SELECT key, value, description, is_public, updated_by, updated_at FROM system_config ORDER BY key ASC")
        .fetch_all(&pool).await.map_err(AppError::internal)
}

pub(super) async fn update(
    pool: PgPool,
    cache: CacheClient,
    actor: AuthSession,
    key: String,
    request: UpdateSystemConfigRequest,
    ip_address: Option<String>,
) -> AppResult<SystemConfigDto> {
    let updated = in_transaction(&pool, move |tx| Box::pin(async move {
        sqlx::query_scalar::<_, String>("SELECT key FROM system_config WHERE key = $1 FOR UPDATE")
            .bind(&key).fetch_optional(&mut **tx).await.map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::ConfigNotFound, "配置项不存在"))?;
        rhenium_auth::authz::tx_check::require(tx, &actor, rhenium_auth::perm::SYSTEM_CONFIG_UPDATE).await?;
        validate_system_config_value(&key, &request.value)?;
        if request.description.as_ref().is_some_and(|text| text.chars().count() > 255 || text.contains('\0')) {
            return Err(validation_error("配置说明长度或格式无效"));
        }
        let updated = sqlx::query_as("UPDATE system_config SET value = $2, description = COALESCE($3, description), is_public = COALESCE($4, is_public), updated_by = $5 WHERE key = $1 RETURNING key, value, description, is_public, updated_by, updated_at")
            .bind(&key).bind(request.value).bind(request.description).bind(request.is_public).bind(actor.user_id)
            .fetch_one(&mut **tx).await.map_err(AppError::internal)?;
        record_admin_operation(
            tx,
            actor.user_id,
            "system_config.update",
            "system_config",
            None,
            AdminOperationContext {
                summary: "更新系统配置",
                detail: Some(&json!({"key": key})),
                ip_address: ip_address.as_deref(),
            },
        )
        .await?;
        bump_cache_epoch(tx, "config_public", 0).await?;
        Ok(updated)
    })).await?;
    cache.invalidate_many(&[RedisKey::SystemConfigPublic]).await;
    Ok(updated)
}
