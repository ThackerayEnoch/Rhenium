pub mod files;
pub mod protocol;
pub mod recovery;

use crate::sandbox::protocol::{RunRequest, RunResult};
use std::{error::Error, fmt, future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub const RUN_RESPONSE_LIMIT: usize = 4 * 1024 * 1024;
pub const STDOUT_LIMIT: usize = 64 * 1024 * 1024;

pub type SandboxResult<T> = Result<T, SandboxError>;
pub type SandboxFuture<'a, T> = Pin<Box<dyn Future<Output = SandboxResult<T>> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxErrorKind {
    Transient,
    MissingFile,
    ResponseTooLarge,
    InvalidResponse,
    ClientRejected,
    InvalidInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxError {
    pub kind: SandboxErrorKind,
    pub file_id: Option<String>,
    pub message: String,
}

impl SandboxError {
    pub fn new(kind: SandboxErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            file_id: None,
            message: message.into(),
        }
    }

    pub fn missing_file(id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: SandboxErrorKind::MissingFile,
            file_id: Some(id.into()),
            message: message.into(),
        }
    }

    pub fn is_transient(&self) -> bool {
        self.kind == SandboxErrorKind::Transient
    }
}

impl fmt::Display for SandboxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for SandboxError {}

pub trait SandboxClient: Send + Sync {
    fn run<'a>(&'a self, request: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>>;
    fn upload_file<'a>(&'a self, bytes: &'a [u8]) -> SandboxFuture<'a, String>;
    fn download_file<'a>(&'a self, id: &'a str, max_bytes: usize) -> SandboxFuture<'a, Vec<u8>>;
    fn delete_file<'a>(&'a self, id: &'a str) -> SandboxFuture<'a, ()>;
    fn ping_version<'a>(&'a self) -> SandboxFuture<'a, bool>;
}

pub fn parse_run_results(body: &[u8]) -> SandboxResult<Vec<RunResult>> {
    serde_json::from_slice(body)
        .map_err(|error| SandboxError::new(SandboxErrorKind::InvalidResponse, error.to_string()))
}

pub async fn run_with_cached_input(
    client: &Arc<dyn SandboxClient>,
    cache: &files::RemoteFileCache,
    request: &RunRequest,
    input_bytes: &[u8],
) -> SandboxResult<Vec<RunResult>> {
    recovery::run_with_recovery(
        client,
        cache,
        request,
        recovery::RecoveryData {
            input_bytes: Some(input_bytes),
            answer_bytes: None,
            checker: None,
        },
    )
    .await
}

#[derive(Clone)]
pub struct HttpGoJudgeClient {
    client: reqwest::Client,
    base_url: String,
    token: String,
    default_timeout: Duration,
    permits: Arc<Semaphore>,
    delete_permits: Arc<Semaphore>,
}

impl HttpGoJudgeClient {
    pub fn new(
        base_url: String,
        token: String,
        default_timeout: Duration,
        max_concurrency: usize,
    ) -> SandboxResult<Self> {
        if default_timeout < Duration::from_secs(1) {
            return Err(SandboxError::new(
                SandboxErrorKind::InvalidInput,
                "go-judge timeout must be at least one second",
            ));
        }
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(1))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|error| {
                SandboxError::new(SandboxErrorKind::InvalidInput, error.to_string())
            })?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
            token,
            default_timeout,
            permits: Arc::new(Semaphore::new(max_concurrency)),
            delete_permits: Arc::new(Semaphore::new(max_concurrency.max(4))),
        })
    }

    fn request(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.token.is_empty() {
            request
        } else {
            request.bearer_auth(&self.token)
        }
    }

    async fn permit(&self) -> SandboxResult<tokio::sync::OwnedSemaphorePermit> {
        self.permits.clone().acquire_owned().await.map_err(|_| {
            SandboxError::new(
                SandboxErrorKind::InvalidInput,
                "go-judge concurrency limit is closed",
            )
        })
    }
}

pub fn run_request_timeout(default_timeout: Duration, payload: &RunRequest) -> Duration {
    let max_clock_ns = payload
        .cmd
        .iter()
        .filter_map(|command| command.clock_limit)
        .max()
        .unwrap_or(0);
    Duration::from_nanos(max_clock_ns)
        .saturating_add(Duration::from_secs(30))
        .max(default_timeout)
}

impl SandboxClient for HttpGoJudgeClient {
    fn run<'a>(&'a self, payload: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>> {
        Box::pin(async move {
            let _permit = self.permit().await?;
            let response = self
                .request(
                    self.client
                        .post(format!("{}/run", self.base_url))
                        .json(payload),
                )
                .timeout(run_request_timeout(self.default_timeout, payload))
                .send()
                .await
                .map_err(transient)?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                let body = read_limited(response, 4096).await?;
                let text = String::from_utf8_lossy(&body);
                if let Some(id) = missing_file_id(&text) {
                    return Err(SandboxError::missing_file(id, text.into_owned()));
                }
                return Err(SandboxError::new(
                    SandboxErrorKind::ClientRejected,
                    "go-judge /run returned 404",
                ));
            }
            ensure_success("/run", response.status())?;
            let body = read_limited(response, RUN_RESPONSE_LIMIT).await?;
            parse_run_results(&body)
        })
    }

    fn upload_file<'a>(&'a self, bytes: &'a [u8]) -> SandboxFuture<'a, String> {
        Box::pin(async move {
            let _permit = self.permit().await?;
            let boundary = format!("rhenium-{}", uuid::Uuid::new_v4());
            let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"input\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
            body.extend_from_slice(bytes);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            let response = self
                .request(self.client.post(format!("{}/file", self.base_url)))
                .header(
                    reqwest::header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .timeout(self.default_timeout)
                .body(body)
                .send()
                .await
                .map_err(transient)?;
            ensure_success("/file", response.status())?;
            let body = read_limited(response, 64 * 1024).await?;
            let value: serde_json::Value = serde_json::from_slice(&body).map_err(|error| {
                SandboxError::new(SandboxErrorKind::InvalidResponse, error.to_string())
            })?;
            let id = value
                .as_str()
                .filter(|id| !id.is_empty())
                .or_else(|| {
                    value
                        .get("fileId")
                        .or_else(|| value.get("id"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|id| !id.is_empty())
                })
                .map(str::to_owned)
                .ok_or_else(|| {
                    SandboxError::new(
                        SandboxErrorKind::InvalidResponse,
                        "go-judge upload response omitted fileId",
                    )
                })?;
            if invalid_file_id(&id) {
                return Err(SandboxError::new(
                    SandboxErrorKind::InvalidResponse,
                    "go-judge upload response contained an invalid fileId",
                ));
            }
            Ok(id)
        })
    }

    fn download_file<'a>(&'a self, id: &'a str, max_bytes: usize) -> SandboxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            if invalid_file_id(id) {
                return Err(SandboxError::new(
                    SandboxErrorKind::InvalidInput,
                    "invalid remote file id",
                ));
            }
            let _permit = self.permit().await?;
            let response = self
                .request(
                    self.client
                        .get(format!("{}/file/{}", self.base_url, encode_id(id))),
                )
                .timeout(self.default_timeout)
                .send()
                .await
                .map_err(transient)?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(SandboxError::missing_file(
                    id,
                    "go-judge file was not found",
                ));
            }
            ensure_success("/file download", response.status())?;
            read_limited(response, max_bytes).await
        })
    }

    fn delete_file<'a>(&'a self, id: &'a str) -> SandboxFuture<'a, ()> {
        Box::pin(async move {
            if invalid_file_id(id) {
                return Err(SandboxError::new(
                    SandboxErrorKind::InvalidInput,
                    "invalid remote file id",
                ));
            }
            let delete_timeout = Duration::from_secs(5).min(self.default_timeout);
            tokio::time::timeout(delete_timeout, async {
                let _permit = self
                    .delete_permits
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|_| {
                        SandboxError::new(
                            SandboxErrorKind::InvalidInput,
                            "go-judge cleanup concurrency limit is closed",
                        )
                    })?;
                let response = self
                    .request(self.client.delete(format!(
                        "{}/file/{}",
                        self.base_url,
                        encode_id(id)
                    )))
                    .send()
                    .await
                    .map_err(transient)?;
                if response.status() == reqwest::StatusCode::NOT_FOUND {
                    Ok(())
                } else {
                    ensure_success("/file delete", response.status())
                }
            })
            .await
            .map_err(|_| {
                SandboxError::new(
                    SandboxErrorKind::Transient,
                    "go-judge file cleanup timed out",
                )
            })?
        })
    }

    fn ping_version<'a>(&'a self) -> SandboxFuture<'a, bool> {
        Box::pin(async move {
            let response = self
                .request(self.client.get(format!("{}/version", self.base_url)))
                .timeout(Duration::from_secs(1))
                .send()
                .await;
            Ok(response.is_ok_and(|response| response.status().is_success()))
        })
    }
}

fn encode_id(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn invalid_file_id(id: &str) -> bool {
    id.is_empty()
        || id == "."
        || id == ".."
        || id.contains('/')
        || id.contains('\\')
        || id.chars().any(char::is_control)
}

pub fn require_file_id(id: Option<&str>) -> SandboxResult<String> {
    valid_file_id(id).ok_or_else(|| {
        SandboxError::new(
            SandboxErrorKind::InvalidResponse,
            "go-judge returned a missing or invalid fileId",
        )
    })
}

pub fn valid_file_id(id: Option<&str>) -> Option<String> {
    id.filter(|id| !invalid_file_id(id)).map(str::to_owned)
}

fn missing_file_id(message: &str) -> Option<String> {
    let message =
        serde_json::from_str::<String>(message.trim()).unwrap_or_else(|_| message.to_owned());
    let rest = message.split_once("file does not exist with id \"")?.1;
    let (id, _) = rest.split_once('\"')?;
    (!invalid_file_id(id)).then(|| id.to_owned())
}

fn transient(error: reqwest::Error) -> SandboxError {
    SandboxError::new(
        SandboxErrorKind::Transient,
        format!("go-judge request failed: {error}"),
    )
}

fn ensure_success(path: &str, status: reqwest::StatusCode) -> SandboxResult<()> {
    if status.is_success() {
        return Ok(());
    }
    let message = format!("go-judge {path} returned {status}");
    if status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        Err(SandboxError::new(SandboxErrorKind::Transient, message))
    } else {
        Err(SandboxError::new(SandboxErrorKind::ClientRejected, message))
    }
}

async fn read_limited(mut response: reqwest::Response, limit: usize) -> SandboxResult<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(SandboxError::new(
            SandboxErrorKind::ResponseTooLarge,
            "go-judge response exceeded size limit",
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transient)? {
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(SandboxError::new(
                SandboxErrorKind::ResponseTooLarge,
                "go-judge response exceeded size limit",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub async fn delete_best_effort(client: Arc<dyn SandboxClient>, id: String) {
    if let Err(error) = client.delete_file(&id).await {
        tracing::warn!(%error, "remote sandbox file cleanup failed");
    }
}
