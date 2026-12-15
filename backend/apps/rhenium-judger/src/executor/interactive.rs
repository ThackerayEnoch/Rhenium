use crate::{
    executor::{
        default::{map_result, CaseOutcome},
        sanitize_payload,
    },
    sandbox::{
        files::RemoteFileCache,
        protocol::{Cmd, File, PipeIndex, PipeMap, RunRequest, SandboxStatus},
        run_with_cached_input, SandboxClient,
    },
};
use rhenium_core::{AppError, AppResult, JudgeStatus};
use std::sync::Arc;

const PIPE_LIMIT: u64 = 33_554_432;

pub async fn run_interactive(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    mut user: Cmd,
    mut interactor: Cmd,
    input: File,
    input_bytes: &[u8],
    answer: File,
) -> AppResult<CaseOutcome> {
    let cpu = user
        .cpu_limit
        .unwrap_or_default()
        .saturating_mul(2)
        .max(5_000_000_000);
    user.files = vec![None, None, Some(File::collector("stderr", 4096))];
    interactor.args = vec![
        "./interactor".to_owned(),
        "in".to_owned(),
        "tout".to_owned(),
        "ans".to_owned(),
    ];
    interactor.copy_in.insert("in".to_owned(), input);
    interactor.copy_in.insert("ans".to_owned(), answer);
    interactor.files = vec![None, None, Some(File::collector("stderr", 4096))];
    interactor.copy_out = vec!["stderr?".to_owned()];
    interactor.env = crate::languages::with_path(&[]);
    interactor.cpu_limit = Some(cpu);
    interactor.clock_limit = Some(cpu.saturating_mul(2).max(10_000_000_000));
    interactor.memory_limit = Some(512 * 1024 * 1024);
    interactor.stack_limit = Some(256 * 1024 * 1024);
    interactor.proc_limit = Some(32);
    interactor.copy_out_max = Some(1024 * 1024);
    let request = RunRequest {
        cmd: vec![user, interactor],
        pipe_mapping: vec![
            PipeMap {
                in_: PipeIndex { index: 0, fd: 1 },
                out: PipeIndex { index: 1, fd: 0 },
                name: "user_to_interactor".to_owned(),
                max: PIPE_LIMIT,
                proxy: true,
            },
            PipeMap {
                in_: PipeIndex { index: 1, fd: 1 },
                out: PipeIndex { index: 0, fd: 0 },
                name: "interactor_to_user".to_owned(),
                max: PIPE_LIMIT,
                proxy: true,
            },
        ],
    };
    let results = run_with_cached_input(client, cache, &request, input_bytes).await?;
    if results.len() < 2 {
        return Err(AppError::internal("go-judge omitted interactive result"));
    }
    let user_result = &results[0];
    let interactor_result = &results[1];
    let mut outcome = map_result(user_result);
    let interactor_verdict = match (
        SandboxStatus::parse(&interactor_result.status),
        interactor_result.exit_status,
    ) {
        (SandboxStatus::Accepted, 0) => None,
        (SandboxStatus::Nonzero, 1) => Some(JudgeStatus::WrongAnswer),
        (SandboxStatus::Nonzero, 2) => Some(JudgeStatus::PresentationError),
        _ => Some(JudgeStatus::SystemError),
    };
    if let Some(status) = interactor_verdict {
        outcome.status = status;
        outcome.checker_message = None;
    }
    if let Some(stderr) = interactor_result
        .files
        .get("stderr")
        .map(|text| sanitize_payload(text, 1024))
        .filter(|text| !text.is_empty())
    {
        outcome.checker_message = Some(stderr);
    }
    Ok(outcome)
}
