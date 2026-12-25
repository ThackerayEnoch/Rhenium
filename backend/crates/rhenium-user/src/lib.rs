pub mod bootstrap;
pub use bootstrap::{bootstrap_sysadmin, BootstrapAdminOutcome};
pub mod admin;
pub mod audit;
pub mod auth;
pub mod config;
pub mod ip_policy;
pub mod issue;
pub mod legacy_hustoj;
pub mod notice;
pub mod profile;
pub mod rbac;
pub mod security;
pub mod shared;
pub mod upload;

use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;

pub fn notice_public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    notice::public_routes::<S>()
}
pub fn issue_optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    issue::optional_routes::<S>()
}
pub fn issue_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    issue::authenticated_routes::<S>()
}
pub fn system_public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    config::public_routes::<S>()
}
/// Mount under "/api". Serves GET /uploads/{category}/{filename}.
pub fn upload_public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    rhenium_infra::storage::StoragePaths: FromRef<S>,
{
    upload::public_routes::<S>()
}
/// Mount under "/api" in the authenticated upload tier. Includes POST
/// /users/me/avatar, /uploads/issue, and /admin/uploads/site.
pub fn upload_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    rhenium_infra::storage::StoragePaths: FromRef<S>,
{
    upload::authenticated_routes::<S>()
}

pub fn auth_public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    rhenium_auth::SessionStore: FromRef<S>,
    rhenium_auth::LoginGuard: FromRef<S>,
    rhenium_auth::PasswordPolicyConfig: FromRef<S>,
    rhenium_auth::SessionConfig: FromRef<S>,
{
    Router::new()
        .route("/login", axum::routing::post(auth::login))
        .route("/register", axum::routing::post(auth::register))
        .route("/registration-policy", get(config::registration_policy))
        .route("/site-info", get(config::site_info))
        .route("/logout", axum::routing::post(auth::logout))
}

pub fn user_public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/rank", get(profile::rank))
        .route("/{id}", get(profile::get_public_profile))
}

pub fn user_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    rhenium_auth::SessionStore: FromRef<S>,
    rhenium_auth::PasswordPolicyConfig: FromRef<S>,
    rhenium_auth::SessionConfig: FromRef<S>,
{
    Router::new()
        .route("/me", get(profile::get_me).put(profile::update_me))
        .route("/me/password", axum::routing::put(profile::change_password))
        .route(
            "/me/password/first",
            axum::routing::put(profile::first_password),
        )
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    rhenium_auth::SessionStore: FromRef<S>,
    rhenium_auth::PasswordPolicyConfig: FromRef<S>,
{
    admin::routes::<S>()
        .merge(rbac::routes::<S>())
        .merge(security::routes::<S>())
        .merge(notice::admin_routes::<S>())
        .merge(issue::admin_routes::<S>())
        .merge(config::admin_routes::<S>())
}

#[cfg(test)]
mod tests {
    use axum::extract::FromRef;
    use axum::Router;
    use rhenium_infra::cache::CacheClient;
    use rhenium_infra::db::PgPool;

    #[derive(Clone)]
    struct MinimalAdapter {
        pool: PgPool,
        cache: CacheClient,
    }

    impl FromRef<MinimalAdapter> for PgPool {
        fn from_ref(state: &MinimalAdapter) -> Self {
            state.pool.clone()
        }
    }

    impl FromRef<MinimalAdapter> for CacheClient {
        fn from_ref(state: &MinimalAdapter) -> Self {
            state.cache.clone()
        }
    }

    fn routes_for_minimal_adapter() -> Router<MinimalAdapter> {
        super::user_public_routes::<MinimalAdapter>()
    }

    #[test]
    fn route_seam_requires_only_its_declared_substates() {
        let _route_factory: fn() -> Router<MinimalAdapter> = routes_for_minimal_adapter;
    }
}
