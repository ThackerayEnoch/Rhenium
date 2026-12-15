pub mod files;
pub mod protocol;

use crate::sandbox::protocol::{RunRequest, RunResult};
use rhenium_core::{AppError, AppResult};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub type SandboxFuture<'a, T> = Pin<Box<dyn Future<Output = AppResult<T>> + Send + 'a>>;

pub trait SandboxClient: Send + Sync {
    fn run<'a>(&'a self, request: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>>;
    fn upload_file<'a>(&'a self, bytes: &'a [u8]) -> SandboxFuture<'a, String>;
    fn delete_file<'a>(&'a self, id: &'a str) -> SandboxFuture<'a, ()>;
    fn ping_version<'a>(&'a self) -> SandboxFuture<'a, bool>;
}

pub fn parse_run_results(body: &[u8]) -> AppResult<Vec<RunResult>> {
    serde_json::from_slice(body).map_err(AppError::internal)
}

pub async fn run_with_cached_input(
    client: &Arc<dyn SandboxClient>,
    cache: &files::RemoteFileCache,
    request: &RunRequest,
    input_bytes: &[u8],
) -> AppResult<Vec<RunResult>> {
    let first = client.run(request).await?;
    if !first.iter().any(|result| {
        protocol::SandboxStatus::parse(&result.status) == protocol::SandboxStatus::File
    }) {
        return Ok(first);
    }
    let old_id = request.cmd.iter().find_map(|command| {
        command
            .files
            .first()
            .and_then(Option::as_ref)
            .and_then(|file| file.file_id().map(str::to_owned))
            .or_else(|| {
                command
                    .copy_in
                    .get("in")
                    .and_then(|file| file.file_id().map(str::to_owned))
            })
            .or_else(|| {
                command
                    .copy_in
                    .get("stdin")
                    .and_then(|file| file.file_id().map(str::to_owned))
            })
    });
    let Some(old_id) = old_id else {
        return Ok(first);
    };
    cache.invalidate(&old_id).await;
    let guard = cache.get_or_upload(input_bytes).await?;
    let Some(new_id) = guard.id().map(str::to_owned) else {
        return Ok(first);
    };
    let mut retry = request.clone();
    for command in &mut retry.cmd {
        for file in command
            .files
            .iter_mut()
            .flatten()
            .chain(command.copy_in.values_mut())
        {
            if file.file_id() == Some(&old_id) {
                file.replace_file_id(new_id.clone());
            }
        }
    }
    client.run(&retry).await
}

#[derive(Clone)]
pub struct HttpGoJudgeClient {
    client: reqwest::Client,
    base_url: String,
    token: String,
    permits: Arc<Semaphore>,
}

impl HttpGoJudgeClient {
    pub fn new(
        base_url: String,
        token: String,
        timeout: Duration,
        max_concurrency: usize,
    ) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(1))
            .timeout(timeout)
            .build()
            .map_err(AppError::internal)?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
            token,
            permits: Arc::new(Semaphore::new(max_concurrency)),
        })
    }

    fn request(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.token.is_empty() {
            request
        } else {
            request.header("X-Auth-Token", &self.token)
        }
    }
}

impl SandboxClient for HttpGoJudgeClient {
    fn run<'a>(&'a self, payload: &'a RunRequest) -> SandboxFuture<'a, Vec<RunResult>> {
        Box::pin(async move {
            let _permit = self.permits.acquire().await.map_err(AppError::internal)?;
            let response = self
                .request(
                    self.client
                        .post(format!("{}/run", self.base_url))
                        .json(payload),
                )
                .send()
                .await
                .map_err(|error| AppError::internal(format!("go-judge transient: {error}")))?;
            ensure_response_status("/run", response.status())?;
            let body = read_limited(response, 64 * 1024 * 1024).await?;
            parse_run_results(&body)
        })
    }

    fn upload_file<'a>(&'a self, bytes: &'a [u8]) -> SandboxFuture<'a, String> {
        Box::pin(async move {
            let _permit = self.permits.acquire().await.map_err(AppError::internal)?;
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
                .body(body)
                .send()
                .await
                .map_err(|error| AppError::internal(format!("go-judge transient: {error}")))?;
            ensure_response_status("/file", response.status())?;
            let body = read_limited(response, 64 * 1024).await?;
            let value: serde_json::Value =
                serde_json::from_slice(&body).map_err(AppError::internal)?;
            if let Some(id) = value.as_str().filter(|id| !id.is_empty()) {
                return Ok(id.to_owned());
            }
            value
                .get("fileId")
                .or_else(|| value.get("id"))
                .and_then(serde_json::Value::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| AppError::internal("go-judge upload response omitted fileId"))
        })
    }

    fn delete_file<'a>(&'a self, id: &'a str) -> SandboxFuture<'a, ()> {
        Box::pin(async move {
            if invalid_file_id(id) {
                return Err(AppError::internal("invalid remote file id"));
            }
            let response = self
                .request(self.client.delete(format!(
                    "{}/file/{}",
                    self.base_url,
                    urlencoding_placeholder(id)
                )))
                .send()
                .await
                .map_err(|error| transient_error(error.to_string()))?;
            if response.status().is_success() || response.status() == reqwest::StatusCode::NOT_FOUND
            {
                Ok(())
            } else {
                ensure_response_status("/file delete", response.status())
            }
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

fn urlencoding_placeholder(value: &str) -> String {
    value
        .as_bytes()
        .iter()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_') {
                (*byte as char).to_string()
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
fn transient_error(message: String) -> AppError {
    AppError::internal(format!("go-judge transient: {message}"))
}
fn ensure_response_status(path: &str, status: reqwest::StatusCode) -> AppResult<()> {
    if status.is_success() {
        return Ok(());
    }
    let message = format!("go-judge {path} returned {status}");
    if status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        Err(transient_error(message))
    } else {
        Err(AppError::internal(message))
    }
}
async fn read_limited(mut response: reqwest::Response, limit: usize) -> AppResult<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(AppError::internal("go-judge response exceeded size limit"));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(AppError::internal)? {
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(AppError::internal("go-judge response exceeded size limit"));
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
