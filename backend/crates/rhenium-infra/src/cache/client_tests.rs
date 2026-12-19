use super::{
    cached_version_from_json, decode_cached_judge_status, queue_ahead_from_zrank, JudgeStatusCache,
};
use rhenium_core::{JudgeStatus, SubmissionId};
use std::num::NonZeroI64;

#[test]
fn cache_503_redacts_redis_error_detail() {
    use rhenium_core::{AppError, ErrorCode};

    let error = redis::RedisError::from((
        redis::ErrorKind::ResponseError,
        "Redis operation failed",
        "sensitive-server-detail".to_owned(),
    ));
    let metrics = crate::cache::CacheMetrics::default();
    let public_error = crate::cache::locked::redis_unavailable(&metrics, "test_e1", "read", &error);
    assert_eq!(metrics.snapshot().redis_errors, 1);
    assert!(matches!(
        public_error,
        AppError::Business { code: ErrorCode::ServiceUnavailable, message, details: None }
            if message == "cache service temporarily unavailable"
    ));
}

fn locked_cache_spec() -> crate::cache::CacheLoadSpec<'static> {
    crate::cache::CacheLoadSpec::new(
        "user_7_e3",
        "e3",
        15_000,
        (rhenium_core::ErrorCode::UserNotFound, "missing"),
        crate::config::CacheConfig::default(),
    )
}

fn cache_envelope(
    epoch_tuple: &str,
    valid_until_ms: Option<i64>,
) -> crate::cache::CacheEnvelope<serde_json::Value> {
    crate::cache::CacheEnvelope {
        schema_ver: 1,
        epoch_tuple: epoch_tuple.to_owned(),
        published_at_ms: 100,
        valid_until_ms,
        entry: crate::cache::CacheEntry::Found(serde_json::json!({"id": 7})),
    }
}

#[test]
fn cache_envelope_accepts_only_supported_schema_and_expected_epoch() {
    let expected = locked_cache_spec();
    let valid = serde_json::to_string(&cache_envelope("e3", None)).unwrap();
    assert_eq!(
        crate::cache::CacheEnvelope::decode::<serde_json::Value>(&valid, &expected)
            .unwrap()
            .entry,
        crate::cache::CacheEntry::Found(serde_json::json!({"id": 7}))
    );
    let wrong_epoch = serde_json::to_string(&cache_envelope("e2", None)).unwrap();
    assert!(
        crate::cache::CacheEnvelope::decode::<serde_json::Value>(&wrong_epoch, &expected).is_none()
    );
    let mut unsupported = cache_envelope("e3", None);
    unsupported.schema_ver = 2;
    let unsupported = serde_json::to_string(&unsupported).unwrap();
    assert!(
        crate::cache::CacheEnvelope::decode::<serde_json::Value>(&unsupported, &expected).is_none()
    );
    assert!(crate::cache::CacheEnvelope::decode::<serde_json::Value>("{bad", &expected).is_none());
}

#[test]
fn cache_envelope_rejects_a_crossed_validity_boundary() {
    let expected = locked_cache_spec();
    let raw = serde_json::to_string(&cache_envelope("e3", Some(0))).unwrap();
    assert!(crate::cache::CacheEnvelope::decode::<serde_json::Value>(&raw, &expected).is_none());
}

fn status(version: i64, status: JudgeStatus, passed_cases: Option<i32>) -> JudgeStatusCache {
    JudgeStatusCache {
        submit_id: SubmissionId(NonZeroI64::new(9).unwrap()),
        submission_judge_version: version,
        status,
        passed_cases,
        total_cases: Some(100),
        time_ms: Some(125),
        memory_kb: Some(2048),
        judger_node: Some("judge-a".to_owned()),
        updated_at: 1_700_000_000,
    }
}

#[test]
fn status_serialization_contains_only_bounded_metadata() {
    let json = serde_json::to_value(status(3, JudgeStatus::Judging, Some(5))).unwrap();
    let fields = json.as_object().unwrap();
    assert_eq!(fields.len(), 9);
    assert_eq!(json["submit_id"], 9);
    assert_eq!(json["submission_judge_version"], 3);
    assert_eq!(json["status"], 7);
    assert_eq!(json["passed_cases"], 5);
    assert_eq!(json["total_cases"], 100);
    assert_eq!(json["time_ms"], 125);
    assert_eq!(json["memory_kb"], 2048);
    assert_eq!(json["judger_node"], "judge-a");
    assert_eq!(json["updated_at"], 1_700_000_000_i64);
    assert!(json.get("source_code").is_none());
    assert!(json.get("diagnostic").is_none());
    let mut optional_fields = status(3, JudgeStatus::Judging, Some(5));
    optional_fields.time_ms = None;
    optional_fields.memory_kb = None;
    optional_fields.judger_node = None;
    let optional_json = serde_json::to_value(optional_fields).unwrap();
    assert!(optional_json["time_ms"].is_null());
    assert!(optional_json["memory_kb"].is_null());
    assert!(optional_json["judger_node"].is_null());
    optional_fields_counts_assertions();
}

#[test]
fn cache_status_decode_rejects_mismatched_ids_and_invalid_counts() {
    let cached = status(2, JudgeStatus::Judging, Some(1));
    let raw = serde_json::to_string(&cached).unwrap();
    assert!(decode_cached_judge_status(SubmissionId::new(8).unwrap(), &raw).is_none());
    assert!(decode_cached_judge_status(cached.submit_id, &raw).is_some());
    let mut invalid = cached;
    invalid.passed_cases = Some(-1);
    assert!(decode_cached_judge_status(
        invalid.submit_id,
        &serde_json::to_string(&invalid).unwrap()
    )
    .is_none());
}

#[test]
fn validates_optional_signed_metrics() {
    let mut value = status(3, JudgeStatus::Judging, None);
    value.total_cases = None;
    assert!(value.validate().is_ok());
    value.passed_cases = Some(-1);
    assert!(value.validate().is_err());
    value.passed_cases = Some(5);
    value.total_cases = Some(4);
    assert!(value.validate().is_err());
    value.total_cases = Some(5);
    value.time_ms = Some(-1);
    assert!(value.validate().is_err());
    value.time_ms = None;
    value.memory_kb = Some(-1);
    assert!(value.validate().is_err());
}

fn optional_fields_counts_assertions() {
    let mut missing_counts = status(3, JudgeStatus::Judging, None);
    missing_counts.total_cases = None;
    let json = serde_json::to_value(missing_counts).unwrap();
    assert!(json["passed_cases"].is_null());
    assert!(json["total_cases"].is_null());
}

#[test]
fn status_cas_orders_versions_ranks_and_progress() {
    let judging = status(2, JudgeStatus::Judging, Some(4));
    assert!(JudgeStatusCache::accepts_update(
        &judging,
        &status(3, JudgeStatus::Pending, Some(0))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &judging,
        &status(1, JudgeStatus::Judging, Some(99))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &judging,
        &status(2, JudgeStatus::Compiling, Some(0))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &judging,
        &status(2, JudgeStatus::Judging, Some(3))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &judging,
        &status(2, JudgeStatus::Judging, Some(4))
    ));
    assert!(JudgeStatusCache::accepts_update(
        &judging,
        &status(2, JudgeStatus::Judging, Some(5))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &judging,
        &status(2, JudgeStatus::Judging, None)
    ));
    assert!(JudgeStatusCache::accepts_update(
        &status(2, JudgeStatus::Judging, None),
        &status(2, JudgeStatus::Judging, Some(5))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &status(2, JudgeStatus::Judging, None),
        &status(2, JudgeStatus::Judging, None)
    ));
    assert!(JudgeStatusCache::accepts_update(
        &judging,
        &status(2, JudgeStatus::Accepted, Some(0))
    ));
    let pending = status(4, JudgeStatus::Pending, Some(0));
    assert!(!JudgeStatusCache::accepts_update(
        &pending,
        &status(4, JudgeStatus::Pending, Some(0))
    ));
    assert!(JudgeStatusCache::accepts_update(
        &pending,
        &status(4, JudgeStatus::Compiling, Some(0))
    ));
    let compiling = status(4, JudgeStatus::Compiling, Some(0));
    assert!(!JudgeStatusCache::accepts_update(
        &compiling,
        &status(4, JudgeStatus::Compiling, Some(0))
    ));
    let terminal = status(4, JudgeStatus::Accepted, Some(0));
    assert!(!JudgeStatusCache::accepts_update(
        &terminal,
        &status(4, JudgeStatus::TimeLimitExceeded, Some(0))
    ));
    assert!(!JudgeStatusCache::accepts_update(
        &terminal,
        &status(4, JudgeStatus::Judging, Some(10))
    ));
}

#[test]
fn state_ranks_match_judge_lifecycle() {
    assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Pending), 1);
    assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Compiling), 2);
    assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Judging), 3);
    assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Accepted), 4);
}

#[test]
fn corrupt_or_unknown_cached_status_falls_back_to_database() {
    let submission_id = SubmissionId(NonZeroI64::new(9).unwrap());
    let valid = serde_json::to_string(&status(3, JudgeStatus::Judging, Some(5))).unwrap();
    assert_eq!(
        decode_cached_judge_status(submission_id, &valid),
        Some(status(3, JudgeStatus::Judging, Some(5)))
    );
    assert!(decode_cached_judge_status(submission_id, "{broken").is_none());
    let unknown_status = valid.replace("\"status\":7", "\"status\":99");
    assert!(decode_cached_judge_status(submission_id, &unknown_status).is_none());
}

#[test]
fn absent_zrank_is_distinct_from_first_position() {
    assert_eq!(queue_ahead_from_zrank(None).unwrap(), None);
    assert_eq!(queue_ahead_from_zrank(Some(0)).unwrap(), Some(0));
    assert_eq!(queue_ahead_from_zrank(Some(3)).unwrap(), Some(3));
}

#[test]
fn malformed_or_versionless_cached_json_is_replaceable() {
    assert_eq!(cached_version_from_json("{"), None);
    assert_eq!(cached_version_from_json("[]"), None);
    assert_eq!(cached_version_from_json("{}"), None);
    assert_eq!(
        cached_version_from_json(r#"{"submission_judge_version":null}"#),
        None
    );
    assert_eq!(
        cached_version_from_json(r#"{"submission_judge_version":"bad"}"#),
        None
    );
    assert_eq!(
        cached_version_from_json(r#"{"submission_judge_version":2}"#),
        Some(2.0)
    );
}

#[test]
fn submission_rate_limit_keys_are_distinct_and_expire() {
    use crate::cache::RedisKey;
    use rhenium_core::UserId;

    let user = UserId::new(42).unwrap();
    for (key, name, seconds) in [
        (
            RedisKey::SubmissionCooldown(user),
            "rhenium:submission:cooldown:42",
            3,
        ),
        (
            RedisKey::SubmissionMinuteWindow(user),
            "rhenium:submission:rate_min:42",
            60,
        ),
    ] {
        assert_eq!(key.as_key(), name);
        assert_eq!(key.default_ttl().resolve_secs(), Some(seconds));
        assert!(!key.is_lock_key());
    }
}
