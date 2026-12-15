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
    pub const PROBLEM_UPDATE_ALL: &str = "problem:update:all";
    pub const PROBLEM_TESTCASE_MANAGE: &str = "problem:testcase:manage";
    pub const PROBLEM_TESTCASE_MANAGE_ALL: &str = "problem:testcase:manage:all";
    pub const TAG_MANAGE: &str = "tag:manage";
    pub const CONTEST_VIEW: &str = "contest:view";
    pub const CONTEST_VIEW_ALL: &str = "contest:view:all";
    pub const CONTEST_CREATE: &str = "contest:create";
    pub const CONTEST_UPDATE: &str = "contest:update";
    pub const CONTEST_UPDATE_ALL: &str = "contest:update:all";
    pub const SUBMISSION_VIEW_ALL: &str = "submission:view:all";
    pub const JUDGE_REJUDGE: &str = "judge:rejudge";
    pub const MONITOR_VIEW: &str = "monitor:view";
    pub const MONITOR_MANAGE: &str = "monitor:manage";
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
#[path = "rbac_tests.rs"]
mod rbac_tests;
