use super::dto::*;
use crate::{ok, MonitorRuntime};
use axum::extract::{FromRef, State};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppError, AppResult};
use rhenium_infra::{
    cache::CacheClient,
    db::PgPool,
    metrics::ApiMetrics,
    mq::{topology, MqClient},
    storage::StoragePaths,
};
use std::time::{Duration, Instant};

#[utoipa::path(get, path="/api/admin/monitor/system", operation_id="monitor_system_health", tag="monitor", security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200, body=ApiResponse<SystemHealthDto>)))]
pub async fn handler<S>(
    State(runtime): State<MonitorRuntime>,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(mq): State<MqClient>,
    State(storage): State<StoragePaths>,
    State(metrics): State<ApiMetrics>,
    _user: CurrentUser,
) -> AppResult<axum::Json<ApiResponse<SystemHealthDto>>>
where
    S: Clone + Send + Sync + 'static,
    MonitorRuntime: FromRef<S>,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    MqClient: FromRef<S>,
    StoragePaths: FromRef<S>,
    ApiMetrics: FromRef<S>,
{
    Ok(ok(
        load(&runtime, &pool, &cache, &mq, storage, &metrics).await?
    ))
}

pub async fn load(
    runtime: &MonitorRuntime,
    pool: &PgPool,
    cache: &CacheClient,
    mq: &MqClient,
    storage: StoragePaths,
    metrics: &ApiMetrics,
) -> AppResult<SystemHealthDto> {
    Ok(runtime
        .system_cache
        .get_with((), async {
            let (postgres, redis, rabbitmq, storage, judgers) = tokio::join!(
                probe_postgres(pool),
                probe_redis(cache),
                probe_mq(mq),
                probe_storage(runtime, storage),
                probe_judgers(runtime)
            );
            let snapshot = metrics.snapshot();
            SystemHealthDto {
                postgres,
                redis,
                rabbitmq,
                storage,
                judgers,
                api: ApiHealthDto {
                    uptime_secs: snapshot.uptime_secs,
                    db_pool_size: pool.size(),
                    db_pool_idle: pool.num_idle() as u32,
                    metrics: snapshot.into(),
                },
            }
        })
        .await)
}

async fn probe_storage(runtime: &MonitorRuntime, storage: StoragePaths) -> StorageHealthDto {
    runtime
        .storage_cache
        .get_with((), async move {
            match tokio::task::spawn_blocking(move || storage.measure_usage()).await {
                Ok(stats) => stats.into(),
                Err(_) => StorageHealthDto::default(),
            }
        })
        .await
}

async fn probe_postgres(pool: &PgPool) -> PostgresHealthDto {
    let started = Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(3), async {
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool).await?;
        let latency = started.elapsed().as_millis() as u64;
        let (active, idle, total): (i64, i64, i64) = sqlx::query_as(
            "SELECT COUNT(*) FILTER (WHERE state='active'), COUNT(*) FILTER (WHERE state='idle'), COUNT(*)
             FROM pg_stat_activity WHERE datname=current_database()"
        ).fetch_one(pool).await?;
        let maximum: String = sqlx::query_scalar("SHOW max_connections").fetch_one(pool).await?;
        let size: i64 = sqlx::query_scalar("SELECT pg_database_size(current_database())").fetch_one(pool).await?;
        let (commits, rollbacks, ratio): (i64, i64, Option<f64>) = sqlx::query_as(
            "SELECT xact_commit,xact_rollback,
             blks_hit::float8/NULLIF(blks_hit::float8+blks_read::float8,0)
             FROM pg_stat_database WHERE datname=current_database()"
        ).fetch_one(pool).await?;
        Ok::<_, sqlx::Error>(PostgresHealthDto {
            healthy: true,
            latency_ms: Some(latency),
            active_connections: Some(active),
            idle_connections: Some(idle),
            total_connections: Some(total),
            max_connections: maximum.parse().ok(),
            database_size_bytes: Some(size),
            xact_commit: Some(commits),
            xact_rollback: Some(rollbacks),
            cache_hit_ratio: ratio,
            error: None,
        })
    }).await;
    match result {
        Ok(Ok(dto)) => dto,
        _ => PostgresHealthDto {
            error: Some("postgres probe failed".to_owned()),
            ..Default::default()
        },
    }
}

async fn probe_redis(cache: &CacheClient) -> RedisHealthDto {
    let started = Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(3), async {
        cache.ping().await?;
        let latency = started.elapsed().as_millis() as u64;
        let raw = cache
            .redis_info_sections(&["server", "memory", "clients"])
            .await?;
        let mut dto = parse_redis_info(&raw);
        dto.healthy = true;
        dto.latency_ms = Some(latency);
        Ok::<_, AppError>(dto)
    })
    .await;
    match result {
        Ok(Ok(dto)) => dto,
        _ => RedisHealthDto {
            error: Some("redis probe failed".to_owned()),
            ..Default::default()
        },
    }
}

pub fn parse_redis_info(raw: &str) -> RedisHealthDto {
    let mut dto = RedisHealthDto::default();
    for line in raw.lines().filter(|line| !line.starts_with('#')) {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key {
            "redis_version" => dto.redis_version = Some(value.chars().take(64).collect()),
            "uptime_in_seconds" => dto.uptime_secs = value.parse().ok(),
            "connected_clients" => dto.connected_clients = value.parse().ok(),
            "used_memory" => dto.used_memory_bytes = value.parse().ok(),
            "used_memory_human" => dto.used_memory_human = Some(value.chars().take(64).collect()),
            "maxmemory" => dto.maxmemory_bytes = value.parse().ok(),
            _ => {}
        }
    }
    dto
}

pub(crate) async fn probe_mq(mq: &MqClient) -> RabbitHealth {
    let queues = [
        topology::JUDGE_TASK_QUEUE,
        topology::JUDGE_RESULT_QUEUE,
        topology::JUDGE_TASK_DLQ,
        topology::JUDGE_RESULT_DLQ,
    ];
    match mq.inspect_queues(&queues).await {
        Ok(items) => RabbitHealth {
            healthy: true,
            dlq_messages_total: items
                .iter()
                .filter(|q| q.name.ends_with(".dlq"))
                .map(|q| u64::from(q.messages))
                .sum(),
            queues: items.into_iter().map(Into::into).collect(),
            error: None,
        },
        Err(_) => RabbitHealth {
            healthy: false,
            queues: Vec::new(),
            dlq_messages_total: 0,
            error: Some("rabbitmq probe failed".to_owned()),
        },
    }
}

pub(crate) async fn probe_judgers(runtime: &MonitorRuntime) -> Vec<JudgerNodeHealthDto> {
    let mut tasks = tokio::task::JoinSet::new();
    for (index, url) in runtime.judger_urls.iter().cloned().enumerate() {
        let runtime = runtime.clone();
        tasks.spawn(async move { (index, probe_judger(&runtime, &url).await) });
    }
    let mut results = Vec::with_capacity(tasks.len());
    while let Some(result) = tasks.join_next().await {
        if let Ok(value) = result {
            results.push(value);
        }
    }
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, dto)| dto).collect()
}

pub fn judger_label(raw: &str) -> String {
    reqwest::Url::parse(raw)
        .ok()
        .and_then(|url| {
            url.host_str().map(|host| match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            })
        })
        .unwrap_or_else(|| "judger".to_owned())
}

pub fn parse_judger_metrics(value: &serde_json::Value) -> (Option<u64>, serde_json::Value) {
    let value = value.get("data").filter(|v| v.is_object()).unwrap_or(value);
    let permits = value
        .get("available_sandbox_permits")
        .and_then(serde_json::Value::as_u64);
    let mut extra = serde_json::Map::new();
    for key in [
        "max_concurrency",
        "cpu_percent",
        "memory_used_mb",
        "uptime_secs",
        "active_tasks",
    ] {
        if let Some(number) = value.get(key).filter(|v| v.is_number()) {
            extra.insert(key.to_owned(), number.clone());
        }
    }
    if let Some(reachable) = value.get("go_judge_reachable").filter(|v| v.is_boolean()) {
        extra.insert("go_judge_reachable".to_owned(), reachable.clone());
    }
    (permits, serde_json::Value::Object(extra))
}

pub async fn probe_judger(runtime: &MonitorRuntime, raw: &str) -> JudgerNodeHealthDto {
    let permit = runtime.probe_permits.acquire().await;
    let started = Instant::now();
    let result = async {
        let _permit = permit.map_err(|_| ())?;
        let mut base = reqwest::Url::parse(raw).map_err(|_| ())?;
        if !matches!(base.scheme(), "http" | "https") || base.host().is_none() {
            return Err(());
        }
        base.set_username("").map_err(|_| ())?;
        base.set_password(None).map_err(|_| ())?;
        base.set_query(None);
        base.set_fragment(None);
        let path = base.path().trim_end_matches('/').to_owned();
        let mut health = base.clone();
        health.set_path(&format!("{path}/health"));
        base.set_path(&format!("{path}/metrics/system"));
        let (health, metrics) = tokio::join!(
            runtime.http.get(health).send(),
            runtime.http.get(base).send()
        );
        if !health.map_err(|_| ())?.status().is_success() {
            return Err(());
        }
        let mut response = metrics.map_err(|_| ())?;
        if !response.status().is_success() {
            return Err(());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
            if body.len() + chunk.len() > 65_536 {
                return Err(());
            }
            body.extend_from_slice(&chunk);
        }
        let value =
            serde_json::from_slice::<serde_json::Value>(&body).unwrap_or(serde_json::Value::Null);
        Ok(parse_judger_metrics(&value))
    };
    match tokio::time::timeout(Duration::from_secs(2), result).await {
        Ok(Ok((permits, extra))) => JudgerNodeHealthDto {
            name_or_host: judger_label(raw),
            reachable: true,
            latency_ms: Some(started.elapsed().as_millis() as u64),
            available_sandbox_permits: permits,
            extra_metrics: extra,
            error: None,
        },
        _ => JudgerNodeHealthDto {
            name_or_host: judger_label(raw),
            reachable: false,
            latency_ms: None,
            available_sandbox_permits: None,
            extra_metrics: serde_json::json!({}),
            error: Some("judger probe failed".to_owned()),
        },
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
