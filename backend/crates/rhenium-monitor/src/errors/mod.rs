pub mod dto;
pub mod resolve;
pub mod service;
pub mod validation;
pub use resolve::{batch_resolve_handler, resolve_handler};
pub use service::{detail_handler, list_handler};

pub fn routes<S>() -> axum::Router<S>
where
    S: Clone + Send + Sync + 'static,
    rhenium_infra::db::PgPool: axum::extract::FromRef<S>,
{
    use axum::{
        routing::{get, patch, post},
        Router,
    };
    Router::new()
        .route("/errors", get(list_handler::<S>))
        .route("/errors/{id}", get(detail_handler::<S>))
        .merge(
            Router::new()
                .route("/errors/{id}/resolve", patch(resolve_handler::<S>))
                .route("/errors/resolve-batch", post(batch_resolve_handler::<S>))
                .route_layer(axum::middleware::from_fn_with_state(
                    rhenium_auth::perm::MONITOR_MANAGE,
                    rhenium_auth::require_permission_middleware,
                )),
        )
}
