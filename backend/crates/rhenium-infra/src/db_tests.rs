use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::{
    classify_pg_code, is_unique_violation_kind, run_transaction_lifecycle, PgConfig, PgErrorKind,
    TxFuture,
};
use rhenium_core::AppError;

fn work_failure<'a>(_: &'a mut ()) -> TxFuture<'a, ()> {
    Box::pin(std::future::ready(Err(AppError::biz(
        rhenium_core::ErrorCode::BadRequest,
        "work failed",
    ))))
}

fn rollback_outcome(fails: bool) -> rhenium_core::AppResult<()> {
    if fails {
        Err(AppError::internal("rollback failed"))
    } else {
        Ok(())
    }
}

#[test]
fn classifies_postgres_sqlstate_codes() {
    assert_eq!(
        classify_pg_code(Some("23505"), Some("users_email_key"), None),
        PgErrorKind::UniqueViolation {
            constraint: Some("users_email_key".to_owned())
        }
    );
    assert_eq!(
        classify_pg_code(Some("23514"), Some("valid_score"), None),
        PgErrorKind::CheckViolation {
            constraint: Some("valid_score".to_owned())
        }
    );
    assert_eq!(
        classify_pg_code(Some("23502"), None, Some("username")),
        PgErrorKind::NotNullViolation {
            column: Some("username".to_owned())
        }
    );
    assert_eq!(
        classify_pg_code(Some("22P02"), None, None),
        PgErrorKind::InvalidTextRepresentation
    );
    for code in ["40001", "40P01"] {
        assert_eq!(
            classify_pg_code(Some(code), None, None),
            PgErrorKind::SerializationOrDeadlock
        );
    }
    assert_eq!(
        classify_pg_code(Some("99999"), None, None),
        PgErrorKind::Other
    );
    assert_eq!(classify_pg_code(None, None, None), PgErrorKind::Other);
}

#[test]
fn unique_violation_checks_optional_constraint_name() {
    let kind = PgErrorKind::UniqueViolation {
        constraint: Some("users_email_key".to_owned()),
    };
    assert!(is_unique_violation_kind(&kind, None));
    assert!(is_unique_violation_kind(&kind, Some("users_email_key")));
    assert!(!is_unique_violation_kind(&kind, Some("users_name_key")));
    assert!(!is_unique_violation_kind(&PgErrorKind::Other, None));
}

#[tokio::test]
async fn transaction_lifecycle_skips_work_when_begin_fails() {
    let called = Arc::new(AtomicUsize::new(0));
    let work_called = Arc::clone(&called);
    let result = run_transaction_lifecycle(
        || async { Err::<(), _>(AppError::internal("begin failed")) },
        move |_| {
            let called = Arc::clone(&work_called);
            Box::pin(async move {
                called.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }) as TxFuture<'_, ()>
        },
        |_| async { Ok(()) },
        |_| async { Ok(()) },
    )
    .await;
    assert!(result.is_err());
    assert_eq!(called.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn transaction_lifecycle_commits_success_without_rollback() {
    let committed = Arc::new(AtomicUsize::new(0));
    let rolled_back = Arc::new(AtomicUsize::new(0));
    let commit_count = Arc::clone(&committed);
    let rollback_count = Arc::clone(&rolled_back);
    let result = run_transaction_lifecycle(
        || async { Ok::<_, AppError>(7_u8) },
        |state| -> TxFuture<'_, u8> { Box::pin(async move { Ok(*state) }) },
        move |_| {
            let count = Arc::clone(&commit_count);
            async move {
                count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        },
        move |_| {
            let count = Arc::clone(&rollback_count);
            async move {
                count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        },
    )
    .await;
    assert!(matches!(result, Ok(7)));
    assert_eq!(committed.load(Ordering::SeqCst), 1);
    assert_eq!(rolled_back.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn transaction_lifecycle_returns_commit_error() {
    let result = run_transaction_lifecycle(
        || async { Ok::<_, AppError>(()) },
        |_| -> TxFuture<'_, ()> { Box::pin(async { Ok(()) }) },
        |_| async { Err(AppError::internal("commit failed")) },
        |_| async { Ok(()) },
    )
    .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn transaction_lifecycle_preserves_work_error_when_rollback_fails() {
    for rollback_fails in [false, true] {
        let rolled_back = Arc::new(AtomicUsize::new(0));
        let rollback_count = Arc::clone(&rolled_back);
        let result = run_transaction_lifecycle(
            || async { Ok::<_, AppError>(()) },
            work_failure,
            |_| async { Ok(()) },
            move |_| {
                rollback_count.fetch_add(1, Ordering::SeqCst);
                std::future::ready(rollback_outcome(rollback_fails))
            },
        )
        .await;
        assert!(matches!(
            result,
            Err(AppError::Business { message, .. }) if message == "work failed"
        ));
        assert_eq!(rolled_back.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn defaults_have_expected_pool_settings() {
    let config = PgConfig::default();
    assert_eq!(config.max_connections, 20);
    assert_eq!(config.min_connections, 2);
    assert_eq!(config.acquire_timeout_secs, 5);
    assert_eq!(config.idle_timeout_secs, 600);
    assert_eq!(config.max_lifetime_secs, 1800);
}

#[test]
fn validates_pool_configuration() {
    let config = PgConfig {
        database_url: "postgres://localhost/test".to_owned(),
        ..PgConfig::default()
    };
    assert!(config.validate().is_ok());
    assert!(PgConfig {
        max_connections: 0,
        ..config.clone()
    }
    .validate()
    .is_err());
    assert!(PgConfig {
        min_connections: 21,
        ..config.clone()
    }
    .validate()
    .is_err());
    assert!(PgConfig {
        acquire_timeout_secs: 0,
        ..config.clone()
    }
    .validate()
    .is_err());
    assert!(PgConfig {
        database_url: String::new(),
        ..config
    }
    .validate()
    .is_err());
}

#[tokio::test]
async fn unreachable_address_fails_fast() {
    let config = PgConfig {
        database_url: "postgres://nobody:nobody@127.0.0.1:1/unreachable".to_owned(),
        acquire_timeout_secs: 1,
        min_connections: 0,
        ..PgConfig::default()
    };
    assert!(config.connect().await.is_err());
}
