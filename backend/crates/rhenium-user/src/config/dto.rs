use rhenium_core::{UserId, UtcDateTime};
use serde::{Deserialize, Deserializer, Serialize};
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
    /// Canonical positive decimal revision issued for this configuration key.
    #[schema(example = "1", pattern = "^[1-9][0-9]{0,18}$")]
    pub revision: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfigWriteReceipt {
    pub key: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum ConfigUpdateResult {
    Readable(SystemConfigDto),
    WriteOnly(ConfigWriteReceipt),
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSystemConfigRequest {
    #[schema(value_type = Object)]
    pub value: Value,
    pub description: Option<String>,
    pub is_public: Option<bool>,
    /// Required for the four managed keys. Use the exact revision returned by an authorized read.
    /// A supplied revision is a positive decimal string within the signed 64-bit range.
    #[serde(default, deserialize_with = "revision_if_present")]
    #[schema(value_type = String, required = false, example = "1", pattern = "^[1-9][0-9]{0,18}$")]
    pub expected_revision: Option<Value>,
}

fn revision_if_present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

#[derive(ToSchema)]
pub struct PublicSystemConfigResponse {
    pub code: rhenium_core::ErrorCode,
    pub message: String,
    #[schema(value_type = Option<Object>)]
    pub data: Option<Value>,
    pub trace_id: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SiteBasic {
    pub site_name: String,
    pub subtitle: Option<String>,
    pub footer: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SitePublicInfo {
    pub site_name: Option<String>,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegistrationPolicy {
    pub allow_register: bool,
    pub require_student_no: bool,
    #[serde(default)]
    #[schema(required = true)]
    pub allow_legacy_login: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FeaturePolicy {
    pub allow_avatar_upload: bool,
    pub allow_profile_update: bool,
    pub allow_submission: bool,
    pub allow_issue_feedback: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HomeBanners {
    pub items: Vec<Banner>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Banner {
    pub image_url: String,
    pub link_url: Option<String>,
    #[serde(rename = "title")]
    _title: Option<String>,
}
