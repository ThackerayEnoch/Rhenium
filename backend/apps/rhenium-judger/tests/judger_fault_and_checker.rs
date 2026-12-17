#![allow(clippy::unwrap_used)]

use rhenium_core::{
    InternalJudgeCaseSpec, InternalJudgeTask, JudgeCaseMode, JudgeResultState, JudgeStatus,
    ProblemId, SubmissionId,
};
use rhenium_infra::config::JudgerConfig;
use rhenium_judger::{
    executor::JudgeExecutor,
    languages::LanguagesRegistry,
    sandbox::{
        protocol::{RunRequest, RunResult},
        SandboxClient, SandboxError, SandboxErrorKind, SandboxFuture,
    },
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::Mutex;

#[derive(Default)]
struct MockSandbox {
    requests: Mutex<Vec<RunRequest>>,
    actions: Mutex<VecDeque<MockAction>>,
    run_queue: Mutex<RunQueueState>,
    downloads: Mutex<HashMap<String, Vec<u8>>>,
    completed_runs: Mutex<Vec<String>>,
    active: AtomicUsize,
    maximum_active: AtomicUsize,
    next_file: AtomicUsize,
}

enum MockAction {
    Transient,
    CompileRejected,
}

enum RunScript {
    Failure(SandboxErrorKind),
    Result(String, Vec<u8>),
}

#[derive(Default)]
struct RunQueueState {
    scripts: VecDeque<RunScript>,
    delays: VecDeque<u64>,
}

impl MockSandbox {
    async fn fail_transient_compile_next(&self) {
        self.actions.lock().await.push_back(MockAction::Transient);
    }

    async fn reject_compile_next(&self) {
        self.actions
            .lock()
            .await
            .push_back(MockAction::CompileRejected);
    }

    async fn fail_run_next(&self, kind: SandboxErrorKind) {
        self.run_queue
            .lock()
            .await
            .scripts
            .push_back(RunScript::Failure(kind));
    }

    async fn delay_runs(&self, delays: [u64; 2]) {
        self.run_queue.lock().await.delays.extend(delays);
    }

    async fn respond_run_next(&self, status: &str, output: &[u8]) {
        self.run_queue
            .lock()
            .await
            .scripts
            .push_back(RunScript::Result(status.to_owned(), output.to_vec()));
    }

    async fn requests(&self) -> Vec<RunRequest> {
        self.requests.lock().await.clone()
    }

    fn response(status: &str, ids: &[(&str, String)]) -> RunResult {
        RunResult {
            status: status.to_owned(),
            exit_status: i32::from(status != "Accepted"),
            files: HashMap::from([("stdout".to_owned(), String::new())]),
            file_ids: ids
                .iter()
                .map(|(name, id)| ((*name).to_owned(), id.clone()))
                .collect(),
            ..RunResult::default()
        }
    }
}

fn is_compile_request(request: &RunRequest) -> bool {
    request
        .cmd
        .first()
        .and_then(|command| command.args.first())
        .is_some_and(|program| program.ends_with("/g++"))
}

impl SandboxClient for MockSandbox {
    fn run<'a>(&'a self, request: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>> {
        Box::pin(async move {
            self.requests.lock().await.push(request.clone());
            let is_compile = is_compile_request(request);
            let (script, delay_ms) = if is_compile {
                (None, 20)
            } else {
                let mut queue = self.run_queue.lock().await;
                (
                    queue.scripts.pop_front(),
                    queue.delays.pop_front().unwrap_or(20),
                )
            };
            let active = self.active.fetch_add(1, Ordering::Relaxed) + 1;
            self.maximum_active.fetch_max(active, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            self.active.fetch_sub(1, Ordering::Relaxed);

            let action = if is_compile {
                self.actions.lock().await.pop_front()
            } else {
                None
            };
            match action {
                Some(MockAction::Transient) => {
                    return Err(SandboxError::new(
                        SandboxErrorKind::Transient,
                        "temporary compiler transport error",
                    ));
                }
                Some(MockAction::CompileRejected) => {
                    return Ok(vec![Self::response("Nonzero Exit Status", &[])]);
                }
                None => {}
            }
            if is_compile {
                let file_id = format!("checker-{}", self.next_file.fetch_add(1, Ordering::Relaxed));
                return Ok(vec![Self::response("Accepted", &[("main", file_id)])]);
            }

            match script {
                Some(RunScript::Failure(kind)) => {
                    self.completed_runs.lock().await.push(format!("{kind:?}"));
                    return Err(SandboxError::new(kind, "scripted sandbox run failure"));
                }
                Some(RunScript::Result(status, output)) => {
                    let output_id =
                        format!("stdout-{}", self.next_file.fetch_add(1, Ordering::Relaxed));
                    self.downloads
                        .lock()
                        .await
                        .insert(output_id.clone(), output);
                    self.completed_runs.lock().await.push(status.clone());
                    return Ok(vec![Self::response(&status, &[("stdout", output_id)])]);
                }
                None => {}
            }

            if request.cmd.len() == 2 {
                return Ok(vec![
                    Self::response("Accepted", &[]),
                    Self::response("Accepted", &[]),
                ]);
            }
            let is_checker = request
                .cmd
                .first()
                .is_some_and(|command| command.copy_in.contains_key("checker"));
            if is_checker {
                return Ok(vec![Self::response("Accepted", &[])]);
            }
            let stdout = format!("stdout-{}", self.next_file.fetch_add(1, Ordering::Relaxed));
            self.downloads
                .lock()
                .await
                .insert(stdout.clone(), b"wrong output".to_vec());
            self.completed_runs.lock().await.push("Accepted".to_owned());
            Ok(vec![Self::response("Accepted", &[("stdout", stdout)])])
        })
    }

    fn upload_file<'a>(&'a self, _bytes: &'a [u8]) -> SandboxFuture<'a, String> {
        Box::pin(async { Ok("uploaded-input".to_owned()) })
    }

    fn download_file<'a>(&'a self, _id: &'a str, _max_bytes: usize) -> SandboxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            Ok(self
                .downloads
                .lock()
                .await
                .get(_id)
                .cloned()
                .unwrap_or_default())
        })
    }

    fn delete_file<'a>(&'a self, _id: &'a str) -> SandboxFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }

    fn ping_version<'a>(&'a self) -> SandboxFuture<'a, bool> {
        Box::pin(async { Ok(true) })
    }
}

fn task(mode: &str, case_mode: JudgeCaseMode, cases: usize) -> InternalJudgeTask {
    InternalJudgeTask {
        submit_id: SubmissionId::new(41).unwrap(),
        problem_id: ProblemId::new(7).unwrap(),
        contest_id: None,
        problem_judge_version: 2,
        submission_judge_version: 3,
        time_limit_ms: 1000,
        memory_limit_mb: 256,
        stack_limit_mb: 64,
        language_id: 4,
        language_name: "Python 3".to_owned(),
        compile_command: None,
        judge_mode: mode.to_owned(),
        judge_case_mode: case_mode,
        remove_end_blank: true,
        spj_code: Some("int main() { return 0; }".to_owned()),
        spj_language: Some("C++ 17".to_owned()),
        code: "print(1)".to_owned(),
        cases: (0..cases)
            .map(|index| InternalJudgeCaseSpec {
                case_id: index as i64 + 1,
                seq: index as i32,
                input_file: format!("{index}.in"),
                output_file: format!("{index}.out"),
            })
            .collect(),
    }
}

fn make_case_files(root: &std::path::Path, count: usize) {
    let directory = rhenium_infra::storage::StoragePaths::with_config(
        &JudgerConfig::from_lookup(|key| {
            (key == "DATA_DIR").then(|| root.to_string_lossy().into_owned())
        })
        .unwrap()
        .storage,
    )
    .unwrap()
    .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&directory).unwrap();
    for index in 0..count {
        std::fs::write(directory.join(format!("{index}.in")), b"").unwrap();
        std::fs::write(directory.join(format!("{index}.out")), b"").unwrap();
    }
}

fn config_with_root(max_concurrency: usize, root: &std::path::Path) -> JudgerConfig {
    JudgerConfig::from_lookup(|key| match key {
        "JUDGER_MAX_CONCURRENCY" => Some(max_concurrency.to_string()),
        "DATA_DIR" => Some(root.to_string_lossy().into_owned()),
        _ => None,
    })
    .unwrap()
}

fn simulate_finished_publish_and_ack(publish_succeeds: bool, events: &mut Vec<&'static str>) {
    events.push("finished_published");
    if publish_succeeds {
        events.push("publish_confirmed");
        events.push("ack");
    }
}

#[tokio::test]
async fn spj_and_interactive_precompile_once_at_parallelism_one_and_four() {
    for mode in ["spj", "interactive"] {
        for parallelism in [1, 4] {
            let root = std::env::temp_dir().join(format!(
                "rhenium-checker-{mode}-{parallelism}-{}",
                uuid::Uuid::new_v4()
            ));
            make_case_files(&root, 4);
            let config = config_with_root(parallelism, &root);
            let languages = Arc::new(LanguagesRegistry::load(&config).unwrap());
            let mock = Arc::new(MockSandbox::default());
            let executor = JudgeExecutor::new(&config, mock.clone(), languages).unwrap();
            let outcome = executor
                .execute(
                    task(mode, JudgeCaseMode::AllCases, 4),
                    "node",
                    tokio::sync::mpsc::channel(16).0,
                )
                .await;
            assert_eq!(
                outcome.status,
                JudgeStatus::Accepted,
                "{mode}/{parallelism}: {:?}",
                outcome.error_message
            );
            let requests = mock.requests().await;
            let compile_requests: Vec<_> = requests
                .iter()
                .filter(|request| is_compile_request(request))
                .collect();
            assert_eq!(compile_requests.len(), 1, "{mode}/{parallelism}");
            let checker_requests: Vec<_> = requests
                .iter()
                .flat_map(|request| &request.cmd)
                .filter(|command| {
                    command.copy_in.contains_key("checker")
                        || command.copy_in.contains_key("interactor")
                })
                .collect();
            assert_eq!(checker_requests.len(), 4, "{mode}/{parallelism}");
            let artifact_name = if mode == "spj" {
                "checker"
            } else {
                "interactor"
            };
            let checker_id = checker_requests[0].copy_in[artifact_name]
                .file_id()
                .expect("checker uses a compiled remote artifact");
            assert!(checker_requests
                .iter()
                .all(|command| { command.copy_in[artifact_name].file_id() == Some(checker_id) }));
            if parallelism == 4 {
                assert!(mock.maximum_active.load(Ordering::Relaxed) > 1);
                assert!(mock.maximum_active.load(Ordering::Relaxed) <= 4);
            }
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

#[tokio::test]
async fn checker_rejection_is_not_cached_or_retried_for_both_modes_and_parallelisms() {
    for mode in ["spj", "interactive"] {
        for parallelism in [1, 4] {
            let root = std::env::temp_dir().join(format!(
                "rhenium-checker-rejected-{mode}-{parallelism}-{}",
                uuid::Uuid::new_v4()
            ));
            make_case_files(&root, 8);
            let config = config_with_root(parallelism, &root);
            let languages = Arc::new(LanguagesRegistry::load(&config).unwrap());
            let mock = Arc::new(MockSandbox::default());
            mock.reject_compile_next().await;
            let executor = JudgeExecutor::new(&config, mock.clone(), languages).unwrap();
            let rejected = executor
                .execute_with_outcome(
                    Arc::new(task(mode, JudgeCaseMode::AllCases, 8)),
                    "node",
                    tokio::sync::mpsc::channel(16).0,
                )
                .await;
            assert_eq!(
                rejected.result.status,
                JudgeStatus::SystemError,
                "{mode}/{parallelism}"
            );
            assert!(!rejected.retryable, "{mode}/{parallelism}");
            let requests = mock.requests().await;
            assert_eq!(requests.len(), 1, "{mode}/{parallelism}");
            assert!(is_compile_request(&requests[0]), "{mode}/{parallelism}");

            let _second = executor
                .execute_with_outcome(
                    Arc::new(task(mode, JudgeCaseMode::AllCases, 8)),
                    "node",
                    tokio::sync::mpsc::channel(16).0,
                )
                .await;
            let requests = mock.requests().await;
            let compile_runs = requests
                .iter()
                .filter(|request| is_compile_request(request))
                .count();
            assert_eq!(compile_runs, 2, "{mode}/{parallelism}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

#[tokio::test]
async fn transient_fault_matrix_is_retryable_for_each_completion_order() {
    let scenarios = [
        (
            "WA",
            JudgeStatus::WrongAnswer,
            Some("Accepted"),
            b"wrong".as_slice(),
        ),
        (
            "PE",
            JudgeStatus::PresentationError,
            Some("Accepted"),
            b" answer\n".as_slice(),
        ),
        (
            "TLE",
            JudgeStatus::TimeLimitExceeded,
            Some("Time Limit Exceeded"),
            b"".as_slice(),
        ),
        (
            "MLE",
            JudgeStatus::MemoryLimitExceeded,
            Some("Memory Limit Exceeded"),
            b"".as_slice(),
        ),
        (
            "RE",
            JudgeStatus::RuntimeError,
            Some("Nonzero Exit Status"),
            b"".as_slice(),
        ),
        (
            "AC",
            JudgeStatus::Accepted,
            Some("Accepted"),
            b"answer\n".as_slice(),
        ),
    ];
    for (label, paired_status, result_status, output) in scenarios {
        for delays in [[35, 0], [0, 35]] {
            let root = std::env::temp_dir().join(format!(
                "rhenium-fault-{label}-{}-{}",
                delays[0],
                uuid::Uuid::new_v4()
            ));
            make_case_files(&root, 2);
            let answer_dir = rhenium_infra::storage::StoragePaths::with_config(
                &JudgerConfig::from_lookup(|key| {
                    (key == "DATA_DIR").then(|| root.to_string_lossy().into_owned())
                })
                .unwrap()
                .storage,
            )
            .unwrap()
            .problem_testcase_dir(ProblemId::new(7).unwrap());
            std::fs::write(answer_dir.join("0.out"), b"answer\n").unwrap();
            std::fs::write(answer_dir.join("1.out"), b"answer\n").unwrap();
            let config = config_with_root(2, &root);
            let languages = Arc::new(LanguagesRegistry::load(&config).unwrap());
            let mock = Arc::new(MockSandbox::default());
            mock.fail_run_next(SandboxErrorKind::Transient).await;
            if let Some(status) = result_status {
                mock.respond_run_next(status, output).await;
            }
            mock.delay_runs(delays).await;
            let executor = JudgeExecutor::new(&config, mock.clone(), languages).unwrap();
            let outcome = executor
                .execute_with_outcome(
                    Arc::new(task("default", JudgeCaseMode::AllCases, 2)),
                    "node",
                    tokio::sync::mpsc::channel(8).0,
                )
                .await;
            assert_eq!(
                outcome.result.status,
                JudgeStatus::SystemError,
                "{label}/{delays:?}"
            );
            assert!(outcome.retryable, "{label}/{delays:?}");
            assert!(
                outcome
                    .result
                    .cases
                    .iter()
                    .any(|case| case.status == paired_status),
                "{label}/{delays:?}: {:?}",
                outcome
                    .result
                    .cases
                    .iter()
                    .map(|case| case.status)
                    .collect::<Vec<_>>()
            );
            assert_eq!(mock.requests().await.len(), 2, "{label}/{delays:?}");
            assert_eq!(mock.maximum_active.load(Ordering::Relaxed), 2);
            let completed = mock.completed_runs.lock().await.clone();
            let expected_order = if delays == [35, 0] {
                vec![result_status.unwrap().to_owned(), "Transient".to_owned()]
            } else {
                vec!["Transient".to_owned(), result_status.unwrap().to_owned()]
            };
            assert_eq!(completed, expected_order, "{label}/{delays:?}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

#[tokio::test]
async fn nonretryable_fault_matrix_overrides_transient_in_both_completion_orders() {
    let scenarios = [
        ("InternalError", None, Some("Internal Error")),
        (
            "InvalidResponse",
            Some(SandboxErrorKind::InvalidResponse),
            None,
        ),
        ("FileError", None, Some("File Error")),
    ];
    for (label, failure, response_status) in scenarios {
        for delays in [[35, 0], [0, 35]] {
            let root = std::env::temp_dir().join(format!(
                "rhenium-nonretryable-{label}-{}-{}",
                delays[0],
                uuid::Uuid::new_v4()
            ));
            make_case_files(&root, 2);
            let config = config_with_root(2, &root);
            let languages = Arc::new(LanguagesRegistry::load(&config).unwrap());
            let mock = Arc::new(MockSandbox::default());
            mock.fail_run_next(SandboxErrorKind::Transient).await;
            if let Some(failure) = failure {
                mock.fail_run_next(failure).await;
            } else {
                mock.respond_run_next(response_status.unwrap(), b"").await;
            }
            mock.delay_runs(delays).await;
            let executor = JudgeExecutor::new(&config, mock.clone(), languages).unwrap();
            let outcome = executor
                .execute_with_outcome(
                    Arc::new(task("default", JudgeCaseMode::AllCases, 2)),
                    "node",
                    tokio::sync::mpsc::channel(8).0,
                )
                .await;
            assert_eq!(
                outcome.result.status,
                JudgeStatus::SystemError,
                "{label}/{delays:?}"
            );
            assert!(!outcome.retryable, "{label}/{delays:?}");
            assert_eq!(mock.requests().await.len(), 2, "{label}/{delays:?}");
            let completed = mock.completed_runs.lock().await.clone();
            let pair_name = failure.map_or_else(
                || response_status.unwrap().to_owned(),
                |kind| format!("{kind:?}"),
            );
            let expected_order = if delays == [35, 0] {
                vec![pair_name, "Transient".to_owned()]
            } else {
                vec!["Transient".to_owned(), pair_name]
            };
            assert_eq!(completed, expected_order, "{label}/{delays:?}");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

#[tokio::test]
async fn consumer_retry_policy_retries_transient_checker_compilation() {
    let root = std::env::temp_dir().join(format!("rhenium-checker-retry-{}", uuid::Uuid::new_v4()));
    make_case_files(&root, 1);
    let config = config_with_root(1, &root);
    let languages = Arc::new(LanguagesRegistry::load(&config).unwrap());
    let mock = Arc::new(MockSandbox::default());
    mock.fail_transient_compile_next().await;
    let executor = JudgeExecutor::new(&config, mock.clone(), languages).unwrap();
    let mut outcome = executor
        .execute_with_outcome(
            Arc::new(task("interactive", JudgeCaseMode::FailFast, 1)),
            "node",
            tokio::sync::mpsc::channel(8).0,
        )
        .await;
    let mut attempts = 1;
    for retry in 0..2 {
        if outcome.result.status != JudgeStatus::SystemError || !outcome.retryable {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100_u64 << retry)).await;
        attempts += 1;
        outcome = executor
            .execute_with_outcome(
                Arc::new(task("interactive", JudgeCaseMode::FailFast, 1)),
                "node",
                tokio::sync::mpsc::channel(8).0,
            )
            .await;
    }
    assert_eq!(outcome.result.status, JudgeStatus::Accepted);
    assert_eq!(attempts, 2);
    assert_eq!(mock.requests().await.len(), 3);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn consumer_retry_and_ack_simulation_publishes_one_finished_before_ack() {
    const MAX_ATTEMPTS: usize = 3;

    let scenarios = [
        ("transient-wa", 2, 4, JudgeStatus::WrongAnswer),
        ("transient-exhausted", 3, 6, JudgeStatus::SystemError),
        ("transient-internal", 1, 2, JudgeStatus::SystemError),
    ];
    for (scenario, expected_attempts, expected_runs, expected_status) in scenarios {
        let root = std::env::temp_dir().join(format!(
            "rhenium-consumer-{scenario}-{}",
            uuid::Uuid::new_v4()
        ));
        make_case_files(&root, 2);
        let config = config_with_root(2, &root);
        let languages = Arc::new(LanguagesRegistry::load(&config).unwrap());
        let mock = Arc::new(MockSandbox::default());
        match scenario {
            "transient-wa" => {
                mock.fail_run_next(SandboxErrorKind::Transient).await;
                mock.respond_run_next("Accepted", b"wrong").await;
                mock.respond_run_next("Accepted", b"wrong").await;
                mock.respond_run_next("Accepted", b"").await;
            }
            "transient-exhausted" => {
                for _ in 0..6 {
                    mock.fail_run_next(SandboxErrorKind::Transient).await;
                }
            }
            "transient-internal" => {
                mock.fail_run_next(SandboxErrorKind::Transient).await;
                mock.respond_run_next("Internal Error", b"").await;
            }
            _ => unreachable!(),
        }
        let executor = JudgeExecutor::new(&config, mock.clone(), languages).unwrap();
        let mut events = Vec::new();
        let mut attempts = 0;
        let mut outcome;
        loop {
            attempts += 1;
            outcome = executor
                .execute_with_outcome(
                    Arc::new(task("default", JudgeCaseMode::AllCases, 2)),
                    "node",
                    tokio::sync::mpsc::channel(8).0,
                )
                .await;
            if !outcome.retryable
                || outcome.result.status != JudgeStatus::SystemError
                || attempts == MAX_ATTEMPTS
            {
                break;
            }
        }
        assert_eq!(attempts, expected_attempts, "{scenario}");
        assert_eq!(outcome.result.state, JudgeResultState::Finished);
        assert_eq!(outcome.result.status, expected_status, "{scenario}");
        assert_eq!(mock.requests().await.len(), expected_runs, "{scenario}");
        simulate_finished_publish_and_ack(true, &mut events);
        assert_eq!(
            events
                .iter()
                .filter(|event| **event == "finished_published")
                .count(),
            1
        );
        assert_eq!(events.iter().filter(|event| **event == "ack").count(), 1);
        let publish_confirmation = events
            .iter()
            .position(|event| *event == "publish_confirmed")
            .unwrap();
        let ack = events.iter().position(|event| *event == "ack").unwrap();
        assert!(publish_confirmation < ack, "{scenario}: {events:?}");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn failed_finished_publish_does_not_ack() {
    let mut events = Vec::new();
    simulate_finished_publish_and_ack(false, &mut events);
    assert_eq!(events, ["finished_published"]);
    assert!(!events.contains(&"ack"));
}

#[test]
fn compile_limit_errors_name_the_exact_field() {
    let original = include_str!("../../../../config/languages.toml");
    let cases = [
        ("cpu_limit_ms = 0", "compile.cpu_limit_ms"),
        ("clock_limit_ms = 0", "compile.clock_limit_ms"),
        ("memory_limit_mb = 0", "compile.memory_limit_mb"),
        ("cpu_limit_ms = 18446744073710", "compile.cpu_limit_ms"),
        ("clock_limit_ms = 18446744073710", "compile.clock_limit_ms"),
        (
            "memory_limit_mb = 17592186044416",
            "compile.memory_limit_mb",
        ),
    ];
    let path = std::env::temp_dir().join(format!("rhenium-limits-{}.toml", uuid::Uuid::new_v4()));
    for (replacement, expected_field) in cases {
        let mut modified = original.to_owned();
        let start = modified.find("[languages.compile]").unwrap();
        let end = modified[start..]
            .find("\n[")
            .map(|offset| start + offset)
            .unwrap_or(modified.len());
        let section = modified[start..end].to_owned();
        let key = replacement.split(" = ").next().unwrap();
        let line = section
            .lines()
            .find(|line| line.trim_start().starts_with(key))
            .unwrap();
        modified.replace_range(start..end, &section.replacen(line, replacement, 1));
        std::fs::write(&path, modified).unwrap();
        let custom = JudgerConfig::from_lookup(|key| {
            (key == "RHENIUM_LANGUAGES_CONFIG").then(|| path.to_string_lossy().into_owned())
        })
        .unwrap();
        let error = LanguagesRegistry::load(&custom).unwrap_err().to_string();
        assert_eq!(
            error,
            format!("internal error: invalid language profile C++ 17 field {expected_field}")
        );
    }
    let _ = std::fs::remove_file(path);
}
