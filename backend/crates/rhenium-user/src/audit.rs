use rhenium_core::{AppError, AppResult, UserId};
use rhenium_infra::db::PgPool;
use sqlx::{Postgres, Transaction};

pub struct OperationLog<'a> {
    pub user_id: UserId,
    pub op_type: &'a str,
    pub target_type: Option<&'a str>,
    pub target_id: Option<i64>,
    pub summary: Option<&'a str>,
    pub detail: Option<&'a serde_json::Value>,
    pub ip_address: Option<&'a str>,
    pub is_success: bool,
}

pub async fn record_operation_log(
    transaction: &mut Transaction<'_, Postgres>,
    entry: OperationLog<'_>,
) -> AppResult<()> {
    sqlx::query("INSERT INTO operation_log (user_id, op_type, target_type, target_id, summary, detail, ip_address, is_success) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
        .bind(entry.user_id).bind(entry.op_type).bind(entry.target_type).bind(entry.target_id)
        .bind(entry.summary).bind(entry.detail).bind(entry.ip_address).bind(entry.is_success)
        .execute(&mut **transaction).await.map_err(AppError::internal)?;
    Ok(())
}

pub struct LoginLog<'a> {
    pub user_id: Option<UserId>,
    pub username: &'a str,
    pub ip: &'a str,
    pub is_success: bool,
    pub failure_reason: Option<&'a str>,
    pub user_agent: Option<&'a str>,
}

pub async fn record_login_log(pool: &PgPool, entry: LoginLog<'_>) -> AppResult<()> {
    sqlx::query("INSERT INTO login_log (user_id, username, ip, is_success, failure_reason, user_agent) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(entry.user_id).bind(entry.username).bind(entry.ip).bind(entry.is_success)
        .bind(entry.failure_reason).bind(entry.user_agent)
        .execute(pool).await.map_err(AppError::internal)?;
    Ok(())
}
