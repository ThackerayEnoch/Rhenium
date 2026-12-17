use crate::{
    executor::{
        default::{map_result, CaseOutcome},
        sanitize_payload,
    },
    sandbox::{
        files::RemoteFileCache,
        protocol::{Cmd, File, PipeIndex, PipeMap, RunRequest, SandboxStatus},
        recovery::{run_with_recovery, CheckerRecovery, RecoveryData},
        SandboxClient, SandboxError, SandboxErrorKind, SandboxResult,
    },
};
use rhenium_core::JudgeStatus;

pub struct InteractiveRequest<'a> {
    pub user: Cmd,
    pub interactor: Cmd,
    pub input: File,
    pub input_bytes: &'a [u8],
    pub answer: File,
    pub answer_bytes: Option<&'a [u8]>,
}
use std::sync::Arc;

const PIPE_LIMIT: u64 = 33_554_432;

pub async fn run_interactive(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    request: InteractiveRequest<'_>,
) -> SandboxResult<CaseOutcome> {
    run_interactive_inner(client, cache, None, request).await
}

pub async fn run_interactive_with_recovery(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    checker_recovery: CheckerRecovery<'_>,
    request: InteractiveRequest<'_>,
) -> SandboxResult<CaseOutcome> {
    run_interactive_inner(client, cache, Some(checker_recovery), request).await
}

async fn run_interactive_inner(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    checker_recovery: Option<CheckerRecovery<'_>>,
    mut request: InteractiveRequest<'_>,
) -> SandboxResult<CaseOutcome> {
    let input_bytes = request.input_bytes;
    let answer_bytes = request.answer_bytes;
    let cpu = request
        .user
        .cpu_limit
        .unwrap_or_default()
        .saturating_mul(2)
        .max(5_000_000_000);
    request.user.files = vec![None, None, Some(File::collector("stderr", 4096))];
    request.interactor.args = vec![
        "./interactor".to_owned(),
        "in".to_owned(),
        "tout".to_owned(),
        "ans".to_owned(),
    ];
    request
        .interactor
        .copy_in
        .insert("in".to_owned(), request.input);
    request
        .interactor
        .copy_in
        .insert("ans".to_owned(), request.answer);
    request.interactor.files = vec![None, None, Some(File::collector("stderr", 4096))];
    request.interactor.copy_out = vec!["stderr?".to_owned()];
    request.interactor.env = crate::languages::with_path(&[]);
    request.interactor.cpu_limit = Some(cpu);
    request.interactor.clock_limit = Some(cpu.saturating_mul(2).max(10_000_000_000));
    request.interactor.memory_limit = Some(512 * 1024 * 1024);
    request.interactor.stack_limit = Some(256 * 1024 * 1024);
    request.interactor.proc_limit = Some(32);
    request.interactor.copy_out_max = Some(1024 * 1024);
    let request = RunRequest {
        cmd: vec![request.user, request.interactor],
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
    let results = run_with_recovery(
        client,
        cache,
        &request,
        RecoveryData {
            input_bytes: Some(input_bytes),
            answer_bytes,
            checker: checker_recovery,
        },
    )
    .await?;
    if results.len() < 2 {
        return Err(SandboxError::new(
            SandboxErrorKind::InvalidResponse,
            "go-judge omitted interactive result",
        ));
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
