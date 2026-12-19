mod scope;

use std::collections::BTreeSet;

use rhenium_auth::{authz::tx_check, perm, AuthSession, PolicyGuard};
use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, ProblemId, RequestContext, SubmissionId, UserId,
};
use sqlx::{Postgres, Transaction};

use super::{recalc, RejudgeRequest, RejudgeResponse};
use crate::shared::{
    invalidate_statistics, lock_statistics_inputs, problem_not_found, submission_not_found,
};
use crate::submit::{dispatch, load_cases, DispatchServices, TaskMetadata};

const MAX_REJUDGE_BATCH: usize = 5000;

#[derive(sqlx::FromRow)]
pub(super) struct Target {
    id: SubmissionId,
    user_id: UserId,
    problem_id: ProblemId,
    contest_id: Option<ContestId>,
    language_id: i64,
    code: String,
    judge_version: i64,
}

pub(super) async fn rejudge(
    services: &DispatchServices<'_>,
    actor: &AuthSession,
    context: &RequestContext,
    request: RejudgeRequest,
) -> AppResult<RejudgeResponse> {
    let mut tx = services.pool.begin().await.map_err(AppError::internal)?;
    let initial_actor = tx_check::actor(&mut tx, actor).await?;
    PolicyGuard::require_permission(&initial_actor, perm::JUDGE_REJUDGE)?;
    let targets = scope::lock_targets(&mut tx, &initial_actor, &request).await?;
    if targets.is_empty() {
        return Err(submission_not_found());
    }
    if targets.len() > MAX_REJUDGE_BATCH {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "重判批次不能超过 5000 条提交",
        ));
    }
    let ids: Vec<_> = targets.iter().map(|row| row.id).collect();
    let problem_ids: Vec<_> = targets.iter().map(|row| row.problem_id).collect();
    let contest_ids: Vec<_> = targets.iter().map(|row| row.contest_id).collect();
    let language_ids: Vec<_> = targets.iter().map(|row| row.language_id).collect();
    let pairs: BTreeSet<_> = targets
        .iter()
        .map(|row| (row.user_id, row.problem_id))
        .collect();
    let problems: Vec<_> = problem_ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let users: Vec<_> = pairs
        .iter()
        .map(|(user, _)| *user)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let contests: BTreeSet<_> = contest_ids.iter().copied().flatten().collect();
    lock_statistics_inputs(&mut tx, &problems, &users).await?;
    let principal = tx_check::actor(&mut tx, actor).await?;
    PolicyGuard::require_permission(&principal, perm::JUDGE_REJUDGE)?;
    scope::check_scope(&mut tx, &principal, &request, targets.first()).await?;
    let cases = load_cases(&mut tx, &problems).await?;
    let metadata = TaskMetadata::load(&mut tx, &problem_ids, &contest_ids, &language_ids)
        .await?
        .into_iter()
        .map(|row| row.ok_or_else(problem_not_found))
        .collect::<AppResult<Vec<_>>>()?;
    let (pair_users, pair_problems): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    reset(&mut tx, &ids).await?;
    recalc::recompute(&mut tx, &problems, &users, &pair_users, &pair_problems).await?;
    let total_count = ids.len();
    let (kind, target_id) = scope::audit_target(&request);
    crate::shared::record_admin_operation(
        &mut tx,
        actor,
        context,
        kind,
        target_id,
        serde_json::json!({"scope": request, "total_count": total_count}),
    )
    .await?;
    let contests: Vec<_> = contests.iter().copied().collect();
    crate::shared::bump_statistics_epochs(&mut tx, &users, &contests).await?;
    tx.commit().await.map_err(AppError::internal)?;
    invalidate_statistics(services.cache, users, contests).await;
    let mut failed_count = 0;
    for (row, meta) in targets.into_iter().zip(metadata) {
        let cases = cases
            .get(&row.problem_id)
            .cloned()
            .ok_or_else(|| AppError::internal("missing rejudge testcase projection"))?;
        let task = meta.into_task(row.id, row.judge_version + 1, row.code, cases);
        if dispatch(services, &task, &context.trace_id).await.is_err() {
            failed_count += 1;
        }
    }
    Ok(RejudgeResponse {
        total_count,
        failed_count,
    })
}

async fn reset(tx: &mut Transaction<'_, Postgres>, ids: &[SubmissionId]) -> AppResult<()> {
    sqlx::query("UPDATE submission SET status = 5, judge_version = judge_version + 1,
                    time_ms = 0, memory_kb = 0, error_message = NULL, judger_node = NULL WHERE id = ANY($1)")
        .bind(ids).execute(&mut **tx).await.map_err(AppError::internal)?;
    sqlx::query("DELETE FROM submission_case WHERE submission_id = ANY($1)")
        .bind(ids)
        .execute(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    Ok(())
}
