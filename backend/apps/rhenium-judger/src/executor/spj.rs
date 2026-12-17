use crate::{
    executor::{
        default::{map_result, CaseOutcome},
        sanitize_payload,
    },
    languages::LanguagesRegistry,
    sandbox::{
        files::{RemoteFileCache, RemoteFileGuard},
        protocol::{Cmd, File, RunRequest, SandboxStatus},
        recovery::{run_with_recovery_owned, CheckerRecovery, RecoveryData},
        require_file_id, valid_file_id, SandboxClient, SandboxError, SandboxErrorKind,
        SandboxResult, STDOUT_LIMIT,
    },
    spj::{CheckerCache, CompiledChecker},
};
use rhenium_core::{JudgeStatus, ProblemId};
use std::sync::Arc;

pub struct SpjRecovery<'a> {
    pub checker_cache: &'a CheckerCache,
    pub languages: &'a LanguagesRegistry,
    pub problem_id: ProblemId,
    pub judge_version: i64,
    pub mode: &'a str,
    pub checker_code: &'a str,
    pub checker_language: &'a str,
    pub checker: &'a CompiledChecker,
}

pub struct SpjCase<'a> {
    pub user: Cmd,
    pub input: &'a mut File,
    pub input_guard: &'a mut Option<Arc<RemoteFileGuard>>,
    pub input_bytes: &'a [u8],
    pub answer: &'a mut File,
    pub answer_guard: &'a mut Option<Arc<RemoteFileGuard>>,
    pub answer_bytes: &'a [u8],
}

pub async fn run_spj_with_recovery(
    client: &Arc<dyn SandboxClient>,
    cache: &RemoteFileCache,
    recovery: SpjRecovery<'_>,
    case: SpjCase<'_>,
) -> SandboxResult<CaseOutcome> {
    let mut user = case.user;
    let old_input_id = case.input.file_id().map(str::to_owned);
    let old_answer_id = case.answer.file_id().map(str::to_owned);
    let input = case.input.clone();
    let user_cpu_ns = user.cpu_limit.unwrap_or_default();
    user.files = vec![
        Some(input),
        Some(File::collector("stdout", STDOUT_LIMIT as i64)),
        Some(File::collector("stderr", 4096)),
    ];
    user.copy_out.clear();
    user.copy_out_cached = vec!["stdout?".to_owned()];
    let user_run = run_with_recovery_owned(
        client,
        cache,
        &RunRequest {
            cmd: vec![user],
            pipe_mapping: vec![],
        },
        RecoveryData {
            input_bytes: Some(case.input_bytes),
            answer_bytes: None,
            checker: None,
        },
    )
    .await?;
    let result = user_run.results.first().ok_or_else(|| {
        SandboxError::new(
            SandboxErrorKind::InvalidResponse,
            "missing user execution result",
        )
    })?;
    if let Some(current_input) = user_run
        .request
        .cmd
        .first()
        .and_then(|command| command.files.first())
        .and_then(Option::as_ref)
        .cloned()
    {
        update_dependency(
            case.input,
            case.input_guard,
            &current_input,
            &user_run.guards,
        );
    }
    if old_input_id.is_some()
        && old_input_id == old_answer_id
        && case.input.file_id() != old_input_id.as_deref()
    {
        *case.answer = case.input.clone();
        *case.answer_guard = case.input_guard.clone();
    }
    let user_outcome = map_result(result);
    let stdout_id = result
        .file_ids
        .get("stdout")
        .or_else(|| result.file_ids.get("stdout?"))
        .map(String::as_str);
    let stdout_id = valid_file_id(stdout_id);
    let mut stdout_guard = stdout_id
        .clone()
        .map(|id| RemoteFileGuard::new(client.clone(), id));
    if user_outcome.status != JudgeStatus::Accepted {
        cleanup_warn(&mut stdout_guard).await;
        return Ok(user_outcome);
    }
    let stdout_id = match require_file_id(stdout_id.as_deref()) {
        Ok(id) => id,
        Err(error) => {
            cleanup_warn(&mut stdout_guard).await;
            return Err(error);
        }
    };

    let checker_input = Cmd {
        args: vec!["./checker".into(), "in".into(), "out".into(), "ans".into()],
        env: crate::languages::with_path(&[]),
        files: vec![
            Some(File::inline("", "")),
            Some(File::collector("stdout", 4096)),
            Some(File::collector("stderr", 4096)),
        ],
        copy_in: [
            (
                "checker".to_owned(),
                File::remote(recovery.checker.file_id()),
            ),
            ("in".to_owned(), case.input.clone()),
            ("out".to_owned(), File::remote(stdout_id)),
            ("ans".to_owned(), case.answer.clone()),
        ]
        .into(),
        cpu_limit: Some(user_cpu_ns.saturating_mul(2).max(5_000_000_000)),
        clock_limit: Some(user_cpu_ns.saturating_mul(4).max(10_000_000_000)),
        memory_limit: Some(512 * 1024 * 1024),
        stack_limit: Some(256 * 1024 * 1024),
        proc_limit: Some(32),
        copy_out_max: Some(1024 * 1024),
        copy_out: vec!["stderr?".to_owned()],
        ..Cmd::default()
    };
    let checker_recovery = CheckerRecovery {
        cache: recovery.checker_cache,
        checker: recovery.checker,
        problem_id: recovery.problem_id,
        judge_version: recovery.judge_version,
        mode: recovery.mode,
        code: recovery.checker_code,
        language: recovery.checker_language,
        languages: recovery.languages,
    };
    let checker_run = run_with_recovery_owned(
        client,
        cache,
        &RunRequest {
            cmd: vec![checker_input],
            pipe_mapping: vec![],
        },
        RecoveryData {
            input_bytes: Some(case.input_bytes),
            answer_bytes: Some(case.answer_bytes),
            checker: Some(checker_recovery),
        },
    )
    .await;
    cleanup_warn(&mut stdout_guard).await;
    let checker_run = checker_run?;
    let checker_results = &checker_run.results;
    if let Some(command) = checker_run.request.cmd.first() {
        if let Some(input) = command.copy_in.get("in") {
            update_dependency(case.input, case.input_guard, input, &checker_run.guards);
        }
        if let Some(answer) = command.copy_in.get("ans") {
            update_dependency(case.answer, case.answer_guard, answer, &checker_run.guards);
        }
    }
    let checker_result = checker_results.first().ok_or_else(|| {
        SandboxError::new(SandboxErrorKind::InvalidResponse, "missing checker result")
    })?;
    let verdict = match (
        SandboxStatus::parse(&checker_result.status),
        checker_result.exit_status,
    ) {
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

fn update_dependency(
    current: &mut File,
    guard: &mut Option<Arc<RemoteFileGuard>>,
    updated: &File,
    recovered_guards: &[Arc<RemoteFileGuard>],
) {
    let old_id = current.file_id();
    let new_id = updated.file_id();
    if old_id == new_id {
        return;
    }
    let updated_guard = match new_id {
        Some(new_id) => {
            let Some(recovered_guard) = recovered_guards
                .iter()
                .find(|candidate| candidate.id() == Some(new_id))
                .cloned()
            else {
                return;
            };
            Some(recovered_guard)
        }
        None => None,
    };
    *current = updated.clone();
    *guard = updated_guard;
}
