use super::{dto, import};
use crate::audit::{record_operation_log, OperationLog};
use crate::auth::{map_user_write_error, normalize_and_validate_username};
use crate::profile::{bump_creator_contest_meta, invalidate_profile_and_contests};
use crate::shared::{
    normalize_email, normalize_student_no, validate_nickname, RoleBadgeDto, UserProfileFields,
};
use rhenium_auth::{
    authz::tx_check, perm, role, AuthSession, PasswordPolicyConfig, PolicyGuard, SessionStore,
};
use rhenium_core::{AppError, AppResult, ErrorCode, PageData, RequestContext, UserId, UtcDateTime};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::{bump_cache_epoch, enqueue_session_revocations, in_transaction, PgPool};
use std::collections::HashMap;

#[derive(sqlx::FromRow)]
struct AdminUserRow {
    id: UserId,
    username: String,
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

fn map_admin_user(
    row: AdminUserRow,
    roles: Vec<RoleBadgeDto>,
    last_login_at: Option<UtcDateTime>,
) -> dto::AdminUserDto {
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
        roles,
    }
}

struct PreparedImportUser {
    username: String,
    nickname: String,
    email: Option<String>,
    student_no: Option<String>,
    profile: serde_json::Value,
    password: String,
    generated_password: Option<String>,
    password_initialized: bool,
    expire_at: Option<UtcDateTime>,
}

pub(super) async fn list_users(
    pool: PgPool,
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
    let mut roles: HashMap<UserId, Vec<RoleBadgeDto>> = HashMap::new();
    let mut logins: HashMap<UserId, UtcDateTime> = HashMap::new();
    if !ids.is_empty() {
        for (id, badge) in crate::auth::load_role_badges(&pool, &ids).await? {
            roles.entry(id).or_default().push(badge);
        }
        let login_rows: Vec<(UserId, UtcDateTime)> = sqlx::query_as("SELECT user_id, MAX(created_at) FROM login_log WHERE is_success = TRUE AND user_id = ANY($1) GROUP BY user_id")
            .bind(&ids).fetch_all(&pool).await.map_err(AppError::internal)?;
        logins.extend(login_rows);
    }
    let items = rows
        .into_iter()
        .map(|row| {
            let user_roles = roles.remove(&row.id).unwrap_or_default();
            let last_login_at = logins.remove(&row.id);
            map_admin_user(row, user_roles, last_login_at)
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
    let user = in_transaction(&pool, move |transaction| Box::pin(async move {
        tx_check::require(transaction, &actor, perm::USER_CREATE).await?;
        let row: AdminUserRow = sqlx::query_as("INSERT INTO user_account (username,password_hash,nickname,email,student_no,profile,password_initialized,expire_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at")
            .bind(&username).bind(hash).bind(&nickname).bind(email).bind(student_no).bind(profile).bind(password_initialized).bind(expire_at)
            .fetch_one(&mut **transaction).await.map_err(map_user_write_error)?;
        sqlx::query("INSERT INTO user_statistics (user_id) VALUES ($1)").bind(row.id).execute(&mut **transaction).await.map_err(AppError::internal)?;
        let assigned = sqlx::query("INSERT INTO user_role (user_id, role_id) SELECT $1, id FROM role WHERE code = 'user' AND is_enabled = TRUE").bind(row.id).execute(&mut **transaction).await.map_err(AppError::internal)?;
        if assigned.rows_affected() != 1 { return Err(AppError::internal("default user role is missing or disabled")); }
        bump_cache_epoch(transaction, "user_create", 0).await?;
        record_operation_log(transaction, OperationLog { user_id: creator, op_type: "CREATE", target_type: Some("user"), target_id: Some(row.id.get()), summary: Some("创建用户"), detail: None, ip_address: ip.as_deref(), is_success: true }).await?;
        Ok(row)
    })).await?;
    let user_role_name: String = sqlx::query_scalar("SELECT name FROM role WHERE code=$1")
        .bind(role::USER)
        .fetch_one(&pool)
        .await
        .map_err(AppError::internal)?;
    let roles = vec![RoleBadgeDto {
        code: role::USER.to_owned(),
        name: user_role_name.clone(),
    }];
    Ok(map_admin_user(user, roles, None))
}

pub(super) async fn import_users(
    pool: PgPool,
    policy: PasswordPolicyConfig,
    actor: AuthSession,
    context: RequestContext,
    request: dto::BatchImportUsersRequest,
) -> AppResult<dto::BatchImportUsersResponse> {
    if !(1..=500).contains(&request.items.len()) {
        return Err(crate::shared::validation_error("导入条数必须为 1 至 500"));
    }

    let mut prepared = Vec::with_capacity(request.items.len());
    let mut usernames = Vec::with_capacity(request.items.len());
    let mut emails = std::collections::HashSet::new();
    let mut student_numbers = std::collections::HashSet::new();
    for item in request.items {
        let username = normalize_and_validate_username(&item.username)?;
        let nickname = item
            .nickname
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(validate_nickname)
            .transpose()?
            .unwrap_or_else(|| username.clone());
        let email = item
            .email
            .as_deref()
            .map(normalize_email)
            .transpose()?
            .flatten();
        let student_no = item
            .student_no
            .as_deref()
            .map(normalize_student_no)
            .transpose()?
            .flatten();
        if email
            .as_ref()
            .is_some_and(|value| !emails.insert(value.clone()))
            || student_no
                .as_ref()
                .is_some_and(|value| !student_numbers.insert(value.clone()))
        {
            return Err(AppError::biz(
                ErrorCode::UserAlreadyExists,
                "批次内邮箱或学号重复",
            ));
        }
        let mut profile = serde_json::json!({});
        if let Some(fields) = item.profile {
            fields.merge_into(&mut profile)?;
        }
        let (password, generated_password) = match item.password {
            Some(password) => {
                crate::shared::reject_reserved_password(&password)?;
                rhenium_auth::validate_strong_password_with_policy(&password, policy)?;
                (password, None)
            }
            None => {
                let password = import::generate_password(policy)?;
                (password.clone(), Some(password))
            }
        };
        let need_change_password = item
            .need_change_password
            .or(request.need_change_password)
            .unwrap_or(true);
        prepared.push(PreparedImportUser {
            username: username.clone(),
            nickname,
            email,
            student_no,
            profile,
            password,
            generated_password,
            password_initialized: !need_change_password,
            expire_at: item.expire_at.or(request.default_expire_at),
        });
        usernames.push(username);
    }
    if let Some(duplicate) = import::duplicate_username(&usernames) {
        return Err(AppError::biz(
            ErrorCode::UserAlreadyExists,
            format!("批次内用户名重复: {duplicate}"),
        ));
    }

    let existing: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_account WHERE username=ANY($1))")
            .bind(&usernames)
            .fetch_one(&pool)
            .await
            .map_err(AppError::internal)?;
    if existing {
        return Err(AppError::biz(ErrorCode::UserAlreadyExists, "用户名已存在"));
    }
    let mut password_hashes = Vec::with_capacity(prepared.len());
    for item in &prepared {
        password_hashes.push(rhenium_auth::hash_password(item.password.clone()).await?);
    }
    let creator = actor.user_id;
    let ip = context.client_ip.map(|value| value.to_string());
    let generated_passwords = prepared
        .iter()
        .map(|item| item.generated_password.clone())
        .collect::<Vec<_>>();
    let usernames = prepared
        .iter()
        .map(|item| item.username.clone())
        .collect::<Vec<_>>();
    let nicknames = prepared
        .iter()
        .map(|item| item.nickname.clone())
        .collect::<Vec<_>>();
    let emails = prepared
        .iter()
        .map(|item| item.email.clone())
        .collect::<Vec<_>>();
    let student_numbers = prepared
        .iter()
        .map(|item| item.student_no.clone())
        .collect::<Vec<_>>();
    let profiles = prepared
        .iter()
        .map(|item| item.profile.clone())
        .collect::<Vec<_>>();
    let initialized = prepared
        .iter()
        .map(|item| item.password_initialized)
        .collect::<Vec<_>>();
    let expiries = prepared
        .iter()
        .map(|item| item.expire_at)
        .collect::<Vec<_>>();
    let rows = in_transaction(&pool, move |transaction| Box::pin(async move {
        tx_check::require(transaction, &actor, perm::USER_CREATE).await?;
        let rows: Vec<AdminUserRow> = sqlx::query_as("WITH input AS (SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[], $5::jsonb[], $6::boolean[], $7::timestamptz[], $8::text[]) WITH ORDINALITY AS i(username,nickname,email,student_no,profile,password_initialized,expire_at,password_hash,ordinal)), inserted AS (INSERT INTO user_account(username,password_hash,nickname,email,student_no,profile,password_initialized,expire_at) SELECT username,password_hash,nickname,email,student_no,profile,password_initialized,expire_at FROM input ORDER BY ordinal RETURNING id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at) SELECT inserted.* FROM inserted JOIN input USING(username) ORDER BY input.ordinal")
            .bind(&usernames).bind(&nicknames).bind(&emails).bind(&student_numbers).bind(&profiles).bind(&initialized).bind(&expiries).bind(&password_hashes)
            .fetch_all(&mut **transaction).await.map_err(map_user_write_error)?;
        sqlx::query("INSERT INTO user_statistics(user_id) SELECT id FROM user_account WHERE username=ANY($1)")
            .bind(&usernames).execute(&mut **transaction).await.map_err(AppError::internal)?;
        let assigned = sqlx::query("INSERT INTO user_role(user_id,role_id) SELECT ua.id,r.id FROM user_account ua CROSS JOIN role r WHERE ua.username=ANY($1) AND r.code=$2 AND r.is_enabled=TRUE")
            .bind(&usernames).bind(role::USER).execute(&mut **transaction).await.map_err(AppError::internal)?;
        if assigned.rows_affected() != rows.len() as u64 { return Err(AppError::internal("default user role is missing or disabled")); }
        let names = rows.iter().map(|row| row.username.as_str()).collect::<Vec<_>>().join(",");
        let detail = serde_json::json!({"created_count": rows.len(), "usernames": names});
        record_operation_log(transaction, OperationLog { user_id: creator, op_type: "IMPORT", target_type: Some("user"), target_id: None, summary: Some("批量导入用户"), detail: Some(&detail), ip_address: ip.as_deref(), is_success: true }).await?;
        bump_cache_epoch(transaction, "user_create", 0).await?;
        Ok(rows)
    })).await?;
    let user_role_name: String = sqlx::query_scalar("SELECT name FROM role WHERE code=$1")
        .bind(role::USER)
        .fetch_one(&pool)
        .await
        .map_err(AppError::internal)?;
    let items = rows
        .into_iter()
        .zip(generated_passwords)
        .map(|(row, generated_password)| {
            let user = map_admin_user(
                row,
                vec![RoleBadgeDto {
                    code: role::USER.to_owned(),
                    name: user_role_name.clone(),
                }],
                None,
            );
            dto::BatchImportedUserItemDto {
                user,
                generated_password,
            }
        })
        .collect::<Vec<_>>();
    let created_count = items.len();
    Ok(dto::BatchImportUsersResponse {
        created_count,
        items,
    })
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
    if let Some(password) = request.reset_password.as_deref() {
        crate::shared::reject_reserved_password(password)?;
        rhenium_auth::validate_strong_password_with_policy(password, policy)?;
    }
    let reset_password = request.reset_password.is_some();
    let password_hash = match request.reset_password {
        Some(password) => Some(rhenium_auth::hash_password(password).await?),
        None => None,
    };
    let actor_id = actor.user_id;
    let ip = context.client_ip.map(|value| value.to_string());
    let (row, revocation_epoch, contests) = in_transaction(&pool, move |transaction| Box::pin(async move {
        crate::shared::lock_sysadmin_role(transaction).await?;
        let current: AdminUserRow = sqlx::query_as("SELECT id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at FROM user_account WHERE id=$1 FOR UPDATE")
            .bind(id).fetch_optional(&mut **transaction).await.map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::UserNotFound, "用户不存在"))?;
        let actor = tx_check::actor(transaction, &actor).await?;
        PolicyGuard::require_permission(&actor, perm::USER_UPDATE)?;
        let is_sysadmin = PolicyGuard::is_sysadmin(&actor);
        let protected: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_role ur JOIN role r ON r.id=ur.role_id WHERE ur.user_id=$1 AND r.code=ANY($2))")
            .bind(id).bind([role::SYSADMIN, role::ADMIN]).fetch_one(&mut **transaction).await.map_err(AppError::internal)?;
        if protected && !is_sysadmin { return Err(AppError::biz(ErrorCode::PermForbidden, "无权修改管理员用户")); }
        let sysadmin_target: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_role ur JOIN role r ON r.id=ur.role_id WHERE ur.user_id=$1 AND r.code=$2)")
            .bind(id).bind(role::SYSADMIN).fetch_one(&mut **transaction).await.map_err(AppError::internal)?;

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
        let updated: AdminUserRow = sqlx::query_as("UPDATE user_account SET nickname=COALESCE($2,nickname),email=CASE WHEN $3 THEN $4 ELSE email END,student_no=CASE WHEN $5 THEN $6 ELSE student_no END,profile=$7,is_disabled=COALESCE($8,is_disabled),expire_at=CASE WHEN $9 THEN NULL WHEN $10 THEN $11 ELSE expire_at END,password_hash=COALESCE($12,password_hash),password_initialized=CASE WHEN $12 IS NULL THEN password_initialized ELSE FALSE END WHERE id=$1 RETURNING id,username,nickname,email,student_no,avatar_url,profile,password_initialized,is_disabled,expire_at,created_at,updated_at")
            .bind(id).bind(nickname).bind(email_present).bind(email).bind(student_no_present).bind(student_no).bind(profile).bind(request.is_disabled).bind(request.clear_expire_at.unwrap_or(false)).bind(request.expire_at.is_some()).bind(request.expire_at).bind(password_hash)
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
        Ok((updated, epoch, contests))
    })).await?;

    invalidate_profile_and_contests(&cache, id, contests).await;
    if let Some(epoch) = revocation_epoch {
        sessions.try_complete_session_revocation(id, epoch).await;
    }
    let roles = crate::auth::load_role_badges(&pool, &[id])
        .await?
        .into_iter()
        .map(|(_, badge)| badge)
        .collect();
    let last_login_at = sqlx::query_scalar(
        "SELECT MAX(created_at) FROM login_log WHERE user_id=$1 AND is_success=TRUE",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(AppError::internal)?;
    Ok(map_admin_user(row, roles, last_login_at))
}
