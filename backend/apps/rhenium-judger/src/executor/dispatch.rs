use super::{
    cases::{case_result, run_command},
    JudgeExecutor,
};
use crate::sandbox::SandboxError;
use crate::spj::{compile_source, CompileFailure};
use rhenium_core::{
    InternalJudgeCaseResult, InternalJudgeResult, InternalJudgeTask, JudgeResultState, JudgeStatus,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, OwnedSemaphorePermit};

impl JudgeExecutor {
    pub async fn execute(
        &self,
        task: InternalJudgeTask,
        node_id: &str,
        updates: mpsc::Sender<InternalJudgeResult>,
    ) -> InternalJudgeResult {
        self.execute_with_outcome(Arc::new(task), node_id, updates)
            .await
            .result
    }

    pub async fn execute_with_outcome(
        &self,
        task: Arc<InternalJudgeTask>,
        node_id: &str,
        updates: mpsc::Sender<InternalJudgeResult>,
    ) -> super::ExecuteOutcome {
        let _permit: Option<OwnedSemaphorePermit> =
            self.sandbox_permits.clone().acquire_owned().await.ok();
        let _active = super::ActiveTaskGuard::new(self.active_tasks.clone());
        let outcome = self.execute_inner(task, node_id, updates).await;
        super::ExecuteOutcome {
            result: outcome.0,
            retryable: outcome.1,
        }
    }

    async fn execute_inner(
        &self,
        task: Arc<InternalJudgeTask>,
        node_id: &str,
        updates: mpsc::Sender<InternalJudgeResult>,
    ) -> (InternalJudgeResult, bool) {
        let Some(language) = self.languages.get(&task.language_name).cloned() else {
            return (
                self.finished(
                    &task,
                    node_id,
                    JudgeStatus::SystemError,
                    vec![],
                    Some(format!("unsupported language: {}", task.language_name)),
                    None,
                ),
                false,
            );
        };
        let compile = language.compile.is_some();
        let initial = if compile {
            JudgeStatus::Compiling
        } else {
            JudgeStatus::Judging
        };
        let _ = updates
            .send(self.event(&task, node_id, JudgeResultState::Started, initial, vec![]))
            .await;
        let (mut executable_guard, compile_output) = if compile {
            match compile_source(self.client.clone(), &language, &task.code).await {
                Ok((artifact, output)) => {
                    let _ = updates
                        .send(self.event(
                            &task,
                            node_id,
                            JudgeResultState::Progress,
                            JudgeStatus::Judging,
                            vec![],
                        ))
                        .await;
                    (Some(artifact), output)
                }
                Err(CompileFailure::Rejected(output)) => {
                    return (
                        self.finished(
                            &task,
                            node_id,
                            JudgeStatus::CompileError,
                            vec![],
                            None,
                            Some(output),
                        ),
                        false,
                    );
                }
                Err(CompileFailure::Sandbox(error)) => {
                    return (
                        self.finished(
                            &task,
                            node_id,
                            JudgeStatus::SystemError,
                            vec![],
                            Some(error.to_string()),
                            None,
                        ),
                        error.is_transient(),
                    );
                }
            }
        } else {
            (None, None)
        };
        let result = self
            .judge_cases(
                Arc::clone(&task),
                node_id,
                &updates,
                &language,
                executable_guard
                    .as_ref()
                    .and_then(|guard| guard.id())
                    .map(str::to_owned),
                compile_output,
            )
            .await;
        if let Some(guard) = &mut executable_guard {
            guard.cleanup_best_effort().await;
        }
        (result.0, result.1)
    }

    async fn judge_cases(
        &self,
        task: Arc<InternalJudgeTask>,
        node_id: &str,
        updates: &mpsc::Sender<InternalJudgeResult>,
        language: &crate::languages::Language,
        executable: Option<String>,
        compile_output: Option<String>,
    ) -> (InternalJudgeResult, bool) {
        let run_command = run_command(language, &task, executable);
        if matches!(task.judge_mode.as_str(), "spj" | "interactive") {
            let (Some(code), Some(checker_language)) =
                (task.spj_code.as_deref(), task.spj_language.as_deref())
            else {
                return (
                    self.finished(
                        &task,
                        node_id,
                        JudgeStatus::SystemError,
                        vec![],
                        None,
                        compile_output,
                    ),
                    false,
                );
            };
            if let Err(failure) = self
                .checkers
                .compile(
                    task.problem_id,
                    task.problem_judge_version,
                    &task.judge_mode,
                    code,
                    checker_language,
                    &self.languages,
                )
                .await
            {
                let (message, retryable) = match failure {
                    CompileFailure::Sandbox(error) => (error.to_string(), error.is_transient()),
                    CompileFailure::Rejected(message) => (message, false),
                };
                return (
                    self.finished(
                        &task,
                        node_id,
                        JudgeStatus::SystemError,
                        vec![],
                        Some(message),
                        compile_output,
                    ),
                    retryable,
                );
            }
        }
        if task.judge_case_mode == rhenium_core::JudgeCaseMode::FailFast {
            let mut cases = Vec::new();
            let mut last_progress = Instant::now();
            let mut case_specs = task.cases.clone();
            case_specs.sort_by_key(|case| case.seq);
            for spec in case_specs {
                let outcome = match self
                    .run_case(&task, run_command.clone(), spec.clone())
                    .await
                {
                    Ok(outcome) => outcome,
                    Err(error) => {
                        return (
                            self.finished(
                                &task,
                                node_id,
                                JudgeStatus::SystemError,
                                cases,
                                Some(error.to_string()),
                                compile_output,
                            ),
                            error.is_transient(),
                        );
                    }
                };
                let case = case_result(spec, outcome);
                let status = case.status;
                cases.push(case);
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
                if status != JudgeStatus::Accepted {
                    return (
                        self.finished(&task, node_id, status, cases, None, compile_output),
                        false,
                    );
                }
            }
            return (
                self.finished(
                    &task,
                    node_id,
                    JudgeStatus::Accepted,
                    cases,
                    None,
                    compile_output,
                ),
                false,
            );
        }
        self.run_all_cases(task, node_id, updates, run_command, compile_output)
            .await
    }
    pub(super) fn event(
        &self,
        task: &InternalJudgeTask,
        node: &str,
        state: JudgeResultState,
        status: JudgeStatus,
        cases: Vec<InternalJudgeCaseResult>,
    ) -> InternalJudgeResult {
        InternalJudgeResult {
            submit_id: task.submit_id,
            problem_judge_version: task.problem_judge_version,
            submission_judge_version: task.submission_judge_version,
            state,
            status,
            completed_cases: Some(cases.len() as i32),
            passed_cases: Some(
                cases
                    .iter()
                    .filter(|case| case.status == JudgeStatus::Accepted)
                    .count() as i32,
            ),
            total_cases: Some(task.cases.len() as i32),
            time_ms: None,
            memory_kb: None,
            judger_node: Some(
                node.chars()
                    .filter(|character| *character != '\0')
                    .take(64)
                    .collect(),
            ),
            error_message: None,
            compile_output: None,
            updated_at: time::OffsetDateTime::now_utc().unix_timestamp(),
            cases,
        }
    }
    pub(super) fn finished(
        &self,
        task: &InternalJudgeTask,
        node: &str,
        status: JudgeStatus,
        cases: Vec<InternalJudgeCaseResult>,
        error: Option<String>,
        compile: Option<String>,
    ) -> InternalJudgeResult {
        let mut result = self.event(task, node, JudgeResultState::Finished, status, cases);
        result.error_message = error.map(|value| super::sanitize_payload(&value, 4096));
        result.compile_output = compile.map(|value| super::sanitize_payload(&value, 16384));
        result.time_ms = Some(
            result
                .cases
                .iter()
                .map(|case| case.time_ms)
                .max()
                .unwrap_or(0),
        );
        result.memory_kb = Some(
            result
                .cases
                .iter()
                .map(|case| case.memory_kb)
                .max()
                .unwrap_or_default(),
        );
        result
    }
}

impl From<SandboxError> for rhenium_core::AppError {
    fn from(error: SandboxError) -> Self {
        rhenium_core::AppError::internal(error.to_string())
    }
}
