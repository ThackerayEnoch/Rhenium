use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use axum::{
    body::Body,
    extract::FromRef,
    http::{Request, StatusCode},
    Router,
};
use rhenium_auth::AuthSession;
use rhenium_core::{
    AppError, AppResult, ErrorCode, InternalJudgeResult, JudgeResultState, JudgeStatus,
    SubmissionId, UserId,
};
use rhenium_infra::{
    cache::CacheClient, config::SubmissionConfig, error_log::SystemErrorLogger, mq::MqClient,
};
use rhenium_submission::{
    admin_routes,
    consumer::{
        delivery_decision, statistics_bucket, transition, DeliveryDecision, StatisticsBucket,
        Transition,
    },
    shared::{
        check_contest_access, resolve_detail_visibility, ContestPhase, ContestStaffRole,
        DetailVisibility,
    },
    submission_authenticated_routes, submission_optional_routes,
    submit::{check_contest_submission, check_language, check_practice_submission, validate_code},
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;

fn assert_error<T: std::fmt::Debug>(result: AppResult<T>, expected: ErrorCode) {
    assert!(
        matches!(result, Err(AppError::Business { code, .. }) if code == expected),
        "expected {expected:?}, got {result:?}"
    );
}

#[test]
fn code_validation_counts_utf8_bytes() -> Result<(), AppError> {
    for code in ["", " \t\r\n", "\u{2003}", "abc\0def"] {
        assert_error(validate_code(code), ErrorCode::ValidationFailed);
    }
    assert_eq!(validate_code("x")?, 1);
    let maximum = "é".repeat(32_768);
    assert_eq!(validate_code(&maximum)?, 65_536);
    assert_error(
        validate_code(&(maximum + "x")),
        ErrorCode::SubmissionCodeTooLong,
    );
    Ok(())
}

#[test]
fn practice_and_contest_admission_follow_visibility_and_enrollment() {
    use ContestPhase::{Ended, Running, Upcoming};
    use ContestStaffRole::{Collaborator, FullManage, None as Regular, Viewer};
    assert!(check_practice_submission(1, false).is_ok());
    assert_error(
        check_practice_submission(2, false),
        ErrorCode::ProblemHidden,
    );
    assert!(check_practice_submission(2, true).is_ok());
    assert_error(
        check_contest_submission(false, Running, Regular, true),
        ErrorCode::ContestNotFound,
    );
    for role in [Regular, Viewer] {
        assert_error(
            check_contest_submission(true, Running, role, false),
            ErrorCode::ContestAccessDenied,
        );
        assert_error(
            check_contest_submission(true, Upcoming, role, true),
            ErrorCode::ContestNotStarted,
        );
        assert!(check_contest_submission(true, Running, role, true).is_ok());
    }
    for role in [FullManage, Collaborator] {
        assert!(check_contest_submission(false, Upcoming, role, false).is_ok());
        assert!(check_contest_submission(true, Running, role, false).is_ok());
    }
    for role in [Regular, Viewer, FullManage, Collaborator] {
        assert_error(
            check_contest_submission(true, Ended, role, true),
            ErrorCode::ContestEnded,
        );
    }
    assert_error(
        check_contest_access(false, true, Ended, Regular, false, false),
        ErrorCode::ContestNotFound,
    );
    assert!(check_contest_access(true, true, Ended, Regular, false, false).is_ok());
    assert_error(
        check_contest_access(true, false, Ended, Regular, false, false),
        ErrorCode::AuthUnauthorized,
    );
    assert_error(
        check_contest_access(true, false, Running, Regular, true, false),
        ErrorCode::ContestAccessDenied,
    );
    assert_error(
        check_contest_access(true, true, Upcoming, Regular, true, true),
        ErrorCode::ContestNotStarted,
    );
    assert!(check_contest_access(true, false, Running, Regular, true, true).is_ok());
    assert!(check_contest_access(false, false, Upcoming, Viewer, true, false).is_ok());
}

#[test]
fn language_must_be_enabled_and_present_in_every_applicable_set() {
    for (enabled, in_problem, in_contest, allowed) in [
        (true, true, None, true),
        (false, true, None, false),
        (true, false, None, false),
        (true, true, Some(true), true),
        (false, true, Some(true), false),
        (true, false, Some(true), false),
        (true, true, Some(false), false),
    ] {
        let result = check_language(enabled, in_problem, in_contest);
        if allowed {
            assert!(result.is_ok());
        } else {
            assert_error(result, ErrorCode::SubmissionLanguageUnsupported);
        }
    }
}

#[test]
fn detail_visibilities_follow_author_permissions_and_contest_overrides() {
    for (author, view_all, problem, contest, expected) in [
        (false, false, (false, false), None, (false, false, false)),
        (false, false, (true, true), None, (true, true, false)),
        (true, false, (false, false), None, (true, false, true)),
        (true, false, (false, true), None, (true, true, true)),
        (
            false,
            false,
            (true, true),
            Some((false, false)),
            (false, false, false),
        ),
        (
            false,
            false,
            (false, false),
            Some((true, false)),
            (true, false, false),
        ),
        (
            false,
            false,
            (false, false),
            Some((false, true)),
            (false, true, false),
        ),
        (
            true,
            false,
            (true, true),
            Some((false, false)),
            (true, false, true),
        ),
        (
            false,
            true,
            (false, false),
            Some((false, false)),
            (true, true, true),
        ),
    ] {
        assert_eq!(
            resolve_detail_visibility(author, view_all, problem, contest),
            DetailVisibility {
                code: expected.0,
                cases: expected.1,
                error: expected.2,
            }
        );
    }
}

#[test]
fn judge_results_apply_monotonically_only_to_the_current_active_attempt() -> Result<(), AppError> {
    use JudgeStatus::{Accepted, Compiling, Judging, Pending};
    let mut result = InternalJudgeResult {
        submit_id: SubmissionId::new(1).ok_or_else(|| AppError::internal("invalid fixture ID"))?,
        problem_judge_version: 1,
        submission_judge_version: 2,
        state: JudgeResultState::Started,
        status: Compiling,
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
    assert_eq!(transition(Pending, 2, &result), Transition::Advance);
    assert_eq!(transition(Judging, 2, &result), Transition::Ignore);
    result.state = JudgeResultState::Progress;
    result.status = Judging;
    assert_eq!(transition(Compiling, 2, &result), Transition::Advance);
    assert_eq!(transition(Judging, 2, &result), Transition::Advance);
    result.state = JudgeResultState::Finished;
    result.status = Accepted;
    assert_eq!(transition(Pending, 2, &result), Transition::Finish);
    assert_eq!(transition(Judging, 2, &result), Transition::Finish);
    assert_eq!(transition(Accepted, 2, &result), Transition::Ignore);
    assert_eq!(transition(Pending, 3, &result), Transition::Ignore);
    assert_eq!(transition(Pending, 1, &result), Transition::Ignore);
    Ok(())
}

#[test]
fn result_statistics_count_terminal_buckets_and_delivery_disposition() {
    use JudgeStatus as Status;
    use StatisticsBucket as Bucket;
    for (status, expected) in [
        (Status::Accepted, Some(Bucket::Accepted)),
        (Status::WrongAnswer, Some(Bucket::WrongAnswer)),
        (Status::TimeLimitExceeded, Some(Bucket::TimeLimit)),
        (Status::MemoryLimitExceeded, Some(Bucket::MemoryLimit)),
        (Status::RuntimeError, Some(Bucket::RuntimeError)),
        (Status::CompileError, Some(Bucket::CompileError)),
        (Status::Cancelled, Some(Bucket::Other)),
        (Status::PresentationError, Some(Bucket::Other)),
        (Status::SystemError, Some(Bucket::Other)),
        (Status::SubmittedFailed, None),
        (Status::Pending, None),
        (Status::Compiling, None),
        (Status::Judging, None),
    ] {
        assert_eq!(statistics_bucket(status), expected);
    }
    assert_eq!(delivery_decision(&Ok(true)), DeliveryDecision::Ack);
    assert_eq!(delivery_decision(&Ok(false)), DeliveryDecision::DeadLetter);
    assert_eq!(
        delivery_decision(&Err(AppError::internal("database unavailable"))),
        DeliveryDecision::Requeue
    );
}

#[derive(Clone)]
struct RouterState {
    pool: PgPool,
    pool_extractions: Arc<AtomicUsize>,
}

impl FromRef<RouterState> for PgPool {
    fn from_ref(state: &RouterState) -> Self {
        state.pool_extractions.fetch_add(1, Ordering::Relaxed);
        state.pool.clone()
    }
}

impl FromRef<RouterState> for CacheClient {
    fn from_ref(_: &RouterState) -> Self {
        std::panic::resume_unwind(Box::new("guard reached the cache extractor"))
    }
}

impl FromRef<RouterState> for MqClient {
    fn from_ref(_: &RouterState) -> Self {
        std::panic::resume_unwind(Box::new("guard reached the queue extractor"))
    }
}

impl FromRef<RouterState> for SystemErrorLogger {
    fn from_ref(_: &RouterState) -> Self {
        std::panic::resume_unwind(Box::new("guard reached the error logger extractor"))
    }
}

impl FromRef<RouterState> for SubmissionConfig {
    fn from_ref(_: &RouterState) -> Self {
        Self::default()
    }
}

#[tokio::test]
async fn real_factories_enforce_authentication_and_exact_rejudge_permission(
) -> Result<(), Box<dyn std::error::Error>> {
    let pool_extractions = Arc::new(AtomicUsize::new(0));
    let state = RouterState {
        pool: PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/rhenium_submission_router_test")?,
        pool_extractions: Arc::clone(&pool_extractions),
    };
    let app = Router::new()
        .nest(
            "/api",
            submission_optional_routes().merge(submission_authenticated_routes()),
        )
        .nest("/api/admin", admin_routes())
        .with_state(state);
    let ordinary = AuthSession {
        user_id: UserId::new(1).ok_or_else(|| AppError::internal("invalid fixture ID"))?,
        username: "contestant".to_owned(),
        roles: Vec::new(),
        perms: Vec::new(),
        login_ip: None,
        login_at: None,
    };
    let similar_permission = AuthSession {
        perms: vec!["judge:rejudgex".to_owned(), "contest:update".to_owned()],
        ..ordinary.clone()
    };
    for (uri, actor, status) in [
        ("/api/submissions", None, StatusCode::UNAUTHORIZED),
        ("/api/admin/rejudge", None, StatusCode::UNAUTHORIZED),
        ("/api/admin/rejudge", Some(ordinary), StatusCode::FORBIDDEN),
        (
            "/api/admin/rejudge",
            Some(similar_permission),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let mut request = Request::post(uri).body(Body::empty())?;
        if let Some(actor) = actor {
            request.extensions_mut().insert(actor);
        }
        assert_eq!(
            app.clone().oneshot(request).await?.status(),
            status,
            "{uri}"
        );
        assert_eq!(pool_extractions.load(Ordering::Relaxed), 0, "{uri}");
    }
    let request = Request::get("/api/submissions?mine=true&status=0").body(Body::empty())?;
    assert_eq!(
        app.oneshot(request).await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(pool_extractions.load(Ordering::Relaxed), 1);
    Ok(())
}

#[tokio::test]
async fn submission_list_rejects_invalid_problem_ids_during_query_extraction() {
    let state = RouterState {
        pool: PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/submission_query_test")
            .unwrap(),
        pool_extractions: Arc::new(AtomicUsize::new(0)),
    };
    let app = Router::new()
        .nest("/api", submission_optional_routes())
        .with_state(state);
    for invalid in ["", "0", "-1", "abc", "1.5", "9223372036854775808"] {
        let request = Request::get(format!("/api/submissions?problem_id={invalid}"))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{invalid:?}");
    }
}
