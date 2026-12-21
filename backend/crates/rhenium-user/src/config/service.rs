use std::collections::{BTreeMap, BTreeSet};

use rhenium_auth::{authz::tx_check, perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::cache::{Block1CacheFamily, CacheClient, RedisKey};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};
use serde_json::{json, Value};

use super::dto::{
    ConfigUpdateResult, ConfigWriteReceipt, SystemConfigDto, UpdateSystemConfigRequest,
};
use super::validation::{is_managed, validate_revision, validate_system_config_value};
use super::{FEATURES, REGISTRATION};
use crate::shared::{record_admin_operation, validation_error, AdminOperationContext};

pub(super) async fn list_public(
    pool: PgPool,
    cache: CacheClient,
) -> AppResult<BTreeMap<String, Value>> {
    let mut values: BTreeMap<String, Value> = cache
        .get_or_load_versioned(
            &pool,
            &[("config_public", 0)],
            Block1CacheFamily::SystemConfigPublic.tag_prefix(),
            600_000,
            (ErrorCode::ConfigNotFound, "公开配置不存在"),
            |conn| {
                Box::pin(async move {
                    let rows: Vec<(String, Value)> = sqlx::query_as(
                        "SELECT key, value FROM system_config WHERE is_public = TRUE AND key <> $1",
                    )
                    .bind(FEATURES)
                    .fetch_all(conn)
                    .await
                    .map_err(AppError::internal)?;
                    Ok(Some(rows.into_iter().collect()))
                })
            },
        )
        .await?;
    // An installation may still have a cache entry from before the key was reserved.
    values.remove(FEATURES);
    Ok(values)
}

pub(super) async fn list_admin(pool: PgPool) -> AppResult<Vec<SystemConfigDto>> {
    sqlx::query_as(
        "SELECT key, value, description, is_public, updated_by, updated_at, revision::text AS revision
         FROM system_config ORDER BY key ASC",
    )
    .fetch_all(&pool)
    .await
    .map_err(AppError::internal)
}

pub(super) async fn update(
    pool: PgPool,
    cache: CacheClient,
    actor: AuthSession,
    key: String,
    request: UpdateSystemConfigRequest,
    ip_address: Option<String>,
) -> AppResult<ConfigUpdateResult> {
    let updated = in_transaction(&pool, move |tx| {
        Box::pin(async move {
            let current: SystemConfigDto = sqlx::query_as(
                "SELECT key, value, description, is_public, updated_by, updated_at,
                        revision::text AS revision
                 FROM system_config WHERE key = $1 FOR UPDATE",
            )
            .bind(&key)
            .fetch_optional(&mut **tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::ConfigNotFound, "配置项不存在"))?;
            let actor = tx_check::actor(tx, &actor).await?;
            PolicyGuard::require_permission(&actor, perm::SYSTEM_CONFIG_UPDATE)?;

            let managed = is_managed(&key);
            validate_revision(
                request.expected_revision.as_ref(),
                &current.revision,
                managed,
            )?;
            validate_system_config_value(&key, &request.value)?;
            if key == FEATURES && request.is_public == Some(true) {
                return Err(validation_error("功能开关配置不能公开"));
            }
            if request
                .description
                .as_ref()
                .is_some_and(|text| text.chars().count() > 255 || text.contains('\0'))
            {
                return Err(validation_error("配置说明长度或格式无效"));
            }

            let updated = sqlx::query_as(
                "UPDATE system_config
                 SET value = $2, description = COALESCE($3, description),
                     is_public = COALESCE($4, is_public), updated_by = $5, revision = revision + 1
                 WHERE key = $1
                 RETURNING key, value, description, is_public, updated_by, updated_at,
                           revision::text AS revision",
            )
            .bind(&key)
            .bind(request.value)
            .bind(request.description)
            .bind(request.is_public)
            .bind(actor.user_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(AppError::internal)?;

            let detail = audit_detail(&current, &updated);
            record_admin_operation(
                tx,
                actor.user_id,
                "system_config.update",
                "system_config",
                None,
                AdminOperationContext {
                    summary: "更新系统配置",
                    detail: Some(&detail),
                    ip_address: ip_address.as_deref(),
                },
            )
            .await?;
            bump_cache_epoch(tx, "config_public", 0).await?;

            Ok(
                if managed && !PolicyGuard::has_permission(&actor, perm::SYSTEM_CONFIG_VIEW) {
                    ConfigUpdateResult::WriteOnly(ConfigWriteReceipt { key })
                } else {
                    ConfigUpdateResult::Readable(updated)
                },
            )
        })
    })
    .await?;
    cache.invalidate_many(&[RedisKey::SystemConfigPublic]).await;
    Ok(updated)
}

fn audit_detail(before: &SystemConfigDto, after: &SystemConfigDto) -> Value {
    if !is_managed(&after.key) {
        return json!({"key": after.key});
    }
    let fields: BTreeSet<_> = before
        .value
        .as_object()
        .into_iter()
        .chain(after.value.as_object())
        .flat_map(|object| object.keys())
        .filter(|field| before.value.get(*field) != after.value.get(*field))
        .collect();
    let mut metadata_fields = Vec::new();
    if before.description != after.description {
        metadata_fields.push("description");
    }
    if before.is_public != after.is_public {
        metadata_fields.push("is_public");
    }
    let mut switches = BTreeMap::new();
    if matches!(after.key.as_str(), REGISTRATION | FEATURES) {
        for field in &fields {
            if let Some(next) = after.value.get(*field).and_then(Value::as_bool) {
                switches.insert(
                    *field,
                    json!({
                        "from": before.value.get(*field).and_then(Value::as_bool),
                        "to": next,
                    }),
                );
            }
        }
    }
    json!({
        "key": after.key,
        "previous_revision": before.revision,
        "revision": after.revision,
        "value_fields": fields,
        "metadata_fields": metadata_fields,
        "switch_changes": switches,
    })
}
