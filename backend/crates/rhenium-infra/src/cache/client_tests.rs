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
        completed_cases: None,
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
    assert_eq!(fields.len(), 10);
    assert!(json["completed_cases"].is_null());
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
    for completed in [-1, 4, 6] {
        value.completed_cases = Some(completed);
        assert!(value.validate().is_err());
    }
    value.completed_cases = Some(5);
    assert!(value.validate().is_ok());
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

struct StatusUpdate {
    description: &'static str,
    current: JudgeStatusCache,
    incoming: JudgeStatusCache,
    expected: Option<JudgeStatusCache>,
    legacy_key_missing: bool,
}

fn status_updates() -> Vec<StatusUpdate> {
    use JudgeStatus::{Accepted, Compiling, Judging, Pending, WrongAnswer};

    let payload = |version, stage, (completed, passed)| JudgeStatusCache {
        submit_id: SubmissionId(NonZeroI64::MAX),
        completed_cases: completed,
        total_cases: Some(5),
        ..status(version, stage, passed)
    };
    let judging = |counts| payload(2, Judging, counts);
    let legacy = judging((None, Some(3)));
    let zero = judging((Some(0), Some(0)));
    let non_ac_one = judging((Some(1), Some(0)));
    let non_ac_two = judging((Some(2), Some(0)));
    let two_one = judging((Some(2), Some(1)));
    let three_three = judging((Some(3), Some(3)));
    let four_three = judging((Some(4), Some(3)));
    let terminal = payload(2, Accepted, (Some(5), Some(5)));
    let pending = payload(3, Pending, (Some(0), Some(0)));
    let high_version_judging = payload(9_007_199_254_740_992, Judging, (Some(4), Some(3)));
    let high_version_pending = payload(9_007_199_254_740_993, Pending, (Some(0), Some(0)));

    [
        ("late start after omitted field", &legacy, &zero, None, true),
        ("late start after null", &legacy, &zero, None, false),
        (
            "legacy lower bound",
            &legacy,
            &judging((Some(2), Some(2))),
            None,
            false,
        ),
        (
            "equal-value upgrade",
            &legacy,
            &three_three,
            Some(&three_three),
            true,
        ),
        (
            "explicit progress",
            &three_three,
            &four_three,
            Some(&four_three),
            false,
        ),
        ("legacy merge", &two_one, &legacy, Some(&three_three), false),
        (
            "legacy equal to completed",
            &two_one,
            &judging((None, Some(2))),
            None,
            false,
        ),
        (
            "legacy to legacy",
            &judging((None, Some(1))),
            &legacy,
            Some(&legacy),
            false,
        ),
        (
            "first known progress",
            &judging((None, None)),
            &zero,
            Some(&zero),
            true,
        ),
        (
            "non-AC progress 1",
            &zero,
            &non_ac_one,
            Some(&non_ac_one),
            false,
        ),
        (
            "non-AC progress 2",
            &non_ac_one,
            &non_ac_two,
            Some(&non_ac_two),
            false,
        ),
        (
            "passed count advanced",
            &non_ac_two,
            &two_one,
            Some(&two_one),
            false,
        ),
        ("duplicate update", &two_one, &two_one, None, false),
        (
            "passed count regressed",
            &three_three,
            &judging((Some(4), Some(2))),
            None,
            false,
        ),
        (
            "passed count absent",
            &three_three,
            &judging((Some(4), None)),
            None,
            false,
        ),
        (
            "all counts absent",
            &judging((None, None)),
            &judging((None, None)),
            None,
            true,
        ),
        ("older version", &pending, &terminal, None, false),
        (
            "earlier stage",
            &three_three,
            &payload(2, Compiling, (Some(0), Some(0))),
            None,
            false,
        ),
        (
            "new version reset",
            &four_three,
            &pending,
            Some(&pending),
            false,
        ),
        (
            "new 64-bit version",
            &high_version_judging,
            &high_version_pending,
            Some(&high_version_pending),
            false,
        ),
        (
            "older 64-bit version",
            &high_version_pending,
            &high_version_judging,
            None,
            false,
        ),
        (
            "terminal state",
            &four_three,
            &terminal,
            Some(&terminal),
            false,
        ),
        (
            "judging after terminal",
            &terminal,
            &four_three,
            None,
            false,
        ),
        (
            "duplicate terminal",
            &terminal,
            &payload(2, WrongAnswer, (Some(1), Some(0))),
            None,
            false,
        ),
    ]
    .into_iter()
    .map(
        |(description, current, incoming, expected, legacy_key_missing)| StatusUpdate {
            description,
            current: current.clone(),
            incoming: incoming.clone(),
            expected: expected.cloned(),
            legacy_key_missing,
        },
    )
    .collect()
}

impl StatusUpdate {
    fn current_json(&self) -> Result<String, serde_json::Error> {
        let mut value = serde_json::to_value(&self.current)?;
        if self.legacy_key_missing {
            if let Some(object) = value.as_object_mut() {
                object.remove("completed_cases");
            }
        }
        serde_json::to_string(&value)
    }
}

#[test]
fn status_cas_orders_versions_ranks_and_progress() -> Result<(), Box<dyn std::error::Error>> {
    for case in status_updates() {
        let current = serde_json::from_str(&case.current_json()?)?;
        assert_eq!(
            JudgeStatusCache::accepts_update(&current, &case.incoming),
            case.expected.is_some(),
            "{}",
            case.description
        );
        assert_eq!(
            JudgeStatusCache::merge_update(&current, &case.incoming),
            case.expected,
            "{}",
            case.description
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires isolated Redis via RHENIUM_PART2_REDIS_URL"]
async fn status_cas_redis_matches_rust_table() -> Result<(), Box<dyn std::error::Error>> {
    use crate::cache::{CacheClient, RedisKey};
    use redis::AsyncCommands;

    let client = redis::Client::open(std::env::var("RHENIUM_PART2_REDIS_URL")?)?;
    let cache = CacheClient::new(redis::aio::ConnectionManager::new(client).await?);
    let mut conn = cache.redis_conn();
    for case in status_updates() {
        let id = case.current.submit_id;
        let key = RedisKey::SubmissionStatus(id).as_key();
        if conn.exists::<_, bool>(&key).await? {
            return Err("judge status test key already exists".into());
        }
        conn.set_ex::<_, _, ()>(&key, case.current_json()?, 60)
            .await?;
        let applied = cache.upsert_submission_status_cas(&case.incoming).await;
        let observed = cache.get_submission_status(id).await;
        conn.del::<_, ()>(&key).await?;
        assert_eq!(applied?, case.expected.is_some(), "{}", case.description);
        assert_eq!(
            observed?,
            case.expected.or(Some(case.current)),
            "{}",
            case.description
        );
    }
    Ok(())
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
