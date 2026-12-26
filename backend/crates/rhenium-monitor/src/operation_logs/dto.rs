use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct OperationLogDto {
    pub id: i64,
    pub user_id: rhenium_core::UserId,
    pub username: Option<String>,
    pub nickname: Option<String>,
    pub op_type: String,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    #[sqlx(default)]
    pub target_label: Option<String>,
    pub summary: Option<String>,
    pub detail: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub is_success: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}
