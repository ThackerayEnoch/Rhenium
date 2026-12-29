pub mod dto;
mod login_finish;

pub(crate) use login_finish::{finish_login, LoginVerification};

pub use rhenium_auth::{build_clear_session_cookie, build_session_cookie};

use crate::audit::{record_login_log, LoginLog};
use crate::auth::dto::{LoginRequest, LoginUserDto, RegisterRequest, RegisteredUserDto};
use crate::config::read_registration_policy;
use crate::shared::{
    normalize_email, normalize_student_no, validate_nickname, validation_error, EmptyResponse,
    RoleBadgeDto,
};
use axum::extract::State;
use axum::http::{
    header::{CACHE_CONTROL, SET_COOKIE, USER_AGENT},
    HeaderMap, HeaderValue, StatusCode,
};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rand::{rngs::OsRng, RngCore};
use rhenium_auth::{
    extract_logout_credentials, hash_password, validate_strong_password_with_policy,
    verify_password, CurrentUser, LoginGuard, PasswordPolicyConfig, RequestTransport,
    SessionConfig, SessionStore, VerifyOutcome,
};
use rhenium_core::{
    ApiResponse, AppError, AppResult, ErrorCode, RequestContext, UserId, UtcDateTime,
};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, is_unique_violation, PgPool};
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthPolicy {
    pub allow_register: bool,
    pub require_student_no: bool,
    #[serde(default)]
    pub allow_legacy_login: bool,
}
impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            allow_register: true,
            require_student_no: false,
            allow_legacy_login: false,
        }
    }
}

#[utoipa::path(post, path = "/api/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 200, body = ApiResponse<LoginUserDto>), (status = 401, description = "Invalid credentials"), (status = 403, description = "Account or IP blocked")))]
pub async fn login(
    State(pool): State<PgPool>,
    State(store): State<SessionStore>,
    State(guard): State<LoginGuard>,
    context: RequestContext,
    transport: Option<Extension<RequestTransport>>,
    headers: HeaderMap,
    Json(request): Json<LoginRequest>,
) -> AppResult<Response> {
    let request_is_https = transport.is_some_and(|Extension(transport)| transport.is_https);
    login_user(
        &pool,
        &store,
        &guard,
        &context,
        &headers,
        request,
        request_is_https,
    )
    .await
}

#[utoipa::path(get, path = "/api/auth/keepalive", tag = "auth", operation_id = "auth_keepalive",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, body = ApiResponse<String>, headers(("Cache-Control" = String, description = "no-store"))),
        (status = 401, description = "Session required"),
        (status = 403, description = "First password change required")
    ))]
pub async fn keepalive(_: CurrentUser) -> AppResult<impl IntoResponse> {
    let mut bytes = [0; 16];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(AppError::internal)?;
    let nonce = format!("{:032x}", u128::from_be_bytes(bytes));
    Ok((
        [(CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        ApiResponse::ok(nonce),
    ))
}

#[derive(sqlx::FromRow)]
struct LoginAccount {
    id: UserId,
    password_hash: String,
}

async fn login_user(
    pool: &PgPool,
    store: &SessionStore,
    guard: &LoginGuard,
    context: &RequestContext,
    headers: &HeaderMap,
    request: LoginRequest,
    request_is_https: bool,
) -> AppResult<Response> {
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
    let account = sqlx::query_as::<_, LoginAccount>(
        "SELECT id, password_hash FROM user_account WHERE username = $1",
    )
    .bind(&username)
    .fetch_optional(pool)
    .await
    .map_err(AppError::internal)?;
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
    let rehash_password =
        matches!(verified, VerifyOutcome::VerifiedNeedsRehash).then_some(request.password);
    let result = finish_login(
        pool,
        store,
        context.client_ip,
        account.id,
        LoginVerification::Password {
            verified_hash: &account.password_hash,
            rehash_password,
        },
        request_is_https,
    )
    .await;
    match &result {
        Ok(_) => {
            guard.clear_login_failures(&username).await?;
            event.is_success = true;
        }
        Err(AppError::Business {
            code: ErrorCode::AuthIpBlocked,
            ..
        }) => {
            event.failure_reason = Some("当前 IP 不在允许登录范围内");
        }
        Err(AppError::Business {
            code: ErrorCode::AuthAccountLocked,
            ..
        }) => {
            event.failure_reason = Some("账户已禁用或过期");
        }
        Err(_) => event.failure_reason = Some("登录失败"),
    }
    record_login_log(pool, event).await?;
    result
}

pub(crate) fn invalid_credentials() -> AppError {
    AppError::biz(ErrorCode::AuthInvalidCredentials, "用户名或密码错误")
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
    responses((status = 201, body = ApiResponse<RegisteredUserDto>),
        (status = 400, body = EmptyResponse, description = "Invalid registration fields or required student number missing"),
        (status = 403, body = EmptyResponse, description = "Registration disabled"),
        (status = 409, description = "User already exists"),
        (status = 503, body = EmptyResponse, description = "Registration policy unavailable")))]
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
    let policy = read_registration_policy(pool).await?;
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

#[utoipa::path(post, path = "/api/auth/logout", tag = "auth", responses(
    (status = 200, body = EmptyResponse),
    (status = 400, body = EmptyResponse, description = "Too many distinct Authorization cookies (>8); clear site cookies and retry")
))]
pub async fn logout(
    State(store): State<SessionStore>,
    State(config): State<SessionConfig>,
    transport: Option<Extension<RequestTransport>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let mut first_error = None;
    for token in extract_logout_credentials(&headers)? {
        if let Err(error) = store.logout(token).await {
            first_error.get_or_insert(error);
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    let request_is_https = transport.is_some_and(|Extension(transport)| transport.is_https);
    Ok((
        [(
            SET_COOKIE,
            build_clear_session_cookie(config, request_is_https),
        )],
        ApiResponse::empty(),
    )
        .into_response())
}
