use super::JudgeExecutor;
use crate::{
    executor::FaultKind,
    executor::{
        default::{run_default, CaseOutcome},
        interactive::{run_interactive_with_recovery, InteractiveRequest},
        spj::{run_spj_with_recovery, SpjCase, SpjRecovery},
    },
    languages::Language,
    sandbox::protocol::{Cmd, File},
    sandbox::{SandboxError, SandboxErrorKind},
    testcase,
};
use rhenium_core::{
    InternalJudgeCaseResult, InternalJudgeResult, InternalJudgeTask, JudgeResultState, JudgeStatus,
};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::mpsc,
    task::{Id, JoinSet},
};

impl JudgeExecutor {
    pub(super) async fn run_case(
        &self,
        task: &InternalJudgeTask,
        command: Cmd,
        spec: rhenium_core::InternalJudgeCaseSpec,
    ) -> Result<CaseOutcome, SandboxError> {
        let testcase = testcase::load(
            &self.storage,
            task.problem_id,
            &spec.input_file,
            &spec.output_file,
            &self.cache,
            matches!(task.judge_mode.as_str(), "spj" | "interactive"),
        )
        .await?;
        let testcase::Testcase {
            mut input,
            mut input_guard,
            answer_file,
            mut answer_guard,
            input_bytes,
            answer,
        } = testcase;
        let checker = if matches!(task.judge_mode.as_str(), "spj" | "interactive") {
            let (Some(code), Some(language)) =
                (task.spj_code.as_deref(), task.spj_language.as_deref())
            else {
                return Err(SandboxError::new(
                    SandboxErrorKind::InvalidInput,
                    "checker source or language is missing",
                ));
            };
            Some(
                self.checkers
                    .compile(
                        task.problem_id,
                        task.problem_judge_version,
                        &task.judge_mode,
                        code,
                        language,
                        &self.languages,
                    )
                    .await
                    .map_err(|failure| match failure {
                        crate::spj::CompileFailure::Sandbox(error) => error,
                        crate::spj::CompileFailure::Rejected(message) => {
                            SandboxError::new(SandboxErrorKind::InvalidResponse, message)
                        }
                    })?,
            )
        } else {
            None
        };
        let result = match task.judge_mode.as_str() {
            "default" => {
                run_default(
                    &self.client,
                    &self.cache,
                    command,
                    input,
                    &input_bytes,
                    &answer,
                    task.remove_end_blank,
                )
                .await?
            }
            "spj" => {
                let mut answer_file = answer_file.ok_or_else(|| {
                    SandboxError::new(SandboxErrorKind::InvalidInput, "missing sandbox answer")
                })?;
                run_spj_with_recovery(
                    &self.client,
                    &self.cache,
                    SpjRecovery {
                        checker_cache: &self.checkers,
                        languages: &self.languages,
                        problem_id: task.problem_id,
                        judge_version: task.problem_judge_version,
                        mode: &task.judge_mode,
                        checker_code: task.spj_code.as_deref().unwrap_or_default(),
                        checker_language: task.spj_language.as_deref().unwrap_or_default(),
                        checker: checker.as_ref().ok_or_else(|| {
                            SandboxError::new(SandboxErrorKind::InvalidInput, "missing checker")
                        })?,
                    },
                    SpjCase {
                        user: command,
                        input: &mut input,
                        input_guard: &mut input_guard,
                        input_bytes: &input_bytes,
                        answer: &mut answer_file,
                        answer_guard: &mut answer_guard,
                        answer_bytes: &answer,
                    },
                )
                .await?
            }
            "interactive" => {
                let interactor = checker.as_ref().ok_or_else(|| {
                    SandboxError::new(SandboxErrorKind::InvalidInput, "missing interactor")
                })?;
                run_interactive_with_recovery(
                    &self.client,
                    &self.cache,
                    crate::sandbox::recovery::CheckerRecovery {
                        cache: &self.checkers,
                        checker: interactor,
                        problem_id: task.problem_id,
                        judge_version: task.problem_judge_version,
                        mode: "interactive",
                        code: task.spj_code.as_deref().unwrap_or_default(),
                        language: task.spj_language.as_deref().unwrap_or_default(),
                        languages: &self.languages,
                    },
                    InteractiveRequest {
                        user: command,
                        interactor: Cmd {
                            args: vec!["./interactor".to_owned()],
                            copy_in: [(
                                "interactor".to_owned(),
                                File::remote(interactor.file_id()),
                            )]
                            .into(),
                            ..Cmd::default()
                        },
                        input,
                        input_bytes: &input_bytes,
                        answer: answer_file.ok_or_else(|| {
                            SandboxError::new(
                                SandboxErrorKind::InvalidInput,
                                "missing sandbox answer",
                            )
                        })?,
                        answer_bytes: Some(&answer),
                    },
                )
                .await?
            }
            _ => {
                return Err(SandboxError::new(
                    SandboxErrorKind::InvalidInput,
                    "unsupported judge mode",
                ));
            }
        };
        Ok(result)
    }
}

impl JudgeExecutor {
    pub(super) async fn run_all_cases(
        &self,
        task: Arc<InternalJudgeTask>,
        node_id: &str,
        updates: &mpsc::Sender<InternalJudgeResult>,
        run_command: Cmd,
        compile_output: Option<String>,
    ) -> (InternalJudgeResult, bool) {
        let mut jobs = JoinSet::new();
        let mut task_by_job = HashMap::<Id, rhenium_core::InternalJudgeCaseSpec>::new();
        let mut case_specs = task.cases.clone();
        case_specs.sort_by_key(|case| case.seq);
        let mut specs = case_specs.into_iter();
        let mut last_progress = Instant::now();
        let concurrency = 4.min(self.max_concurrency).max(1);
        let shared_task = Arc::clone(&task);
        let spawn_case = |jobs: &mut JoinSet<_>,
                          task_by_job: &mut HashMap<Id, rhenium_core::InternalJudgeCaseSpec>,
                          spec: rhenium_core::InternalJudgeCaseSpec| {
            let executor = self.clone();
            let command = run_command.clone();
            let task_copy = Arc::clone(&shared_task);
            let case_spec = spec.clone();
            let handle = jobs.spawn(async move {
                let result = executor
                    .run_case(&task_copy, command, case_spec.clone())
                    .await;
                (case_spec, result)
            });
            task_by_job.insert(handle.id(), spec);
        };
        for _ in 0..concurrency {
            if let Some(spec) = specs.next() {
                spawn_case(&mut jobs, &mut task_by_job, spec);
            }
        }
        let mut cases = Vec::new();
        let mut execution_error: Option<String> = None;
        let mut fault = FaultKind::None;
        while let Some(joined) = jobs.join_next_with_id().await {
            match joined {
                Ok((id, (spec, result))) => {
                    task_by_job.remove(&id);
                    fault = fault.merge(case_fault(&result));
                    let outcome = match result {
                        Ok(outcome) => outcome,
                        Err(error) => {
                            execution_error.get_or_insert_with(|| error.to_string());
                            CaseOutcome {
                                status: JudgeStatus::SystemError,
                                time_ms: 0,
                                memory_kb: 0,
                                checker_message: None,
                            }
                        }
                    };
                    cases.push(case_result(spec, outcome));
                }
                Err(error) => {
                    fault = fault.merge(FaultKind::NonTransient);
                    execution_error.get_or_insert_with(|| error.to_string());
                    if let Some(spec) = task_by_job.remove(&error.id()) {
                        cases.push(case_result(
                            spec,
                            CaseOutcome {
                                status: JudgeStatus::SystemError,
                                time_ms: 0,
                                memory_kb: 0,
                                checker_message: None,
                            },
                        ));
                    }
                }
            }
            if let Some(spec) = specs.next() {
                spawn_case(&mut jobs, &mut task_by_job, spec);
            }
            if last_progress.elapsed() >= Duration::from_millis(500) {
                let mut progress_cases = cases.clone();
                progress_cases.sort_by_key(|case| case.seq);
                let _ = updates
                    .send(self.event(
                        &task,
                        node_id,
                        JudgeResultState::Progress,
                        JudgeStatus::Judging,
                        progress_cases,
                    ))
                    .await;
                last_progress = Instant::now();
            }
        }
        cases.sort_by_key(|case| case.seq);
        let aggregate = cases
            .iter()
            .map(|case| case.status)
            .min_by_key(|status| priority(*status))
            .unwrap_or(JudgeStatus::SystemError);
        let verdict = if execution_error.is_some() {
            JudgeStatus::SystemError
        } else {
            aggregate
        };
        (
            self.finished(
                &task,
                node_id,
                verdict,
                cases,
                execution_error.clone(),
                compile_output,
            ),
            fault == FaultKind::Transient,
        )
    }
}

fn case_fault(result: &Result<CaseOutcome, SandboxError>) -> FaultKind {
    match result {
        Ok(outcome) if outcome.status == JudgeStatus::SystemError => FaultKind::NonTransient,
        Ok(_) => FaultKind::None,
        Err(error) => FaultKind::from_sandbox_error(error),
    }
}

pub(super) fn run_command(
    language: &Language,
    task: &InternalJudgeTask,
    executable: Option<String>,
) -> Cmd {
    let limits = language.effective_limits(
        task.time_limit_ms.max(1) as u64,
        task.memory_limit_mb.max(1) as u64,
        task.stack_limit_mb.max(1) as u64,
    );
    let memory_mb = limits.memory_bytes / (1024 * 1024);
    let mut args = language.run_args(memory_mb);
    let mut copy_in = std::collections::HashMap::new();
    if let (Some(name), Some(id)) = (&language.exe_name, executable) {
        copy_in.insert(name.clone(), File::remote(id));
    } else {
        copy_in.insert(
            language.src_name.clone(),
            File::inline(language.src_name.clone(), task.code.clone()),
        );
    }
    args.shrink_to_fit();
    Cmd {
        args,
        env: language.run_env(),
        files: vec![],
        copy_in,
        cpu_limit: Some(limits.time_ms.saturating_mul(1_000_000)),
        clock_limit: Some(limits.clock_ms.saturating_mul(1_000_000)),
        memory_limit: Some(limits.memory_bytes),
        stack_limit: Some(limits.stack_bytes),
        proc_limit: Some(language.run.proc_limit),
        copy_out_max: Some(64 * 1024 * 1024),
        ..Cmd::default()
    }
}
pub(super) fn case_result(
    spec: rhenium_core::InternalJudgeCaseSpec,
    outcome: CaseOutcome,
) -> InternalJudgeCaseResult {
    InternalJudgeCaseResult {
        case_id: spec.case_id,
        seq: spec.seq,
        status: outcome.status,
        time_ms: outcome.time_ms.max(0),
        memory_kb: outcome.memory_kb.max(0),
        checker_message: outcome
            .checker_message
            .map(|value| super::sanitize_payload(&value, 1024)),
    }
}

fn priority(status: JudgeStatus) -> u8 {
    match status {
        JudgeStatus::SystemError => 0,
        JudgeStatus::RuntimeError => 1,
        JudgeStatus::MemoryLimitExceeded => 2,
        JudgeStatus::TimeLimitExceeded => 3,
        JudgeStatus::WrongAnswer => 4,
        JudgeStatus::PresentationError => 5,
        JudgeStatus::Accepted => 6,
        _ => 0,
    }
}
