use axum::routing::{get, post};
use axum::Router;
use rhenium_core::{ApiResponse, AppResult};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
struct JudgerState {
    sandbox_permits: Arc<Semaphore>,
    go_judge_url: String,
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

    let bind_addr = std::env::var("JUDGER_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8090".to_owned());
    let go_judge_url =
        std::env::var("GO_JUDGE_URL").unwrap_or_else(|_| "http://127.0.0.1:5050".to_owned());
    let max_concurrency: usize = std::env::var("JUDGER_MAX_CONCURRENCY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8);

    let state = JudgerState {
        sandbox_permits: Arc::new(Semaphore::new(max_concurrency)),
        go_judge_url,
        http: reqwest::Client::new(),
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/metrics/system", get(metrics_system))
        .route("/internal/compile-spj", post(compile_spj))
        .route("/internal/compile-interactive", post(compile_interactive))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!(addr = %bind_addr, "rhenium-judger listening");
    axum::serve(listener, app).await?;
    Ok(())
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
fn validate_task_contract(task: &rhenium_submission::JudgeTaskMessage) -> i64 {
    task.judge_version
}
