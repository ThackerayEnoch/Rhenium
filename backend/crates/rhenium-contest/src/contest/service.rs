use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::{hash_password, verify_password, AuthSession, VerifyOutcome};
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, UtcDateTime};
use rhenium_infra::{
    cache::{CacheClient, RedisKey},
    db::{bump_cache_epoch, is_unique_violation},
};
use sqlx::{PgConnection, PgPool};

use super::{dto::*, participants, validation};
use crate::shared::{
    contest_not_found, lock_access, record_admin_operation, validate_text, Audit,
    ContestAccessMode, ContestPhase,
};

pub(super) async fn join(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    actor: &AuthSession,
    request: JoinContestRequest,
) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, _) = lock_access(&mut tx, id, actor).await?;
    if !access.is_visible {
        return Err(contest_not_found());
    }
    if access.enrolled {
        return Err(AppError::biz(
            ErrorCode::ContestAlreadyRegistered,
            "已报名此竞赛",
        ));
    }
    if access.phase(UtcDateTime::now()) == ContestPhase::Ended {
        return Err(AppError::biz(ErrorCode::ContestEnded, "竞赛已结束"));
    }
    let mode = ContestAccessMode::from_db(&access.access_mode)?;
    if mode == ContestAccessMode::Private {
        return Err(AppError::biz(
            ErrorCode::ContestRegisterClosed,
            "竞赛不开放报名",
        ));
    }
    if let Some(password) = &request.password {
        if password.contains('\0') {
            return Err(invalid_password());
        }
    }
    if mode == ContestAccessMode::Protected {
        let password = request
            .password
            .as_deref()
            .and_then(|value| validate_text(value, 64, true).ok())
            .ok_or_else(invalid_password)?;
        let hash = current_hash(&mut tx, id)
            .await?
            .ok_or_else(invalid_password)?;
        if !matches!(
            verify_password(password.to_owned(), hash).await?,
            VerifyOutcome::Verified | VerifyOutcome::VerifiedNeedsRehash
        ) {
            return Err(invalid_password());
        }
    }
    sqlx::query("INSERT INTO contest_user (contest_id, user_id) VALUES ($1, $2)")
        .bind(id)
        .bind(actor.user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            if is_unique_violation(&error, Some("contest_user_pkey")) {
                AppError::biz(ErrorCode::ContestAlreadyRegistered, "已报名此竞赛")
            } else {
                AppError::internal(error)
            }
        })?;
    bump_cache_epoch(&mut tx, "contest_rel", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    cache.invalidate_many(&[RedisKey::ContestRank(id)]).await;
    Ok(())
}

fn invalid_password() -> AppError {
    AppError::biz(ErrorCode::ContestPasswordInvalid, "竞赛口令错误")
}

async fn current_hash(conn: &mut PgConnection, id: ContestId) -> AppResult<Option<String>> {
    sqlx::query_scalar("SELECT password_hash FROM contest WHERE id = $1")
        .bind(id)
        .fetch_one(conn)
        .await
        .map_err(AppError::internal)
}

async fn password_hash(
    access_mode: ContestAccessMode,
    password: Option<&str>,
    previous: Option<String>,
) -> AppResult<Option<String>> {
    match (access_mode, password) {
        (ContestAccessMode::Protected, Some(password)) => {
            hash_password(password.trim().to_owned()).await.map(Some)
        }
        (ContestAccessMode::Protected, None) => Ok(previous),
        _ => Ok(None),
    }
}

async fn validate_update_password(
    conn: &mut PgConnection,
    id: ContestId,
    previously_protected: bool,
    request: &SaveContestRequest,
) -> AppResult<(ContestAccessMode, Option<String>)> {
    let previous = if previously_protected && request.password.is_none() {
        current_hash(conn, id).await?
    } else {
        None
    };
    let access_mode = validation::validate_contest(request, previous.is_some())?;
    let hash = password_hash(access_mode, request.password.as_deref(), previous).await?;
    Ok((access_mode, hash))
}

pub(super) async fn create(
    pool: &PgPool,
    audit: Audit<'_>,
    request: CreateContestRequest,
) -> AppResult<ContestCreatedDto> {
    let contest = request.contest;
    let access_mode = validation::validate_contest(&contest, false)?;
    let hash = password_hash(access_mode, contest.password.as_deref(), None).await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let languages = validation::lock_references(&mut tx, &contest).await?;
    // Serialize contest creation with the creator nickname and contest_meta update.
    sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR SHARE")
        .bind(audit.actor.user_id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let principal = rhenium_auth::authz::tx_check::actor(&mut tx, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission(&principal, rhenium_auth::perm::CONTEST_CREATE)?;
    let collaborators = validation::active_users(
        &mut tx,
        &request.collaborator_ids,
        0,
        50,
        Some(audit.actor.user_id),
    )
    .await?;
    let participants =
        validation::existing_users(&mut tx, &request.participant_ids, 0, 1000, None).await?;
    let id: ContestId = sqlx::query_scalar(
        "INSERT INTO contest (creator_id, title, description, access_mode, password_hash, is_visible,
          hide_admin_in_rank, open_case_result, code_share, start_time, end_time)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id",
    ).bind(audit.actor.user_id).bind(contest.title.trim()).bind(&contest.description)
        .bind(access_mode.as_str()).bind(hash).bind(contest.is_visible)
        .bind(contest.hide_admin_in_rank).bind(contest.open_case_result).bind(contest.code_share)
        .bind(contest.start_time).bind(contest.end_time).fetch_one(&mut *tx).await.map_err(AppError::internal)?;
    insert_lineup(&mut tx, id, &contest.problems, &languages).await?;
    participants::insert_collaborators(&mut tx, id, &collaborators).await?;
    participants::insert_participants(&mut tx, id, &participants).await?;
    record_admin_operation(
        &mut tx,
        audit,
        "CREATE",
        "CONTEST",
        Some(id.get()),
        "创建竞赛",
        None,
    )
    .await?;
    bump_cache_epoch(&mut tx, "contest_create", 0).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ContestCreatedDto { id })
}

pub(super) async fn update(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    audit: Audit<'_>,
    request: SaveContestRequest,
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
    let previously_protected = access.access_mode == ContestAccessMode::Protected.as_str();
    let (access_mode, hash) =
        validate_update_password(&mut tx, id, previously_protected, &request).await?;
    let languages = validation::lock_references(&mut tx, &request).await?;
    sqlx::query(
        "UPDATE contest SET title=$2, description=$3, access_mode=$4, password_hash=$5,
          is_visible=$6, hide_admin_in_rank=$7, open_case_result=$8, code_share=$9,
          start_time=$10, end_time=$11 WHERE id=$1",
    )
    .bind(id)
    .bind(request.title.trim())
    .bind(&request.description)
    .bind(access_mode.as_str())
    .bind(hash)
    .bind(request.is_visible)
    .bind(request.hide_admin_in_rank)
    .bind(request.open_case_result)
    .bind(request.code_share)
    .bind(request.start_time)
    .bind(request.end_time)
    .execute(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    let mut affected: Vec<ProblemId> = sqlx::query_scalar(
        "DELETE FROM contest_problem WHERE contest_id = $1 RETURNING problem_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    sqlx::query("DELETE FROM contest_language WHERE contest_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    insert_lineup(&mut tx, id, &request.problems, &languages).await?;
    record_admin_operation(
        &mut tx,
        audit,
        "UPDATE",
        "CONTEST",
        Some(id.get()),
        "更新竞赛",
        None,
    )
    .await?;
    bump_cache_epoch(&mut tx, "contest_meta", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_problem_proj", id.get()).await?;
    bump_cache_epoch(&mut tx, "contest_rank", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    affected.extend(request.problems.iter().map(|problem| problem.problem_id));
    affected.sort_unstable();
    affected.dedup();
    let mut keys = vec![RedisKey::ContestInfo(id), RedisKey::ContestRank(id)];
    keys.extend(
        affected
            .into_iter()
            .map(|pid| RedisKey::ContestProblemLimits { cid: id, pid }),
    );
    cache.invalidate_many(&keys).await;
    Ok(())
}

async fn insert_lineup(
    conn: &mut PgConnection,
    id: ContestId,
    problems: &[ContestLineupEntry],
    languages: &[i64],
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO contest_problem (contest_id, problem_id, display_seq, time_limit_ms, memory_limit_mb, stack_limit_mb)
         SELECT $1, p.* FROM UNNEST($2::bigint[], $3::int[], $4::int[], $5::int[], $6::int[]) AS p",
    ).bind(id)
        .bind(problems.iter().map(|p| p.problem_id).collect::<Vec<_>>())
        .bind(problems.iter().map(|p| p.display_seq).collect::<Vec<_>>())
        .bind(problems.iter().map(|p| p.time_limit_ms).collect::<Vec<_>>())
        .bind(problems.iter().map(|p| p.memory_limit_mb).collect::<Vec<_>>())
        .bind(problems.iter().map(|p| p.stack_limit_mb).collect::<Vec<_>>())
        .execute(&mut *conn).await.map_err(AppError::internal)?;
    sqlx::query(
        "INSERT INTO contest_language (contest_id, language_id) SELECT $1, UNNEST($2::bigint[])",
    )
    .bind(id)
    .bind(languages)
    .execute(conn)
    .await
    .map_err(AppError::internal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn protected_update_requires_a_stored_or_new_password(pool: PgPool) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO user_account (id, username, nickname, password_hash)
             VALUES (1, 'owner', 'Owner', 'fixture')",
        )
        .execute(&pool)
        .await
        .map_err(AppError::internal)?;
        sqlx::query(
            "INSERT INTO contest (id, creator_id, title, access_mode, password_hash, start_time, end_time)
             VALUES (1, 1, 'A', 'protected', 'old-hash', NOW(), NOW() + INTERVAL '1 hour'),
                    (2, 1, 'B', 'protected', NULL, NOW(), NOW() + INTERVAL '1 hour'),
                    (3, 1, 'C', 'public', 'legacy-hash', NOW(), NOW() + INTERVAL '1 hour')",
        )
        .execute(&pool)
        .await
        .map_err(AppError::internal)?;
        let actor = AuthSession {
            user_id: rhenium_core::UserId::new(1).unwrap(),
            username: "owner".into(),
            roles: vec![],
            perms: vec![],
            login_ip: None,
            login_at: None,
        };
        let mut request = SaveContestRequest {
            title: "Contest".into(),
            description: None,
            access_mode: "protected".into(),
            password: None,
            is_visible: true,
            hide_admin_in_rank: true,
            open_case_result: false,
            code_share: false,
            start_time: UtcDateTime::now(),
            end_time: (UtcDateTime::now().into_inner() + time::Duration::hours(1)).into(),
            language_ids: vec![1],
            problems: vec![ContestLineupEntry {
                problem_id: ProblemId::new(1).unwrap(),
                display_seq: 0,
                time_limit_ms: None,
                memory_limit_mb: None,
                stack_limit_mb: None,
            }],
        };
        let mut tx = pool.begin().await.map_err(AppError::internal)?;
        for (number, expected_hash) in [(1, Some("old-hash")), (2, None), (3, None)] {
            let id = ContestId::new(number).unwrap();
            let (access, _) = lock_access(&mut tx, id, &actor).await?;
            let result =
                validate_update_password(&mut tx, id, access.access_mode == "protected", &request)
                    .await;
            if let Some(expected) = expected_hash {
                assert_eq!(result?.1.as_deref(), Some(expected));
            } else {
                assert!(matches!(result, Err(AppError::Business {
                    code: ErrorCode::ValidationFailed, message, ..
                }) if message == "保护赛必须设置口令"));
            }
        }
        request.password = Some("replacement".into());
        let id = ContestId::new(1).unwrap();
        let (access, _) = lock_access(&mut tx, id, &actor).await?;
        let (_, hash) =
            validate_update_password(&mut tx, id, access.access_mode == "protected", &request)
                .await?;
        assert!(matches!(
            verify_password("replacement".into(), hash.unwrap()).await?,
            VerifyOutcome::Verified
        ));
        Ok(())
    }
}
