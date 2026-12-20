pub mod error;
pub mod judge;
pub mod pagination;
pub mod request_context;
pub mod response;
pub mod types;

pub use error::{AppError, AppResult, ErrorCode, InternalErrorDiagnostic};

pub use judge::{
    InternalJudgeCaseResult, InternalJudgeCaseSpec, InternalJudgeResult, InternalJudgeTask,
    JudgeCaseMode, JudgeResultState, JudgeStatus, ProblemUserStatus,
};
pub use pagination::{
    normalize_search_keyword, CursorPageData, CursorPageQuery, NormalizedPage, PageQuery,
};
pub use request_context::{
    current_or_new_trace_id, current_trace_id, resolve_request_id, sanitize_request_id,
    scope_trace_id, RequestContext,
};
pub use response::{ApiResponse, PageData};
pub use types::{ContestId, IssueId, NoticeId, ProblemId, SubmissionId, UserId, UtcDateTime};

#[cfg(test)]
mod datetime_tests {
    use crate::UtcDateTime;

    #[test]
    fn utc_datetime_round_trips_rfc3339_json_and_normalizes_offsets() {
        let utc: UtcDateTime =
            serde_json::from_str("\"2026-01-02T03:04:05Z\"").expect("valid UTC RFC3339 parses");
        assert_eq!(
            serde_json::to_string(&utc).expect("UTC datetime serializes"),
            "\"2026-01-02T03:04:05Z\""
        );

        let offset: UtcDateTime = serde_json::from_str("\"2026-01-02T11:04:05+08:00\"")
            .expect("valid offset RFC3339 parses");
        assert_eq!(
            serde_json::to_string(&offset).expect("normalized datetime serializes"),
            "\"2026-01-02T03:04:05Z\""
        );
        assert!(serde_json::from_str::<UtcDateTime>("\"not a timestamp\"").is_err());
    }

    #[cfg(feature = "sqlx")]
    #[test]
    fn utc_datetime_uses_postgres_timestamptz_encoding() {
        use sqlx::{postgres::PgArgumentBuffer, Encode, Postgres, Type};

        assert!(<UtcDateTime as Type<Postgres>>::compatible(
            &<time::OffsetDateTime as Type<Postgres>>::type_info()
        ));
        let datetime =
            UtcDateTime::from_unix_timestamp(1_767_321_845).expect("timestamp is representable");
        let mut buffer = PgArgumentBuffer::default();
        assert!(matches!(
            datetime.encode_by_ref(&mut buffer),
            Ok(sqlx::encode::IsNull::No)
        ));
        assert!(!buffer.is_empty());
    }
}
