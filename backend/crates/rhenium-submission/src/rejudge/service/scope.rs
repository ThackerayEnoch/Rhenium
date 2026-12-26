use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, UserId};
use rhenium_infra::cache::CacheClient;
use sqlx::PgConnection;

use super::{stuck, Target, MAX_REJUDGE_BATCH};
use crate::rejudge::RejudgeScope;
use crate::shared::{
    can_manage_contest, contest_not_found, problem_not_found, submission_not_found,
};

pub(super) fn audit_target(scope: &RejudgeScope) -> (&'static str, Option<i64>) {
    match scope {
        RejudgeScope::Submission { submit_id } => ("submission", Some(submit_id.get())),
        RejudgeScope::Problem { problem_id, .. } => ("problem", Some(problem_id.get())),
        RejudgeScope::Contest { contest_id } => ("contest", Some(contest_id.get())),
        RejudgeScope::ContestProblem { contest_id, .. } => {
            ("contest_problem", Some(contest_id.get()))
        }
        RejudgeScope::Stuck { .. } => ("stuck_submissions", None),
    }
}

pub(super) async fn lock_targets(
    conn: &mut PgConnection,
    cache: &CacheClient,
    actor: &AuthSession,
    scope: &RejudgeScope,
) -> AppResult<Vec<Target>> {
    let (submission, problem, contest, practice_only) = match *scope {
        RejudgeScope::Submission { submit_id } => (Some(submit_id), None, None, false),
        RejudgeScope::Problem {
            problem_id,
            include_contest,
        } => {
            if !can_manage_problem(conn, actor, problem_id).await?
                || (include_contest
                    && !PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL))
            {
                return Err(forbidden());
            }
            (None, Some(problem_id), None, !include_contest)
        }
        RejudgeScope::Contest { contest_id } => {
            if !can_manage_contest(actor, contest_owner(conn, contest_id).await?) {
                return Err(forbidden());
            }
            (None, None, Some(contest_id), false)
        }
        RejudgeScope::ContestProblem {
            contest_id,
            problem_id,
        } => {
            if !can_manage_contest(actor, contest_owner(conn, contest_id).await?) {
                return Err(forbidden());
            }
            let bound: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM contest_problem WHERE contest_id = $1 AND problem_id = $2)",
            )
            .bind(contest_id)
            .bind(problem_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(AppError::internal)?;
            if !bound {
                return Err(problem_not_found());
            }
            (None, Some(problem_id), Some(contest_id), false)
        }
        RejudgeScope::Stuck { threshold_secs } => {
            require_global_rejudge(actor)?;
            return stuck::lock_targets(conn, cache, stuck::threshold(threshold_secs)?).await;
        }
    };
    let targets: Vec<Target> = sqlx::query_as(
        "SELECT id, user_id, problem_id, contest_id, language_id, code, judge_version
           FROM submission WHERE ($1::bigint IS NULL OR id = $1)
            AND ($2::bigint IS NULL OR problem_id = $2) AND ($3::bigint IS NULL OR contest_id = $3)
            AND (NOT $4 OR contest_id IS NULL) ORDER BY id LIMIT $5 FOR UPDATE",
    )
    .bind(submission)
    .bind(problem)
    .bind(contest)
    .bind(practice_only)
    .bind(i64::try_from(MAX_REJUDGE_BATCH + 1).map_err(AppError::internal)?)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    if submission.is_some() {
        let row = targets.first().ok_or_else(submission_not_found)?;
        let allowed = match row.contest_id {
            Some(contest) => can_manage_contest(actor, contest_owner(conn, contest).await?),
            None => can_manage_problem(conn, actor, row.problem_id).await?,
        };
        if !allowed {
            return Err(forbidden());
        }
    }
    Ok(targets)
}

pub(super) async fn check_scope(
    conn: &mut PgConnection,
    actor: &AuthSession,
    scope: &RejudgeScope,
    first: Option<&Target>,
) -> AppResult<()> {
    let allowed = match *scope {
        RejudgeScope::Submission { .. } => {
            let target = first.ok_or_else(submission_not_found)?;
            match target.contest_id {
                Some(id) => can_manage_contest(actor, contest_owner(conn, id).await?),
                None => can_manage_problem(conn, actor, target.problem_id).await?,
            }
        }
        RejudgeScope::Problem {
            problem_id,
            include_contest,
        } => {
            can_manage_problem(conn, actor, problem_id).await?
                && (!include_contest
                    || PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL))
        }
        RejudgeScope::Contest { contest_id } | RejudgeScope::ContestProblem { contest_id, .. } => {
            can_manage_contest(actor, contest_owner(conn, contest_id).await?)
        }
        RejudgeScope::Stuck { .. } => return require_global_rejudge(actor),
    };
    if allowed {
        Ok(())
    } else {
        Err(forbidden())
    }
}

fn require_global_rejudge(actor: &AuthSession) -> AppResult<()> {
    if PolicyGuard::has_permission(actor, perm::PROBLEM_UPDATE_ALL)
        && PolicyGuard::has_permission(actor, perm::CONTEST_UPDATE_ALL)
    {
        Ok(())
    } else {
        Err(forbidden())
    }
}

async fn can_manage_problem(
    conn: &mut PgConnection,
    actor: &AuthSession,
    id: ProblemId,
) -> AppResult<bool> {
    let owner: UserId = sqlx::query_scalar("SELECT created_by FROM problem WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(problem_not_found)?;
    Ok(PolicyGuard::has_permission(actor, perm::PROBLEM_UPDATE_ALL)
        || (owner == actor.user_id && PolicyGuard::has_permission(actor, perm::PROBLEM_UPDATE)))
}

async fn contest_owner(conn: &mut PgConnection, id: ContestId) -> AppResult<UserId> {
    sqlx::query_scalar("SELECT creator_id FROM contest WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(contest_not_found)
}

fn forbidden() -> AppError {
    AppError::biz(ErrorCode::PermForbidden, "无权重判此范围内的提交")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuck_rejudge_requires_both_global_permissions_with_sysadmin_bypass() {
        let mut actor = AuthSession {
            user_id: UserId::new(1).unwrap(),
            username: "staff".into(),
            roles: vec!["teacher".into()],
            perms: [
                perm::JUDGE_REJUDGE,
                perm::PROBLEM_UPDATE,
                perm::CONTEST_UPDATE,
            ]
            .map(str::to_owned)
            .to_vec(),
            login_ip: None,
            login_at: None,
        };
        assert!(matches!(
            require_global_rejudge(&actor),
            Err(AppError::Business {
                code: ErrorCode::PermForbidden,
                ..
            })
        ));
        actor.perms.push(perm::PROBLEM_UPDATE_ALL.into());
        assert!(require_global_rejudge(&actor).is_err());
        actor
            .perms
            .retain(|permission| permission != perm::PROBLEM_UPDATE_ALL);
        actor.perms.push(perm::CONTEST_UPDATE_ALL.into());
        assert!(require_global_rejudge(&actor).is_err());
        actor.roles = vec!["admin".into()];
        actor.perms.push(perm::PROBLEM_UPDATE_ALL.into());
        assert!(require_global_rejudge(&actor).is_ok());
        actor.perms.clear();
        actor.roles = vec!["sysadmin".into()];
        assert!(require_global_rejudge(&actor).is_ok());
    }
}
