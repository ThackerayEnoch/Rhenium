use rhenium_auth::{hash_password, validate_strong_password_with_policy, PasswordPolicyConfig};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};
use rhenium_infra::db::{in_transaction, PgPool};

use crate::{auth::normalize_and_validate_username, shared};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapAdminOutcome {
    Created { user_id: UserId, username: String },
    SkippedExistingSysadmin,
}

pub async fn bootstrap_sysadmin(
    pool: &PgPool,
    password_policy: PasswordPolicyConfig,
    raw_username: &str,
    raw_password: &str,
) -> AppResult<BootstrapAdminOutcome> {
    let username = normalize_and_validate_username(raw_username)?;
    validate_strong_password_with_policy(raw_password, password_policy)?;
    shared::reject_reserved_password(raw_password)?;

    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_account ua JOIN user_role ur ON ur.user_id = ua.id JOIN role r ON r.id = ur.role_id WHERE r.code = $1 AND ua.is_disabled = FALSE AND (ua.expire_at IS NULL OR ua.expire_at > NOW()))",
    )
    .bind(rhenium_auth::role::SYSADMIN)
    .fetch_one(pool)
    .await
    .map_err(AppError::internal)?;
    if active {
        return Ok(BootstrapAdminOutcome::SkippedExistingSysadmin);
    }

    let password_hash = hash_password(raw_password.to_owned()).await?;
    in_transaction(pool, move |transaction| Box::pin(async move {
        shared::lock_sysadmin_role(transaction).await?;
        if !shared::active_sysadmins(transaction).await?.is_empty() {
            return Ok(BootstrapAdminOutcome::SkippedExistingSysadmin);
        }
        let existing: Option<UserId> = sqlx::query_scalar("SELECT id FROM user_account WHERE username = $1 FOR UPDATE")
            .bind(&username)
            .fetch_optional(&mut **transaction)
            .await
            .map_err(AppError::internal)?;
        if existing.is_some() {
            return Err(AppError::biz(ErrorCode::UserAlreadyExists, "引导管理员用户名已被占用，请更换或手动授予权限"));
        }
        let user_id: UserId = sqlx::query_scalar("INSERT INTO user_account (username, password_hash, nickname, password_initialized, is_disabled) VALUES ($1, $2, 'SysAdmin', TRUE, FALSE) RETURNING id")
            .bind(&username)
            .bind(password_hash)
            .fetch_one(&mut **transaction)
            .await
            .map_err(AppError::internal)?;
        sqlx::query("INSERT INTO user_statistics (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
            .bind(user_id)
            .execute(&mut **transaction)
            .await
            .map_err(AppError::internal)?;
        let assigned = sqlx::query("INSERT INTO user_role (user_id, role_id) SELECT $1, id FROM role WHERE code = $2 AND is_enabled = TRUE")
            .bind(user_id)
            .bind(rhenium_auth::role::SYSADMIN)
            .execute(&mut **transaction)
            .await
            .map_err(AppError::internal)?;
        if assigned.rows_affected() != 1 {
            return Err(AppError::internal("sysadmin role is missing or disabled"));
        }
        Ok(BootstrapAdminOutcome::Created { user_id, username })
    })).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    #[test]
    fn outcome_debug_contains_no_credentials() {
        let outcome = BootstrapAdminOutcome::SkippedExistingSysadmin;
        assert_eq!(outcome, BootstrapAdminOutcome::SkippedExistingSysadmin);
        assert!(!format!("{outcome:?}").contains("password"));
    }

    #[tokio::test]
    async fn bootstrap_rejects_invalid_credentials_before_touching_database() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/unused")
            .unwrap();
        let policy = PasswordPolicyConfig::default();

        for (username, password) in [
            ("a", "Valid-Bootstrap-Pass-1!"),
            ("valid_admin", "weak"),
            ("valid_admin", "ReSeT"),
        ] {
            let error = bootstrap_sysadmin(&pool, policy, username, password)
                .await
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    AppError::Business {
                        code: ErrorCode::ValidationFailed,
                        ..
                    }
                ),
                "unexpected error for ({username:?}): {error:?}"
            );
        }
    }
}
