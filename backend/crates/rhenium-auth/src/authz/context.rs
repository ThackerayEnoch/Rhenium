use super::{
    epoch_matches, expired, timestamp_ms, tx_check, AuthzPolicyId, CachedAuthzDecision,
    CompositePolicy,
};
use crate::AuthSession;
use rhenium_core::{AppResult, ErrorCode};
use rhenium_infra::{
    authz_read::{
        load_authoritative_user_rbac, AuthEntryState, AuthoritativeUserRbac, AuthzProjection,
        AuthzResource, PgConnection,
    },
    cache::{authz_unavailable, AuthzCacheKey, AuthzEvaluation, CacheClient},
    db::PgPool,
};
use serde::{de::DeserializeOwned, Serialize};
use std::{borrow::Cow, future::Future, pin::Pin, sync::Arc};

tokio::task_local! {
    static REQUEST_AUTHZ: AuthzContext;
}

#[derive(Clone)]
pub struct AuthzContext {
    actor: Arc<AuthSession>,
    backend: AuthzBackend,
    #[cfg(any(test, feature = "test-restricted-session"))]
    restricted_for_test: bool,
}

#[derive(Clone)]
enum AuthzBackend {
    SessionOnly,
    Authoritative(Arc<Authority>),
}

struct Authority {
    pool: PgPool,
    cache: CacheClient,
    state: AuthEntryState,
}

impl CompositePolicy {
    pub async fn require_in_transaction(
        self,
        connection: &mut PgConnection,
        session: &AuthSession,
    ) -> AppResult<()> {
        let actor = tx_check::actor(connection, session).await?;
        AuthzPolicyId::Composite(self)
            .evaluate(&actor)
            .into_result()
    }
}

impl AuthzContext {
    pub(crate) fn session_only(actor: AuthSession) -> Self {
        Self {
            actor: Arc::new(actor),
            backend: AuthzBackend::SessionOnly,
            #[cfg(any(test, feature = "test-restricted-session"))]
            restricted_for_test: false,
        }
    }

    #[cfg(any(test, feature = "test-restricted-session"))]
    pub(crate) fn require_first_password_for_test(&mut self) {
        self.restricted_for_test = true;
    }

    pub fn actor(&self) -> &AuthSession {
        &self.actor
    }

    pub fn current() -> Option<Self> {
        REQUEST_AUTHZ.try_with(Clone::clone).ok()
    }

    pub(crate) fn first_password_required(&self) -> bool {
        #[cfg(any(test, feature = "test-restricted-session"))]
        if self.restricted_for_test {
            return true;
        }
        matches!(&self.backend, AuthzBackend::Authoritative(authority)
            if authority.state.must_change_initial_password)
    }

    pub(super) fn session_epoch(&self) -> Option<i64> {
        match &self.backend {
            AuthzBackend::Authoritative(authority) => Some(authority.state.session_epoch),
            AuthzBackend::SessionOnly => None,
        }
    }

    /// Carries the request's authorization state into a future, including a managed task.
    pub async fn scope<F: Future>(self, next: F) -> F::Output {
        REQUEST_AUTHZ.scope(self, next).await
    }

    pub(crate) async fn authenticate(
        pool: &PgPool,
        cache: &CacheClient,
        mut actor: AuthSession,
        stored_epoch: Option<i64>,
        entry_state: AuthEntryState,
    ) -> AppResult<Result<Self, i64>> {
        if !epoch_matches(stored_epoch, entry_state.session_epoch) {
            return Ok(Err(entry_state.session_epoch));
        }
        const POLICY: &str = "auth:active";
        let user = actor.user_id;
        let (decision, epochs) = cache
            .get_or_load_authz(
                pool,
                AuthzCacheKey {
                    policy: POLICY,
                    user,
                    resource: None,
                },
                entry_state.epochs(),
                move |conn, evaluated_at, _, _| {
                    Box::pin(async move {
                        let facts = load_authoritative_user_rbac(conn, user).await?;
                        let expiry = facts
                            .as_ref()
                            .and_then(|record| record.expire_at)
                            .map(timestamp_ms);
                        let decision = active(facts, evaluated_at);
                        Ok(AuthzEvaluation {
                            decision,
                            boundaries_ms: [expiry, None, None],
                        })
                    })
                },
            )
            .await?;
        if !epoch_matches(stored_epoch, epochs[0]) {
            return Ok(Err(epochs[0]));
        }
        let facts = decision.into_result()?;
        if entry_state.must_change_initial_password {
            actor.roles.clear();
            actor.perms.clear();
        } else {
            actor.roles = facts.roles;
            actor.perms = facts.perms;
        }
        Ok(Ok(Self {
            actor: Arc::new(actor),
            #[cfg(any(test, feature = "test-restricted-session"))]
            restricted_for_test: false,
            backend: AuthzBackend::Authoritative(Arc::new(Authority {
                pool: pool.clone(),
                cache: cache.clone(),
                state: AuthEntryState {
                    session_epoch: epochs[0],
                    user_authz_epoch: epochs[1],
                    rbac_epoch: epochs[2],
                    expire_at: facts.expire_at,
                    must_change_initial_password: entry_state.must_change_initial_password,
                },
            })),
        }))
    }

    pub async fn require(&self, policy: AuthzPolicyId) -> AppResult<()> {
        let AuthzBackend::Authoritative(authority) = &self.backend else {
            return policy.evaluate(&self.actor).into_result();
        };
        let name = policy.name();
        let expected = authority.state.epochs();
        let initial_epochs = expected.clone();
        let initial_expire_at = authority.state.expire_at;
        let actor = Arc::clone(&self.actor);
        let user = actor.user_id;
        let (decision, epochs) = authority
            .cache
            .get_or_load_authz(
                &authority.pool,
                AuthzCacheKey {
                    policy: &name,
                    user,
                    resource: None,
                },
                expected,
                move |conn, evaluated_at, observed, _| {
                    let actor = Arc::clone(&actor);
                    let unchanged = observed == initial_epochs;
                    Box::pin(async move {
                        let (principal, expiry) = snapshot_principal(
                            conn,
                            &actor,
                            unchanged,
                            initial_expire_at.map(timestamp_ms),
                            evaluated_at,
                        )
                        .await?;
                        let decision = principal
                            .map_or_else(expired_decision, |principal| policy.evaluate(&principal));
                        Ok(AuthzEvaluation {
                            decision,
                            boundaries_ms: [expiry, None, None],
                        })
                    })
                },
            )
            .await?;
        if epochs[0] != authority.state.session_epoch {
            return Err(expired());
        }
        decision.into_result()
    }

    pub async fn resource<T, F>(
        actor: Option<&AuthSession>,
        policy: &'static str,
        resource: AuthzResource,
        evaluate: F,
    ) -> AppResult<Option<T>>
    where
        T: Serialize + DeserializeOwned,
        F: for<'c> Fn(
                &'c mut PgConnection,
                &'c AuthSession,
                &'c AuthzProjection,
                i64,
            ) -> Pin<Box<dyn Future<Output = AppResult<T>> + Send + 'c>>
            + Send
            + Sync
            + 'static,
    {
        let (Some(actor), Some(context)) = (actor, Self::current()) else {
            return Ok(None);
        };
        let AuthzBackend::Authoritative(authority) = &context.backend else {
            return Ok(None);
        };
        if context.actor.user_id != actor.user_id {
            return Err(authz_unavailable("authz_context_subject"));
        }
        let user = actor.user_id;
        let old_epochs = authority.state.epochs();
        let initial_epochs = old_epochs.clone();
        let principal = context.actor;
        let evaluate = Arc::new(evaluate);
        let (decision, epochs) = authority
            .cache
            .get_or_load_authz(
                &authority.pool,
                AuthzCacheKey {
                    policy,
                    user,
                    resource: Some(resource),
                },
                Vec::new(),
                move |conn, at, observed, projection| {
                    let same_principal = observed.starts_with(&initial_epochs);
                    let principal = Arc::clone(&principal);
                    let evaluate = Arc::clone(&evaluate);
                    Box::pin(async move {
                        let projection = projection
                            .ok_or_else(|| authz_unavailable("authz_missing_projection"))?;
                        let (principal, expiry) = snapshot_principal(
                            conn,
                            &principal,
                            same_principal,
                            projection.boundaries_ms()[0],
                            at,
                        )
                        .await?;
                        let decision = match principal {
                            Some(principal) => CachedAuthzDecision::from_result(
                                evaluate(conn, &principal, projection, at).await,
                            )?,
                            None => expired_decision(),
                        };
                        Ok(AuthzEvaluation {
                            decision,
                            boundaries_ms: [expiry, None, None],
                        })
                    })
                },
            )
            .await?;
        if epochs[0] != old_epochs[0] {
            return Err(expired());
        }
        decision.into_result().map(Some)
    }
}

async fn snapshot_principal<'a>(
    conn: &mut PgConnection,
    principal: &'a AuthSession,
    same_epochs: bool,
    expiry: Option<i64>,
    at: i64,
) -> AppResult<(Option<Cow<'a, AuthSession>>, Option<i64>)> {
    if same_epochs {
        return Ok((
            expiry
                .is_none_or(|until| at < until)
                .then_some(Cow::Borrowed(principal)),
            expiry,
        ));
    }
    let facts = load_authoritative_user_rbac(conn, principal.user_id).await?;
    let expiry = facts
        .as_ref()
        .and_then(|row| row.expire_at)
        .map(timestamp_ms);
    let current = match active(facts, at) {
        CachedAuthzDecision::Allow(facts) => Some(Cow::Owned(AuthSession {
            roles: facts.roles,
            perms: facts.perms,
            ..principal.clone()
        })),
        CachedAuthzDecision::Deny { .. } => None,
    };
    Ok((current, expiry))
}

fn active(
    facts: Option<AuthoritativeUserRbac>,
    at: i64,
) -> CachedAuthzDecision<AuthoritativeUserRbac> {
    match facts {
        Some(facts)
            if !facts.is_disabled
                && facts.expire_at.is_none_or(|until| timestamp_ms(until) > at) =>
        {
            CachedAuthzDecision::Allow(facts)
        }
        _ => expired_decision(),
    }
}

fn expired_decision<T>() -> CachedAuthzDecision<T> {
    CachedAuthzDecision::Deny {
        code: ErrorCode::AuthTokenExpired,
        message: "登录态已过期，请重新登录".to_owned(),
    }
}
