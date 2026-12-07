use serde::de::Error as DeError;
use serde::{Deserialize, Serialize};
use serde::{Deserializer, Serializer};
use ts_rs::TS;
use utoipa::ToSchema;

use crate::{ContestId, ProblemId, SubmissionId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i16)]
pub enum JudgeStatus {
    Cancelled = -4,
    PresentationError = -3,
    CompileError = -2,
    WrongAnswer = -1,
    Accepted = 0,
    TimeLimitExceeded = 1,
    MemoryLimitExceeded = 2,
    RuntimeError = 3,
    SystemError = 4,
    Pending = 5,
    Compiling = 6,
    Judging = 7,
    SubmittedFailed = 10,
}

impl JudgeStatus {
    pub const fn as_i16(self) -> i16 {
        self as i16
    }

    pub const fn from_i16(raw: i16) -> Option<Self> {
        match raw {
            -4 => Some(Self::Cancelled),
            -3 => Some(Self::PresentationError),
            -2 => Some(Self::CompileError),
            -1 => Some(Self::WrongAnswer),
            0 => Some(Self::Accepted),
            1 => Some(Self::TimeLimitExceeded),
            2 => Some(Self::MemoryLimitExceeded),
            3 => Some(Self::RuntimeError),
            4 => Some(Self::SystemError),
            5 => Some(Self::Pending),
            6 => Some(Self::Compiling),
            7 => Some(Self::Judging),
            10 => Some(Self::SubmittedFailed),
            _ => None,
        }
    }

    pub const fn is_intermediate(self) -> bool {
        matches!(self, Self::Pending | Self::Compiling | Self::Judging)
    }

    pub const fn state_rank(self) -> u8 {
        match self {
            Self::Pending => 1,
            Self::Compiling => 2,
            Self::Judging => 3,
            _ => 4,
        }
    }
}

impl Serialize for JudgeStatus {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_i16(self.as_i16())
    }
}

impl<'de> Deserialize<'de> for JudgeStatus {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = i16::deserialize(deserializer)?;
        Self::from_i16(raw).ok_or_else(|| D::Error::custom(format!("invalid judge status {raw}")))
    }
}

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
    pub status: JudgeStatus,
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
            status: JudgeStatus::SystemError,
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
            status: JudgeStatus::Compiling,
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

#[cfg(test)]
mod judge_status_tests {
    use super::JudgeStatus;

    #[test]
    fn all_status_codes_round_trip_as_json_integers() {
        let statuses = [
            JudgeStatus::Cancelled,
            JudgeStatus::PresentationError,
            JudgeStatus::CompileError,
            JudgeStatus::WrongAnswer,
            JudgeStatus::Accepted,
            JudgeStatus::TimeLimitExceeded,
            JudgeStatus::MemoryLimitExceeded,
            JudgeStatus::RuntimeError,
            JudgeStatus::SystemError,
            JudgeStatus::Pending,
            JudgeStatus::Compiling,
            JudgeStatus::Judging,
            JudgeStatus::SubmittedFailed,
        ];
        for status in statuses {
            let encoded = serde_json::to_string(&status).unwrap();
            assert_eq!(encoded, status.as_i16().to_string());
            assert_eq!(
                serde_json::from_str::<JudgeStatus>(&encoded).unwrap(),
                status
            );
        }
    }

    #[test]
    fn only_lifecycle_states_are_intermediate_and_have_progress_ranks() {
        let statuses = [
            (JudgeStatus::Pending, true, 1),
            (JudgeStatus::Compiling, true, 2),
            (JudgeStatus::Judging, true, 3),
            (JudgeStatus::Accepted, false, 4),
            (JudgeStatus::Cancelled, false, 4),
            (JudgeStatus::SubmittedFailed, false, 4),
        ];
        for (status, intermediate, rank) in statuses {
            assert_eq!(status.is_intermediate(), intermediate);
            assert_eq!(status.state_rank(), rank);
        }
    }

    #[test]
    fn invalid_status_codes_are_rejected() {
        for raw in [8, 9, 99, -99] {
            assert!(serde_json::from_str::<JudgeStatus>(&raw.to_string()).is_err());
        }
    }
}
