use rhenium_infra::config::JudgerConfig;
use rhenium_judger::{
    consumer,
    executor::JudgeExecutor,
    http::{self, HttpState},
    languages::LanguagesRegistry,
    sandbox::HttpGoJudgeClient,
};
use std::{future::IntoFuture, sync::Arc, time::Duration};
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let config = JudgerConfig::load_from_env()?;
    let languages = Arc::new(LanguagesRegistry::load(&config)?);
    let sandbox = Arc::new(HttpGoJudgeClient::new(
        config.go_judge.url.clone(),
        config.go_judge.token.clone(),
        Duration::from_secs(config.go_judge.http_timeout_secs),
        config.max_concurrency,
    )?);
    let mq = config.mq.connect().await?;
    let executor = JudgeExecutor::new(&config, sandbox.clone(), languages)?;
    let state = HttpState::new(
        executor.clone(),
        sandbox,
        config.internal_token.clone(),
        config.node_id.clone(),
        config.max_concurrency,
    );
    let app = http::router(state);
    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "rhenium-judger listening");
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let mut consumer = tokio::spawn(consumer::run_consumer(
        mq,
        executor,
        config.node_id,
        shutdown_rx.clone(),
    ));
    let server_shutdown = shutdown_rx.clone();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(wait_for_shutdown(server_shutdown))
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        server_result = &mut server => {
            let _ = shutdown_tx.send(true);
            consumer.await??;
            server_result?;
        }
        consumer_result = &mut consumer => {
            let _ = shutdown_tx.send(true);
            let server_result = server.await;
            consumer_result??;
            server_result?;
            return Err(std::io::Error::other("judge consumer stopped unexpectedly").into());
        }
    }
    Ok(())
}

async fn wait_for_shutdown(mut shutdown: watch::Receiver<bool>) {
    tokio::select! {
        () = shutdown_signal() => {},
        changed = shutdown.changed() => { let _ = changed; },
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(signal) => signal,
                Err(error) => {
                    tracing::error!(%error, "failed to listen for SIGTERM");
                    return;
                }
            };
        tokio::select! { result = tokio::signal::ctrl_c() => { if let Err(error) = result { tracing::error!(%error, "failed to listen for Ctrl-C"); } }, _ = terminate.recv() => {} }
    }
    #[cfg(not(unix))]
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "failed to listen for Ctrl-C");
    }
}
