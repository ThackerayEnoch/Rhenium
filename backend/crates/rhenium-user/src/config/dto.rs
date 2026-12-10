use rhenium_core::{UserId, UtcDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct SystemConfigDto {
    pub key: String,
    #[schema(value_type = Object)]
    pub value: Value,
    pub description: Option<String>,
    pub is_public: bool,
    pub updated_by: Option<UserId>,
    pub updated_at: UtcDateTime,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSystemConfigRequest {
    #[schema(value_type = Object)]
    pub value: Value,
    pub description: Option<String>,
    pub is_public: Option<bool>,
}

#[derive(ToSchema)]
pub struct PublicSystemConfigResponse {
    pub code: rhenium_core::ErrorCode,
    pub message: String,
    #[schema(value_type = Option<Object>)]
    pub data: Option<Value>,
    pub trace_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SiteBasic {
    pub site_name: String,
    pub subtitle: Option<String>,
    pub footer: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AuthPolicy {
    #[serde(rename = "allow_register")]
    _allow_register: bool,
    #[serde(rename = "require_student_no")]
    _require_student_no: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HomeBanners {
    pub items: Vec<Banner>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Banner {
    pub image_url: String,
    pub link_url: Option<String>,
    #[serde(rename = "title")]
    _title: Option<String>,
}
