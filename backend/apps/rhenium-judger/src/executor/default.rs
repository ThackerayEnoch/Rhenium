use crate::{
    compare::{compare, CompareVerdict},
    sandbox::{
        files::{RemoteFileCache, RemoteFileGuard},
        protocol::{Cmd, File, RunRequest, RunResult, SandboxStatus},
        recovery::{run_with_recovery, RecoveryData},
        require_file_id, valid_file_id, SandboxClient, SandboxError, SandboxErrorKind,
        SandboxResult, STDOUT_LIMIT,
    },
};
use rhenium_core::JudgeStatus;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct CaseOutcome {
    pub status: JudgeStatus,
    pub time_ms: i32,
    pub memory_kb: i32,
    pub checker_message: Option<String>,
}

pub async fn run_default(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    mut command: Cmd,
    input: File,
    input_bytes: &[u8],
    expected: &[u8],
    remove_end_blank: bool,
) -> SandboxResult<CaseOutcome> {
    command.files = vec![
        Some(input),
        Some(File::collector("stdout", STDOUT_LIMIT as i64)),
        Some(File::collector("stderr", 4096)),
    ];
    command.copy_out.clear();
    command.copy_out_cached = vec!["stdout?".to_owned()];
    let results = run_with_recovery(
        client,
        cache,
        &RunRequest {
            cmd: vec![command],
            pipe_mapping: vec![],
        },
        RecoveryData {
            input_bytes: Some(input_bytes),
            answer_bytes: None,
            checker: None,
        },
    )
    .await?;
    let result = results.first().ok_or_else(|| {
        SandboxError::new(
            SandboxErrorKind::InvalidResponse,
            "go-judge returned no execution result",
        )
    })?;
    let stdout_id = result
        .file_ids
        .get("stdout")
        .or_else(|| result.file_ids.get("stdout?"))
        .map(String::as_str);
    let stdout_id = valid_file_id(stdout_id);
    let mut stdout_guard = stdout_id
        .clone()
        .map(|id| RemoteFileGuard::new(client.clone(), id));
    let mut outcome = map_result(result);
    if outcome.status != JudgeStatus::Accepted {
        cleanup_warn(&mut stdout_guard).await;
        return Ok(outcome);
    }
    let stdout_id = require_file_id(stdout_id.as_deref())?;
    let downloaded = client.download_file(&stdout_id, STDOUT_LIMIT).await;
    cleanup_warn(&mut stdout_guard).await;
    let bytes = downloaded?;
    outcome.status = match compare(&bytes, expected, remove_end_blank) {
        CompareVerdict::Accepted => JudgeStatus::Accepted,
        CompareVerdict::PresentationError => JudgeStatus::PresentationError,
        CompareVerdict::WrongAnswer => JudgeStatus::WrongAnswer,
    };
    Ok(outcome)
}

pub fn map_result(result: &RunResult) -> CaseOutcome {
    let status = match SandboxStatus::parse(&result.status) {
        SandboxStatus::Accepted => JudgeStatus::Accepted,
        SandboxStatus::TimeLimit => JudgeStatus::TimeLimitExceeded,
        SandboxStatus::MemoryLimit => JudgeStatus::MemoryLimitExceeded,
        SandboxStatus::OutputLimit | SandboxStatus::Signalled | SandboxStatus::Nonzero => {
            JudgeStatus::RuntimeError
        }
        SandboxStatus::Internal | SandboxStatus::File | SandboxStatus::Unknown => {
            JudgeStatus::SystemError
        }
    };
    CaseOutcome {
        status,
        time_ms: (result.time / 1_000_000).min(i32::MAX as u64) as i32,
        memory_kb: (result.memory / 1024).min(i32::MAX as u64) as i32,
        checker_message: (SandboxStatus::parse(&result.status) == SandboxStatus::OutputLimit)
            .then(|| "Output limit exceeded".to_owned()),
    }
}

async fn cleanup_warn(guard: &mut Option<RemoteFileGuard>) {
    if let Some(guard) = guard {
        guard.cleanup_best_effort().await;
    }
}
