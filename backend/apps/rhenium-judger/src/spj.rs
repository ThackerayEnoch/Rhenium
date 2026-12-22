use crate::{
    languages::{Language, LanguagesRegistry},
    sandbox::{
        files::RemoteFileGuard,
        protocol::{Cmd, File, RunRequest, SandboxStatus},
        SandboxClient, SandboxError, SandboxErrorKind,
    },
};
use moka::future::{Cache, FutureExt};
use moka::ops::compute::Op;
use rhenium_core::{AppError, AppResult, ProblemId};
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct CheckerKey(i64, i64, String, [u8; 32], String);
#[derive(Clone)]
pub struct CompiledChecker {
    artifact: Arc<RemoteFileGuard>,
    key: CheckerKey,
}
impl CompiledChecker {
    pub fn file_id(&self) -> &str {
        self.artifact.id().unwrap_or_default()
    }
}
#[derive(Debug, Clone)]
pub enum CompileFailure {
    Sandbox(SandboxError),
    Rejected(String),
}
impl std::fmt::Display for CompileFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sandbox(error) => write!(formatter, "{error}"),
            Self::Rejected(message) => write!(formatter, "checker compilation failed: {message}"),
        }
    }
}
#[derive(Clone)]
pub struct CheckerCache {
    cache: Cache<CheckerKey, CompiledChecker>,
    client: Arc<dyn SandboxClient>,
}

pub fn checker_cache_ttl(file_timeout_secs: u64) -> Duration {
    // This is floor(4 * timeout / 5), without overflowing for large timeouts.
    let four_fifths = file_timeout_secs - file_timeout_secs.div_ceil(5);
    Duration::from_secs(four_fifths.min(file_timeout_secs.saturating_sub(60)))
}

impl CheckerCache {
    pub fn new(client: Arc<dyn SandboxClient>) -> Self {
        Self::with_file_timeout_secs(client, 600)
    }

    pub fn with_file_timeout_secs(client: Arc<dyn SandboxClient>, file_timeout_secs: u64) -> Self {
        let cache = Cache::builder()
            .max_capacity(128)
            .time_to_live(checker_cache_ttl(file_timeout_secs))
            .async_eviction_listener(|_, value: CompiledChecker, _| cleanup_evicted(value).boxed())
            .build();
        Self { cache, client }
    }

    pub async fn compile(
        &self,
        problem_id: ProblemId,
        judge_version: i64,
        mode: &str,
        code: &str,
        language_name: &str,
        languages: &LanguagesRegistry,
    ) -> Result<CompiledChecker, CompileFailure> {
        let language = languages
            .get(language_name)
            .filter(|language| language.is_spj)
            .ok_or_else(|| {
                CompileFailure::Rejected("checker language is unsupported".to_owned())
            })?;
        let key = CheckerKey(
            problem_id.0.get(),
            judge_version,
            mode.to_owned(),
            Sha256::digest(code.as_bytes()).into(),
            language_name.to_owned(),
        );
        let client = self.client.clone();
        let language = language.clone();
        let code = code.to_owned();
        let cache_key = key.clone();
        self.cache
            .try_get_with(key, async move {
                let (artifact, _) = compile_source(client, &language, &code).await?;
                Ok::<_, CompileFailure>(CompiledChecker {
                    artifact: Arc::new(artifact),
                    key: cache_key,
                })
            })
            .await
            .map_err(|error| error.as_ref().clone())
    }

    pub async fn invalidate(&self, checker: &CompiledChecker) {
        let artifact = Arc::clone(&checker.artifact);
        self.cache
            .entry(checker.key.clone())
            .and_compute_with(move |cached| {
                let remove =
                    cached.is_some_and(|entry| Arc::ptr_eq(&entry.value().artifact, &artifact));
                std::future::ready(if remove { Op::Remove } else { Op::Nop })
            })
            .await;
    }

    pub async fn compile_checker_dry_run(
        &self,
        language: &Language,
        code: &str,
    ) -> AppResult<Result<Option<String>, String>> {
        match compile_source(self.client.clone(), language, code).await {
            Ok((artifact, output)) => {
                artifact.cleanup_best_effort().await;
                Ok(Ok(output))
            }
            Err(CompileFailure::Rejected(diagnostic)) => Ok(Err(diagnostic)),
            Err(CompileFailure::Sandbox(error)) => Err(AppError::internal(error.to_string())),
        }
    }

    pub async fn cleanup(&self) {
        let keys: Vec<_> = self.cache.iter().map(|(key, _)| key).collect();
        for key in keys {
            if let Some(checker) = self.cache.remove(&*key).await {
                checker.artifact.cleanup_best_effort().await;
            }
        }
        self.cache.run_pending_tasks().await;
    }
}

async fn cleanup_evicted(value: CompiledChecker) {
    if let Some(artifact) = Arc::into_inner(value.artifact) {
        artifact.cleanup_best_effort().await;
    }
}

pub(crate) async fn compile_source(
    client: Arc<dyn SandboxClient>,
    language: &Language,
    code: &str,
) -> Result<(RemoteFileGuard, Option<String>), CompileFailure> {
    let profile = language
        .compile
        .as_ref()
        .ok_or_else(|| CompileFailure::Rejected("language has no compiler".to_owned()))?;
    let command = compile_command(language, profile, code);
    let results = client
        .run(&RunRequest {
            cmd: vec![command],
            pipe_mapping: vec![],
        })
        .await
        .map_err(CompileFailure::Sandbox)?;
    let result = results.into_iter().next().ok_or_else(|| {
        CompileFailure::Sandbox(SandboxError::new(
            SandboxErrorKind::InvalidResponse,
            "go-judge returned no compile result",
        ))
    })?;
    let output = diagnostics(result.files.get("stdout"), result.files.get("stderr"));
    let mut artifacts: Vec<_> = result
        .file_ids
        .into_iter()
        .filter_map(|(name, id)| {
            crate::sandbox::valid_file_id(Some(&id))
                .map(|id| (name, RemoteFileGuard::new(client.clone(), id)))
        })
        .collect();
    match (SandboxStatus::parse(&result.status), result.exit_status) {
        (SandboxStatus::Accepted, 0) => {}
        (SandboxStatus::Internal | SandboxStatus::File | SandboxStatus::Unknown, _) => {
            return Err(CompileFailure::Sandbox(SandboxError::new(
                SandboxErrorKind::InvalidResponse,
                "sandbox compiler failed",
            )));
        }
        _ => return Err(CompileFailure::Rejected(output)),
    }
    let artifact = artifacts
        .iter()
        .position(|(name, guard)| {
            let normalized_name = name.strip_suffix('?').unwrap_or(name);
            language.exe_name.as_deref() == Some(normalized_name)
                && guard.id().is_some_and(|id| !id.is_empty())
        })
        .map(|index| artifacts.swap_remove(index).1)
        .ok_or_else(|| {
            CompileFailure::Sandbox(SandboxError::new(
                SandboxErrorKind::InvalidResponse,
                "compiler omitted executable fileId",
            ))
        })?;
    Ok((artifact, (!output.is_empty()).then_some(output)))
}

fn diagnostics(stdout: Option<&String>, stderr: Option<&String>) -> String {
    [stdout, stderr]
        .into_iter()
        .flatten()
        .filter(|value| !value.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

fn compile_command(
    language: &Language,
    profile: &crate::languages::CompileProfile,
    code: &str,
) -> Cmd {
    Cmd {
        args: profile.args.clone(),
        env: language.compile_env(),
        files: vec![
            Some(File::inline("", "")),
            Some(File::collector("stdout", profile.output_limit_bytes as i64)),
            Some(File::collector("stderr", profile.output_limit_bytes as i64)),
        ],
        copy_in: [(
            language.src_name.clone(),
            File::inline(language.src_name.clone(), code.to_owned()),
        )]
        .into(),
        cpu_limit: Some(profile.cpu_limit_ms.saturating_mul(1_000_000)),
        clock_limit: Some(profile.clock_limit_ms.saturating_mul(1_000_000)),
        memory_limit: Some(profile.memory_limit_mb.saturating_mul(1024 * 1024)),
        stack_limit: None,
        proc_limit: Some(profile.proc_limit),
        copy_out: vec!["stdout?".to_owned(), "stderr?".to_owned()],
        copy_out_cached: language
            .exe_name
            .iter()
            .map(|exe| format!("{exe}?"))
            .collect(),
        copy_out_max: Some(64 * 1024 * 1024),
    }
}
