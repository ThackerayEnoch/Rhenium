pub mod dto;

use crate::auth::{
    build_clear_session_cookie, load_permissions, load_role_badges, map_user_write_error,
};
use crate::profile::dto::{
    ChangePasswordRequest, CurrentUserDto, FirstPasswordRequest, PublicUserProfileDto,
    UpdateMyProfileRequest, UserRankItemDto,
};
use crate::shared::{
    normalize_email, validate_nickname, EmptyResponse, RoleBadgeDto, UserProfileFields,
    UserStatsDto,
};
use axum::extract::{Path, Query, State};
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rhenium_auth::{
    hash_password, perm, validate_strong_password_with_policy, verify_password, AuthSession,
    CurrentUser, PasswordPolicyConfig, PolicyGuard, SessionConfig, SessionStore, VerifyOutcome,
};
use rhenium_core::{
    ApiResponse, AppError, AppResult, ContestId, ErrorCode, NormalizedPage, PageData, PageQuery,
    UserId, UtcDateTime,
};
use rhenium_infra::cache::{Block1CacheFamily, CacheClient, CacheLoadSpec, RedisKey};
use rhenium_infra::db::{
    bump_cache_epoch, bump_cache_epochs_batch, enqueue_session_revocations, in_transaction, PgPool,
};
use std::collections::HashMap;

#[derive(sqlx::FromRow)]
struct ProfileRow {
    id: UserId,
    username: String,
    nickname: String,
    email: Option<String>,
    student_no: Option<String>,
    avatar_url: Option<String>,
    profile: serde_json::Value,
    password_initialized: bool,
    expire_at: Option<UtcDateTime>,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
    solved_count: i32,
    submission_count: i32,
    ac_count: i32,
    last_solved_at: Option<UtcDateTime>,
    global_rank: Option<i64>,
}

const PROFILE_QUERY: &str = "
    WITH ranked AS (
        SELECT ua.id, ROW_NUMBER() OVER (ORDER BY COALESCE(us.solved_count,0) DESC,
            COALESCE(us.submission_count,0) ASC, us.last_solved_at ASC NULLS LAST, ua.id ASC) AS global_rank
        FROM user_account ua LEFT JOIN user_statistics us ON us.user_id = ua.id WHERE ua.is_disabled = FALSE
    )
    SELECT ua.id, ua.username, ua.nickname, ua.email, ua.student_no, ua.avatar_url, ua.profile,
        ua.password_initialized, ua.expire_at, ua.created_at, ua.updated_at,
        COALESCE(us.solved_count,0) AS solved_count, COALESCE(us.submission_count,0) AS submission_count,
        COALESCE(us.ac_count,0) AS ac_count, us.last_solved_at, ranked.global_rank
    FROM user_account ua LEFT JOIN user_statistics us ON us.user_id = ua.id
    LEFT JOIN ranked ON ranked.id = ua.id WHERE ua.id = $1";

impl ProfileRow {
    fn stats(&self) -> AppResult<UserStatsDto> {
        Ok(UserStatsDto {
            solved_count: self.solved_count,
            submission_count: self.submission_count,
            ac_count: self.ac_count,
            last_solved_at: self.last_solved_at,
            rank: self
                .global_rank
                .map(u64::try_from)
                .transpose()
                .map_err(AppError::internal)?,
        })
    }
}

async fn load_profile_row(pool: &PgPool, id: UserId) -> AppResult<ProfileRow> {
    sqlx::query_as(PROFILE_QUERY)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(user_not_found)
}

fn user_not_found() -> AppError {
    AppError::biz(ErrorCode::UserNotFound, "用户不存在")
}

#[utoipa::path(get, path = "/api/users/me", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), responses((status = 200, body = ApiResponse<CurrentUserDto>)))]
pub async fn get_me(
    State(pool): State<PgPool>,
    CurrentUser(session): CurrentUser,
) -> AppResult<ApiResponse<CurrentUserDto>> {
    Ok(ApiResponse::ok(
        load_current_user(&pool, session.user_id).await?,
    ))
}

async fn load_current_user(pool: &PgPool, id: UserId) -> AppResult<CurrentUserDto> {
    let row = load_profile_row(pool, id).await?;
    let stats = row.stats()?;
    let roles = load_role_badges(pool, &[id])
        .await?
        .into_iter()
        .map(|(_, badge)| badge)
        .collect();
    let perms = load_permissions(pool, id).await?;
    Ok(CurrentUserDto {
        id: row.id,
        username: row.username,
        nickname: row.nickname,
        email: row.email,
        student_no: row.student_no,
        avatar_url: row.avatar_url,
        profile: UserProfileFields::from_stored(&row.profile),
        password_initialized: row.password_initialized,
        expire_at: row.expire_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
        roles,
        perms,
        stats,
    })
}

#[utoipa::path(put, path = "/api/users/me", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = UpdateMyProfileRequest,
    responses((status = 200, body = EmptyResponse), (status = 403, description = "Nickname permission required"), (status = 409, description = "Email already exists")))]
pub async fn update_me(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(session): CurrentUser,
    Json(request): Json<UpdateMyProfileRequest>,
) -> AppResult<ApiResponse<()>> {
    let id = session.user_id;
    let contests = update_profile(&pool, session, request).await?;
    invalidate_profile_and_contests(&cache, id, contests).await;
    Ok(ApiResponse::empty())
}

async fn update_profile(
    pool: &PgPool,
    session: AuthSession,
    request: UpdateMyProfileRequest,
) -> AppResult<Vec<ContestId>> {
    let nickname = request
        .nickname
        .as_deref()
        .map(validate_nickname)
        .transpose()?;
    let email = request.email.as_deref().map(normalize_email).transpose()?;
    if let Some(profile) = &request.profile {
        profile.validate()?;
    }
    in_transaction(pool, move |transaction| {
        Box::pin(async move {
            let (old_nickname, old_email, mut profile): (
                String,
                Option<String>,
                serde_json::Value,
            ) = sqlx::query_as(
                "SELECT nickname, email, profile FROM user_account WHERE id = $1 FOR UPDATE",
            )
            .bind(session.user_id)
            .fetch_optional(&mut **transaction)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(user_not_found)?;
            let session = rhenium_auth::authz::tx_check::actor(transaction, &session).await?;
            let nickname_changed = nickname
                .as_ref()
                .is_some_and(|nickname| nickname != &old_nickname);
            if nickname_changed {
                PolicyGuard::require_permission(&session, perm::USER_UPDATE_NICKNAME)?;
            }
            if let Some(patch) = request.profile {
                patch.merge_into(&mut profile)?;
            }
            sqlx::query(
                "UPDATE user_account SET nickname = $1, email = $2, profile = $3 WHERE id = $4",
            )
            .bind(nickname.unwrap_or(old_nickname))
            .bind(email.unwrap_or(old_email))
            .bind(profile)
            .bind(session.user_id)
            .execute(&mut **transaction)
            .await
            .map_err(map_user_write_error)?;
            bump_cache_epoch(transaction, "user_profile", session.user_id.get()).await?;
            if nickname_changed {
                bump_creator_contest_meta(transaction, session.user_id).await
            } else {
                Ok(Vec::new())
            }
        })
    })
    .await
}

pub(crate) async fn bump_creator_contest_meta(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    creator: UserId,
) -> AppResult<Vec<ContestId>> {
    let contests: Vec<ContestId> =
        sqlx::query_scalar("SELECT id FROM contest WHERE creator_id=$1 ORDER BY id")
            .bind(creator)
            .fetch_all(&mut **transaction)
            .await
            .map_err(AppError::internal)?;
    let ids: Vec<_> = contests.iter().map(|id| id.get()).collect();
    bump_cache_epochs_batch(transaction, "contest_meta", &ids).await?;
    Ok(contests)
}

pub(crate) async fn invalidate_profile_and_contests(
    cache: &CacheClient,
    id: UserId,
    contests: Vec<ContestId>,
) {
    let mut keys = vec![RedisKey::UserProfile(id)];
    keys.extend(contests.into_iter().map(RedisKey::ContestInfo));
    cache.invalidate_many(&keys).await;
}

#[utoipa::path(put, path = "/api/users/me/password", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = ChangePasswordRequest,
    responses((status = 200, body = EmptyResponse), (status = 400, description = "Password mismatch or invalid new password")))]
pub async fn change_password(
    State(pool): State<PgPool>,
    State(store): State<SessionStore>,
    State(policy): State<PasswordPolicyConfig>,
    State(config): State<SessionConfig>,
    CurrentUser(session): CurrentUser,
    Json(request): Json<ChangePasswordRequest>,
) -> AppResult<Response> {
    let epoch = replace_password(
        &pool,
        &session,
        Some(request.old_password),
        request.new_password,
        policy,
    )
    .await?;
    if let Some(epoch) = epoch {
        store
            .try_complete_session_revocation(session.user_id, epoch)
            .await;
    }
    Ok((
        [(SET_COOKIE, build_clear_session_cookie(config))],
        ApiResponse::empty(),
    )
        .into_response())
}

#[utoipa::path(put, path = "/api/users/me/password/first", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = FirstPasswordRequest,
    responses((status = 200, body = EmptyResponse), (status = 400, description = "Password already initialized or invalid new password")))]
pub async fn first_password(
    State(pool): State<PgPool>,
    State(policy): State<PasswordPolicyConfig>,
    CurrentUser(session): CurrentUser,
    Json(request): Json<FirstPasswordRequest>,
) -> AppResult<ApiResponse<()>> {
    replace_password(&pool, &session, None, request.new_password, policy).await?;
    Ok(ApiResponse::empty())
}

async fn replace_password(
    pool: &PgPool,
    session: &AuthSession,
    old_password: Option<String>,
    new_password: String,
    policy: PasswordPolicyConfig,
) -> AppResult<Option<i64>> {
    let id = session.user_id;
    validate_strong_password_with_policy(&new_password, policy)?;
    let (stored, initialized): (String, bool) = sqlx::query_as(
        "SELECT password_hash, password_initialized FROM user_account WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(user_not_found)?;
    let revoke = old_password.is_some();
    if let Some(password) = old_password {
        if matches!(
            verify_password(password, stored.clone()).await?,
            VerifyOutcome::Invalid
        ) {
            return Err(password_mismatch());
        }
    } else if initialized {
        return Err(password_already_initialized());
    }
    let hash = hash_password(new_password).await?;
    let session = session.clone();
    in_transaction(pool, move |tx| Box::pin(async move {
        let (current, initialized): (String, bool) =
            sqlx::query_as("SELECT password_hash, password_initialized FROM user_account WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut **tx)
                .await
                .map_err(AppError::internal)?
                .ok_or_else(user_not_found)?;
        rhenium_auth::authz::tx_check::actor(tx, &session).await?;
        if !revoke && initialized {
            return Err(password_already_initialized());
        }
        if current != stored {
            return Err(password_mismatch());
        }
        sqlx::query("UPDATE user_account SET password_hash = $1, password_initialized = TRUE WHERE id = $2")
            .bind(hash)
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(AppError::internal)?;
        bump_cache_epoch(tx, "user_profile", id.get()).await?;
        if revoke {
            let epoch = bump_cache_epoch(tx, "user_session", id.get()).await?;
            enqueue_session_revocations(tx, &[(id.get(), epoch)]).await?;
            Ok(Some(epoch))
        } else {
            Ok(None)
        }
    })).await
}

fn password_mismatch() -> AppError {
    AppError::biz(ErrorCode::UserPasswordMismatch, "原密码错误")
}

fn password_already_initialized() -> AppError {
    AppError::biz(ErrorCode::BadRequest, "密码已完成初始化")
}

async fn load_public_profile(
    conn: &mut sqlx::PgConnection,
    id: UserId,
) -> AppResult<Option<PublicUserProfileDto>> {
    let row: Option<ProfileRow> = sqlx::query_as(PROFILE_QUERY)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(AppError::internal)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let stats = row.stats()?;
    let roles = load_role_badges(&mut *conn, &[id])
        .await?
        .into_iter()
        .map(|(_, badge)| badge)
        .collect();
    Ok(Some(PublicUserProfileDto {
        id: row.id,
        username: row.username,
        nickname: row.nickname,
        avatar_url: row.avatar_url,
        profile: UserProfileFields::from_stored(&row.profile),
        roles,
        stats,
        created_at: row.created_at,
    }))
}

#[derive(sqlx::FromRow)]
struct RankRow {
    id: UserId,
    username: String,
    nickname: String,
    avatar_url: Option<String>,
    solved_count: i32,
    submission_count: i32,
    ac_count: i32,
    last_solved_at: Option<UtcDateTime>,
}

#[utoipa::path(get, operation_id = "user_rank", path = "/api/users/rank", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("page" = Option<u32>, Query), ("page_size" = Option<u32>, Query)),
    responses((status = 200, body = ApiResponse<PageData<UserRankItemDto>>)))]
pub async fn rank(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<PageData<UserRankItemDto>>> {
    let page = query.validate()?;
    let data = if page.page_size == PageQuery::default().page_size {
        let epoch_tuple = "e0".to_owned();
        let tag = format!(
            "{}_{}_{}",
            Block1CacheFamily::UserRankPage.tag_prefix(),
            page.page,
            epoch_tuple
        );
        cache
            .get_or_load_locked(
                CacheLoadSpec::new(
                    &tag,
                    &epoch_tuple,
                    15_000,
                    (ErrorCode::UserNotFound, "排行榜不存在"),
                    cache.cache_config(),
                ),
                move || async move { Ok(Some(load_rank_page(&pool, page).await?)) },
            )
            .await?
    } else {
        load_rank_page(&pool, page).await?
    };
    Ok(ApiResponse::ok(data))
}

async fn load_rank_page(
    pool: &PgPool,
    page: NormalizedPage,
) -> AppResult<PageData<UserRankItemDto>> {
    let mut tx = rhenium_infra::db::begin_read_snapshot(pool).await?;
    let total: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM user_account WHERE is_disabled = FALSE")
            .fetch_one(&mut *tx)
            .await
            .map_err(AppError::internal)?;
    let rows: Vec<RankRow> = sqlx::query_as("SELECT ua.id, ua.username, ua.nickname, ua.avatar_url,
        COALESCE(us.solved_count,0) AS solved_count, COALESCE(us.submission_count,0) AS submission_count,
        COALESCE(us.ac_count,0) AS ac_count, us.last_solved_at FROM user_account ua
        LEFT JOIN user_statistics us ON us.user_id = ua.id WHERE ua.is_disabled = FALSE
        ORDER BY COALESCE(us.solved_count,0) DESC, COALESCE(us.submission_count,0) ASC,
        us.last_solved_at ASC NULLS LAST, ua.id ASC LIMIT $1 OFFSET $2")
        .bind(page.limit).bind(page.offset).fetch_all(&mut *tx).await.map_err(AppError::internal)?;
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let mut badges: HashMap<UserId, Vec<RoleBadgeDto>> = HashMap::new();
    if !ids.is_empty() {
        for (id, badge) in load_role_badges(&mut *tx, &ids).await? {
            badges.entry(id).or_default().push(badge);
        }
    }
    tx.commit().await.map_err(AppError::internal)?;
    let items = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| UserRankItemDto {
            rank: page.offset as u64 + index as u64 + 1,
            id: row.id,
            username: row.username,
            nickname: row.nickname,
            avatar_url: row.avatar_url,
            roles: badges.remove(&row.id).unwrap_or_default(),
            solved_count: row.solved_count,
            submission_count: row.submission_count,
            ac_count: row.ac_count,
            last_solved_at: row.last_solved_at,
        })
        .collect();
    Ok(PageData::new(items, total, page.page, page.page_size))
}

#[utoipa::path(get, path = "/api/users/{id}", tag = "user", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = UserId, Path)),
    responses((status = 200, body = ApiResponse<PublicUserProfileDto>), (status = 404, description = "User not found")))]
pub async fn get_public_profile(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Path(id): Path<UserId>,
) -> AppResult<ApiResponse<PublicUserProfileDto>> {
    let tag = format!(
        "{}_{}",
        Block1CacheFamily::UserProfile.tag_prefix(),
        id.get()
    );
    let profile = cache
        .get_or_load_versioned(
            &pool,
            &[("user_create", 0), ("user_profile", id.get())],
            &tag,
            600_000,
            (ErrorCode::UserNotFound, "用户不存在"),
            |conn| Box::pin(load_public_profile(conn, id)),
        )
        .await?;
    Ok(ApiResponse::ok(profile))
}
