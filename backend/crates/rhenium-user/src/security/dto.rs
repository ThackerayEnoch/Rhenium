use crate::ip_policy::{IpMode, IpScope};
use rhenium_core::{UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OnlineUserDto {
    pub user_id: UserId,
    pub username: String,
    pub nickname: String,
    pub roles: Vec<String>,
    pub login_ip: Option<String>,
    pub login_at: Option<UtcDateTime>,
    pub expires_at: UtcDateTime,
    pub ttl_secs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OnlineUsersPageDto {
    pub items: Vec<OnlineUserDto>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub total_pages: u32,
    pub online_admin_count: i64,
    pub token_ttl_secs: i64,
}

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginLogQuery {
    pub cursor: Option<i64>,
    pub size: Option<u32>,
    pub username: Option<String>,
    pub ip: Option<String>,
    pub is_success: Option<bool>,
}

impl LoginLogQuery {
    pub fn cursor_query(&self) -> rhenium_core::CursorPageQuery {
        let defaults = rhenium_core::CursorPageQuery::default();
        rhenium_core::CursorPageQuery {
            cursor: self.cursor,
            size: self.size.unwrap_or(defaults.size),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct LoginLogDto {
    pub id: i64,
    pub user_id: Option<UserId>,
    pub username: String,
    pub ip: String,
    pub is_success: bool,
    pub failure_reason: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: UtcDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LoginLogStatsDto {
    pub success_count: u64,
    pub failure_count: u64,
    pub total_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IpStrategyDto {
    pub ipv4_mode: crate::ip_policy::IpMode,
    pub ipv6_mode: crate::ip_policy::IpMode,
    pub ip_scope: crate::ip_policy::IpScope,
    pub is_enabled: bool,
    pub remark: Option<String>,
    pub expire_at: Option<UtcDateTime>,
    pub whitelist: Vec<String>,
    pub updated_at: Option<UtcDateTime>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpsertUserIpStrategyRequest {
    pub ipv4_mode: IpMode,
    pub ipv6_mode: IpMode,
    pub ip_scope: IpScope,
    pub is_enabled: bool,
    pub remark: Option<String>,
    pub expire_at: Option<UtcDateTime>,
    pub whitelist: Vec<String>,
    pub create_only: Option<bool>,
    pub expected_updated_at: Option<UtcDateTime>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IpStrategyStatus {
    Enabled,
    Disabled,
    Expired,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IpStrategyListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub keyword: Option<String>,
    pub status: Option<IpStrategyStatus>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IpStrategyListItemDto {
    pub user_id: UserId,
    pub username: String,
    pub nickname: String,
    pub ipv4_mode: IpMode,
    pub ipv6_mode: IpMode,
    pub ip_scope: IpScope,
    pub is_enabled: bool,
    pub status: IpStrategyStatus,
    pub remark: Option<String>,
    pub expire_at: Option<UtcDateTime>,
    pub updated_at: UtcDateTime,
    pub ipv4_cidr_count: i64,
    pub ipv6_cidr_count: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchIpStrategyImportRequest {
    pub items: Vec<BatchIpStrategyImportItem>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchIpStrategyImportItem {
    pub username: String,
    pub ipv4_mode: IpMode,
    pub ipv6_mode: IpMode,
    pub ip_scope: IpScope,
    pub is_enabled: bool,
    pub remark: Option<String>,
    pub expire_at: Option<UtcDateTime>,
    pub whitelist: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchIpStrategyParsedItemDto {
    pub username: String,
    pub user_id: Option<UserId>,
    pub ipv4_mode: IpMode,
    pub ipv6_mode: IpMode,
    pub ip_scope: IpScope,
    pub is_enabled: bool,
    pub remark: Option<String>,
    pub expire_at: Option<UtcDateTime>,
    pub whitelist: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchIpStrategyParseResponse {
    pub valid_count: usize,
    pub error_count: usize,
    pub items: Vec<BatchIpStrategyParsedItemDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchIpStrategyImportResponse {
    pub imported_count: usize,
}

#[derive(Debug, Clone, serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OnlineUsersQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

impl OnlineUsersQuery {
    pub fn page_query(&self) -> rhenium_core::PageQuery {
        let defaults = rhenium_core::PageQuery::default();
        rhenium_core::PageQuery {
            page: self.page.unwrap_or(defaults.page),
            page_size: self.page_size.unwrap_or(defaults.page_size),
        }
    }
}
