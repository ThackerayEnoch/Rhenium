use crate::shared::{RoleBadgeDto, UserProfileFields};
use rhenium_auth::ts_rs::TS;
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
    pub max_role_rank: u8,
    /// Whether the caller may edit this account under the current permissions and role bindings.
    pub can_update: bool,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct AdminDefaultPasswordDto {
    pub password: String,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdminUserListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub keyword: Option<String>,
}

impl AdminUserListQuery {
    pub fn page_query(&self) -> rhenium_core::PageQuery {
        let defaults = rhenium_core::PageQuery::default();
        rhenium_core::PageQuery {
            page: self.page.unwrap_or(defaults.page),
            page_size: self.page_size.unwrap_or(defaults.page_size),
        }
    }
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

#[derive(Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchImportUsersRequest {
    pub items: Vec<BatchImportUserItem>,
    pub default_expire_at: Option<UtcDateTime>,
    pub need_change_password: Option<bool>,
    pub initial_password_mode: Option<InitialPasswordMode>,
    #[schema(write_only)]
    pub initial_password: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InitialPasswordMode {
    OwnerDefault,
    CustomUniform,
    #[serde(rename = "RANDOM_ALPHANUMERIC_10")]
    RandomAlphanumeric10,
    ManualPerRow,
}

#[derive(Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchImportUserItem {
    pub username: String,
    #[schema(write_only)]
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

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(crate = "rhenium_auth::ts_rs")]
pub struct BatchImportConflictCheckRequest {
    #[schema(min_items = 1, max_items = 2000)]
    pub items: Vec<BatchImportConflictCheckItem>,
}

#[derive(Debug, Clone, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(crate = "rhenium_auth::ts_rs")]
pub struct BatchImportConflictCheckItem {
    pub username: String,
    #[ts(optional = nullable)]
    pub email: Option<String>,
    #[ts(optional = nullable)]
    pub student_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[serde(deny_unknown_fields)]
#[ts(crate = "rhenium_auth::ts_rs")]
pub struct BatchImportConflictCheckResponse {
    pub existing_usernames: Vec<String>,
    pub existing_emails: Vec<String>,
    pub existing_student_nos: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ResetPasswordMode {
    OwnerDefault,
}

#[derive(Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdminUpdateUserRequest {
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub student_no: Option<String>,
    pub profile: Option<UserProfileFields>,
    pub is_disabled: Option<bool>,
    pub expire_at: Option<UtcDateTime>,
    pub clear_expire_at: Option<bool>,
    #[schema(write_only)]
    pub reset_password: Option<String>,
    pub reset_password_mode: Option<ResetPasswordMode>,
}
