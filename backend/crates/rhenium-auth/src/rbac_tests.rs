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
        perm::PROBLEM_UPDATE_ALL,
        perm::PROBLEM_TESTCASE_MANAGE,
        perm::PROBLEM_TESTCASE_MANAGE_ALL,
        perm::TAG_MANAGE,
        perm::CONTEST_VIEW,
        perm::CONTEST_VIEW_ALL,
        perm::CONTEST_CREATE,
        perm::CONTEST_UPDATE,
        perm::CONTEST_UPDATE_ALL,
        perm::SUBMISSION_VIEW_ALL,
        perm::JUDGE_REJUDGE,
        perm::MONITOR_VIEW,
        perm::MONITOR_MANAGE,
    ];
    use std::collections::BTreeSet;

    let catalog: BTreeSet<_> = seed
        .split_once("INSERT INTO permission")
        .expect("permission seed")
        .1
        .split_once("ON CONFLICT")
        .expect("catalog")
        .0
        .lines()
        .filter(|line| line.contains("TRUE)"))
        .map(|line| line.split('\'').nth(3).expect("permission code"))
        .collect();
    assert_eq!(permissions.len(), 38);
    assert_eq!(catalog.len(), 38);
    assert_eq!(catalog, permissions.into_iter().collect());
    for removed in ["'user:delete'", "'problem:delete'", "'contest:delete'"] {
        assert!(!seed.contains(removed));
    }
    assert!(seed.contains("ON CONFLICT (code) DO NOTHING"));
    assert!(seed.contains("ON CONFLICT (role_id, permission_id) DO NOTHING"));

    let bindings = seed
        .split_once("INSERT INTO role_permission (role_id, permission_id)")
        .expect("role permission insert")
        .1;
    assert!(bindings.contains(&format!("(r.code = '{}')", role::SYSADMIN)));
    assert_eq!(catalog.len(), 38, "sysadmin grant count");
    let excluded_admin = [perm::ROLE_UPDATE, perm::PERM_VIEW, perm::PERM_MANAGE];
    let excluded_editor = [
        perm::ROLE_UPDATE,
        perm::PERM_VIEW,
        perm::PERM_MANAGE,
        perm::SYSTEM_CONFIG_UPDATE,
        perm::ROLE_ASSIGN,
    ];
    let except = |excluded: &[&str]| -> BTreeSet<&str> {
        catalog
            .iter()
            .copied()
            .filter(|code| !excluded.contains(code))
            .collect()
    };
    let teacher = [
        perm::USER_VIEW_ALL,
        perm::USER_CREATE,
        perm::USER_UPDATE,
        perm::ROLE_VIEW,
        perm::ROLE_ASSIGN,
        perm::SYSTEM_CONFIG_VIEW,
        perm::PROBLEM_VIEW,
        perm::PROBLEM_VIEW_ALL,
        perm::PROBLEM_CREATE,
        perm::PROBLEM_UPDATE,
        perm::PROBLEM_TESTCASE_MANAGE,
        perm::TAG_MANAGE,
        perm::CONTEST_VIEW,
        perm::CONTEST_VIEW_ALL,
        perm::CONTEST_CREATE,
        perm::CONTEST_UPDATE,
        perm::SUBMISSION_VIEW_ALL,
        perm::JUDGE_REJUDGE,
        perm::NOTICE_VIEW,
        perm::ISSUE_VIEW_ALL,
        perm::ISSUE_MANAGE,
    ];
    let collaborator = [
        perm::PROBLEM_VIEW,
        perm::PROBLEM_VIEW_ALL,
        perm::CONTEST_VIEW,
        perm::CONTEST_VIEW_ALL,
        perm::CONTEST_UPDATE,
        perm::SUBMISSION_VIEW_ALL,
        perm::NOTICE_VIEW,
        perm::ISSUE_VIEW_ALL,
        perm::SYSTEM_CONFIG_VIEW,
    ];
    let user = [
        perm::USER_UPDATE_NICKNAME,
        perm::PROBLEM_VIEW,
        perm::CONTEST_VIEW,
        perm::NOTICE_VIEW,
    ];
    for (code, count, expected) in [
        (role::ADMIN, 35, except(&excluded_admin)),
        (role::PROBLEM_EDITOR, 33, except(&excluded_editor)),
        (role::TEACHER, 21, teacher.into_iter().collect()),
        (role::COLLABORATOR, 9, collaborator.into_iter().collect()),
        (role::USER, 4, user.into_iter().collect()),
    ] {
        let grants = bindings
            .split_once(&format!("r.code = '{code}' AND p.code IN ("))
            .expect("role binding")
            .1
            .split_once("))")
            .expect("grant list")
            .0;
        let granted: Vec<_> = grants.split('\'').skip(1).step_by(2).collect();
        assert_eq!(granted.len(), count, "{code}");
        assert_eq!(
            granted.into_iter().collect::<BTreeSet<_>>(),
            expected,
            "{code}"
        );
    }
}

#[test]
fn monitor_view_does_not_grant_monitor_manage() {
    let viewer = session(1, &[role::ADMIN], &[perm::MONITOR_VIEW]);
    assert!(PolicyGuard::require_permission(&viewer, perm::MONITOR_VIEW).is_ok());
    assert!(PolicyGuard::require_permission(&viewer, perm::MONITOR_MANAGE).is_err());
}

fn session(user_id: i64, roles: &[&str], perms: &[&str]) -> AuthSession {
    AuthSession {
        login_ip: None,
        login_at: None,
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
    assert!(
        PolicyGuard::require_owner_or_permission(&override_user, owner, perm::USER_VIEW_ALL)
            .is_ok()
    );
    assert!(PolicyGuard::require_owner_or_permission(&admin, owner, perm::USER_VIEW_ALL).is_ok());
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
