use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

use crate::{ContestId, ProblemId, SubmissionId};

// Self-contained judge task payload published to `judge.task`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct JudgeTaskMessage {
    pub submit_id: SubmissionId,
    pub problem_id: ProblemId,
    pub judge_version: i64,
    pub contest_id: Option<ContestId>,
    /// Effective limits resolved from `COALESCE(contest_problem.*, problem.*)`.
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
}

/// Internal RabbitMQ task payload. This type is intentionally not schema-exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalJudgeTask {
    pub submit_id: SubmissionId,
    pub problem_id: ProblemId,
    pub contest_id: Option<ContestId>,
    pub problem_judge_version: i64,
    pub submission_judge_version: i64,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JudgeResultState {
    Started,
    Progress,
    Finished,
}

/// Internal RabbitMQ result payload. This type is intentionally not schema-exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalJudgeResult {
    pub submit_id: SubmissionId,
    pub problem_judge_version: i64,
    pub submission_judge_version: i64,
    pub state: JudgeResultState,
    pub status: i16,
    pub passed_cases: Option<i32>,
    pub total_cases: Option<i32>,
    pub time_ms: Option<i32>,
    pub memory_kb: Option<i32>,
    pub judger_node: Option<String>,
    pub error_message: Option<String>,
    pub compile_output: Option<String>,
    pub updated_at: i64,
}

impl InternalJudgeResult {
    pub fn is_stale_for(&self, current_submission_judge_version: i64) -> bool {
        self.submission_judge_version < current_submission_judge_version
    }
}

#[cfg(test)]
mod internal_contract_tests {
    use super::*;

    #[test]
    fn result_round_trips_json_with_separate_versions() {
        let result = InternalJudgeResult {
            submit_id: SubmissionId::new(42).unwrap(),
            problem_judge_version: 3,
            submission_judge_version: 9,
            state: JudgeResultState::Finished,
            status: 4,
            passed_cases: Some(5),
            total_cases: Some(5),
            time_ms: Some(12),
            memory_kb: Some(1024),
            judger_node: Some("node-a".to_owned()),
            error_message: None,
            compile_output: None,
            updated_at: 100,
        };
        let encoded = serde_json::to_string(&result).unwrap();
        let decoded: InternalJudgeResult = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, result);
        assert_eq!(decoded.problem_judge_version, 3);
        assert_eq!(decoded.submission_judge_version, 9);
    }

    #[test]
    fn stale_submission_attempt_is_detected() {
        let result = InternalJudgeResult {
            submit_id: SubmissionId::new(1).unwrap(),
            problem_judge_version: 100,
            submission_judge_version: 4,
            state: JudgeResultState::Progress,
            status: 6,
            passed_cases: None,
            total_cases: None,
            time_ms: None,
            memory_kb: None,
            judger_node: None,
            error_message: None,
            compile_output: None,
            updated_at: 1,
        };
        assert!(result.is_stale_for(5));
        assert!(!result.is_stale_for(4));
    }
}
