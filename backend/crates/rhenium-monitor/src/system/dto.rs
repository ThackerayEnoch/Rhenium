use rhenium_infra::{metrics::ApiMetricsSnapshot, mq::QueueMetrics, storage::StorageUsageStats};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SystemHealthDto {
    pub postgres: PostgresHealthDto,
    pub redis: RedisHealthDto,
    pub rabbitmq: RabbitHealth,
    pub storage: StorageHealthDto,
    pub judgers: Vec<JudgerNodeHealthDto>,
    pub api: ApiHealthDto,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct PostgresHealthDto {
    pub healthy: bool,
    pub latency_ms: Option<u64>,
    pub active_connections: Option<i64>,
    pub idle_connections: Option<i64>,
    pub total_connections: Option<i64>,
    pub max_connections: Option<i64>,
    pub database_size_bytes: Option<i64>,
    pub xact_commit: Option<i64>,
    pub xact_rollback: Option<i64>,
    pub cache_hit_ratio: Option<f64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct RedisHealthDto {
    pub healthy: bool,
    pub latency_ms: Option<u64>,
    pub redis_version: Option<String>,
    pub uptime_secs: Option<u64>,
    pub connected_clients: Option<u64>,
    pub used_memory_bytes: Option<u64>,
    pub used_memory_human: Option<String>,
    pub maxmemory_bytes: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RabbitHealth {
    pub healthy: bool,
    pub queues: Vec<QueueMetricsDto>,
    pub dlq_messages_total: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct QueueMetricsDto {
    pub name: String,
    pub messages: u32,
    pub consumers: u32,
}
impl From<QueueMetrics> for QueueMetricsDto {
    fn from(value: QueueMetrics) -> Self {
        Self {
            name: value.name,
            messages: value.messages,
            consumers: value.consumers,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct StorageHealthDto {
    pub healthy: bool,
    pub testcases_bytes: u64,
    pub testcases_files: u64,
    pub uploads_bytes: u64,
    pub uploads_files: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct JudgerNodeHealthDto {
    pub name_or_host: String,
    pub reachable: bool,
    pub latency_ms: Option<u64>,
    pub available_sandbox_permits: Option<u64>,
    pub extra_metrics: serde_json::Value,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiHealthDto {
    pub uptime_secs: u64,
    pub db_pool_size: u32,
    pub db_pool_idle: u32,
    pub metrics: MetricsSnapshotDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MetricsSnapshotDto {
    pub total_requests: u64,
    pub status_2xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
    pub timeouts: u64,
    pub requests_5m: u64,
    pub errors_5xx_5m: u64,
    pub timeouts_5m: u64,
    pub latency_buckets: [u64; 4],
}
impl From<ApiMetricsSnapshot> for MetricsSnapshotDto {
    fn from(value: ApiMetricsSnapshot) -> Self {
        Self {
            total_requests: value.total_requests,
            status_2xx: value.status_2xx,
            status_4xx: value.status_4xx,
            status_5xx: value.status_5xx,
            timeouts: value.timeouts,
            requests_5m: value.requests_5m,
            errors_5xx_5m: value.errors_5xx_5m,
            timeouts_5m: value.timeouts_5m,
            latency_buckets: value.latency_buckets,
        }
    }
}
impl From<StorageUsageStats> for StorageHealthDto {
    fn from(value: StorageUsageStats) -> Self {
        Self {
            healthy: true,
            testcases_bytes: value.testcases_bytes,
            testcases_files: value.testcases_files,
            uploads_bytes: value.uploads_bytes,
            uploads_files: value.uploads_files,
            truncated: value.truncated,
        }
    }
}
