use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::db::PgPool;
use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::PgExecutor;
use utoipa::ToSchema;

use super::dto::{FeaturePolicy, RegistrationPolicy, SitePublicInfo};
use super::{FEATURES, REGISTRATION};

const SITE_BASIC: &str = "site.basic";

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    AvatarUpload,
    ProfileUpdate,
    Submission,
    IssueFeedback,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FeatureDisabledDetails {
    pub feature: Feature,
}

impl Feature {
    fn flag(self) -> &'static str {
        match self {
            Self::AvatarUpload => "allow_avatar_upload",
            Self::ProfileUpdate => "allow_profile_update",
            Self::Submission => "allow_submission",
            Self::IssueFeedback => "allow_issue_feedback",
        }
    }
}

pub fn is_profile_policy_exempt(roles: &[String]) -> bool {
    roles.iter().any(|role| {
        matches!(
            role.as_str(),
            "sysadmin" | "admin" | "problem_editor" | "teacher"
        )
    })
}

/// Read the requested flag from committed settings before the first business side effect.
pub async fn require_feature<'e>(db: impl PgExecutor<'e>, feature: Feature) -> AppResult<()> {
    let value = load_policy(db, FEATURES).await?;
    if !flag(&value, feature.flag(), true)? {
        return Err(AppError::biz_with_details(
            ErrorCode::FeatureDisabled,
            "该功能当前已关闭",
            serde_json::json!(FeatureDisabledDetails { feature }),
        ));
    }
    Ok(())
}

pub async fn read_registration_policy(pool: &PgPool) -> AppResult<RegistrationPolicy> {
    let value = load_policy(pool, REGISTRATION).await?;
    let defaults = crate::auth::AuthPolicy::default();
    Ok(RegistrationPolicy {
        allow_register: flag(&value, "allow_register", defaults.allow_register)?,
        require_student_no: flag(&value, "require_student_no", defaults.require_student_no)?,
        allow_legacy_login: flag(&value, "allow_legacy_login", defaults.allow_legacy_login)?,
    })
}

pub async fn read_public_site_info(pool: &PgPool) -> AppResult<SitePublicInfo> {
    let value: Option<Value> =
        sqlx::query_scalar("SELECT value FROM system_config WHERE key = $1 AND is_public = TRUE")
            .bind(SITE_BASIC)
            .fetch_optional(pool)
            .await
            .map_err(|_| unavailable())?;
    Ok(parse_public_site_info(value.as_ref()))
}

fn parse_public_site_info(value: Option<&Value>) -> SitePublicInfo {
    let Some(fields) = value.and_then(Value::as_object) else {
        return SitePublicInfo::default();
    };
    let text = |name: &str| {
        fields
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    SitePublicInfo {
        site_name: text("site_name"),
        subtitle: text("subtitle"),
    }
}

pub async fn read_feature_policy(pool: &PgPool) -> AppResult<FeaturePolicy> {
    let value = load_policy(pool, FEATURES).await?;
    Ok(FeaturePolicy {
        allow_avatar_upload: flag(&value, Feature::AvatarUpload.flag(), true)?,
        allow_profile_update: flag(&value, Feature::ProfileUpdate.flag(), true)?,
        allow_submission: flag(&value, Feature::Submission.flag(), true)?,
        allow_issue_feedback: flag(&value, Feature::IssueFeedback.flag(), true)?,
    })
}

async fn load_policy<'e>(db: impl PgExecutor<'e>, key: &str) -> AppResult<Map<String, Value>> {
    let value: Option<Value> = sqlx::query_scalar("SELECT value FROM system_config WHERE key = $1")
        .bind(key)
        .fetch_optional(db)
        .await
        .map_err(|_| unavailable())?;
    match value {
        Some(Value::Object(fields)) => Ok(fields),
        None => Ok(Map::new()),
        Some(_) => Err(unavailable()),
    }
}

fn flag(fields: &Map<String, Value>, name: &str, default: bool) -> AppResult<bool> {
    match fields.get(name) {
        Some(value) => value.as_bool().ok_or_else(unavailable),
        None => Ok(default),
    }
}

fn unavailable() -> AppError {
    AppError::biz(ErrorCode::ServiceUnavailable, "系统策略暂不可用")
}

#[cfg(test)]
mod tests {
    use super::{is_profile_policy_exempt, parse_public_site_info};
    use crate::config::dto::SitePublicInfo;
    use serde_json::json;

    #[test]
    fn profile_exemptions_require_an_explicit_privileged_role() {
        for role in ["sysadmin", "admin", "problem_editor", "teacher"] {
            assert!(is_profile_policy_exempt(&[role.to_owned()]));
        }
        assert!(is_profile_policy_exempt(&["user".into(), "teacher".into()]));
        for role in ["collaborator", "user", "unknown", "Teacher", ""] {
            assert!(!is_profile_policy_exempt(&[role.to_owned()]));
        }
        assert!(!is_profile_policy_exempt(&[]));
    }

    #[test]
    fn public_site_info_trims_valid_strings_and_ignores_blank_or_non_string_values() {
        assert_eq!(parse_public_site_info(None), SitePublicInfo::default());
        assert_eq!(
            parse_public_site_info(Some(&json!({
                "site_name": "  济大评测  ",
                "subtitle": "  欢迎使用 ",
                "footer": "ignored"
            }))),
            SitePublicInfo {
                site_name: Some("济大评测".into()),
                subtitle: Some("欢迎使用".into()),
            }
        );
        assert_eq!(
            parse_public_site_info(Some(&json!({ "site_name": "   ", "subtitle": 123 }))),
            SitePublicInfo::default()
        );
    }
}
