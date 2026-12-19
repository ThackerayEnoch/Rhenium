mod context;
mod rules;
pub mod tx_check;

pub use context::AuthzContext;
pub use rules::{
    contest_decision, AuthzPolicyId, CachedAuthzDecision, CompositePolicy, ContestDecision,
    ContestPolicy, ContestRole,
};

use crate::AuthSession;
use rhenium_core::{AppError, AppResult, ErrorCode, UtcDateTime};

pub(crate) fn expired() -> AppError {
    AppError::biz(ErrorCode::AuthTokenExpired, "登录态已过期，请重新登录")
}

fn epoch_matches(stored: Option<i64>, authoritative: i64) -> bool {
    stored.unwrap_or_default() == authoritative
}

fn timestamp_ms(time: UtcDateTime) -> i64 {
    (time
        .into_inner()
        .unix_timestamp_nanos()
        .div_euclid(1_000_000)) as i64
}

pub fn require_policy(
    request: &axum::extract::Request,
    policy: AuthzPolicyId,
) -> impl std::future::Future<Output = AppResult<()>> + Send + 'static {
    let actor = request.extensions().get::<AuthSession>().cloned();
    let context = request.extensions().get::<AuthzContext>().cloned();
    async move {
        let actor = actor.ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;
        match context {
            Some(context) => context.require(policy).await,
            None => policy.evaluate(&actor).into_result(),
        }
    }
}
