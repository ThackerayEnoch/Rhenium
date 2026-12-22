use std::future::pending;
use std::sync::Arc;

use tokio::sync::{watch, Notify};

use super::*;

#[derive(Clone)]
struct TestClock(watch::Sender<Instant>);

impl Clock for TestClock {
    fn now(&self) -> Instant {
        *self.0.borrow()
    }

    async fn sleep_until(&self, deadline: Instant) {
        let mut ticks = self.0.subscribe();
        ticks.wait_for(|now| *now >= deadline).await.unwrap();
    }
}

#[tokio::test]
async fn on_time_ack_survives_blocked_publish_and_trailing_items_are_unsent() {
    let now = Instant::now();
    let clock = TestClock(watch::channel(now).0);
    let ack_finished = Arc::new(Notify::new());
    let (results, healthy) = publish(&[1, 2, 3], clock.clone(), |index, _| {
        let ack_finished = ack_finished.clone();
        let clock = clock.clone();
        async move {
            if index == 1 {
                ack_finished.notified().await;
                clock.0.send_replace(now + PUBLISH_TIMEOUT);
                pending::<()>().await;
            }
            assert_eq!(index, 0);
            Ok(async move {
                ack_finished.notify_one();
                Ok(Confirmation::Ack(None))
            })
        }
    })
    .await;

    assert!(!healthy);
    assert_eq!(results[0], Ok(()));
    assert!(matches!(results[1], Err(BatchPublishError::Unconfirmed(_))));
    assert!(matches!(results[2], Err(BatchPublishError::NotSent(_))));
}

#[tokio::test]
async fn ack_observed_after_the_deadline_is_uncertain() {
    let now = Instant::now();
    let clock = TestClock(watch::channel(now).0);
    let (results, healthy) = publish(&[1], clock.clone(), |_, _| {
        let clock = clock.clone();
        async move {
            Ok(async move {
                clock
                    .0
                    .send_replace(now + PUBLISH_TIMEOUT + std::time::Duration::from_nanos(1));
                Ok(Confirmation::Ack(None))
            })
        }
    })
    .await;
    assert!(!healthy);
    assert_eq!(
        results,
        [Err(BatchPublishError::Unconfirmed(
            "confirmation arrived after deadline".into()
        ))]
    );
}

#[tokio::test]
async fn a_panicking_confirm_is_attributed_to_its_own_index() {
    let now = Instant::now();
    let clock = TestClock(watch::channel(now).0);
    let (results, healthy) = publish(&[1, 2, 3], clock, |index, _| async move {
        Ok(async move {
            assert_ne!(index, 1, "fixture confirm failure");
            Ok(Confirmation::Ack(None))
        })
    })
    .await;
    assert!(!healthy);
    assert!(
        matches!(&results[1], Err(BatchPublishError::Unconfirmed(detail)) if detail.contains("confirm task failed"))
    );
    assert_eq!(results[0], Ok(()));
    assert_eq!(results[2], Ok(()));
}

struct Mixed(usize);

impl Serialize for Mixed {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % 4 == 2 {
            return Err(serde::ser::Error::custom("fixture encode error"));
        }
        serializer.serialize_u64(self.0 as u64)
    }
}

#[tokio::test]
async fn ack_return_nack_and_encode_errors_keep_their_indices_across_chunks() {
    use lapin::message::{BasicReturnMessage, Delivery};

    let clock = TestClock(watch::channel(Instant::now()).0);
    let items: Vec<_> = (0..130).map(Mixed).collect();
    let mut results = Vec::new();
    for chunk in items.chunks(BATCH_SIZE) {
        let (outcomes, healthy) = publish(chunk, clock.clone(), |index, _| async move {
            Ok(async move {
                Ok(match index % 4 {
                    0 => Confirmation::Ack(None),
                    1 => Confirmation::Ack(Some(BasicReturnMessage {
                        delivery: Delivery::mock(
                            1,
                            "exchange".into(),
                            "missing".into(),
                            false,
                            vec![],
                        ),
                        reply_code: 312,
                        reply_text: "NO_ROUTE".into(),
                    })),
                    _ => Confirmation::Nack(None),
                })
            })
        })
        .await;
        assert!(healthy);
        results.extend(outcomes);
    }
    assert_eq!(results.len(), 130);
    for (index, result) in results.into_iter().enumerate() {
        match index % 4 {
            0 => assert_eq!(result, Ok(())),
            2 => assert!(
                matches!(result, Err(BatchPublishError::Encode(_))),
                "{index}: {result:?}"
            ),
            _ => assert!(
                matches!(result, Err(BatchPublishError::Rejected(_))),
                "{index}: {result:?}"
            ),
        }
    }
}

#[tokio::test]
async fn transport_failure_keeps_the_on_time_ack_and_stops_new_publishes() {
    let clock = TestClock(watch::channel(Instant::now()).0);
    let (results, healthy) = publish(&[1, 2, 3], clock, |index, _| async move {
        assert!(index < 2, "publication continued on a failed channel");
        if index == 1 {
            return Err(lapin::ErrorKind::InvalidChannel(1).into());
        }
        Ok(async { Ok(Confirmation::Ack(None)) })
    })
    .await;
    assert!(!healthy);
    assert!(matches!(results[0], Ok(())));
    assert!(matches!(results[1], Err(BatchPublishError::Unconfirmed(_))));
    assert!(matches!(results[2], Err(BatchPublishError::NotSent(_))));
}
