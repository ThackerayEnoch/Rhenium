use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, JudgeStatus, UserId, UtcDateTime};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::db::bump_cache_epochs_batch;
use sqlx::{PgConnection, Postgres, Transaction};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        if can_manage_contest(actor, creator_id) {
            Self::FullManage
        } else if collaborator {
            Self::Collaborator
        } else if PolicyGuard::has_permission(actor, perm::CONTEST_VIEW_ALL) {
            Self::Viewer
        } else {
            Self::None
        }
    }
}

pub(crate) fn can_manage_contest(actor: &AuthSession, creator_id: UserId) -> bool {
    PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL)
        || (actor.user_id == creator_id && PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE))
}

pub fn check_contest_access(
    visible: bool,
    public: bool,
    phase: ContestPhase,
    staff: ContestStaffRole,
    authenticated: bool,
    enrolled: bool,
) -> AppResult<()> {
    check_contest_visibility(visible, staff)?;
    if staff != ContestStaffRole::None || (public && phase == ContestPhase::Ended) {
        return Ok(());
    }
    if !authenticated {
        return Err(auth_required());
    }
    if !enrolled {
        return Err(contest_enrollment_required());
    }
    if phase == ContestPhase::Upcoming {
        return Err(contest_not_started());
    }
    Ok(())
}

pub(crate) fn check_contest_visibility(visible: bool, staff: ContestStaffRole) -> AppResult<()> {
    if visible || staff != ContestStaffRole::None {
        return Ok(());
    }
    Err(contest_not_found())
}

pub(crate) fn contest_not_found() -> AppError {
    AppError::biz(ErrorCode::ContestNotFound, "竞赛不存在")
}

pub(crate) fn contest_enrollment_required() -> AppError {
    AppError::biz(ErrorCode::ContestAccessDenied, "尚未报名此竞赛")
}

pub(crate) fn contest_not_started() -> AppError {
    AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始")
}

pub(crate) fn auth_required() -> AppError {
    AppError::biz(ErrorCode::AuthUnauthorized, "请先登录")
}

pub(crate) fn submission_not_found() -> AppError {
    AppError::biz(ErrorCode::SubmissionNotFound, "提交不存在")
}

pub(crate) fn problem_not_found() -> AppError {
    AppError::biz(ErrorCode::ProblemNotFound, "题目不存在")
}

pub(crate) fn problem_hidden() -> AppError {
    AppError::biz(ErrorCode::ProblemHidden, "题目未公开")
}

pub(crate) fn decode_status(status: i16) -> AppResult<JudgeStatus> {
    JudgeStatus::from_i16(status).ok_or_else(|| AppError::internal("unknown submission status"))
}

#[derive(sqlx::FromRow)]
pub(crate) struct ContestAccess {
    creator_id: UserId,
    public: bool,
    pub visible: bool,
    start_time: UtcDateTime,
    end_time: UtcDateTime,
    pub enrolled: bool,
    collaborator: bool,
}

impl ContestAccess {
    pub fn phase(&self) -> ContestPhase {
        ContestPhase::at(UtcDateTime::now(), self.start_time, self.end_time)
    }

    pub fn role(&self, actor: Option<&AuthSession>) -> ContestStaffRole {
        ContestStaffRole::resolve(actor, self.creator_id, self.collaborator)
    }

    pub fn check_content(&self, actor: Option<&AuthSession>) -> AppResult<()> {
        check_contest_access(
            self.visible,
            self.public,
            self.phase(),
            self.role(actor),
            actor.is_some(),
            self.enrolled,
        )
    }
}

pub(crate) async fn load_contest_access(
    conn: &mut PgConnection,
    contest: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<ContestAccess> {
    sqlx::query_as(
        "SELECT c.creator_id, c.access_mode = 'public' AS public, c.is_visible AS visible,
                c.start_time, c.end_time,
                EXISTS (SELECT 1 FROM contest_user WHERE contest_id = c.id AND user_id = $2) AS enrolled,
                EXISTS (SELECT 1 FROM contest_collaborator WHERE contest_id = c.id AND user_id = $2) AS collaborator
           FROM contest c WHERE c.id = $1",
    )
    .bind(contest)
    .bind(actor.map(|actor| actor.user_id))
    .fetch_optional(conn)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(contest_not_found)
}

pub(crate) fn can_view_all(actor: Option<&AuthSession>) -> bool {
    actor.is_some_and(|actor| PolicyGuard::has_permission(actor, perm::SUBMISSION_VIEW_ALL))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailVisibility {
    pub code: bool,
    pub cases: bool,
    pub error: bool,
}

pub fn resolve_detail_visibility(
    is_author: bool,
    view_all: bool,
    problem_flags: (bool, bool),
    contest_flags: Option<(bool, bool)>,
) -> DetailVisibility {
    let (code_share, open_case_result) = contest_flags.unwrap_or(problem_flags);
    DetailVisibility {
        code: is_author || view_all || code_share,
        cases: view_all || open_case_result,
        error: is_author || view_all,
    }
}

pub(crate) async fn invalidate_statistics(
    cache: &CacheClient,
    users: impl IntoIterator<Item = UserId>,
    contests: impl IntoIterator<Item = ContestId>,
) {
    let keys: Vec<_> = users
        .into_iter()
        .flat_map(|user| [RedisKey::UserStats(user), RedisKey::UserProfile(user)])
        .chain(contests.into_iter().map(RedisKey::ContestRank))
        .collect();
    cache.invalidate_many(&keys).await;
}

pub(crate) async fn bump_statistics_epochs(
    tx: &mut Transaction<'_, Postgres>,
    users: &[UserId],
    contests: &[ContestId],
) -> AppResult<()> {
    let mut user_ids: Vec<_> = users.iter().map(|user| user.get()).collect();
    user_ids.sort_unstable();
    user_ids.dedup();
    let mut contest_ids: Vec<_> = contests.iter().map(|contest| contest.get()).collect();
    contest_ids.sort_unstable();
    contest_ids.dedup();
    bump_cache_epochs_batch(tx, "user_profile", &user_ids).await?;
    bump_cache_epochs_batch(tx, "contest_rank", &contest_ids).await?;
    Ok(())
}

// Lock in the same order for rejudge recomputation and terminal-result increments.
pub(crate) async fn lock_statistics_inputs(
    tx: &mut Transaction<'_, Postgres>,
    problems: &[rhenium_core::ProblemId],
    users: &[UserId],
) -> AppResult<()> {
    sqlx::query("SELECT id FROM problem WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE")
        .bind(problems)
        .execute(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    sqlx::query("SELECT id FROM user_account WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE")
        .bind(users)
        .execute(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    Ok(())
}

pub(crate) async fn record_admin_operation(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthSession,
    context: &rhenium_core::RequestContext,
    target_type: &str,
    target_id: Option<i64>,
    detail: serde_json::Value,
) -> AppResult<()> {
    sqlx::query("INSERT INTO operation_log (user_id, op_type, target_type, target_id, summary, detail, ip_address, is_success)
                 VALUES ($1,'REJUDGE',$2,$3,'重判提交',$4,$5,TRUE)")
        .bind(actor.user_id).bind(target_type).bind(target_id).bind(detail)
        .bind(context.client_ip.map(|ip| ip.to_string()))
        .execute(&mut **tx).await.map_err(AppError::internal)?;
    Ok(())
}
