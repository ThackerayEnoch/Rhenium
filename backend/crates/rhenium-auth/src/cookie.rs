use axum::http::HeaderValue;
use rhenium_core::{AppError, AppResult};
use rhenium_infra::config::SessionConfig;

pub fn build_session_cookie(
    token: &str,
    config: SessionConfig,
    request_is_https: bool,
) -> AppResult<HeaderValue> {
    let secure = if config.cookie_secure.is_secure(request_is_https) {
        "; Secure"
    } else {
        ""
    };
    HeaderValue::from_str(&format!(
        "Authorization={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{secure}",
        config.token_ttl_secs
    ))
    .map_err(AppError::internal)
}

pub fn build_clear_session_cookie(config: SessionConfig, request_is_https: bool) -> HeaderValue {
    if config.cookie_secure.is_secure(request_is_https) {
        HeaderValue::from_static(
            "Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0; Secure",
        )
    } else {
        HeaderValue::from_static("Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionCookieSecure::{Always, Auto, Never};

    #[test]
    fn issue_and_clear_cookies_honor_mode_and_transport() {
        for (cookie_secure, https, secure) in [
            (Always, false, true),
            (Always, true, true),
            (Never, false, false),
            (Never, true, false),
            (Auto, false, false),
            (Auto, true, true),
        ] {
            let config = SessionConfig {
                cookie_secure,
                token_ttl_secs: 7200,
                ..SessionConfig::default()
            };
            let suffix = if secure { "; Secure" } else { "" };
            assert_eq!(
                build_session_cookie("token", config, https).unwrap(),
                format!(
                    "Authorization=token; HttpOnly; SameSite=Lax; Path=/; Max-Age=7200{suffix}"
                )
            );
            assert_eq!(
                build_clear_session_cookie(config, https),
                format!("Authorization=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{suffix}")
            );
        }
        assert!(build_session_cookie("bad\r\nvalue", SessionConfig::default(), false).is_err());
    }
}
