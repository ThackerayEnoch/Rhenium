use serde::{Deserialize, Serialize};
use sqlx::postgres::PgDatabaseError;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Postgres, Transaction};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub use crate::epoch::{
    bump_cache_epoch, bump_cache_epochs_batch, confirm_session_revocations_batch,
    due_session_revocations, enqueue_session_revocations, load_cache_epochs,
    retry_session_revocation, retry_session_revocations_batch, SessionRevocation,
};

pub type PgPool = sqlx::PgPool;

/// Keep related reads on one PostgreSQL snapshot.
pub async fn begin_read_snapshot(
    pool: &PgPool,
) -> rhenium_core::AppResult<Transaction<'static, Postgres>> {
    let mut tx = pool
        .begin()
        .await
        .map_err(rhenium_core::AppError::internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(rhenium_core::AppError::internal)?;
    Ok(tx)
}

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
#[path = "db_tests.rs"]
mod db_tests;
