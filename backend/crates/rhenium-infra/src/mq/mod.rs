mod batch;
mod workers;

pub use batch::{BatchPublishError, BatchPublishResult, BATCH_SIZE};
pub use workers::{MqBatchChannel, MqBatchPublisher};

use lapin::{
    options::{
        BasicAckOptions, BasicConsumeOptions, BasicPublishOptions, BasicQosOptions,
        BasicRejectOptions, ConfirmSelectOptions, QueueDeclareOptions,
    },
    types::FieldTable,
    BasicProperties, Channel, Confirmation, Connection, ConnectionProperties, Consumer,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

pub type MqConnection = Connection;

pub mod topology;
pub use topology::declare_topology;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const PUBLISH_TIMEOUT: Duration = Duration::from_secs(10);

async fn inspection_step<T>(
    deadline: tokio::time::Instant,
    step: impl std::future::Future<Output = Result<T, lapin::Error>>,
) -> rhenium_core::AppResult<T> {
    if tokio::time::Instant::now() >= deadline {
        return Err(rhenium_core::AppError::internal(
            "queue inspection deadline exceeded",
        ));
    }
    tokio::time::timeout_at(deadline, step)
        .await
        .map_err(rhenium_core::AppError::internal)?
        .map_err(rhenium_core::AppError::internal)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MqConfig {
    pub amqp_url: String,
    pub consumer_prefetch: u16,
}

impl Default for MqConfig {
    fn default() -> Self {
        Self {
            amqp_url: "amqp://127.0.0.1:5672/%2f".to_owned(),
            consumer_prefetch: 8,
        }
    }
}

impl MqConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if !self.amqp_url.starts_with("amqp://") && !self.amqp_url.starts_with("amqps://") {
            return Err(rhenium_core::AppError::internal("invalid AMQP URL"));
        }
        if self.consumer_prefetch == 0 {
            return Err(rhenium_core::AppError::internal(
                "AMQP consumer prefetch must be positive",
            ));
        }
        Ok(())
    }

    pub async fn connect(&self) -> rhenium_core::AppResult<MqClient> {
        MqClient::connect(self).await
    }
}

#[derive(Clone)]
pub struct MqClient {
    connection: Arc<Connection>,
    publish_channel: Channel,
    consumer_prefetch: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueMetrics {
    pub name: String,
    pub messages: u32,
    pub consumers: u32,
}

impl MqClient {
    pub async fn connect(config: &MqConfig) -> rhenium_core::AppResult<Self> {
        config.validate()?;
        let connection = tokio::time::timeout(
            CONNECT_TIMEOUT,
            Connection::connect(&config.amqp_url, ConnectionProperties::default()),
        )
        .await
        .map_err(rhenium_core::AppError::internal)?
        .map_err(rhenium_core::AppError::internal)?;
        let publish_channel = connection
            .create_channel()
            .await
            .map_err(rhenium_core::AppError::internal)?;
        declare_topology(&publish_channel).await?;
        publish_channel
            .confirm_select(ConfirmSelectOptions::default())
            .await
            .map_err(rhenium_core::AppError::internal)?;
        Ok(Self {
            connection: Arc::new(connection),
            publish_channel,
            consumer_prefetch: config.consumer_prefetch,
        })
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }
    pub fn channel(&self) -> &Channel {
        &self.publish_channel
    }

    pub async fn inspect_queues(
        &self,
        queues: &[&str],
    ) -> rhenium_core::AppResult<Vec<QueueMetrics>> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        let mut metrics = Vec::with_capacity(queues.len());
        for queue in queues {
            let channel = inspection_step(deadline, self.connection.create_channel()).await?;
            let result = inspection_step(
                deadline,
                channel.queue_declare(
                    (*queue).into(),
                    QueueDeclareOptions {
                        passive: true,
                        ..QueueDeclareOptions::default()
                    },
                    FieldTable::default(),
                ),
            )
            .await;
            // Failed probes get one bounded cleanup attempt before returning their error.
            let close = channel.close(200, "monitor inspection complete".into());
            let closed = if result.is_ok() {
                inspection_step(deadline, close).await
            } else {
                inspection_step(
                    tokio::time::Instant::now() + Duration::from_millis(500),
                    close,
                )
                .await
            };
            let result = result?;
            closed?;
            metrics.push(QueueMetrics {
                name: (*queue).to_owned(),
                messages: result.message_count(),
                consumers: result.consumer_count(),
            });
        }
        Ok(metrics)
    }

    pub async fn consume(
        &self,
        queue: &str,
        consumer_tag: &str,
    ) -> rhenium_core::AppResult<MqConsumer> {
        let channel = self
            .connection
            .create_channel()
            .await
            .map_err(rhenium_core::AppError::internal)?;
        channel
            .basic_qos(self.consumer_prefetch, BasicQosOptions::default())
            .await
            .map_err(rhenium_core::AppError::internal)?;
        let consumer = channel
            .basic_consume(
                queue.into(),
                consumer_tag.into(),
                manual_ack_consume_options(),
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
        Ok(MqConsumer { channel, consumer })
    }

    pub async fn publish_json<T: Serialize>(
        &self,
        routing_key: &str,
        value: &T,
    ) -> rhenium_core::AppResult<()> {
        let body = encode_json(value)?;
        let confirm = self
            .publish_channel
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
            .map_err(rhenium_core::AppError::internal)?;
        let result = tokio::time::timeout(PUBLISH_TIMEOUT, confirm)
            .await
            .map_err(rhenium_core::AppError::internal)?
            .map_err(rhenium_core::AppError::internal)?;
        confirm_succeeded(result)
    }

    pub async fn deserialize<T: DeserializeOwned>(body: &[u8]) -> rhenium_core::AppResult<T> {
        serde_json::from_slice(body).map_err(rhenium_core::AppError::internal)
    }
}

pub struct MqConsumer {
    channel: Channel,
    consumer: Consumer,
}

impl MqConsumer {
    pub async fn next_delivery(
        &mut self,
    ) -> Option<rhenium_core::AppResult<lapin::message::Delivery>> {
        use futures_lite::StreamExt;
        self.consumer
            .next()
            .await
            .map(|delivery| delivery.map_err(rhenium_core::AppError::internal))
    }

    pub async fn ack(&self, delivery_tag: u64) -> rhenium_core::AppResult<()> {
        self.channel
            .basic_ack(delivery_tag, BasicAckOptions::default())
            .await
            .map_err(rhenium_core::AppError::internal)
    }

    pub async fn reject(&self, delivery_tag: u64, requeue: bool) -> rhenium_core::AppResult<()> {
        self.channel
            .basic_reject(delivery_tag, BasicRejectOptions { requeue })
            .await
            .map_err(rhenium_core::AppError::internal)
    }

    pub fn consumer_mut(&mut self) -> &mut Consumer {
        &mut self.consumer
    }

    pub fn channel(&self) -> &Channel {
        &self.channel
    }
}

fn encode_json<T: Serialize>(value: &T) -> rhenium_core::AppResult<Vec<u8>> {
    serde_json::to_vec(value).map_err(rhenium_core::AppError::internal)
}

fn manual_ack_consume_options() -> BasicConsumeOptions {
    BasicConsumeOptions {
        no_ack: false,
        ..BasicConsumeOptions::default()
    }
}

fn publish_properties() -> BasicProperties {
    BasicProperties::default()
        .with_content_type("application/json".into())
        .with_delivery_mode(1)
}

fn confirm_succeeded(confirmation: Confirmation) -> rhenium_core::AppResult<()> {
    match confirmation {
        Confirmation::Ack(returned) => confirm_decision(true, returned.is_some()),
        Confirmation::Nack(_) | Confirmation::NotRequested => confirm_decision(false, false),
    }
}

fn confirm_decision(acked: bool, returned: bool) -> rhenium_core::AppResult<()> {
    match (acked, returned) {
        (true, false) => Ok(()),
        _ => Err(rhenium_core::AppError::internal(
            "RabbitMQ did not positively confirm publication",
        )),
    }
}

#[cfg(test)]
mod tests;
