use rand::{rngs::OsRng, seq::SliceRandom};
use rhenium_auth::{validate_strong_password_with_policy, PasswordPolicyConfig};
use rhenium_core::{AppError, AppResult, ErrorCode};
use std::sync::Arc;

use super::dto::{BatchImportUsersRequest, InitialPasswordMode};
use crate::shared::{reject_reserved_password, validation_error};

#[derive(Clone, Default)]
pub struct FixedInitialPassword(Option<Arc<str>>);

impl FixedInitialPassword {
    pub fn configured(value: Option<String>, policy: PasswordPolicyConfig) -> Self {
        Self(
            value
                .filter(|password| validate_password(password, policy).is_ok())
                .map(Arc::from),
        )
    }

    pub(super) fn resolve(self, policy: PasswordPolicyConfig) -> AppResult<Arc<str>> {
        self.0
            .filter(|password| validate_password(password, policy).is_ok())
            .ok_or_else(|| {
                AppError::biz(
                    ErrorCode::InitialPasswordModeUnavailable,
                    "固定初始密码模式不可用",
                )
            })
    }
}

pub(super) enum BatchPasswords {
    Legacy,
    Fixed(Arc<str>),
    Custom(String),
    Random,
    Manual,
}

impl BatchPasswords {
    pub(super) fn validate(
        request: &BatchImportUsersRequest,
        fixed: FixedInitialPassword,
        policy: PasswordPolicyConfig,
    ) -> AppResult<Self> {
        let batch_password = request.initial_password.as_deref();
        let any_item_password = request.items.iter().any(|item| item.password.is_some());
        let invalid_fields = || validation_error("初始化方式和密码字段不匹配");
        match request.initial_password_mode {
            None if batch_password.is_none() => Ok(Self::Legacy),
            Some(InitialPasswordMode::OwnerDefault)
                if batch_password.is_none() && !any_item_password =>
            {
                if request.need_change_password == Some(false)
                    || request
                        .items
                        .iter()
                        .any(|item| item.need_change_password == Some(false))
                {
                    return Err(validation_error("固定初始密码必须在首次登录后更换"));
                }
                Ok(Self::Fixed(fixed.resolve(policy)?))
            }
            Some(InitialPasswordMode::CustomUniform) if !any_item_password => {
                let value = batch_password.ok_or_else(invalid_fields)?;
                validate_password(value, policy)?;
                Ok(Self::Custom(value.to_owned()))
            }
            Some(InitialPasswordMode::RandomAlphanumeric10) if batch_password.is_none() => {
                for item in &request.items {
                    let value = item.password.as_deref().ok_or_else(invalid_fields)?;
                    if value.len() != 10
                        || !value
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() && !b"0Oo1Il".contains(&byte))
                    {
                        return Err(validation_error("随机初始密码的格式无效"));
                    }
                    validate_password(value, policy)?;
                }
                Ok(Self::Random)
            }
            Some(InitialPasswordMode::ManualPerRow) if batch_password.is_none() => {
                for item in &request.items {
                    let value = item
                        .password
                        .as_deref()
                        .ok_or_else(|| validation_error("手动初始密码缺失"))?;
                    validate_manual_password(value)?;
                }
                Ok(Self::Manual)
            }
            _ => Err(invalid_fields()),
        }
    }

    pub(super) fn restricted(&self) -> bool {
        matches!(self, Self::Fixed(_))
    }

    pub(super) fn for_row(
        &self,
        password: Option<String>,
        policy: PasswordPolicyConfig,
    ) -> AppResult<(String, Option<String>)> {
        match (self, password) {
            (Self::Legacy, Some(value)) => {
                validate_password(&value, policy)?;
                Ok((value, None))
            }
            (Self::Legacy, None) => {
                let value = generate_password(policy)?;
                Ok((value.clone(), Some(value)))
            }
            (Self::Fixed(value), _) => Ok((value.to_string(), None)),
            (Self::Custom(value), _) => Ok((value.clone(), None)),
            (Self::Random | Self::Manual, Some(value)) => Ok((value, None)),
            (Self::Random, None) => Err(validation_error("随机初始密码缺失")),
            (Self::Manual, None) => Err(validation_error("手动初始密码缺失")),
        }
    }
}

const MAX_MANUAL_PASSWORD_CHARS: usize = 128;

fn validate_manual_password(value: &str) -> AppResult<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(validation_error("手动初始密码缺失"));
    }
    if value.chars().any(char::is_control) {
        return Err(validation_error("手动初始密码不能包含控制字符"));
    }
    if value.chars().count() > MAX_MANUAL_PASSWORD_CHARS {
        return Err(validation_error("手动初始密码长度不能超过 128 个字符"));
    }
    reject_reserved_password(trimmed)
}

fn validate_password(value: &str, policy: PasswordPolicyConfig) -> AppResult<()> {
    reject_reserved_password(value)?;
    validate_strong_password_with_policy(value, policy)
}

const PASSWORD_CLASSES: [&[u8]; 4] = [
    b"ABCDEFGHJKLMNPQRSTUVWXYZ",
    b"abcdefghijkmnopqrstuvwxyz",
    b"23456789",
    b"!@#$%^&*()-_=+",
];

pub fn generate_password(policy: PasswordPolicyConfig) -> AppResult<String> {
    policy.validate()?;
    let length = policy.min_len.max(12).min(policy.max_len);
    let mut password = Vec::with_capacity(length);
    for class in PASSWORD_CLASSES {
        password.push(random_character(class)?);
    }
    while password.len() < length {
        password.push(random_character(PASSWORD_ALPHABET)?);
    }
    password.shuffle(&mut OsRng);
    let password = String::from_utf8(password).map_err(AppError::internal)?;
    validate_strong_password_with_policy(&password, policy)?;
    Ok(password)
}

fn random_character(class: &[u8]) -> AppResult<u8> {
    class
        .choose(&mut OsRng)
        .copied()
        .ok_or_else(|| AppError::internal("password character class cannot be empty"))
}

const PASSWORD_ALPHABET: &[u8] =
    b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*()-_=+";

pub fn duplicate_username(usernames: &[String]) -> Option<String> {
    let mut seen = std::collections::HashSet::with_capacity(usernames.len());
    usernames
        .iter()
        .map(|username| username.trim().to_ascii_lowercase())
        .find(|username| !seen.insert(username.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manual_request(password: Option<&str>) -> BatchImportUsersRequest {
        serde_json::from_value(serde_json::json!({
            "initial_password_mode": "MANUAL_PER_ROW",
            "items": [{"username": "manual_fixture", "password": password}],
        }))
        .unwrap()
    }

    #[test]
    fn manual_passwords_accept_weak_values_and_preserve_the_submitted_text() {
        let policy = PasswordPolicyConfig::default();
        let boundary = "密".repeat(128);
        for value in ["1", "123456", "weak", "pass word", " 密码123 ", &boundary] {
            let mode = BatchPasswords::validate(
                &manual_request(Some(value)),
                FixedInitialPassword::default(),
                policy,
            )
            .unwrap();
            assert!(!mode.restricted());
            let (password, generated) = mode.for_row(Some(value.to_owned()), policy).unwrap();
            assert_eq!(password, value);
            assert!(generated.is_none());
        }
    }

    #[test]
    fn manual_passwords_reject_invalid_values_with_fixed_messages() {
        let oversized = "密".repeat(129);
        for (value, expected) in [
            (None, "手动初始密码缺失"),
            (Some(""), "手动初始密码缺失"),
            (Some("   "), "手动初始密码缺失"),
            (Some("invalid\0value"), "手动初始密码不能包含控制字符"),
            (Some("invalid\tvalue"), "手动初始密码不能包含控制字符"),
            (Some("invalid\nvalue"), "手动初始密码不能包含控制字符"),
            (Some("invalid\u{7f}value"), "手动初始密码不能包含控制字符"),
            (Some("invalid\u{85}value"), "手动初始密码不能包含控制字符"),
            (
                Some(oversized.as_str()),
                "手动初始密码长度不能超过 128 个字符",
            ),
            (Some("reset"), "密码不能使用保留值 reset"),
            (Some("RESET"), "密码不能使用保留值 reset"),
            (Some(" reset "), "密码不能使用保留值 reset"),
        ] {
            let result = BatchPasswords::validate(
                &manual_request(value),
                FixedInitialPassword::default(),
                PasswordPolicyConfig::default(),
            );
            assert!(
                matches!(
                    result,
                    Err(AppError::Business {
                        code: ErrorCode::ValidationFailed,
                        message,
                        ..
                    }) if message == expected
                ),
                "expected {expected}"
            );
        }
    }

    #[test]
    fn fixed_initial_password_accepts_alphanumeric_values() {
        let policy = PasswordPolicyConfig::default();
        let fixed = FixedInitialPassword::configured(Some("InitPass123".to_owned()), policy);
        assert_eq!(&*fixed.resolve(policy).unwrap(), "InitPass123");
    }

    #[test]
    fn fixed_initial_password_rejects_missing_values_and_policy_violations() {
        let policy = PasswordPolicyConfig::default();
        for value in [
            None,
            Some("short1"),
            Some("12345678"),
            Some("abcdefgh"),
            Some("reset"),
            Some("RESET"),
            Some(""),
            Some("        "),
            Some("Init Pass123"),
        ] {
            let fixed = FixedInitialPassword::configured(value.map(str::to_owned), policy);
            assert!(matches!(
                fixed.resolve(policy),
                Err(AppError::Business {
                    code: ErrorCode::InitialPasswordModeUnavailable,
                    ..
                })
            ));
        }
    }
}
