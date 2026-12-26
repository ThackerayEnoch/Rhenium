use rhenium_core::UserId;
use rhenium_core::{AppError, AppResult, ErrorCode, UtcDateTime};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EmptyResponse {
    pub code: ErrorCode,
    pub message: String,
    #[schema(value_type = Option<Object>)]
    pub data: Option<serde_json::Value>,
    pub trace_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UserProfileFields {
    pub school: Option<String>,
    pub major: Option<String>,
    pub real_name: Option<String>,
    pub signature: Option<String>,
}

impl UserProfileFields {
    /// Projects legacy JSON through the public whitelist without exposing other keys.
    pub(crate) fn from_stored(value: &serde_json::Value) -> Self {
        let text = |key| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        Self {
            school: text("school"),
            major: text("major"),
            real_name: text("real_name"),
            signature: text("signature"),
        }
    }

    pub fn validate(&self) -> AppResult<()> {
        validate_profile_text(self.school.as_deref(), 64, false)?;
        validate_profile_text(self.major.as_deref(), 64, false)?;
        validate_profile_text(self.real_name.as_deref(), 32, false)?;
        validate_profile_text(self.signature.as_deref(), 200, true)
    }

    pub(crate) fn merge_into(self, value: &mut serde_json::Value) -> AppResult<()> {
        self.validate()?;
        if !value.is_object() {
            *value = serde_json::json!({});
        }
        let object = value
            .as_object_mut()
            .ok_or_else(|| AppError::internal("invalid profile object"))?;
        for (key, requested) in [
            ("school", self.school),
            ("major", self.major),
            ("real_name", self.real_name),
            ("signature", self.signature),
        ] {
            if let Some(text) = requested {
                match trimmed_optional(&text) {
                    Some(text) => {
                        object.insert(key.to_owned(), text.into());
                    }
                    None => {
                        object.remove(key);
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RoleBadgeDto {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserStatsDto {
    pub solved_count: i32,
    pub submission_count: i32,
    pub ac_count: i32,
    pub last_solved_at: Option<UtcDateTime>,
    pub rank: Option<u64>,
}

pub(crate) fn role_rank(code: &str) -> u8 {
    use rhenium_auth::role;

    match code {
        role::SYSADMIN => 5,
        role::ADMIN => 4,
        role::PROBLEM_EDITOR => 3,
        role::TEACHER => 2,
        role::COLLABORATOR => 1,
        _ => 0,
    }
}

pub(crate) fn max_role_rank(roles: &[String]) -> u8 {
    roles.iter().map(|code| role_rank(code)).max().unwrap_or(0)
}

pub(crate) fn can_modify_user_info(
    actor_id: UserId,
    target_id: UserId,
    actor_roles: &[String],
    target_roles: &[String],
) -> bool {
    use rhenium_auth::role;

    let actor_rank = max_role_rank(actor_roles);
    if actor_rank < max_role_rank(target_roles) {
        return false;
    }
    if actor_rank >= 4 || actor_id == target_id {
        return true;
    }
    let is_editor = actor_roles.iter().any(|code| code == role::PROBLEM_EDITOR);
    let is_teacher = actor_roles.iter().any(|code| code == role::TEACHER);
    match (is_editor, is_teacher) {
        (true, false) => !target_roles.iter().any(|code| code == role::TEACHER),
        (false, true) => !target_roles.iter().any(|code| code == role::PROBLEM_EDITOR),
        _ => true,
    }
}

pub fn validate_nickname(raw: &str) -> AppResult<String> {
    let text = raw.trim();
    if !(2..=32).contains(&text.chars().count()) || text.chars().any(char::is_control) {
        return Err(validation_error("昵称须为 2 至 32 个字符且不含控制字符"));
    }
    Ok(text.to_owned())
}

pub fn normalize_email(raw: &str) -> AppResult<Option<String>> {
    let Some(text) = trimmed_optional(raw) else {
        return Ok(None);
    };
    let text = text.to_lowercase();
    let mut pieces = text.split('@');
    let local = pieces.next().unwrap_or_default();
    let domain = pieces.next().unwrap_or_default();
    if !(3..=128).contains(&text.chars().count())
        || text.chars().any(|c| c.is_control() || c.is_whitespace())
        || local.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || pieces.next().is_some()
    {
        return Err(validation_error("邮箱格式无效"));
    }
    Ok(Some(text))
}

pub fn normalize_student_no(raw: &str) -> AppResult<Option<String>> {
    let Some(text) = trimmed_optional(raw) else {
        return Ok(None);
    };
    if text.chars().count() > 32
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(validation_error("学号格式无效"));
    }
    Ok(Some(text))
}

fn validate_profile_text(raw: Option<&str>, max: usize, multiline: bool) -> AppResult<()> {
    if let Some(text) = raw.map(str::trim) {
        if text.chars().count() > max
            || text
                .chars()
                .any(|c| c.is_control() && !(multiline && c == '\n'))
        {
            return Err(validation_error("个人资料字段长度或格式无效"));
        }
    }
    Ok(())
}

fn trimmed_optional(raw: &str) -> Option<String> {
    let text = raw.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub fn validation_error(message: &str) -> AppError {
    AppError::biz(ErrorCode::ValidationFailed, message)
}

pub fn reject_reserved_password(password: &str) -> AppResult<()> {
    if password.eq_ignore_ascii_case("reset") {
        Err(validation_error("密码不能使用保留值 reset"))
    } else {
        Ok(())
    }
}

/// Acquire before any account row lock. Every admin account/role mutation shares
/// this stable row, including mutations whose target currently has no roles.
pub(crate) async fn lock_sysadmin_role(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> AppResult<()> {
    let role: Option<i64> = sqlx::query_scalar("SELECT id FROM role WHERE code=$1 FOR UPDATE")
        .bind(rhenium_auth::role::SYSADMIN)
        .fetch_optional(&mut **transaction)
        .await
        .map_err(AppError::internal)?;
    role.ok_or_else(|| AppError::internal("sysadmin role is missing"))?;
    Ok(())
}

/// Run in a separate statement after the serialization lock and target lock so
/// READ COMMITTED observes membership changes committed by the preceding holder.
pub(crate) async fn active_sysadmins(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> AppResult<Vec<UserId>> {
    sqlx::query_scalar(
        "SELECT ua.id FROM user_account ua JOIN user_role ur ON ur.user_id=ua.id JOIN role r ON r.id=ur.role_id WHERE r.code=$1 AND ua.is_disabled=FALSE AND (ua.expire_at IS NULL OR ua.expire_at>NOW()) ORDER BY ua.id",
    )
    .bind(rhenium_auth::role::SYSADMIN)
    .fetch_all(&mut **transaction)
    .await
    .map_err(AppError::internal)
}

pub(crate) fn require_another_active_sysadmin(
    active_sysadmins: &[UserId],
    target: UserId,
) -> AppResult<()> {
    if active_sysadmins.iter().any(|user_id| *user_id != target) {
        Ok(())
    } else {
        Err(AppError::biz(
            ErrorCode::BadRequest,
            "至少保留一个有效的系统管理员",
        ))
    }
}

pub(crate) fn gated_permission<S>(
    router: axum::Router<S>,
    permission: &'static str,
) -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn_with_state(
        permission,
        rhenium_auth::require_permission_middleware,
    ))
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuthorSummaryDto {
    pub id: UserId,
    pub username: Option<String>,
    pub nickname: Option<String>,
}

pub(crate) struct AdminOperationContext<'a> {
    pub summary: &'a str,
    pub detail: Option<&'a serde_json::Value>,
    pub ip_address: Option<&'a str>,
}

pub(crate) async fn record_admin_operation(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: UserId,
    op_type: &str,
    target_type: &str,
    target_id: Option<i64>,
    context: AdminOperationContext<'_>,
) -> AppResult<()> {
    crate::audit::record_operation_log(
        transaction,
        crate::audit::OperationLog {
            user_id: actor_id,
            op_type,
            target_type: Some(target_type),
            target_id,
            summary: Some(context.summary),
            detail: context.detail,
            ip_address: context.ip_address,
            is_success: true,
        },
    )
    .await
}

pub(crate) fn escape_like_pattern(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(crate) fn should_revoke_admin_sessions(
    is_disabled: bool,
    expire_at: Option<UtcDateTime>,
    now: UtcDateTime,
    password_reset: bool,
) -> bool {
    is_disabled || expire_at.is_some_and(|expiry| expiry <= now) || password_reset
}

#[cfg(test)]
#[path = "dto_tests.rs"]
mod dto_tests;

#[cfg(test)]
#[path = "sysadmin_lock_tests.rs"]
mod sysadmin_lock_tests;

#[cfg(test)]
#[path = "user_info_policy_tests.rs"]
mod user_info_policy_tests;

#[cfg(test)]
mod admin_behavior_tests {
    use super::*;

    #[test]
    fn session_revocation_uses_resulting_account_state() {
        let now = UtcDateTime::from_unix_timestamp(1_000).unwrap();
        assert!(!should_revoke_admin_sessions(false, None, now, false));
        assert!(!should_revoke_admin_sessions(
            false,
            Some(UtcDateTime::from_unix_timestamp(1_001).unwrap()),
            now,
            false,
        ));
        assert!(should_revoke_admin_sessions(
            false,
            Some(UtcDateTime::from_unix_timestamp(1_000).unwrap()),
            now,
            false,
        ));
        assert!(should_revoke_admin_sessions(false, None, now, true));
        assert!(should_revoke_admin_sessions(true, None, now, false));
    }

    #[test]
    fn reserved_reset_password_is_rejected_case_insensitively() {
        for password in ["reset", "RESET", "ReSeT"] {
            assert!(reject_reserved_password(password).is_err());
        }
        assert!(reject_reserved_password("reset1!").is_ok());
    }

    #[test]
    fn sysadmin_removal_requires_another_active_account() {
        let first = UserId::new(1).unwrap();
        let second = UserId::new(2).unwrap();
        assert!(require_another_active_sysadmin(&[first, second], first).is_ok());
        assert!(matches!(
            require_another_active_sysadmin(&[first], first),
            Err(AppError::Business {
                code: ErrorCode::BadRequest,
                ..
            })
        ));
    }

    #[test]
    fn search_escapes_like_metacharacters() {
        assert_eq!(escape_like_pattern(r"a%b_c\d"), r"a\%b\_c\\d");
    }
}
