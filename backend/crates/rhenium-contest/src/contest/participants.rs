use rhenium_auth::authz::ContestPolicy;
use std::collections::HashSet;

use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::db::bump_cache_epoch;
use sqlx::{PgConnection, PgPool};

use super::{dto::*, validation::active_users};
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
        .map(|name| validate_text(name, 64, true))
        .collect::<AppResult<Vec<_>>>()?;
    let student_nos = request
        .student_nos
        .iter()
        .map(|number| validate_text(number, 32, true))
        .collect::<AppResult<Vec<_>>>()?;
    let matched: Vec<ContestUserDto> = sqlx::query_as(
        "SELECT id AS user_id, username, nickname, student_no FROM user_account
         WHERE NOT is_disabled AND (expire_at IS NULL OR expire_at > NOW())
           AND (username = ANY($1) OR student_no = ANY($2)) ORDER BY id",
    )
    .bind(&usernames)
    .bind(&student_nos)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)?;
    let names: HashSet<_> = matched.iter().map(|user| user.username.as_str()).collect();
    let numbers: HashSet<_> = matched
        .iter()
        .filter_map(|user| user.student_no.as_deref())
        .collect();
    Ok(ResolveContestUsersDto {
        unmatched_usernames: usernames
            .into_iter()
            .filter(|name| !names.contains(name))
            .map(str::to_owned)
            .collect(),
        unmatched_student_nos: student_nos
            .into_iter()
            .filter(|number| !numbers.contains(number))
            .map(str::to_owned)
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
        "SELECT u.id AS user_id, u.username, u.nickname, u.student_no FROM contest_user cu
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
    let users = active_users(&mut tx, users, 1, 1000, None).await?;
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
