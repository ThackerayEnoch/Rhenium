use super::{
    AuthEntryState, AuthoritativeUserRbac, AuthzProjection, AuthzResource, ContestAuthzFacts,
};
use crate::cache::authz_db_error;
use rhenium_core::{AppResult, ContestId, UserId};
use sqlx::PgExecutor;

pub async fn load_auth_entry_state<'e>(
    executor: impl PgExecutor<'e>,
    user: UserId,
) -> AppResult<AuthEntryState> {
    sqlx::query_as(
        "SELECT COALESCE(session.version, 0) AS session_epoch,
                COALESCE(authz.version, 0) AS user_authz_epoch,
                COALESCE(rbac.version, 0) AS rbac_epoch, account.expire_at,
                COALESCE(account.must_change_initial_password, FALSE) AS must_change_initial_password
         FROM (SELECT $1::bigint AS id) subject
         LEFT JOIN user_account account ON account.id = subject.id
         LEFT JOIN cache_epoch session ON session.scope = 'user_session' AND session.entity_id = subject.id
         LEFT JOIN cache_epoch authz ON authz.scope = 'user_authz' AND authz.entity_id = subject.id
         LEFT JOIN cache_epoch rbac ON rbac.scope = 'rbac_global' AND rbac.entity_id = 0",
    )
    .bind(user)
    .fetch_one(executor)
    .await
    .map_err(|error| authz_db_error("authz_entry_state", &error))
}

pub async fn load_authoritative_user_rbac<'e>(
    executor: impl PgExecutor<'e>,
    user: UserId,
) -> AppResult<Option<AuthoritativeUserRbac>> {
    sqlx::query_as(
        "WITH enabled_role AS (
             SELECT r.id, r.code FROM user_role ur
             JOIN role r ON r.id = ur.role_id AND r.is_enabled
             WHERE ur.user_id = $1
         )
         SELECT COALESCE(session.version, 0) AS session_epoch, account.is_disabled, account.expire_at,
                ARRAY(SELECT code::text FROM enabled_role ORDER BY code) AS roles,
                ARRAY(SELECT DISTINCT p.code::text FROM enabled_role r
                      JOIN role_permission rp ON rp.role_id = r.id
                      JOIN permission p ON p.id = rp.permission_id AND p.is_enabled
                      ORDER BY p.code::text) AS perms
         FROM user_account account
         LEFT JOIN cache_epoch session ON session.scope = 'user_session' AND session.entity_id = account.id
         WHERE account.id = $1",
    )
    .bind(user)
    .fetch_optional(executor)
    .await
    .map_err(|error| authz_db_error("authz_user_rbac", &error))
}

pub async fn load_authz_projection<'e>(
    executor: impl PgExecutor<'e>,
    user: UserId,
    resource: AuthzResource,
) -> AppResult<AuthzProjection> {
    let kind = match resource {
        AuthzResource::Issue(_) => "issue",
        AuthzResource::Problem(_) => "problem",
        AuthzResource::Contest(_) => "contest",
        AuthzResource::Submission(_) => "submission",
    };
    sqlx::query_as(
        "WITH resource AS (
             SELECT s.problem_id, s.user_id AS author_id,
                    CASE WHEN $2 = 'contest' THEN $3 ELSE s.contest_id END AS contest_id
             FROM (SELECT 1) AS input LEFT JOIN submission s ON $2 = 'submission' AND s.id = $3
         )
         SELECT ARRAY(
                    SELECT COALESCE(e.version, 0)
                    FROM (VALUES
                        (1, 'user_session', $1::bigint),
                        (2, 'user_authz', $1),
                        (3, 'rbac_global', 0),
                        (4, 'issue_create', CASE WHEN $2 = 'issue' THEN 0 END),
                        (5, 'issue_meta', CASE WHEN $2 = 'issue' THEN $3 END),
                        (6, 'problem_create', CASE WHEN $2 = 'problem' THEN 0 END),
                        (7, 'problem_display', CASE WHEN $2 = 'problem' THEN $3 ELSE r.problem_id END),
                        (8, 'contest_create', CASE WHEN r.contest_id IS NOT NULL THEN 0 END),
                        (9, 'contest_meta', r.contest_id),
                        (10, 'contest_rel', r.contest_id)
                    ) AS input(ordinal, scope, entity_id)
                    LEFT JOIN cache_epoch e USING (scope, entity_id)
                    WHERE input.entity_id IS NOT NULL ORDER BY input.ordinal
                ) AS epochs, u.expire_at, c.start_time, c.end_time,
                r.problem_id, r.author_id, r.contest_id
           FROM resource r LEFT JOIN contest c ON c.id = r.contest_id
           LEFT JOIN user_account u ON u.id = $1",
    )
    .bind(user)
    .bind(kind)
    .bind(resource.id())
    .fetch_one(executor)
    .await
    .map_err(|error| authz_db_error("authz_resource_projection", &error))
}

pub async fn load_contest_authz<'e>(
    executor: impl PgExecutor<'e>,
    id: ContestId,
    user: UserId,
) -> AppResult<Option<ContestAuthzFacts>> {
    sqlx::query_as(
        "SELECT c.creator_id, c.access_mode, c.is_visible, c.start_time, c.end_time,
                c.hide_admin_in_rank, c.open_case_result, c.code_share,
                EXISTS(SELECT 1 FROM contest_user WHERE contest_id = c.id AND user_id = $2) AS enrolled,
                EXISTS(SELECT 1 FROM contest_collaborator WHERE contest_id = c.id AND user_id = $2) AS collaborator
         FROM contest c WHERE c.id = $1",
    )
    .bind(id)
    .bind(user)
    .fetch_optional(executor)
    .await
    .map_err(|error| authz_db_error("authz_contest_facts", &error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhenium_core::{AppError, ErrorCode};

    #[tokio::test]
    async fn unavailable_primary_returns_the_fixed_service_error() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgresql://localhost/rhenium_offline")
            .unwrap();
        pool.close().await;
        let user = UserId::new(1).unwrap();
        for error in [
            load_auth_entry_state(&pool, user).await.unwrap_err(),
            load_authoritative_user_rbac(&pool, user).await.unwrap_err(),
        ] {
            assert!(matches!(
                error,
                AppError::Business {
                    code: ErrorCode::ServiceUnavailable,
                    message,
                    details: None
                } if message == "cache service temporarily unavailable"
            ));
        }
    }
}
