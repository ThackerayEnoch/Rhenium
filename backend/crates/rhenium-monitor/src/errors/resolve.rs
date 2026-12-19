use super::dto::*;
use super::validation::normalize_batch;
use crate::{invalid, ok, require_manage};
use axum::extract::{rejection::PathRejection, FromRef, Json, Path, State};
use rhenium_auth::{AuthSession, CurrentUser};
use rhenium_core::{ApiResponse, AppError, AppResult, RequestContext};
use rhenium_infra::db::PgPool;

#[utoipa::path(patch, path="/api/admin/monitor/errors/{id}/resolve", operation_id="monitor_resolve_error", tag="monitor", params(("id"=i64, Path)), request_body=ResolveErrorLogRequest, security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200,body=ApiResponse<SystemErrorLogSummaryDto>),(status=404,description="Error log not found")))]
pub async fn resolve_handler<S>(
    user: CurrentUser,
    State(pool): State<PgPool>,
    path: Result<Path<i64>, PathRejection>,
    context: RequestContext,
    request: Result<Json<ResolveErrorLogRequest>, axum::extract::rejection::JsonRejection>,
) -> AppResult<axum::Json<ApiResponse<SystemErrorLogSummaryDto>>>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    require_manage(&user)?;
    let Path(id) = path.map_err(|_| invalid("invalid error log id"))?;
    if id <= 0 {
        return Err(invalid("invalid error log id"));
    }
    let Json(request) = request.map_err(|_| invalid("invalid resolve request"))?;
    Ok(ok(resolve(
        &pool,
        &user.0,
        id,
        request,
        context.client_ip.map(|ip| ip.to_string()),
    )
    .await?))
}

pub async fn resolve(
    pool: &PgPool,
    actor: &AuthSession,
    id: i64,
    request: ResolveErrorLogRequest,
    ip_address: Option<String>,
) -> AppResult<SystemErrorLogSummaryDto> {
    rhenium_auth::PolicyGuard::require_permission(actor, rhenium_auth::perm::MONITOR_MANAGE)?;
    if id <= 0 {
        return Err(invalid("invalid error log id"));
    }
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query_scalar::<_, i64>("SELECT id FROM system_error_log WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    rhenium_auth::authz::tx_check::require(&mut tx, actor, rhenium_auth::perm::MONITOR_MANAGE)
        .await?;
    let row = sqlx::query_as::<_, SystemErrorLogSummaryDto>(
        "UPDATE system_error_log SET is_resolved=$1 WHERE id=$2
         RETURNING id,service,level,trace_id,error_code,message,is_resolved,created_at",
    )
    .bind(request.is_resolved)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(|| {
        AppError::biz(
            rhenium_core::ErrorCode::ErrorLogNotFound,
            "system error log not found",
        )
    })?;
    write_audit(
        &mut tx,
        actor,
        Some(id),
        serde_json::json!({"is_resolved":request.is_resolved}),
        ip_address,
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(row)
}

#[utoipa::path(post, path="/api/admin/monitor/errors/resolve-batch", operation_id="monitor_resolve_error_batch", tag="monitor", request_body=ResolveErrorLogBatchRequest, security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200,body=ApiResponse<ResolveErrorLogBatchResponse>)))]
pub async fn batch_resolve_handler<S>(
    user: CurrentUser,
    State(pool): State<PgPool>,
    context: RequestContext,
    request: Result<Json<ResolveErrorLogBatchRequest>, axum::extract::rejection::JsonRejection>,
) -> AppResult<axum::Json<ApiResponse<ResolveErrorLogBatchResponse>>>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    require_manage(&user)?;
    let Json(request) = request.map_err(|_| invalid("invalid batch resolve request"))?;
    let request = normalize_batch(request)?;
    Ok(ok(resolve_batch(
        &pool,
        &user.0,
        request,
        context.client_ip.map(|ip| ip.to_string()),
    )
    .await?))
}

pub async fn resolve_batch(
    pool: &PgPool,
    actor: &AuthSession,
    request: ResolveErrorLogBatchRequest,
    ip_address: Option<String>,
) -> AppResult<ResolveErrorLogBatchResponse> {
    rhenium_auth::PolicyGuard::require_permission(actor, rhenium_auth::perm::MONITOR_MANAGE)?;
    let request = normalize_batch(request)?;
    let target = request.is_resolved.unwrap_or(true);
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query(
        "SELECT id FROM system_error_log WHERE is_resolved IS DISTINCT FROM $1 AND
        (($2::bigint[] IS NOT NULL AND id=ANY($2)) OR
         ($2::bigint[] IS NULL AND ($3::text IS NULL OR service=$3)
          AND ($4::text IS NULL OR level=$4) AND ($5::text IS NULL OR error_code=$5)
          AND ($6::timestamptz IS NULL OR created_at<$6))) ORDER BY id FOR UPDATE",
    )
    .bind(target)
    .bind(request.ids.as_deref())
    .bind(&request.service)
    .bind(&request.level)
    .bind(&request.error_code)
    .bind(request.before)
    .execute(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    rhenium_auth::authz::tx_check::require(&mut tx, actor, rhenium_auth::perm::MONITOR_MANAGE)
        .await?;
    let result = if let Some(ids) = request.ids.as_ref() {
        sqlx::query("UPDATE system_error_log SET is_resolved=$1 WHERE is_resolved IS DISTINCT FROM $1 AND id=ANY($2)")
            .bind(target).bind(ids).execute(&mut *tx).await
    } else {
        sqlx::query(
            "UPDATE system_error_log SET is_resolved=$1 WHERE is_resolved IS DISTINCT FROM $1
             AND ($2::text IS NULL OR service=$2) AND ($3::text IS NULL OR level=$3)
             AND ($4::text IS NULL OR error_code=$4) AND ($5::timestamptz IS NULL OR created_at<$5)"
        ).bind(target).bind(&request.service).bind(&request.level).bind(&request.error_code).bind(request.before).execute(&mut *tx).await
    }.map_err(AppError::internal)?;
    let affected_count = result.rows_affected();
    let detail = batch_audit_detail(&request, target, affected_count)?;
    write_audit(&mut tx, actor, None, detail, ip_address).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ResolveErrorLogBatchResponse { affected_count })
}

fn batch_audit_detail(
    request: &ResolveErrorLogBatchRequest,
    target: bool,
    affected_count: u64,
) -> AppResult<serde_json::Value> {
    let before = request
        .before
        .map(|value| {
            value
                .format(&time::format_description::well_known::Rfc3339)
                .map_err(AppError::internal)
        })
        .transpose()?;
    Ok(serde_json::json!({
        "mode": if request.ids.is_some() { "ids" } else { "filters" },
        "ids_count": request.ids.as_ref().map(Vec::len),
        "filters": {"service":request.service,"level":request.level,"error_code":request.error_code,"before":before},
        "is_resolved":target,"affected_count":affected_count
    }))
}

async fn write_audit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &AuthSession,
    id: Option<i64>,
    detail: serde_json::Value,
    ip: Option<String>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO operation_log(user_id,op_type,target_type,target_id,summary,detail,ip_address)
         VALUES($1,'UPDATE','system_error_log',$2,'更新系统异常排查状态',$3,$4)",
    )
    .bind(actor.user_id)
    .bind(id)
    .bind(detail)
    .bind(ip)
    .execute(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_audit_before_is_rfc3339_or_null() {
        for before in [
            serde_json::json!("2026-12-14T00:00:00Z"),
            serde_json::Value::Null,
        ] {
            let request =
                serde_json::from_value(serde_json::json!({"service":"api","before":before}))
                    .unwrap();
            let detail = batch_audit_detail(&request, true, 3).unwrap();
            assert_eq!(detail["filters"]["before"], before);
            assert_eq!(detail["affected_count"], 3);
        }
    }
}
