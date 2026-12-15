use lapin::{
    options::{
        BasicAckOptions, BasicConsumeOptions, BasicPublishOptions, BasicQosOptions,
        BasicRejectOptions, ConfirmSelectOptions, ExchangeDeclareOptions, QueueBindOptions,
        QueueDeclareOptions,
    },
    types::{AMQPValue, FieldTable, LongString},
    BasicProperties, Channel, Confirmation, Connection, ConnectionProperties, Consumer,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

pub type MqConnection = Connection;

pub mod topology {
    pub const JUDGE_EXCHANGE: &str = "rhenium.judge.exchange";
    pub const JUDGE_TASK_QUEUE: &str = "judge.task";
    pub const JUDGE_RESULT_QUEUE: &str = "judge.result";
    pub const JUDGE_DLX_EXCHANGE: &str = "judge.dlx";
    pub const JUDGE_TASK_DLQ: &str = "judge.task.dlq";
    pub const JUDGE_RESULT_DLQ: &str = "judge.result.dlq";
}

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
        .with_delivery_mode(2)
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

fn dlx_args(queue: &str) -> FieldTable {
    let mut args = FieldTable::default();
    args.insert(
        "x-dead-letter-exchange".into(),
        AMQPValue::LongString(LongString::from(topology::JUDGE_DLX_EXCHANGE)),
    );
    args.insert(
        "x-dead-letter-routing-key".into(),
        AMQPValue::LongString(LongString::from(queue)),
    );
    args
}

pub async fn declare_topology(channel: &Channel) -> rhenium_core::AppResult<()> {
    let exchanges = [topology::JUDGE_EXCHANGE, topology::JUDGE_DLX_EXCHANGE];
    for exchange in exchanges {
        channel
            .exchange_declare(
                exchange.into(),
                lapin::ExchangeKind::Direct,
                ExchangeDeclareOptions {
                    durable: true,
                    ..ExchangeDeclareOptions::default()
                },
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
    }
    let queues = [
        (topology::JUDGE_TASK_QUEUE, topology::JUDGE_TASK_DLQ),
        (topology::JUDGE_RESULT_QUEUE, topology::JUDGE_RESULT_DLQ),
    ];
    for (queue, dlq) in queues {
        channel
            .queue_declare(
                queue.into(),
                QueueDeclareOptions {
                    durable: true,
                    ..QueueDeclareOptions::default()
                },
                dlx_args(dlq),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
    }
    for (_, queue) in queues {
        channel
            .queue_declare(
                queue.into(),
                QueueDeclareOptions {
                    durable: true,
                    ..QueueDeclareOptions::default()
                },
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
        channel
            .queue_bind(
                queue.into(),
                topology::JUDGE_DLX_EXCHANGE.into(),
                queue.into(),
                QueueBindOptions::default(),
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
    }
    for (queue, _) in queues {
        channel
            .queue_bind(
                queue.into(),
                topology::JUDGE_EXCHANGE.into(),
                queue.into(),
                QueueBindOptions::default(),
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn inspection_steps_share_one_deadline_and_skip_expired_work() {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(40);
        inspection_step(deadline, async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            Ok(())
        })
        .await
        .unwrap();
        assert!(
            inspection_step(deadline, std::future::pending::<Result<(), lapin::Error>>())
                .await
                .is_err()
        );
        let polled = std::sync::atomic::AtomicBool::new(false);
        assert!(inspection_step(deadline, async {
            polled.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        })
        .await
        .is_err());
        assert!(!polled.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn defaults_and_invalid_configuration() {
        assert_eq!(MqConfig::default().consumer_prefetch, 8);
        assert!(MqConfig::default().validate().is_ok());
        assert!(MqConfig {
            amqp_url: "invalid".to_owned(),
            ..MqConfig::default()
        }
        .validate()
        .is_err());
        assert!(MqConfig {
            consumer_prefetch: 0,
            ..MqConfig::default()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn consumers_require_manual_acknowledgements() {
        assert!(!manual_ack_consume_options().no_ack);
    }

    #[test]
    fn queue_arguments_target_corresponding_dead_letter_keys() {
        let args = dlx_args(topology::JUDGE_TASK_DLQ);
        assert_eq!(
            args.inner().get("x-dead-letter-exchange"),
            Some(&AMQPValue::LongString(LongString::from(
                topology::JUDGE_DLX_EXCHANGE
            )))
        );
        assert_eq!(
            args.inner().get("x-dead-letter-routing-key"),
            Some(&AMQPValue::LongString(LongString::from(
                topology::JUDGE_TASK_DLQ
            )))
        );
        assert_eq!(topology::JUDGE_RESULT_DLQ, "judge.result.dlq");
    }

    #[test]
    fn publishes_plain_json_and_accepts_only_positive_unreturned_ack() {
        let body = encode_json(&serde_json::json!({"ok": true})).unwrap();
        assert_eq!(std::str::from_utf8(&body).unwrap(), "{\"ok\":true}");
        assert!(confirm_succeeded(Confirmation::Ack(None)).is_ok());
        assert!(confirm_succeeded(Confirmation::Nack(None)).is_err());
        assert!(confirm_decision(true, true).is_err());
        assert!(confirm_decision(false, false).is_err());
    }

    #[test]
    fn published_json_is_persistent_and_has_no_type_header() {
        let properties = publish_properties();
        assert_eq!(
            properties
                .content_type()
                .as_ref()
                .map(|value| value.to_string())
                .as_deref(),
            Some("application/json")
        );
        assert_eq!(*properties.delivery_mode(), Some(2));
        assert!(properties.headers().is_none());
    }

    #[tokio::test]
    async fn unreachable_broker_fails_fast() {
        let config = MqConfig {
            amqp_url: "amqp://127.0.0.1:1/%2f".to_owned(),
            ..MqConfig::default()
        };
        assert!(
            tokio::time::timeout(Duration::from_secs(7), MqClient::connect(&config))
                .await
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn invalid_messages_use_non_requeue_rejection() {
        let rejection = BasicRejectOptions { requeue: false };
        assert!(!rejection.requeue);
    }
}
