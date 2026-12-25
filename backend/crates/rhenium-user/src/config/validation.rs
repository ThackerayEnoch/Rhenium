use rhenium_core::AppResult;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::dto::{FeaturePolicy, HomeBanners, RegistrationPolicy, SiteBasic};
use super::{FEATURES, REGISTRATION};
use crate::shared::validation_error;

pub(super) fn is_managed(key: &str) -> bool {
    matches!(key, "site.basic" | "home.banners" | REGISTRATION | FEATURES)
}

pub(super) fn validate_revision(
    requested: Option<&Value>,
    actual: &str,
    managed: bool,
) -> AppResult<()> {
    let Some(requested) = requested else {
        return if managed {
            Err(validation_error("必须提供配置版本"))
        } else {
            Ok(())
        };
    };
    let value = requested
        .as_str()
        .filter(|text| matches!(text.as_bytes().first(), Some(b'1'..=b'9')))
        .filter(|text| text.bytes().all(|byte| byte.is_ascii_digit()))
        .filter(|text| text.parse::<i64>().is_ok())
        .ok_or_else(|| validation_error("配置版本无效"))?;
    if value != actual {
        return Err(rhenium_core::AppError::biz(
            rhenium_core::ErrorCode::ConfigRevisionConflict,
            "配置版本已变化，请读取后重试",
        ));
    }
    Ok(())
}

fn parse_config<T: DeserializeOwned>(value: &Value) -> AppResult<T> {
    T::deserialize(value).map_err(|_| validation_error("配置项结构无效"))
}

fn http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn safe_url_text(url: &str) -> bool {
    !url.contains('\\')
        && !url
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn contains_nul(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains('\0'),
        Value::Array(items) => items.iter().any(contains_nul),
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| key.contains('\0') || contains_nul(value)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

pub fn validate_system_config_value(key: &str, value: &Value) -> AppResult<()> {
    if contains_nul(value) {
        return Err(validation_error("配置值包含无效字符"));
    }
    match key {
        "site.basic" => {
            let basic: SiteBasic = parse_config(value)?;
            if basic.site_name.trim().is_empty()
                || basic.site_name.chars().count() > 64
                || basic
                    .subtitle
                    .is_some_and(|text| text.chars().count() > 128)
                || basic.footer.is_some_and(|text| text.chars().count() > 512)
            {
                return Err(validation_error("站点基本信息长度无效"));
            }
        }
        REGISTRATION => {
            parse_config::<RegistrationPolicy>(value)?;
        }
        FEATURES => {
            parse_config::<FeaturePolicy>(value)?;
        }
        "home.banners" => {
            let banners: HomeBanners = parse_config(value)?;
            if banners.items.len() > 20
                || banners.items.iter().any(|banner| {
                    let image = &banner.image_url;
                    image.is_empty()
                        || image.chars().count() > 255
                        || !safe_url_text(image)
                        || !(image.starts_with("/api/uploads/site/") || http_url(image))
                        || banner.link_url.as_deref().is_some_and(|link| {
                            !link.is_empty()
                                && (!safe_url_text(link)
                                    || !(http_url(link)
                                        || (link.starts_with('/') && !link.starts_with("//"))))
                        })
                })
            {
                return Err(validation_error("首页横幅数量或地址无效"));
            }
        }
        _ if !value.is_object() => return Err(validation_error("配置值必须是 JSON 对象")),
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhenium_core::{AppError, ErrorCode};
    use serde_json::json;

    #[test]
    fn footer_counts_characters_and_rejects_nul() {
        let link = "[Rhenium](https://example.test/project)";
        let footer = |length: usize| format!("{}{link}", "链".repeat(length - link.len()));
        let validate = |footer: String| {
            validate_system_config_value(
                "site.basic",
                &json!({"site_name": "OJ", "footer": footer}),
            )
        };
        for length in 257..=512 {
            assert!(validate(footer(length)).is_ok(), "{length} characters");
        }
        for invalid in [footer(513), format!("{link}\0")] {
            assert!(matches!(
                validate(invalid),
                Err(AppError::Business {
                    code: ErrorCode::ValidationFailed,
                    ..
                })
            ));
        }
    }
}
