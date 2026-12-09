use super::{can_manage_role_set, dto};
use crate::audit::{record_operation_log, OperationLog};
use crate::shared::RoleBadgeDto;
use rhenium_auth::{perm, role, AuthSession, PolicyGuard, SessionStore};
use rhenium_core::{AppError, AppResult, ErrorCode, PageData, PageQuery, RequestContext, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::db::{in_transaction, PgPool};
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
    let affected = in_transaction(&pool, move |tx| Box::pin(async move {
        let code: Option<String> = sqlx::query_scalar("SELECT code FROM role WHERE id=$1 FOR UPDATE").bind(id).fetch_optional(&mut **tx).await.map_err(AppError::internal)?;
        let code = code.ok_or_else(|| AppError::biz(ErrorCode::RoleNotFound, "角色不存在"))?;
        if code == role::SYSADMIN { return Err(AppError::biz(ErrorCode::PermForbidden, "不可修改 sysadmin 权限")); }
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM permission WHERE id=ANY($1) AND is_enabled=TRUE").bind(&permission_ids).fetch_one(&mut **tx).await.map_err(AppError::internal)?;
        if count != permission_ids.len() as i64 { return Err(AppError::biz(ErrorCode::BadRequest, "权限不存在或已禁用")); }
        let users: Vec<UserId> = sqlx::query_scalar("SELECT DISTINCT user_id FROM user_role WHERE role_id=$1").bind(id).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        sqlx::query("DELETE FROM role_permission WHERE role_id=$1").bind(id).execute(&mut **tx).await.map_err(AppError::internal)?;
        sqlx::query("INSERT INTO role_permission(role_id,permission_id) SELECT $1, unnest($2::bigint[])").bind(id).bind(&permission_ids).execute(&mut **tx).await.map_err(AppError::internal)?;
        record_operation_log(tx, OperationLog { user_id: actor.user_id, op_type:"UPDATE", target_type:Some("role_permission"), target_id:Some(id), summary:Some("更新角色权限"), detail:None, ip_address:ip.as_deref(), is_success:true }).await?;
        Ok(users)
    })).await?;
    let keys = affected
        .iter()
        .copied()
        .map(RedisKey::UserProfile)
        .collect::<Vec<_>>();
    cache.invalidate_many(&keys).await;
    for user_id in affected {
        sessions.revoke_user_sessions(user_id).await?;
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
    if request.role_ids.is_empty() {
        return Err(AppError::biz(ErrorCode::BadRequest, "至少需要一个角色"));
    }
    let role_ids: Vec<i64> = request
        .role_ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let ip = client_ip.map(|value| value.to_string());
    in_transaction(&pool,move|tx|Box::pin(async move{
        crate::shared::lock_sysadmin_role(tx).await?;
        let exists:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_account WHERE id=$1 FOR UPDATE)").bind(id).fetch_one(&mut **tx).await.map_err(AppError::internal)?;
        if !exists{return Err(AppError::biz(ErrorCode::UserNotFound,"用户不存在"));}
        let current:Vec<String>=sqlx::query_scalar("SELECT r.code FROM role r JOIN user_role ur ON ur.role_id=r.id WHERE ur.user_id=$1").bind(id).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        let roles:Vec<String>=sqlx::query_scalar("SELECT code FROM role WHERE id=ANY($1) AND is_enabled=TRUE").bind(&role_ids).fetch_all(&mut **tx).await.map_err(AppError::internal)?;
        if roles.len()!=role_ids.len(){return Err(AppError::biz(ErrorCode::BadRequest,"角色不存在或已禁用"));}
        if !can_manage_role_set(PolicyGuard::is_sysadmin(&actor),&current,&roles){return Err(AppError::biz(ErrorCode::PermForbidden,"无权调整管理员角色"));}
        if current.iter().any(|role_code|role_code==role::SYSADMIN) && !roles.iter().any(|role_code|role_code==role::SYSADMIN) {
            let active_sysadmins = crate::shared::active_sysadmins(tx).await?;
            crate::shared::require_another_active_sysadmin(&active_sysadmins, id)?;
        }
        sqlx::query("DELETE FROM user_role WHERE user_id=$1").bind(id).execute(&mut **tx).await.map_err(AppError::internal)?;
        sqlx::query("INSERT INTO user_role(user_id,role_id) SELECT $1,unnest($2::bigint[])").bind(id).bind(&role_ids).execute(&mut **tx).await.map_err(AppError::internal)?;
        record_operation_log(tx,OperationLog{user_id:actor.user_id,op_type:"UPDATE",target_type:Some("user_role"),target_id:Some(id.get()),summary:Some("更新用户角色"),detail:None,ip_address:ip.as_deref(),is_success:true}).await?;
        Ok(())
    })).await?;
    cache.invalidate_many(&[RedisKey::UserProfile(id)]).await;
    sessions.revoke_user_sessions(id).await?;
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
