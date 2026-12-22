mod scope;

use std::collections::{BTreeSet, HashMap};

use rhenium_auth::{authz::tx_check, perm, AuthSession, PolicyGuard};
use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, ProblemId, RequestContext, SubmissionId, UserId,
};
use sqlx::{Postgres, Transaction};

use super::{recalc, RejudgeRequest, RejudgeResponse};
use crate::shared::{
    invalidate_statistics, lock_statistics_inputs, problem_not_found, submission_not_found,
};
use crate::submit::{load_cases, DispatchServices, TaskMetadata};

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
    let mut tx: Transaction<'static, Postgres> =
        services.pool.begin().await.map_err(AppError::internal)?;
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
    let metadata_keys: BTreeSet<_> = targets
        .iter()
        .map(|row| (row.problem_id, row.contest_id, row.language_id))
        .collect();
    let pairs: BTreeSet<_> = targets
        .iter()
        .map(|row| (row.user_id, row.problem_id))
        .collect();
    let problems: Vec<_> = metadata_keys
        .iter()
        .map(|(problem, _, _)| *problem)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let users: Vec<_> = pairs
        .iter()
        .map(|(user, _)| *user)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let contests: Vec<_> = metadata_keys
        .iter()
        .filter_map(|(_, contest, _)| *contest)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    lock_statistics_inputs(&mut tx, &problems, &users).await?;
    let principal = tx_check::actor(&mut tx, actor).await?;
    PolicyGuard::require_permission(&principal, perm::JUDGE_REJUDGE)?;
    scope::check_scope(&mut tx, &principal, &request, targets.first()).await?;
    let cases = load_cases(&mut tx, &problems).await?;
    let (problem_ids, contest_ids, language_ids) = split_metadata_keys(&metadata_keys);
    let metadata_map: HashMap<_, _> =
        TaskMetadata::load(&mut tx, &problem_ids, &contest_ids, &language_ids)
            .await?
            .into_iter()
            .map(|meta| ((meta.problem_id, meta.contest_id, meta.language_id), meta))
            .collect();
    if metadata_map.len() != metadata_keys.len() {
        return Err(problem_not_found());
    }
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
    crate::shared::bump_statistics_epochs(&mut tx, &users, &contests).await?;
    let pool = services.pool.clone();
    let cache = services.cache.clone();
    let mq = services.mq.clone();
    let errors = services.errors.clone();
    let trace_id = context.trace_id.clone();
    // Dropping the request future only detaches the handle; the transaction and dispatch stay owned.
    tokio::spawn(async move {
        tx.commit().await.map_err(AppError::internal)?;
        invalidate_statistics(&cache, users, contests).await;
        let services = DispatchServices {
            pool: &pool,
            cache: &cache,
            mq: &mq,
            errors: &errors,
        };
        let inputs = targets.into_iter().map(|row| {
            (
                row.id,
                row.judge_version + 1,
                row.code,
                (row.problem_id, row.contest_id, row.language_id),
            )
        });
        let failed_count = services
            .dispatch_batch(inputs, metadata_map, cases, &trace_id)
            .await;
        Ok(RejudgeResponse {
            total_count,
            failed_count,
        })
    })
    .await
    .map_err(AppError::internal)?
}

type MetadataKey = (ProblemId, Option<ContestId>, i64);

fn split_metadata_keys(
    keys: &BTreeSet<MetadataKey>,
) -> (Vec<ProblemId>, Vec<Option<ContestId>>, Vec<i64>) {
    let (mut problems, mut contests, mut languages) = (
        Vec::with_capacity(keys.len()),
        Vec::with_capacity(keys.len()),
        Vec::with_capacity(keys.len()),
    );
    for &(problem, contest, language) in keys {
        problems.push(problem);
        contests.push(contest);
        languages.push(language);
    }
    (problems, contests, languages)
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
