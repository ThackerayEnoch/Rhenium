use axum::{
    extract::State,
    http::StatusCode,
    routing::{delete, post},
    Router,
};
use rhenium_judger::{
    sandbox::{
        files::RemoteFileCache,
        protocol::{Cmd, RunRequest, RunResult},
        recovery::{run_with_recovery, RecoveryData},
        HttpGoJudgeClient, SandboxClient, SandboxError, SandboxErrorKind, SandboxFuture,
    },
    spj::checker_cache_ttl,
};
use std::{
    collections::HashMap,
    future::{pending, Future},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    task::{Context, Waker},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, Semaphore},
    task::JoinSet,
    time::timeout,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const TEST_TIMEOUT: Duration = Duration::from_secs(2);

#[test]
fn checker_cache_expires_before_go_judge_files() {
    for (file_timeout, ttl) in [(61, 1), (300, 240), (600, 480), (3600, 2880)] {
        assert_eq!(checker_cache_ttl(file_timeout), Duration::from_secs(ttl));
    }
}

async fn http_client(
    app: Router,
    default_timeout: Duration,
) -> Result<(HttpGoJudgeClient, JoinSet<std::io::Result<()>>), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let mut server = JoinSet::new();
    server.spawn(async move { axum::serve(listener, app).await });
    Ok((
        HttpGoJudgeClient::new(format!("http://{addr}"), String::new(), default_timeout, 1)?,
        server,
    ))
}

async fn signal_and_hold(State(entered): State<Arc<Semaphore>>) -> StatusCode {
    entered.add_permits(1);
    pending().await
}

#[tokio::test]
async fn cleanup_can_run_while_all_run_permits_are_in_use() -> TestResult {
    let entered = Arc::new(Semaphore::new(0));
    let app = Router::new()
        .route("/run", post(signal_and_hold))
        .route("/file/{id}", delete(|| async { StatusCode::OK }))
        .with_state(entered.clone());
    let (client, _server) = http_client(app, Duration::from_secs(30)).await?;
    let mut runs = JoinSet::new();
    let run_client = client.clone();
    runs.spawn(async move { run_client.run(&RunRequest::default()).await });
    timeout(TEST_TIMEOUT, entered.acquire()).await??.forget();
    timeout(TEST_TIMEOUT, client.delete_file("temporary")).await??;
    Ok(())
}

#[tokio::test]
async fn cleanup_timeout_covers_permit_queue_and_network() -> TestResult {
    let entered = Arc::new(Semaphore::new(0));
    let app = Router::new()
        .route("/file/{id}", delete(signal_and_hold))
        .with_state(entered.clone());
    let (client, _server) = http_client(app, Duration::from_secs(30)).await?;
    let mut deletes = JoinSet::new();
    for _ in 0..4 {
        let client = client.clone();
        deletes.spawn(async move { client.delete_file("blocked").await });
    }
    timeout(TEST_TIMEOUT, entered.acquire_many(4))
        .await??
        .forget();
    let deadline = Duration::from_millis(5500);
    let queued = timeout(deadline, client.delete_file("queued")).await?;
    assert!(matches!(queued, Err(error) if error.kind == SandboxErrorKind::Transient));
    while let Some(result) = timeout(TEST_TIMEOUT, deletes.join_next()).await? {
        assert!(matches!(result?, Err(error) if error.kind == SandboxErrorKind::Transient));
    }
    Ok(())
}

struct Sandbox {
    uploads: AtomicUsize,
    first_upload: Semaphore,
    first_fails: bool,
    results: Vec<RunResult>,
    deleted: Mutex<Vec<String>>,
}

impl Sandbox {
    fn new(first_fails: bool, results: Vec<RunResult>) -> Self {
        Self {
            uploads: AtomicUsize::new(0),
            first_upload: Semaphore::new(0),
            first_fails,
            results,
            deleted: Mutex::new(Vec::new()),
        }
    }
}

impl SandboxClient for Sandbox {
    fn run<'a>(&'a self, _: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>> {
        Box::pin(async { Ok(self.results.clone()) })
    }

    fn upload_file<'a>(&'a self, _: &'a [u8]) -> SandboxFuture<'a, String> {
        Box::pin(async {
            let attempt = self.uploads.fetch_add(1, Ordering::Relaxed);
            if attempt == 0 {
                let _release = self.first_upload.acquire().await.map_err(|error| {
                    SandboxError::new(SandboxErrorKind::Transient, error.to_string())
                })?;
                if self.first_fails {
                    return Err(SandboxError::new(
                        SandboxErrorKind::Transient,
                        "upload failed",
                    ));
                }
            }
            Ok(format!("uploaded-{attempt}"))
        })
    }

    fn download_file<'a>(&'a self, _: &'a str, _: usize) -> SandboxFuture<'a, Vec<u8>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn delete_file<'a>(&'a self, id: &'a str) -> SandboxFuture<'a, ()> {
        Box::pin(async move {
            self.deleted.lock().await.push(id.to_owned());
            Ok(())
        })
    }

    fn ping_version(&self) -> SandboxFuture<'_, bool> {
        Box::pin(async { Ok(true) })
    }
}

#[tokio::test]
async fn concurrent_large_uploads_share_one_remote_guard() -> TestResult {
    let sandbox = Arc::new(Sandbox::new(false, Vec::new()));
    let cache = RemoteFileCache::new(sandbox.clone());
    let bytes = vec![b'7'; 1536 * 1024];
    let mut uploads: Vec<_> = (0..8)
        .map(|_| Box::pin(cache.get_or_upload(&bytes)))
        .collect();
    for upload in &mut uploads {
        assert!(upload
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending());
    }
    assert_eq!(sandbox.uploads.load(Ordering::Relaxed), 1);
    sandbox.first_upload.add_permits(1);
    let mut guards = Vec::new();
    for upload in uploads {
        guards.push(timeout(TEST_TIMEOUT, upload).await??);
    }
    assert!(guards
        .windows(2)
        .all(|pair| Arc::ptr_eq(&pair[0], &pair[1])));
    assert_eq!(sandbox.uploads.load(Ordering::Relaxed), 1);
    Ok(())
}

#[tokio::test]
async fn upload_failure_and_cancellation_release_waiting_followers() -> TestResult {
    for first_fails in [true, false] {
        let sandbox = Arc::new(Sandbox::new(first_fails, Vec::new()));
        let cache = RemoteFileCache::new(sandbox.clone());
        let mut leader = Box::pin(cache.get_or_upload(b"input"));
        let mut follower = Box::pin(cache.get_or_upload(b"input"));
        let mut context = Context::from_waker(Waker::noop());
        assert!(leader.as_mut().poll(&mut context).is_pending());
        assert!(follower.as_mut().poll(&mut context).is_pending());
        if first_fails {
            sandbox.first_upload.add_permits(1);
            assert!(timeout(TEST_TIMEOUT, leader).await?.is_err());
        } else {
            drop(leader);
        }
        let guard = timeout(TEST_TIMEOUT, follower).await??;
        assert_eq!(guard.id(), Some("uploaded-1"));
        assert_eq!(sandbox.uploads.load(Ordering::Relaxed), 2);
    }
    Ok(())
}

#[tokio::test]
async fn unrecoverable_file_error_deletes_and_strips_outputs_from_the_whole_batch() -> TestResult {
    let mock = Arc::new(Sandbox::new(
        false,
        ["File Error", "Accepted"]
            .into_iter()
            .enumerate()
            .map(|(index, status)| RunResult {
                status: status.to_owned(),
                file_ids: HashMap::from([("stdout".to_owned(), format!("residual-{index}"))]),
                ..Default::default()
            })
            .collect(),
    ));
    let client: Arc<dyn SandboxClient> = mock.clone();
    let cache = RemoteFileCache::new(client.clone());
    let command = Cmd {
        copy_out_cached: vec!["stdout?".to_owned()],
        ..Default::default()
    };
    let request = RunRequest {
        cmd: vec![command; 2],
        ..Default::default()
    };
    let results = run_with_recovery(
        &client,
        &cache,
        &request,
        RecoveryData {
            input_bytes: None,
            answer_bytes: None,
            checker: None,
        },
    )
    .await?;
    assert_eq!(results[0].status, "File Error");
    assert!(results.iter().all(|result| result.file_ids.is_empty()));
    assert_eq!(*mock.deleted.lock().await, ["residual-0", "residual-1"]);
    Ok(())
}
