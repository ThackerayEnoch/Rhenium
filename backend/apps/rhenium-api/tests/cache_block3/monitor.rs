use super::*;
use crate::catalog::shared_keys;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

pub(super) const PATH: &str = "/api/admin/monitor/overview?tz_offset_mins=480";

pub(super) async fn run(fixture: &mut Fixture) -> TestResult {
    let a_probe = Probe::start(true).await?;
    let b_probe = Probe::start(false).await?;
    let a = fixture.start_node("monitor-a", true, &a_probe.base).await?;
    let b = fixture.start_node("monitor-b", true, &b_probe.base).await?;
    let admin = admin(fixture, &a).await?;
    let outcomes = burst(16, |index| {
        let left = index % 2 == 0;
        let base = if left { &a.base } else { &b.base }.clone();
        let admin = admin.clone();
        async move {
            let response = get(&admin, &base, PATH).await?;
            assert_eq!(
                response["data"]["summary"]["online_judgers"],
                u32::from(left)
            );
            assert_eq!(response["data"]["summary"]["total_judgers"], 1);
            Ok(response)
        }
    })
    .await?;
    let trend = &outcomes[0]["data"]["hourly_trend"];
    assert_eq!(trend.as_array().ok_or("missing hourly trend")?.len(), 24);
    for outcome in &outcomes {
        assert_eq!(&outcome["data"]["hourly_trend"], trend);
    }
    assert_loaders(&[&a, &b], "mon_ov:tz480:", 1).await?;
    assert_eq!(a_probe.hits.load(Ordering::Relaxed), 16);
    assert_eq!(b_probe.hits.load(Ordering::Relaxed), 16);

    let keys = shared_keys(fixture, "mon_ov:tz480:").await?;
    assert_eq!(keys.len(), 1);
    let mut conn = fixture.redis().await?;
    let ttl: i64 = redis::cmd("PTTL")
        .arg(&keys[0])
        .query_async(&mut conn)
        .await?;
    assert!((1..=3_000).contains(&ttl), "{ttl}");
    let raw: String = redis::cmd("GET")
        .arg(&keys[0])
        .query_async(&mut conn)
        .await?;
    let cache: Value = serde_json::from_str(&raw)?;
    let (_, midnight) =
        rhenium_monitor::overview::service::today_window(time::OffsetDateTime::now_utc(), 480)?;
    assert_eq!(cache["valid_until_ms"], midnight.unix_timestamp() * 1_000);
    for count in ["total_judgers", "online_judgers"] {
        assert!(cache["entry"]["value"]["summary"].get(count).is_none());
    }

    rejected(
        admin.get(format!(
            "{}/api/admin/monitor/overview?tz_offset_mins=900",
            b.base
        )),
        StatusCode::BAD_REQUEST,
        "VALIDATION_FAILED",
    )
    .await?;

    let data = crate::catalog::Catalog::create(fixture, &a, &admin, &[]).await?;
    crate::judge::add_case(&admin, &a, data.problem, 0).await?;
    crate::judge::submit_and_receive(fixture, &admin, &a, &data, None).await?;
    live_midnight(fixture, &a, &b, &admin).await
}

async fn live_midnight(fixture: &Fixture, a: &Node, b: &Node, admin: &Client) -> TestResult {
    let now = time::OffsetDateTime::now_utc();
    let next_minute = now.unix_timestamp().div_euclid(60) + 1;
    let midnight_minute = if now.second() >= 55 {
        next_minute + 1
    } else {
        next_minute
    };
    let midnight = time::OffsetDateTime::from_unix_timestamp(midnight_minute * 60)?;
    let offset = i16::try_from((720 - midnight_minute.rem_euclid(1440)).rem_euclid(1440) - 720)?;
    let path = format!("/api/admin/monitor/overview?tz_offset_mins={offset}");
    let warm_at = midnight - time::Duration::milliseconds(1500);
    wait_until(warm_at).await;
    let (before_a, before_b) =
        tokio::try_join!(get(admin, &a.base, &path), get(admin, &b.base, &path),)?;
    assert_eq!(before_a["data"]["summary"]["today_submissions"], 1);
    assert_eq!(before_b["data"]["summary"]["today_submissions"], 1);
    let keys = shared_keys(fixture, &format!("mon_ov:tz{offset}:")).await?;
    assert_eq!(keys.len(), 1);
    let mut conn = fixture.redis().await?;
    let ttl: i64 = redis::cmd("PTTL")
        .arg(&keys[0])
        .query_async(&mut conn)
        .await?;
    assert!(
        (1..=1500).contains(&ttl),
        "midnight-bounded Redis TTL was {ttl}"
    );

    wait_until(midnight + time::Duration::milliseconds(20)).await;
    let (after_a, after_b) =
        tokio::try_join!(get(admin, &a.base, &path), get(admin, &b.base, &path),)?;
    assert_eq!(after_a["data"]["summary"]["today_submissions"], 0);
    assert_eq!(after_b["data"]["summary"]["today_submissions"], 0);
    assert_eq!(after_a["data"]["summary"]["total_submissions"], 1);
    let keys_after = shared_keys(fixture, &format!("mon_ov:tz{offset}:")).await?;
    assert_eq!(keys_after.len(), 1);
    assert_ne!(keys, keys_after);
    Ok(())
}

async fn wait_until(target: time::OffsetDateTime) {
    if let Ok(delay) = Duration::try_from(target - time::OffsetDateTime::now_utc()) {
        tokio::time::sleep(delay).await;
    }
}

struct Probe {
    base: String,
    hits: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Probe {
    async fn start(healthy: bool) -> TestResult<Self> {
        use axum::{routing::get, Router};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}", listener.local_addr()?);
        let hits = Arc::new(AtomicUsize::new(0));
        let health_hits = Arc::clone(&hits);
        let metrics_hits = Arc::clone(&hits);
        let routes = Router::new()
            .route(
                "/health",
                get(move || async move {
                    health_hits.fetch_add(1, Ordering::Relaxed);
                    if healthy {
                        StatusCode::OK
                    } else {
                        StatusCode::SERVICE_UNAVAILABLE
                    }
                }),
            )
            .route(
                "/metrics/system",
                get(move || async move {
                    metrics_hits.fetch_add(1, Ordering::Relaxed);
                    axum::Json(json!({"available_sandbox_permits": 1}))
                }),
            );
        let task = tokio::spawn(async move { axum::serve(listener, routes).await });
        Ok(Self { base, hits, task })
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.task.abort();
    }
}
