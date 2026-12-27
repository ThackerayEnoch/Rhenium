pub mod announcement;
pub mod clarification;
pub mod contest;
pub mod problem;
pub mod rank;
pub mod shared;
pub mod upload;

pub use rank::compute_acm_scoreboard;
pub use shared::{ContestAccessMode, ContestPhase, ContestStaffRole, EmptyResponse};

use axum::{extract::FromRef, Router};
use rhenium_infra::{cache::CacheClient, db::PgPool, storage::StoragePaths};

pub fn contest_optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    contest::optional_routes()
        .merge(problem::optional_routes())
        .merge(announcement::optional_routes())
        .merge(rank::optional_routes())
}

pub fn contest_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    contest::authenticated_routes().merge(clarification::authenticated_routes())
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    contest::admin_routes()
        .merge(announcement::admin_routes())
        .merge(clarification::admin_routes())
        .merge(rank::admin_routes())
}

pub fn upload_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    upload::authenticated_routes().merge(clarification::upload_routes())
}
