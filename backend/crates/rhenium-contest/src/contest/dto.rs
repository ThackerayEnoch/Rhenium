use rhenium_core::{ContestId, ProblemId, UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{ContestAccessMode, ContestPhase};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContestHallQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub keyword: Option<String>,
    pub phase: Option<ContestPhase>,
    pub access_mode: Option<ContestAccessMode>,
    pub joined: Option<bool>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AdminContestScope {
    Mine,
    All,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminContestQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub keyword: Option<String>,
    pub phase: Option<ContestPhase>,
    pub access_mode: Option<ContestAccessMode>,
    pub is_visible: Option<bool>,
    pub scope: Option<AdminContestScope>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestListItemDto {
    pub id: ContestId,
    pub creator_id: UserId,
    pub creator_username: String,
    pub creator_nickname: String,
    pub title: String,
    pub access_mode: ContestAccessMode,
    pub is_visible: bool,
    pub start_time: UtcDateTime,
    pub end_time: UtcDateTime,
    pub updated_at: UtcDateTime,
    pub phase: ContestPhase,
    pub has_password: bool,
    pub is_registered: bool,
    pub participant_count: i64,
    pub problem_count: i64,
    pub solved_count: i64,
    pub can_manage: bool,
    pub can_edit_core: bool,
    pub server_time: UtcDateTime,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ContestLanguageDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub starter_code: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestOverviewDto {
    #[serde(flatten)]
    pub contest: ContestListItemDto,
    pub description: Option<String>,
    pub languages: Vec<ContestLanguageDto>,
    pub can_join: bool,
    pub open_case_result: bool,
    pub code_share: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminContestDetailDto {
    #[serde(flatten)]
    pub contest: ContestListItemDto,
    pub description: Option<String>,
    pub problems: Vec<ContestLineupEntry>,
    pub language_ids: Vec<i64>,
    pub collaborators: Vec<ContestUserDto>,
    pub hide_admin_in_rank: bool,
    pub open_case_result: bool,
    pub code_share: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct ContestLineupEntry {
    pub problem_id: ProblemId,
    pub display_seq: i32,
    pub time_limit_ms: Option<i32>,
    pub memory_limit_mb: Option<i32>,
    pub stack_limit_mb: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SaveContestRequest {
    pub title: String,
    pub description: Option<String>,
    #[schema(value_type = ContestAccessMode)]
    pub access_mode: String,
    pub password: Option<String>,
    #[serde(default = "default_true")]
    pub is_visible: bool,
    #[serde(default = "default_true")]
    pub hide_admin_in_rank: bool,
    #[serde(default)]
    pub open_case_result: bool,
    #[serde(default)]
    pub code_share: bool,
    pub start_time: UtcDateTime,
    pub end_time: UtcDateTime,
    pub language_ids: Vec<i64>,
    pub problems: Vec<ContestLineupEntry>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateContestRequest {
    #[serde(flatten)]
    pub contest: SaveContestRequest,
    #[serde(default)]
    pub collaborator_ids: Vec<UserId>,
    #[serde(default)]
    pub participant_ids: Vec<UserId>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestCreatedDto {
    pub id: ContestId,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct JoinContestRequest {
    pub password: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ContestUsersRequest {
    pub user_ids: Vec<UserId>,
}

#[derive(Debug, Serialize, ToSchema, sqlx::FromRow)]
pub struct ContestUserDto {
    pub user_id: UserId,
    pub username: String,
    pub nickname: String,
    pub student_no: Option<String>,
    pub is_disabled: bool,
    pub is_expired: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveContestUsersRequest {
    #[serde(default)]
    pub usernames: Vec<String>,
    #[serde(default)]
    pub student_nos: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResolveContestUsersDto {
    pub matched: Vec<ContestUserDto>,
    pub unmatched_usernames: Vec<String>,
    pub unmatched_student_nos: Vec<String>,
}
