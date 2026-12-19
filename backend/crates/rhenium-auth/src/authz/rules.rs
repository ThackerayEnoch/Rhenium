use super::{timestamp_ms, AuthzContext};
use crate::{perm, AuthSession, PolicyGuard};
use rhenium_core::ContestId;
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::authz_read::{
    load_contest_authz, AuthzResource, ContestAuthzFacts, PgConnection,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub enum AuthzPolicyId {
    Exact(&'static str),
    Prefix(&'static str),
    Composite(CompositePolicy),
}

#[derive(Clone, Copy, Debug)]
pub enum CompositePolicy {
    ContestAdminRead,
    ContestAdminWrite,
    ContestUpload,
    ProblemUpload,
    SiteUpload,
}

impl CompositePolicy {
    fn name(self) -> &'static str {
        match self {
            Self::ContestAdminRead => "contest_admin_read",
            Self::ContestAdminWrite => "contest_admin_write",
            Self::ContestUpload => "contest_upload",
            Self::ProblemUpload => "problem_upload",
            Self::SiteUpload => "site_upload",
        }
    }

    fn allowed(self, actor: &AuthSession) -> bool {
        let exact = |permission| PolicyGuard::has_permission(actor, permission);
        let prefix = |permission| PolicyGuard::has_permission_prefix(actor, permission);
        match self {
            Self::ContestAdminRead => {
                exact(perm::CONTEST_CREATE)
                    || prefix(perm::CONTEST_UPDATE)
                    || exact(perm::CONTEST_VIEW_ALL)
            }
            Self::ContestAdminWrite | Self::ContestUpload => {
                exact(perm::CONTEST_CREATE) || prefix(perm::CONTEST_UPDATE)
            }
            Self::ProblemUpload => exact(perm::PROBLEM_CREATE) || prefix(perm::PROBLEM_UPDATE),
            Self::SiteUpload => exact(perm::NOTICE_MANAGE) || exact(perm::SYSTEM_CONFIG_UPDATE),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum CachedAuthzDecision<P> {
    Allow(P),
    Deny { code: ErrorCode, message: String },
}

impl<P> CachedAuthzDecision<P> {
    pub fn into_result(self) -> AppResult<P> {
        match self {
            Self::Allow(projection) => Ok(projection),
            Self::Deny { code, message } => Err(AppError::biz(code, message)),
        }
    }

    pub fn from_result(result: AppResult<P>) -> AppResult<Self> {
        match result {
            Ok(projection) => Ok(Self::Allow(projection)),
            Err(AppError::Business {
                code,
                message,
                details: None,
            }) if code.default_http_status().is_client_error() => Ok(Self::Deny { code, message }),
            Err(error) => Err(error),
        }
    }
}

impl AuthzPolicyId {
    pub(super) fn name(self) -> String {
        match self {
            Self::Exact(permission) => format!("rbac:exact:{permission}"),
            Self::Prefix(permission) => format!("rbac:prefix:{permission}"),
            Self::Composite(policy) => format!("rbac:comp:{}", policy.name()),
        }
    }

    pub(super) fn evaluate(self, actor: &AuthSession) -> CachedAuthzDecision<()> {
        let (allowed, message) = match self {
            Self::Exact(permission) => (
                PolicyGuard::has_permission(actor, permission),
                "无权执行此操作",
            ),
            Self::Prefix(permission) => (
                PolicyGuard::has_permission_prefix(actor, permission),
                "无权执行此操作",
            ),
            Self::Composite(policy) => {
                let message = match policy {
                    CompositePolicy::ContestUpload => "无权上传竞赛图片",
                    CompositePolicy::ProblemUpload => "无权上传题目图片",
                    CompositePolicy::SiteUpload => "无权上传站点图片",
                    CompositePolicy::ContestAdminRead | CompositePolicy::ContestAdminWrite => {
                        "无权执行此操作"
                    }
                };
                (policy.allowed(actor), message)
            }
        };
        if allowed {
            CachedAuthzDecision::Allow(())
        } else {
            CachedAuthzDecision::Deny {
                code: ErrorCode::PermForbidden,
                message: message.to_owned(),
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum ContestPolicy {
    Overview,
    ContentRead,
    Submit,
    ClarificationList,
    ClarificationCreate,
    ClarificationReply,
    StaffView,
    StaffManage,
    StaffFull,
}

impl ContestPolicy {
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "contest:overview",
            Self::ContentRead => "contest:content_read",
            Self::Submit => "contest:submit",
            Self::ClarificationList => "contest:clarify_list",
            Self::ClarificationCreate => "contest:clarify_create",
            Self::ClarificationReply => "contest:clarify_reply_role",
            Self::StaffView => "contest:staff_view",
            Self::StaffManage => "contest:staff_manage",
            Self::StaffFull => "contest:staff_full",
        }
    }

    pub async fn cached(
        self,
        actor: Option<&AuthSession>,
        id: ContestId,
    ) -> AppResult<Option<ContestDecision>> {
        AuthzContext::resource(
            actor,
            self.name(),
            AuthzResource::Contest(id),
            move |conn, actor, _, at| Box::pin(contest_decision(conn, actor, id, self, at)),
        )
        .await
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContestRole {
    FullManage,
    Collaborator,
    Viewer,
    None,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ContestDecision {
    pub role: ContestRole,
    pub facts: ContestAuthzFacts,
}

impl ContestRole {
    pub fn can_manage(&self) -> bool {
        matches!(self, Self::FullManage | Self::Collaborator)
    }
}

pub async fn contest_decision(
    conn: &mut PgConnection,
    actor: &AuthSession,
    id: ContestId,
    policy: ContestPolicy,
    at: i64,
) -> AppResult<ContestDecision> {
    let facts = load_contest_authz(conn, id, actor.user_id)
        .await?
        .ok_or_else(|| AppError::biz(ErrorCode::ContestNotFound, "竞赛不存在"))?;
    evaluate_contest(actor, facts, policy, at)
}

fn evaluate_contest(
    actor: &AuthSession,
    facts: ContestAuthzFacts,
    policy: ContestPolicy,
    at: i64,
) -> AppResult<ContestDecision> {
    let role = if PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL)
        || (actor.user_id == facts.creator_id
            && PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE))
    {
        ContestRole::FullManage
    } else if facts.collaborator {
        ContestRole::Collaborator
    } else if PolicyGuard::has_permission(actor, perm::CONTEST_VIEW_ALL) {
        ContestRole::Viewer
    } else {
        ContestRole::None
    };
    let staff = role != ContestRole::None;
    let ended = at >= timestamp_ms(facts.end_time);
    let upcoming = at < timestamp_ms(facts.start_time);
    let not_started = || AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始");
    let ended_error = || AppError::biz(ErrorCode::ContestEnded, "竞赛已结束");
    let require_enrolled = || {
        if facts.enrolled {
            Ok(())
        } else {
            Err(AppError::biz(
                ErrorCode::ContestAccessDenied,
                "尚未报名此竞赛",
            ))
        }
    };
    match policy {
        ContestPolicy::StaffView | ContestPolicy::StaffManage | ContestPolicy::StaffFull => {
            let allowed = match policy {
                ContestPolicy::StaffView => staff,
                ContestPolicy::StaffManage => role.can_manage(),
                _ => role == ContestRole::FullManage,
            };
            if !allowed {
                return Err(AppError::biz(
                    ErrorCode::PermResourceOwnershipRequired,
                    "无权管理此竞赛",
                ));
            }
            return Ok(ContestDecision { role, facts });
        }
        _ if !facts.is_visible && !staff => {
            return Err(AppError::biz(ErrorCode::ContestNotFound, "竞赛不存在"));
        }
        _ => {}
    }
    match policy {
        ContestPolicy::Overview if !staff && facts.access_mode == "private" => {
            require_enrolled()?;
        }
        ContestPolicy::ContentRead | ContestPolicy::ClarificationList if !staff => {
            if facts.access_mode != "public" || !ended {
                require_enrolled()?;
                if upcoming {
                    return Err(not_started());
                }
            }
            if matches!(policy, ContestPolicy::ClarificationList) {
                require_enrolled()?;
            }
        }
        ContestPolicy::ClarificationCreate => {
            require_enrolled()?;
            if ended {
                return Err(ended_error());
            }
            if upcoming {
                return Err(not_started());
            }
        }
        ContestPolicy::Submit => {
            if ended {
                return Err(ended_error());
            }
            if !role.can_manage() {
                require_enrolled()?;
                if upcoming {
                    return Err(not_started());
                }
            }
        }
        // Thread ownership, closed status and the phase check are ordered inside
        // the reply transaction.
        _ => {}
    }
    Ok(ContestDecision { role, facts })
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
