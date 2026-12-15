use crate::{
    executor::default::{map_result, CaseOutcome},
    executor::sanitize_payload,
    sandbox::{
        files::{RemoteFileCache, RemoteFileGuard},
        protocol::{Cmd, File, RunRequest, SandboxStatus},
        run_with_cached_input, SandboxClient,
    },
    spj::CompiledChecker,
};
use rhenium_core::{AppError, AppResult, JudgeStatus};
use std::sync::Arc;

pub async fn run_spj(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    mut user: Cmd,
    checker: &CompiledChecker,
    input: File,
    input_bytes: &[u8],
    answer: File,
) -> AppResult<CaseOutcome> {
    let user_cpu_ns = user.cpu_limit.unwrap_or_default();
    user.files = vec![
        Some(input.clone()),
        Some(File::collector("stdout", 64 * 1024 * 1024)),
        Some(File::collector("stderr", 4096)),
    ];
    user.copy_out_cached = vec!["stdout?".to_owned()];
    let results = run_with_cached_input(
        client,
        cache,
        &RunRequest {
            cmd: vec![user],
            pipe_mapping: vec![],
        },
        input_bytes,
    )
    .await?;
    let result = results
        .first()
        .ok_or_else(|| AppError::internal("missing user execution result"))?;
    let user_outcome = map_result(result);
    let stdout_id = result
        .file_ids
        .get("stdout?")
        .or_else(|| result.file_ids.get("stdout"))
        .cloned();
    let mut stdout_guard = stdout_id
        .clone()
        .map(|id| RemoteFileGuard::new(client.clone(), id));
    if user_outcome.status != JudgeStatus::Accepted {
        cleanup_warn(&mut stdout_guard).await;
        return Ok(user_outcome);
    }

    let mut checker_input = Cmd {
        args: vec!["./checker".into(), "in".into(), "out".into(), "ans".into()],
        env: crate::languages::with_path(&[]),
        files: vec![
            Some(File::inline("", "")),
            Some(File::collector("stdout", 4096)),
            Some(File::collector("stderr", 4096)),
        ],
        copy_in: [
            ("checker".to_owned(), File::remote(checker.file_id())),
            ("in".to_owned(), input),
            (
                "out".to_owned(),
                stdout_id
                    .clone()
                    .map(File::remote)
                    .unwrap_or_else(|| File::inline("", "")),
            ),
            ("ans".to_owned(), answer),
        ]
        .into(),
        cpu_limit: Some(user_cpu_ns.saturating_mul(2).max(5_000_000_000)),
        clock_limit: Some(user_cpu_ns.saturating_mul(4).max(10_000_000_000)),
        memory_limit: Some(512 * 1024 * 1024),
        proc_limit: Some(32),
        ..Cmd::default()
    };
    checker_input.copy_out = vec!["stderr?".to_owned()];
    let checker_request = RunRequest {
        cmd: vec![checker_input],
        pipe_mapping: vec![],
    };
    let checker_results = run_with_cached_input(client, cache, &checker_request, input_bytes).await;
    cleanup_warn(&mut stdout_guard).await;
    let checker_results = checker_results?;
    let Some(checker_result) = checker_results.first() else {
        return Err(AppError::internal("missing checker result"));
    };
    let status = SandboxStatus::parse(&checker_result.status);
    let verdict = match (status, checker_result.exit_status) {
        (SandboxStatus::Accepted, 0) => JudgeStatus::Accepted,
        (SandboxStatus::Nonzero, 1) => JudgeStatus::WrongAnswer,
        (SandboxStatus::Nonzero, 2) => JudgeStatus::PresentationError,
        _ => JudgeStatus::SystemError,
    };
    Ok(CaseOutcome {
        status: verdict,
        time_ms: user_outcome.time_ms,
        memory_kb: user_outcome.memory_kb,
        checker_message: checker_result
            .files
            .get("stderr")
            .map(|text| sanitize_payload(text, 1024))
            .filter(|text| !text.is_empty()),
    })
}

async fn cleanup_warn(guard: &mut Option<RemoteFileGuard>) {
    if let Some(guard) = guard {
        guard.cleanup_best_effort().await;
    }
}
