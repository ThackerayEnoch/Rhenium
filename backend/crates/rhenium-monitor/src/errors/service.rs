use super::dto::*;
use crate::ok;
use axum::extract::{rejection::PathRejection, FromRef, Path, Query, State};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppError, AppResult};
use rhenium_infra::db::PgPool;
use serde::Deserialize;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ErrorLogQuery {
    pub cursor: Option<i64>,
    pub size: Option<u32>,
    pub service: Option<String>,
    pub level: Option<String>,
    pub is_resolved: Option<bool>,
    pub trace_id: Option<String>,
    pub error_code: Option<String>,
}
fn clean(value: Option<String>, max: usize) -> AppResult<Option<String>> {
    let Some(raw) = value else { return Ok(None) };
    let value = raw.trim().to_owned();
    if value.is_empty() || value.chars().count() > max {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid filter",
        ));
    }
    Ok(Some(value))
}
type ErrorFilters = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);
fn validate_filter(query: &ErrorLogQuery) -> AppResult<ErrorFilters> {
    let service = clean(query.service.clone(), 32)?;
    if service
        .as_deref()
        .is_some_and(|v| v != "api" && v != "judger")
    {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid service",
        ));
    }
    let level = clean(query.level.clone(), 16)?;
    if level
        .as_deref()
        .is_some_and(|v| !matches!(v, "WARN" | "ERROR" | "FATAL"))
    {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid level",
        ));
    }
    Ok((
        service,
        level,
        clean(query.trace_id.clone(), 64)?,
        clean(query.error_code.clone(), 64)?,
    ))
}
fn page_size(size: Option<u32>) -> AppResult<u32> {
    let size = size.unwrap_or(20);
    if !(1..=100).contains(&size) {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid page size",
        ));
    }
    Ok(size)
}

#[utoipa::path(get, path="/api/admin/monitor/errors", operation_id="monitor_list_errors", tag="monitor", params(ErrorLogQuery), security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200,body=ApiResponse<ErrorLogListDto>)))]
pub async fn list_handler<S>(
    State(pool): State<PgPool>,
    query: Result<Query<ErrorLogQuery>, axum::extract::rejection::QueryRejection>,
    _user: CurrentUser,
) -> AppResult<axum::Json<ApiResponse<ErrorLogListDto>>>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    let Query(query) = query.map_err(|_| crate::invalid("invalid error log query"))?;
    Ok(ok(list(&pool, query).await?))
}

pub async fn list(pool: &PgPool, query: ErrorLogQuery) -> AppResult<ErrorLogListDto> {
    if query.cursor.is_some_and(|id| id <= 0) {
        return Err(crate::invalid("invalid cursor"));
    }
    let size = page_size(query.size)?;
    let (service, level, trace_id, error_code) = validate_filter(&query)?;
    let rows: Vec<SystemErrorLogSummaryDto> = sqlx::query_as(
        "SELECT id,service,level,trace_id,error_code,message,is_resolved,created_at
         FROM system_error_log WHERE ($1::bigint IS NULL OR id<$1)
         AND ($2::text IS NULL OR service=$2) AND ($3::text IS NULL OR level=$3)
         AND ($4::boolean IS NULL OR is_resolved=$4) AND ($5::text IS NULL OR trace_id=$5)
         AND ($6::text IS NULL OR error_code=$6) ORDER BY id DESC LIMIT $7",
    )
    .bind(query.cursor)
    .bind(&service)
    .bind(&level)
    .bind(query.is_resolved)
    .bind(&trace_id)
    .bind(&error_code)
    .bind(i64::from(size) + 1)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)?;
    let unresolved_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM system_error_log WHERE is_resolved=FALSE
         AND ($1::text IS NULL OR service=$1) AND ($2::text IS NULL OR level=$2)
         AND ($3::text IS NULL OR trace_id=$3) AND ($4::text IS NULL OR error_code=$4)",
    )
    .bind(service)
    .bind(level)
    .bind(trace_id)
    .bind(error_code)
    .fetch_one(pool)
    .await
    .map_err(AppError::internal)?;
    let has_more = rows.len() > size as usize;
    let mut items = rows;
    if has_more {
        items.truncate(size as usize);
    }
    let next_cursor = has_more.then(|| items.last().map(|r| r.id)).flatten();
    Ok(ErrorLogListDto {
        items,
        next_cursor,
        has_more,
        unresolved_count,
    })
}

#[utoipa::path(get, path="/api/admin/monitor/errors/{id}", operation_id="monitor_error_detail", tag="monitor", params(("id"=i64, Path)), security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200,body=ApiResponse<SystemErrorLogDetailDto>),(status=404,description="Error log not found")))]
pub async fn detail_handler<S>(
    State(pool): State<PgPool>,
    path: Result<Path<i64>, PathRejection>,
    _user: CurrentUser,
) -> AppResult<axum::Json<ApiResponse<SystemErrorLogDetailDto>>>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    let Path(id) = path.map_err(|_| crate::invalid("invalid error log id"))?;
    Ok(ok(detail(&pool, id).await?))
}

pub async fn detail(pool: &PgPool, id: i64) -> AppResult<SystemErrorLogDetailDto> {
    if id <= 0 {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid error log id",
        ));
    }
    let row = sqlx::query_as::<_, SystemErrorLogDetailDto>(
        "SELECT id,service,level,trace_id,error_code,message,detail,context,is_resolved,created_at
         FROM system_error_log WHERE id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(|| {
        AppError::biz(
            rhenium_core::ErrorCode::ErrorLogNotFound,
            "system error log not found",
        )
    })?;
    Ok(row)
}
