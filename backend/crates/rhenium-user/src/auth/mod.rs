pub mod dto;

use crate::audit::{record_login_log, LoginLog};
use crate::auth::dto::{LoginRequest, LoginUserDto, RegisterRequest, RegisteredUserDto};
use crate::ip_policy::{
    evaluate_ip_login_policy, ip_blocked, IpCidr, IpMode, IpScope, UserIpStrategyRecord,
};
use crate::shared::{
    normalize_email, normalize_student_no, validate_nickname, validation_error, EmptyResponse,
    RoleBadgeDto,
};
use axum::extract::State;
use axum::http::{
    header::{SET_COOKIE, USER_AGENT},
    HeaderMap, HeaderValue, StatusCode,
};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rhenium_auth::{
    extract_token_from_headers, hash_password, validate_strong_password_with_policy,
    verify_password, AuthSession, LoginGuard, PasswordPolicyConfig, SessionConfig, SessionStore,
    VerifyOutcome,
};
use rhenium_core::{
    ApiResponse, AppError, AppResult, ErrorCode, RequestContext, UserId, UtcDateTime,
};
use rhenium_infra::db::{
    bump_cache_epoch, in_transaction, is_unique_violation, load_cache_epochs, PgPool,
};
use serde::{Deserialize, Serialize};

pub fn normalize_and_validate_username(raw: &str) -> AppResult<String> {
    let username = raw.trim().to_ascii_lowercase();
    if !(4..=20).contains(&username.chars().count())
        || !username
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(validation_error(
            "用户名须为 4 至 20 位小写字母、数字或下划线",
        ));
    }
    Ok(username)
}

pub fn build_session_cookie(token: &str, config: SessionConfig) -> AppResult<HeaderValue> {
    let secure = if config.cookie_secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "Authorization={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{secure}",
        config.token_ttl_secs
    ))
    .map_err(AppError::internal)
}

pub fn build_clear_session_cookie(config: SessionConfig) -> HeaderValue {
    if config.cookie_secure {
        HeaderValue::from_static(
            "Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0; Secure",
        )
    } else {
        HeaderValue::from_static("Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthPolicy {
    pub allow_register: bool,
    pub require_student_no: bool,
}
impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            allow_register: true,
            require_student_no: false,
        }
    }
}

#[utoipa::path(post, path = "/api/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 200, body = ApiResponse<LoginUserDto>), (status = 401, description = "Invalid credentials"), (status = 403, description = "Account or IP blocked")))]
pub async fn login(
    State(pool): State<PgPool>,
    State(store): State<SessionStore>,
    State(guard): State<LoginGuard>,
    State(config): State<SessionConfig>,
    context: RequestContext,
    headers: HeaderMap,
    Json(request): Json<LoginRequest>,
) -> AppResult<Response> {
    let (user, token) = login_user(&pool, &store, &guard, &context, &headers, request).await?;
    Ok((
        [(SET_COOKIE, build_session_cookie(&token, config)?)],
        ApiResponse::ok(user),
    )
        .into_response())
}

#[derive(sqlx::FromRow)]
struct LoginAccount {
    id: UserId,
    username: String,
    nickname: String,
    password_hash: String,
    password_initialized: bool,
}

async fn login_user(
    pool: &PgPool,
    store: &SessionStore,
    guard: &LoginGuard,
    context: &RequestContext,
    headers: &HeaderMap,
    request: LoginRequest,
) -> AppResult<(LoginUserDto, String)> {
    let username = request.username.trim().to_ascii_lowercase();
    let ip = context
        .client_ip
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "unknown".to_owned());
    let user_agent = headers
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok());
    let mut event = LoginLog {
        user_id: None,
        username: &username,
        ip: &ip,
        user_agent,
        is_success: false,
        failure_reason: None,
    };
    if username.is_empty() || username.chars().count() > 64 {
        let logged_username: String = username
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        event.username = &logged_username;
        event.failure_reason = Some("用户名格式无效");
        record_login_log(pool, event).await?;
        return Err(validation_error("用户名不能为空且最多 64 个字符"));
    }
    let guards = async {
        if context.client_ip.is_some() {
            guard.check_ip_rate_limit(&ip).await?;
        } else {
            tracing::warn!("Login request has no client IP, skipping IP rate bucket");
        }
        guard.ensure_account_not_locked(&username).await
    }
    .await;
    if let Err(error) = guards {
        event.failure_reason = Some("登录频率或账户失败锁定限制");
        record_login_log(pool, event).await?;
        return Err(error);
    }
    let account = sqlx::query_as::<_, LoginAccount>("SELECT id, username, nickname, password_hash, password_initialized FROM user_account WHERE username = $1")
        .bind(&username).fetch_optional(pool).await.map_err(AppError::internal)?;
    let Some(account) = account else {
        guard.record_login_failure(&username).await?;
        event.failure_reason = Some("用户名或密码错误");
        record_login_log(pool, event).await?;
        return Err(invalid_credentials());
    };
    event.user_id = Some(account.id);
    let verified = verify_password(request.password.clone(), account.password_hash.clone()).await?;
    if matches!(verified, VerifyOutcome::Invalid) {
        guard.record_login_failure(&username).await?;
        event.failure_reason = Some("用户名或密码错误");
        record_login_log(pool, event).await?;
        return Err(invalid_credentials());
    }
    let now = UtcDateTime::now();
    let (strategy, whitelist) = load_ip_policy(pool, account.id, now).await?;
    let ip_result = match context.client_ip {
        Some(ip) => evaluate_ip_login_policy(ip, now, strategy.as_ref(), &whitelist),
        None if strategy
            .as_ref()
            .is_some_and(|strategy| strategy.restricts_missing_ip(now)) =>
        {
            Err(ip_blocked())
        }
        None => Ok(()),
    };
    if let Err(error) = ip_result {
        event.failure_reason = Some("当前 IP 不在允许登录范围内");
        record_login_log(pool, event).await?;
        return Err(error);
    }
    let upgraded_hash = if matches!(verified, VerifyOutcome::VerifiedNeedsRehash) {
        Some(hash_password(request.password).await?)
    } else {
        None
    };
    let mut transaction = pool.begin().await.map_err(AppError::internal)?;
    let (disabled, expire_at, password_hash): (bool, Option<UtcDateTime>, String) = sqlx::query_as(
        "SELECT is_disabled, expire_at, password_hash FROM user_account WHERE id=$1 FOR UPDATE",
    )
    .bind(account.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(AppError::internal)?;
    let now = UtcDateTime::now();
    if disabled || expire_at.is_some_and(|expiry| expiry <= now) {
        transaction.rollback().await.map_err(AppError::internal)?;
        event.failure_reason = Some("账户已禁用或过期");
        record_login_log(pool, event).await?;
        return Err(AppError::biz(
            ErrorCode::AuthAccountLocked,
            "账户已禁用或过期",
        ));
    }
    if password_hash != account.password_hash {
        transaction.rollback().await.map_err(AppError::internal)?;
        return Err(invalid_credentials());
    }
    if let Some(hash) = upgraded_hash {
        sqlx::query("UPDATE user_account SET password_hash=$1 WHERE id=$2")
            .bind(hash)
            .bind(account.id)
            .execute(&mut *transaction)
            .await
            .map_err(AppError::internal)?;
    }
    let roles: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(array_agg(r.code ORDER BY r.code), ARRAY[]::text[]) FROM user_role ur JOIN role r ON r.id=ur.role_id AND r.is_enabled=TRUE WHERE ur.user_id=$1",
    )
    .bind(account.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(AppError::internal)?;
    let perms: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(array_agg(DISTINCT p.code ORDER BY p.code), ARRAY[]::text[]) FROM user_role ur JOIN role r ON r.id=ur.role_id AND r.is_enabled=TRUE JOIN role_permission rp ON rp.role_id=r.id JOIN permission p ON p.id=rp.permission_id AND p.is_enabled=TRUE WHERE ur.user_id=$1",
    )
    .bind(account.id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(AppError::internal)?;
    let session_epoch =
        load_cache_epochs(&mut *transaction, &[("user_session", account.id.get())]).await?[0];
    transaction.commit().await.map_err(AppError::internal)?;
    let session = AuthSession {
        user_id: account.id,
        username: account.username.clone(),
        roles: roles.clone(),
        perms: perms.clone(),
        login_ip: context.client_ip.map(|ip| ip.to_string()),
        login_at: Some(now.unix_timestamp()),
    };
    let issued = store.issue_with_epoch(&session, session_epoch).await?;
    let post_issue_epoch = store.authoritative_user_epoch(account.id).await?;
    if post_issue_epoch > session_epoch {
        store
            .try_complete_session_revocation(account.id, post_issue_epoch)
            .await;
        return Err(AppError::biz(
            ErrorCode::AuthTokenExpired,
            "登录状态已更新，请重新登录",
        ));
    }
    guard.clear_login_failures(&username).await?;
    event.is_success = true;
    record_login_log(pool, event).await?;
    Ok((
        LoginUserDto {
            id: account.id,
            username: account.username,
            nickname: account.nickname,
            roles,
            perms,
            password_initialized: account.password_initialized,
        },
        issued.token,
    ))
}

fn invalid_credentials() -> AppError {
    AppError::biz(ErrorCode::AuthInvalidCredentials, "用户名或密码错误")
}

#[derive(sqlx::FromRow)]
struct IpStrategyRow {
    ipv4_mode: String,
    ipv6_mode: String,
    ip_scope: String,
    is_enabled: bool,
    expire_at: Option<UtcDateTime>,
}

async fn load_ip_policy(
    pool: &PgPool,
    id: UserId,
    now: UtcDateTime,
) -> AppResult<(Option<UserIpStrategyRecord>, Vec<IpCidr>)> {
    let row = sqlx::query_as::<_, IpStrategyRow>("SELECT ipv4_mode, ipv6_mode, ip_scope, is_enabled, expire_at FROM user_ip_strategy WHERE user_id = $1")
        .bind(id).fetch_optional(pool).await.map_err(AppError::internal)?;
    let Some(row) = row else {
        return Ok((None, Vec::new()));
    };
    let strategy = UserIpStrategyRecord {
        ipv4_mode: IpMode::from_db_str(&row.ipv4_mode)?,
        ipv6_mode: IpMode::from_db_str(&row.ipv6_mode)?,
        ip_scope: IpScope::from_db_str(&row.ip_scope)?,
        is_enabled: row.is_enabled,
        expire_at: row.expire_at,
    };
    if !strategy.is_live(now) {
        return Ok((Some(strategy), Vec::new()));
    }
    let raw: Vec<String> =
        sqlx::query_scalar("SELECT ip_cidr FROM user_ip_whitelist WHERE user_id = $1 ORDER BY id")
            .bind(id)
            .fetch_all(pool)
            .await
            .map_err(AppError::internal)?;
    let whitelist = raw
        .iter()
        .map(|raw| {
            IpCidr::parse_canonical(raw).map_err(|_| AppError::internal("invalid stored IP CIDR"))
        })
        .collect::<AppResult<Vec<_>>>()?;
    Ok((Some(strategy), whitelist))
}

pub(crate) async fn load_role_badges<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    ids: &[UserId],
) -> AppResult<Vec<(UserId, RoleBadgeDto)>> {
    let rows: Vec<(UserId, String, String)> = sqlx::query_as("SELECT ur.user_id, r.code, r.name FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE ur.user_id = ANY($1) AND r.is_enabled = TRUE ORDER BY ur.user_id, r.code")
        .bind(ids).fetch_all(executor).await.map_err(AppError::internal)?;
    Ok(rows
        .into_iter()
        .map(|(id, code, name)| (id, RoleBadgeDto { code, name }))
        .collect())
}

pub(crate) async fn load_permissions(pool: &PgPool, id: UserId) -> AppResult<Vec<String>> {
    sqlx::query_scalar("SELECT DISTINCT p.code FROM user_role ur JOIN role r ON r.id = ur.role_id AND r.is_enabled = TRUE JOIN role_permission rp ON rp.role_id = r.id JOIN permission p ON p.id = rp.permission_id AND p.is_enabled = TRUE WHERE ur.user_id = $1 ORDER BY p.code")
        .bind(id).fetch_all(pool).await.map_err(AppError::internal)
}

#[utoipa::path(post, path = "/api/auth/register", tag = "auth", request_body = RegisterRequest,
    responses((status = 201, body = ApiResponse<RegisteredUserDto>), (status = 403, description = "Registration disabled"), (status = 409, description = "User already exists")))]
pub async fn register(
    State(pool): State<PgPool>,
    State(policy): State<PasswordPolicyConfig>,
    Json(request): Json<RegisterRequest>,
) -> AppResult<Response> {
    let user = register_user(&pool, policy, request).await?;
    Ok((StatusCode::CREATED, Json(ApiResponse::ok(user))).into_response())
}

async fn register_user(
    pool: &PgPool,
    password_policy: PasswordPolicyConfig,
    request: RegisterRequest,
) -> AppResult<RegisteredUserDto> {
    let value: Option<serde_json::Value> =
        sqlx::query_scalar("SELECT value FROM system_config WHERE key = 'auth.policy'")
            .fetch_optional(pool)
            .await
            .map_err(AppError::internal)?;
    let policy: AuthPolicy = value
        .map(serde_json::from_value)
        .transpose()
        .map_err(AppError::internal)?
        .unwrap_or_default();
    if !policy.allow_register {
        return Err(AppError::biz(ErrorCode::PermForbidden, "当前未开放注册"));
    }
    let username = normalize_and_validate_username(&request.username)?;
    validate_strong_password_with_policy(&request.password, password_policy)?;
    let nickname = request
        .nickname
        .as_deref()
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
    if policy.require_student_no && student_no.is_none() {
        return Err(validation_error("必须填写学号"));
    }
    let hash = hash_password(request.password).await?;
    in_transaction(pool, move |transaction| Box::pin(async move {
        let (id, created_at): (UserId, UtcDateTime) = sqlx::query_as("INSERT INTO user_account (username, password_hash, nickname, email, student_no, password_initialized, is_disabled) VALUES ($1,$2,$3,$4,$5,TRUE,FALSE) RETURNING id, created_at")
            .bind(&username).bind(hash).bind(&nickname).bind(email).bind(student_no).fetch_one(&mut **transaction).await.map_err(map_user_write_error)?;
        sqlx::query("INSERT INTO user_statistics (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING").bind(id).execute(&mut **transaction).await.map_err(AppError::internal)?;
        let assigned = sqlx::query("INSERT INTO user_role (user_id, role_id) SELECT $1, id FROM role WHERE code = 'user' AND is_enabled = TRUE")
            .bind(id).execute(&mut **transaction).await.map_err(AppError::internal)?;
        if assigned.rows_affected() != 1 { return Err(AppError::internal("default user role is missing or disabled")); }
        bump_cache_epoch(transaction, "user_create", 0).await?;
        Ok(RegisteredUserDto { id, username, nickname, created_at })
    })).await
}

pub(crate) fn map_user_write_error(error: sqlx::Error) -> AppError {
    if is_unique_violation(&error, None) {
        AppError::biz(ErrorCode::UserAlreadyExists, "用户名、邮箱或学号已存在")
    } else {
        AppError::internal(error)
    }
}

#[utoipa::path(post, path = "/api/auth/logout", tag = "auth", responses((status = 200, body = EmptyResponse)))]
pub async fn logout(
    State(store): State<SessionStore>,
    State(config): State<SessionConfig>,
    headers: HeaderMap,
) -> AppResult<Response> {
    if let Some(token) = extract_token_from_headers(&headers) {
        store.logout(&token).await?;
    }
    Ok((
        [(SET_COOKIE, build_clear_session_cookie(config))],
        ApiResponse::empty(),
    )
        .into_response())
}
