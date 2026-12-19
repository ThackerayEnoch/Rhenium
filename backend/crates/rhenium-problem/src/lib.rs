pub mod language;
pub mod problem;
pub mod shared;
pub mod tag;
pub mod testcase;
pub mod upload;

use axum::extract::FromRef;
use axum::Router;
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use rhenium_infra::storage::StoragePaths;

pub fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    language::routes().merge(tag::public_routes())
}

pub fn problem_optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    problem::optional_routes()
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    tag::admin_routes()
        .merge(problem::admin_routes())
        .merge(testcase::admin_routes())
}

pub fn upload_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    upload::authenticated_routes()
}

pub fn testcase_upload_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    testcase::upload_routes()
}
