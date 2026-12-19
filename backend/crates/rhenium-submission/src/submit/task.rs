use std::collections::BTreeMap;

use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, InternalJudgeCaseSpec, InternalJudgeTask,
    JudgeCaseMode, ProblemId, SubmissionId,
};
use rhenium_infra::cache::{CacheClient, SharedCacheFamily};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

#[derive(sqlx::FromRow)]
pub(crate) struct TaskMetadata {
    pub problem_id: ProblemId,
    pub contest_id: Option<ContestId>,
    problem_judge_version: i64,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
    pub language_id: i64,
    language_name: String,
    compile_command: Option<String>,
    judge_mode: String,
    #[sqlx(skip)]
    judge_case_mode: rhenium_core::JudgeCaseMode,
    remove_end_blank: bool,
    spj_code: Option<String>,
    spj_language: Option<String>,
}

// Batch lookup preserves the correspondence between each requested input and its metadata.
impl TaskMetadata {
    pub async fn load(
        conn: &mut PgConnection,
        problems: &[ProblemId],
        contests: &[Option<ContestId>],
        languages: &[i64],
    ) -> AppResult<Vec<Option<Self>>> {
        let contests: Vec<_> = contests.iter().map(|id| id.map(ContestId::get)).collect();
        let rows: Vec<(i64, TaskMetadata)> = sqlx::query(
            "SELECT input.ordinality, p.id AS problem_id, input.contest_id,
                    p.judge_version AS problem_judge_version,
                    COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
                    COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
                    COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb,
                    input.language_id, COALESCE(l.name, '') AS language_name, l.compile_command,
                    p.judge_mode, p.judge_case_mode, p.remove_end_blank, p.spj_code, p.spj_language
               FROM UNNEST($1::bigint[], $2::bigint[], $3::bigint[]) WITH ORDINALITY AS input(problem_id, contest_id, language_id, ordinality)
               JOIN problem p ON p.id = input.problem_id
               LEFT JOIN contest_problem cp ON cp.problem_id = p.id AND cp.contest_id = input.contest_id
               LEFT JOIN language l ON l.id = input.language_id
              WHERE input.contest_id IS NULL OR cp.problem_id IS NOT NULL",
        ).bind(problems).bind(contests).bind(languages)
            .try_map(|row: sqlx::postgres::PgRow| {
                use sqlx::{FromRow, Row};
                let mut metadata = Self::from_row(&row)?;
                let raw: String = row.try_get("judge_case_mode")?;
                metadata.judge_case_mode = rhenium_core::JudgeCaseMode::parse(&raw)
                    .ok_or_else(|| sqlx::Error::Decode("invalid stored judge case mode".into()))?;
                Ok((row.try_get("ordinality")?, metadata))
            })
            .fetch_all(conn).await.map_err(AppError::internal)?;
        let mut rows: BTreeMap<_, _> = rows.into_iter().collect();
        let end = i64::try_from(problems.len()).map_err(AppError::internal)?;
        Ok((1..=end).map(|index| rows.remove(&index)).collect())
    }

    pub fn into_task(
        self,
        submit_id: SubmissionId,
        submission_judge_version: i64,
        code: String,
        cases: Vec<InternalJudgeCaseSpec>,
    ) -> InternalJudgeTask {
        InternalJudgeTask {
            submit_id,
            problem_id: self.problem_id,
            contest_id: self.contest_id,
            problem_judge_version: self.problem_judge_version,
            submission_judge_version,
            time_limit_ms: self.time_limit_ms,
            memory_limit_mb: self.memory_limit_mb,
            stack_limit_mb: self.stack_limit_mb,
            language_id: self.language_id,
            language_name: self.language_name,
            compile_command: self.compile_command,
            judge_mode: self.judge_mode,
            judge_case_mode: self.judge_case_mode,
            remove_end_blank: self.remove_end_blank,
            spj_code: self.spj_code,
            spj_language: self.spj_language,
            code,
            cases,
        }
    }
}

#[derive(sqlx::FromRow)]
pub(super) struct SubmitContext {
    pub visibility: i16,
    time_limit_ms: Option<i32>,
    memory_limit_mb: Option<i32>,
    stack_limit_mb: Option<i32>,
    language_name: String,
    compile_command: Option<String>,
    pub problem_language: bool,
    pub contest_language: bool,
    pub enabled_language: bool,
}

impl SubmitContext {
    pub(super) async fn load(
        conn: &mut PgConnection,
        problem: ProblemId,
        contest: Option<ContestId>,
        language: i64,
    ) -> AppResult<Self> {
        sqlx::query_as(
            "SELECT p.visibility, cp.time_limit_ms, cp.memory_limit_mb, cp.stack_limit_mb,
                    COALESCE(l.name, '') AS language_name, l.compile_command,
                    EXISTS (SELECT 1 FROM problem_language WHERE problem_id = p.id AND language_id = $3) AS problem_language,
                    EXISTS (SELECT 1 FROM contest_language WHERE contest_id = $2 AND language_id = $3) AS contest_language,
                    COALESCE(l.is_enabled, FALSE) AS enabled_language
               FROM problem p
               LEFT JOIN contest_problem cp ON cp.problem_id = p.id AND cp.contest_id = $2
               LEFT JOIN language l ON l.id = $3
              WHERE p.id = $1 AND ($2::bigint IS NULL OR cp.problem_id IS NOT NULL)",
        )
        .bind(problem)
        .bind(contest)
        .bind(language)
        .fetch_optional(conn)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(crate::shared::problem_not_found)
    }

    pub(super) fn into_metadata(
        self,
        input: &super::SubmitRequest,
        version: i64,
        judge: JudgeInfo,
    ) -> TaskMetadata {
        TaskMetadata {
            problem_id: input.problem_id,
            contest_id: input.contest_id,
            problem_judge_version: version,
            time_limit_ms: self.time_limit_ms.unwrap_or(judge.time_limit_ms),
            memory_limit_mb: self.memory_limit_mb.unwrap_or(judge.memory_limit_mb),
            stack_limit_mb: self.stack_limit_mb.unwrap_or(judge.stack_limit_mb),
            language_id: input.language_id,
            language_name: self.language_name,
            compile_command: self.compile_command,
            judge_mode: judge.judge_mode,
            judge_case_mode: judge.judge_case_mode,
            remove_end_blank: judge.remove_end_blank,
            spj_code: judge.spj_code,
            spj_language: judge.spj_language,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct JudgeInfo {
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
    judge_mode: String,
    judge_case_mode: JudgeCaseMode,
    remove_end_blank: bool,
    spj_code: Option<String>,
    spj_language: Option<String>,
}

impl JudgeInfo {
    async fn load(conn: &mut PgConnection, problem: ProblemId) -> AppResult<Self> {
        use sqlx::Row;
        sqlx::query(
            "SELECT time_limit_ms, memory_limit_mb, stack_limit_mb, judge_mode, judge_case_mode,
                    remove_end_blank, spj_code, spj_language FROM problem WHERE id=$1",
        )
        .bind(problem)
        .try_map(|row: sqlx::postgres::PgRow| {
            let raw: String = row.try_get("judge_case_mode")?;
            Ok(Self {
                time_limit_ms: row.try_get("time_limit_ms")?,
                memory_limit_mb: row.try_get("memory_limit_mb")?,
                stack_limit_mb: row.try_get("stack_limit_mb")?,
                judge_mode: row.try_get("judge_mode")?,
                judge_case_mode: JudgeCaseMode::parse(&raw)
                    .ok_or_else(|| sqlx::Error::Decode("invalid stored judge case mode".into()))?,
                remove_end_blank: row.try_get("remove_end_blank")?,
                spj_code: row.try_get("spj_code")?,
                spj_language: row.try_get("spj_language")?,
            })
        })
        .fetch_one(conn)
        .await
        .map_err(AppError::internal)
    }
}

pub(super) struct JudgeMetadata {
    version: i64,
    info: JudgeInfo,
    cases: Vec<InternalJudgeCaseSpec>,
}

impl JudgeMetadata {
    pub(super) async fn preload(
        pool: &PgPool,
        cache: &CacheClient,
        problem: ProblemId,
    ) -> AppResult<Option<Self>> {
        if !cache.cache_config().v2_read_enabled {
            return Ok(None);
        }
        let version: Option<i64> =
            sqlx::query_scalar("SELECT judge_version FROM problem WHERE id=$1")
                .bind(problem)
                .fetch_optional(pool)
                .await
                .map_err(AppError::internal)?;
        let Some(version) = version else {
            return Ok(None);
        };
        let (info, cases) = tokio::try_join!(
            cache.get_or_load_judge_version(
                pool,
                SharedCacheFamily::ProblemJudgeInfo,
                problem,
                version,
                move |conn| Box::pin(JudgeInfo::load(conn, problem))
            ),
            cache.get_or_load_judge_version(
                pool,
                SharedCacheFamily::ProblemTestcaseInfo,
                problem,
                version,
                move |conn| Box::pin(load_problem_cases(conn, problem))
            ),
        )?;
        Ok(info.zip(cases).map(|(info, cases)| Self {
            version,
            info,
            cases,
        }))
    }

    pub(super) async fn at_locked_version(
        cached: Option<Self>,
        conn: &mut PgConnection,
        problem: ProblemId,
        version: i64,
    ) -> AppResult<(JudgeInfo, Vec<InternalJudgeCaseSpec>)> {
        let (info, cases) = match cached {
            Some(cached) if cached.version == version => (cached.info, cached.cases),
            _ => (
                JudgeInfo::load(conn, problem).await?,
                load_problem_cases(conn, problem).await?,
            ),
        };
        if cases.is_empty() {
            return Err(missing_cases());
        }
        Ok((info, cases))
    }
}

async fn load_problem_cases(
    conn: &mut PgConnection,
    problem: ProblemId,
) -> AppResult<Vec<InternalJudgeCaseSpec>> {
    Ok(query_cases(conn, &[problem])
        .await?
        .remove(&problem)
        .unwrap_or_default())
}

fn missing_cases() -> AppError {
    AppError::biz(ErrorCode::ProblemTestcaseMissing, "题目缺少启用的测试点")
}

pub(crate) async fn load_cases(
    conn: &mut PgConnection,
    problems: &[ProblemId],
) -> AppResult<BTreeMap<ProblemId, Vec<InternalJudgeCaseSpec>>> {
    let cases = query_cases(conn, problems).await?;
    if problems.iter().any(|problem| !cases.contains_key(problem)) {
        return Err(missing_cases());
    }
    Ok(cases)
}

async fn query_cases(
    conn: &mut PgConnection,
    problems: &[ProblemId],
) -> AppResult<BTreeMap<ProblemId, Vec<InternalJudgeCaseSpec>>> {
    let rows: Vec<(ProblemId, i64, i32, String, String)> = sqlx::query_as(
        "SELECT problem_id, id, (ROW_NUMBER() OVER (PARTITION BY problem_id ORDER BY sort_order, id))::int,
                input_file, output_file FROM problem_case WHERE problem_id = ANY($1) AND is_enabled
          ORDER BY problem_id, sort_order, id",
    ).bind(problems).fetch_all(conn).await.map_err(AppError::internal)?;
    let mut cases: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (problem, case_id, seq, input_file, output_file) in rows {
        cases
            .entry(problem)
            .or_default()
            .push(InternalJudgeCaseSpec {
                case_id,
                seq,
                input_file,
                output_file,
            });
    }
    Ok(cases)
}
