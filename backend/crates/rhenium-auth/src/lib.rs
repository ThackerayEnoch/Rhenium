use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::middleware::Next;
use axum::response::Response;
use redis::AsyncCommands;
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct AuthSession {
    pub user_id: UserId,
    pub username: String,
    pub roles: Vec<String>,
    pub perms: Vec<String>,
}

pub async fn auth_middleware(
    State(cache): State<CacheClient>,
    mut req: Request,
    next: Next,
) -> AppResult<Response> {
    let token = extract_token(&req)
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;

    let mut conn = cache.redis_conn();
    let key = RedisKey::LoginToken(&token).as_key();
    let raw: Option<String> = conn.get(&key).await.map_err(AppError::internal)?;

    let session_json =
        raw.ok_or_else(|| AppError::biz(ErrorCode::AuthTokenExpired, "登录态已过期，请重新登录"))?;

    let session: AuthSession = serde_json::from_str(&session_json).map_err(AppError::internal)?;

    cache.renew_token_if_needed(&token, session.user_id).await?;
    req.extensions_mut().insert(session);
    Ok(next.run(req).await)
}

fn extract_token(req: &Request) -> Option<String> {
    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            let trimmed = bearer.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    if let Some(cookie_hdr) = req.headers().get(COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            if let Some(val) = part.trim().strip_prefix("Authorization=") {
                if !val.is_empty() {
                    return Some(val.to_owned());
                }
            }
        }
    }
    None
}
