use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::Arc,
};

use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, InternalJudgeCaseSpec, ProblemId, SubmissionId,
};
use rhenium_infra::{
    cache::{CacheClient, JudgeStatusCache},
    error_log::{ErrorService, SystemErrorLogger, SystemErrorRecord},
    mq::{topology, BatchPublishError, MqBatchChannel, BATCH_SIZE},
};
use sqlx::{PgConnection, PgPool};
use tokio::{
    sync::Mutex,
    task::{Id, JoinSet},
};

use super::{mark_dispatch_failed, pending_status, DispatchServices};
use crate::submit::TaskMetadata;

type MetadataKey = (ProblemId, Option<ContestId>, i64);
type Target = (SubmissionId, i64, String, MetadataKey);

impl TaskMetadata {
    pub async fn load(
        conn: &mut PgConnection,
        problems: &[ProblemId],
        contests: &[Option<ContestId>],
        languages: &[i64],
    ) -> AppResult<Vec<Self>> {
        let contests: Vec<_> = contests.iter().map(|id| id.map(ContestId::get)).collect();
        let rows = sqlx::query(
            "SELECT p.id AS problem_id, input.contest_id,
                    p.judge_version AS problem_judge_version,
                    COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
                    COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
                    COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb,
                    input.language_id, l.id IS NULL AS language_missing, l.name AS language_name,
                    l.compile_command,
                    p.judge_mode, p.judge_case_mode, p.remove_end_blank, p.spj_code, p.spj_language
               FROM UNNEST($1::bigint[], $2::bigint[], $3::bigint[]) AS input(problem_id, contest_id, language_id)
               JOIN problem p ON p.id = input.problem_id
               LEFT JOIN contest_problem cp ON cp.problem_id = p.id AND cp.contest_id = input.contest_id
               LEFT JOIN language l ON l.id = input.language_id",
        )
        .bind(problems)
        .bind(contests)
        .bind(languages)
        .fetch_all(conn)
        .await
        .map_err(AppError::internal)?;

        rows.into_iter()
            .map(|row| {
                use sqlx::{FromRow, Row};
                if row
                    .try_get::<bool, _>("language_missing")
                    .map_err(AppError::internal)?
                {
                    let language_id: i64 =
                        row.try_get("language_id").map_err(AppError::internal)?;
                    return Err(AppError::biz(
                        ErrorCode::SubmissionLanguageUnsupported,
                        format!("提交引用的语言 #{language_id} 不存在"),
                    ));
                }
                let mut metadata = Self::from_row(&row).map_err(AppError::internal)?;
                let raw: String = row.try_get("judge_case_mode").map_err(AppError::internal)?;
                metadata.judge_case_mode = rhenium_core::JudgeCaseMode::parse(&raw)
                    .ok_or_else(|| AppError::internal("invalid stored judge case mode"))?;
                Ok(metadata)
            })
            .collect()
    }
}

struct Batch {
    pool: PgPool,
    cache: CacheClient,
    errors: SystemErrorLogger,
    trace_id: String,
    queue: Mutex<VecDeque<Vec<Target>>>,
    metadata: HashMap<MetadataKey, TaskMetadata>,
    cases: BTreeMap<ProblemId, Vec<InternalJudgeCaseSpec>>,
}

impl DispatchServices<'_> {
    pub(crate) async fn dispatch_batch(
        &self,
        mut targets: impl ExactSizeIterator<Item = Target>,
        metadata: HashMap<MetadataKey, TaskMetadata>,
        cases: BTreeMap<ProblemId, Vec<InternalJudgeCaseSpec>>,
        trace_id: &str,
    ) -> usize {
        let count = targets.len();
        let mut queue = VecDeque::with_capacity(count.div_ceil(BATCH_SIZE));
        while targets.len() != 0 {
            queue.push_back(targets.by_ref().take(BATCH_SIZE).collect());
        }
        let batch = Arc::new(Batch {
            pool: self.pool.clone(),
            cache: self.cache.clone(),
            errors: self.errors.clone(),
            trace_id: trace_id.to_owned(),
            queue: Mutex::new(queue),
            metadata,
            cases,
        });

        let mut failed = 0;
        if let Ok(publisher) = self.mq.open_batch_publisher(count).await {
            for result in publisher
                .run_workers(|mut channel| {
                    let batch = Arc::clone(&batch);
                    async move { batch.drain(Some(&mut channel)).await }
                })
                .await
            {
                match result {
                    Ok(count) => failed += count,
                    Err(error) => {
                        tracing::error!(%error, trace_id, "Judge batch worker exited unexpectedly")
                    }
                }
            }
        }
        // Workers can all exit with unclaimed work still in the queue.
        failed + batch.drain(None).await
    }
}

impl Batch {
    async fn drain(&self, mut channel: Option<&mut MqBatchChannel>) -> usize {
        let mut failed = 0;
        loop {
            let chunk = self.queue.lock().await.pop_front();
            let Some(chunk) = chunk else {
                break;
            };
            let (chunk_failed, healthy) = self.dispatch_chunk(chunk, channel.as_deref_mut()).await;
            failed += chunk_failed;
            if !healthy {
                break;
            }
        }
        failed
    }

    async fn dispatch_chunk(
        &self,
        chunk: Vec<Target>,
        channel: Option<&mut MqBatchChannel>,
    ) -> (usize, bool) {
        let indexed = self.index_chunk(chunk).await;
        let mut failures = Vec::new();
        let mut statuses = Vec::new();
        let mut tasks = Vec::new();
        for (status, (_, _, code, key), result) in indexed {
            match result {
                Ok(false) => {}
                Err(error) => failures.push((status, Failure::index(error))),
                Ok(true) if channel.is_none() => failures.push((status, Failure::no_channel())),
                Ok(true) => match self.metadata.get(&key).zip(self.cases.get(&key.0)) {
                    Some((metadata, cases)) => {
                        tasks.push(metadata.clone().into_task(
                            status.submit_id,
                            status.submission_judge_version,
                            code,
                            cases.clone(),
                        ));
                        statuses.push(status);
                    }
                    None => failures.push((
                        status,
                        Failure::publish(BatchPublishError::NotSent(
                            "missing validated rejudge metadata or cases".into(),
                        )),
                    )),
                },
            }
        }

        let mut healthy = true;
        if let Some(channel) = channel.filter(|_| !tasks.is_empty()) {
            let (results, usable) = channel
                .publish_chunk(topology::JUDGE_TASK_QUEUE, &tasks)
                .await;
            healthy = usable;
            failures.extend(
                statuses
                    .into_iter()
                    .zip(results)
                    .filter_map(|(status, result)| {
                        result.err().map(|error| (status, Failure::publish(error)))
                    }),
            );
        }
        let count = failures.len();
        for (status, failure) in failures {
            self.compensate(status, failure).await;
        }
        (count, healthy)
    }

    async fn index_chunk(
        &self,
        chunk: Vec<Target>,
    ) -> Vec<(JudgeStatusCache, Target, Result<bool, String>)> {
        let mut jobs = JoinSet::new();
        let mut pending: HashMap<Id, _> = HashMap::with_capacity(chunk.len());
        for target in chunk {
            let (id, version, _, key) = &target;
            let case_count = self.cases.get(&key.0).map_or(0, Vec::len);
            let status = pending_status(*id, *version, case_count);
            let cache = self.cache.clone();
            let indexing_status = status.clone();
            let job = jobs.spawn(async move {
                cache
                    .index_pending_submission(&indexing_status)
                    .await
                    .map_err(|error| error.to_string())
            });
            pending.insert(job.id(), (status, target));
        }
        let mut indexed = Vec::with_capacity(pending.len());
        while let Some(joined) = jobs.join_next_with_id().await {
            let (id, result) = match joined {
                Ok((id, result)) => (id, result),
                Err(error) => (error.id(), Err(format!("Redis index task failed: {error}"))),
            };
            if let Some((status, target)) = pending.remove(&id) {
                indexed.push((status, target, result));
            }
        }
        // Keep dispatch order within each chunk independent of Redis response order.
        indexed.sort_unstable_by_key(|(status, _, _)| status.submit_id);
        indexed
    }

    async fn compensate(&self, status: JudgeStatusCache, failure: Failure) {
        let id = status.submit_id;
        let version = status.submission_judge_version;
        self.errors.record(
            SystemErrorRecord::new(ErrorService::Api, "Failed to dispatch judge task")
                .with_trace_id(&self.trace_id)
                .with_detail(failure.detail)
                .with_context(serde_json::json!({
                    "submit_id": id, "judge_version": version, "stage": failure.stage,
                    "delivery_uncertain": failure.delivery_uncertain, "error_kind": failure.kind,
                })),
        );
        match mark_dispatch_failed(&self.pool, &self.cache, status).await {
            Ok(true) => {}
            Ok(false) => {
                tracing::warn!(submit_id = %id, judge_version = version, "Judge dispatch failure CAS missed")
            }
            Err(error) => {
                tracing::error!(submit_id = %id, judge_version = version, %error, "Failed to persist judge dispatch failure");
                self.errors.record(
                    SystemErrorRecord::new(
                        ErrorService::Api,
                        "Failed to persist judge dispatch failure",
                    )
                    .with_trace_id(&self.trace_id)
                    .with_detail(error.to_string())
                    .with_context(serde_json::json!({
                        "submit_id": id, "judge_version": version, "stage": "compensation",
                        "delivery_uncertain": failure.delivery_uncertain, "error_kind": "Database",
                    })),
                );
            }
        }
    }
}

struct Failure {
    stage: &'static str,
    kind: &'static str,
    delivery_uncertain: bool,
    detail: String,
}

impl Failure {
    fn index(detail: String) -> Self {
        Self {
            stage: "redis_index",
            kind: "Redis",
            delivery_uncertain: false,
            detail,
        }
    }

    fn publish(error: BatchPublishError) -> Self {
        Self {
            stage: "mq_publish",
            kind: error.kind(),
            delivery_uncertain: error.delivery_uncertain(),
            detail: error.to_string(),
        }
    }

    fn no_channel() -> Self {
        Self::publish(BatchPublishError::NotSent(
            "no healthy judge batch publish channel".into(),
        ))
    }
}
