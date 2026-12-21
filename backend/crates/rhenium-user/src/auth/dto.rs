use rhenium_core::{UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LoginUserDto {
    pub id: UserId,
    pub username: String,
    pub nickname: String,
    pub roles: Vec<String>,
    pub perms: Vec<String>,
    pub password_initialized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_password_required: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub student_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RegisteredUserDto {
    pub id: UserId,
    pub username: String,
    pub nickname: String,
    pub created_at: UtcDateTime,
}
