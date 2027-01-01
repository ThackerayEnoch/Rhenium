use rhenium_auth::authz::ContestPolicy;
use std::collections::HashSet;

use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::db::bump_cache_epoch;
use sqlx::{PgConnection, PgPool};

use super::{
    dto::*,
    validation::{active_users, existing_users},
};
use crate::shared::{
    lock_access, read_access, record_admin_operation, validate_text, validation_error, Audit,
};

pub(super) async fn resolve(
    pool: &PgPool,
    request: ResolveContestUsersRequest,
) -> AppResult<ResolveContestUsersDto> {
    if !(1..=1000).contains(&(request.usernames.len() + request.student_nos.len())) {
        return Err(validation_error("待解析标识符数量必须在 1 至 1000 之间"));
    }
    let usernames = request
        .usernames
        .iter()
        .map(|name| {
            validate_text(name, 64, true)?;
            Ok(name.trim().to_ascii_lowercase())
        })
        .collect::<AppResult<Vec<_>>>()?;
    let student_nos = request
        .student_nos
        .iter()
        .map(|number| {
            validate_text(number, 32, true)?;
            Ok(number.trim().to_owned())
        })
        .collect::<AppResult<Vec<_>>>()?;
    let matched: Vec<ContestUserDto> = sqlx::query_as(
        "SELECT id AS user_id, username, nickname, student_no, is_disabled,
                (expire_at IS NOT NULL AND expire_at <= NOW()) AS is_expired
         FROM user_account WHERE username = ANY($1) OR student_no = ANY($2) ORDER BY id",
    )
    .bind(&usernames)
    .bind(&student_nos)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)?;
    let matched_usernames: HashSet<String> = matched
        .iter()
        .filter(|user| usernames.contains(&user.username))
        .map(|user| user.username.clone())
        .collect();
    let matched_student_nos: HashSet<String> = matched
        .iter()
        .filter_map(|user| user.student_no.as_deref())
        .filter(|student_no| student_nos.iter().any(|input| input == student_no))
        .map(str::to_owned)
        .collect();
    let mut matched_ids = HashSet::new();
    let matched: Vec<_> = matched
        .into_iter()
        .filter(|user| matched_ids.insert(user.user_id))
        .collect();
    Ok(ResolveContestUsersDto {
        unmatched_usernames: request
            .usernames
            .into_iter()
            .zip(usernames)
            .filter(|(_, key)| !matched_usernames.contains(key))
            .map(|(original, _)| original)
            .collect(),
        unmatched_student_nos: request
            .student_nos
            .into_iter()
            .zip(student_nos)
            .filter(|(_, key)| !matched_student_nos.contains(key))
            .map(|(original, _)| original)
            .collect(),
        matched,
    })
}

pub(super) async fn list(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
) -> AppResult<Vec<ContestUserDto>> {
    let role = read_access(pool, id, Some(actor), ContestPolicy::StaffView)
        .await?
        .role(Some(actor));
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    role.require_view()?;
    sqlx::query_as(
        "SELECT u.id AS user_id, u.username, u.nickname, u.student_no, u.is_disabled,
                (u.expire_at IS NOT NULL AND u.expire_at <= NOW()) AS is_expired
         FROM contest_user cu
         JOIN user_account u ON u.id = cu.user_id WHERE cu.contest_id = $1 ORDER BY u.id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)
}

pub(super) async fn add(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    audit: Audit<'_>,
    users: &[UserId],
) -> AppResult<()> {
    ContestPolicy::StaffManage
        .cached(Some(audit.actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission_prefix(
        &principal,
        rhenium_auth::perm::CONTEST_UPDATE,
    )?;
    access.role(Some(&principal)).require_manage()?;
    let users = existing_users(&mut tx, users, 1, 1000, None).await?;
    insert_participants(&mut tx, id, &users).await?;
    record_admin_operation(
        &mut tx,
        audit,
        "IMPORT",
        "CONTEST",
        Some(id.get()),
        "添加竞赛选手",
        Some(serde_json::json!({"user_ids": users})),
    )
    .await?;
    bump_cache_epoch(&mut tx, "contest_rel", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    cache.invalidate_many(&[RedisKey::ContestRank(id)]).await;
    Ok(())
}

pub(super) async fn remove_many(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    audit: Audit<'_>,
    users: &[UserId],
) -> AppResult<()> {
    remove_many_with_invalidation(pool, id, audit, users, async || {
        cache.invalidate_many(&[RedisKey::ContestRank(id)]).await;
    })
    .await
}

async fn remove_many_with_invalidation(
    pool: &PgPool,
    id: ContestId,
    audit: Audit<'_>,
    users: &[UserId],
    invalidate_rank: impl AsyncFnOnce(),
) -> AppResult<()> {
    ContestPolicy::StaffManage
        .cached(Some(audit.actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission_prefix(
        &principal,
        rhenium_auth::perm::CONTEST_UPDATE,
    )?;
    access.role(Some(&principal)).require_manage()?;
    if !(1..=1000).contains(&users.len()) {
        return Err(validation_error("待移除用户数量必须在 1 至 1000 之间"));
    }

    let mut users = users.to_vec();
    users.sort_unstable();
    users.dedup();
    let mut removed_ids: Vec<UserId> = sqlx::query_scalar(
        "DELETE FROM contest_user WHERE contest_id = $1 AND user_id = ANY($2::bigint[]) RETURNING user_id",
    )
    .bind(id)
    .bind(&users)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    removed_ids.sort_unstable();
    record_admin_operation(
        &mut tx,
        audit,
        "DELETE",
        "CONTEST",
        Some(id.get()),
        "批量移除竞赛选手",
        Some(serde_json::json!({
            "user_ids": users,
            "removed_user_ids": removed_ids,
            "removed_count": removed_ids.len(),
        })),
    )
    .await?;
    bump_cache_epoch(&mut tx, "contest_rel", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    invalidate_rank().await;
    Ok(())
}

pub(super) async fn remove(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    audit: Audit<'_>,
    user: UserId,
) -> AppResult<()> {
    ContestPolicy::StaffManage
        .cached(Some(audit.actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission_prefix(
        &principal,
        rhenium_auth::perm::CONTEST_UPDATE,
    )?;
    access.role(Some(&principal)).require_manage()?;
    sqlx::query("DELETE FROM contest_user WHERE contest_id=$1 AND user_id=$2")
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    record_admin_operation(
        &mut tx,
        audit,
        "DELETE",
        "CONTEST",
        Some(id.get()),
        "移除竞赛选手",
        Some(serde_json::json!({"user_id": user})),
    )
    .await?;
    bump_cache_epoch(&mut tx, "contest_rel", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    cache.invalidate_many(&[RedisKey::ContestRank(id)]).await;
    Ok(())
}

pub(super) async fn replace_collaborators(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    audit: Audit<'_>,
    users: &[UserId],
) -> AppResult<()> {
    ContestPolicy::StaffFull
        .cached(Some(audit.actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission_prefix(
        &principal,
        rhenium_auth::perm::CONTEST_UPDATE,
    )?;
    access.role(Some(&principal)).require_full_manage()?;
    let users = active_users(&mut tx, users, 0, 50, Some(access.creator_id)).await?;
    sqlx::query("DELETE FROM contest_collaborator WHERE contest_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    insert_collaborators(&mut tx, id, &users).await?;
    record_admin_operation(
        &mut tx,
        audit,
        "UPDATE",
        "CONTEST",
        Some(id.get()),
        "更新竞赛协作者",
        Some(serde_json::json!({"user_ids": users})),
    )
    .await?;
    bump_cache_epoch(&mut tx, "contest_rel", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    cache.invalidate_many(&[RedisKey::ContestRank(id)]).await;
    Ok(())
}

pub(super) async fn insert_participants(
    conn: &mut PgConnection,
    id: ContestId,
    users: &[UserId],
) -> AppResult<()> {
    sqlx::query("INSERT INTO contest_user (contest_id, user_id) SELECT $1, UNNEST($2::bigint[]) ON CONFLICT DO NOTHING")
        .bind(id).bind(users).execute(conn).await.map_err(AppError::internal)?;
    Ok(())
}

pub(super) async fn insert_collaborators(
    conn: &mut PgConnection,
    id: ContestId,
    users: &[UserId],
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO contest_collaborator (contest_id, user_id) SELECT $1, UNNEST($2::bigint[])",
    )
    .bind(id)
    .bind(users)
    .execute(conn)
    .await
    .map_err(AppError::internal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contest::validation;
    use axum::http::StatusCode;
    use rhenium_auth::perm;
    use rhenium_core::{ErrorCode, RequestContext};
    use serde_json::{json, Value};

    async fn insert_account(
        pool: &PgPool,
        username: &str,
        student_no: Option<&str>,
        is_disabled: bool,
        expires: bool,
    ) -> AppResult<UserId> {
        sqlx::query_scalar(
            "INSERT INTO user_account (username, nickname, password_hash, student_no, is_disabled, expire_at)
             VALUES ($1, $1, 'fixture', $2, $3,
               CASE WHEN $4 THEN NOW() - INTERVAL '1 day' ELSE NULL END)
             RETURNING id",
        )
        .bind(username)
        .bind(student_no)
        .bind(is_disabled)
        .bind(expires)
        .fetch_one(pool)
        .await
        .map_err(AppError::internal)
    }

    fn session(id: UserId, username: &str) -> AuthSession {
        AuthSession {
            user_id: id,
            username: username.to_owned(),
            roles: vec![rhenium_auth::role::SYSADMIN.to_owned()],
            perms: vec![
                rhenium_auth::perm::CONTEST_VIEW_ALL.to_owned(),
                rhenium_auth::perm::CONTEST_UPDATE_ALL.to_owned(),
            ],
            login_ip: None,
            login_at: None,
        }
    }

    async fn batch_fixture(pool: &PgPool) -> sqlx::Result<()> {
        sqlx::raw_sql(
            "INSERT INTO user_account (id, username, nickname, password_hash)
             SELECT id, 'fixture' || id, 'Fixture', 'fixture' FROM generate_series(1, 1004) AS id;
             INSERT INTO permission (name, code) VALUES
                 ('fixture contest update', 'contest:update'),
                 ('fixture contest view all', 'contest:view:all') ON CONFLICT (code) DO NOTHING;
             INSERT INTO role (name, code) VALUES
                 ('roster editor', 'roster_editor'), ('roster viewer', 'roster_viewer');
             INSERT INTO role_permission (role_id, permission_id)
             SELECT r.id, p.id FROM role r CROSS JOIN permission p
             WHERE (r.code IN ('roster_editor', 'roster_viewer') AND p.code = 'contest:update')
                OR (r.code = 'roster_viewer' AND p.code = 'contest:view:all');
             INSERT INTO user_role (user_id, role_id)
             SELECT u.id, r.id FROM user_account u JOIN role r ON r.code =
                 CASE WHEN u.id = 3 THEN 'roster_viewer' ELSE 'roster_editor' END
             WHERE u.id BETWEEN 1 AND 4;
             INSERT INTO contest (id, creator_id, title, start_time, end_time)
             VALUES (10, 1, 'Target', NOW(), NOW() + INTERVAL '1 hour'),
                    (20, 1, 'Other', NOW(), NOW() + INTERVAL '1 hour');
             INSERT INTO contest_collaborator (contest_id, user_id) VALUES (10, 2);
             INSERT INTO contest_user (contest_id, user_id) VALUES
                 (10, 6), (10, 5), (20, 5), (20, 6);
             INSERT INTO cache_epoch (scope, entity_id, version)
             VALUES ('contest_rel', 10, 7), ('contest_rank', 10, 14);",
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    fn batch_actor(id: i64, perms: &[&str]) -> AuthSession {
        let username = format!("fixture{id}");
        AuthSession {
            user_id: UserId::new(id).unwrap(),
            username,
            roles: vec![],
            perms: perms
                .iter()
                .map(|&permission| permission.to_owned())
                .collect(),
            login_ip: None,
            login_at: None,
        }
    }

    fn batch_context() -> RequestContext {
        RequestContext {
            trace_id: "batch-removal-test".to_owned(),
            client_ip: None,
        }
    }

    async fn roster(pool: &PgPool, id: ContestId) -> sqlx::Result<Vec<i64>> {
        sqlx::query_scalar(
            "SELECT user_id FROM contest_user WHERE contest_id = $1 ORDER BY user_id",
        )
        .bind(id)
        .fetch_all(pool)
        .await
    }

    async fn roster_epochs(pool: &PgPool, id: ContestId) -> sqlx::Result<Vec<(String, i64)>> {
        sqlx::query_as(
            "SELECT scope, version FROM cache_epoch
             WHERE entity_id = $1 AND scope IN ('contest_rel', 'contest_rank') ORDER BY scope",
        )
        .bind(id)
        .fetch_all(pool)
        .await
    }

    async fn batch_audits(pool: &PgPool, id: ContestId) -> sqlx::Result<Vec<(i64, Value)>> {
        sqlx::query_as("SELECT user_id, detail FROM operation_log WHERE target_id = $1 ORDER BY id")
            .bind(id)
            .fetch_all(pool)
            .await
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn remove_many_audits_partial_and_empty_removals_and_preserves_other_contests(
        pool: PgPool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        batch_fixture(&pool).await?;
        let contest = ContestId::new(10).unwrap();
        let other = ContestId::new(20).unwrap();
        let requested = [7, 6, 5, 6].map(|id| UserId::new(id).unwrap());
        let context = batch_context();
        let mut invalidations = 0;
        let mut expected_audits = Vec::new();
        for (actor_id, removed_ids) in [(1, vec![5, 6]), (2, vec![])] {
            let actor = batch_actor(actor_id, &[perm::CONTEST_UPDATE]);
            let audit = Audit {
                actor: &actor,
                context: &context,
            };
            expected_audits.push((
                actor_id,
                json!({
                    "user_ids": [5, 6, 7], "removed_user_ids": removed_ids,
                    "removed_count": removed_ids.len(),
                }),
            ));
            let before_epochs = roster_epochs(&pool, contest).await?;
            let expected_epochs: Vec<_> = before_epochs
                .into_iter()
                .map(|(scope, version)| (scope, version + 1))
                .collect();
            assert_eq!(expected_epochs.len(), 2);

            remove_many_with_invalidation(&pool, contest, audit, &requested, async || {
                // Reads through a separate connection see the committed changes at invalidation.
                assert!(roster(&pool, contest).await.unwrap().is_empty());
                assert_eq!(batch_audits(&pool, contest).await.unwrap(), expected_audits);
                assert_eq!(
                    roster_epochs(&pool, contest).await.unwrap(),
                    expected_epochs
                );
                invalidations += 1;
            })
            .await?;
            assert_eq!(invalidations, actor_id);
            assert_eq!(roster(&pool, other).await?, vec![5, 6]);
            assert!(batch_audits(&pool, other).await?.is_empty());
            assert!(roster_epochs(&pool, other).await?.is_empty());
        }
        Ok(())
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn remove_many_checks_permissions_then_raw_count_and_accepts_one_thousand(
        pool: PgPool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        batch_fixture(&pool).await?;
        let contest = ContestId::new(10).unwrap();
        let context = batch_context();
        for actor in [
            batch_actor(3, &[perm::CONTEST_UPDATE, perm::CONTEST_VIEW_ALL]),
            batch_actor(4, &[perm::CONTEST_UPDATE]),
        ] {
            let audit = Audit {
                actor: &actor,
                context: &context,
            };
            let enrolled = [UserId::new(5).unwrap()];
            for ids in [&[][..], &enrolled] {
                let error = remove_many_with_invalidation(&pool, contest, audit, ids, async || {
                    unreachable!("unauthorized removal must not invalidate cache")
                })
                .await
                .unwrap_err();
                assert!(matches!(
                    error,
                    AppError::Business {
                        code: ErrorCode::PermResourceOwnershipRequired,
                        ..
                    }
                ));
                assert_eq!(
                    ErrorCode::PermResourceOwnershipRequired.default_http_status(),
                    StatusCode::FORBIDDEN
                );
            }
        }

        let actor = batch_actor(2, &[perm::CONTEST_UPDATE]);
        let audit = Audit {
            actor: &actor,
            context: &context,
        };
        let distinct: Vec<_> = (4..=1004).map(|id| UserId::new(id).unwrap()).collect();
        let duplicates = vec![UserId::new(5).unwrap(); 1001];
        for ids in [&[][..], &distinct, &duplicates] {
            let error = remove_many_with_invalidation(&pool, contest, audit, ids, async || {
                unreachable!("invalid removal must not invalidate cache")
            })
            .await
            .unwrap_err();
            assert!(matches!(
                error,
                AppError::Business {
                    code: ErrorCode::ValidationFailed,
                    ..
                }
            ));
            assert_eq!(
                ErrorCode::ValidationFailed.default_http_status(),
                StatusCode::BAD_REQUEST
            );
        }
        assert_eq!(roster(&pool, contest).await?, vec![5, 6]);
        assert!(batch_audits(&pool, contest).await?.is_empty());

        let boundary = &distinct[1..];
        let mut conn = pool.acquire().await?;
        insert_participants(&mut conn, contest, boundary).await?;
        drop(conn);
        remove_many_with_invalidation(&pool, contest, audit, boundary, async || {}).await?;
        assert!(roster(&pool, contest).await?.is_empty());
        assert_eq!(
            batch_audits(&pool, contest).await?,
            vec![(
                2,
                json!({
                    "user_ids": boundary, "removed_user_ids": boundary, "removed_count": 1000,
                })
            )]
        );
        Ok(())
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn remove_many_rolls_back_on_audit_or_rank_epoch_write_failure(
        pool: PgPool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        batch_fixture(&pool).await?;
        let contest = ContestId::new(10).unwrap();
        let actor = batch_actor(1, &[perm::CONTEST_UPDATE]);
        let context = batch_context();
        let audit = Audit {
            actor: &actor,
            context: &context,
        };
        let users = [5, 6].map(|id| UserId::new(id).unwrap());
        let before_epochs = roster_epochs(&pool, contest).await?;
        for (inject, cleanup, constraint) in [
            (
                "ALTER TABLE operation_log ADD CONSTRAINT reject_roster_audit CHECK (summary <> '批量移除竞赛选手')",
                "ALTER TABLE operation_log DROP CONSTRAINT reject_roster_audit",
                "reject_roster_audit",
            ),
            (
                "ALTER TABLE cache_epoch ADD CONSTRAINT reject_roster_epoch CHECK (scope <> 'contest_rank') NOT VALID",
                "ALTER TABLE cache_epoch DROP CONSTRAINT reject_roster_epoch",
                "reject_roster_epoch",
            ),
        ] {
            sqlx::query(inject).execute(&pool).await?;
            let error = remove_many_with_invalidation(&pool, contest, audit, &users, async || {
                unreachable!("rolled-back removal must not invalidate cache")
            }).await.unwrap_err();
            sqlx::query(cleanup).execute(&pool).await?;
            assert!(matches!(error, AppError::Internal(detail) if detail.contains(constraint)));
            assert_eq!(roster(&pool, contest).await?, vec![5, 6]);
            assert!(batch_audits(&pool, contest).await?.is_empty());
            assert_eq!(roster_epochs(&pool, contest).await?, before_epochs);
        }
        Ok(())
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn resolve_keeps_raw_identifiers_matches_inactive_accounts_and_reports_columns_independently(
        pool: PgPool,
    ) -> AppResult<()> {
        let alice = insert_account(&pool, "alice", Some("STU1"), false, false).await?;
        let disabled = insert_account(&pool, "disabled", Some("STUD"), true, false).await?;
        let expired = insert_account(&pool, "expired", Some("STUE"), false, true).await?;

        let result = resolve(
            &pool,
            ResolveContestUsersRequest {
                usernames: vec![
                    "  Alice  ".to_owned(),
                    "ALICE".to_owned(),
                    "  nobody  ".to_owned(),
                    "disabled".to_owned(),
                ],
                student_nos: vec![
                    " STUE ".to_owned(),
                    " MISSING ".to_owned(),
                    " stu1 ".to_owned(),
                    "STUD".to_owned(),
                ],
            },
        )
        .await?;

        assert_eq!(
            result
                .matched
                .iter()
                .map(|user| user.user_id)
                .collect::<Vec<_>>(),
            vec![alice, disabled, expired]
        );
        assert_eq!(result.unmatched_usernames, vec!["  nobody  "]);
        assert_eq!(result.unmatched_student_nos, vec![" MISSING ", " stu1 "]);
        let inactive = result
            .matched
            .iter()
            .map(|user| (user.user_id, (user.is_disabled, user.is_expired)))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(inactive[&alice], (false, false));
        assert_eq!(inactive[&disabled], (true, false));
        assert_eq!(inactive[&expired], (false, true));
        Ok(())
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn participant_and_collaborator_projections_include_current_account_status(
        pool: PgPool,
    ) -> AppResult<()> {
        let owner = insert_account(&pool, "owner", None, false, false).await?;
        let disabled = insert_account(&pool, "disabled", None, true, false).await?;
        let expired = insert_account(&pool, "expired", None, false, true).await?;
        let contest: ContestId = sqlx::query_scalar(
            "INSERT INTO contest (creator_id, title, start_time, end_time)
             VALUES ($1, 'Roster status', NOW(), NOW() + INTERVAL '1 hour') RETURNING id",
        )
        .bind(owner)
        .fetch_one(&pool)
        .await
        .map_err(AppError::internal)?;
        let mut conn = pool.acquire().await.map_err(AppError::internal)?;
        insert_participants(&mut conn, contest, &[disabled, expired]).await?;
        sqlx::query(
            "INSERT INTO contest_collaborator (contest_id, user_id) VALUES ($1, $2), ($1, $3)",
        )
        .bind(contest)
        .bind(disabled)
        .bind(expired)
        .execute(&pool)
        .await
        .map_err(AppError::internal)?;

        let actor = session(owner, "owner");
        let roster = list(&pool, contest, &actor).await?;
        assert_eq!(roster.len(), 2);
        assert!(roster
            .iter()
            .any(|user| user.user_id == disabled && user.is_disabled));
        assert!(roster
            .iter()
            .any(|user| user.user_id == expired && user.is_expired));

        let detail = super::super::views::admin_detail(&pool, contest, &actor).await?;
        assert_eq!(detail.collaborators.len(), 2);
        assert!(detail
            .collaborators
            .iter()
            .any(|user| user.user_id == disabled && user.is_disabled));
        assert!(detail
            .collaborators
            .iter()
            .any(|user| user.user_id == expired && user.is_expired));
        Ok(())
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn existing_users_accept_inactive_accounts_and_reject_missing_ids(
        pool: PgPool,
    ) -> AppResult<()> {
        let disabled = insert_account(&pool, "disabled", None, true, false).await?;
        let expired = insert_account(&pool, "expired", None, false, true).await?;
        let mut tx = pool.begin().await.map_err(AppError::internal)?;

        assert_eq!(
            validation::existing_users(&mut tx, &[disabled], 1, 1, None).await?,
            vec![disabled]
        );
        assert_eq!(
            validation::existing_users(&mut tx, &[expired], 1, 1, None).await?,
            vec![expired]
        );
        assert!(validation::active_users(&mut tx, &[disabled], 1, 1, None)
            .await
            .is_err());
        assert!(validation::active_users(&mut tx, &[expired], 1, 1, None)
            .await
            .is_err());
        assert!(
            validation::existing_users(&mut tx, &[UserId::new(999_999).unwrap()], 1, 1, None)
                .await
                .is_err()
        );
        Ok(())
    }
}
