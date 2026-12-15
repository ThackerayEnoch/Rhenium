use super::JudgeExecutor;
use crate::{
    executor::{
        default::{run_default, CaseOutcome},
        interactive::run_interactive,
        spj::run_spj,
    },
    languages::Language,
    sandbox::protocol::{Cmd, File},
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
    sync::{mpsc, Semaphore},
    task::{Id, JoinSet},
};

impl JudgeExecutor {
    pub(super) async fn run_case(
        &self,
        task: &InternalJudgeTask,
        command: Cmd,
        spec: rhenium_core::InternalJudgeCaseSpec,
        checker: Option<crate::spj::CompiledChecker>,
    ) -> rhenium_core::AppResult<CaseOutcome> {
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
            input,
            input_guard,
            answer_file,
            answer_guard,
            input_bytes,
            answer,
        } = testcase;
        let _guards = (input_guard, answer_guard);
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
                run_spj(
                    &self.client,
                    &self.cache,
                    command,
                    checker
                        .as_ref()
                        .ok_or_else(|| rhenium_core::AppError::internal("missing checker"))?,
                    input,
                    &input_bytes,
                    answer_file.ok_or_else(|| {
                        rhenium_core::AppError::internal("missing sandbox answer")
                    })?,
                )
                .await?
            }
            "interactive" => {
                let interactor = checker
                    .ok_or_else(|| rhenium_core::AppError::internal("missing interactor"))?;
                run_interactive(
                    &self.client,
                    &self.cache,
                    command,
                    Cmd {
                        args: vec!["./interactor".to_owned()],
                        copy_in: [("interactor".to_owned(), File::remote(interactor.file_id()))]
                            .into(),
                        ..Cmd::default()
                    },
                    input,
                    &input_bytes,
                    answer_file.ok_or_else(|| {
                        rhenium_core::AppError::internal("missing sandbox answer")
                    })?,
                )
                .await?
            }
            _ => return Err(rhenium_core::AppError::internal("unsupported judge mode")),
        };
        Ok(result)
    }
}

impl JudgeExecutor {
    pub(super) async fn run_all_cases(
        &self,
        task: &InternalJudgeTask,
        node_id: &str,
        updates: &mpsc::Sender<InternalJudgeResult>,
        run_command: Cmd,
        checker: Option<crate::spj::CompiledChecker>,
        compile_output: Option<String>,
    ) -> InternalJudgeResult {
        let semaphore = Arc::new(Semaphore::new(4.min(self.max_concurrency)));
        let mut jobs = JoinSet::new();
        let mut task_by_job = HashMap::<Id, rhenium_core::InternalJudgeCaseSpec>::new();
        let mut case_specs = task.cases.clone();
        case_specs.sort_by_key(|case| case.seq);
        let mut last_progress = Instant::now();
        for spec in case_specs {
            let executor = self.clone();
            let command = run_command.clone();
            let task_copy = task.clone();
            let checker = checker.clone();
            let case_spec = spec.clone();
            let semaphore = semaphore.clone();
            let handle = jobs.spawn(async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(rhenium_core::AppError::internal)?;
                let result = executor
                    .run_case(&task_copy, command, case_spec.clone(), checker)
                    .await;
                Ok::<_, rhenium_core::AppError>((case_spec, result))
            });
            task_by_job.insert(handle.id(), spec);
        }
        let mut cases = Vec::new();
        let mut execution_error = None;
        while let Some(joined) = jobs.join_next_with_id().await {
            match joined {
                Ok((id, Ok((spec, result)))) => {
                    task_by_job.remove(&id);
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
                Ok((id, Err(error))) => {
                    execution_error.get_or_insert_with(|| error.to_string());
                    if let Some(spec) = task_by_job.remove(&id) {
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
                Err(error) => {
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
            if last_progress.elapsed() >= Duration::from_millis(500) {
                let mut progress_cases = cases.clone();
                progress_cases.sort_by_key(|case| case.seq);
                let _ = updates
                    .send(self.event(
                        task,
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
        self.finished(
            task,
            node_id,
            verdict,
            cases,
            execution_error,
            compile_output,
        )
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
