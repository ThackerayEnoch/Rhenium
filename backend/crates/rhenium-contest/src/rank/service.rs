use std::collections::{HashMap, HashSet};

use rhenium_auth::{authz::ContestPolicy, AuthSession};
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, UserId, UtcDateTime};
use rhenium_infra::cache::{Block1CacheFamily, CacheClient};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use super::{
    dto::*,
    scoreboard::{compute_acm_scoreboard, RankSubmission},
};
use crate::shared::{load_access, read_access};

const CONTEST_RANK_TTL_MS: u64 = 5_000;

#[derive(Clone, Serialize, Deserialize)]
struct CachedRank {
    problems: Vec<RankProblemDto>,
    rows: Vec<RankRowDto>,
}

pub(super) async fn rank(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<ContestRankDto> {
    read_access(pool, id, actor, ContestPolicy::ContentRead)
        .await?
        .content(actor, UtcDateTime::now())?;
    let tag = format!(
        "{}_{}",
        Block1CacheFamily::ContestRank.tag_prefix(),
        id.get()
    );
    let (cached, window) = cache
        .get_or_load_versioned_windowed(
            pool,
            &[("contest_rank", id.get()), ("sysadmin_members", 0)],
            &tag,
            CONTEST_RANK_TTL_MS,
            (ErrorCode::ContestNotFound, "竞赛不存在"),
            |conn| Box::pin(async move { Ok(Some(load_rank(conn, id).await?)) }),
        )
        .await?;
    let server_time = UtcDateTime::now();
    let (cached_at, cache_expires_at) = match window {
        Some(window) => (
            from_millis(window.published_at_ms)?,
            from_millis(window.valid_until_ms)?,
        ),
        None => (server_time, server_time),
    };
    Ok(ContestRankDto {
        server_time,
        cached_at,
        cache_expires_at,
        problems: cached.problems,
        rows: cached.rows,
    })
}

fn from_millis(ms: i64) -> AppResult<UtcDateTime> {
    time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .map(UtcDateTime::from)
        .map_err(AppError::internal)
}

async fn load_rank(conn: &mut sqlx::PgConnection, id: ContestId) -> AppResult<CachedRank> {
    let access = load_access(conn, id, None).await?;
    let problems = sqlx::query_as(
        "SELECT cp.problem_id, cp.display_seq, p.title FROM contest_problem cp
         JOIN problem p ON p.id = cp.problem_id WHERE cp.contest_id = $1 ORDER BY cp.display_seq",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let participants = sqlx::query_scalar("SELECT user_id FROM contest_user WHERE contest_id = $1")
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::internal)?;
    let submissions: Vec<RankSubmission> = sqlx::query_as(
        "SELECT s.id, s.user_id, s.problem_id, s.status, s.created_at FROM submission s
         JOIN contest_problem cp ON cp.contest_id = s.contest_id AND cp.problem_id = s.problem_id
         WHERE s.contest_id = $1 AND s.created_at BETWEEN $2 AND $3",
    )
    .bind(id)
    .bind(access.start_time)
    .bind(access.end_time)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let excluded =
        load_excluded_users(conn, id, access.creator_id, access.hide_admin_in_rank).await?;
    let mut rows = compute_acm_scoreboard(
        access.start_time,
        access.end_time,
        &problems,
        &participants,
        &submissions,
        &excluded,
    );
    if !rows.is_empty() {
        let ids: Vec<_> = rows.iter().map(|row| row.user_id).collect();
        let accounts: Vec<(UserId, String, String)> = sqlx::query_as(
            "SELECT id, username, COALESCE(nickname, '') FROM user_account WHERE id = ANY($1)",
        )
        .bind(&ids)
        .fetch_all(conn)
        .await
        .map_err(AppError::internal)?;
        let mut identities: HashMap<_, _> = accounts
            .into_iter()
            .map(|(id, username, nickname)| (id, (username, nickname)))
            .collect();
        for row in &mut rows {
            if let Some((username, nickname)) = identities.remove(&row.user_id) {
                row.username = username;
                row.nickname = nickname;
            }
        }
    }
    Ok(CachedRank { problems, rows })
}

async fn load_excluded_users(
    conn: &mut sqlx::PgConnection,
    id: ContestId,
    creator_id: UserId,
    hide_admin_in_rank: bool,
) -> AppResult<HashSet<UserId>> {
    if !hide_admin_in_rank {
        return Ok(HashSet::new());
    }

    let users: Vec<UserId> = sqlx::query_scalar(
        "SELECT user_id FROM contest_collaborator WHERE contest_id = $1
         UNION SELECT ur.user_id FROM user_role ur JOIN role r ON r.id = ur.role_id
         WHERE r.code <> $2 AND r.is_enabled = TRUE",
    )
    .bind(id)
    .bind("user")
    .fetch_all(conn)
    .await
    .map_err(AppError::internal)?;
    let mut excluded = users.into_iter().collect::<HashSet<_>>();
    excluded.insert(creator_id);
    Ok(excluded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn rank_exclusions_cover_enabled_roles_disabled_roles_and_first_blood(
        pool: sqlx::PgPool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        sqlx::raw_sql(
            "INSERT INTO role (name, code, description, is_enabled) VALUES
                ('SysAdmin', 'sysadmin', 'test', TRUE),
                ('Admin', 'admin', 'test', TRUE),
                ('Problem Editor', 'problem_editor', 'test', TRUE),
                ('Teacher', 'teacher', 'test', TRUE),
                ('Collaborator', 'collaborator', 'test', TRUE),
                ('Custom Staff', 'custom_staff', 'test', TRUE),
                ('User', 'user', 'test', TRUE),
                ('Disabled Staff', 'disabled_staff', 'test', FALSE);
             INSERT INTO user_role (user_id, role_id)
             SELECT assigned.user_id, r.id
             FROM (VALUES
                 (101::bigint, 'sysadmin'),
                 (102::bigint, 'admin'),
                 (103::bigint, 'problem_editor'),
                 (104::bigint, 'teacher'),
                 (105::bigint, 'collaborator'),
                 (106::bigint, 'custom_staff'),
                 (107::bigint, 'user'),
                 (108::bigint, 'user'),
                 (108::bigint, 'disabled_staff'),
                 (109::bigint, 'user'),
                 (109::bigint, 'teacher'),
                 (109::bigint, 'admin'),
                 (110::bigint, 'user'),
                 (111::bigint, 'user')
             ) AS assigned(user_id, role_code)
             JOIN role r ON r.code = assigned.role_code;
             INSERT INTO contest_collaborator (contest_id, user_id)
             VALUES (77, 105), (77, 109), (77, 110);",
        )
        .execute(&pool)
        .await?;

        let creator = user_id(111);
        let mut connection = pool.acquire().await?;
        let excluded = load_excluded_users(&mut connection, contest_id(77), creator, true).await?;
        for hidden in [101, 102, 103, 104, 105, 106, 109, 110, 111] {
            assert!(
                excluded.contains(&user_id(hidden)),
                "user {hidden} was not hidden"
            );
        }
        assert_eq!(excluded.len(), 9);
        assert!(!excluded.contains(&user_id(107)));
        assert!(!excluded.contains(&user_id(108)));

        let attempts = [
            rank_attempt(1, 101, 105),
            rank_attempt(2, 107, 110),
            rank_attempt(3, 108, 115),
        ];
        let rows = compute_acm_scoreboard(
            at(100),
            at(300),
            &[test_rank_problem()],
            &(101..=111).map(user_id).collect::<Vec<_>>(),
            &attempts,
            &excluded,
        );
        assert_eq!(
            rows.iter().map(|row| row.user_id).collect::<Vec<_>>(),
            [107, 108].map(user_id)
        );
        assert!(rows[0].problems[0].is_first_blood);
        assert!(!rows[1].problems[0].is_first_blood);

        let visible_exclusions =
            load_excluded_users(&mut connection, contest_id(77), creator, false).await?;
        assert!(visible_exclusions.is_empty());
        let visible_rows = compute_acm_scoreboard(
            at(100),
            at(300),
            &[test_rank_problem()],
            &(101..=111).map(user_id).collect::<Vec<_>>(),
            &attempts,
            &visible_exclusions,
        );
        assert_eq!(visible_rows.len(), 11);
        assert_eq!(visible_rows[0].user_id, user_id(101));
        assert!(visible_rows.iter().any(|row| row.user_id == user_id(110)));
        assert!(visible_rows.iter().any(|row| row.user_id == user_id(111)));
        assert!(visible_rows[0].problems[0].is_first_blood);

        sqlx::query("UPDATE role SET is_enabled = FALSE WHERE code = 'custom_staff'")
            .execute(&pool)
            .await?;
        let disabled_refresh =
            load_excluded_users(&mut connection, contest_id(77), creator, true).await?;
        assert!(!disabled_refresh.contains(&user_id(106)));
        sqlx::query("UPDATE role SET is_enabled = TRUE WHERE code = 'custom_staff'")
            .execute(&pool)
            .await?;
        let enabled_refresh =
            load_excluded_users(&mut connection, contest_id(77), creator, true).await?;
        assert!(enabled_refresh.contains(&user_id(106)));
        assert_eq!(CONTEST_RANK_TTL_MS, 5_000);
        Ok(())
    }

    fn user_id(id: i64) -> UserId {
        UserId::new(id).unwrap_or(UserId(std::num::NonZeroI64::MIN))
    }

    fn contest_id(id: i64) -> ContestId {
        ContestId::new(id).unwrap_or(ContestId(std::num::NonZeroI64::MIN))
    }

    fn at(seconds: i64) -> UtcDateTime {
        UtcDateTime::from_unix_timestamp(seconds)
            .unwrap_or(UtcDateTime::from_offset(time::OffsetDateTime::UNIX_EPOCH))
    }

    fn test_rank_problem() -> RankProblemDto {
        RankProblemDto {
            problem_id: rhenium_core::ProblemId::new(1)
                .unwrap_or(rhenium_core::ProblemId(std::num::NonZeroI64::MIN)),
            display_seq: 0,
            title: "Problem".to_owned(),
        }
    }

    fn rank_attempt(id: i64, uid: i64, seconds: i64) -> RankSubmission {
        RankSubmission {
            id: rhenium_core::SubmissionId::new(id)
                .unwrap_or(rhenium_core::SubmissionId(std::num::NonZeroI64::MIN)),
            user_id: user_id(uid),
            problem_id: rhenium_core::ProblemId::new(1)
                .unwrap_or(rhenium_core::ProblemId(std::num::NonZeroI64::MIN)),
            status: rhenium_core::JudgeStatus::Accepted.as_i16(),
            created_at: at(seconds),
        }
    }
}
