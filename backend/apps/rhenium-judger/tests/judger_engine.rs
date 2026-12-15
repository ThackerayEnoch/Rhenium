#![allow(clippy::unwrap_used)]

use rhenium_core::{
    InternalJudgeCaseSpec, InternalJudgeTask, JudgeCaseMode, JudgeResultState, JudgeStatus,
    ProblemId, SubmissionId,
};
use rhenium_infra::config::JudgerConfig;
use rhenium_judger::{
    compare::{compare, CompareVerdict},
    executor::{
        default::{map_result, run_default},
        interactive::run_interactive,
        spj::run_spj,
        JudgeExecutor,
    },
    http::{compile_spj, metrics_system, router, CompileRequest, HttpState},
    languages::{with_path, LanguagesRegistry},
    sandbox::{
        files::RemoteFileCache,
        parse_run_results,
        protocol::{Cmd, File, PipeIndex, PipeMap, RunRequest, RunResult},
        run_with_cached_input, HttpGoJudgeClient, SandboxClient, SandboxFuture,
    },
    spj::CheckerCache,
    testcase,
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

#[tokio::test]
async fn go_judge_sends_bearer_on_run_upload_and_delete_only_when_configured(
) -> Result<(), Box<dyn std::error::Error>> {
    use axum::{
        http::{header, HeaderMap, Method, StatusCode, Uri},
        routing::{delete, post},
        Router,
    };

    let requests = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&requests);
    let handler = move |method: Method, uri: Uri, headers: HeaderMap| {
        let capture = Arc::clone(&capture);
        async move {
            let path = uri.path().to_owned();
            let body = match path.as_str() {
                "/run" => "[]",
                "/file" => r#""mock-file""#,
                _ => "",
            };
            capture.lock().await.push((method, path, headers));
            (StatusCode::OK, body)
        }
    };
    let mock = Router::new()
        .route("/run", post(handler.clone()))
        .route("/file", post(handler.clone()))
        .route("/file/{id}", delete(handler));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let base_url = format!("http://{}", listener.local_addr()?);
    let server = tokio::spawn(async move { axum::serve(listener, mock).await });
    let run = RunRequest {
        cmd: Vec::new(),
        pipe_mapping: Vec::new(),
    };

    for token in ["sandbox-test-token", ""] {
        let client = HttpGoJudgeClient::new(
            base_url.clone(),
            token.to_owned(),
            Duration::from_secs(2),
            1,
        )?;
        let run_result = client.run(&run).await?;
        assert!(run_result.is_empty());
        let file_id = client.upload_file(b"mock input").await?;
        assert_eq!(file_id, "mock-file");
        client.delete_file(&file_id).await?;
    }
    server.abort();
    let requests = requests.lock().await;
    assert_eq!(requests.len(), 6);
    for (index, (method, path, headers)) in requests.iter().enumerate() {
        let (expected_method, expected_path) = [
            (Method::POST, "/run"),
            (Method::POST, "/file"),
            (Method::DELETE, "/file/mock-file"),
        ][index % 3]
            .clone();
        assert_eq!(method, expected_method);
        assert_eq!(path, expected_path);
        assert!(!headers.contains_key("x-auth-token"));
        if index < 3 {
            assert_eq!(
                headers.get(header::AUTHORIZATION),
                Some(&axum::http::HeaderValue::from_static(
                    "Bearer sandbox-test-token"
                ))
            );
        } else {
            assert!(!headers.contains_key(header::AUTHORIZATION));
        }
    }
    Ok(())
}

#[derive(Default)]
struct MockSandbox {
    responses: Mutex<VecDeque<Vec<RunResult>>>,
    failures: Mutex<VecDeque<String>>,
    requests: Mutex<Vec<RunRequest>>,
    uploads: Mutex<Vec<usize>>,
    deleted: Mutex<Vec<String>>,
    next_id: AtomicUsize,
}
impl MockSandbox {
    async fn respond(&self, responses: Vec<RunResult>) {
        self.responses.lock().await.push_back(responses);
    }
    async fn fail_next(&self, message: &str) {
        self.failures.lock().await.push_back(message.to_owned());
    }
    async fn requests(&self) -> Vec<RunRequest> {
        self.requests.lock().await.clone()
    }
    fn file_id(&self) -> String {
        format!("remote-{}", self.next_id.fetch_add(1, Ordering::Relaxed))
    }
}
impl SandboxClient for MockSandbox {
    fn run<'a>(&'a self, request: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>> {
        Box::pin(async move {
            self.requests.lock().await.push(request.clone());
            if let Some(message) = self.failures.lock().await.pop_front() {
                return Err(rhenium_core::AppError::internal(format!(
                    "go-judge transient: {message}"
                )));
            }
            Ok(self
                .responses
                .lock()
                .await
                .pop_front()
                .unwrap_or_else(|| vec![result("Accepted", 0, Some(""), None)]))
        })
    }
    fn upload_file<'a>(&'a self, bytes: &'a [u8]) -> SandboxFuture<'a, String> {
        Box::pin(async move {
            self.uploads.lock().await.push(bytes.len());
            Ok(self.file_id())
        })
    }
    fn delete_file<'a>(&'a self, id: &'a str) -> SandboxFuture<'a, ()> {
        Box::pin(async move {
            self.deleted.lock().await.push(id.to_owned());
            Ok(())
        })
    }
    fn ping_version<'a>(&'a self) -> SandboxFuture<'a, bool> {
        Box::pin(async { Ok(true) })
    }
}
fn result(
    status: &str,
    exit_status: i32,
    stdout: Option<&str>,
    file_id: Option<&str>,
) -> RunResult {
    let mut files = HashMap::new();
    if stdout.is_some() {
        files.insert("stdout".to_owned(), stdout.unwrap_or_default().to_owned());
    }
    let mut file_ids = HashMap::new();
    if let Some(file_id) = file_id {
        file_ids.insert("stdout".to_owned(), file_id.to_owned());
    }
    RunResult {
        status: status.to_owned(),
        exit_status,
        time: 3_000_000,
        memory: 2048,
        files,
        file_ids,
        ..RunResult::default()
    }
}
fn config(root: Option<String>) -> JudgerConfig {
    JudgerConfig::from_lookup(|key| {
        if key == "DATA_DIR" {
            root.clone()
        } else {
            None
        }
    })
    .unwrap()
}
fn registry(config: &JudgerConfig) -> Arc<LanguagesRegistry> {
    Arc::new(LanguagesRegistry::load(config).unwrap())
}
fn task(mode: &str, case_mode: JudgeCaseMode, count: usize) -> InternalJudgeTask {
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
        spj_code: None,
        spj_language: None,
        code: "print(1)".to_owned(),
        cases: (0..count)
            .map(|index| InternalJudgeCaseSpec {
                case_id: index as i64 + 1,
                seq: index as i32,
                input_file: format!("{index}.in"),
                output_file: format!("{index}.out"),
            })
            .collect(),
    }
}

#[test]
fn language_limits_and_path_environment_match_all_seven_profiles() {
    let config = config(None);
    let languages = LanguagesRegistry::load(&config).unwrap();
    assert_eq!(languages.all().count(), 7);
    for (name, time, memory) in [
        ("C++ 17", 1000, 256),
        ("C++ 20", 1000, 256),
        ("C 11", 1000, 256),
        ("Rust", 1000, 256),
        ("Go", 1000, 320),
        ("Java 17", 2000, 576),
        ("Python 3", 3000, 320),
    ] {
        let limits = languages.get(name).unwrap().effective_limits(1000, 256, 64);
        assert_eq!(
            (limits.time_ms, limits.memory_bytes / 1_048_576),
            (time, memory)
        );
    }
    assert!(with_path(&[])
        .iter()
        .any(|value| value.starts_with("PATH=")));
    assert_eq!(
        languages.get("Java 17").unwrap().run_args(576)[2],
        "-Xmx576m"
    );
    assert_eq!(
        languages
            .get("Java 17")
            .unwrap()
            .compile
            .as_ref()
            .unwrap()
            .args,
        [
            "/bin/sh",
            "-c",
            "javac -encoding UTF-8 Main.java && jar -J-Djava.io.tmpdir=. cf Main.jar *.class"
        ]
    );
    let go = languages.get("Go").unwrap();
    let go_compile = go.compile.as_ref().unwrap();
    assert!(go_compile.args.contains(&"-p=1".to_owned()));
    assert_eq!(go_compile.proc_limit, 128);
    assert!(go_compile.env.contains(&"GOMAXPROCS=2".to_owned()));
    assert!(go.run.env.contains(&"GOMAXPROCS=1".to_owned()));
    assert!(languages.get("Python 3").unwrap().compile.is_none());
}

#[test]
fn default_comparator_and_sandbox_statuses_cover_verdict_boundaries() {
    assert_eq!(
        compare(b"1 2\r\n\r\n", b"1 2\n", true),
        CompareVerdict::Accepted
    );
    assert_eq!(
        compare(b"1  2\n", b"1 2\n", false),
        CompareVerdict::PresentationError
    );
    assert_eq!(
        compare(b"1 3\n", b"1 2\n", true),
        CompareVerdict::WrongAnswer
    );
    for (status, expected) in [
        ("Accepted", JudgeStatus::Accepted),
        ("Time Limit Exceeded", JudgeStatus::TimeLimitExceeded),
        ("Memory Limit Exceeded", JudgeStatus::MemoryLimitExceeded),
        ("Output Limit Exceeded", JudgeStatus::RuntimeError),
        ("Signalled", JudgeStatus::RuntimeError),
        ("Nonzero Exit Status", JudgeStatus::RuntimeError),
        ("Internal Error", JudgeStatus::SystemError),
        ("File Error", JudgeStatus::SystemError),
    ] {
        let mapped = map_result(&result(status, 1, None, None));
        assert_eq!(mapped.status, expected);
    }
    assert_eq!(
        map_result(&result("Output Limit Exceeded", 1, None, None))
            .checker_message
            .as_deref(),
        Some("Output limit exceeded")
    );
}

#[test]
fn run_endpoint_parses_top_level_array_and_cmd_files_match_go_judge_shape() {
    let parsed = parse_run_results(br#"[{"status":"Accepted","exitStatus":0}]"#).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].status, "Accepted");
    let command = Cmd {
        files: vec![None, None, Some(File::collector("stderr", 4096))],
        copy_out: vec!["stderr?".to_owned()],
        copy_out_cached: vec!["stdout?".to_owned()],
        ..Cmd::default()
    };
    let json = serde_json::to_value(command).unwrap();
    assert_eq!(
        json["files"],
        serde_json::json!([null, null, {"name":"stderr", "max":4096}])
    );
    assert_eq!(json["copyOut"], serde_json::json!(["stderr?"]));
    assert_eq!(json["copyOutCached"], serde_json::json!(["stdout?"]));
    assert_eq!(
        serde_json::to_value(File::inline("ignored", "source")).unwrap(),
        serde_json::json!({"content":"source"})
    );
    assert_eq!(
        serde_json::to_value(File::remote("file-id")).unwrap(),
        serde_json::json!({"fileId":"file-id"})
    );
    assert_eq!(
        serde_json::to_value(File::collector("stdout", 99)).unwrap(),
        serde_json::json!({"name":"stdout", "max":99})
    );
}

#[tokio::test]
async fn delete_rejects_traversal_and_checker_failures_are_not_cached() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let http = HttpGoJudgeClient::new(
        "http://127.0.0.1:1".to_owned(),
        String::new(),
        Duration::from_secs(1),
        1,
    )
    .unwrap();
    assert!(http.delete_file("..").await.is_err());
    assert!(http.delete_file("folder/id").await.is_err());
    let config = config(None);
    let languages = registry(&config);
    let checkers = CheckerCache::new(client);
    for _ in 0..2 {
        mock.respond(vec![result(
            "Nonzero Exit Status",
            1,
            Some("syntax error"),
            None,
        )])
        .await;
        assert!(checkers
            .compile(
                ProblemId::new(7).unwrap(),
                1,
                "spj",
                "invalid code",
                "C++ 17",
                &languages
            )
            .await
            .is_err());
    }
    assert_eq!(mock.requests().await.len(), 2);
}

#[tokio::test]
async fn checker_cache_cleanup_deletes_shared_artifacts_before_returning() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client);
    let languages = registry(&config(None));

    for artifact_id in ["checker-a", "checker-b"] {
        let mut compiled = result("Accepted", 0, Some(""), None);
        compiled
            .file_ids
            .insert("main".to_owned(), artifact_id.to_owned());
        mock.respond(vec![compiled]).await;
    }
    let first = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "spj",
            "checker one",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    let second = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "spj",
            "checker two",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();

    assert_eq!(first.file_id(), "checker-a");
    assert_eq!(second.file_id(), "checker-b");
    checkers.cleanup().await;

    let mut deleted = mock.deleted.lock().await.clone();
    deleted.sort();
    assert_eq!(deleted, ["checker-a", "checker-b"]);
    assert_eq!(first.file_id(), "");
    assert_eq!(second.file_id(), "");
    checkers.cleanup().await;
    assert_eq!(mock.deleted.lock().await.len(), 2);
}

#[tokio::test]
async fn checker_eviction_preserves_artifact_while_clone_is_held() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client);
    let languages = registry(&config(None));
    let problem_id = ProblemId::new(7).unwrap();

    let mut held_result = result("Accepted", 0, Some(""), None);
    held_result
        .file_ids
        .insert("main".to_owned(), "checker-held".to_owned());
    mock.respond(vec![held_result]).await;
    let held = checkers
        .compile(problem_id, 1, "spj", "held checker", "C++ 17", &languages)
        .await
        .unwrap();

    for index in 0..512 {
        let artifact_id = format!("checker-{index}");
        let mut compiled = result("Accepted", 0, Some(""), None);
        compiled.file_ids.insert("main".to_owned(), artifact_id);
        mock.respond(vec![compiled]).await;
        checkers
            .compile(
                problem_id,
                1,
                "spj",
                &format!("checker {index}"),
                "C++ 17",
                &languages,
            )
            .await
            .unwrap();
    }

    let mut recompiled = result("Accepted", 0, Some(""), None);
    recompiled
        .file_ids
        .insert("main".to_owned(), "checker-held-recompiled".to_owned());
    mock.respond(vec![recompiled]).await;
    let replacement = checkers
        .compile(problem_id, 1, "spj", "held checker", "C++ 17", &languages)
        .await
        .unwrap();
    assert_eq!(replacement.file_id(), "checker-held-recompiled");
    assert!(!mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|id| id == "checker-held"));

    drop(held);
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if mock
                .deleted
                .lock()
                .await
                .iter()
                .any(|id| id == "checker-held")
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    checkers.cleanup().await;
}

#[tokio::test]
async fn default_run_distinguishes_ac_pe_wa_and_spj_uses_testlib_exit_codes() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    for (stdout, expected_output, expected) in [
        ("ok\n", b"ok\n".as_slice(), CompareVerdict::Accepted),
        ("ok  \n", b"ok\n".as_slice(), CompareVerdict::Accepted),
        ("o  k", b"o k".as_slice(), CompareVerdict::PresentationError),
        ("bad", b"ok".as_slice(), CompareVerdict::WrongAnswer),
    ] {
        mock.respond(vec![result("Accepted", 0, Some(stdout), None)])
            .await;
        let outcome = run_default(
            &client,
            &cache,
            Cmd::default(),
            File::inline("stdin", String::new()),
            b"",
            expected_output,
            true,
        )
        .await
        .unwrap();
        let request = mock.requests().await.last().cloned().unwrap();
        assert_eq!(request.cmd[0].files.len(), 3);
        assert_eq!(
            serde_json::to_value(&request.cmd[0].files[0]).unwrap(),
            serde_json::json!({"content":""})
        );
        assert_eq!(request.cmd[0].copy_out, ["stdout?"]);
        assert!(request.cmd[0].copy_out_cached.is_empty());
        assert_eq!(
            outcome.status,
            match expected {
                CompareVerdict::Accepted => JudgeStatus::Accepted,
                CompareVerdict::PresentationError => JudgeStatus::PresentationError,
                CompareVerdict::WrongAnswer => JudgeStatus::WrongAnswer,
            }
        );
    }
    let mut compilation = result("Accepted", 0, None, None);
    compilation
        .file_ids
        .insert("main".to_owned(), "checker-id".to_owned());
    mock.respond(vec![compilation]).await;
    let checkers = CheckerCache::new(client.clone());
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "spj",
            "source",
            "C++ 17",
            &registry(&config(None)),
        )
        .await
        .unwrap();
    for (status, code, expected) in [
        ("Accepted", 0, JudgeStatus::Accepted),
        ("Nonzero Exit Status", 1, JudgeStatus::WrongAnswer),
        ("Nonzero Exit Status", 2, JudgeStatus::PresentationError),
        ("Nonzero Exit Status", 3, JudgeStatus::SystemError),
        ("Signalled", 13, JudgeStatus::SystemError),
        ("Internal Error", 1, JudgeStatus::SystemError),
    ] {
        mock.respond(vec![result("Accepted", 0, None, Some("stdout-id"))])
            .await;
        let mut checker_result = result(status, code, Some("checker detail"), None);
        checker_result.time = 90_000_000_000;
        checker_result.memory = 900_000_000;
        mock.respond(vec![checker_result]).await;
        let outcome = run_spj(
            &client,
            &cache,
            Cmd::default(),
            &checker,
            File::inline("stdin", "x"),
            b"x",
            File::inline("ans", "x"),
        )
        .await
        .unwrap();
        assert_eq!(outcome.status, expected);
        assert_eq!(outcome.time_ms, 3);
        assert_eq!(outcome.memory_kb, 2);
        let requests = mock.requests().await;
        let user_request = &requests[requests.len() - 2].cmd[0];
        let checker_request = &requests[requests.len() - 1].cmd[0];
        assert_eq!(user_request.copy_out_cached, ["stdout?"]);
        assert_eq!(user_request.files.len(), 3);
        assert_eq!(checker_request.files.len(), 3);
        assert_eq!(checker_request.copy_out, ["stderr?"]);
        assert!(mock.deleted.lock().await.iter().any(|id| id == "stdout-id"));
    }
}

#[tokio::test]
async fn interactive_interactor_wa_overrides_sigpipe_and_uses_dual_pipes() {
    let mock = Arc::new(MockSandbox::default());
    let mut interactor_wa = result("Nonzero Exit Status", 1, None, None);
    interactor_wa
        .files
        .insert("stderr".to_owned(), "wa".to_owned());
    mock.respond(vec![
        result("Output Limit Exceeded", 1, None, None),
        interactor_wa,
    ])
    .await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let outcome = run_interactive(
        &client,
        &cache,
        Cmd::default(),
        Cmd::default(),
        File::inline("stdin", "i"),
        b"i",
        File::inline("ans", "a"),
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::WrongAnswer);
    assert_eq!(outcome.checker_message.as_deref(), Some("wa"));
    let requests = mock.requests().await;
    let request = &requests[0];
    assert_eq!(request.cmd[1].args, ["./interactor", "in", "tout", "ans"]);
    assert_eq!(
        serde_json::to_value(&request.cmd[0].files).unwrap(),
        serde_json::json!([null, null, {"name":"stderr", "max":4096}])
    );
    assert_eq!(
        serde_json::to_value(&request.cmd[1].files).unwrap(),
        serde_json::json!([null, null, {"name":"stderr", "max":4096}])
    );
    assert_eq!(
        request.pipe_mapping[0],
        PipeMap {
            in_: PipeIndex { index: 0, fd: 1 },
            out: PipeIndex { index: 1, fd: 0 },
            name: "user_to_interactor".into(),
            max: 33_554_432,
            proxy: true
        }
    );
    assert_eq!(request.pipe_mapping[1].name, "interactor_to_user");
    assert_eq!(
        request.pipe_mapping[1],
        PipeMap {
            in_: PipeIndex { index: 1, fd: 1 },
            out: PipeIndex { index: 0, fd: 0 },
            name: "interactor_to_user".into(),
            max: 33_554_432,
            proxy: true
        }
    );
    mock.respond(vec![
        result("Accepted", 0, None, None),
        result("Accepted", 0, None, None),
    ])
    .await;
    let accepted = run_interactive(
        &client,
        &cache,
        Cmd::default(),
        Cmd::default(),
        File::inline("in", "i"),
        b"i",
        File::inline("ans", "a"),
    )
    .await
    .unwrap();
    assert_eq!(accepted.status, JudgeStatus::Accepted);
    mock.respond(vec![
        result("Output Limit Exceeded", 1, None, None),
        result("Accepted", 0, None, None),
    ])
    .await;
    let ole = run_interactive(
        &client,
        &cache,
        Cmd::default(),
        Cmd::default(),
        File::inline("in", "i"),
        b"i",
        File::inline("ans", "a"),
    )
    .await
    .unwrap();
    assert_eq!(ole.status, JudgeStatus::RuntimeError);
    assert_eq!(
        ole.checker_message.as_deref(),
        Some("Output limit exceeded")
    );
}

#[tokio::test]
async fn large_file_cache_reuses_evicts_and_repairs_file_error_once() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let large = vec![b'x'; 1024 * 1024 + 1];
    let first = cache.get_or_upload(&large).await.unwrap();
    let first_id = first.id().unwrap().to_owned();
    drop(first);
    let second = cache.get_or_upload(&large).await.unwrap();
    assert_eq!(second.id(), Some(first_id.as_str()));
    drop(second);
    let small_cache = RemoteFileCache::new(client.clone());
    for index in 0..257_u16 {
        let guard = small_cache
            .get_or_upload(&index.to_le_bytes())
            .await
            .unwrap();
        drop(guard);
    }
    assert_eq!(mock.deleted.lock().await.len(), 1);
    let stale = cache.get_or_upload(&large).await.unwrap();
    let stale_id = stale.id().unwrap().to_owned();
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [("in".to_owned(), File::remote(stale_id))].into(),
            ..Cmd::default()
        }],
        pipe_mapping: vec![],
    };
    mock.respond(vec![result("File Error", 1, None, None)])
        .await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let results = run_with_cached_input(&client, &cache, &request, &large)
        .await
        .unwrap();
    assert_eq!(results[0].status, "Accepted");
    assert_ne!(
        mock.requests().await[1].cmd[0].copy_in["in"].file_id(),
        request.cmd[0].copy_in["in"].file_id()
    );
    let duplicated = RunRequest {
        cmd: vec![Cmd {
            files: vec![Some(File::remote("stale"))],
            copy_in: [("in".to_owned(), File::remote("stale"))].into(),
            ..Cmd::default()
        }],
        pipe_mapping: vec![],
    };
    mock.respond(vec![result("File Error", 1, None, None)])
        .await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let _ = run_with_cached_input(&client, &cache, &duplicated, &large)
        .await
        .unwrap();
    let retried = mock.requests().await.pop().unwrap();
    assert_eq!(
        retried.cmd[0].files[0].as_ref().unwrap().file_id(),
        retried.cmd[0].copy_in["in"].file_id()
    );
}

#[tokio::test]
async fn interpreted_execution_starts_judging_and_fail_fast_short_circuits() {
    let root = std::env::temp_dir().join(format!("rhenium-judger-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    for index in 0..2 {
        std::fs::write(problem_dir.join(format!("{index}.in")), b"").unwrap();
        std::fs::write(problem_dir.join(format!("{index}.out")), b"ok").unwrap();
    }
    std::fs::write(
        problem_dir.join("0.out"),
        vec![b'x'; testcase::INLINE_LIMIT + 1],
    )
    .unwrap();
    let mock = Arc::new(MockSandbox::default());
    mock.respond(vec![result("Accepted", 0, Some("wrong"), None)])
        .await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let finished = executor
        .execute(task("default", JudgeCaseMode::FailFast, 2), "node", tx)
        .await;
    assert_eq!(finished.status, JudgeStatus::WrongAnswer);
    assert_eq!(finished.cases.len(), 1);
    assert_eq!(finished.state, JudgeResultState::Finished);
    assert_eq!(mock.requests().await.len(), 1);
    assert!(mock.uploads.lock().await.is_empty());
    assert_eq!(rx.recv().await.unwrap().status, JudgeStatus::Judging);
    let all_mock = Arc::new(MockSandbox::default());
    all_mock
        .respond(vec![result("Accepted", 0, Some("bad"), None)])
        .await;
    all_mock
        .respond(vec![result("Accepted", 0, Some("o  k"), None)])
        .await;
    let all_client: Arc<dyn SandboxClient> = all_mock.clone();
    let all_executor = JudgeExecutor::new(&config, all_client, registry(&config)).unwrap();
    std::fs::write(problem_dir.join("0.out"), b"ok").unwrap();
    std::fs::write(problem_dir.join("1.out"), b"o k").unwrap();
    let all_result = all_executor
        .execute(
            task("default", JudgeCaseMode::AllCases, 2),
            "node",
            tokio::sync::mpsc::channel(8).0,
        )
        .await;
    assert_eq!(all_result.status, JudgeStatus::WrongAnswer);
    assert_eq!(all_result.cases.len(), 2);
    assert_eq!(all_mock.requests().await.len(), 2);
    let compile_mock = Arc::new(MockSandbox::default());
    let mut compile_result = result("Accepted", 1, Some("compiler failed"), None);
    compile_result
        .file_ids
        .insert("main".to_owned(), "never-used".to_owned());
    compile_mock.respond(vec![compile_result]).await;
    let compile_client: Arc<dyn SandboxClient> = compile_mock;
    let compile_executor = JudgeExecutor::new(&config, compile_client, registry(&config)).unwrap();
    let mut compiled_task = task("default", JudgeCaseMode::FailFast, 1);
    compiled_task.language_name = "Rust".to_owned();
    let compile_result = compile_executor
        .execute(compiled_task, "node", tokio::sync::mpsc::channel(8).0)
        .await;
    assert_eq!(compile_result.status, JudgeStatus::CompileError);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn compiled_execution_orders_lifecycle_and_cleans_compiled_file_guard() {
    let root = std::env::temp_dir().join(format!("rhenium-compile-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    std::fs::write(problem_dir.join("0.in"), b"").unwrap();
    std::fs::write(problem_dir.join("0.out"), b"ok").unwrap();
    let mock = Arc::new(MockSandbox::default());
    let mut compiled = result("Accepted", 0, Some("compiler out"), None);
    compiled
        .files
        .insert("stderr".to_owned(), "compiler err".to_owned());
    compiled
        .file_ids
        .insert("main?".to_owned(), "compiled-main".to_owned());
    mock.respond(vec![compiled]).await;
    mock.respond(vec![result("Accepted", 0, Some("ok"), None)])
        .await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let mut compiled_task = task("default", JudgeCaseMode::FailFast, 1);
    compiled_task.language_name = "Rust".to_owned();
    let finished = executor.execute(compiled_task, "n\0ode", tx).await;
    assert_eq!(finished.status, JudgeStatus::Accepted);
    assert_eq!(
        finished.compile_output.as_deref(),
        Some("compiler out\ncompiler err")
    );
    assert_eq!(finished.judger_node.as_deref(), Some("node"));
    assert_eq!(finished.time_ms, Some(3));
    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        events.push((
            event.state,
            event.status,
            event.passed_cases,
            event.total_cases,
        ));
    }
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[0].0.clone(), events[0].1),
        (JudgeResultState::Started, JudgeStatus::Compiling)
    );
    assert_eq!(
        (events[1].0.clone(), events[1].1, events[1].2, events[1].3),
        (
            JudgeResultState::Progress,
            JudgeStatus::Judging,
            Some(0),
            Some(1)
        )
    );
    assert_eq!(finished.state, JudgeResultState::Finished);
    let requests = mock.requests().await;
    assert_eq!(requests[0].cmd[0].copy_out, ["stdout?", "stderr?"]);
    assert_eq!(requests[0].cmd[0].copy_out_cached, ["main?"]);
    assert_eq!(requests[0].cmd[0].copy_out_max, Some(64 * 1024 * 1024));
    assert_eq!(requests[0].cmd[0].files.len(), 3);
    assert_eq!(
        serde_json::to_value(&requests[0].cmd[0].files[1]).unwrap(),
        serde_json::json!({"name":"stdout", "max":16384})
    );
    assert_eq!(
        serde_json::to_value(&requests[0].cmd[0].files[2]).unwrap(),
        serde_json::json!({"name":"stderr", "max":16384})
    );
    let compiler_json = serde_json::to_value(&requests[0].cmd[0]).unwrap();
    assert_eq!(compiler_json["files"][0], serde_json::json!({"content":""}));
    assert!(compiler_json["files"][0].get("name").is_none());
    assert_eq!(
        requests[1].cmd[0].copy_in["main"].file_id(),
        Some("compiled-main")
    );
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if mock
                .deleted
                .lock()
                .await
                .iter()
                .any(|id| id == "compiled-main")
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn testcase_binary_inputs_and_large_answers_use_remote_files() {
    let root = std::env::temp_dir().join(format!("rhenium-binary-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_id = ProblemId::new(7).unwrap();
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(problem_id);
    std::fs::create_dir_all(&problem_dir).unwrap();
    std::fs::write(problem_dir.join("0.in"), [0xff, 0x00]).unwrap();
    std::fs::write(
        problem_dir.join("0.out"),
        vec![0x42; testcase::INLINE_LIMIT + 1],
    )
    .unwrap();
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = Arc::new(RemoteFileCache::new(client));
    let storage = rhenium_infra::storage::StoragePaths::with_config(&config.storage).unwrap();
    let loaded = testcase::load(&storage, problem_id, "0.in", "0.out", &cache, true)
        .await
        .unwrap();
    assert!(loaded.input.file_id().is_some());
    assert!(loaded
        .answer_file
        .as_ref()
        .and_then(File::file_id)
        .is_some());
    assert_eq!(
        mock.uploads.lock().await.as_slice(),
        [2, testcase::INLINE_LIMIT + 1]
    );
    let default_mock = Arc::new(MockSandbox::default());
    let default_client: Arc<dyn SandboxClient> = default_mock.clone();
    let default_cache = Arc::new(RemoteFileCache::new(default_client));
    let default_case = testcase::load(&storage, problem_id, "0.in", "0.out", &default_cache, false)
        .await
        .unwrap();
    assert!(default_case.answer_file.is_none());
    assert_eq!(default_mock.uploads.lock().await.as_slice(), [2]);
    default_cache.cleanup().await;
    cache.cleanup().await;
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn payload_sanitization_removes_nul_and_truncates_on_utf8_boundary() {
    let value = format!("a\0{}", "界".repeat(600));
    let sanitized = rhenium_judger::executor::sanitize_payload(&value, 1024);
    assert!(!sanitized.contains('\0'));
    assert!(sanitized.len() <= 1024);
    assert!(sanitized.is_char_boundary(sanitized.len()));
}

#[tokio::test]
async fn metrics_and_internal_compile_routes_enforce_auth_and_hide_tokens() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let config = config(None);
    let executor = JudgeExecutor::new(&config, client.clone(), registry(&config)).unwrap();
    let state = HttpState::new(
        executor,
        client,
        Some("secret-token".to_owned()),
        "node-a".to_owned(),
        8,
    );
    let _router = router(state.clone());
    let metrics = metrics_system(axum::extract::State(state.clone()))
        .await
        .unwrap();
    let body = serde_json::to_string(&metrics).unwrap();
    assert!(body.contains("node-a"));
    assert!(!body.contains("secret-token"));
    let payload = CompileRequest {
        code: "int main() {}".to_owned(),
        language: "C++ 17".to_owned(),
    };
    let unauthorized = compile_spj(
        axum::extract::State(state.clone()),
        axum::http::HeaderMap::new(),
        axum::body::Body::from(
            serde_json::to_vec(
                &serde_json::json!({"code":payload.code,"language":payload.language}),
            )
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(unauthorized.0, axum::http::StatusCode::UNAUTHORIZED);
    let malformed_unauthorized = compile_spj(
        axum::extract::State(state.clone()),
        axum::http::HeaderMap::new(),
        axum::body::Body::from("{ malformed json"),
    )
    .await;
    assert_eq!(
        malformed_unauthorized.0,
        axum::http::StatusCode::UNAUTHORIZED
    );
    let mut wrong_token = axum::http::HeaderMap::new();
    wrong_token.insert("X-Internal-Token", "wrong".parse().unwrap());
    let rejected = compile_spj(
        axum::extract::State(state.clone()),
        wrong_token,
        axum::body::Body::from(
            serde_json::to_vec(
                &serde_json::json!({"code":payload.code,"language":payload.language}),
            )
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(rejected.0, axum::http::StatusCode::UNAUTHORIZED);
    let mut compile = result("Accepted", 0, None, None);
    compile
        .file_ids
        .insert("main".to_owned(), "temporary-checker".to_owned());
    mock.respond(vec![compile]).await;
    let mut authorized = axum::http::HeaderMap::new();
    authorized.insert("X-Internal-Token", "secret-token".parse().unwrap());
    let response = compile_spj(
        axum::extract::State(state.clone()),
        authorized,
        axum::body::Body::from(
            serde_json::to_vec(
                &serde_json::json!({"code":payload.code,"language":payload.language}),
            )
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(response.0, axum::http::StatusCode::OK);
    assert!(mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|id| id == "temporary-checker"));
    mock.respond(vec![result(
        "Nonzero Exit Status",
        1,
        Some("syntax diagnostic"),
        None,
    )])
    .await;
    let compile_error = compile_spj(
        axum::extract::State(state.clone()),
        authorized_headers(),
        axum::body::Body::from(
            serde_json::to_vec(&serde_json::json!({"code":"invalid", "language":"C++ 17"}))
                .unwrap(),
        ),
    )
    .await;
    assert_eq!(compile_error.0, axum::http::StatusCode::OK);
    assert!(!compile_error.1 .0.data.as_ref().unwrap().ok);
    assert_eq!(
        compile_error
            .1
             .0
            .data
            .as_ref()
            .unwrap()
            .compile_output
            .as_deref(),
        Some("syntax diagnostic")
    );
    mock.fail_next("private connection detail").await;
    let service_error = compile_spj(
        axum::extract::State(state.clone()),
        authorized_headers(),
        axum::body::Body::from(
            serde_json::to_vec(&serde_json::json!({"code":"int main() {}", "language":"C++ 17"}))
                .unwrap(),
        ),
    )
    .await;
    assert_eq!(service_error.0, axum::http::StatusCode::SERVICE_UNAVAILABLE);
    assert!(!serde_json::to_string(&service_error.1 .0)
        .unwrap()
        .contains("private connection detail"));
    let non_spj = serde_json::json!({"code":"print(1)", "language":"Python 3"});
    let mut authorized = axum::http::HeaderMap::new();
    authorized.insert("X-Internal-Token", "secret-token".parse().unwrap());
    let rejected_language = compile_spj(
        axum::extract::State(state.clone()),
        authorized,
        axum::body::Body::from(serde_json::to_vec(&non_spj).unwrap()),
    )
    .await;
    assert_eq!(rejected_language.0, axum::http::StatusCode::BAD_REQUEST);
    let no_token_mock = Arc::new(MockSandbox::default());
    let no_token_client: Arc<dyn SandboxClient> = no_token_mock.clone();
    let no_token_executor =
        JudgeExecutor::new(&config, no_token_client.clone(), registry(&config)).unwrap();
    let no_token_state = HttpState::new(
        no_token_executor,
        no_token_client,
        None,
        "node-b".to_owned(),
        8,
    );
    let unavailable = compile_spj(
        axum::extract::State(no_token_state),
        axum::http::HeaderMap::new(),
        axum::body::Body::from(
            serde_json::to_vec(
                &serde_json::json!({"code":payload.code,"language":payload.language}),
            )
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(unavailable.0, axum::http::StatusCode::SERVICE_UNAVAILABLE);
    let empty_token_client: Arc<dyn SandboxClient> = Arc::new(MockSandbox::default());
    let empty_token_state = HttpState::new(
        JudgeExecutor::new(&config, empty_token_client.clone(), registry(&config)).unwrap(),
        empty_token_client,
        Some(String::new()),
        "node-c".to_owned(),
        8,
    );
    let oversized = compile_spj(
        axum::extract::State(empty_token_state),
        axum::http::HeaderMap::new(),
        axum::body::Body::from(vec![b'x'; 128 * 1024 + 1]),
    )
    .await;
    assert_eq!(oversized.0, axum::http::StatusCode::SERVICE_UNAVAILABLE);
    let capped = compile_spj(
        axum::extract::State(state_for_body_test(&config)),
        authorized_headers(),
        axum::body::Body::from(vec![b'x'; 128 * 1024 + 1]),
    )
    .await;
    assert_eq!(capped.0, axum::http::StatusCode::BAD_REQUEST);
}

fn state_for_body_test(config: &JudgerConfig) -> HttpState {
    let client: Arc<dyn SandboxClient> = Arc::new(MockSandbox::default());
    HttpState::new(
        JudgeExecutor::new(config, client.clone(), registry(config)).unwrap(),
        client,
        Some("secret-token".to_owned()),
        "body-test".to_owned(),
        8,
    )
}
fn authorized_headers() -> axum::http::HeaderMap {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("X-Internal-Token", "secret-token".parse().unwrap());
    headers
}
