use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};

pub mod role {
    pub const SYSADMIN: &str = "sysadmin";
    pub const ADMIN: &str = "admin";
    pub const PROBLEM_EDITOR: &str = "problem_editor";
    pub const TEACHER: &str = "teacher";
    pub const COLLABORATOR: &str = "collaborator";
    pub const USER: &str = "user";
}

pub mod perm {
    pub const USER_VIEW_ALL: &str = "user:view:all";
    pub const USER_CREATE: &str = "user:create";
    pub const USER_UPDATE: &str = "user:update";
    pub const USER_UPDATE_NICKNAME: &str = "user:update:nickname";
    pub const USER_DELETE: &str = "user:delete";
    pub const ROLE_VIEW: &str = "role:view";
    pub const ROLE_VIEW_ALL: &str = "role:view:all";
    pub const ROLE_UPDATE: &str = "role:update";
    pub const ROLE_ASSIGN: &str = "role:assign";
    pub const PERM_VIEW: &str = "perm:view";
    pub const PERM_MANAGE: &str = "perm:manage";
    pub const ONLINE_VIEW: &str = "online:view";
    pub const ONLINE_DELETE: &str = "online:delete";
    pub const LOGIN_LOG_VIEW: &str = "login_log:view";
    pub const WHITELIST_VIEW: &str = "whitelist:view";
    pub const WHITELIST_MANAGE: &str = "whitelist:manage";
    pub const NOTICE_VIEW: &str = "notice:view";
    pub const NOTICE_MANAGE: &str = "notice:manage";
    pub const ISSUE_VIEW_ALL: &str = "issue:view:all";
    pub const ISSUE_MANAGE: &str = "issue:manage";
    pub const SYSTEM_CONFIG_VIEW: &str = "system_config:view";
    pub const SYSTEM_CONFIG_UPDATE: &str = "system_config:update";
    pub const PROBLEM_VIEW: &str = "problem:view";
    pub const PROBLEM_VIEW_ALL: &str = "problem:view:all";
    pub const PROBLEM_CREATE: &str = "problem:create";
    pub const PROBLEM_UPDATE: &str = "problem:update";
    pub const PROBLEM_DELETE: &str = "problem:delete";
    pub const PROBLEM_TESTCASE_MANAGE: &str = "problem:testcase:manage";
    pub const TAG_MANAGE: &str = "tag:manage";
    pub const CONTEST_VIEW: &str = "contest:view";
    pub const CONTEST_VIEW_ALL: &str = "contest:view:all";
    pub const CONTEST_CREATE: &str = "contest:create";
    pub const CONTEST_UPDATE: &str = "contest:update";
    pub const CONTEST_DELETE: &str = "contest:delete";
    pub const SUBMISSION_VIEW_ALL: &str = "submission:view:all";
    pub const JUDGE_REJUDGE: &str = "judge:rejudge";
    pub const MONITOR_VIEW: &str = "monitor:view";
}

pub struct PolicyGuard;

impl PolicyGuard {
    pub fn is_sysadmin(session: &crate::AuthSession) -> bool {
        session.roles.iter().any(|value| value == role::SYSADMIN)
    }

    pub fn has_role(session: &crate::AuthSession, required: &str) -> bool {
        !required.is_empty()
            && (Self::is_sysadmin(session) || session.roles.iter().any(|value| value == required))
    }

    pub fn has_permission(session: &crate::AuthSession, required: &str) -> bool {
        !required.is_empty()
            && (Self::is_sysadmin(session) || session.perms.iter().any(|value| value == required))
    }

    pub fn has_permission_prefix(session: &crate::AuthSession, prefix: &str) -> bool {
        !prefix.is_empty()
            && (Self::is_sysadmin(session)
                || session.perms.iter().any(|value| {
                    value == prefix
                        || value
                            .strip_prefix(prefix)
                            .is_some_and(|suffix| suffix.starts_with(':'))
                }))
    }

    pub fn require_role(session: &crate::AuthSession, required: &str) -> AppResult<()> {
        if Self::has_role(session, required) {
            Ok(())
        } else {
            Err(forbidden())
        }
    }

    pub fn require_permission(session: &crate::AuthSession, required: &str) -> AppResult<()> {
        if Self::has_permission(session, required) {
            Ok(())
        } else {
            Err(forbidden())
        }
    }

    pub fn require_permission_prefix(session: &crate::AuthSession, prefix: &str) -> AppResult<()> {
        if Self::has_permission_prefix(session, prefix) {
            Ok(())
        } else {
            Err(forbidden())
        }
    }

    pub fn require_owner_or_permission(
        session: &crate::AuthSession,
        owner_id: UserId,
        override_permission: &str,
    ) -> AppResult<()> {
        if session.user_id == owner_id || Self::has_permission(session, override_permission) {
            Ok(())
        } else {
            Err(AppError::biz(
                ErrorCode::PermResourceOwnershipRequired,
                "无权操作他人资源",
            ))
        }
    }
}

fn extract_session(request: &Request) -> AppResult<&crate::AuthSession> {
    request
        .extensions()
        .get::<crate::AuthSession>()
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))
}

fn forbidden() -> AppError {
    AppError::biz(ErrorCode::PermForbidden, "无权执行此操作")
}

pub async fn require_permission_middleware(
    State(permission): State<&'static str>,
    request: Request,
    next: Next,
) -> AppResult<Response> {
    let session = extract_session(&request)?;
    PolicyGuard::require_permission(session, permission)?;
    Ok(next.run(request).await)
}

pub async fn require_permission_prefix_middleware(
    State(prefix): State<&'static str>,
    request: Request,
    next: Next,
) -> AppResult<Response> {
    let session = extract_session(&request)?;
    PolicyGuard::require_permission_prefix(session, prefix)?;
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::{perm, role, PolicyGuard};
    use crate::AuthSession;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
        middleware,
        routing::get,
        Router,
    };
    use rhenium_core::{AppError, ErrorCode, UserId};
    use tower::ServiceExt;

    #[test]
    fn rbac_seed_contains_all_declared_roles_and_permissions() {
        let seed = include_str!("../../../../db/seed/001_init_rbac_languages.sql");
        let permissions = [
            perm::USER_VIEW_ALL,
            perm::USER_CREATE,
            perm::USER_UPDATE,
            perm::USER_UPDATE_NICKNAME,
            perm::USER_DELETE,
            perm::ROLE_VIEW,
            perm::ROLE_VIEW_ALL,
            perm::ROLE_UPDATE,
            perm::ROLE_ASSIGN,
            perm::PERM_VIEW,
            perm::PERM_MANAGE,
            perm::ONLINE_VIEW,
            perm::ONLINE_DELETE,
            perm::LOGIN_LOG_VIEW,
            perm::WHITELIST_VIEW,
            perm::WHITELIST_MANAGE,
            perm::NOTICE_VIEW,
            perm::NOTICE_MANAGE,
            perm::ISSUE_VIEW_ALL,
            perm::ISSUE_MANAGE,
            perm::SYSTEM_CONFIG_VIEW,
            perm::SYSTEM_CONFIG_UPDATE,
            perm::PROBLEM_VIEW,
            perm::PROBLEM_VIEW_ALL,
            perm::PROBLEM_CREATE,
            perm::PROBLEM_UPDATE,
            perm::PROBLEM_DELETE,
            perm::PROBLEM_TESTCASE_MANAGE,
            perm::TAG_MANAGE,
            perm::CONTEST_VIEW,
            perm::CONTEST_VIEW_ALL,
            perm::CONTEST_CREATE,
            perm::CONTEST_UPDATE,
            perm::CONTEST_DELETE,
            perm::SUBMISSION_VIEW_ALL,
            perm::JUDGE_REJUDGE,
            perm::MONITOR_VIEW,
        ];
        let roles = [
            role::SYSADMIN,
            role::ADMIN,
            role::PROBLEM_EDITOR,
            role::TEACHER,
            role::COLLABORATOR,
            role::USER,
        ];

        for permission in permissions {
            assert!(
                seed.contains(&format!("'{permission}'")),
                "missing {permission}"
            );
        }
        for role in roles {
            assert!(seed.contains(&format!("'{role}'")), "missing {role}");
        }
        assert!(seed.contains("ON CONFLICT (code) DO NOTHING"));
        assert!(seed.contains("ON CONFLICT (role_id, permission_id) DO NOTHING"));
    }

    fn session(user_id: i64, roles: &[&str], perms: &[&str]) -> AuthSession {
        AuthSession {
            user_id: UserId::new(user_id).expect("positive user id"),
            username: "test".to_owned(),
            roles: roles.iter().map(|v| (*v).to_owned()).collect(),
            perms: perms.iter().map(|v| (*v).to_owned()).collect(),
        }
    }

    #[test]
    fn sysadmin_bypasses_roles_and_permissions() {
        let value = session(1, &[role::SYSADMIN], &[]);
        assert!(PolicyGuard::has_role(&value, "any-role"));
        assert!(PolicyGuard::has_permission(&value, "anything:here"));
        assert!(PolicyGuard::has_permission_prefix(&value, "anything"));
        assert!(PolicyGuard::is_sysadmin(&value));
    }

    #[test]
    fn exact_and_colon_boundary_permissions_are_enforced() {
        let value = session(1, &[role::USER], &["problem:view:all", "problem:viewer"]);
        assert!(PolicyGuard::has_permission(&value, "problem:view:all"));
        assert!(!PolicyGuard::has_permission(&value, "problem:view"));
        assert!(PolicyGuard::has_permission_prefix(&value, "problem:view"));
        let reverse_boundary = session(2, &[role::USER], &["problem:viewer"]);
        assert!(!PolicyGuard::has_permission_prefix(
            &reverse_boundary,
            "problem:view"
        ));
        assert!(!PolicyGuard::has_permission_prefix(&value, ""));
        assert!(!PolicyGuard::has_permission(&value, ""));
        assert!(!PolicyGuard::has_role(&value, ""));
    }

    #[test]
    fn owner_override_and_denial_have_expected_error() {
        let own = session(1, &[role::USER], &[]);
        let override_user = session(2, &[role::USER], &[perm::USER_VIEW_ALL]);
        let admin = session(3, &[role::SYSADMIN], &[]);
        let admin_without_override = session(4, &[role::SYSADMIN], &[]);
        let owner = UserId::new(1).expect("positive owner id");
        assert!(PolicyGuard::require_owner_or_permission(&own, owner, perm::USER_VIEW_ALL).is_ok());
        assert!(PolicyGuard::require_owner_or_permission(
            &override_user,
            owner,
            perm::USER_VIEW_ALL
        )
        .is_ok());
        assert!(
            PolicyGuard::require_owner_or_permission(&admin, owner, perm::USER_VIEW_ALL).is_ok()
        );
        let another_owner = UserId::new(2).expect("positive owner id");
        assert!(
            matches!(PolicyGuard::require_owner_or_permission(&own, another_owner, perm::USER_VIEW_ALL), Err(AppError::Business { code: ErrorCode::PermResourceOwnershipRequired, message, .. }) if message == "无权操作他人资源")
        );
        assert!(matches!(
            PolicyGuard::require_owner_or_permission(&admin_without_override, owner, ""),
            Err(AppError::Business {
                code: ErrorCode::PermResourceOwnershipRequired,
                ..
            })
        ));
    }

    async fn downstream() -> &'static str {
        "passed"
    }
    async fn assert_error_code(response: axum::response::Response, code: &str) {
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("error body reads");
        let json: serde_json::Value = serde_json::from_slice(&body).expect("error envelope parses");
        assert_eq!(json["code"], code);
    }

    async fn run_permission_middleware(
        permission: &'static str,
        auth: Option<AuthSession>,
        prefix: bool,
    ) -> axum::response::Response {
        let mut request = Request::builder()
            .uri("/")
            .body(Body::empty())
            .expect("request builds");
        if let Some(auth) = auth {
            request.extensions_mut().insert(auth);
        }
        if prefix {
            Router::new()
                .route("/", get(downstream))
                .layer(middleware::from_fn_with_state(
                    permission,
                    super::require_permission_prefix_middleware,
                ))
                .oneshot(request)
                .await
                .expect("router responds")
        } else {
            Router::new()
                .route("/", get(downstream))
                .layer(middleware::from_fn_with_state(
                    permission,
                    super::require_permission_middleware,
                ))
                .oneshot(request)
                .await
                .expect("router responds")
        }
    }

    #[tokio::test]
    async fn exact_permission_middleware_requires_session_permission() {
        let absent = run_permission_middleware(perm::MONITOR_VIEW, None, false).await;
        assert_eq!(absent.status(), StatusCode::UNAUTHORIZED);
        assert_error_code(absent, "AUTH_UNAUTHORIZED").await;
        let denied = run_permission_middleware(
            perm::MONITOR_VIEW,
            Some(session(1, &[role::USER], &[])),
            false,
        )
        .await;
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert_error_code(denied, "PERM_FORBIDDEN").await;
        let accepted = run_permission_middleware(
            perm::MONITOR_VIEW,
            Some(session(1, &[role::USER], &[perm::MONITOR_VIEW])),
            false,
        )
        .await;
        assert_eq!(accepted.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn prefix_permission_middleware_requires_session_permission() {
        let absent = run_permission_middleware("problem:view", None, true).await;
        assert_eq!(absent.status(), StatusCode::UNAUTHORIZED);
        assert_error_code(absent, "AUTH_UNAUTHORIZED").await;
        let denied = run_permission_middleware(
            "problem:view",
            Some(session(1, &[role::USER], &["problem:delete"])),
            true,
        )
        .await;
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert_error_code(denied, "PERM_FORBIDDEN").await;
        let accepted = run_permission_middleware(
            "problem:view",
            Some(session(1, &[role::USER], &["problem:view:all"])),
            true,
        )
        .await;
        assert_eq!(accepted.status(), StatusCode::OK);
    }
}
