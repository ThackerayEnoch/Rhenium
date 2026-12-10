use crate::shared::AuthorSummaryDto;
use rhenium_core::{NoticeId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct NoticeDto {
    pub id: NoticeId,
    pub title: String,
    pub content: String,
    pub author_id: UserId,
    pub author: Option<AuthorSummaryDto>,
    pub is_visible: bool,
    pub is_pinned: bool,
    pub pin_priority: i32,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateNoticeRequest {
    pub title: String,
    pub content: String,
    #[serde(default = "visible_by_default")]
    pub is_visible: bool,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub pin_priority: i32,
}
#[derive(Debug, Deserialize, ToSchema)]
pub struct AdminNoticeQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub keyword: Option<String>,
}
fn visible_by_default() -> bool {
    true
}
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateNoticeRequest {
    pub title: String,
    pub content: String,
    pub is_visible: Option<bool>,
    pub is_pinned: Option<bool>,
    pub pin_priority: Option<i32>,
}
