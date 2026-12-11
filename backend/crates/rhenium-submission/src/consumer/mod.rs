mod handler;
mod stats;

use std::time::Duration;

use rhenium_core::{AppError, AppResult, InternalJudgeResult, JudgeResultState, JudgeStatus};
use rhenium_infra::{
    cache::CacheClient,
    error_log::{ErrorService, SystemErrorLogger, SystemErrorRecord},
    mq::{topology, MqClient},
};
use sqlx::PgPool;
use tokio::{sync::watch, task::JoinHandle};

pub use stats::{statistics_bucket, StatisticsBucket};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Ignore,
    Advance,
    Finish,
}

pub fn transition(
    current: JudgeStatus,
    current_version: i64,
    result: &InternalJudgeResult,
) -> Transition {
    if current_version != result.submission_judge_version || !current.is_intermediate() {
        return Transition::Ignore;
    }
    match result.state {
        JudgeResultState::Finished => Transition::Finish,
        _ if current.state_rank() <= result.status.state_rank() => Transition::Advance,
        _ => Transition::Ignore,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryDecision {
    Ack,
    DeadLetter,
    Requeue,
}

pub fn delivery_decision(result: &AppResult<bool>) -> DeliveryDecision {
    match result {
        Ok(true) => DeliveryDecision::Ack,
        Ok(false) => DeliveryDecision::DeadLetter,
        Err(_) => DeliveryDecision::Requeue,
    }
}

pub fn spawn_judge_result_consumer(
    pool: PgPool,
    cache: CacheClient,
    mq: MqClient,
    errors: SystemErrorLogger,
    mut shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        while !*shutdown.borrow() {
            let outcome = consume(&pool, &cache, &mq, &errors, &mut shutdown).await;
            if let Err(error) = outcome {
                errors.record(
                    SystemErrorRecord::new(ErrorService::Api, "Judge result consumer disconnected")
                        .with_detail(error.to_string()),
                );
                tokio::select! {
                    _ = shutdown.changed() => {},
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {},
                }
            } else {
                break;
            }
        }
    })
}

async fn consume(
    pool: &PgPool,
    cache: &CacheClient,
    mq: &MqClient,
    errors: &SystemErrorLogger,
    shutdown: &mut watch::Receiver<bool>,
) -> AppResult<()> {
    let mut consumer = tokio::select! {
        biased;
        _ = shutdown.wait_for(|requested| *requested) => return Ok(()),
        consumer = mq.consume(topology::JUDGE_RESULT_QUEUE, "rhenium-submission-results") => consumer?,
    };
    let outcome = loop {
        let delivery = tokio::select! {
            biased;
            _ = shutdown.wait_for(|requested| *requested) => break Ok(()),
            delivery = consumer.next_delivery() => delivery,
        };
        let delivery = match delivery {
            Some(Ok(delivery)) => delivery,
            Some(Err(error)) => break Err(error),
            None => break Err(AppError::internal("judge result delivery stream ended")),
        };
        let result = handler::process(pool, cache, errors, &delivery.data).await;
        let response = match delivery_decision(&result) {
            DeliveryDecision::Ack => consumer.ack(delivery.delivery_tag).await,
            DeliveryDecision::DeadLetter => consumer.reject(delivery.delivery_tag, false).await,
            DeliveryDecision::Requeue => {
                if let Err(error) = result {
                    tracing::warn!(%error, "Retrying judge result after database failure");
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                consumer.reject(delivery.delivery_tag, true).await
            }
        };
        if let Err(error) = response {
            break Err(error);
        }
    };
    // Closing the channel returns any deliveries prefetched during the in-flight transaction.
    if let Err(error) = consumer
        .channel()
        .close(200, "Judge result consumer stopped".into())
        .await
    {
        tracing::warn!(%error, "Failed to close judge result consumer channel");
    }
    outcome
}
