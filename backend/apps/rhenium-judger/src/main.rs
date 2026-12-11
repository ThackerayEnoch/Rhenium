use axum::routing::{get, post};
use axum::Router;
use rhenium_core::{ApiResponse, AppError, AppResult};
use rhenium_infra::{
    config::JudgerConfig,
    mq::{MqClient, MqConfig},
};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
struct JudgerState {
    sandbox_permits: Arc<Semaphore>,
    go_judge_url: String,
    #[allow(dead_code)]
    go_judge_token: String,
    _mq: MqClient,
    #[allow(dead_code)]
    http: reqwest::Client,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = JudgerConfig::load_from_env()?;
    let mq = connect_required_mq(&config.mq).await?;

    let state = JudgerState {
        sandbox_permits: Arc::new(Semaphore::new(config.max_concurrency)),
        go_judge_url: config.go_judge.url.clone(),
        go_judge_token: config.go_judge.token.clone(),
        _mq: mq,
        http: build_http_client(Duration::from_secs(config.go_judge.http_timeout_secs))?,
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/metrics/system", get(metrics_system))
        .route("/internal/compile-spj", post(compile_spj))
        .route("/internal/compile-interactive", post(compile_interactive))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "rhenium-judger listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

fn build_http_client(timeout: Duration) -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(timeout)
        .build()
        .map_err(AppError::internal)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl-C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => tracing::error!(%error, "failed to listen for SIGTERM"),
        }
    };

    #[cfg(unix)]
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    #[cfg(not(unix))]
    ctrl_c.await;

    tracing::info!("shutdown signal received");
}

async fn connect_required_mq(config: &MqConfig) -> AppResult<MqClient> {
    config.connect().await
}

async fn health() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("judger healthy".to_owned()))
}

async fn metrics_system(
    axum::extract::State(state): axum::extract::State<JudgerState>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    Ok(ApiResponse::ok(serde_json::json!({
        "available_sandbox_permits": state.sandbox_permits.available_permits(),
        "go_judge_url": state.go_judge_url,
    })))
}

async fn compile_spj() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("spj compile endpoint reserved".to_owned()))
}

async fn compile_interactive() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok(
        "interactive compile endpoint reserved".to_owned(),
    ))
}

#[allow(dead_code)]
fn validate_task_contract(task: &rhenium_core::InternalJudgeTask) -> i64 {
    task.submission_judge_version
}

#[cfg(test)]
mod tests {
    use super::{build_http_client, connect_required_mq, JudgerConfig};
    use std::collections::HashMap;
    use std::time::Duration;

    #[test]
    fn builds_http_client_with_bounded_timeouts() {
        assert!(build_http_client(Duration::from_secs(180)).is_ok());
    }

    #[tokio::test]
    async fn judger_requires_rabbitmq_before_startup_can_continue() {
        let values = HashMap::from([("AMQP_URL".to_owned(), "amqp://127.0.0.1:1/%2f".to_owned())]);
        let config = JudgerConfig::from_lookup(|key| values.get(key).cloned()).unwrap();
        let startup =
            tokio::time::timeout(Duration::from_secs(2), connect_required_mq(&config.mq)).await;
        assert!(startup.is_ok());
        assert!(startup.unwrap().is_err());
    }
}
