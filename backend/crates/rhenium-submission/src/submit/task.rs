use std::collections::BTreeMap;

use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, InternalJudgeCaseSpec, InternalJudgeTask, ProblemId,
    SubmissionId,
};
use sqlx::PgConnection;

#[derive(sqlx::FromRow)]
pub(crate) struct TaskMetadata {
    pub problem_id: ProblemId,
    pub contest_id: Option<ContestId>,
    pub visibility: i16,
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
    pub problem_language: bool,
    pub contest_language: bool,
    pub enabled_language: bool,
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
            "SELECT input.ordinality, p.id AS problem_id, input.contest_id, p.visibility,
                    p.judge_version AS problem_judge_version,
                    COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
                    COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
                    COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb,
                    input.language_id, COALESCE(l.name, '') AS language_name, l.compile_command,
                    p.judge_mode, p.judge_case_mode, p.remove_end_blank, p.spj_code, p.spj_language,
                    EXISTS (SELECT 1 FROM problem_language WHERE problem_id = p.id AND language_id = input.language_id) AS problem_language,
                    EXISTS (SELECT 1 FROM contest_language WHERE contest_id = input.contest_id AND language_id = input.language_id) AS contest_language,
                    COALESCE(l.is_enabled, FALSE) AS enabled_language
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

pub(crate) async fn load_cases(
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
    if problems.iter().any(|problem| !cases.contains_key(problem)) {
        return Err(AppError::biz(
            ErrorCode::ProblemTestcaseMissing,
            "题目缺少启用的测试点",
        ));
    }
    Ok(cases)
}
