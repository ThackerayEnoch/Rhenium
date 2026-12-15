use super::*;

#[tokio::test]
async fn permit_queue_wait_does_not_consume_node_timeout() {
    let mut runtime = MonitorRuntime::new(Vec::new()).unwrap();
    runtime.probe_permits = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
    let held = runtime.probe_permits.acquire().await.unwrap();
    let runtime_for_probe = runtime.clone();
    let probe =
        tokio::spawn(async move { probe_judger(&runtime_for_probe, "file:///invalid").await });
    tokio::time::sleep(Duration::from_millis(2100)).await;
    assert!(!probe.is_finished());
    drop(held);
    assert!(!probe.await.unwrap().reachable);
}

#[tokio::test]
async fn unsupported_schemes_and_missing_hosts_degrade_without_requests() {
    let runtime = MonitorRuntime::new(Vec::new()).unwrap();
    for url in [
        "file:///private/path",
        "ftp://example.invalid/path",
        "http:///",
        "mailto:test@example.invalid",
    ] {
        let node = probe_judger(&runtime, url).await;
        assert!(!node.reachable, "{url}");
        assert_eq!(node.error.as_deref(), Some("judger probe failed"));
    }
}
