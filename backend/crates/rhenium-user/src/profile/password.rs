use super::user_not_found;
use crate::auth::build_clear_session_cookie;
use crate::profile::dto::{ChangePasswordRequest, FirstPasswordRequest};
use crate::shared::EmptyResponse;
use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use rhenium_auth::{
    hash_password, validate_strong_password_with_policy, verify_password, AuthSession, CurrentUser,
    PasswordPolicyConfig, RequestTransport, SessionConfig, SessionStore, VerifyOutcome,
};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode};
use rhenium_infra::db::{bump_cache_epoch, enqueue_session_revocations, in_transaction, PgPool};

#[utoipa::path(put, path = "/api/users/me/password", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = ChangePasswordRequest,
    responses((status = 200, body = EmptyResponse), (status = 400, description = "Password mismatch or invalid new password"),
        (status = 403, body = EmptyResponse, description = "AUTH_FIRST_PASSWORD_REQUIRED for a restricted session")))]
pub async fn change_password(
    State(pool): State<PgPool>,
    State(store): State<SessionStore>,
    State(policy): State<PasswordPolicyConfig>,
    State(config): State<SessionConfig>,
    CurrentUser(session): CurrentUser,
    transport: Option<Extension<RequestTransport>>,
    Json(request): Json<ChangePasswordRequest>,
) -> AppResult<Response> {
    let epoch = replace_password(
        &pool,
        &session,
        Some(request.old_password),
        request.new_password,
        policy,
    )
    .await?;
    if let Some(epoch) = epoch {
        store
            .try_complete_session_revocation(session.user_id, epoch)
            .await;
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

#[utoipa::path(put, path = "/api/users/me/password/first", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = FirstPasswordRequest,
    responses((status = 200, body = EmptyResponse, headers(("Set-Cookie" = String, description = "Cleared after a restricted initial password change; sign in again"))),
        (status = 400, description = "Password already initialized or invalid new password"),
        (status = 401, body = EmptyResponse, description = "Missing or expired session")))]
pub async fn first_password(
    State(pool): State<PgPool>,
    State(store): State<SessionStore>,
    State(policy): State<PasswordPolicyConfig>,
    State(config): State<SessionConfig>,
    CurrentUser(session): CurrentUser,
    transport: Option<Extension<RequestTransport>>,
    Json(request): Json<FirstPasswordRequest>,
) -> AppResult<Response> {
    let epoch = replace_password(&pool, &session, None, request.new_password, policy).await?;
    if let Some(epoch) = epoch {
        store
            .try_complete_session_revocation(session.user_id, epoch)
            .await;
        let request_is_https = transport.is_some_and(|Extension(transport)| transport.is_https);
        return Ok((
            [(
                SET_COOKIE,
                build_clear_session_cookie(config, request_is_https),
            )],
            ApiResponse::empty(),
        )
            .into_response());
    }
    Ok(ApiResponse::empty().into_response())
}

async fn replace_password(
    pool: &PgPool,
    session: &AuthSession,
    old_password: Option<String>,
    new_password: String,
    policy: PasswordPolicyConfig,
) -> AppResult<Option<i64>> {
    let id = session.user_id;
    validate_strong_password_with_policy(&new_password, policy)?;
    let (stored, initialized, restricted): (String, bool, bool) = sqlx::query_as(
        "SELECT password_hash, password_initialized, must_change_initial_password FROM user_account WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(user_not_found)?;
    let first_change = old_password.is_none();
    if let Some(password) = old_password {
        if restricted {
            return Err(AppError::biz(
                ErrorCode::AuthFirstPasswordRequired,
                "请先更换初始密码",
            ));
        }
        if matches!(
            verify_password(password, stored.clone()).await?,
            VerifyOutcome::Invalid
        ) {
            return Err(password_mismatch());
        }
    } else if initialized {
        return Err(password_already_initialized());
    }
    if restricted
        && !matches!(
            verify_password(new_password.clone(), stored.clone()).await?,
            VerifyOutcome::Invalid
        )
    {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "新密码必须与初始密码不同",
        ));
    }
    let hash = hash_password(new_password).await?;
    let session = session.clone();
    in_transaction(pool, move |tx| Box::pin(async move {
        let (current, initialized, current_restriction): (String, bool, bool) =
            sqlx::query_as("SELECT password_hash, password_initialized, must_change_initial_password FROM user_account WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(AppError::internal)?
                .ok_or_else(user_not_found)?;
        rhenium_auth::authz::tx_check::actor(tx, &session).await?;
        if first_change && initialized {
            return Err(password_already_initialized());
        }
        if current != stored || current_restriction != restricted {
            return Err(password_mismatch());
        }
        sqlx::query("UPDATE user_account SET password_hash = $1, password_initialized = TRUE, must_change_initial_password = FALSE WHERE id = $2")
            .bind(hash)
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(AppError::internal)?;
        bump_cache_epoch(tx, "user_profile", id.get()).await?;
        if !first_change || restricted {
            let epoch = bump_cache_epoch(tx, "user_session", id.get()).await?;
            enqueue_session_revocations(tx, &[(id.get(), epoch)]).await?;
            Ok(Some(epoch))
        } else {
            Ok(None)
        }
    })).await
}

fn password_mismatch() -> AppError {
    AppError::biz(ErrorCode::UserPasswordMismatch, "原密码错误")
}

fn password_already_initialized() -> AppError {
    AppError::biz(ErrorCode::BadRequest, "密码已完成初始化")
}
