#[path = "batch.rs"]
mod batch;

use rhenium_auth::{
    authz::{tx_check, ContestPolicy},
    perm, AuthSession, PolicyGuard,
};
use rhenium_core::{
    AppError, AppResult, ErrorCode, InternalJudgeTask, JudgeStatus, RequestContext, SubmissionId,
    UtcDateTime,
};
use rhenium_infra::{
    cache::{CacheClient, JudgeStatusCache},
    config::SubmissionConfig,
    error_log::{ErrorService, SystemErrorLogger, SystemErrorRecord},
    mq::{topology, MqClient},
};
use sqlx::PgPool;

use super::{
    task::{JudgeMetadata, SubmitContext},
    SubmitRequest, SubmitResponse,
};
use crate::shared::{
    check_contest_visibility, contest_enrollment_required, contest_not_started,
    load_contest_access, problem_hidden, problem_not_found, ContestPhase, ContestStaffRole,
};

pub fn validate_code(code: &str) -> AppResult<i32> {
    if code.len() > 65_536 {
        return Err(AppError::biz(
            ErrorCode::SubmissionCodeTooLong,
            "提交代码超过 65536 字节",
        ));
    }
    if code.trim().is_empty() || code.contains('\0') {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "提交代码不能为空或包含 NUL",
        ));
    }
    i32::try_from(code.len()).map_err(AppError::internal)
}

pub fn check_practice_submission(visibility: i16, view_hidden: bool) -> AppResult<()> {
    if visibility == 2 && !view_hidden {
        return Err(problem_hidden());
    }
    Ok(())
}

pub fn check_contest_submission(
    visible: bool,
    phase: ContestPhase,
    staff: ContestStaffRole,
    enrolled: bool,
) -> AppResult<()> {
    check_contest_visibility(visible, staff)?;
    if phase == ContestPhase::Ended {
        return Err(AppError::biz(ErrorCode::ContestEnded, "竞赛已结束"));
    }
    if matches!(
        staff,
        ContestStaffRole::FullManage | ContestStaffRole::Collaborator
    ) {
        return Ok(());
    }
    if !enrolled {
        return Err(contest_enrollment_required());
    }
    if phase == ContestPhase::Upcoming {
        return Err(contest_not_started());
    }
    Ok(())
}

pub fn check_language(
    enabled: bool,
    problem_language: bool,
    contest_language: Option<bool>,
) -> AppResult<()> {
    if enabled && problem_language && contest_language.unwrap_or(true) {
        return Ok(());
    }
    Err(AppError::biz(
        ErrorCode::SubmissionLanguageUnsupported,
        "不支持此提交语言",
    ))
}

pub(crate) struct DispatchServices<'a> {
    pub pool: &'a PgPool,
    pub cache: &'a CacheClient,
    pub mq: &'a MqClient,
    pub errors: &'a SystemErrorLogger,
}

pub(crate) async fn submit(
    services: &DispatchServices<'_>,
    config: SubmissionConfig,
    actor: &AuthSession,
    context: &RequestContext,
    input: SubmitRequest,
) -> AppResult<SubmitResponse> {
    let code_bytes = validate_code(&input.code)?;
    let client_ip = context
        .client_ip
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "unknown".to_owned());
    if !PolicyGuard::is_sysadmin(actor)
        && !services
            .cache
            .check_submission_rate_limit(actor.user_id, config.cooldown_secs, config.max_per_minute)
            .await?
    {
        return Err(AppError::biz(ErrorCode::RateLimitExceeded, "提交过于频繁"));
    }
    if let Some(contest) = input.contest_id {
        ContestPolicy::Submit.cached(Some(actor), contest).await?;
    }
    let cached = JudgeMetadata::preload(services.pool, services.cache, input.problem_id).await?;
    let mut tx = services.pool.begin().await.map_err(AppError::internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    if let Some(contest) = input.contest_id {
        sqlx::query_scalar::<_, i64>("SELECT id FROM contest WHERE id = $1 FOR SHARE")
            .bind(contest)
            .fetch_optional(&mut *tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(crate::shared::contest_not_found)?;
    }
    let locked_version =
        sqlx::query_scalar::<_, i64>("SELECT judge_version FROM problem WHERE id = $1 FOR SHARE")
            .bind(input.problem_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(problem_not_found)?;
    // The authorization statement takes a fresh READ COMMITTED snapshot after both locks.
    let actor = tx_check::actor(&mut tx, actor).await?;
    if let Some(contest) = input.contest_id {
        let access = load_contest_access(&mut tx, contest, Some(&actor)).await?;
        check_contest_submission(
            access.visible,
            access.phase(),
            access.role(Some(&actor)),
            access.enrolled,
        )?;
    }
    let metadata = SubmitContext::load(
        &mut tx,
        input.problem_id,
        input.contest_id,
        input.language_id,
    )
    .await?;
    if input.contest_id.is_none() {
        check_practice_submission(
            metadata.visibility,
            PolicyGuard::has_permission(&actor, perm::PROBLEM_VIEW_ALL),
        )?;
    }
    check_language(
        metadata.enabled_language,
        metadata.problem_language,
        input.contest_id.map(|_| metadata.contest_language),
    )?;
    let (judge, cases) =
        JudgeMetadata::at_locked_version(cached, &mut tx, input.problem_id, locked_version).await?;
    let metadata = metadata.into_metadata(&input, locked_version, judge);
    let (submit_id, judge_version) = sqlx::query_as(
        "INSERT INTO submission (problem_id, user_id, contest_id, language_id, status, code, code_bytes, client_ip)
              VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id, judge_version",
    ).bind(input.problem_id).bind(actor.user_id).bind(input.contest_id).bind(input.language_id)
        .bind(JudgeStatus::Pending.as_i16()).bind(&input.code).bind(code_bytes).bind(client_ip)
        .fetch_one(&mut *tx).await.map_err(AppError::internal)?;
    tx.commit().await.map_err(AppError::internal)?;
    let task = metadata.into_task(submit_id, judge_version, input.code, cases);
    dispatch(services, &task, &context.trace_id).await?;
    Ok(SubmitResponse {
        submit_id,
        status: JudgeStatus::Pending,
    })
}

async fn dispatch(
    services: &DispatchServices<'_>,
    task: &InternalJudgeTask,
    trace_id: &str,
) -> AppResult<()> {
    let status = pending_status(
        task.submit_id,
        task.submission_judge_version,
        task.cases.len(),
    );
    if let Err(error) = publish_pending(services, task, &status).await {
        if let Err(error) = mark_dispatch_failed(services.pool, services.cache, status).await {
            tracing::error!(submit_id = %task.submit_id, %error, "Failed to persist judge dispatch failure");
        }
        services.errors.record(SystemErrorRecord::new(ErrorService::Api, "Failed to dispatch judge task")
            .with_trace_id(trace_id).with_detail(error.to_string())
            .with_context(serde_json::json!({"submit_id": task.submit_id, "judge_version": task.submission_judge_version})));
        return Err(AppError::biz(
            ErrorCode::ServiceUnavailable,
            "判题任务暂时无法提交",
        ));
    }
    Ok(())
}

fn pending_status(id: SubmissionId, version: i64, case_count: usize) -> JudgeStatusCache {
    JudgeStatusCache {
        submit_id: id,
        submission_judge_version: version,
        status: JudgeStatus::Pending,
        completed_cases: Some(0),
        passed_cases: Some(0),
        total_cases: i32::try_from(case_count).ok(),
        time_ms: None,
        memory_kb: None,
        judger_node: None,
        updated_at: UtcDateTime::now().unix_timestamp(),
    }
}

async fn mark_dispatch_failed(
    pool: &PgPool,
    cache: &CacheClient,
    mut status: JudgeStatusCache,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE submission SET status = 10 WHERE id = $1 AND judge_version = $2 AND status = 5",
    )
    .bind(status.submit_id)
    .bind(status.submission_judge_version)
    .execute(pool)
    .await?;
    let matched = updated.rows_affected() == 1;
    if matched {
        status.status = JudgeStatus::SubmittedFailed;
        if let Err(error) = cache.finish_pending_submission(&status).await {
            tracing::warn!(submit_id = %status.submit_id, %error, "Failed to update dispatch failure cache");
        }
    }
    Ok(matched)
}

async fn publish_pending(
    services: &DispatchServices<'_>,
    task: &InternalJudgeTask,
    status: &JudgeStatusCache,
) -> AppResult<()> {
    if services.cache.index_pending_submission(status).await? {
        services
            .mq
            .publish_json(topology::JUDGE_TASK_QUEUE, task)
            .await?;
    }
    Ok(())
}
