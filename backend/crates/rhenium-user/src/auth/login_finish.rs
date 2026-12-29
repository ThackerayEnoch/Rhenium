use super::{dto::LoginUserDto, invalid_credentials};
use crate::ip_policy::{
    evaluate_ip_login_policy, ip_blocked, load_strategy_snapshot, IpCidr, UserIpStrategyRecord,
};
use crate::legacy_hustoj::ensure_local_match;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use rhenium_auth::{build_session_cookie, hash_password, AuthSession, SessionStore};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode, UserId, UtcDateTime};
use rhenium_infra::db::{load_cache_epochs, PgPool};
use std::net::IpAddr;

#[derive(sqlx::FromRow)]
struct LoginState {
    username: String,
    nickname: String,
    is_disabled: bool,
    expire_at: Option<UtcDateTime>,
    password_hash: String,
    password_initialized: bool,
    must_change_initial_password: bool,
}

pub(crate) enum LoginVerification<'a> {
    Password {
        verified_hash: &'a str,
        rehash_password: Option<String>,
    },
    LegacyBinding,
    LegacyUsername(&'a str),
}

pub(crate) async fn finish_login(
    pool: &PgPool,
    store: &SessionStore,
    client_ip: Option<IpAddr>,
    id: UserId,
    verification: LoginVerification<'_>,
    request_is_https: bool,
) -> AppResult<Response> {
    let now = UtcDateTime::now();
    let (strategy, whitelist) = load_ip_policy(pool, id, now).await?;
    let ip_result = match client_ip {
        Some(ip) => evaluate_ip_login_policy(ip, now, strategy.as_ref(), &whitelist),
        None if strategy
            .as_ref()
            .is_some_and(|strategy| strategy.restricts_missing_ip(now)) =>
        {
            Err(ip_blocked())
        }
        None => Ok(()),
    };
    ip_result?;
    let (verified_password_hash, upgraded_hash, legacy_identity) = match verification {
        LoginVerification::Password {
            verified_hash,
            rehash_password,
        } => {
            let upgraded_hash = match rehash_password {
                Some(password) => Some(hash_password(password).await?),
                None => None,
            };
            (Some(verified_hash), upgraded_hash, None)
        }
        LoginVerification::LegacyBinding => (None, None, None),
        LoginVerification::LegacyUsername(identity) => (None, None, Some(identity)),
    };
    let mut transaction = pool.begin().await.map_err(AppError::internal)?;
    let account = sqlx::query_as::<_, LoginState>(
        "SELECT username, nickname, is_disabled, expire_at, password_hash, password_initialized, must_change_initial_password FROM user_account WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(invalid_credentials)?;
    if let Some(identity) = legacy_identity {
        // Role assignment takes the same account lock before changing membership.
        if let Err(error) = ensure_local_match(&mut *transaction, id, identity).await {
            transaction.rollback().await.map_err(AppError::internal)?;
            return Err(error);
        }
    }
    let now = UtcDateTime::now();
    if account.is_disabled || account.expire_at.is_some_and(|expiry| expiry <= now) {
        transaction.rollback().await.map_err(AppError::internal)?;
        return Err(AppError::biz(
            ErrorCode::AuthAccountLocked,
            "账户已禁用或过期",
        ));
    }
    if verified_password_hash.is_some_and(|hash| hash != account.password_hash) {
        transaction.rollback().await.map_err(AppError::internal)?;
        return Err(invalid_credentials());
    }
    if let Some(hash) = upgraded_hash {
        sqlx::query("UPDATE user_account SET password_hash=$1 WHERE id=$2")
            .bind(hash)
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(AppError::internal)?;
    }
    let roles: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(array_agg(r.code ORDER BY r.code), ARRAY[]::text[]) FROM user_role ur JOIN role r ON r.id=ur.role_id AND r.is_enabled=TRUE WHERE ur.user_id=$1",
    )
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(AppError::internal)?;
    let perms: Vec<String> = sqlx::query_scalar(
        "SELECT COALESCE(array_agg(DISTINCT p.code ORDER BY p.code), ARRAY[]::text[]) FROM user_role ur JOIN role r ON r.id=ur.role_id AND r.is_enabled=TRUE JOIN role_permission rp ON rp.role_id=r.id JOIN permission p ON p.id=rp.permission_id AND p.is_enabled=TRUE WHERE ur.user_id=$1",
    )
    .bind(id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(AppError::internal)?;
    let session_epoch =
        load_cache_epochs(&mut *transaction, &[("user_session", id.get())]).await?[0];
    transaction.commit().await.map_err(AppError::internal)?;
    let session = AuthSession {
        user_id: id,
        username: account.username.clone(),
        roles: roles.clone(),
        perms: perms.clone(),
        login_ip: client_ip.map(|ip| ip.to_string()),
        login_at: Some(now.unix_timestamp()),
    };
    let issued = store.issue_with_epoch(&session, session_epoch).await?;
    let post_issue_epoch = store.authoritative_user_epoch(id).await?;
    if post_issue_epoch > session_epoch {
        store
            .try_complete_session_revocation(id, post_issue_epoch)
            .await;
        return Err(AppError::biz(
            ErrorCode::AuthTokenExpired,
            "登录状态已更新，请重新登录",
        ));
    }

    let restricted = account.must_change_initial_password;
    Ok((
        [(
            SET_COOKIE,
            build_session_cookie(&issued.token, store.config(), request_is_https)?,
        )],
        ApiResponse::ok(LoginUserDto {
            id,
            username: account.username,
            nickname: account.nickname,
            roles: if restricted { Vec::new() } else { roles },
            perms: if restricted { Vec::new() } else { perms },
            password_initialized: account.password_initialized,
            first_password_required: restricted.then_some(true),
        }),
    )
        .into_response())
}

async fn load_ip_policy(
    pool: &PgPool,
    id: UserId,
    now: UtcDateTime,
) -> AppResult<(Option<UserIpStrategyRecord>, Vec<IpCidr>)> {
    let Some(snapshot) = load_strategy_snapshot(pool, id).await? else {
        return Ok((None, Vec::new()));
    };
    if snapshot.updated_at.is_none() {
        return Ok((None, Vec::new()));
    }
    let strategy = snapshot.policy()?;
    let whitelist = if strategy.is_live(now) {
        snapshot
            .whitelist
            .iter()
            .map(|raw| {
                IpCidr::parse_canonical(raw)
                    .map_err(|_| AppError::internal("invalid stored IP CIDR"))
            })
            .collect::<AppResult<_>>()?
    } else {
        Vec::new()
    };
    Ok((Some(strategy), whitelist))
}
