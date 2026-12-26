use super::{dto::OperationLogDto, labels};
use crate::ok;
use axum::extract::{FromRef, Query, State};
use rhenium_auth::{AuthSession, CurrentUser};
use rhenium_core::{ApiResponse, AppError, AppResult, CursorPageData};
use rhenium_infra::db::PgPool;
use serde::Deserialize;
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OperationLogQuery {
    pub cursor: Option<i64>,
    pub size: Option<u32>,
    pub user_id: Option<i64>,
    pub op_type: Option<String>,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub is_success: Option<bool>,
}
fn norm(raw: Option<String>) -> AppResult<Option<String>> {
    let Some(v) = raw else { return Ok(None) };
    let v = v.trim().to_owned();
    if v.is_empty() || v.chars().count() > 50 {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid operation log filter",
        ));
    }
    Ok(Some(v))
}
#[utoipa::path(get, path="/api/admin/monitor/operation-logs", operation_id="monitor_operation_logs", tag="monitor", params(OperationLogQuery), security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200,body=ApiResponse<CursorPageData<OperationLogDto>>)))]
pub async fn handler<S>(
    State(pool): State<PgPool>,
    query: Result<Query<OperationLogQuery>, axum::extract::rejection::QueryRejection>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<axum::Json<ApiResponse<CursorPageData<OperationLogDto>>>>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    let Query(query) = query.map_err(|_| crate::invalid("invalid operation log query"))?;
    Ok(ok(list(&pool, &actor, query).await?))
}

pub async fn list(
    pool: &PgPool,
    actor: &AuthSession,
    query: OperationLogQuery,
) -> AppResult<CursorPageData<OperationLogDto>> {
    let size = query.size.unwrap_or(20);
    if !(1..=100).contains(&size)
        || query.user_id.is_some_and(|v| v <= 0)
        || query.cursor.is_some_and(|v| v <= 0)
    {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid operation log page",
        ));
    }
    let op_type = norm(query.op_type)?;
    let target_type = norm(query.target_type)?;
    let rows: Vec<OperationLogDto> = sqlx::query_as(
        "SELECT ol.id,ol.user_id,u.username,u.nickname,ol.op_type,ol.target_type,ol.target_id,ol.summary,
         ol.detail,ol.ip_address,ol.is_success,ol.created_at FROM operation_log ol
         LEFT JOIN user_account u ON u.id=ol.user_id WHERE ($1::bigint IS NULL OR ol.id<$1)
         AND ($2::bigint IS NULL OR ol.user_id=$2) AND ($3::text IS NULL OR ol.op_type=$3)
         AND ($4::text IS NULL OR ol.target_type=$4) AND ($5::bigint IS NULL OR ol.target_id=$5)
         AND ($6::boolean IS NULL OR ol.is_success=$6) ORDER BY ol.id DESC LIMIT $7",
    )
    .bind(query.cursor)
    .bind(query.user_id)
    .bind(op_type)
    .bind(target_type)
    .bind(query.target_id)
    .bind(query.is_success)
    .bind(i64::from(size) + 1)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)?;
    let mut page = CursorPageData::from_fetched(rows, size, |row| row.id);
    labels::enrich(pool, actor, &mut page.items).await?;
    Ok(page)
}
