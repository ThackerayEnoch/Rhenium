pub mod admin;
pub mod audit;
pub mod auth;
pub mod ip_policy;
pub mod profile;
pub mod rbac;
pub mod security;
pub mod shared;

use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;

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
