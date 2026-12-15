use crate::executor::JudgeExecutor;
use rhenium_core::{InternalJudgeResult, InternalJudgeTask};
use rhenium_infra::mq::{topology, MqClient};
use std::collections::HashMap;
use tokio::{
    sync::{mpsc, watch, Semaphore},
    task::{Id, JoinSet},
};

pub async fn run_consumer(
    mq: MqClient,
    executor: JudgeExecutor,
    node_id: String,
    mut shutdown: watch::Receiver<bool>,
) -> rhenium_core::AppResult<()> {
    let mut consumer = mq
        .consume(topology::JUDGE_TASK_QUEUE, "rhenium-judger")
        .await?;
    let mut workers = JoinSet::new();
    let mut worker_tags = HashMap::<Id, u64>::new();
    let slots = std::sync::Arc::new(Semaphore::new(executor.max_concurrency()));
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() { break; }
            }
            delivery = consumer.next_delivery(), if slots.available_permits() > 0 => {
                let Some(delivery) = delivery else { break; };
                let delivery = delivery?;
                let task = match serde_json::from_slice::<InternalJudgeTask>(&delivery.data) {
                    Ok(task) if valid_task(&task) => task,
                    _ => { consumer.reject(delivery.delivery_tag, false).await?; continue; }
                };
                let tag = delivery.delivery_tag;
                let delivery_tag = tag;
                let executor = executor.clone();
                let slot = match slots.clone().acquire_owned().await { Ok(slot) => slot, Err(_) => { consumer.reject(tag, true).await?; continue; } };
                let publisher = mq.clone();
                let node = node_id.clone();
                let handle = workers.spawn(async move {
                    let _slot = slot;
                    let (updates_tx, mut updates_rx) = mpsc::channel::<InternalJudgeResult>(16);
                    let update_publisher = publisher.clone();
                    let update_task = tokio::spawn(async move {
                        while let Some(event) = updates_rx.recv().await {
                            update_publisher.publish_json(topology::JUDGE_RESULT_QUEUE, &event).await?;
                        }
                        Ok::<(), rhenium_core::AppError>(())
                    });
                    let mut result = executor.execute(task.clone(), &node, updates_tx.clone()).await;
                    for retry in 0..2 {
                        let transient = result.error_message.as_deref().is_some_and(|message| message.contains("go-judge transient"));
                        if result.status != rhenium_core::JudgeStatus::SystemError || !transient { break; }
                        tokio::time::sleep(std::time::Duration::from_millis(100_u64 << retry)).await;
                        result = executor.execute(task.clone(), &node, updates_tx.clone()).await;
                    }
                    drop(updates_tx);
                    if !matches!(update_task.await, Ok(Ok(()))) { return (tag, false); }
                    let published = publisher.publish_json(topology::JUDGE_RESULT_QUEUE, &result).await.is_ok();
                    (tag, published)
                });
                worker_tags.insert(handle.id(), delivery_tag);
            }
            joined = workers.join_next_with_id(), if !workers.is_empty() => {
                if let Some(joined) = joined {
                    match joined {
                        Ok((id, (tag, true))) => { worker_tags.remove(&id); consumer.ack(tag).await?; }
                        Ok((id, (tag, false))) => { worker_tags.remove(&id); consumer.reject(tag, true).await?; }
                        Err(error) => if let Some(tag) = worker_tags.remove(&error.id()) { consumer.reject(tag, true).await?; },
                    }
                }
            }
        }
    }
    while let Some(joined) = workers.join_next_with_id().await {
        match joined {
            Ok((id, (tag, true))) => {
                worker_tags.remove(&id);
                consumer.ack(tag).await?;
            }
            Ok((id, (tag, false))) => {
                worker_tags.remove(&id);
                consumer.reject(tag, true).await?;
            }
            Err(error) => {
                if let Some(tag) = worker_tags.remove(&error.id()) {
                    consumer.reject(tag, true).await?;
                }
            }
        }
    }
    executor.cleanup().await;
    Ok(())
}

fn valid_task(task: &InternalJudgeTask) -> bool {
    let mut case_ids = std::collections::HashSet::new();
    task.submit_id.0.get() > 0
        && task.problem_id.0.get() > 0
        && task.problem_judge_version >= 0
        && task.submission_judge_version >= 0
        && task.time_limit_ms > 0
        && task.time_limit_ms <= 60_000
        && task.memory_limit_mb > 0
        && task.memory_limit_mb <= 4096
        && task.stack_limit_mb > 0
        && task.stack_limit_mb <= 4096
        && !task.code.is_empty()
        && task.code.len() <= 65_536
        && !task.cases.is_empty()
        && task.cases.len() <= i32::MAX as usize
        && matches!(task.judge_mode.as_str(), "default" | "spj" | "interactive")
        && task.cases.iter().all(|case| {
            case.case_id > 0
                && case.seq >= 0
                && case_ids.insert(case.case_id)
                && !case.input_file.is_empty()
                && !case.output_file.is_empty()
        })
}
