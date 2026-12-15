use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct SystemErrorLogSummaryDto {
    pub id: i64,
    pub service: String,
    pub level: String,
    pub trace_id: Option<String>,
    pub error_code: Option<String>,
    pub message: String,
    pub is_resolved: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct SystemErrorLogDetailDto {
    pub id: i64,
    pub service: String,
    pub level: String,
    pub trace_id: Option<String>,
    pub error_code: Option<String>,
    pub message: String,
    pub detail: Option<String>,
    pub context: serde_json::Value,
    pub is_resolved: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ErrorLogListDto {
    pub items: Vec<SystemErrorLogSummaryDto>,
    pub next_cursor: Option<i64>,
    pub has_more: bool,
    pub unresolved_count: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ResolveErrorLogRequest {
    pub is_resolved: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ResolveErrorLogBatchRequest {
    pub is_resolved: Option<bool>,
    pub ids: Option<Vec<i64>>,
    pub service: Option<String>,
    pub level: Option<String>,
    pub error_code: Option<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub before: Option<OffsetDateTime>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ResolveErrorLogBatchResponse {
    pub affected_count: u64,
}
