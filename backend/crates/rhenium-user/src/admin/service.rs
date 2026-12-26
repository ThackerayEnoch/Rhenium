use super::dto;
use crate::audit::{record_operation_log, OperationLog};
use crate::auth::{map_user_write_error, normalize_and_validate_username};
use crate::profile::{bump_creator_contest_meta, invalidate_profile_and_contests};
use crate::shared::{
    can_modify_user_info, max_role_rank, normalize_email, normalize_student_no, validate_nickname,
    RoleBadgeDto, UserProfileFields,
};
use rhenium_auth::{
    authz::tx_check, perm, role, AuthSession, PasswordPolicyConfig, PolicyGuard, SessionStore,
};
use rhenium_core::{AppError, AppResult, ErrorCode, PageData, RequestContext, UserId, UtcDateTime};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::{bump_cache_epoch, enqueue_session_revocations, in_transaction, PgPool};
use std::collections::HashMap;

#[derive(sqlx::FromRow)]
pub(super) struct AdminUserRow {
    pub(super) id: UserId,
    pub(super) username: String,
    nickname: String,
    email: Option<String>,
    student_no: Option<String>,
    avatar_url: Option<String>,
    profile: serde_json::Value,
    password_initialized: bool,
    is_disabled: bool,
    expire_at: Option<UtcDateTime>,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
}

#[derive(Default)]
pub(super) struct AdminUserRoles {
    codes: Vec<String>,
    badges: Vec<RoleBadgeDto>,
}

pub(super) async fn load_admin_user_roles(
    executor: impl sqlx::PgExecutor<'_>,
    ids: &[UserId],
) -> AppResult<HashMap<UserId, AdminUserRoles>> {
    let bindings: Vec<(UserId, String, String, bool)> = sqlx::query_as(
        "SELECT ur.user_id, r.code, r.name, r.is_enabled FROM user_role ur
         JOIN role r ON r.id = ur.role_id WHERE ur.user_id = ANY($1)
         ORDER BY ur.user_id, r.code",
    )
    .bind(ids)
    .fetch_all(executor)
    .await
    .map_err(AppError::internal)?;
    let mut roles: HashMap<UserId, AdminUserRoles> = HashMap::new();
    for (id, code, name, enabled) in bindings {
        let binding = roles.entry(id).or_default();
        if enabled {
            binding.badges.push(RoleBadgeDto {
                code: code.clone(),
                name,
            });
        }
        binding.codes.push(code);
    }
    Ok(roles)
}

pub(super) fn map_admin_user(
    row: AdminUserRow,
    roles: AdminUserRoles,
    actor: &AuthSession,
    last_login_at: Option<UtcDateTime>,
) -> dto::AdminUserDto {
    let can_update = PolicyGuard::require_permission(actor, perm::USER_UPDATE).is_ok()
        && can_modify_user_info(actor.user_id, row.id, &actor.roles, &roles.codes);
    dto::AdminUserDto {
        id: row.id,
        username: row.username,
        nickname: row.nickname,
        email: row.email,
        student_no: row.student_no,
        avatar_url: row.avatar_url,
        profile: UserProfileFields::from_stored(&row.profile),
        password_initialized: row.password_initialized,
        is_disabled: row.is_disabled,
        expire_at: row.expire_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
        last_login_at,
        roles: roles.badges,
        max_role_rank: max_role_rank(&roles.codes),
        can_update,
    }
}

pub(super) async fn list_users(
    pool: PgPool,
    actor: AuthSession,
    query: dto::AdminUserListQuery,
) -> AppResult<PageData<dto::AdminUserDto>> {
    let page = query.page_query().validate()?;
    let keyword = query
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let pattern = keyword.map(|value| format!("%{}%", crate::shared::escape_like_pattern(value)));
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_account ua WHERE $1::text IS NULL OR ua.username ILIKE $1 ESCAPE E'\\\\' OR ua.nickname ILIKE $1 ESCAPE E'\\\\' OR ua.email ILIKE $1 ESCAPE E'\\\\' OR ua.student_no ILIKE $1 ESCAPE E'\\\\'")
        .bind(&pattern).fetch_one(&pool).await.map_err(AppError::internal)?;
    let rows: Vec<AdminUserRow> = sqlx::query_as("SELECT ua.id, ua.username, ua.nickname, ua.email, ua.student_no, ua.avatar_url, ua.profile, ua.password_initialized, ua.is_disabled, ua.expire_at, ua.created_at, ua.updated_at FROM user_account ua WHERE $1::text IS NULL OR ua.username ILIKE $1 ESCAPE E'\\\\' OR ua.nickname ILIKE $1 ESCAPE E'\\\\' OR ua.email ILIKE $1 ESCAPE E'\\\\' OR ua.student_no ILIKE $1 ESCAPE E'\\\\' ORDER BY ua.id DESC LIMIT $2 OFFSET $3")
        .bind(pattern).bind(page.limit).bind(page.offset).fetch_all(&pool).await.map_err(AppError::internal)?;
    let ids: Vec<UserId> = rows.iter().map(|row| row.id).collect();
    let mut roles = HashMap::new();
    let mut logins: HashMap<UserId, UtcDateTime> = HashMap::new();
    if !ids.is_empty() {
        roles = load_admin_user_roles(&pool, &ids).await?;
        let login_rows: Vec<(UserId, UtcDateTime)> = sqlx::query_as("SELECT user_id, MAX(created_at) FROM login_log WHERE is_success = TRUE AND user_id = ANY($1) GROUP BY user_id")
            .bind(&ids).fetch_all(&pool).await.map_err(AppError::internal)?;
        logins.extend(login_rows);
    }
    let items = rows
        .into_iter()
        .map(|row| {
            let user_roles = roles.remove(&row.id).unwrap_or_default();
            let last_login_at = logins.remove(&row.id);
            map_admin_user(row, user_roles, &actor, last_login_at)
        })
        .collect();
    Ok(PageData::new(items, total, page.page, page.page_size))
}

pub(super) async fn create_user(
    pool: PgPool,
    policy: PasswordPolicyConfig,
    actor: AuthSession,
    context: RequestContext,
    request: dto::AdminCreateUserRequest,
) -> AppResult<dto::AdminUserDto> {
    let username = normalize_and_validate_username(&request.username)?;
    crate::shared::reject_reserved_password(&request.password)?;
    rhenium_auth::validate_strong_password_with_policy(&request.password, policy)?;
    let nickname = request
        .nickname
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(validate_nickname)
        .transpose()?
        .unwrap_or_else(|| username.clone());
    let email = request
        .email
        .as_deref()
        .map(normalize_email)
        .transpose()?
        .flatten();
    let student_no = request
        .student_no
        .as_deref()
        .map(normalize_student_no)
        .transpose()?
        .flatten();
    if let Some(profile) = &request.profile {
        profile.validate()?;
    }
    let mut profile = serde_json::json!({});
    if let Some(patch) = request.profile {
        patch.merge_into(&mut profile)?;
    }
    let hash = rhenium_auth::hash_password(request.password).await?;
    let password_initialized = !request.need_change_password.unwrap_or(true);
    let expire_at = request.expire_at;
    let creator = actor.user_id;
    let ip = context.client_ip.map(|ip| ip.to_string());
    in_transaction(&pool, move |transaction| Box::pin(async move {
        let actor = tx_check::actor(transaction, &actor).await?;
        PolicyGuard::require_permission(&actor, perm::USER_CREATE)?;
        let row: AdminUserRow = sqlx::query_as("INSERT INTO user_account (username,password_hash,nickname,email,student_no,profile,password_initialized,expire_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at")
            .bind(&username).bind(hash).bind(&nickname).bind(email).bind(student_no).bind(profile).bind(password_initialized).bind(expire_at)
            .fetch_one(&mut **transaction).await.map_err(map_user_write_error)?;
        sqlx::query("INSERT INTO user_statistics (user_id) VALUES ($1)").bind(row.id).execute(&mut **transaction).await.map_err(AppError::internal)?;
        let assigned = sqlx::query("INSERT INTO user_role (user_id, role_id) SELECT $1, id FROM role WHERE code = 'user' AND is_enabled = TRUE").bind(row.id).execute(&mut **transaction).await.map_err(AppError::internal)?;
        if assigned.rows_affected() != 1 { return Err(AppError::internal("default user role is missing or disabled")); }
        bump_cache_epoch(transaction, "user_create", 0).await?;
        record_operation_log(transaction, OperationLog { user_id: creator, op_type: "CREATE", target_type: Some("user"), target_id: Some(row.id.get()), summary: Some("创建用户"), detail: None, ip_address: ip.as_deref(), is_success: true }).await?;
        let roles = load_admin_user_roles(&mut **transaction, &[row.id])
            .await?
            .remove(&row.id)
            .unwrap_or_default();
        Ok(map_admin_user(row, roles, &actor, None))
    })).await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn update_user(
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    policy: PasswordPolicyConfig,
    actor: AuthSession,
    context: RequestContext,
    id: UserId,
    request: dto::AdminUpdateUserRequest,
    fixed: super::import::FixedInitialPassword,
) -> AppResult<dto::AdminUserDto> {
    if request.clear_expire_at == Some(true) && request.expire_at.is_some() {
        return Err(crate::shared::validation_error(
            "不能同时设置和清除过期时间",
        ));
    }
    let nickname = request
        .nickname
        .as_deref()
        .map(validate_nickname)
        .transpose()?;
    let email_present = request.email.is_some();
    let email = request
        .email
        .as_deref()
        .map(normalize_email)
        .transpose()?
        .flatten();
    let student_no_present = request.student_no.is_some();
    let student_no = request
        .student_no
        .as_deref()
        .map(normalize_student_no)
        .transpose()?
        .flatten();
    if let Some(profile) = &request.profile {
        profile.validate()?;
    }
    let (password_hash, must_change_initial_password) =
        match (request.reset_password, request.reset_password_mode) {
            (Some(_), Some(_)) => {
                return Err(crate::shared::validation_error(
                    "不能同时指定自定义密码和固定初始密码模式",
                ));
            }
            (None, Some(dto::ResetPasswordMode::OwnerDefault)) => {
                let password = fixed.resolve(policy)?;
                (
                    Some(rhenium_auth::hash_password(password.to_string()).await?),
                    true,
                )
            }
            (Some(password), None) => {
                crate::shared::reject_reserved_password(&password)
                    .map_err(|_| crate::shared::validation_error("密码不能使用保留值"))?;
                rhenium_auth::validate_strong_password_with_policy(&password, policy)?;
                (Some(rhenium_auth::hash_password(password).await?), false)
            }
            (None, None) => (None, false),
        };
    let reset_password = password_hash.is_some();
    let actor_id = actor.user_id;
    let ip = context.client_ip.map(|value| value.to_string());
    let (mut user, revocation_epoch, contests) = in_transaction(&pool, move |transaction| Box::pin(async move {
        crate::shared::lock_sysadmin_role(transaction).await?;
        let current: AdminUserRow = sqlx::query_as("SELECT id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at FROM user_account WHERE id=$1 FOR UPDATE")
            .bind(id).fetch_optional(&mut **transaction).await.map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::UserNotFound, "用户不存在"))?;
        let actor = tx_check::actor(transaction, &actor).await?;
        PolicyGuard::require_permission(&actor, perm::USER_UPDATE)?;
        let target_roles = load_admin_user_roles(&mut **transaction, &[id])
            .await?
            .remove(&id)
            .unwrap_or_default();
        if !can_modify_user_info(actor.user_id, id, &actor.roles, &target_roles.codes) {
            let message = if max_role_rank(&actor.roles) < max_role_rank(&target_roles.codes) {
                "无权修改更高权限的用户"
            } else {
                "题目编辑与教师角色之间不可相互修改用户信息"
            };
            return Err(AppError::biz(ErrorCode::PermForbidden, message));
        }
        if actor.user_id == id && request.is_disabled == Some(true) {
            return Err(AppError::biz(ErrorCode::BadRequest, "不能禁用自己的账号"));
        }
        let sysadmin_target = target_roles.codes.iter().any(|code| code == role::SYSADMIN);

        let resulting_disabled = request.is_disabled.unwrap_or(current.is_disabled);
        let resulting_expire_at = if request.clear_expire_at == Some(true) {
            None
        } else {
            request.expire_at.or(current.expire_at)
        };
        let makes_inactive = resulting_disabled || resulting_expire_at.is_some_and(|expiry| expiry <= UtcDateTime::now());
        if resulting_disabled != current.is_disabled || resulting_expire_at != current.expire_at {
            bump_cache_epoch(transaction, "user_authz", id.get()).await?;
        }
        if sysadmin_target && makes_inactive {
            let active_sysadmins = crate::shared::active_sysadmins(transaction).await?;
            crate::shared::require_another_active_sysadmin(&active_sysadmins, id)?;
        }

        let mut profile = current.profile;
        if let Some(patch) = request.profile { patch.merge_into(&mut profile)?; }
        let updated: AdminUserRow = sqlx::query_as("UPDATE user_account SET nickname=COALESCE($2,nickname),email=CASE WHEN $3 THEN $4 ELSE email END,student_no=CASE WHEN $5 THEN $6 ELSE student_no END,profile=$7,is_disabled=COALESCE($8,is_disabled),expire_at=CASE WHEN $9 THEN NULL WHEN $10 THEN $11 ELSE expire_at END,password_hash=COALESCE($12,password_hash),password_initialized=CASE WHEN $12 IS NULL THEN password_initialized ELSE FALSE END,must_change_initial_password=CASE WHEN $12 IS NULL THEN must_change_initial_password ELSE $13 END WHERE id=$1 RETURNING id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at")
            .bind(id).bind(nickname).bind(email_present).bind(email).bind(student_no_present).bind(student_no).bind(profile).bind(request.is_disabled).bind(request.clear_expire_at.unwrap_or(false)).bind(request.expire_at.is_some()).bind(request.expire_at).bind(password_hash).bind(must_change_initial_password)
            .fetch_one(&mut **transaction).await.map_err(map_user_write_error)?;
        record_operation_log(transaction, OperationLog { user_id: actor_id, op_type: "UPDATE", target_type: Some("user"), target_id: Some(id.get()), summary: Some("更新用户"), detail: None, ip_address: ip.as_deref(), is_success: true }).await?;
        let should_revoke = crate::shared::should_revoke_admin_sessions(
            updated.is_disabled,
            updated.expire_at,
            UtcDateTime::now(),
            reset_password,
        );
        let epoch = if should_revoke {
            let epoch = bump_cache_epoch(transaction, "user_session", id.get()).await?;
            enqueue_session_revocations(transaction, &[(id.get(), epoch)]).await?;
            Some(epoch)
        } else {
            None
        };
        bump_cache_epoch(transaction, "user_profile", id.get()).await?;
        let contests = if current.nickname != updated.nickname {
            bump_creator_contest_meta(transaction, id).await?
        } else {
            Vec::new()
        };
        Ok((map_admin_user(updated, target_roles, &actor, None), epoch, contests))
    })).await?;

    invalidate_profile_and_contests(&cache, id, contests).await;
    if let Some(epoch) = revocation_epoch {
        sessions.try_complete_session_revocation(id, epoch).await;
    }
    user.last_login_at = sqlx::query_scalar(
        "SELECT MAX(created_at) FROM login_log WHERE user_id=$1 AND is_success=TRUE",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(AppError::internal)?;
    Ok(user)
}
