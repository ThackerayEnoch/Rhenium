use crate::shared::AuthorSummaryDto;
use rhenium_core::{IssueId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct IssueTagDto {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IssueDto {
    pub id: IssueId,
    pub user_id: UserId,
    pub title: String,
    pub description: Option<String>,
    pub status: i16,
    pub is_visible: bool,
    pub priority: i16,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
    pub author: AuthorSummaryDto,
    pub tags: Vec<IssueTagDto>,
    pub comment_count: i64,
}
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateIssueRequest {
    pub title: String,
    pub description: Option<String>,
    pub priority: Option<i16>,
    pub is_visible: Option<bool>,
    pub tag_ids: Option<Vec<i64>>,
}
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateIssueRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<i16>,
    pub is_visible: Option<bool>,
    pub priority: Option<i16>,
    pub tag_ids: Option<Vec<i64>>,
}
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCommentRequest {
    pub content: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueEditRole {
    Manager,
    Owner,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct IssueListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub status: Option<i16>,
    pub priority: Option<i16>,
    pub tag_id: Option<i64>,
    pub keyword: Option<String>,
    pub mine: Option<bool>,
    pub exclude_closed: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct IssueCommentDto {
    pub id: i64,
    pub issue_id: IssueId,
    pub user_id: UserId,
    pub content: String,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IssueDetailDto {
    #[serde(flatten)]
    pub issue: IssueDto,
    pub comments: Vec<IssueCommentDto>,
}
