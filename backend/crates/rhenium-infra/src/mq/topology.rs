use lapin::{
    options::{ExchangeDeclareOptions, QueueBindOptions, QueueDeclareOptions},
    types::{AMQPValue, FieldTable, LongString},
    Channel,
};

pub const JUDGE_EXCHANGE: &str = "rhenium.judge.exchange";
pub const JUDGE_TASK_QUEUE: &str = "judge.task";
pub const JUDGE_RESULT_QUEUE: &str = "judge.result";
pub const JUDGE_DLX_EXCHANGE: &str = "judge.dlx";
pub const JUDGE_TASK_DLQ: &str = "judge.task.dlq";
pub const JUDGE_RESULT_DLQ: &str = "judge.result.dlq";

pub(super) fn dlx_args(queue: &str) -> FieldTable {
    let mut args = FieldTable::default();
    args.insert(
        "x-dead-letter-exchange".into(),
        AMQPValue::LongString(LongString::from(JUDGE_DLX_EXCHANGE)),
    );
    args.insert(
        "x-dead-letter-routing-key".into(),
        AMQPValue::LongString(LongString::from(queue)),
    );
    args
}

pub async fn declare_topology(channel: &Channel) -> rhenium_core::AppResult<()> {
    let exchanges = [JUDGE_EXCHANGE, JUDGE_DLX_EXCHANGE];
    for exchange in exchanges {
        channel
            .exchange_declare(
                exchange.into(),
                lapin::ExchangeKind::Direct,
                ExchangeDeclareOptions {
                    durable: false,
                    ..ExchangeDeclareOptions::default()
                },
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
    }
    let queues = [
        (JUDGE_TASK_QUEUE, JUDGE_TASK_DLQ),
        (JUDGE_RESULT_QUEUE, JUDGE_RESULT_DLQ),
    ];
    for (queue, dlq) in queues {
        channel
            .queue_declare(
                queue.into(),
                QueueDeclareOptions {
                    durable: false,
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
                    durable: false,
                    ..QueueDeclareOptions::default()
                },
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
        channel
            .queue_bind(
                queue.into(),
                JUDGE_DLX_EXCHANGE.into(),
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
                JUDGE_EXCHANGE.into(),
                queue.into(),
                QueueBindOptions::default(),
                FieldTable::default(),
            )
            .await
            .map_err(rhenium_core::AppError::internal)?;
    }
    Ok(())
}
