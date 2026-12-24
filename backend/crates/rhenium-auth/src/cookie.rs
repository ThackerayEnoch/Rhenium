use axum::http::HeaderValue;
use rhenium_core::{AppError, AppResult};
use rhenium_infra::config::SessionConfig;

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
