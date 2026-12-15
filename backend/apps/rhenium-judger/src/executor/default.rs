use crate::{
    compare::{compare, CompareVerdict},
    sandbox::{
        files::RemoteFileCache,
        protocol::{Cmd, File, RunRequest, RunResult, SandboxStatus},
        run_with_cached_input, SandboxClient,
    },
};
use rhenium_core::{AppError, AppResult, JudgeStatus};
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
    command: Cmd,
    input: File,
    input_bytes: &[u8],
    expected: &[u8],
    remove_end_blank: bool,
) -> AppResult<CaseOutcome> {
    let mut command = command;
    command.files = vec![
        Some(input),
        Some(File::collector("stdout", 64 * 1024 * 1024)),
        Some(File::collector("stderr", 4096)),
    ];
    command.copy_out = vec!["stdout?".to_owned()];
    command.copy_out_cached.clear();
    let request = RunRequest {
        cmd: vec![command],
        pipe_mapping: vec![],
    };
    let results = run_with_cached_input(client, cache, &request, input_bytes).await?;
    let result = results
        .first()
        .ok_or_else(|| AppError::internal("go-judge returned no execution result"))?;
    let mut outcome = map_result(result);
    if outcome.status == JudgeStatus::Accepted {
        let stdout = result
            .files
            .get("stdout")
            .map(String::as_str)
            .unwrap_or_default();
        outcome.status = match compare(stdout.as_bytes(), expected, remove_end_blank) {
            CompareVerdict::Accepted => JudgeStatus::Accepted,
            CompareVerdict::PresentationError => JudgeStatus::PresentationError,
            CompareVerdict::WrongAnswer => JudgeStatus::WrongAnswer,
        };
    }
    Ok(outcome)
}

pub fn map_result(result: &RunResult) -> CaseOutcome {
    let status = match SandboxStatus::parse(&result.status) {
        SandboxStatus::Accepted => JudgeStatus::Accepted,
        SandboxStatus::TimeLimit => JudgeStatus::TimeLimitExceeded,
        SandboxStatus::MemoryLimit => JudgeStatus::MemoryLimitExceeded,
        SandboxStatus::OutputLimit => JudgeStatus::RuntimeError,
        SandboxStatus::Signalled | SandboxStatus::Nonzero => JudgeStatus::RuntimeError,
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
