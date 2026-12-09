use crate::shared::{RoleBadgeDto, UserProfileFields};
use rhenium_core::{UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminUserDto {
    pub id: UserId,
    pub username: String,
    pub nickname: String,
    pub email: Option<String>,
    pub student_no: Option<String>,
    pub avatar_url: Option<String>,
    pub profile: UserProfileFields,
    pub password_initialized: bool,
    pub is_disabled: bool,
    pub expire_at: Option<UtcDateTime>,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
    pub last_login_at: Option<UtcDateTime>,
    pub roles: Vec<RoleBadgeDto>,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdminUserListQuery {
    #[serde(flatten)]
    pub page: rhenium_core::PageQuery,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdminCreateUserRequest {
    pub username: String,
    pub password: String,
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub student_no: Option<String>,
    pub profile: Option<UserProfileFields>,
    pub expire_at: Option<UtcDateTime>,
    pub need_change_password: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchImportUsersRequest {
    pub items: Vec<BatchImportUserItem>,
    pub default_expire_at: Option<UtcDateTime>,
    pub need_change_password: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchImportUserItem {
    pub username: String,
    pub password: Option<String>,
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub student_no: Option<String>,
    pub profile: Option<UserProfileFields>,
    pub expire_at: Option<UtcDateTime>,
    pub need_change_password: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchImportedUserItemDto {
    pub user: AdminUserDto,
    pub generated_password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchImportUsersResponse {
    pub created_count: usize,
    pub items: Vec<BatchImportedUserItemDto>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdminUpdateUserRequest {
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub student_no: Option<String>,
    pub profile: Option<UserProfileFields>,
    pub is_disabled: Option<bool>,
    pub expire_at: Option<UtcDateTime>,
    pub clear_expire_at: Option<bool>,
    pub reset_password: Option<String>,
}
