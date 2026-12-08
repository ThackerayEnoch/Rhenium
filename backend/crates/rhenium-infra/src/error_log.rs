use std::future::Future;
use std::time::Duration;

use serde_json::{Map, Value};
use sqlx::PgPool;
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::task::JoinHandle;

pub const DEFAULT_ERROR_LOG_CAPACITY: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorService {
    Api,
    Judger,
}

impl ErrorService {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Judger => "judger",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorLevel {
    Warn,
    Error,
    Fatal,
}

impl ErrorLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemErrorRecord {
    pub service: ErrorService,
    pub level: ErrorLevel,
    pub trace_id: Option<String>,
    pub error_code: Option<String>,
    pub message: String,
    pub detail: Option<String>,
    pub context: Value,
}

impl SystemErrorRecord {
    pub fn new(service: ErrorService, message: impl Into<String>) -> Self {
        Self {
            service,
            level: ErrorLevel::Error,
            trace_id: None,
            error_code: None,
            message: normalize_message(message.into()),
            detail: None,
            context: empty_context(),
        }
    }

    pub fn with_level(mut self, level: ErrorLevel) -> Self {
        self.level = level;
        self
    }

    pub fn with_trace_id(mut self, trace_id: impl Into<String>) -> Self {
        self.trace_id = normalize_optional(trace_id.into(), 64);
        self
    }

    pub fn with_error_code(mut self, error_code: impl Into<String>) -> Self {
        self.error_code = normalize_optional(error_code.into(), 64);
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(truncate_chars(&detail.into(), 32_768));
        self
    }

    pub fn with_context(mut self, context: Value) -> Self {
        self.context = normalize_context(context);
        self
    }

    fn normalized(mut self) -> Self {
        self.trace_id = self
            .trace_id
            .and_then(|value| normalize_optional(value, 64));
        self.error_code = self
            .error_code
            .and_then(|value| normalize_optional(value, 64));
        self.message = normalize_message(self.message);
        self.detail = self.detail.map(|value| truncate_chars(&value, 32_768));
        self.context = normalize_context(self.context);
        self
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn normalize_optional(value: String, max_chars: usize) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(truncate_chars(value, max_chars))
    }
}

fn normalize_message(message: String) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        "(empty error message)".to_owned()
    } else {
        truncate_chars(trimmed, 4096)
    }
}

fn empty_context() -> Value {
    Value::Object(Map::new())
}

fn normalize_context(context: Value) -> Value {
    if context.is_object() {
        context
    } else {
        empty_context()
    }
}

#[derive(Clone)]
pub struct SystemErrorLogger {
    tx: mpsc::Sender<SystemErrorRecord>,
}

pub struct SystemErrorLogWorker {
    handle: JoinHandle<()>,
}

impl SystemErrorLogger {
    pub fn spawn(pool: PgPool) -> (Self, SystemErrorLogWorker) {
        Self::spawn_with_capacity(pool, DEFAULT_ERROR_LOG_CAPACITY)
    }

    pub fn spawn_with_capacity(pool: PgPool, capacity: usize) -> (Self, SystemErrorLogWorker) {
        spawn_with_sink(capacity, move |record| {
            let pool = pool.clone();
            async move { insert_record(&pool, record).await }
        })
    }

    pub fn record(&self, entry: SystemErrorRecord) -> bool {
        match self.tx.try_send(entry.normalized()) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                tracing::warn!("System error log queue is full, dropping record");
                false
            }
            Err(TrySendError::Closed(_)) => {
                tracing::warn!("System error log worker is closed, dropping record");
                false
            }
        }
    }
}

impl SystemErrorLogWorker {
    pub async fn shutdown(self, timeout: Duration) {
        let mut handle = self.handle;
        match tokio::time::timeout(timeout, &mut handle).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "System error log worker exited unexpectedly"),
            Err(_) => {
                tracing::warn!(?timeout, "Timed out draining system error log queue");
                handle.abort();
                let _ = handle.await;
            }
        }
    }
}

pub fn spawn_with_sink<F, Fut>(
    capacity: usize,
    sink: F,
) -> (SystemErrorLogger, SystemErrorLogWorker)
where
    F: Fn(SystemErrorRecord) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), String>> + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<SystemErrorRecord>(capacity.max(1));
    let handle = tokio::spawn(async move {
        while let Some(record) = rx.recv().await {
            if let Err(error) = sink(record).await {
                tracing::warn!(%error, "Failed to persist system error log record");
            }
        }
    });
    (SystemErrorLogger { tx }, SystemErrorLogWorker { handle })
}

async fn insert_record(pool: &PgPool, record: SystemErrorRecord) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO system_error_log \
         (service, level, trace_id, error_code, message, detail, context) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(record.service.as_str())
    .bind(record.level.as_str())
    .bind(record.trace_id)
    .bind(record.error_code)
    .bind(record.message)
    .bind(record.detail)
    .bind(sqlx::types::Json(record.context))
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use serde_json::{json, Value};
    use tokio::sync::Notify;

    use super::{
        spawn_with_sink, ErrorLevel, ErrorService, SystemErrorRecord, DEFAULT_ERROR_LOG_CAPACITY,
    };

    fn sink_result_for_attempt(attempt: usize) -> Result<(), String> {
        if attempt == 0 {
            Err("first write failed".to_owned())
        } else {
            Ok(())
        }
    }

    #[test]
    fn enum_values_match_database_values() {
        assert_eq!(ErrorService::Api.as_str(), "api");
        assert_eq!(ErrorService::Judger.as_str(), "judger");
        assert_eq!(ErrorLevel::Warn.as_str(), "WARN");
        assert_eq!(ErrorLevel::Error.as_str(), "ERROR");
        assert_eq!(ErrorLevel::Fatal.as_str(), "FATAL");
        assert_eq!(DEFAULT_ERROR_LOG_CAPACITY, 1024);
    }

    #[test]
    fn record_normalization_is_bounded_and_preserves_utf8() {
        let long_value = "中".repeat(70);
        let record = SystemErrorRecord::new(ErrorService::Api, "  ")
            .with_trace_id(long_value.clone())
            .with_error_code(long_value)
            .with_detail("d".repeat(32_770))
            .with_context(Value::String("invalid context".to_owned()));
        assert_eq!(record.message, "(empty error message)");
        assert_eq!(
            record
                .trace_id
                .as_deref()
                .map(|value| value.chars().count()),
            Some(64)
        );
        assert_eq!(
            record
                .error_code
                .as_deref()
                .map(|value| value.chars().count()),
            Some(64)
        );
        assert_eq!(record.detail.as_deref().map(str::len), Some(32_768));
        assert_eq!(record.context, json!({}));
        assert_eq!(
            SystemErrorRecord::new(ErrorService::Api, "failure")
                .with_context(json!([1, 2, 3]))
                .context,
            json!({})
        );
        assert_eq!(
            SystemErrorRecord::new(ErrorService::Api, "failure")
                .with_context(Value::Null)
                .context,
            json!({})
        );

        let object = json!({"request": "abc"});
        assert_eq!(
            SystemErrorRecord::new(ErrorService::Judger, "x".repeat(4100))
                .with_context(object.clone())
                .message
                .chars()
                .count(),
            4096
        );
        assert_eq!(
            SystemErrorRecord::new(ErrorService::Api, "failure")
                .with_context(object.clone())
                .context,
            object
        );
    }

    #[tokio::test]
    async fn record_is_nonblocking_when_queue_is_full() {
        let started = Arc::new(Notify::new());
        let started_sink = Arc::clone(&started);
        let (logger, worker) = spawn_with_sink(1, move |_| {
            let started = Arc::clone(&started_sink);
            async move {
                started.notify_one();
                std::future::pending::<Result<(), String>>().await
            }
        });
        assert!(logger.record(SystemErrorRecord::new(ErrorService::Api, "first")));
        started.notified().await;
        assert!(logger.record(SystemErrorRecord::new(ErrorService::Api, "queued")));
        assert!(!logger.record(SystemErrorRecord::new(ErrorService::Api, "overflow")));
        drop(logger);
        worker.shutdown(Duration::from_millis(10)).await;
    }

    #[tokio::test]
    async fn worker_continues_after_sink_error_and_drains_on_shutdown() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let sink_attempts = Arc::clone(&attempts);
        let (logger, worker) = spawn_with_sink(4, move |_| {
            let attempts = Arc::clone(&sink_attempts);
            async move { sink_result_for_attempt(attempts.fetch_add(1, Ordering::SeqCst)) }
        });
        assert!(logger.record(SystemErrorRecord::new(ErrorService::Api, "first")));
        assert!(logger.record(SystemErrorRecord::new(ErrorService::Api, "second")));
        drop(logger);
        worker.shutdown(Duration::from_secs(1)).await;
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn record_after_worker_closes_returns_false() {
        let (logger, worker) = spawn_with_sink(1, |_| async {
            std::future::pending::<Result<(), String>>().await
        });
        let stale_logger = logger.clone();
        worker.shutdown(Duration::from_millis(1)).await;
        assert!(!stale_logger.record(SystemErrorRecord::new(ErrorService::Api, "late")));
    }
}
