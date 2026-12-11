use rhenium_core::{ContestId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
pub struct SaveContestAnnouncementRequest {
    pub title: String,
    pub content: String,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ContestAnnouncementDto {
    pub id: i64,
    pub contest_id: ContestId,
    pub author_id: UserId,
    pub title: String,
    pub content: String,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}
