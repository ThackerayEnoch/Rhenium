use std::{collections::VecDeque, future::Future, sync::Arc, time::Duration};

use lapin::{
    options::{BasicPublishOptions, ConfirmSelectOptions},
    Channel, Connection,
};
use rhenium_core::{AppError, AppResult};
use serde::Serialize;
use tokio::{
    sync::Mutex,
    task::{JoinError, JoinSet},
    time::{timeout, timeout_at, Instant},
};

use super::{
    batch::{publish, RuntimeClock},
    publish_properties, topology, BatchPublishError, BatchPublishResult, MqClient, BATCH_SIZE,
};

const CHANNEL_INIT_TIMEOUT: Duration = Duration::from_secs(5);
const CHANNEL_CLOSE_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_WORKERS: usize = 4;

pub struct MqBatchPublisher {
    opening: Opening<MqBatchChannel>,
    first: MqBatchChannel,
}

pub struct MqBatchChannel(Channel);

impl MqClient {
    pub async fn open_batch_publisher(&self, total_targets: usize) -> AppResult<MqBatchPublisher> {
        let count = total_targets.div_ceil(BATCH_SIZE).clamp(1, MAX_WORKERS);
        let connection = &self.connection;
        let mut opening = Opening::start(count, |_| initialize_channel(Arc::clone(connection)));
        let first = opening.next().await.ok_or_else(|| {
            AppError::internal("no healthy temporary judge batch publish channel")
        })?;
        Ok(MqBatchPublisher { opening, first })
    }
}

impl MqBatchPublisher {
    /// Start each worker as soon as its own channel is ready.
    pub async fn run_workers<F, Fut, T>(self, worker: F) -> Vec<Result<T, JoinError>>
    where
        F: Fn(MqBatchChannel) -> Fut,
        Fut: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let Self { mut opening, first } = self;
        let mut workers = JoinSet::new();
        let mut channel = Some(first);
        while let Some(ready) = channel {
            let cleanup = ready.0.clone();
            let work = worker(ready);
            workers.spawn(async move {
                let output = work.await;
                close_channel(&cleanup).await;
                output
            });
            channel = opening.next().await;
        }
        let mut results = Vec::new();
        while let Some(joined) = workers.join_next().await {
            results.push(joined);
        }
        results
    }
}

impl MqBatchChannel {
    /// Returns one result per item and whether the worker can use this channel again.
    pub async fn publish_chunk<T: Serialize>(
        &mut self,
        routing_key: &str,
        items: &[T],
    ) -> (Vec<BatchPublishResult>, bool) {
        if items.len() > BATCH_SIZE {
            return (
                vec![Err(BatchPublishError::NotSent("chunk exceeds 64 items".into())); items.len()],
                true,
            );
        }
        let channel = &self.0;
        publish(items, RuntimeClock, |_, body| async move {
            channel
                .basic_publish(
                    topology::JUDGE_EXCHANGE.into(),
                    routing_key.into(),
                    BasicPublishOptions {
                        mandatory: true,
                        ..BasicPublishOptions::default()
                    },
                    &body,
                    publish_properties(),
                )
                .await
        })
        .await
    }
}

struct Opening<T>(JoinSet<AppResult<T>>);

impl<T: Send + 'static> Opening<T> {
    fn start<Fut>(count: usize, init: impl Fn(usize) -> Fut) -> Self
    where
        Fut: Future<Output = AppResult<T>> + Send + 'static,
    {
        let mut opening = JoinSet::new();
        for index in 0..count {
            opening.spawn(init(index));
        }
        Self(opening)
    }

    async fn next(&mut self) -> Option<T> {
        while let Some(joined) = self.0.join_next().await {
            match joined {
                Ok(Ok(channel)) => return Some(channel),
                Ok(Err(error)) => {
                    tracing::warn!(%error, "Failed to initialize judge batch channel")
                }
                Err(error) => {
                    tracing::error!(%error, "Judge batch channel initialization task failed")
                }
            }
        }
        None
    }
}

async fn initialize_channel(connection: Arc<Connection>) -> AppResult<MqBatchChannel> {
    let deadline = Instant::now() + CHANNEL_INIT_TIMEOUT;
    let channel = timeout_at(deadline, connection.create_channel())
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::internal)?;
    let result = timeout_at(
        deadline,
        channel.confirm_select(ConfirmSelectOptions::default()),
    )
    .await
    .map_err(AppError::internal)
    .and_then(|result| result.map_err(AppError::internal));
    if let Err(error) = result {
        close_channel(&channel).await;
        return Err(error);
    }
    Ok(MqBatchChannel(channel))
}

async fn close_channel(channel: &Channel) {
    match timeout(
        CHANNEL_CLOSE_TIMEOUT,
        channel.close(200, "batch publish complete".into()),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::debug!(%error, "Judge batch channel close failed"),
        Err(error) => tracing::warn!(%error, "Judge batch channel close timed out"),
    }
}

impl MqClient {
    /// Publish an owned batch and return outcomes in its original order.
    pub async fn publish_json_batch<T: Serialize + Send + Sync + 'static>(
        &self,
        routing_key: &str,
        items: Vec<T>,
    ) -> Vec<BatchPublishResult> {
        let count = items.len();
        if count == 0 {
            return Vec::new();
        }
        let unsent = Err(BatchPublishError::NotSent(
            "no healthy judge batch publish channel".into(),
        ));
        let mut results = vec![unsent; count];
        let Ok(publisher) = self.open_batch_publisher(count).await else {
            return results;
        };
        let mut items = items.into_iter();
        let queue: VecDeque<(usize, Vec<T>)> = (0..count)
            .step_by(BATCH_SIZE)
            .map(|offset| (offset, items.by_ref().take(BATCH_SIZE).collect()))
            .collect();
        let queue = Arc::new(Mutex::new(queue));
        let routing_key: Arc<str> = Arc::from(routing_key);
        for result in publisher
            .run_workers(|mut channel| {
                let queue = Arc::clone(&queue);
                let routing_key = Arc::clone(&routing_key);
                async move { publish_queued(&mut channel, &routing_key, &queue).await }
            })
            .await
        {
            let completed = match result {
                Ok(completed) => completed,
                Err(error) => {
                    tracing::error!(%error, "Judge batch worker exited unexpectedly");
                    continue;
                }
            };
            for (offset, outcomes) in completed {
                for (slot, outcome) in results.iter_mut().skip(offset).zip(outcomes) {
                    *slot = outcome;
                }
            }
        }
        results
    }
}

async fn publish_queued<T: Serialize>(
    channel: &mut MqBatchChannel,
    routing_key: &str,
    queue: &Mutex<VecDeque<(usize, Vec<T>)>>,
) -> Vec<(usize, Vec<BatchPublishResult>)> {
    let mut completed = Vec::new();
    loop {
        let next = queue.lock().await.pop_front();
        let Some((offset, chunk)) = next else {
            break;
        };
        let (outcomes, healthy) = channel.publish_chunk(routing_key, &chunk).await;
        completed.push((offset, outcomes));
        if !healthy {
            break;
        }
    }
    completed
}
