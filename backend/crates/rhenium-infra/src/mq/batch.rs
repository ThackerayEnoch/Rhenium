use std::{collections::HashMap, fmt, future::Future};

use lapin::Confirmation;
use serde::Serialize;
use tokio::{
    task::{Id, JoinError, JoinSet},
    time::Instant,
};

use super::PUBLISH_TIMEOUT;

pub const BATCH_SIZE: usize = 64;

pub type BatchPublishResult = Result<(), BatchPublishError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchPublishError {
    Encode(String),
    NotSent(String),
    Rejected(String),
    Unconfirmed(String),
}

impl BatchPublishError {
    pub const fn delivery_uncertain(&self) -> bool {
        matches!(self, Self::Unconfirmed(_))
    }

    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Encode(_) => "Encode",
            Self::NotSent(_) => "NotSent",
            Self::Rejected(_) => "Rejected",
            Self::Unconfirmed(_) => "Unconfirmed",
        }
    }
}

impl fmt::Display for BatchPublishError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let detail = match self {
            Self::Encode(detail)
            | Self::NotSent(detail)
            | Self::Rejected(detail)
            | Self::Unconfirmed(detail) => detail,
        };
        write!(formatter, "{}: {detail}", self.kind())
    }
}

impl std::error::Error for BatchPublishError {}

pub(super) trait Clock: Clone + Send + 'static {
    fn now(&self) -> Instant;
    fn sleep_until(&self, deadline: Instant) -> impl Future<Output = ()> + Send;
}

#[derive(Clone, Copy)]
pub(super) struct RuntimeClock;

impl Clock for RuntimeClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep_until(&self, deadline: Instant) -> impl Future<Output = ()> + Send {
        tokio::time::sleep_until(deadline)
    }
}

type ObservedConfirm = (Instant, Result<Confirmation, lapin::Error>);

pub(super) async fn publish<T, C, P, F>(
    items: &[T],
    clock: impl Clock,
    mut start_publish: P,
) -> (Vec<BatchPublishResult>, bool)
where
    T: Serialize,
    C: Future<Output = Result<Confirmation, lapin::Error>> + Send + 'static,
    P: FnMut(usize, Vec<u8>) -> F,
    F: Future<Output = Result<C, lapin::Error>>,
{
    let deadline = clock.now() + PUBLISH_TIMEOUT;
    let mut results = vec![None; items.len()];
    let mut bodies = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        match serde_json::to_vec(item) {
            Ok(body) => bodies.push((index, body)),
            Err(error) => results[index] = Some(Err(BatchPublishError::Encode(error.to_string()))),
        }
    }

    let mut confirms = JoinSet::new();
    let mut task_indices = HashMap::with_capacity(bodies.len());
    let mut attempted = 0;
    let mut healthy = true;
    let timer = clock.sleep_until(deadline);
    tokio::pin!(timer);

    for (index, body) in bodies {
        if clock.now() >= deadline {
            break;
        }
        let published = tokio::select! {
            biased;
            _ = &mut timer => None,
            result = async {
                if clock.now() >= deadline {
                    return None;
                }
                attempted = index + 1;
                Some(start_publish(index, body).await)
            } => result,
        };
        match published {
            Some(Ok(confirm)) => {
                let clock = clock.clone();
                let task = confirms.spawn(async move {
                    let confirmation = confirm.await;
                    let observed_at = clock.now();
                    (observed_at, confirmation)
                });
                task_indices.insert(task.id(), index);
            }
            Some(Err(error)) => {
                results[index] = Some(Err(BatchPublishError::Unconfirmed(error.to_string())));
                healthy = false;
                break;
            }
            None => {
                healthy = false;
                break;
            }
        }
    }

    // The timer may have already completed while sending a frame.
    let timer = clock.sleep_until(deadline);
    tokio::pin!(timer);
    while clock.now() < deadline && !confirms.is_empty() {
        let joined = tokio::select! {
            biased;
            _ = &mut timer => break,
            joined = confirms.join_next_with_id() => joined,
        };
        if let Some(joined) = joined {
            healthy &= record_joined(joined, &mut task_indices, &mut results, deadline);
        }
    }
    while let Some(joined) = confirms.try_join_next_with_id() {
        healthy &= record_joined(joined, &mut task_indices, &mut results, deadline);
    }
    healthy &= confirms.is_empty();
    confirms.abort_all();
    while confirms.join_next().await.is_some() {}

    let results = results
        .into_iter()
        .enumerate()
        .map(|(index, result)| {
            result.unwrap_or_else(|| {
                Err(if index < attempted {
                    BatchPublishError::Unconfirmed(
                        "chunk deadline exceeded before confirmation".into(),
                    )
                } else {
                    BatchPublishError::NotSent(
                        "chunk deadline exceeded or channel failed before publish".into(),
                    )
                })
            })
        })
        .collect();
    (results, healthy)
}

fn record_joined(
    joined: Result<(Id, ObservedConfirm), JoinError>,
    task_indices: &mut HashMap<Id, usize>,
    results: &mut [Option<BatchPublishResult>],
    deadline: Instant,
) -> bool {
    let (id, result) = match joined {
        Ok((id, (observed_at, _))) if observed_at > deadline => (
            id,
            Err(BatchPublishError::Unconfirmed(
                "confirmation arrived after deadline".into(),
            )),
        ),
        Ok((id, (_, Ok(Confirmation::Ack(None))))) => (id, Ok(())),
        Ok((id, (_, Ok(_)))) => (
            id,
            Err(BatchPublishError::Rejected(
                "RabbitMQ did not positively confirm publication".into(),
            )),
        ),
        Ok((id, (_, Err(error)))) => (id, Err(BatchPublishError::Unconfirmed(error.to_string()))),
        Err(error) => (
            error.id(),
            Err(BatchPublishError::Unconfirmed(format!(
                "confirm task failed: {error}"
            ))),
        ),
    };
    let healthy = !matches!(result, Err(BatchPublishError::Unconfirmed(_)));
    if let Some(index) = task_indices.remove(&id) {
        results[index] = Some(result);
    }
    healthy
}

#[cfg(test)]
#[path = "batch_tests.rs"]
mod tests;
