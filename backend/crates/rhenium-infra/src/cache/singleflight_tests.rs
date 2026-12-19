use super::*;
use std::time::Duration;

impl FlightTable {
    async fn run_test(
        &self,
        key: String,
        operation: impl Future<Output = AppResult<String>>,
    ) -> AppResult<String> {
        self.run(
            key,
            &FlightWait {
                deadline: Instant::now() + Duration::from_secs(1),
                tag: "test",
                metrics: &CacheMetrics::default(),
            },
            operation,
        )
        .await
    }
}

#[tokio::test]
async fn follower_deadline_does_not_remove_or_cancel_the_slow_leader() {
    let flights = FlightTable::default();
    let metrics = CacheMetrics::default();
    let (complete, pending) = tokio::sync::oneshot::channel();
    let mut leader = std::pin::pin!(flights.run_test("key".to_owned(), async {
        pending.await.unwrap();
        Ok("loaded".to_owned())
    }));
    std::future::poll_fn(|cx| {
        assert!(leader.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    for _ in 0..2 {
        let error = flights
            .run(
                "key".to_owned(),
                &FlightWait {
                    deadline: Instant::now() + Duration::from_millis(10),
                    tag: "test",
                    metrics: &metrics,
                },
                async { panic!("a follower attempted a second load") },
            )
            .await
            .unwrap_err();
        assert!(matches!(error, AppError::Business {
            code: ErrorCode::ServiceUnavailable, message, details: None,
        } if message == "cache service temporarily unavailable"));
    }
    assert_eq!(metrics.snapshot().lock_timeouts, 2);
    complete.send(()).unwrap();
    assert_eq!(leader.await.unwrap(), "loaded");
}

#[tokio::test]
async fn follower_can_poll_after_leader_completes_and_receives_business_details() {
    let flights = FlightTable::default();
    let details = serde_json::json!({"field": "name", "limit": 20});
    let (complete, pending) = tokio::sync::oneshot::channel();
    let mut leader = std::pin::pin!(flights.run_test("key".to_owned(), async {
        pending.await.unwrap();
        Err(AppError::biz_with_details(
            ErrorCode::BadRequest,
            "invalid name",
            details.clone(),
        ))
    }));
    std::future::poll_fn(|cx| {
        assert!(leader.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    let follower = Arc::clone(&flights.flights.lock().unwrap()["key"]);
    let wait = follower.wait();
    complete.send(()).unwrap();
    assert!(leader.await.is_err());

    let result = tokio::time::timeout(Duration::from_secs(1), wait)
        .await
        .expect("completion must remain available to an unpolled follower");
    assert!(matches!(
        result,
        Err(AppError::Business { code: ErrorCode::BadRequest, message, details: Some(actual) })
            if message == "invalid name" && actual == details
    ));
    assert!(flights.flights.lock().unwrap().is_empty());
}

#[tokio::test]
async fn local_singleflight_cleans_completed_and_cancelled_operations() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    let flights = Arc::new(FlightTable::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let completed = flights
        .run_test("completed".to_owned(), {
            let calls = Arc::clone(&calls);
            async move {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok("first result".to_owned())
            }
        })
        .await
        .unwrap();
    assert_eq!(completed, "first result");
    let subsequent = flights
        .run_test("completed".to_owned(), {
            let calls = Arc::clone(&calls);
            async move {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok("subsequent result".to_owned())
            }
        })
        .await
        .unwrap();
    assert_eq!(subsequent, "subsequent result");
    assert_eq!(calls.load(Ordering::Relaxed), 2);

    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let pending = async move {
        let _ = started_tx.send(());
        std::future::pending::<AppResult<String>>().await
    };
    let leader = tokio::spawn({
        let flights = Arc::clone(&flights);
        async move { flights.run_test("cancelled".to_owned(), pending).await }
    });
    started_rx.await.unwrap();
    let mut follower = std::pin::pin!(flights.run_test("cancelled".to_owned(), async {
        panic!("a follower must not start another loader")
    }));
    std::future::poll_fn(|cx| {
        assert!(follower.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    leader.abort();
    assert!(leader.await.unwrap_err().is_cancelled());
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(1), follower)
            .await
            .unwrap(),
        Err(AppError::Business {
            code: ErrorCode::ServiceUnavailable,
            ..
        })
    ));
    let after_cancel = flights
        .run_test("cancelled".to_owned(), async { Ok("retried".to_owned()) })
        .await
        .unwrap();
    assert_eq!(after_cancel, "retried");
}
