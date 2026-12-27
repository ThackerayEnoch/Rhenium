mod scope;
mod stuck;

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
    let targets = scope::lock_targets(&mut tx, services.cache, &initial_actor, &request).await?;
    let empty_response = validate_batch(&request, targets.len())?;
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
    if empty_response.is_none() {
        lock_statistics_inputs(&mut tx, &problems, &users).await?;
    }
    let principal = tx_check::actor(&mut tx, actor).await?;
    PolicyGuard::require_permission(&principal, perm::JUDGE_REJUDGE)?;
    scope::check_scope(&mut tx, &principal, &request, targets.first()).await?;
    if let Some(response) = empty_response {
        record_operation(&mut tx, actor, context, &request, 0).await?;
        tx.commit().await.map_err(AppError::internal)?;
        return Ok(response);
    }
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
    let cases = load_cases(&mut tx, &problems).await?;
    let (pair_users, pair_problems): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    reset(&mut tx, &ids).await?;
    recalc::recompute(&mut tx, &problems, &users, &pair_users, &pair_problems).await?;
    let total_count = ids.len();
    record_operation(&mut tx, actor, context, &request, total_count).await?;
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

fn check_batch_size(count: usize) -> AppResult<()> {
    if count > MAX_REJUDGE_BATCH {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "重判批次不能超过 5000 条提交",
        ));
    }
    Ok(())
}

fn validate_batch(scope: &RejudgeRequest, count: usize) -> AppResult<Option<RejudgeResponse>> {
    check_batch_size(count)?;
    if count != 0 {
        return Ok(None);
    }
    if matches!(scope, RejudgeRequest::Submission { .. }) {
        return Err(submission_not_found());
    }
    Ok(Some(RejudgeResponse {
        total_count: 0,
        failed_count: 0,
    }))
}

fn audit_detail(scope: &RejudgeRequest, total_count: usize) -> AppResult<serde_json::Value> {
    Ok(match scope {
        RejudgeRequest::Stuck { threshold_secs } => serde_json::json!({
            "scope": scope, "threshold_secs": stuck::threshold(*threshold_secs)?, "total_count": total_count
        }),
        _ => serde_json::json!({"scope": scope, "total_count": total_count}),
    })
}

async fn record_operation(
    tx: &mut Transaction<'_, Postgres>,
    actor: &AuthSession,
    context: &RequestContext,
    scope: &RejudgeRequest,
    count: usize,
) -> AppResult<()> {
    let (kind, target_id) = scope::audit_target(scope);
    crate::shared::record_admin_operation(
        tx,
        actor,
        context,
        kind,
        target_id,
        audit_detail(scope, count)?,
    )
    .await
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

#[cfg(test)]
mod batch_tests {
    use super::*;
    use serde_json::{from_value, json};

    #[test]
    fn empty_stuck_batch_succeeds_and_audits_the_effective_threshold() {
        let request: RejudgeRequest = from_value(json!({"scope":"stuck"})).unwrap();
        let response = validate_batch(&request, 0).unwrap().unwrap();
        assert_eq!(response.total_count, 0);
        assert_eq!(response.failed_count, 0);
        assert_eq!(scope::audit_target(&request), ("stuck_submissions", None));
        assert_eq!(
            audit_detail(&request, 0).unwrap(),
            json!({
                "scope": {"scope": "stuck", "threshold_secs": null},
                "threshold_secs": 300,
                "total_count": 0
            })
        );
        let request = RejudgeRequest::Stuck {
            threshold_secs: Some(60),
        };
        assert_eq!(audit_detail(&request, 5).unwrap()["threshold_secs"], 60);
        assert!(validate_batch(&request, MAX_REJUDGE_BATCH)
            .unwrap()
            .is_none());
    }

    #[test]
    fn resource_batch_scopes_keep_their_audit_id_and_accept_zero_targets() {
        for (input, expected) in [
            (
                json!({"scope":"problem","problem_id":2}),
                ("problem", Some(2)),
            ),
            (
                json!({"scope":"contest","contest_id":3}),
                ("contest", Some(3)),
            ),
            (
                json!({"scope":"contest_problem","contest_id":3,"problem_id":2}),
                ("contest_problem", Some(3)),
            ),
        ] {
            let request: RejudgeRequest = from_value(input).unwrap();
            assert_eq!(scope::audit_target(&request), expected);
            assert!(audit_detail(&request, 1)
                .unwrap()
                .get("threshold_secs")
                .is_none());
            let response = validate_batch(&request, 0).unwrap().unwrap();
            assert_eq!(response.total_count, 0);
            assert_eq!(response.failed_count, 0);
        }
    }

    #[test]
    fn missing_single_submission_still_returns_not_found() {
        let request = from_value(json!({"scope":"submission","submit_id":1})).unwrap();
        assert_eq!(scope::audit_target(&request), ("submission", Some(1)));
        assert!(matches!(
            validate_batch(&request, 0),
            Err(AppError::Business {
                code: ErrorCode::SubmissionNotFound,
                ..
            })
        ));
    }
}
