use crate::shared::{RoleBadgeDto, UserProfileFields, UserStatsDto};
use rhenium_core::{UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    pub old_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FirstPasswordRequest {
    pub new_password: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMyProfileRequest {
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub profile: Option<UserProfileFields>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CurrentUserDto {
    pub id: UserId,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub student_no: Option<String>,
    pub avatar_url: Option<String>,
    pub profile: UserProfileFields,
    pub password_initialized: bool,
    pub expire_at: Option<UtcDateTime>,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
    pub roles: Vec<RoleBadgeDto>,
    pub perms: Vec<String>,
    pub stats: UserStatsDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicUserProfileDto {
    pub id: UserId,
    pub username: String,
    pub nickname: String,
    pub avatar_url: Option<String>,
    pub profile: UserProfileFields,
    pub roles: Vec<RoleBadgeDto>,
    pub stats: UserStatsDto,
    pub created_at: UtcDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UserRankItemDto {
    pub rank: u64,
    pub id: UserId,
    pub username: String,
    pub nickname: String,
    pub avatar_url: Option<String>,
    pub roles: Vec<RoleBadgeDto>,
    pub solved_count: i32,
    pub submission_count: i32,
    pub ac_count: i32,
    pub last_solved_at: Option<UtcDateTime>,
}
