use super::{can_manage_role_set, dto};
use crate::audit::{record_operation_log, OperationLog};
use crate::profile::user_profile_epoch_key;
use crate::shared::RoleBadgeDto;
use rhenium_auth::{authz::tx_check, perm, role, AuthSession, PolicyGuard, SessionStore};
use rhenium_core::{AppError, AppResult, ErrorCode, PageData, PageQuery, RequestContext, UserId};
use rhenium_infra::cache::{Block1CacheFamily, CacheClient, RedisKey};
use rhenium_infra::db::{
    bump_cache_epoch, bump_cache_epochs_batch, confirm_session_revocations_batch,
    enqueue_session_revocations, in_transaction, load_cache_epochs, PgPool,
};
use std::collections::HashSet;

#[derive(sqlx::FromRow)]
struct RoleRow {
    id: i64,
    code: String,
    name: String,
    description: Option<String>,
    is_enabled: bool,
}

fn role_dto(row: RoleRow) -> dto::RoleDto {
    dto::RoleDto {
        id: row.id,
        code: row.code,
        name: row.name,
        description: row.description,
        is_enabled: row.is_enabled,
    }
}

async fn ensure_role(pool: &PgPool, id: i64) -> AppResult<()> {
    let found: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM role WHERE id=$1)")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(AppError::internal)?;
    if found {
        Ok(())
    } else {
        Err(AppError::biz(ErrorCode::RoleNotFound, "角色不存在"))
    }
}

pub(super) async fn list_roles(pool: PgPool, actor: AuthSession) -> AppResult<Vec<dto::RoleDto>> {
    let elevated_view = PolicyGuard::has_permission(&actor, perm::ROLE_VIEW_ALL);
    let rows: Vec<RoleRow> = sqlx::query_as("SELECT id,code,name,description,is_enabled FROM role WHERE ($1 OR code NOT IN ($2,$3)) ORDER BY id")
        .bind(elevated_view)
        .bind(role::SYSADMIN)
        .bind(role::ADMIN)
        .fetch_all(&pool).await.map_err(AppError::internal)?;
    Ok(rows.into_iter().map(role_dto).collect())
}

pub(super) async fn get_role_permissions(
    pool: PgPool,
    id: i64,
) -> AppResult<Vec<dto::PermissionDto>> {
    ensure_role(&pool, id).await?;
    let rows: Vec<dto::PermissionDto> = sqlx::query_as("SELECT p.id,p.name,p.code,p.description,p.is_enabled FROM permission p JOIN role_permission rp ON rp.permission_id=p.id WHERE rp.role_id=$1 ORDER BY p.id")
        .bind(id).fetch_all(&pool).await.map_err(AppError::internal)?;
    Ok(rows)
}

pub(super) async fn update_role_permissions(
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    actor: AuthSession,
    context: RequestContext,
    id: i64,
    request: dto::UpdateRolePermissionsRequest,
) -> AppResult<Vec<dto::PermissionDto>> {
    let client_ip = context.client_ip;
    let permission_ids: Vec<i64> = request
        .permission_ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let ip = client_ip.map(|value| value.to_string());
    let epochs = in_transaction(&pool, move |tx| Box::pin(async move {
        crate::shared::lock_sysadmin_role(tx).await?;
        let code: Option<String> = sqlx::query_scalar("SELECT code FROM role WHERE id=$1 FOR UPDATE").bind(id).fetch_optional(&mut **tx).await.map_err(AppError::internal)?;
        let code = code.ok_or_else(|| AppError::biz(ErrorCode::RoleNotFound, "角色不存在"))?;
        if code == role::SYSADMIN { return Err(AppError::biz(ErrorCode::PermForbidden, "不可修改 sysadmin 权限")); }
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM permission WHERE id=ANY($1) AND is_enabled=TRUE").bind(&permission_ids).fetch_one(&mut **tx).await.map_err(AppError::internal)?;
        if count != permission_ids.len() as i64 { return Err(AppError::biz(ErrorCode::BadRequest, "权限不存在或已禁用")); }
        let users: Vec<UserId> = sqlx::query_scalar("SELECT id FROM user_account WHERE id IN (SELECT user_id FROM user_role WHERE role_id=$1) ORDER BY id FOR UPDATE").bind(id).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        tx_check::require(tx, &actor, perm::ROLE_UPDATE).await?;
        sqlx::query("DELETE FROM role_permission WHERE role_id=$1").bind(id).execute(&mut **tx).await.map_err(AppError::internal)?;
        sqlx::query("INSERT INTO role_permission(role_id,permission_id) SELECT $1, unnest($2::bigint[])").bind(id).bind(&permission_ids).execute(&mut **tx).await.map_err(AppError::internal)?;
        record_operation_log(tx, OperationLog { user_id: actor.user_id, op_type:"UPDATE", target_type:Some("role_permission"), target_id:Some(id), summary:Some("更新角色权限"), detail:None, ip_address:ip.as_deref(), is_success:true }).await?;
        let ids: Vec<i64> = users.iter().map(|user_id| user_id.get()).collect();
        let epochs = bump_cache_epochs_batch(tx, "user_session", &ids).await?;
        bump_cache_epochs_batch(tx, "user_profile", &ids).await?;
        bump_cache_epoch(tx, "rbac_global", 0).await?;
        enqueue_session_revocations(tx, &epochs).await?;
        epochs.into_iter().map(|(id, epoch)| Ok((UserId::try_from(id).map_err(AppError::internal)?, epoch))).collect::<AppResult<Vec<_>>>()
    })).await?;
    let keys = epochs
        .iter()
        .map(|&(id, _)| RedisKey::UserProfile(id))
        .collect::<Vec<_>>();
    cache.invalidate_many(&keys).await;
    let mut completed = Vec::with_capacity(epochs.len());
    for (id, epoch) in epochs {
        match sessions.revoke_session_cache_at_epoch(id, epoch).await {
            Ok(()) => completed.push((id.get(), epoch)),
            Err(error) => {
                tracing::warn!(%id, %error, "Session revocation deferred to the outbox sweep")
            }
        }
    }
    if let Err(error) = confirm_session_revocations_batch(&pool, &completed).await {
        tracing::warn!(%error, "Session revocation confirmation deferred to the outbox sweep");
    }
    let permissions: Vec<dto::PermissionDto> = sqlx::query_as("SELECT p.id,p.name,p.code,p.description,p.is_enabled FROM permission p JOIN role_permission rp ON rp.permission_id=p.id WHERE rp.role_id=$1 ORDER BY p.id").bind(id).fetch_all(&pool).await.map_err(AppError::internal)?;
    Ok(permissions)
}

pub(super) async fn list_role_users(
    pool: PgPool,
    id: i64,
    query: PageQuery,
) -> AppResult<PageData<dto::RoleMemberDto>> {
    ensure_role(&pool, id).await?;
    let page = query.validate()?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_role WHERE role_id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .map_err(AppError::internal)?;
    let rows=sqlx::query_as::<_,dto::RoleMemberDto>("SELECT ua.id,ua.username,ua.nickname,ua.email,ua.is_disabled,ua.created_at FROM user_account ua JOIN user_role ur ON ur.user_id=ua.id WHERE ur.role_id=$1 ORDER BY ua.id DESC LIMIT $2 OFFSET $3").bind(id).bind(i64::from(page.page_size)).bind(page.offset).fetch_all(&pool).await.map_err(AppError::internal)?;
    Ok(PageData::new(rows, total, page.page, page.page_size))
}

pub(super) async fn update_user_roles(
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    actor: AuthSession,
    context: RequestContext,
    id: UserId,
    request: dto::UpdateUserRolesRequest,
) -> AppResult<Vec<RoleBadgeDto>> {
    let client_ip = context.client_ip;
    let role_ids: Vec<i64> = request
        .role_ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let ip = client_ip.map(|value| value.to_string());
    let (new_epoch, old_tags, contests) = in_transaction(&pool,move|tx|Box::pin(async move{
        crate::shared::lock_sysadmin_role(tx).await?;
        let locked_roles: Vec<(String, bool)> = sqlx::query_as(
            "SELECT code,is_enabled FROM role WHERE id=ANY($1) ORDER BY id FOR UPDATE",
        )
        .bind(&role_ids)
        .fetch_all(&mut **tx)
        .await
        .map_err(AppError::internal)?;
        let exists:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_account WHERE id=$1 FOR UPDATE)").bind(id).fetch_one(&mut **tx).await.map_err(AppError::internal)?;
        if !exists{return Err(AppError::biz(ErrorCode::UserNotFound,"用户不存在"));}
        let actor = tx_check::actor(tx, &actor).await?;
        PolicyGuard::require_permission(&actor, perm::ROLE_ASSIGN)?;
        let actor_is_admin = actor.roles.iter().any(|code| code == role::ADMIN);
        if actor.user_id == id
            && !PolicyGuard::is_sysadmin(&actor)
            && !actor_is_admin
            && actor.roles.iter().any(|code| code == role::TEACHER)
        {
            return Err(AppError::biz(ErrorCode::PermForbidden, "不能修改自己的角色"));
        }
        if locked_roles.len() != role_ids.len() {
            return Err(AppError::biz(ErrorCode::BadRequest, "角色不存在或已禁用"));
        }
        let current: Vec<String> = sqlx::query_scalar(
            "SELECT COALESCE(r.code, '') FROM user_role ur LEFT JOIN role r ON ur.role_id=r.id WHERE ur.user_id=$1",
        )
        .bind(id).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        let has_disabled_role = locked_roles.iter().any(|(_, enabled)| !enabled);
        let roles: Vec<String> = locked_roles.into_iter().map(|(code, _)| code).collect();
        if !can_manage_role_set(&actor, id, &current, &roles) {
            let message = if actor_is_admin { "无权调整管理员角色" } else { "无权分配或调整这些角色" };
            return Err(AppError::biz(ErrorCode::PermForbidden, message));
        }
        if role_ids.is_empty() {
            return Err(AppError::biz(ErrorCode::BadRequest, "至少需要一个角色"));
        }
        if has_disabled_role {
            return Err(AppError::biz(ErrorCode::BadRequest, "角色不存在或已禁用"));
        }
        if current.iter().any(|role_code|role_code==role::SYSADMIN) && !roles.iter().any(|role_code|role_code==role::SYSADMIN) {
            let active_sysadmins = crate::shared::active_sysadmins(tx).await?;
            crate::shared::require_another_active_sysadmin(&active_sysadmins, id)?;
        }
        sqlx::query("DELETE FROM user_role WHERE user_id=$1").bind(id).execute(&mut **tx).await.map_err(AppError::internal)?;
        sqlx::query("INSERT INTO user_role(user_id,role_id) SELECT $1,unnest($2::bigint[])").bind(id).bind(&role_ids).execute(&mut **tx).await.map_err(AppError::internal)?;
        record_operation_log(tx,OperationLog{user_id:actor.user_id,op_type:"UPDATE",target_type:Some("user_role"),target_id:Some(id.get()),summary:Some("更新用户角色"),detail:None,ip_address:ip.as_deref(),is_success:true}).await?;
        let epoch = bump_cache_epoch(tx, "user_session", id.get()).await?;
        bump_cache_epoch(tx, "user_authz", id.get()).await?;
        let profile = bump_cache_epoch(tx, "user_profile", id.get()).await? - 1;
        let user_create = load_cache_epochs(&mut **tx, &[("user_create", 0)]).await?[0];
        let mut old_tags = vec![user_profile_epoch_key(id, user_create, profile)];
        enqueue_session_revocations(tx, &[(id.get(), epoch)]).await?;
        let mut contests = Vec::new();
        if current.iter().any(|code| code == role::SYSADMIN)
            != roles.iter().any(|code| code == role::SYSADMIN)
        {
            let sysadmins = bump_cache_epoch(tx, "sysadmin_members", 0).await? - 1;
            let ranks: Vec<(rhenium_core::ContestId, i64)> = sqlx::query_as(
                "SELECT c.id, COALESCE(e.version, 0) FROM contest AS c
                 LEFT JOIN cache_epoch AS e ON e.scope = 'contest_rank' AND e.entity_id = c.id",
            )
            .fetch_all(&mut **tx)
            .await
            .map_err(AppError::internal)?;
            for (cid, rank) in ranks {
                contests.push(cid);
                old_tags.push(format!("{}_{}_e{rank}_{sysadmins}", Block1CacheFamily::ContestRank.tag_prefix(), cid.get()));
            }
        }
        Ok((epoch, old_tags, contests))
    })).await?;
    let mut keys = vec![RedisKey::UserProfile(id)];
    keys.extend(old_tags.iter().map(|tag| RedisKey::CacheV2Data(tag)));
    keys.extend(contests.into_iter().map(RedisKey::ContestRank));
    cache.invalidate_many(&keys).await;
    sessions
        .try_complete_session_revocation(id, new_epoch)
        .await;
    let badges = crate::auth::load_role_badges(&pool, &[id])
        .await?
        .into_iter()
        .map(|(_, badge)| badge)
        .collect();
    Ok(badges)
}

pub(super) async fn list_permissions(pool: PgPool) -> AppResult<Vec<dto::PermissionDto>> {
    let rows=sqlx::query_as("SELECT id,name,code,description,is_enabled FROM permission WHERE is_enabled=TRUE ORDER BY id").fetch_all(&pool).await.map_err(AppError::internal)?;
    Ok(rows)
}
