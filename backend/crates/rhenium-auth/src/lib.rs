use rhenium_core::UserId;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[doc(hidden)]
pub use ts_rs;

pub mod authz;
mod cookie;
pub mod login_guard;
pub mod middleware;
pub mod password;
pub mod rbac;
pub mod session;
mod session_epoch;

pub use cookie::{build_clear_session_cookie, build_session_cookie};
pub use login_guard::LoginGuard;
pub use middleware::{
    auth_middleware, extract_logout_credentials, optional_auth_middleware, require_auth_middleware,
    AuthenticatedUserId, CurrentUser, OptionalUser,
};
pub use password::{
    hash_password, hash_password_with_permit, validate_strong_password,
    validate_strong_password_with_policy, verify_password, VerifyOutcome,
};
pub use rbac::{
    perm, require_permission_middleware, require_permission_prefix_middleware, role, PolicyGuard,
};
pub use rhenium_infra::config::{
    AuthConfig, LoginGuardConfig, PasswordPolicyConfig, SessionConfig, SessionCookieSecure,
};
pub use session::{
    is_privileged_online_session, IssuedSession, OnlineSessionEntry, OnlineSessionPage,
    SessionStore,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestTransport {
    pub is_https: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct AuthSession {
    pub user_id: UserId,
    pub username: String,
    pub roles: Vec<String>,
    pub perms: Vec<String>,
    #[serde(default)]
    pub login_ip: Option<String>,
    #[serde(default)]
    pub login_at: Option<i64>,
}
