use std::{collections::BTreeSet, path::Path, time::Duration};
use tokio::io::AsyncWriteExt;

use lapin::{
    options::{
        BasicAckOptions, BasicGetOptions, BasicPublishOptions, BasicRejectOptions,
        ConfirmSelectOptions, ExchangeDeclareOptions, ExchangeDeleteOptions, QueueBindOptions,
        QueueDeclareOptions, QueueDeleteOptions,
    },
    types::{AMQPValue, FieldTable, LongString},
    BasicProperties, Channel, Confirmation, Connection, ConnectionProperties, ExchangeKind,
};
use rhenium_infra::mq::{topology::*, BatchPublishError, MqConfig};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const EXCHANGES: [&str; 2] = [JUDGE_EXCHANGE, JUDGE_DLX_EXCHANGE];
const ROUTES: [(&str, &str); 2] = [
    (JUDGE_TASK_QUEUE, JUDGE_TASK_DLQ),
    (JUDGE_RESULT_QUEUE, JUDGE_RESULT_DLQ),
];
const SENTINEL: &str = "block1a.unrelated";

#[tokio::test]
#[ignore = "requires a fresh RabbitMQ rhenium_block1a_cutover vhost and a receipt path"]
async fn isolated_durable_transient_durable_cutover() -> TestResult {
    tokio::time::timeout(Duration::from_secs(45), drill()).await?
}

async fn drill() -> TestResult {
    let url = std::env::var("BLOCK1A_CUTOVER_AMQP_URL")?;
    if !url.ends_with("/rhenium_block1a_cutover") {
        return Err("use a disposable rhenium_block1a_cutover vhost".into());
    }
    let receipt_path = std::env::var("BLOCK1A_CUTOVER_RECEIPT")?;
    let connection = Connection::connect(&url, ConnectionProperties::default()).await?;
    let channel = connection.create_channel().await?;
    channel
        .confirm_select(ConfirmSelectOptions::default())
        .await?;
    declare_sentinel(&channel).await?;
    declare_durable(&channel).await?;
    declare_durable(&channel).await?;

    let mut archive = Vec::new();
    archive_phase(&channel, "before-cutover", &receipt_path, &mut archive, 0).await?;
    delete_judge_topology(&channel).await?;
    let mq = MqConfig {
        amqp_url: url,
        ..MqConfig::default()
    }
    .connect()
    .await?;
    rhenium_infra::mq::declare_topology(&channel).await?;

    // Quiesce the isolated producer by joining every batch worker, then reconcile the queue.
    let results = mq
        .publish_json_batch(JUDGE_TASK_QUEUE, (1..=257_u64).collect())
        .await;
    assert_eq!(results, vec![Ok(()); 257]);
    let returned = mq.publish_json_batch("fixture.unroutable", vec![1]).await;
    assert!(matches!(
        returned.as_slice(),
        [Err(BatchPublishError::Rejected(_))]
    ));
    mq.publish_json(JUDGE_TASK_QUEUE, &0_u64).await?;
    let mut ids = BTreeSet::new();
    while let Some(message) = channel
        .basic_get(JUDGE_TASK_QUEUE.into(), BasicGetOptions::default())
        .await?
    {
        assert_eq!(*message.delivery.properties.delivery_mode(), Some(1));
        assert!(message.delivery.properties.kind().is_none());
        assert!(ids.insert(serde_json::from_slice::<u64>(&message.delivery.data)?));
        message.delivery.ack(BasicAckOptions::default()).await?;
    }
    assert_eq!(ids, (0..=257).collect());
    assert_empty(&channel, JUDGE_RESULT_QUEUE).await?;
    archive_phase(
        &channel,
        "before-rollback",
        &receipt_path,
        &mut archive,
        ids.len(),
    )
    .await?;
    assert_eq!(archive.len(), 4);
    delete_judge_topology(&channel).await?;
    declare_durable(&channel).await?;
    declare_durable(&channel).await?;
    for (queue, _) in ROUTES {
        assert_empty(&channel, queue).await?;
    }

    // Read the unrelated queue on the unchanged exchange, including its pre-cutover message.
    publish(&channel, SENTINEL, "after", b"after").await?;
    for expected in [b"before".as_slice(), b"after".as_slice()] {
        let message = channel
            .basic_get(SENTINEL.into(), BasicGetOptions::default())
            .await?
            .ok_or("unrelated queue or binding was lost")?;
        assert_eq!(message.delivery.data, expected);
        message.delivery.ack(BasicAckOptions::default()).await?;
    }
    eprintln!("zero 406, reconciled {} drained task IDs, four DLQ receipts at {receipt_path}, unrelated queue/exchange/binding preserved", ids.len());
    Ok(())
}

async fn declare_sentinel(channel: &Channel) -> TestResult {
    channel
        .exchange_declare(
            SENTINEL.into(),
            ExchangeKind::Fanout,
            ExchangeDeclareOptions::default(),
            FieldTable::default(),
        )
        .await?;
    channel
        .queue_declare(
            SENTINEL.into(),
            QueueDeclareOptions::default(),
            FieldTable::default(),
        )
        .await?;
    bind(channel, SENTINEL, SENTINEL).await?;
    publish(channel, SENTINEL, "before", b"before").await
}

async fn declare_durable(channel: &Channel) -> TestResult {
    for exchange in EXCHANGES {
        channel
            .exchange_declare(
                exchange.into(),
                ExchangeKind::Direct,
                ExchangeDeclareOptions {
                    durable: true,
                    ..Default::default()
                },
                FieldTable::default(),
            )
            .await?;
    }
    for (queue, dlq) in ROUTES {
        let mut arguments = FieldTable::default();
        for (key, value) in [
            ("x-dead-letter-exchange", JUDGE_DLX_EXCHANGE),
            ("x-dead-letter-routing-key", dlq),
        ] {
            arguments.insert(key.into(), AMQPValue::LongString(LongString::from(value)));
        }
        for (name, args) in [(queue, arguments), (dlq, FieldTable::default())] {
            channel
                .queue_declare(
                    name.into(),
                    QueueDeclareOptions {
                        durable: true,
                        ..Default::default()
                    },
                    args,
                )
                .await?;
        }
        bind(channel, queue, JUDGE_EXCHANGE).await?;
        bind(channel, dlq, JUDGE_DLX_EXCHANGE).await?;
    }
    Ok(())
}

async fn bind(channel: &Channel, queue: &str, exchange: &str) -> TestResult {
    channel
        .queue_bind(
            queue.into(),
            exchange.into(),
            queue.into(),
            QueueBindOptions::default(),
            FieldTable::default(),
        )
        .await?;
    Ok(())
}

async fn publish(channel: &Channel, exchange: &str, route: &str, body: &[u8]) -> TestResult {
    let result = channel
        .basic_publish(
            exchange.into(),
            route.into(),
            BasicPublishOptions {
                mandatory: true,
                ..Default::default()
            },
            body,
            BasicProperties::default().with_delivery_mode(2),
        )
        .await?
        .await?;
    assert_eq!(result, Confirmation::Ack(None));
    Ok(())
}

async fn park_dead_letter(channel: &Channel, queue: &str, body: &[u8]) -> TestResult {
    publish(channel, JUDGE_EXCHANGE, queue, body).await?;
    let message = channel
        .basic_get(queue.into(), BasicGetOptions::default())
        .await?
        .ok_or("missing dead-letter fixture source")?;
    message
        .delivery
        .reject(BasicRejectOptions { requeue: false })
        .await?;
    Ok(())
}

async fn archive_phase(
    channel: &Channel,
    phase: &str,
    receipt_path: &str,
    archive: &mut Vec<serde_json::Value>,
    drained: usize,
) -> TestResult {
    for (queue, dlq) in ROUTES {
        let payload = format!("{phase}:{queue}");
        park_dead_letter(channel, queue, payload.as_bytes()).await?;
        archive_dead_letter(channel, dlq, &payload, receipt_path, archive, drained).await?;
    }
    Ok(())
}

async fn archive_dead_letter(
    channel: &Channel,
    dlq: &str,
    expected: &str,
    receipt_path: &str,
    archive: &mut Vec<serde_json::Value>,
    drained: usize,
) -> TestResult {
    let message = loop {
        if let Some(message) = channel
            .basic_get(dlq.into(), BasicGetOptions::default())
            .await?
        {
            break message;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(message.message_count, 0);
    let payload = std::str::from_utf8(&message.delivery.data)?;
    assert_eq!(payload, expected);
    archive.push(serde_json::json!({"queue": dlq, "payload": payload, "count": 1}));
    let receipt = serde_json::json!({"drained_judge_tasks": drained, "archive": archive});
    let staging = Path::new(receipt_path).with_extension("tmp");
    let mut file = tokio::fs::File::create(&staging).await?;
    file.write_all(&serde_json::to_vec_pretty(&receipt)?)
        .await?;
    file.sync_all().await?;
    tokio::fs::rename(&staging, receipt_path).await?;
    message.delivery.ack(BasicAckOptions::default()).await?;
    Ok(())
}

async fn assert_empty(channel: &Channel, queue: &str) -> TestResult {
    assert!(channel
        .basic_get(queue.into(), BasicGetOptions::default())
        .await?
        .is_none());
    Ok(())
}

async fn delete_judge_topology(channel: &Channel) -> TestResult {
    for (queue, dlq) in ROUTES {
        for name in [queue, dlq] {
            channel
                .queue_delete(
                    name.into(),
                    QueueDeleteOptions {
                        if_empty: true,
                        if_unused: true,
                        ..Default::default()
                    },
                )
                .await?;
        }
    }
    for name in EXCHANGES {
        channel
            .exchange_delete(
                name.into(),
                ExchangeDeleteOptions {
                    if_unused: true,
                    ..Default::default()
                },
            )
            .await?;
    }
    Ok(())
}
