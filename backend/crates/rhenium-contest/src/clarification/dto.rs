use rhenium_core::{ContestId, ProblemId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ClarificationsQuery {
    pub status: Option<i16>,
    pub problem_seq: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateClarificationRequest {
    pub title: String,
    pub content: String,
    pub problem_seq: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReplyClarificationRequest {
    pub content: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetClarificationStatusRequest {
    pub status: i16,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ClarificationThreadDto {
    pub id: i64,
    pub contest_id: ContestId,
    pub user_id: UserId,
    pub username: Option<String>,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
    pub student_no: Option<String>,
    pub problem_id: Option<ProblemId>,
    pub problem_display_seq: Option<i32>,
    pub problem_title: Option<String>,
    pub title: String,
    pub status: i16,
    pub admin_unread_count: i32,
    pub user_unread_count: i32,
    pub last_replied_by: Option<UserId>,
    pub last_message_at: UtcDateTime,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ClarificationMessageDto {
    pub id: i64,
    pub thread_id: i64,
    pub sender_id: UserId,
    pub sender_username: Option<String>,
    pub sender_nickname: Option<String>,
    pub sender_avatar_url: Option<String>,
    pub is_from_admin: bool,
    pub content: String,
    pub created_at: UtcDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClarificationDetailDto {
    pub thread: ClarificationThreadDto,
    pub messages: Vec<ClarificationMessageDto>,
}
