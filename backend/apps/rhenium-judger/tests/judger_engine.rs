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
        interactive::{run_interactive, InteractiveRequest},
        JudgeExecutor,
    },
    http::{compile_spj, metrics_system, router, CompileRequest, HttpState},
    languages::{with_path, LanguagesRegistry},
    sandbox::{
        files::RemoteFileCache,
        parse_run_results,
        protocol::{Cmd, File, PipeIndex, PipeMap, RunRequest, RunResult},
        run_with_cached_input, HttpGoJudgeClient, SandboxClient, SandboxError, SandboxErrorKind,
        SandboxFuture,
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

async fn read_complete_http_request(
    stream: &mut tokio::net::TcpStream,
) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;

    let mut request = Vec::new();
    let mut buffer = [0; 2048];
    let header_end = loop {
        let count = stream.read(&mut buffer).await?;
        if count == 0 {
            return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
        }
        request.extend_from_slice(&buffer[..count]);
        if let Some(position) = request.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
    };
    let headers = String::from_utf8_lossy(&request[..header_end]);
    let content_length = headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or_default();
    while request.len() < header_end + content_length {
        let count = stream.read(&mut buffer).await?;
        if count == 0 {
            return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
        }
        request.extend_from_slice(&buffer[..count]);
    }
    Ok(request)
}

#[tokio::test]
async fn go_judge_http_transport_limits_auth_and_classifies_errors(
) -> Result<(), Box<dyn std::error::Error>> {
    use tokio::io::AsyncWriteExt;

    fn response(status: &str, body: &[u8], extra_headers: &[(&str, &str)]) -> Vec<u8> {
        let mut response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        )
        .into_bytes();
        for (name, value) in extra_headers {
            response.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
        }
        response.extend_from_slice(b"\r\n");
        response.extend_from_slice(body);
        response
    }

    let missing_body =
        serde_json::to_vec("file does not exist with id \"missing-run-file\": file not found")?;
    let unrelated_404 = response("404 Not Found", b"not a missing-file response", &[]);
    let mut streamed_too_large =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
    streamed_too_large.extend_from_slice(b"3\r\nabc\r\n0\r\n\r\n");
    let mut interrupted_stream =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
    interrupted_stream.extend_from_slice(b"3\r\nabc\r\n");
    let invalid_upload_id = serde_json::to_vec("bad/id")?;
    let responses = vec![
        response("200 OK", &[0xff, 0x00, 0x80], &[]),
        response("200 OK", b"plain bytes", &[]),
        response("404 Not Found", b"", &[]),
        response("404 Not Found", &missing_body, &[]),
        unrelated_404,
        response("200 OK", b"abc", &[]),
        streamed_too_large,
        interrupted_stream,
        response("200 OK", &invalid_upload_id, &[]),
    ];

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let base_url = format!("http://{}", listener.local_addr()?);
    let captured = Arc::new(Mutex::new(Vec::new()));
    let server_capture = Arc::clone(&captured);
    let server = tokio::spawn(async move {
        for raw_response in responses {
            let (mut stream, _) = listener.accept().await?;
            server_capture
                .lock()
                .await
                .push(read_complete_http_request(&mut stream).await?);
            stream.write_all(&raw_response).await?;
        }
        Ok::<(), std::io::Error>(())
    });

    let authenticated = HttpGoJudgeClient::new(
        base_url.clone(),
        "sandbox-test-token".to_owned(),
        Duration::from_secs(2),
        1,
    )?;
    assert_eq!(
        authenticated.download_file("binary-id", 8).await?,
        [0xff, 0x00, 0x80]
    );
    let unauthenticated =
        HttpGoJudgeClient::new(base_url.clone(), String::new(), Duration::from_secs(2), 1)?;
    assert_eq!(
        unauthenticated.download_file("plain-id", 32).await?,
        b"plain bytes"
    );

    for invalid_id in ["", ".", "..", "a/b", "a\\b", "bad\u{7f}id"] {
        for result in [
            authenticated.download_file(invalid_id, 8).await,
            authenticated
                .delete_file(invalid_id)
                .await
                .map(|()| Vec::new()),
        ] {
            assert_eq!(result.unwrap_err().kind, SandboxErrorKind::InvalidInput);
        }
    }

    let missing_download = authenticated
        .download_file("missing-id", 8)
        .await
        .unwrap_err();
    assert_eq!(missing_download.kind, SandboxErrorKind::MissingFile);
    assert_eq!(missing_download.file_id.as_deref(), Some("missing-id"));
    let missing_run = authenticated.run(&RunRequest::default()).await.unwrap_err();
    assert_eq!(missing_run.kind, SandboxErrorKind::MissingFile);
    assert_eq!(missing_run.file_id.as_deref(), Some("missing-run-file"));
    assert_eq!(
        authenticated
            .run(&RunRequest::default())
            .await
            .unwrap_err()
            .kind,
        SandboxErrorKind::ClientRejected
    );

    let content_length_error = authenticated
        .download_file("large-content-length", 2)
        .await
        .unwrap_err();
    assert_eq!(
        content_length_error.kind,
        SandboxErrorKind::ResponseTooLarge
    );
    assert!(!content_length_error.is_transient());
    let streamed_size_error = authenticated
        .download_file("large-stream", 2)
        .await
        .unwrap_err();
    assert_eq!(streamed_size_error.kind, SandboxErrorKind::ResponseTooLarge);
    assert!(!streamed_size_error.is_transient());
    let interrupted_error = authenticated
        .download_file("interrupted-stream", 8)
        .await
        .unwrap_err();
    assert_eq!(interrupted_error.kind, SandboxErrorKind::Transient);
    assert!(interrupted_error.is_transient());
    let upload_error = authenticated.upload_file(b"input").await.unwrap_err();
    assert_eq!(upload_error.kind, SandboxErrorKind::InvalidResponse);

    server.await??;
    let requests = captured.lock().await;
    assert_eq!(requests.len(), 9);
    let request_headers = requests
        .iter()
        .map(|request| String::from_utf8_lossy(request).to_ascii_lowercase())
        .collect::<Vec<_>>();
    assert!(request_headers[0].contains("authorization: bearer sandbox-test-token"));
    assert!(!request_headers[1].contains("authorization:"));
    assert!(request_headers[2].contains("authorization: bearer sandbox-test-token"));
    assert!(request_headers[3].starts_with("post /run "));
    assert!(request_headers[4].starts_with("post /run "));
    assert!(request_headers[8].starts_with("post /file "));
    drop(requests);
    Ok(())
}

#[tokio::test]
async fn go_judge_auth_matrix_covers_run_upload_download_and_delete(
) -> Result<(), Box<dyn std::error::Error>> {
    use tokio::io::AsyncWriteExt;

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let base_url = format!("http://{}", listener.local_addr()?);
    let captured = Arc::new(Mutex::new(Vec::new()));
    let server_capture = Arc::clone(&captured);
    let server = tokio::spawn(async move {
        for operation in 0..8 {
            let (mut stream, _) = listener.accept().await?;
            let request = read_complete_http_request(&mut stream).await?;
            server_capture.lock().await.push(request);
            let body: &[u8] = match operation % 4 {
                0 => b"[]",
                1 => b"\"uploaded-id\"",
                2 => b"data",
                _ => b"",
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(response.as_bytes()).await?;
            stream.write_all(body).await?;
        }
        Ok::<(), std::io::Error>(())
    });

    for token in ["matrix-secret", ""] {
        let client = HttpGoJudgeClient::new(
            base_url.clone(),
            token.to_owned(),
            Duration::from_secs(2),
            1,
        )?;
        client.run(&RunRequest::default()).await?;
        client.upload_file(b"content").await?;
        client.download_file("file-id", 16).await?;
        client.delete_file("file-id").await?;
    }
    server.await??;
    let requests = captured.lock().await;
    assert_eq!(requests.len(), 8);
    for (index, (method, path)) in [
        ("POST", "/run"),
        ("POST", "/file"),
        ("GET", "/file/file-id"),
        ("DELETE", "/file/file-id"),
        ("POST", "/run"),
        ("POST", "/file"),
        ("GET", "/file/file-id"),
        ("DELETE", "/file/file-id"),
    ]
    .into_iter()
    .enumerate()
    {
        let request = String::from_utf8_lossy(&requests[index]).to_ascii_lowercase();
        assert!(request.starts_with(&format!("{} {} ", method.to_ascii_lowercase(), path)));
        assert!(!request.contains("x-auth-token:"));
        let authorization = if index < 4 {
            "authorization: bearer matrix-secret"
        } else {
            "authorization:"
        };
        assert_eq!(request.contains(authorization), index < 4, "{request}");
    }
    Ok(())
}

#[derive(Default)]
struct MockSandbox {
    run_scripts: Mutex<VecDeque<MockRunScript>>,
    upload_failures: Mutex<VecDeque<SandboxError>>,
    requests: Mutex<Vec<RunRequest>>,
    uploads: Mutex<Vec<usize>>,
    deleted: Mutex<Vec<String>>,
    downloads: Mutex<HashMap<String, Vec<u8>>>,
    next_id: AtomicUsize,
    active_runs: AtomicUsize,
    max_active_runs: AtomicUsize,
    run_delay_ms: AtomicUsize,
    run_delays_ms: Mutex<VecDeque<usize>>,
}

struct MockRunScript {
    delay_ms: usize,
    target_file_id: Option<String>,
    target_command_arg: Option<String>,
    action: MockRunAction,
}

enum MockRunAction {
    Results(Vec<RunResult>),
    Failure(SandboxError),
}

impl MockSandbox {
    async fn respond(&self, responses: Vec<RunResult>) {
        let mut downloads = self.downloads.lock().await;
        for response in &responses {
            let bytes = response
                .files
                .get("stdout")
                .map(String::as_bytes)
                .unwrap_or_default()
                .to_vec();
            for id in response.file_ids.values() {
                downloads.insert(id.clone(), bytes.clone());
            }
        }
        drop(downloads);
        self.push_run_script(None, None, MockRunAction::Results(responses))
            .await;
    }
    async fn fail_next(&self, message: &str) {
        self.push_run_script(
            None,
            None,
            MockRunAction::Failure(SandboxError::new(SandboxErrorKind::Transient, message)),
        )
        .await;
    }
    async fn fail_nontransient_next(&self, message: &str) {
        self.push_run_script(
            None,
            None,
            MockRunAction::Failure(SandboxError::new(
                SandboxErrorKind::InvalidResponse,
                message,
            )),
        )
        .await;
    }
    async fn fail_response_too_large_next(&self) {
        self.push_run_script(
            None,
            None,
            MockRunAction::Failure(SandboxError::new(
                SandboxErrorKind::ResponseTooLarge,
                "mock response exceeded limit",
            )),
        )
        .await;
    }
    async fn fail_upload_next(&self) {
        self.upload_failures
            .lock()
            .await
            .push_back(SandboxError::new(
                SandboxErrorKind::InvalidInput,
                "mock upload failed",
            ));
    }
    async fn missing_next(&self, id: &str) {
        self.push_run_script(
            None,
            None,
            MockRunAction::Failure(SandboxError::missing_file(id, "missing remote file")),
        )
        .await;
    }
    async fn targeted_missing_next(&self, id: &str) {
        self.push_run_script(
            Some(id.to_owned()),
            None,
            MockRunAction::Failure(SandboxError::missing_file(id, "missing remote file")),
        )
        .await;
    }
    async fn set_download(&self, id: &str, bytes: &[u8]) {
        self.downloads
            .lock()
            .await
            .insert(id.to_owned(), bytes.to_vec());
    }
    fn set_run_delay(&self, millis: usize) {
        self.run_delay_ms.store(millis, Ordering::Relaxed);
    }
    async fn set_run_delays<const N: usize>(&self, delays: [usize; N]) {
        *self.run_delays_ms.lock().await = delays.into_iter().collect();
    }
    async fn respond_to_command(&self, command_arg: &str, response: Vec<RunResult>) {
        let mut downloads = self.downloads.lock().await;
        for item in &response {
            let bytes = item
                .files
                .get("stdout")
                .map(String::as_bytes)
                .unwrap_or_default()
                .to_vec();
            for id in item.file_ids.values() {
                downloads.insert(id.clone(), bytes.clone());
            }
        }
        drop(downloads);
        self.push_run_script(
            None,
            Some(command_arg.to_owned()),
            MockRunAction::Results(response),
        )
        .await;
    }
    async fn push_run_script(
        &self,
        target_file_id: Option<String>,
        target_command_arg: Option<String>,
        action: MockRunAction,
    ) {
        let delay_ms = self
            .run_delays_ms
            .lock()
            .await
            .pop_front()
            .unwrap_or_else(|| self.run_delay_ms.load(Ordering::Relaxed));
        self.run_scripts.lock().await.push_back(MockRunScript {
            delay_ms,
            target_file_id,
            target_command_arg,
            action,
        });
    }
    async fn requests(&self) -> Vec<RunRequest> {
        self.requests.lock().await.clone()
    }
    fn file_id(&self) -> String {
        format!("remote-{}", self.next_id.fetch_add(1, Ordering::Relaxed))
    }
}

fn request_references_file_id(request: &RunRequest, id: &str) -> bool {
    request.cmd.iter().any(|command| {
        command
            .files
            .iter()
            .flatten()
            .chain(command.copy_in.values())
            .any(|file| file.file_id() == Some(id))
    })
}

fn mock_script_matches(script: &MockRunScript, request: &RunRequest) -> bool {
    script
        .target_file_id
        .as_deref()
        .is_none_or(|id| request_references_file_id(request, id))
        && script.target_command_arg.as_deref().is_none_or(|arg| {
            request.cmd.iter().any(|command| {
                command
                    .args
                    .first()
                    .is_some_and(|candidate| candidate == arg)
            })
        })
}

impl SandboxClient for MockSandbox {
    fn run<'a>(&'a self, request: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>> {
        Box::pin(async move {
            self.requests.lock().await.push(request.clone());
            let active = self.active_runs.fetch_add(1, Ordering::Relaxed) + 1;
            self.max_active_runs.fetch_max(active, Ordering::Relaxed);
            let script = {
                let mut scripts = self.run_scripts.lock().await;
                let targeted = scripts.iter().position(|script| {
                    (script.target_file_id.is_some() || script.target_command_arg.is_some())
                        && mock_script_matches(script, request)
                });
                let applicable = match targeted {
                    Some(index) => Some(index),
                    None => scripts.iter().position(|script| {
                        script.target_file_id.is_none() && script.target_command_arg.is_none()
                    }),
                };
                applicable.and_then(|index| scripts.remove(index))
            }
            .unwrap_or_else(|| MockRunScript {
                delay_ms: self.run_delay_ms.load(Ordering::Relaxed),
                target_file_id: None,
                target_command_arg: None,
                action: MockRunAction::Results(vec![result("Accepted", 0, Some(""), None)]),
            });
            let MockRunScript {
                delay_ms, action, ..
            } = script;
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms as u64)).await;
            }
            let response = match action {
                MockRunAction::Results(responses) => Ok(responses),
                MockRunAction::Failure(error) => Err(error),
            };
            self.active_runs.fetch_sub(1, Ordering::Relaxed);
            response
        })
    }
    fn upload_file<'a>(&'a self, bytes: &'a [u8]) -> SandboxFuture<'a, String> {
        Box::pin(async move {
            if let Some(error) = self.upload_failures.lock().await.pop_front() {
                return Err(error);
            }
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
    fn download_file<'a>(&'a self, id: &'a str, _max_bytes: usize) -> SandboxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            Ok(self
                .downloads
                .lock()
                .await
                .get(id)
                .cloned()
                .unwrap_or_default())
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
fn language_limits_and_path_environment_match_catalog() {
    let config = config(None);
    let languages = LanguagesRegistry::load(&config).unwrap();
    assert_eq!(languages.all().count(), 12);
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
fn language_registry_rejects_invalid_compile_and_run_profiles_with_field_context() {
    let original = include_str!("../../../../config/languages.toml");
    let oversized_output_limit = format!(
        "output_limit_bytes = {}",
        (i64::MAX as usize).saturating_add(1)
    );
    let cases = [
        ("clock_limit_ms = 0", "clock_limit_ms"),
        ("clock_limit_ms = 9999", "clock_limit_ms"),
        ("cpu_limit_ms = 0", "cpu_limit_ms"),
        ("memory_limit_mb = 0", "memory_limit_mb"),
        ("output_limit_bytes = 0", "output_limit_bytes"),
        (oversized_output_limit.as_str(), "output_limit_bytes"),
        ("proc_limit = 0", "run.proc_limit"),
        ("proc_limit = 0", "compile.proc_limit"),
        ("time_multiplier = 11.0", "time_multiplier"),
        ("memory_multiplier = 11.0", "memory_multiplier"),
        ("time_extra_ms = 60001", "time_extra_ms"),
        ("memory_extra_mb = 4097", "memory_extra_mb"),
    ];
    let path = std::env::temp_dir().join(format!(
        "rhenium-languages-{}-{}.toml",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    for (replacement, field) in cases {
        let mut modified = original.to_owned();
        let marker = match field {
            "clock_limit_ms" | "cpu_limit_ms" | "memory_limit_mb" | "output_limit_bytes"
            | "compile.proc_limit" => "[languages.compile]",
            _ => "[languages.run]",
        };
        let start = modified.find(marker).expect("profile table exists");
        let end = modified[start..]
            .find("\n[")
            .map(|offset| start + offset)
            .unwrap_or(modified.len());
        let section = modified[start..end].to_owned();
        let key = replacement.split(" = ").next().unwrap_or_default();
        let line = section
            .lines()
            .find(|line| line.trim_start().starts_with(key))
            .expect("profile field exists")
            .to_owned();
        modified.replace_range(start..end, &section.replacen(&line, replacement, 1));
        std::fs::write(&path, &modified).unwrap();
        let custom = JudgerConfig::from_lookup(|key| {
            (key == "RHENIUM_LANGUAGES_CONFIG").then(|| path.to_string_lossy().into_owned())
        })
        .unwrap();
        let error = LanguagesRegistry::load(&custom).unwrap_err().to_string();
        assert!(error.contains("C++ 17"), "{error}");
        assert!(error.contains(field), "{error}");
    }
    let mismatched = original.replacen("exe_name = \"main\"", "exe_name = \"\"", 1);
    std::fs::write(&path, &mismatched).unwrap();
    let custom = JudgerConfig::from_lookup(|key| {
        (key == "RHENIUM_LANGUAGES_CONFIG").then(|| path.to_string_lossy().into_owned())
    })
    .unwrap();
    let error = LanguagesRegistry::load(&custom).unwrap_err().to_string();
    assert!(error.contains("exe_name"), "{error}");
    let missing_executable = original.replacen(
        "src_name = \"main.py\"",
        "src_name = \"main.py\"\nexe_name = \"main\"",
        1,
    );
    std::fs::write(&path, &missing_executable).unwrap();
    let custom = JudgerConfig::from_lookup(|key| {
        (key == "RHENIUM_LANGUAGES_CONFIG").then(|| path.to_string_lossy().into_owned())
    })
    .unwrap();
    let error = LanguagesRegistry::load(&custom).unwrap_err().to_string();
    assert!(error.contains("exe_name"), "{error}");
    let _ = std::fs::remove_file(path);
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

#[test]
fn file_error_deserializes_when_message_is_omitted() {
    let parsed: rhenium_judger::sandbox::protocol::FileError =
        serde_json::from_str(r#"{"name":"ans","type":"MissingFile"}"#).unwrap();
    assert_eq!(parsed.name, "ans");
    assert_eq!(parsed.kind, "MissingFile");
    assert!(parsed.message.is_empty());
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
async fn invalidating_stale_checker_preserves_newer_cached_artifact() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client);
    let languages = registry(&config(None));
    for id in ["checker-old", "checker-new"] {
        let mut compiled = result("Accepted", 0, None, None);
        compiled.file_ids.insert("main".to_owned(), id.to_owned());
        mock.respond(vec![compiled]).await;
    }
    let problem_id = ProblemId::new(7).unwrap();
    let stale = checkers
        .compile(problem_id, 9, "spj", "same source", "C++ 17", &languages)
        .await
        .unwrap();
    checkers.invalidate(&stale).await;
    let replacement = checkers
        .compile(problem_id, 9, "spj", "same source", "C++ 17", &languages)
        .await
        .unwrap();
    assert_eq!(replacement.file_id(), "checker-new");

    checkers.invalidate(&stale).await;
    let cached = checkers
        .compile(problem_id, 9, "spj", "same source", "C++ 17", &languages)
        .await
        .unwrap();
    assert_eq!(cached.file_id(), "checker-new");
    assert_eq!(mock.requests().await.len(), 2);
    checkers.cleanup().await;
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
        mock.respond(vec![result(
            "Accepted",
            0,
            Some(stdout),
            Some("default-output"),
        )])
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
        assert!(request.cmd[0].copy_out.is_empty());
        assert_eq!(request.cmd[0].copy_out_cached, ["stdout?"]);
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
        let mut input = File::inline("stdin", "x");
        let mut input_guard = None;
        let mut answer = File::inline("ans", "x");
        let mut answer_guard = None;
        let outcome = rhenium_judger::executor::spj::run_spj_with_recovery(
            &client,
            &cache,
            rhenium_judger::executor::spj::SpjRecovery {
                checker_cache: &checkers,
                languages: &registry(&config(None)),
                problem_id: ProblemId::new(7).unwrap(),
                judge_version: 1,
                mode: "spj",
                checker_code: "source",
                checker_language: "C++ 17",
                checker: &checker,
            },
            rhenium_judger::executor::spj::SpjCase {
                user: Cmd::default(),
                input: &mut input,
                input_guard: &mut input_guard,
                input_bytes: b"x",
                answer: &mut answer,
                answer_guard: &mut answer_guard,
                answer_bytes: b"x",
            },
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
        InteractiveRequest {
            user: Cmd::default(),
            interactor: Cmd::default(),
            input: File::inline("stdin", "i"),
            input_bytes: b"i",
            answer: File::inline("ans", "a"),
            answer_bytes: Some(b"a"),
        },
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
        InteractiveRequest {
            user: Cmd::default(),
            interactor: Cmd::default(),
            input: File::inline("in", "i"),
            input_bytes: b"i",
            answer: File::inline("ans", "a"),
            answer_bytes: Some(b"a"),
        },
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
        InteractiveRequest {
            user: Cmd::default(),
            interactor: Cmd::default(),
            input: File::inline("in", "i"),
            input_bytes: b"i",
            answer: File::inline("ans", "a"),
            answer_bytes: Some(b"a"),
        },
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
async fn interactive_missing_answer_bytes_do_not_fabricate_an_empty_reupload() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    mock.missing_next("unknown-answer").await;
    let error = run_interactive(
        &client,
        &cache,
        InteractiveRequest {
            user: Cmd::default(),
            interactor: Cmd::default(),
            input: File::inline("in", "input"),
            input_bytes: b"input",
            answer: File::remote("unknown-answer"),
            answer_bytes: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind, SandboxErrorKind::MissingFile);
    assert!(mock.uploads.lock().await.is_empty());
}

#[tokio::test]
async fn interactive_present_empty_and_nonempty_answers_restore_the_original_bytes() {
    for answer_bytes in [b"".as_slice(), b"answer".as_slice()] {
        let mock = Arc::new(MockSandbox::default());
        let client: Arc<dyn SandboxClient> = mock.clone();
        let cache = RemoteFileCache::new(client.clone());
        mock.targeted_missing_next("expired-answer").await;
        mock.respond(vec![
            result("Accepted", 0, None, None),
            result("Accepted", 0, None, None),
        ])
        .await;
        let outcome = run_interactive(
            &client,
            &cache,
            InteractiveRequest {
                user: Cmd::default(),
                interactor: Cmd::default(),
                input: File::inline("in", "input"),
                input_bytes: b"input",
                answer: File::remote("expired-answer"),
                answer_bytes: Some(answer_bytes),
            },
        )
        .await
        .unwrap();
        assert_eq!(outcome.status, JudgeStatus::Accepted);
        assert_eq!(mock.uploads.lock().await.as_slice(), [answer_bytes.len()]);
        let requests = mock.requests().await;
        assert_eq!(
            requests[1].cmd[1].copy_in["ans"].file_id(),
            Some("remote-0")
        );
    }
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
async fn interpreted_execution_starts_judging_and_fail_fast_short_circuits(
) -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!("rhenium-judger-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)?
        .problem_testcase_dir(ProblemId::new(7).ok_or("missing problem ID")?);
    std::fs::create_dir_all(&problem_dir)?;
    for index in 0..2 {
        std::fs::write(problem_dir.join(format!("{index}.in")), b"")?;
        std::fs::write(problem_dir.join(format!("{index}.out")), b"ok")?;
    }
    std::fs::write(
        problem_dir.join("0.out"),
        vec![b'x'; testcase::INLINE_LIMIT + 1],
    )?;
    let mock = Arc::new(MockSandbox::default());
    mock.respond(vec![result("Accepted", 0, Some("wrong"), Some("run-1"))])
        .await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let executor = JudgeExecutor::new(&config, client, registry(&config))?;
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let finished = executor
        .execute(task("default", JudgeCaseMode::FailFast, 2), "node", tx)
        .await;
    assert_eq!(finished.status, JudgeStatus::WrongAnswer);
    assert_eq!(finished.cases.len(), 1);
    assert_eq!(finished.completed_cases, Some(1));
    assert_eq!(finished.passed_cases, Some(0));
    assert_eq!(finished.total_cases, Some(2));
    assert_eq!(finished.state, JudgeResultState::Finished);
    assert_eq!(mock.requests().await.len(), 1);
    assert!(mock.uploads.lock().await.is_empty());
    let started = rx.recv().await.ok_or("missing judging start")?;
    assert_eq!(started.status, JudgeStatus::Judging);
    assert_eq!(started.state, JudgeResultState::Started);
    assert_eq!(started.completed_cases, Some(0));
    let all_mock = Arc::new(MockSandbox::default());
    all_mock.set_run_delay(510);
    all_mock
        .respond(vec![result("Accepted", 0, Some("bad"), Some("run-2"))])
        .await;
    all_mock
        .respond(vec![result("Accepted", 0, Some("o  k"), Some("run-3"))])
        .await;
    let all_client: Arc<dyn SandboxClient> = all_mock.clone();
    let all_executor = JudgeExecutor::new(&config, all_client, registry(&config))?;
    std::fs::write(problem_dir.join("0.out"), b"ok")?;
    std::fs::write(problem_dir.join("1.out"), b"o k")?;
    let (tx, mut all_events) = tokio::sync::mpsc::channel(8);
    let all_result = all_executor
        .execute(task("default", JudgeCaseMode::AllCases, 2), "node", tx)
        .await;
    assert_eq!(all_result.status, JudgeStatus::WrongAnswer);
    assert_eq!(all_result.cases.len(), 2);
    assert_eq!(all_result.completed_cases, Some(2));
    let mut progress_counts = Vec::new();
    while let Some(event) = all_events.recv().await {
        if event.state == JudgeResultState::Progress {
            assert_eq!(event.completed_cases, Some(event.cases.len() as i32));
            progress_counts.push(event.completed_cases);
        }
    }
    assert_eq!(progress_counts.first(), Some(&Some(1)));
    assert_eq!(all_mock.requests().await.len(), 2);
    let compile_mock = Arc::new(MockSandbox::default());
    let mut compile_result = result("Accepted", 1, Some("compiler failed"), None);
    compile_result
        .file_ids
        .insert("main".to_owned(), "never-used".to_owned());
    compile_mock.respond(vec![compile_result]).await;
    let compile_client: Arc<dyn SandboxClient> = compile_mock;
    let compile_executor = JudgeExecutor::new(&config, compile_client, registry(&config))?;
    let mut compiled_task = task("default", JudgeCaseMode::FailFast, 1);
    compiled_task.language_name = "Rust".to_owned();
    let compile_result = compile_executor
        .execute(compiled_task, "node", tokio::sync::mpsc::channel(8).0)
        .await;
    assert_eq!(compile_result.status, JudgeStatus::CompileError);
    std::fs::remove_dir_all(root)?;
    Ok(())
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
    mock.respond(vec![result("Accepted", 0, Some("ok"), Some("run-4"))])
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
            event.completed_cases,
            event.passed_cases,
            event.total_cases,
        ));
    }
    assert_eq!(events.len(), 2);
    assert_eq!(
        (events[0].0.clone(), events[0].1, events[0].2),
        (JudgeResultState::Started, JudgeStatus::Compiling, Some(0))
    );
    assert_eq!(
        (
            events[1].0.clone(),
            events[1].1,
            events[1].2,
            events[1].3,
            events[1].4
        ),
        (
            JudgeResultState::Progress,
            JudgeStatus::Judging,
            Some(0),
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

#[test]
fn run_timeout_includes_default_and_command_clock_margin() {
    use rhenium_judger::sandbox::run_request_timeout;

    let baseline = RunRequest::default();
    assert_eq!(
        run_request_timeout(Duration::from_secs(180), &baseline),
        Duration::from_secs(180)
    );
    for clock in [60_u64, 120] {
        let short_clock = RunRequest {
            cmd: vec![Cmd {
                clock_limit: Some(clock * 1_000_000_000),
                ..Cmd::default()
            }],
            ..RunRequest::default()
        };
        assert_eq!(
            run_request_timeout(Duration::from_secs(180), &short_clock),
            Duration::from_secs(180)
        );
    }
    let python = RunRequest {
        cmd: vec![Cmd {
            clock_limit: Some(180_000_000_000),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    assert_eq!(
        run_request_timeout(Duration::from_secs(180), &python),
        Duration::from_secs(210)
    );
    let spj = RunRequest {
        cmd: vec![Cmd {
            clock_limit: Some(360_000_000_000),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    assert_eq!(
        run_request_timeout(Duration::from_secs(180), &spj),
        Duration::from_secs(390)
    );
    let multiple_commands = RunRequest {
        cmd: vec![
            Cmd {
                clock_limit: Some(180_000_000_000),
                ..Cmd::default()
            },
            Cmd {
                clock_limit: Some(360_000_000_000),
                ..Cmd::default()
            },
        ],
        ..RunRequest::default()
    };
    assert_eq!(
        run_request_timeout(Duration::from_secs(180), &multiple_commands),
        Duration::from_secs(390)
    );
    assert!(HttpGoJudgeClient::new(
        "http://localhost".to_owned(),
        String::new(),
        Duration::ZERO,
        1
    )
    .is_err());
}

#[tokio::test]
async fn remote_file_cache_defers_delete_for_held_guard_and_cleans_synchronously() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let held = cache
        .get_or_upload(&vec![b'x'; 1024 * 1024 + 1])
        .await
        .unwrap();
    let id = held.id().unwrap().to_owned();
    cache.invalidate(&id).await;
    assert!(!mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|deleted| deleted == &id));
    drop(held);
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if mock
                .deleted
                .lock()
                .await
                .iter()
                .any(|deleted| deleted == &id)
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();

    let lru_cache = RemoteFileCache::new(client.clone());
    let held_lru = lru_cache
        .get_or_upload(&vec![255_u8; testcase::INLINE_LIMIT + 1])
        .await
        .unwrap();
    let lru_id = held_lru.id().unwrap().to_owned();
    for index in 0..256_u16 {
        let guard = lru_cache.get_or_upload(&index.to_le_bytes()).await.unwrap();
        drop(guard);
    }
    assert!(!mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|deleted| deleted == &lru_id));
    drop(held_lru);
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if mock
                .deleted
                .lock()
                .await
                .iter()
                .any(|deleted| deleted == &lru_id)
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();

    let held_during_cleanup = cache
        .get_or_upload(&vec![b'y'; 1024 * 1024 + 1])
        .await
        .unwrap();
    let cleanup_id = held_during_cleanup.id().unwrap().to_owned();
    cache.cleanup().await;
    assert!(mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|deleted| deleted == &cleanup_id));
}

#[tokio::test]
async fn accepted_default_run_without_stdout_file_id_fails_closed() {
    let mock = Arc::new(MockSandbox::default());
    mock.respond(vec![result("Accepted", 0, Some(""), None)])
        .await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let error = run_default(
        &client,
        &cache,
        Cmd::default(),
        File::inline("stdin", ""),
        b"",
        b"",
        true,
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind, SandboxErrorKind::InvalidResponse);
    assert_eq!(mock.requests().await[0].cmd[0].copy_out_cached, ["stdout?"]);
}

#[tokio::test]
async fn accepted_default_run_rejects_empty_and_traversal_stdout_ids_before_download() {
    for invalid_id in ["", "../bad"] {
        let mock = Arc::new(MockSandbox::default());
        let mut accepted = result("Accepted", 0, Some(""), None);
        accepted
            .file_ids
            .insert("stdout?".to_owned(), invalid_id.to_owned());
        mock.respond(vec![accepted]).await;
        let client: Arc<dyn SandboxClient> = mock.clone();
        let cache = RemoteFileCache::new(client.clone());
        let error = run_default(
            &client,
            &cache,
            Cmd::default(),
            File::inline("stdin", ""),
            b"",
            b"",
            true,
        )
        .await
        .unwrap_err();
        assert_eq!(error.kind, SandboxErrorKind::InvalidResponse);
        assert!(mock.deleted.lock().await.is_empty());
    }
}

#[tokio::test]
async fn nonaccepted_default_verdict_survives_invalid_stdout_id_without_cleanup_request() {
    let mock = Arc::new(MockSandbox::default());
    let mut timed_out = result("Time Limit Exceeded", 1, None, None);
    timed_out
        .file_ids
        .insert("stdout?".to_owned(), "../bad".to_owned());
    mock.respond(vec![timed_out]).await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let outcome = run_default(
        &client,
        &cache,
        Cmd::default(),
        File::inline("stdin", ""),
        b"",
        b"",
        true,
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::TimeLimitExceeded);
    assert!(mock.deleted.lock().await.is_empty());
}

#[tokio::test]
async fn answer_file_missing_id_recovers_once_and_rewrites_request() {
    let mock = Arc::new(MockSandbox::default());
    mock.missing_next("old-answer").await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [("ans".to_owned(), File::remote("old-answer"))].into(),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let answer_bytes = vec![b'a'; testcase::INLINE_LIMIT + 1];
    let results = rhenium_judger::sandbox::recovery::run_with_recovery(
        &client,
        &cache,
        &request,
        rhenium_judger::sandbox::recovery::RecoveryData {
            input_bytes: None,
            answer_bytes: Some(&answer_bytes),
            checker: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(results[0].status, "Accepted");
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].cmd[0].copy_in["ans"].file_id(),
        Some("old-answer")
    );
    assert_ne!(
        requests[1].cmd[0].copy_in["ans"].file_id(),
        Some("old-answer")
    );
}

#[tokio::test]
async fn spj_recovery_reuses_refreshed_input_when_answer_also_expires() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client.clone());
    let mut compilation = result("Accepted", 0, None, None);
    compilation
        .file_ids
        .insert("main".to_owned(), "checker-0".to_owned());
    mock.respond(vec![compilation]).await;
    let languages = registry(&config(None));
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "spj",
            "code",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();

    mock.targeted_missing_next("input-old").await;
    mock.targeted_missing_next("answer-old").await;
    mock.respond(vec![result("Accepted", 0, None, Some("user-out"))])
        .await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let cache = RemoteFileCache::new(client.clone());
    let mut input = File::remote("input-old");
    let mut input_guard = None;
    let mut answer = File::remote("answer-old");
    let mut answer_guard = None;
    let outcome = rhenium_judger::executor::spj::run_spj_with_recovery(
        &client,
        &cache,
        rhenium_judger::executor::spj::SpjRecovery {
            checker_cache: &checkers,
            languages: &languages,
            problem_id: ProblemId::new(7).unwrap(),
            judge_version: 1,
            mode: "spj",
            checker_code: "code",
            checker_language: "C++ 17",
            checker: &checker,
        },
        rhenium_judger::executor::spj::SpjCase {
            user: Cmd::default(),
            input: &mut input,
            input_guard: &mut input_guard,
            input_bytes: b"input",
            answer: &mut answer,
            answer_guard: &mut answer_guard,
            answer_bytes: b"answer",
        },
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::Accepted);
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[3].cmd[0].copy_in["in"].file_id(), Some("remote-0"));
    assert_eq!(
        requests[3].cmd[0].copy_in["ans"].file_id(),
        Some("answer-old")
    );
    assert_eq!(requests[4].cmd[0].copy_in["in"].file_id(), Some("remote-0"));
    assert_eq!(
        requests[4].cmd[0].copy_in["ans"].file_id(),
        Some("remote-1")
    );
    let refreshed_input_id = input_guard.as_ref().and_then(|guard| guard.id()).unwrap();
    assert_eq!(input.file_id(), Some(refreshed_input_id));
    assert!(answer_guard.is_some());
    for index in 0..=u8::MAX {
        let guard = cache
            .get_or_upload(&[index, index.wrapping_add(1)])
            .await
            .unwrap();
        drop(guard);
    }
    assert!(!mock
        .deleted
        .lock()
        .await
        .contains(&refreshed_input_id.to_owned()));
}

#[tokio::test]
async fn spj_phase1_without_recovery_keeps_input_and_answer_guards_during_lru_pressure() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let large_input = vec![b'i'; testcase::INLINE_LIMIT + 1];
    let large_answer = vec![b'a'; testcase::INLINE_LIMIT + 2];
    let input_guard = cache.get_or_upload(&large_input).await.unwrap();
    let answer_guard = cache.get_or_upload(&large_answer).await.unwrap();
    let input_id = input_guard.id().unwrap().to_owned();
    let answer_id = answer_guard.id().unwrap().to_owned();
    let mut compilation = result("Accepted", 0, None, None);
    compilation
        .file_ids
        .insert("main".to_owned(), "checker-keep".to_owned());
    mock.respond(vec![compilation]).await;
    let checkers = CheckerCache::new(client.clone());
    let languages = registry(&config(None));
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            5,
            "spj",
            "source",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    mock.respond(vec![result("Accepted", 0, None, Some("user-out"))])
        .await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let mut input = File::remote(input_id.clone());
    let mut answer = File::remote(answer_id.clone());
    let mut input_guard_slot = Some(input_guard);
    let mut answer_guard_slot = Some(answer_guard);
    let outcome = rhenium_judger::executor::spj::run_spj_with_recovery(
        &client,
        &cache,
        rhenium_judger::executor::spj::SpjRecovery {
            checker_cache: &checkers,
            languages: &languages,
            problem_id: ProblemId::new(7).unwrap(),
            judge_version: 5,
            mode: "spj",
            checker_code: "source",
            checker_language: "C++ 17",
            checker: &checker,
        },
        rhenium_judger::executor::spj::SpjCase {
            user: Cmd::default(),
            input: &mut input,
            input_guard: &mut input_guard_slot,
            input_bytes: &large_input,
            answer: &mut answer,
            answer_guard: &mut answer_guard_slot,
            answer_bytes: &large_answer,
        },
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::Accepted);
    assert_eq!(input.file_id(), Some(input_id.as_str()));
    assert_eq!(answer.file_id(), Some(answer_id.as_str()));
    assert_eq!(
        input_guard_slot.as_ref().and_then(|guard| guard.id()),
        Some(input_id.as_str())
    );
    assert_eq!(
        answer_guard_slot.as_ref().and_then(|guard| guard.id()),
        Some(answer_id.as_str())
    );
    for index in 0..=u8::MAX {
        let guard = cache
            .get_or_upload(&[index, index.wrapping_add(7)])
            .await
            .unwrap();
        drop(guard);
    }
    let deleted = mock.deleted.lock().await.clone();
    assert!(!deleted.contains(&input_id));
    assert!(!deleted.contains(&answer_id));
}

#[tokio::test]
async fn spj_phase1_shared_input_answer_id_updates_both_checker_files_and_guards() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let shared_bytes = vec![b's'; testcase::INLINE_LIMIT + 1];
    let original_guard = cache.get_or_upload(&shared_bytes).await.unwrap();
    let original_id = original_guard.id().unwrap().to_owned();
    drop(original_guard);
    let mut compilation = result("Accepted", 0, None, None);
    compilation
        .file_ids
        .insert("main".to_owned(), "checker-shared".to_owned());
    mock.respond(vec![compilation]).await;
    let checkers = CheckerCache::new(client.clone());
    let languages = registry(&config(None));
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            2,
            "spj",
            "source",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    mock.targeted_missing_next(&original_id).await;
    mock.respond(vec![result("Accepted", 0, None, Some("user-shared"))])
        .await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let mut input = File::remote(original_id.clone());
    let mut answer = File::remote(original_id.clone());
    let mut input_guard_slot = None;
    let mut answer_guard_slot = None;
    let outcome = rhenium_judger::executor::spj::run_spj_with_recovery(
        &client,
        &cache,
        rhenium_judger::executor::spj::SpjRecovery {
            checker_cache: &checkers,
            languages: &languages,
            problem_id: ProblemId::new(7).unwrap(),
            judge_version: 2,
            mode: "spj",
            checker_code: "source",
            checker_language: "C++ 17",
            checker: &checker,
        },
        rhenium_judger::executor::spj::SpjCase {
            user: Cmd::default(),
            input: &mut input,
            input_guard: &mut input_guard_slot,
            input_bytes: &shared_bytes,
            answer: &mut answer,
            answer_guard: &mut answer_guard_slot,
            answer_bytes: &shared_bytes,
        },
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::Accepted);
    assert_eq!(input.file_id(), answer.file_id());
    assert_eq!(
        input_guard_slot.as_ref().and_then(|guard| guard.id()),
        answer_guard_slot.as_ref().and_then(|guard| guard.id())
    );
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[3].cmd[0].copy_in["in"].file_id(),
        requests[3].cmd[0].copy_in["ans"].file_id()
    );
    assert_ne!(
        requests[3].cmd[0].copy_in["in"].file_id(),
        Some(original_id.as_str())
    );
}

#[tokio::test]
async fn spj_answer_only_recovery_preserves_unchanged_input_guard() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let input_bytes = vec![b'i'; testcase::INLINE_LIMIT + 1];
    let answer_bytes = vec![b'a'; testcase::INLINE_LIMIT + 2];
    let input_guard = cache.get_or_upload(&input_bytes).await.unwrap();
    let answer_guard = cache.get_or_upload(&answer_bytes).await.unwrap();
    let input_id = input_guard.id().unwrap().to_owned();
    let answer_id = answer_guard.id().unwrap().to_owned();
    let mut compilation = result("Accepted", 0, None, None);
    compilation
        .file_ids
        .insert("main".to_owned(), "checker-answer-only".to_owned());
    mock.respond(vec![compilation]).await;
    let checkers = CheckerCache::new(client.clone());
    let languages = registry(&config(None));
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            6,
            "spj",
            "source",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    mock.respond(vec![result("Accepted", 0, None, Some("user-answer-only"))])
        .await;
    let mut file_error = result("File Error", 1, None, None);
    file_error
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "ans".to_owned(),
            kind: "MissingFile".to_owned(),
            message: String::new(),
        });
    mock.respond(vec![file_error]).await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let mut input = File::remote(input_id.clone());
    let mut answer = File::remote(answer_id);
    let mut input_guard_slot = Some(input_guard);
    let mut answer_guard_slot = Some(answer_guard);
    let outcome = rhenium_judger::executor::spj::run_spj_with_recovery(
        &client,
        &cache,
        rhenium_judger::executor::spj::SpjRecovery {
            checker_cache: &checkers,
            languages: &languages,
            problem_id: ProblemId::new(7).unwrap(),
            judge_version: 6,
            mode: "spj",
            checker_code: "source",
            checker_language: "C++ 17",
            checker: &checker,
        },
        rhenium_judger::executor::spj::SpjCase {
            user: Cmd::default(),
            input: &mut input,
            input_guard: &mut input_guard_slot,
            input_bytes: &input_bytes,
            answer: &mut answer,
            answer_guard: &mut answer_guard_slot,
            answer_bytes: &answer_bytes,
        },
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::Accepted);
    assert_eq!(input.file_id(), Some(input_id.as_str()));
    assert_eq!(
        input_guard_slot.as_ref().and_then(|guard| guard.id()),
        Some(input_id.as_str())
    );
    assert!(answer_guard_slot
        .as_ref()
        .and_then(|guard| guard.id())
        .is_some());
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[2].cmd[0].copy_in["in"].file_id(),
        Some(input_id.as_str())
    );
    assert_eq!(
        requests[3].cmd[0].copy_in["in"].file_id(),
        Some(input_id.as_str())
    );
    assert_ne!(
        requests[3].cmd[0].copy_in["ans"].file_id(),
        requests[2].cmd[0].copy_in["ans"].file_id()
    );
}

#[tokio::test]
async fn checker_recovery_is_reused_by_the_next_spj_and_interactive_case() {
    let root =
        std::env::temp_dir().join(format!("rhenium-checker-refresh-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    for index in 0..2 {
        std::fs::write(problem_dir.join(format!("{index}.in")), b"").unwrap();
        std::fs::write(problem_dir.join(format!("{index}.out")), b"").unwrap();
    }

    for mode in ["spj", "interactive"] {
        let mock = Arc::new(MockSandbox::default());
        let mut initial_compile = result("Accepted", 0, None, None);
        initial_compile
            .file_ids
            .insert("main".to_owned(), "checker-stale".to_owned());
        mock.respond_to_command("/usr/bin/g++", vec![initial_compile])
            .await;
        mock.targeted_missing_next("checker-stale").await;
        let mut refreshed_compile = result("Accepted", 0, None, None);
        refreshed_compile
            .file_ids
            .insert("main".to_owned(), "checker-fresh".to_owned());

        if mode == "spj" {
            mock.respond(vec![result("Accepted", 0, Some(""), Some("user-one"))])
                .await;
            mock.respond(vec![refreshed_compile]).await;
            mock.respond(vec![result("Accepted", 0, None, None)]).await;
            mock.respond(vec![result("Accepted", 0, Some(""), Some("user-two"))])
                .await;
            mock.respond(vec![result("Accepted", 0, None, None)]).await;
        } else {
            mock.respond(vec![refreshed_compile]).await;
            mock.respond(vec![
                result("Accepted", 0, None, None),
                result("Accepted", 0, None, None),
            ])
            .await;
            mock.respond(vec![
                result("Accepted", 0, None, None),
                result("Accepted", 0, None, None),
            ])
            .await;
        }

        let client: Arc<dyn SandboxClient> = mock.clone();
        let mut judge_task = task(mode, JudgeCaseMode::FailFast, 2);
        judge_task.spj_code = Some("checker source".to_owned());
        judge_task.spj_language = Some("C++ 17".to_owned());
        let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
        let outcome = executor
            .execute_with_outcome(
                Arc::new(judge_task),
                "node",
                tokio::sync::mpsc::channel(8).0,
            )
            .await;
        assert_eq!(
            outcome.result.status,
            JudgeStatus::Accepted,
            "mode {mode}: {:?}, requests {:?}",
            outcome.result.error_message,
            mock.requests()
                .await
                .iter()
                .map(|request| request
                    .cmd
                    .iter()
                    .map(|cmd| (
                        cmd.args.first().cloned(),
                        cmd.copy_in
                            .iter()
                            .map(|(name, file)| (name.clone(), file.file_id().map(str::to_owned)))
                            .collect::<Vec<_>>()
                    ))
                    .collect::<Vec<_>>())
                .collect::<Vec<_>>()
        );
        let requests = mock.requests().await;
        if mode == "spj" {
            assert_eq!(requests.len(), 7);
            assert_eq!(
                requests[6].cmd[0].copy_in["checker"].file_id(),
                Some("checker-fresh")
            );
        } else {
            assert_eq!(requests.len(), 5);
            assert_eq!(
                requests[4].cmd[1].copy_in["interactor"].file_id(),
                Some("checker-fresh")
            );
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn concurrent_stale_checker_holders_singleflight_refresh_for_spj_and_interactive() {
    let root = std::env::temp_dir().join(format!("rhenium-checker-race-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    for index in 0..2 {
        std::fs::write(problem_dir.join(format!("{index}.in")), b"").unwrap();
        std::fs::write(problem_dir.join(format!("{index}.out")), b"").unwrap();
    }

    for (mode, checker_id, fresh_id) in [
        ("spj", "checker-stale-race", "checker-fresh-race"),
        (
            "interactive",
            "interactor-stale-race",
            "interactor-fresh-race",
        ),
    ] {
        let mock = Arc::new(MockSandbox::default());
        let mut initial_compile = result("Accepted", 0, None, None);
        initial_compile
            .file_ids
            .insert("main".to_owned(), checker_id.to_owned());
        mock.respond_to_command("/usr/bin/g++", vec![initial_compile])
            .await;
        mock.set_run_delays([40, 0, 0, 0, 0, 0]).await;
        mock.targeted_missing_next(checker_id).await;
        mock.targeted_missing_next(checker_id).await;
        if mode == "spj" {
            mock.respond_to_command(
                "/usr/bin/python3",
                vec![result("Accepted", 0, Some(""), Some("user-a"))],
            )
            .await;
            mock.respond_to_command(
                "/usr/bin/python3",
                vec![result("Accepted", 0, Some(""), Some("user-b"))],
            )
            .await;
        } else {
            for _ in 0..2 {
                mock.respond_to_command(
                    "./interactor",
                    vec![
                        result("Accepted", 0, None, None),
                        result("Accepted", 0, None, None),
                    ],
                )
                .await;
            }
        }
        let mut refreshed_compile = result("Accepted", 0, None, None);
        refreshed_compile
            .file_ids
            .insert("main".to_owned(), fresh_id.to_owned());
        mock.respond_to_command("/usr/bin/g++", vec![refreshed_compile])
            .await;
        for _ in 0..2 {
            if mode == "spj" {
                mock.respond_to_command("./checker", vec![result("Accepted", 0, None, None)])
                    .await;
            } else {
                mock.respond_to_command(
                    "./interactor",
                    vec![
                        result("Accepted", 0, None, None),
                        result("Accepted", 0, None, None),
                    ],
                )
                .await;
            }
        }

        let client: Arc<dyn SandboxClient> = mock.clone();
        let mut judge_task = task(mode, JudgeCaseMode::AllCases, 2);
        judge_task.spj_code = Some("shared checker source".to_owned());
        judge_task.spj_language = Some("C++ 17".to_owned());
        let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
        let outcome = executor
            .execute_with_outcome(
                Arc::new(judge_task),
                "node",
                tokio::sync::mpsc::channel(8).0,
            )
            .await;
        assert_eq!(
            outcome.result.status,
            JudgeStatus::Accepted,
            "mode {mode}: error={:?}, requests={}",
            outcome.result.error_message,
            mock.requests().await.len()
        );
        assert!(!outcome.retryable, "mode {mode}");
        let requests = mock.requests().await;
        let compile_requests = requests
            .iter()
            .filter(|request| {
                request.cmd.len() == 1
                    && request.cmd[0]
                        .args
                        .first()
                        .is_some_and(|arg| arg.ends_with("g++"))
            })
            .count();
        assert_eq!(compile_requests, 2, "mode {mode}");
        if mode == "spj" {
            let checker_runs = requests
                .iter()
                .filter(|request| {
                    request
                        .cmd
                        .first()
                        .is_some_and(|cmd| cmd.args.first().is_some_and(|arg| arg == "./checker"))
                })
                .collect::<Vec<_>>();
            assert_eq!(checker_runs.len(), 4);
            assert!(checker_runs
                .iter()
                .any(|request| request.cmd[0].copy_in["checker"].file_id() == Some(fresh_id)));
        } else {
            let interactor_runs = requests
                .iter()
                .filter(|request| {
                    request
                        .cmd
                        .get(1)
                        .and_then(|cmd| cmd.args.first())
                        .is_some_and(|arg| arg == "./interactor")
                })
                .collect::<Vec<_>>();
            assert_eq!(interactor_runs.len(), 4);
            assert!(interactor_runs
                .iter()
                .any(|request| request.cmd[1].copy_in["interactor"].file_id() == Some(fresh_id)));
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn repeated_missing_file_and_file_error_retry_only_once() {
    use rhenium_judger::sandbox::recovery::{run_with_recovery, RecoveryData};

    for trigger in ["missing-id", "file-error"] {
        let mock = Arc::new(MockSandbox::default());
        if trigger == "missing-id" {
            mock.missing_next("old-answer").await;
            mock.missing_next("old-answer").await;
        } else {
            for _ in 0..2 {
                let mut file_error = result("File Error", 1, None, None);
                file_error
                    .file_error
                    .push(rhenium_judger::sandbox::protocol::FileError {
                        name: "ans".to_owned(),
                        kind: "MissingFile".to_owned(),
                        message: String::new(),
                    });
                mock.respond(vec![file_error]).await;
            }
        }
        let client: Arc<dyn SandboxClient> = mock.clone();
        let cache = RemoteFileCache::new(client.clone());
        let request = RunRequest {
            cmd: vec![Cmd {
                copy_in: [("ans".to_owned(), File::remote("old-answer"))].into(),
                ..Cmd::default()
            }],
            ..RunRequest::default()
        };
        let result = run_with_recovery(
            &client,
            &cache,
            &request,
            RecoveryData {
                input_bytes: None,
                answer_bytes: Some(b"answer"),
                checker: None,
            },
        )
        .await;
        assert_eq!(mock.requests().await.len(), 2, "trigger {trigger}");
        if trigger == "missing-id" {
            assert_eq!(result.unwrap_err().kind, SandboxErrorKind::MissingFile);
        } else {
            assert_eq!(result.unwrap()[0].status, "File Error");
        }
    }
}

#[tokio::test]
async fn recovery_deletes_cached_outputs_from_both_attempts_and_preserves_inputs() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let mut first = result("File Error", 1, Some("first"), Some("first-output"));
    first
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "in".to_owned(),
            kind: "file does not exist".to_owned(),
            message: "expired".to_owned(),
        });
    mock.respond(vec![first]).await;
    mock.respond(vec![result(
        "Accepted",
        0,
        Some("second"),
        Some("second-output"),
    )])
    .await;
    let request = RunRequest {
        cmd: vec![Cmd {
            files: vec![
                Some(File::remote("live-input")),
                Some(File::collector("stdout", 1024)),
            ],
            copy_out_cached: vec!["stdout?".to_owned()],
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    run_default(
        &client,
        &cache,
        request.cmd[0].clone(),
        File::remote("live-input"),
        b"input",
        b"second",
        true,
    )
    .await
    .unwrap();
    let deleted = mock.deleted.lock().await.clone();
    assert!(deleted.contains(&"first-output".to_owned()));
    assert!(deleted.contains(&"second-output".to_owned()));
    assert!(!deleted.contains(&"live-input".to_owned()));
}

#[tokio::test]
async fn recovery_upload_failure_still_cleans_first_output_and_preserves_dependencies() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let mut first = result("File Error", 1, Some("temporary"), Some("first-output"));
    first
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "in".to_owned(),
            kind: "MissingFile".to_owned(),
            message: String::new(),
        });
    mock.respond(vec![first]).await;
    mock.fail_upload_next().await;
    let error = run_default(
        &client,
        &cache,
        Cmd::default(),
        File::remote("live-input"),
        b"input",
        b"",
        true,
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind, SandboxErrorKind::InvalidInput);
    let deleted = mock.deleted.lock().await.clone();
    assert!(deleted.contains(&"first-output".to_owned()));
    assert!(!deleted.contains(&"live-input".to_owned()));
}

#[tokio::test]
async fn recovery_without_a_selected_dependency_cleans_output_before_returning() {
    use rhenium_judger::sandbox::recovery::{run_with_recovery_owned, RecoveryData};

    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(Arc::clone(&client));
    mock.respond(vec![result("File Error", 1, None, Some("caller-output"))])
        .await;
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_out_cached: vec!["stdout?".to_owned()],
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let recovered = run_with_recovery_owned(
        &client,
        &cache,
        &request,
        RecoveryData {
            input_bytes: None,
            answer_bytes: None,
            checker: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(recovered.results[0].status, "File Error");
    assert!(recovered.results[0].file_ids.is_empty());
    assert_eq!(mock.deleted.lock().await.as_slice(), ["caller-output"]);
}

#[tokio::test]
async fn checker_compile_rejects_invalid_executable_file_id_without_caching() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(Arc::clone(&client));
    let languages = registry(&config(None));
    let mut invalid = result("Accepted", 0, None, None);
    invalid
        .file_ids
        .insert("main".to_owned(), "../outside".to_owned());
    mock.respond(vec![invalid]).await;
    let failure = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            11,
            "spj",
            "checker source",
            "C++ 17",
            &languages,
        )
        .await
        .err()
        .unwrap();
    assert!(
        matches!(failure, rhenium_judger::spj::CompileFailure::Sandbox(error) if error.kind == SandboxErrorKind::InvalidResponse)
    );

    let mut valid = result("Accepted", 0, None, None);
    valid
        .file_ids
        .insert("main".to_owned(), "checker-valid".to_owned());
    mock.respond(vec![valid]).await;
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            11,
            "spj",
            "checker source",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    assert_eq!(checker.file_id(), "checker-valid");
    assert_eq!(mock.requests().await.len(), 2);
}

#[tokio::test]
async fn checker_recompile_failure_cleans_attempt_output_without_deleting_dependencies() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client.clone());
    let languages = registry(&config(None));
    let mut compiled = result("Accepted", 0, None, None);
    compiled
        .file_ids
        .insert("main".to_owned(), "checker-stale".to_owned());
    mock.respond(vec![compiled]).await;
    let stale = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            3,
            "spj",
            "source",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();

    let mut missing = result("File Error", 1, None, Some("attempt-output"));
    missing
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "checker".to_owned(),
            kind: "MissingFile".to_owned(),
            message: String::new(),
        });
    mock.respond(vec![missing]).await;
    mock.respond(vec![result("Internal Error", 1, None, None)])
        .await;
    let client_for_run = Arc::clone(&client);
    let cache = RemoteFileCache::new(Arc::clone(&client));
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [
                ("in".to_owned(), File::remote("input-protected")),
                ("ans".to_owned(), File::remote("answer-protected")),
                ("checker".to_owned(), File::remote(stale.file_id())),
            ]
            .into(),
            copy_out_cached: vec!["stdout?".to_owned()],
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let outcome = rhenium_judger::sandbox::recovery::run_with_recovery_owned(
        &client_for_run,
        &cache,
        &request,
        rhenium_judger::sandbox::recovery::RecoveryData {
            input_bytes: None,
            answer_bytes: None,
            checker: Some(rhenium_judger::sandbox::recovery::CheckerRecovery {
                cache: &checkers,
                checker: &stale,
                problem_id: ProblemId::new(7).unwrap(),
                judge_version: 3,
                mode: "spj",
                code: "source",
                language: "C++ 17",
                languages: &languages,
            }),
        },
    )
    .await;
    assert_eq!(
        outcome.err().unwrap().kind,
        SandboxErrorKind::InvalidResponse
    );
    let deleted = mock.deleted.lock().await.clone();
    assert_eq!(deleted, ["attempt-output"]);
}

#[tokio::test]
async fn failed_checker_retry_cleans_first_attempt_output_and_protects_dependencies() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(Arc::clone(&client));
    let languages = registry(&config(None));
    let mut compiled = result("Accepted", 0, None, None);
    compiled
        .file_ids
        .insert("main".to_owned(), "checker-stale".to_owned());
    mock.respond(vec![compiled]).await;
    let stale = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            4,
            "spj",
            "source",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    let mut missing = result("File Error", 1, None, Some("attempt-output"));
    missing
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "checker".to_owned(),
            kind: "MissingFile".to_owned(),
            message: String::new(),
        });
    mock.respond(vec![missing]).await;
    let mut refreshed = result("Accepted", 0, None, None);
    refreshed
        .file_ids
        .insert("main".to_owned(), "checker-fresh".to_owned());
    mock.respond(vec![refreshed]).await;
    mock.fail_next("retry transport interruption").await;
    let cache = RemoteFileCache::new(Arc::clone(&client));
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [
                ("in".to_owned(), File::remote("input-protected")),
                ("ans".to_owned(), File::remote("answer-protected")),
                ("checker".to_owned(), File::remote(stale.file_id())),
            ]
            .into(),
            copy_out_cached: vec!["stdout?".to_owned()],
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let outcome = rhenium_judger::sandbox::recovery::run_with_recovery_owned(
        &client,
        &cache,
        &request,
        rhenium_judger::sandbox::recovery::RecoveryData {
            input_bytes: None,
            answer_bytes: None,
            checker: Some(rhenium_judger::sandbox::recovery::CheckerRecovery {
                cache: &checkers,
                checker: &stale,
                problem_id: ProblemId::new(7).unwrap(),
                judge_version: 4,
                mode: "spj",
                code: "source",
                language: "C++ 17",
                languages: &languages,
            }),
        },
    )
    .await;
    assert_eq!(outcome.err().unwrap().kind, SandboxErrorKind::Transient);
    let deleted = mock.deleted.lock().await.clone();
    assert!(deleted.contains(&"attempt-output".to_owned()));
    assert!(!deleted.contains(&"input-protected".to_owned()));
    assert!(!deleted.contains(&"answer-protected".to_owned()));
    assert!(!deleted.contains(&"checker-stale".to_owned()));
    assert!(!deleted.contains(&"checker-fresh".to_owned()));
}

#[tokio::test]
async fn recovered_remote_guard_survives_cache_lru_pressure_until_case_release() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    mock.targeted_missing_next("stale-input").await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let request = RunRequest {
        cmd: vec![Cmd {
            files: vec![Some(File::remote("stale-input"))],
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let recovered = rhenium_judger::sandbox::recovery::run_with_recovery_owned(
        &client,
        &cache,
        &request,
        rhenium_judger::sandbox::recovery::RecoveryData {
            input_bytes: Some(b"input"),
            answer_bytes: None,
            checker: None,
        },
    )
    .await
    .unwrap();
    let recovered_id = recovered.request.cmd[0].files[0]
        .as_ref()
        .and_then(File::file_id)
        .unwrap()
        .to_owned();
    for index in 0..=u8::MAX {
        let guard = cache
            .get_or_upload(&[index, index.wrapping_add(1)])
            .await
            .unwrap();
        drop(guard);
    }
    assert!(!mock.deleted.lock().await.contains(&recovered_id));
    drop(recovered);
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            if mock.deleted.lock().await.contains(&recovered_id) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn failed_dependency_recovery_does_not_retry_run() {
    use rhenium_judger::sandbox::recovery::{run_with_recovery, RecoveryData};

    let mock = Arc::new(MockSandbox::default());
    mock.missing_next("old-answer").await;
    mock.fail_upload_next().await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [("ans".to_owned(), File::remote("old-answer"))].into(),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let result = run_with_recovery(
        &client,
        &cache,
        &request,
        RecoveryData {
            input_bytes: None,
            answer_bytes: Some(b"answer"),
            checker: None,
        },
    )
    .await;
    assert!(result.is_err());
    assert_eq!(mock.requests().await.len(), 1);
}

#[tokio::test]
async fn file_error_names_preserve_shared_input_answer_aliases() {
    use rhenium_judger::sandbox::recovery::{run_with_recovery, RecoveryData};

    let mock = Arc::new(MockSandbox::default());
    let mut failure = result("File Error", 1, None, None);
    failure
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "ans".to_owned(),
            kind: "MissingFile".to_owned(),
            message: "expired".to_owned(),
        });
    mock.respond(vec![failure]).await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [
                ("in".to_owned(), File::remote("shared-id")),
                ("ans".to_owned(), File::remote("shared-id")),
            ]
            .into(),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let result = run_with_recovery(
        &client,
        &cache,
        &request,
        RecoveryData {
            input_bytes: Some(b"same bytes"),
            answer_bytes: Some(b"same bytes"),
            checker: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(result[0].status, "Accepted");
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].cmd[0].copy_in["in"].file_id(),
        requests[1].cmd[0].copy_in["ans"].file_id()
    );
    assert_ne!(
        requests[1].cmd[0].copy_in["ans"].file_id(),
        Some("shared-id")
    );
    assert_eq!(mock.uploads.lock().await.as_slice(), ["same bytes".len()]);
}

#[tokio::test]
async fn checker_file_error_recompiles_and_retries_once() {
    use rhenium_judger::sandbox::recovery::{run_with_recovery, CheckerRecovery, RecoveryData};

    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client.clone());
    let languages = registry(&config(None));
    let mut stale_compile = result("Accepted", 0, None, None);
    stale_compile
        .file_ids
        .insert("main".to_owned(), "checker-stale".to_owned());
    mock.respond(vec![stale_compile]).await;
    let stale = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "spj",
            "checker",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();

    let mut file_error = result("File Error", 1, None, None);
    file_error
        .file_error
        .push(rhenium_judger::sandbox::protocol::FileError {
            name: "checker".to_owned(),
            kind: "MissingFile".to_owned(),
            message: "expired".to_owned(),
        });
    mock.respond(vec![file_error]).await;
    let mut refreshed_compile = result("Accepted", 0, None, None);
    refreshed_compile
        .file_ids
        .insert("main".to_owned(), "checker-fresh".to_owned());
    mock.respond(vec![refreshed_compile]).await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [("checker".to_owned(), File::remote(stale.file_id()))].into(),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let cache = RemoteFileCache::new(client.clone());
    let results = run_with_recovery(
        &client,
        &cache,
        &request,
        RecoveryData {
            input_bytes: None,
            answer_bytes: None,
            checker: Some(CheckerRecovery {
                cache: &checkers,
                checker: &stale,
                problem_id: ProblemId::new(7).unwrap(),
                judge_version: 1,
                mode: "spj",
                code: "checker",
                language: "C++ 17",
                languages: &languages,
            }),
        },
    )
    .await
    .unwrap();
    assert_eq!(results[0].status, "Accepted");
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[3].cmd[0].copy_in["checker"].file_id(),
        Some("checker-fresh")
    );
}

#[tokio::test]
async fn interactor_missing_id_recompiles_and_retries_once() {
    use rhenium_judger::sandbox::recovery::{run_with_recovery, CheckerRecovery, RecoveryData};

    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client.clone());
    let languages = registry(&config(None));
    let mut stale_compile = result("Accepted", 0, None, None);
    stale_compile
        .file_ids
        .insert("main".to_owned(), "interactor-stale".to_owned());
    mock.respond(vec![stale_compile]).await;
    let stale = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "interactive",
            "interactor",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();

    mock.missing_next("interactor-stale").await;
    let mut refreshed_compile = result("Accepted", 0, None, None);
    refreshed_compile
        .file_ids
        .insert("main".to_owned(), "interactor-fresh".to_owned());
    mock.respond(vec![refreshed_compile]).await;
    mock.respond(vec![result("Accepted", 0, None, None)]).await;
    let request = RunRequest {
        cmd: vec![Cmd {
            copy_in: [("interactor".to_owned(), File::remote(stale.file_id()))].into(),
            ..Cmd::default()
        }],
        ..RunRequest::default()
    };
    let cache = RemoteFileCache::new(client.clone());
    let results = run_with_recovery(
        &client,
        &cache,
        &request,
        RecoveryData {
            input_bytes: None,
            answer_bytes: None,
            checker: Some(CheckerRecovery {
                cache: &checkers,
                checker: &stale,
                problem_id: ProblemId::new(7).unwrap(),
                judge_version: 1,
                mode: "interactive",
                code: "interactor",
                language: "C++ 17",
                languages: &languages,
            }),
        },
    )
    .await
    .unwrap();
    assert_eq!(results[0].status, "Accepted");
    let requests = mock.requests().await;
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[3].cmd[0].copy_in["interactor"].file_id(),
        Some("interactor-fresh")
    );
}

#[tokio::test]
async fn all_cases_sliding_window_bounds_concurrency_and_sorts_results() {
    let root = std::env::temp_dir().join(format!("rhenium-window-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    for index in 0..8 {
        std::fs::write(problem_dir.join(format!("{index}.in")), b"").unwrap();
        std::fs::write(problem_dir.join(format!("{index}.out")), b"").unwrap();
    }
    let mock = Arc::new(MockSandbox::default());
    mock.set_run_delay(20);
    for status in [
        "Nonzero Exit Status",
        "Time Limit Exceeded",
        "Internal Error",
        "Memory Limit Exceeded",
        "Nonzero Exit Status",
        "Time Limit Exceeded",
        "Memory Limit Exceeded",
        "Nonzero Exit Status",
    ] {
        mock.respond(vec![result(status, 1, None, None)]).await;
    }
    let client: Arc<dyn SandboxClient> = mock.clone();
    let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
    let mut judge_task = task("default", JudgeCaseMode::AllCases, 8);
    judge_task.cases.reverse();
    for (seq, case) in judge_task.cases.iter_mut().enumerate() {
        case.seq = seq as i32;
    }
    let finished = executor
        .execute(judge_task, "node", tokio::sync::mpsc::channel(8).0)
        .await;
    assert_eq!(finished.status, JudgeStatus::SystemError);
    assert_eq!(
        finished
            .cases
            .iter()
            .map(|case| case.seq)
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    let active = mock.max_active_runs.load(Ordering::Relaxed);
    assert!(active >= 2, "observed only {active} overlapping runs");
    assert!(
        active <= 4,
        "observed {active} runs above the concurrency cap"
    );
    assert_eq!(mock.requests().await.len(), 8);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn execute_outcome_uses_typed_retryability() {
    let root = std::env::temp_dir().join(format!("rhenium-retry-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    std::fs::write(problem_dir.join("0.in"), b"").unwrap();
    std::fs::write(problem_dir.join("0.out"), b"").unwrap();

    let transient = Arc::new(MockSandbox::default());
    transient.fail_next("response body interrupted").await;
    let client: Arc<dyn SandboxClient> = transient;
    let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
    let transient_outcome = executor
        .execute_with_outcome(
            Arc::new(task("default", JudgeCaseMode::FailFast, 1)),
            "node",
            tokio::sync::mpsc::channel(8).0,
        )
        .await;
    assert_eq!(transient_outcome.result.status, JudgeStatus::SystemError);
    assert!(transient_outcome.retryable);

    let rejected = Arc::new(MockSandbox::default());
    rejected.fail_nontransient_next("invalid response").await;
    let client: Arc<dyn SandboxClient> = rejected;
    let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
    let rejected_outcome = executor
        .execute_with_outcome(
            Arc::new(task("default", JudgeCaseMode::FailFast, 1)),
            "node",
            tokio::sync::mpsc::channel(8).0,
        )
        .await;
    assert_eq!(rejected_outcome.result.status, JudgeStatus::SystemError);
    assert!(!rejected_outcome.retryable);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn all_cases_fault_precedence_is_deterministic_across_mixed_results() {
    let root = std::env::temp_dir().join(format!("rhenium-fault-{}", uuid::Uuid::new_v4()));
    let config = config(Some(root.to_string_lossy().into_owned()));
    let problem_dir = rhenium_infra::storage::StoragePaths::with_config(&config.storage)
        .unwrap()
        .problem_testcase_dir(ProblemId::new(7).unwrap());
    std::fs::create_dir_all(&problem_dir).unwrap();
    for index in 0..2 {
        std::fs::write(problem_dir.join(format!("{index}.in")), b"").unwrap();
        std::fs::write(problem_dir.join(format!("{index}.out")), b"").unwrap();
    }

    let scenarios = [
        ("ac-wa", JudgeStatus::WrongAnswer, false, [0, 0], "ac-wa"),
        ("ac-wa", JudgeStatus::WrongAnswer, false, [35, 0], "ac-wa"),
        ("ac-wa", JudgeStatus::WrongAnswer, false, [0, 35], "ac-wa"),
        (
            "transient-ac",
            JudgeStatus::SystemError,
            true,
            [0, 0],
            "transient-ac",
        ),
        (
            "transient-ac",
            JudgeStatus::SystemError,
            true,
            [35, 0],
            "transient-ac",
        ),
        (
            "transient-ac",
            JudgeStatus::SystemError,
            true,
            [0, 35],
            "transient-ac",
        ),
        (
            "transient-wa",
            JudgeStatus::SystemError,
            true,
            [35, 0],
            "transient-wa",
        ),
        (
            "transient-wa",
            JudgeStatus::SystemError,
            true,
            [0, 35],
            "transient-wa",
        ),
        (
            "transient-transient",
            JudgeStatus::SystemError,
            true,
            [0, 0],
            "transient-transient",
        ),
        (
            "transient-transient",
            JudgeStatus::SystemError,
            true,
            [35, 0],
            "transient-transient",
        ),
        (
            "transient-transient",
            JudgeStatus::SystemError,
            true,
            [0, 35],
            "transient-transient",
        ),
        (
            "transient-internal",
            JudgeStatus::SystemError,
            false,
            [35, 0],
            "transient-internal",
        ),
        (
            "transient-internal",
            JudgeStatus::SystemError,
            false,
            [0, 35],
            "transient-internal",
        ),
        (
            "transient-invalid",
            JudgeStatus::SystemError,
            false,
            [35, 0],
            "transient-invalid",
        ),
        (
            "transient-invalid",
            JudgeStatus::SystemError,
            false,
            [0, 35],
            "transient-invalid",
        ),
        (
            "transient-file",
            JudgeStatus::SystemError,
            false,
            [35, 0],
            "transient-file",
        ),
        (
            "transient-file",
            JudgeStatus::SystemError,
            false,
            [0, 35],
            "transient-file",
        ),
        (
            "transient-large",
            JudgeStatus::SystemError,
            false,
            [35, 0],
            "transient-large",
        ),
        (
            "transient-large",
            JudgeStatus::SystemError,
            false,
            [0, 35],
            "transient-large",
        ),
        (
            "transient-invalid",
            JudgeStatus::SystemError,
            false,
            [0, 0],
            "transient-invalid",
        ),
        (
            "transient-file",
            JudgeStatus::SystemError,
            false,
            [0, 0],
            "transient-file",
        ),
        (
            "transient-large",
            JudgeStatus::SystemError,
            false,
            [0, 0],
            "transient-large",
        ),
        (
            "nontransient-se",
            JudgeStatus::SystemError,
            false,
            [0, 0],
            "nontransient-se",
        ),
        (
            "nontransient-se",
            JudgeStatus::SystemError,
            false,
            [35, 0],
            "nontransient-se",
        ),
        (
            "nontransient-se",
            JudgeStatus::SystemError,
            false,
            [0, 35],
            "nontransient-se",
        ),
    ];
    let mut outcomes = HashMap::new();
    for (scenario, expected_status, expected_retryable, delays, key) in scenarios {
        let mock = Arc::new(MockSandbox::default());
        mock.set_run_delays(delays).await;
        match scenario {
            "ac-wa" => {
                mock.respond(vec![result("Accepted", 0, Some(""), Some("case-ac"))])
                    .await;
                mock.respond(vec![result("Accepted", 0, Some("wrong"), Some("case-wa"))])
                    .await;
            }
            "transient-ac" => {
                mock.fail_next("temporary transport failure").await;
                mock.respond(vec![result("Accepted", 0, Some(""), Some("case-ac"))])
                    .await;
            }
            "transient-wa" => {
                mock.fail_next("temporary transport failure").await;
                mock.respond(vec![result("Accepted", 0, Some("wrong"), Some("case-wa"))])
                    .await;
            }
            "transient-transient" => {
                mock.fail_next("temporary transport failure").await;
                mock.fail_next("temporary transport failure").await;
            }
            "transient-internal" => {
                mock.fail_next("temporary transport failure").await;
                mock.respond(vec![result("Internal Error", 1, None, None)])
                    .await;
            }
            "transient-invalid" => {
                mock.fail_next("temporary transport failure").await;
                mock.fail_nontransient_next("invalid sandbox response")
                    .await;
            }
            "transient-file" => {
                mock.fail_next("temporary transport failure").await;
                mock.respond(vec![result("File Error", 1, None, None)])
                    .await;
            }
            "transient-large" => {
                mock.fail_next("temporary transport failure").await;
                mock.fail_response_too_large_next().await;
            }
            "nontransient-se" => {
                mock.fail_nontransient_next("rejected sandbox response")
                    .await;
                mock.respond(vec![result("Accepted", 0, Some(""), Some("unused"))])
                    .await;
            }
            _ => unreachable!(),
        }
        let client: Arc<dyn SandboxClient> = mock;
        let executor = JudgeExecutor::new(&config, client, registry(&config)).unwrap();
        let outcome = executor
            .execute_with_outcome(
                Arc::new(task("default", JudgeCaseMode::AllCases, 2)),
                "node",
                tokio::sync::mpsc::channel(8).0,
            )
            .await;
        assert_eq!(
            outcome.result.status, expected_status,
            "scenario {scenario}"
        );
        assert_eq!(outcome.retryable, expected_retryable, "scenario {scenario}");
        let observed = (outcome.result.status, outcome.retryable);
        if let Some(previous) = outcomes.insert(key, observed) {
            assert_eq!(observed, previous, "completion order changed {scenario}");
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn default_runner_compares_raw_bytes_and_cleans_ole_stdout() {
    let mock = Arc::new(MockSandbox::default());
    mock.respond(vec![result("Accepted", 0, None, Some("binary-out"))])
        .await;
    mock.set_download("binary-out", &[0xff, 0x00, 0x80]).await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let outcome = run_default(
        &client,
        &cache,
        Cmd::default(),
        File::inline("stdin", ""),
        b"",
        &[0xff, 0x00, 0x80],
        true,
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::Accepted);
    assert!(mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|id| id == "binary-out"));

    mock.respond(vec![result(
        "Output Limit Exceeded",
        1,
        None,
        Some("ole-out"),
    )])
    .await;
    let ole = run_default(
        &client,
        &cache,
        Cmd::default(),
        File::inline("stdin", ""),
        b"",
        b"",
        true,
    )
    .await
    .unwrap();
    assert_eq!(ole.status, JudgeStatus::RuntimeError);
    assert!(mock.deleted.lock().await.iter().any(|id| id == "ole-out"));
}

#[tokio::test]
async fn valid_empty_default_output_is_distinct_from_missing_stdout_id() {
    let mock = Arc::new(MockSandbox::default());
    mock.respond(vec![result("Accepted", 0, None, Some("empty-output"))])
        .await;
    mock.set_download("empty-output", b"").await;
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let outcome = run_default(
        &client,
        &cache,
        Cmd::default(),
        File::inline("stdin", ""),
        b"",
        b"",
        true,
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, JudgeStatus::Accepted);
    assert!(mock
        .deleted
        .lock()
        .await
        .iter()
        .any(|id| id == "empty-output"));
}

#[tokio::test]
async fn accepted_spj_run_without_valid_stdout_id_skips_checker() {
    let mock = Arc::new(MockSandbox::default());
    let client: Arc<dyn SandboxClient> = mock.clone();
    let checkers = CheckerCache::new(client.clone());
    let mut compilation = result("Accepted", 0, None, None);
    compilation
        .file_ids
        .insert("main".to_owned(), "spj-checker".to_owned());
    mock.respond(vec![compilation]).await;
    let languages = registry(&config(None));
    let checker = checkers
        .compile(
            ProblemId::new(7).unwrap(),
            1,
            "spj",
            "code",
            "C++ 17",
            &languages,
        )
        .await
        .unwrap();
    let cache = RemoteFileCache::new(client.clone());
    for invalid_id in [None, Some(""), Some("../bad")] {
        let mut accepted = result("Accepted", 0, Some(""), None);
        if let Some(invalid_id) = invalid_id {
            accepted
                .file_ids
                .insert("stdout?".to_owned(), invalid_id.to_owned());
        }
        mock.respond(vec![accepted]).await;
        let mut input = File::inline("stdin", "");
        let mut input_guard = None;
        let mut answer = File::inline("ans", "");
        let mut answer_guard = None;
        let outcome = rhenium_judger::executor::spj::run_spj_with_recovery(
            &client,
            &cache,
            rhenium_judger::executor::spj::SpjRecovery {
                checker_cache: &checkers,
                languages: &languages,
                problem_id: ProblemId::new(7).unwrap(),
                judge_version: 1,
                mode: "spj",
                checker_code: "code",
                checker_language: "C++ 17",
                checker: &checker,
            },
            rhenium_judger::executor::spj::SpjCase {
                user: Cmd::default(),
                input: &mut input,
                input_guard: &mut input_guard,
                input_bytes: b"",
                answer: &mut answer,
                answer_guard: &mut answer_guard,
                answer_bytes: b"",
            },
        )
        .await;
        assert_eq!(outcome.unwrap_err().kind, SandboxErrorKind::InvalidResponse);
    }
    assert_eq!(mock.requests().await.len(), 4);
}
