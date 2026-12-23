use serde::de::Error as DeError;
use serde::{Deserialize, Serialize};
use serde::{Deserializer, Serializer};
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

impl utoipa::PartialSchema for JudgeStatus {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{ObjectBuilder, Type};
        ObjectBuilder::new()
            .schema_type(Type::Integer)
            .enum_values(Some([-4_i16, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 10]))
            .into()
    }
}

impl ToSchema for JudgeStatus {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum ProblemUserStatus {
    Ac,
    Wa,
    Tle,
    Mle,
    Re,
    Ce,
}

impl ProblemUserStatus {
    pub fn from_problem_submission(status: JudgeStatus) -> Self {
        Self::from_contest_submission(status).unwrap_or(Self::Re)
    }

    pub const fn from_contest_submission(status: JudgeStatus) -> Option<Self> {
        match status {
            JudgeStatus::Accepted => Some(Self::Ac),
            JudgeStatus::WrongAnswer => Some(Self::Wa),
            JudgeStatus::TimeLimitExceeded => Some(Self::Tle),
            JudgeStatus::MemoryLimitExceeded => Some(Self::Mle),
            JudgeStatus::RuntimeError => Some(Self::Re),
            JudgeStatus::CompileError => Some(Self::Ce),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum JudgeCaseMode {
    #[default]
    FailFast,
    AllCases,
}

impl JudgeCaseMode {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::FailFast => "fail_fast",
            Self::AllCases => "all_cases",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "fail_fast" => Some(Self::FailFast),
            "all_cases" => Some(Self::AllCases),
            _ => None,
        }
    }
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
    pub language_id: i64,
    pub language_name: String,
    pub compile_command: Option<String>,
    pub judge_mode: String,
    #[serde(default)]
    pub judge_case_mode: JudgeCaseMode,
    pub remove_end_blank: bool,
    pub spj_code: Option<String>,
    pub spj_language: Option<String>,
    pub code: String,
    pub cases: Vec<InternalJudgeCaseSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalJudgeCaseSpec {
    pub case_id: i64,
    pub seq: i32,
    pub input_file: String,
    pub output_file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalJudgeCaseResult {
    pub case_id: i64,
    pub seq: i32,
    pub status: JudgeStatus,
    pub time_ms: i32,
    pub memory_kb: i32,
    pub checker_message: Option<String>,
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
    #[serde(default)]
    pub completed_cases: Option<i32>,
    pub passed_cases: Option<i32>,
    pub total_cases: Option<i32>,
    pub time_ms: Option<i32>,
    pub memory_kb: Option<i32>,
    pub judger_node: Option<String>,
    pub error_message: Option<String>,
    pub compile_output: Option<String>,
    pub updated_at: i64,
    #[serde(default)]
    pub cases: Vec<InternalJudgeCaseResult>,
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
            completed_cases: Some(5),
            passed_cases: Some(5),
            total_cases: Some(5),
            time_ms: Some(12),
            memory_kb: Some(1024),
            judger_node: Some("node-a".to_owned()),
            error_message: None,
            compile_output: None,
            updated_at: 100,
            cases: vec![InternalJudgeCaseResult {
                case_id: 3,
                seq: 1,
                status: JudgeStatus::Accepted,
                time_ms: 12,
                memory_kb: 1024,
                checker_message: None,
            }],
        };
        let encoded = serde_json::to_string(&result).unwrap();
        let decoded: InternalJudgeResult = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, result);
        assert_eq!(decoded.problem_judge_version, 3);
        assert_eq!(decoded.submission_judge_version, 9);
    }

    #[test]
    fn task_round_trip_and_legacy_result_defaults() {
        let mut json = serde_json::json!({
            "submit_id": 42, "problem_id": 10, "contest_id": null, "problem_judge_version": 2,
            "submission_judge_version": 3, "time_limit_ms": 1000, "memory_limit_mb": 128,
            "stack_limit_mb": 32, "language_id": 1, "language_name": "Rust",
            "compile_command": "rustc", "judge_mode": "normal", "remove_end_blank": true,
            "spj_code": null, "spj_language": null, "code": "fn main() {}",
            "cases": [{"case_id": 5, "seq": 1, "input_file": "1.in", "output_file": "1.out"}]
        });
        let task: InternalJudgeTask = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(task.judge_case_mode, JudgeCaseMode::FailFast);
        json["judge_case_mode"] = serde_json::json!("fail_fast");
        assert_eq!(serde_json::to_value(task).unwrap(), json);

        for mode in [JudgeCaseMode::FailFast, JudgeCaseMode::AllCases] {
            json["judge_case_mode"] = serde_json::json!(mode.as_str());
            let task: InternalJudgeTask = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(task.judge_case_mode, mode);
            assert_eq!(serde_json::to_value(task).unwrap(), json);
            assert_eq!(JudgeCaseMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(JudgeCaseMode::parse("unknown"), None);
        json["judge_case_mode"] = serde_json::json!("unknown");
        assert!(serde_json::from_value::<InternalJudgeTask>(json).is_err());

        let result: InternalJudgeResult = serde_json::from_value(serde_json::json!({
            "submit_id": 42, "problem_judge_version": 2, "submission_judge_version": 3,
            "state": {"state": "finished"}, "status": 0, "updated_at": 123
        }))
        .unwrap();
        assert!(result.cases.is_empty());
        assert_eq!(result.completed_cases, None);
    }

    #[test]
    fn openapi_matches_integer_statuses() {
        use utoipa::PartialSchema;
        let schema = serde_json::to_value(JudgeStatus::schema()).unwrap();
        assert_eq!(schema["type"], "integer");
        assert_eq!(
            schema["enum"],
            serde_json::json!([-4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 10])
        );
    }

    #[test]
    fn stale_submission_attempt_is_detected() {
        let result = InternalJudgeResult {
            submit_id: SubmissionId::new(1).unwrap(),
            problem_judge_version: 100,
            submission_judge_version: 4,
            state: JudgeResultState::Progress,
            status: JudgeStatus::Compiling,
            completed_cases: None,
            passed_cases: None,
            total_cases: None,
            time_ms: None,
            memory_kb: None,
            judger_node: None,
            error_message: None,
            compile_output: None,
            updated_at: 1,
            cases: Vec::new(),
        };
        assert!(result.is_stale_for(5));
        assert!(!result.is_stale_for(4));
    }
}

#[cfg(test)]
mod judge_status_tests {
    use super::{JudgeStatus, ProblemUserStatus};

    #[test]
    fn problem_status_maps_only_the_six_display_verdicts_in_contests() {
        let cases = [
            (JudgeStatus::Accepted, Some("AC")),
            (JudgeStatus::WrongAnswer, Some("WA")),
            (JudgeStatus::TimeLimitExceeded, Some("TLE")),
            (JudgeStatus::MemoryLimitExceeded, Some("MLE")),
            (JudgeStatus::RuntimeError, Some("RE")),
            (JudgeStatus::CompileError, Some("CE")),
            (JudgeStatus::Cancelled, None),
            (JudgeStatus::PresentationError, None),
            (JudgeStatus::SystemError, None),
            (JudgeStatus::Pending, None),
            (JudgeStatus::Compiling, None),
            (JudgeStatus::Judging, None),
            (JudgeStatus::SubmittedFailed, None),
        ];
        for (verdict, expected) in cases {
            assert_eq!(
                serde_json::to_value(ProblemUserStatus::from_contest_submission(verdict)).ok(),
                Some(serde_json::json!(expected))
            );
            assert_eq!(
                serde_json::to_value(ProblemUserStatus::from_problem_submission(verdict)).ok(),
                Some(serde_json::json!(expected.unwrap_or("RE")))
            );
        }
    }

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
