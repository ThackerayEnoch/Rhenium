use serde::{Deserialize, Serialize};
use sqlx::postgres::PgDatabaseError;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Postgres, Transaction};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub type PgPool = sqlx::PgPool;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PgErrorKind {
    UniqueViolation { constraint: Option<String> },
    CheckViolation { constraint: Option<String> },
    NotNullViolation { column: Option<String> },
    InvalidTextRepresentation,
    SerializationOrDeadlock,
    Other,
}

pub fn classify_pg_code(
    code: Option<&str>,
    constraint: Option<&str>,
    column: Option<&str>,
) -> PgErrorKind {
    match code {
        Some("23505") => PgErrorKind::UniqueViolation {
            constraint: constraint.map(str::to_owned),
        },
        Some("23514") => PgErrorKind::CheckViolation {
            constraint: constraint.map(str::to_owned),
        },
        Some("23502") => PgErrorKind::NotNullViolation {
            column: column.map(str::to_owned),
        },
        Some("22P02") => PgErrorKind::InvalidTextRepresentation,
        Some("40001" | "40P01") => PgErrorKind::SerializationOrDeadlock,
        _ => PgErrorKind::Other,
    }
}

pub fn classify_sqlx_error(error: &sqlx::Error) -> PgErrorKind {
    let sqlx::Error::Database(database_error) = error else {
        return PgErrorKind::Other;
    };
    let column = database_error
        .try_downcast_ref::<PgDatabaseError>()
        .and_then(PgDatabaseError::column);
    classify_pg_code(
        database_error.code().as_deref(),
        database_error.constraint(),
        column,
    )
}

pub fn is_unique_violation(error: &sqlx::Error, expected_constraint: Option<&str>) -> bool {
    is_unique_violation_kind(&classify_sqlx_error(error), expected_constraint)
}

pub fn is_unique_violation_kind(kind: &PgErrorKind, expected_constraint: Option<&str>) -> bool {
    match (kind, expected_constraint) {
        (PgErrorKind::UniqueViolation { .. }, None) => true,
        (PgErrorKind::UniqueViolation { constraint }, Some(expected)) => {
            constraint.as_deref() == Some(expected)
        }
        _ => false,
    }
}

pub fn map_db_error(error: sqlx::Error) -> rhenium_core::AppError {
    rhenium_core::AppError::internal(error)
}

pub type TxFuture<'a, T> = Pin<Box<dyn Future<Output = rhenium_core::AppResult<T>> + Send + 'a>>;

pub async fn in_transaction<T, F>(pool: &PgPool, work: F) -> rhenium_core::AppResult<T>
where
    F: for<'a> FnOnce(&'a mut Transaction<'_, Postgres>) -> TxFuture<'a, T>,
{
    run_transaction_lifecycle(
        || async { pool.begin().await.map_err(map_db_error) },
        work,
        |transaction| async move { transaction.commit().await.map_err(map_db_error) },
        |transaction| async move { transaction.rollback().await.map_err(map_db_error) },
    )
    .await
}

async fn run_transaction_lifecycle<
    T,
    State,
    Begin,
    BeginFuture,
    Work,
    Commit,
    CommitFuture,
    Rollback,
    RollbackFuture,
>(
    begin: Begin,
    work: Work,
    commit: Commit,
    rollback: Rollback,
) -> rhenium_core::AppResult<T>
where
    Begin: FnOnce() -> BeginFuture,
    BeginFuture: Future<Output = rhenium_core::AppResult<State>>,
    Work: for<'a> FnOnce(&'a mut State) -> TxFuture<'a, T>,
    Commit: FnOnce(State) -> CommitFuture,
    CommitFuture: Future<Output = rhenium_core::AppResult<()>>,
    Rollback: FnOnce(State) -> RollbackFuture,
    RollbackFuture: Future<Output = rhenium_core::AppResult<()>>,
{
    let mut state = begin().await?;
    match work(&mut state).await {
        Ok(value) => {
            commit(state).await?;
            Ok(value)
        }
        Err(error) => {
            if let Err(rollback_error) = rollback(state).await {
                tracing::warn!(error = %rollback_error, "PostgreSQL transaction rollback failed");
            }
            Err(error)
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PgConfig {
    pub database_url: String,
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout_secs: u64,
    pub idle_timeout_secs: u64,
    pub max_lifetime_secs: u64,
}

impl Default for PgConfig {
    fn default() -> Self {
        Self {
            database_url: String::new(),
            max_connections: 20,
            min_connections: 2,
            acquire_timeout_secs: 5,
            idle_timeout_secs: 600,
            max_lifetime_secs: 1800,
        }
    }
}

impl PgConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if self.database_url.trim().is_empty()
            || self.max_connections == 0
            || self.min_connections > self.max_connections
            || self.acquire_timeout_secs == 0
            || self.idle_timeout_secs == 0
            || self.max_lifetime_secs == 0
        {
            return Err(rhenium_core::AppError::internal(
                "invalid PostgreSQL pool configuration",
            ));
        }
        Ok(())
    }

    pub async fn connect(&self) -> rhenium_core::AppResult<PgPool> {
        self.validate()?;
        PgPoolOptions::new()
            .max_connections(self.max_connections)
            .min_connections(self.min_connections)
            .acquire_timeout(Duration::from_secs(self.acquire_timeout_secs))
            .idle_timeout(Duration::from_secs(self.idle_timeout_secs))
            .max_lifetime(Duration::from_secs(self.max_lifetime_secs))
            .connect(&self.database_url)
            .await
            .map_err(rhenium_core::AppError::internal)
    }
}

pub async fn ping(pool: &PgPool) -> rhenium_core::AppResult<()> {
    sqlx::query("SELECT 1")
        .execute(pool)
        .await
        .map_err(rhenium_core::AppError::internal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::{
        classify_pg_code, is_unique_violation_kind, run_transaction_lifecycle, PgConfig,
        PgErrorKind, TxFuture,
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
}
