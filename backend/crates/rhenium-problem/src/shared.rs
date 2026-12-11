use axum::Router;
use rhenium_core::{AppError, AppResult, ErrorCode, RequestContext, UserId};
use sqlx::{Postgres, Transaction};

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct EmptyResponse {
    pub code: ErrorCode,
    pub message: String,
    pub data: Option<()>,
    pub trace_id: String,
}

impl From<rhenium_core::ApiResponse<()>> for EmptyResponse {
    fn from(response: rhenium_core::ApiResponse<()>) -> Self {
        Self {
            code: response.code,
            message: response.message,
            data: response.data,
            trace_id: response.trace_id,
        }
    }
}

pub(crate) fn gated_permission<S>(router: Router<S>, permission: &'static str) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn_with_state(
        permission,
        rhenium_auth::require_permission_middleware,
    ))
}

pub(crate) fn gated_permission_prefix<S>(router: Router<S>, permission: &'static str) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn_with_state(
        permission,
        rhenium_auth::require_permission_prefix_middleware,
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_admin_operation(
    transaction: &mut Transaction<'_, Postgres>,
    actor_id: UserId,
    op_type: &str,
    target_type: &str,
    target_id: Option<i64>,
    summary: &str,
    detail: Option<&serde_json::Value>,
    context: &RequestContext,
) -> AppResult<()> {
    let ip_address = context.client_ip.map(|ip| ip.to_string());
    sqlx::query("INSERT INTO operation_log (user_id, op_type, target_type, target_id, summary, detail, ip_address, is_success) VALUES ($1,$2,$3,$4,$5,$6,$7,TRUE)")
        .bind(actor_id)
        .bind(op_type)
        .bind(target_type)
        .bind(target_id)
        .bind(summary)
        .bind(detail)
        .bind(ip_address)
        .execute(&mut **transaction)
        .await
        .map_err(AppError::internal)?;
    Ok(())
}

pub(crate) fn escape_like_pattern(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(crate) fn validation_error(message: &'static str) -> AppError {
    AppError::biz(ErrorCode::ValidationFailed, message)
}

pub(crate) fn keyword_pattern(keyword: Option<&str>) -> AppResult<Option<String>> {
    if keyword.is_some_and(|value| value.contains('\0')) {
        return Err(validation_error("invalid search keyword"));
    }
    Ok(keyword.map(|value| format!("%{}%", escape_like_pattern(value))))
}

#[cfg(test)]
mod tests {
    #[test]
    fn keyword_rejects_nul_and_escapes_wildcards() {
        assert!(super::keyword_pattern(Some("bad\0keyword")).is_err());
        assert_eq!(
            super::keyword_pattern(Some("a%_b")).expect("valid keyword"),
            Some("%a\\%\\_b%".to_owned())
        );
    }
}
