use axum::Router;
use rhenium_auth::authz::{tx_check, ContestPolicy, ContestRole};
use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, RequestContext, UserId, UtcDateTime,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ContestPhase {
    Upcoming,
    Running,
    Ended,
}

impl ContestPhase {
    pub fn at(now: UtcDateTime, start: UtcDateTime, end: UtcDateTime) -> Self {
        if now < start {
            Self::Upcoming
        } else if now < end {
            Self::Running
        } else {
            Self::Ended
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Upcoming => "upcoming",
            Self::Running => "running",
            Self::Ended => "ended",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ContestAccessMode {
    Public,
    Protected,
    Private,
}

impl ContestAccessMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Protected => "protected",
            Self::Private => "private",
        }
    }

    pub(crate) fn from_db(value: &str) -> AppResult<Self> {
        match value {
            "public" => Ok(Self::Public),
            "protected" => Ok(Self::Protected),
            "private" => Ok(Self::Private),
            _ => Err(AppError::internal("unknown contest access mode")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContestStaffRole {
    FullManage,
    Collaborator,
    Viewer,
    None,
}

impl ContestStaffRole {
    pub fn resolve(actor: Option<&AuthSession>, creator_id: UserId, collaborator: bool) -> Self {
        let Some(actor) = actor else {
            return Self::None;
        };
        if PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL)
            || (actor.user_id == creator_id
                && PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE))
        {
            Self::FullManage
        } else if collaborator {
            Self::Collaborator
        } else if PolicyGuard::has_permission(actor, perm::CONTEST_VIEW_ALL) {
            Self::Viewer
        } else {
            Self::None
        }
    }

    pub fn can_edit_core(self) -> bool {
        self == Self::FullManage
    }

    pub fn can_manage(self) -> bool {
        matches!(self, Self::FullManage | Self::Collaborator)
    }

    pub(crate) fn require_view(self) -> AppResult<()> {
        require_staff_access(self != Self::None)
    }

    pub(crate) fn require_manage(self) -> AppResult<()> {
        require_staff_access(self.can_manage())
    }

    pub(crate) fn require_full_manage(self) -> AppResult<()> {
        require_staff_access(self.can_edit_core())
    }
}

fn require_staff_access(allowed: bool) -> AppResult<()> {
    if allowed {
        return Ok(());
    }
    Err(AppError::biz(
        ErrorCode::PermResourceOwnershipRequired,
        "无权管理此竞赛",
    ))
}

pub fn check_content_access(
    visible: bool,
    mode: ContestAccessMode,
    phase: ContestPhase,
    staff: ContestStaffRole,
    authenticated: bool,
    enrolled: bool,
) -> AppResult<()> {
    check_visibility(visible, staff)?;
    if staff != ContestStaffRole::None
        || (mode == ContestAccessMode::Public && phase == ContestPhase::Ended)
    {
        return Ok(());
    }
    require_enrolled(authenticated, enrolled)?;
    if phase == ContestPhase::Upcoming {
        return Err(AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始"));
    }
    Ok(())
}

pub(crate) fn check_visibility(visible: bool, staff: ContestStaffRole) -> AppResult<()> {
    if !visible && staff == ContestStaffRole::None {
        Err(contest_not_found())
    } else {
        Ok(())
    }
}

pub(crate) fn require_enrolled(authenticated: bool, enrolled: bool) -> AppResult<()> {
    if !authenticated {
        return Err(AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"));
    }
    if !enrolled {
        return Err(AppError::biz(
            ErrorCode::ContestAccessDenied,
            "尚未报名此竞赛",
        ));
    }
    Ok(())
}

pub(crate) fn contest_not_found() -> AppError {
    AppError::biz(ErrorCode::ContestNotFound, "竞赛不存在")
}

#[derive(sqlx::FromRow)]
pub(crate) struct ContestAccess {
    pub creator_id: UserId,
    pub access_mode: String,
    pub is_visible: bool,
    pub start_time: UtcDateTime,
    pub end_time: UtcDateTime,
    pub hide_admin_in_rank: bool,
    pub enrolled: bool,
    collaborator: bool,
    #[sqlx(skip)]
    cached_role: Option<ContestStaffRole>,
}

impl ContestAccess {
    pub fn phase(&self, now: UtcDateTime) -> ContestPhase {
        ContestPhase::at(now, self.start_time, self.end_time)
    }

    pub fn role(&self, actor: Option<&AuthSession>) -> ContestStaffRole {
        self.cached_role
            .unwrap_or_else(|| ContestStaffRole::resolve(actor, self.creator_id, self.collaborator))
    }

    pub fn content(&self, actor: Option<&AuthSession>, now: UtcDateTime) -> AppResult<()> {
        check_content_access(
            self.is_visible,
            ContestAccessMode::from_db(&self.access_mode)?,
            self.phase(now),
            self.role(actor),
            actor.is_some(),
            self.enrolled,
        )
    }
}

pub(crate) async fn load_access(
    conn: &mut PgConnection,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<ContestAccess> {
    sqlx::query_as(
        "SELECT c.creator_id, c.access_mode, c.is_visible, c.start_time, c.end_time, c.hide_admin_in_rank,
         EXISTS(SELECT 1 FROM contest_user cu WHERE cu.contest_id = c.id AND cu.user_id = $2) AS enrolled,
         EXISTS(SELECT 1 FROM contest_collaborator cc WHERE cc.contest_id = c.id AND cc.user_id = $2) AS collaborator
         FROM contest c WHERE c.id = $1",
    )
    .bind(id)
    .bind(actor.map(|actor| actor.user_id))
    .fetch_optional(conn)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(contest_not_found)
}

pub(crate) async fn lock_access(
    tx: &mut Transaction<'_, Postgres>,
    id: ContestId,
    actor: &AuthSession,
) -> AppResult<(ContestAccess, AuthSession)> {
    sqlx::query_scalar::<_, ContestId>("SELECT id FROM contest WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(contest_not_found)?;
    // Read the roster after acquiring the contest lock so a waiting write sees committed changes.
    let actor = tx_check::actor(tx, actor).await?;
    let access = load_access(tx, id, Some(&actor)).await?;
    Ok((access, actor))
}

pub(crate) async fn read_access(
    pool: &PgPool,
    id: ContestId,
    actor: Option<&AuthSession>,
    policy: ContestPolicy,
) -> AppResult<ContestAccess> {
    if let Some(decision) = policy.cached(actor, id).await? {
        let facts = decision.facts;
        return Ok(ContestAccess {
            creator_id: facts.creator_id,
            access_mode: facts.access_mode,
            is_visible: facts.is_visible,
            start_time: facts.start_time,
            end_time: facts.end_time,
            hide_admin_in_rank: facts.hide_admin_in_rank,
            enrolled: facts.enrolled,
            collaborator: facts.collaborator,
            cached_role: Some(match decision.role {
                ContestRole::FullManage => ContestStaffRole::FullManage,
                ContestRole::Collaborator => ContestStaffRole::Collaborator,
                ContestRole::Viewer => ContestStaffRole::Viewer,
                ContestRole::None => ContestStaffRole::None,
            }),
        });
    }
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    load_access(&mut conn, id, actor).await
}

pub(crate) fn gated_permission<S>(router: Router<S>, permission: &'static str) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn_with_state(
        permission,
        rhenium_auth::require_permission_middleware,
    ))
}

pub(crate) fn gated_permission_prefix<S>(router: Router<S>, permission: &'static str) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn_with_state(
        permission,
        rhenium_auth::require_permission_prefix_middleware,
    ))
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EmptyResponse {
    pub code: ErrorCode,
    pub message: String,
    #[schema(value_type = Option<Object>)]
    pub data: Option<()>,
    pub trace_id: String,
}

#[derive(Clone, Copy)]
pub(crate) struct Audit<'a> {
    pub actor: &'a AuthSession,
    pub context: &'a RequestContext,
}

pub(crate) async fn record_admin_operation(
    tx: &mut Transaction<'_, Postgres>,
    audit: Audit<'_>,
    op_type: &str,
    target_type: &str,
    target_id: Option<i64>,
    summary: &str,
    detail: Option<serde_json::Value>,
) -> AppResult<()> {
    sqlx::query("INSERT INTO operation_log (user_id, op_type, target_type, target_id, summary, detail, ip_address, is_success)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,TRUE)")
        .bind(audit.actor.user_id).bind(op_type).bind(target_type).bind(target_id)
        .bind(summary).bind(detail).bind(audit.context.client_ip.map(|ip| ip.to_string()))
        .execute(&mut **tx).await.map_err(AppError::internal)?;
    Ok(())
}

pub(crate) fn validation_error(message: &'static str) -> AppError {
    AppError::biz(ErrorCode::ValidationFailed, message)
}

pub(crate) fn keyword_pattern(raw: Option<&str>) -> AppResult<Option<String>> {
    Ok(rhenium_core::normalize_search_keyword(raw)?.map(|value| {
        format!(
            "%{}%",
            value
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        )
    }))
}

pub(crate) fn validate_text(value: &str, max: usize, count_chars: bool) -> AppResult<&str> {
    let trimmed = value.trim();
    let len = if count_chars {
        trimmed.chars().count()
    } else {
        value.len()
    };
    if trimmed.is_empty() || len > max || value.contains('\0') {
        return Err(validation_error("文本为空、过长或含无效字符"));
    }
    Ok(if count_chars { trimmed } else { value })
}
