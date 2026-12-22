mod cases;
pub mod default;
mod dispatch;
pub mod interactive;
pub mod spj;

use crate::{
    languages::LanguagesRegistry,
    sandbox::{files::RemoteFileCache, SandboxClient},
    spj::CheckerCache,
};
use rhenium_infra::{config::JudgerConfig, storage::StoragePaths};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tokio::sync::Semaphore;

#[derive(Clone)]
pub struct JudgeExecutor {
    client: Arc<dyn SandboxClient>,
    cache: Arc<RemoteFileCache>,
    checkers: CheckerCache,
    languages: Arc<LanguagesRegistry>,
    storage: StoragePaths,
    max_concurrency: usize,
    active_tasks: Arc<AtomicUsize>,
    sandbox_permits: Arc<Semaphore>,
}

#[derive(Debug, Clone)]
pub struct ExecuteOutcome {
    pub result: rhenium_core::InternalJudgeResult,
    pub retryable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FaultKind {
    None,
    Transient,
    NonTransient,
}

impl FaultKind {
    pub(crate) fn from_sandbox_error(error: &crate::sandbox::SandboxError) -> Self {
        if error.is_transient() {
            Self::Transient
        } else {
            Self::NonTransient
        }
    }

    pub(crate) fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::NonTransient, _) | (_, Self::NonTransient) => Self::NonTransient,
            (Self::Transient, _) | (_, Self::Transient) => Self::Transient,
            _ => Self::None,
        }
    }
}

pub(super) struct ActiveTaskGuard(Arc<AtomicUsize>);
impl ActiveTaskGuard {
    pub(super) fn new(active: Arc<AtomicUsize>) -> Self {
        active.fetch_add(1, Ordering::Relaxed);
        Self(active)
    }
}
impl Drop for ActiveTaskGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl JudgeExecutor {
    pub fn new(
        config: &JudgerConfig,
        client: Arc<dyn SandboxClient>,
        languages: Arc<LanguagesRegistry>,
    ) -> rhenium_core::AppResult<Self> {
        Ok(Self {
            cache: Arc::new(RemoteFileCache::new(client.clone())),
            checkers: CheckerCache::with_file_timeout_secs(
                client.clone(),
                config.go_judge.file_timeout_secs,
            ),
            client,
            languages,
            storage: StoragePaths::with_config(&config.storage)?,
            max_concurrency: config.max_concurrency,
            active_tasks: Arc::new(AtomicUsize::new(0)),
            sandbox_permits: Arc::new(Semaphore::new(config.max_concurrency)),
        })
    }
    pub fn max_concurrency(&self) -> usize {
        self.max_concurrency
    }
    pub fn active_tasks(&self) -> usize {
        self.active_tasks.load(Ordering::Relaxed)
    }
    pub fn available_permits(&self) -> usize {
        self.sandbox_permits.available_permits()
    }
    pub async fn cleanup(&self) {
        self.cache.cleanup().await;
        self.checkers.cleanup().await;
    }
    pub async fn compile_dry_run(
        &self,
        language: &str,
        code: &str,
    ) -> rhenium_core::AppResult<Result<Option<String>, String>> {
        let language = self
            .languages
            .get(language)
            .filter(|language| language.is_spj)
            .ok_or_else(|| rhenium_core::AppError::internal("unsupported checker language"))?;
        self.checkers.compile_checker_dry_run(language, code).await
    }
    pub fn supports_spj_language(&self, language: &str) -> bool {
        self.languages
            .get(language)
            .is_some_and(|language| language.is_spj)
    }
}

pub fn sanitize_payload(value: &str, max_bytes: usize) -> String {
    let value = value.replace('\0', "");
    let mut end = value.len().min(max_bytes);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_owned()
}
