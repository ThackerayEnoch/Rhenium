use axum::extract::Multipart;
use rhenium_auth::authz::{AuthzContext, ContestPolicy};
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, UserId, UtcDateTime};
use rhenium_infra::storage::StoragePaths;
use sqlx::{PgConnection, PgPool};

use super::dto::*;
use crate::shared::{
    check_visibility, load_access, lock_access, read_access, record_admin_operation,
    require_enrolled, validate_text, validation_error, Audit, ContestAccess, ContestPhase,
    ContestStaffRole,
};
use crate::upload::{read_image, remove_contest_image, ContestImageDto};

// Reuse the response projection for persisted and newly inserted threads.
macro_rules! thread_projection {
    ($source:literal) => {
        concat!(
            "SELECT t.id, t.contest_id, t.user_id, t.problem_id, t.title, t.status,
                t.admin_unread_count, t.user_unread_count, t.last_replied_by,
                t.last_message_at, t.created_at, t.updated_at,
                u.username, u.nickname, u.avatar_url, u.student_no,
                cp.display_seq AS problem_display_seq, p.title AS problem_title
             FROM ", $source, " t
             LEFT JOIN user_account u ON u.id = t.user_id
             LEFT JOIN contest_problem cp ON cp.contest_id = t.contest_id AND cp.problem_id = t.problem_id
             LEFT JOIN problem p ON p.id = t.problem_id"
        )
    };
}

macro_rules! message_projection {
    ($source:literal) => {
        concat!(
            "SELECT m.id, m.thread_id, m.sender_id, m.is_from_admin, m.content, m.created_at,
                    u.username AS sender_username, u.nickname AS sender_nickname,
                    u.avatar_url AS sender_avatar_url
             FROM ",
            $source,
            " m LEFT JOIN user_account u ON u.id = m.sender_id"
        )
    };
}

pub(super) async fn upload_image(
    pool: PgPool,
    storage: StoragePaths,
    id: ContestId,
    actor: AuthSession,
    multipart: Multipart,
) -> AppResult<ContestImageDto> {
    {
        let mut conn = pool.acquire().await.map_err(AppError::internal)?;
        let access = load_access(&mut conn, id, Some(&actor)).await?;
        check_image_upload_access(&access, &actor)?;
    }

    let authz = AuthzContext::current();
    // Keep authorization and file cleanup running if the HTTP request is dropped.
    tokio::spawn(async move {
        let upload = async {
            let image = read_image(&storage, multipart).await?;
            let result = async {
                let mut tx = pool.begin().await.map_err(AppError::internal)?;
                let (access, principal) = lock_access(&mut tx, id, &actor).await?;
                check_image_upload_access(&access, &principal)?;
                tx.commit().await.map_err(AppError::internal)
            }
            .await;
            if let Err(error) = result {
                remove_contest_image(&storage, &image.filename).await;
                return Err(error);
            }
            Ok(image)
        };
        match authz {
            Some(context) => context.scope(upload).await,
            None => upload.await,
        }
    })
    .await
    .map_err(AppError::internal)?
}

fn check_image_upload_access(access: &ContestAccess, actor: &AuthSession) -> AppResult<()> {
    let role = access.role(Some(actor));
    check_visibility(access.is_visible, role)?;
    if !role.can_manage() {
        require_enrolled(true, access.enrolled)?;
        require_running(access.phase(UtcDateTime::now()))?;
    }
    Ok(())
}

pub(super) async fn list(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
    query: ClarificationsQuery,
) -> AppResult<Vec<ClarificationThreadDto>> {
    let access = read_access(pool, id, Some(actor), ContestPolicy::ClarificationList).await?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let role = access.role(Some(actor));
    access.content(Some(actor), UtcDateTime::now())?;
    if role == ContestStaffRole::None {
        require_enrolled(true, access.enrolled)?;
    }
    if let Some(status) = query.status {
        validate_status(status)?;
    }
    sqlx::query_as(concat!(
        thread_projection!("contest_clarification_thread"),
        " WHERE t.contest_id = $1 AND ($2 OR t.user_id = $3)
           AND ($4::smallint IS NULL OR t.status = $4)
           AND ($5::int IS NULL OR cp.display_seq = $5)
         ORDER BY t.last_message_at DESC, t.id DESC",
    ))
    .bind(id)
    .bind(role != ContestStaffRole::None)
    .bind(actor.user_id)
    .bind(query.status)
    .bind(query.problem_seq)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)
}

pub(super) async fn create(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
    request: CreateClarificationRequest,
) -> AppResult<ClarificationDetailDto> {
    ContestPolicy::ClarificationCreate
        .cached(Some(actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, actor).await?;
    check_visibility(access.is_visible, access.role(Some(&principal)))?;
    require_enrolled(true, access.enrolled)?;
    require_running(access.phase(UtcDateTime::now()))?;
    let title = validate_text(&request.title, 128, true)?;
    let content = validate_text(&request.content, 10_000, false)?;
    let problem: Option<ProblemId> = if let Some(seq) = request.problem_seq {
        Some(
            sqlx::query_scalar(
                "SELECT problem_id FROM contest_problem WHERE contest_id=$1 AND display_seq=$2",
            )
            .bind(id)
            .bind(seq)
            .fetch_optional(&mut *tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(|| validation_error("竞赛题目序号无效"))?,
        )
    } else {
        None
    };
    let thread: ClarificationThreadDto = sqlx::query_as(concat!(
        "WITH inserted AS (INSERT INTO contest_clarification_thread
          (contest_id, user_id, problem_id, title, status, admin_unread_count, user_unread_count, last_replied_by)
         VALUES ($1,$2,$3,$4,0,1,0,$2)
         RETURNING id, contest_id, user_id, problem_id, title, status, admin_unread_count,
                   user_unread_count, last_replied_by, last_message_at, created_at, updated_at) ",
        thread_projection!("inserted"),
    )).bind(id).bind(actor.user_id).bind(problem).bind(title).fetch_one(&mut *tx).await.map_err(AppError::internal)?;
    let initial = insert_message(&mut tx, thread.id, actor.user_id, false, content).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ClarificationDetailDto {
        thread,
        messages: vec![initial],
    })
}

pub(super) async fn detail(
    pool: &PgPool,
    id: ContestId,
    thread_id: i64,
    actor: &AuthSession,
) -> AppResult<ClarificationDetailDto> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, actor).await?;
    let role = access.role(Some(&principal));
    check_visibility(access.is_visible, role)?;
    if role == ContestStaffRole::None {
        if !access.enrolled {
            return Err(not_found());
        }
        if access.phase(UtcDateTime::now()) == ContestPhase::Upcoming {
            return Err(AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始"));
        }
    }
    let mut thread = lock_thread(&mut tx, id, thread_id).await?;
    let owner = thread.user_id == actor.user_id;
    if !owner && role == ContestStaffRole::None {
        return Err(not_found());
    }
    let clear_user = owner && thread.user_unread_count != 0;
    let clear_admin = role.can_manage() && thread.admin_unread_count != 0;
    if clear_user || clear_admin {
        (
            thread.user_unread_count,
            thread.admin_unread_count,
            thread.updated_at,
        ) = sqlx::query_as(
            "UPDATE contest_clarification_thread
             SET user_unread_count = CASE WHEN $3 THEN 0 ELSE user_unread_count END,
                 admin_unread_count = CASE WHEN $4 THEN 0 ELSE admin_unread_count END
             WHERE contest_id=$1 AND id=$2
             RETURNING user_unread_count, admin_unread_count, updated_at",
        )
        .bind(id)
        .bind(thread_id)
        .bind(clear_user)
        .bind(clear_admin)
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    }
    let messages = sqlx::query_as(concat!(
        message_projection!("contest_clarification_message"),
        " WHERE m.thread_id = $1 ORDER BY m.created_at, m.id",
    ))
    .bind(thread_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ClarificationDetailDto { thread, messages })
}

pub(super) async fn set_status(
    pool: &PgPool,
    id: ContestId,
    thread_id: i64,
    audit: Audit<'_>,
    request: SetClarificationStatusRequest,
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
    lock_thread(&mut tx, id, thread_id).await?;
    validate_status(request.status)?;
    sqlx::query("UPDATE contest_clarification_thread SET status=$3 WHERE contest_id=$1 AND id=$2")
        .bind(id)
        .bind(thread_id)
        .bind(request.status)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    record_admin_operation(
        &mut tx,
        audit,
        "UPDATE",
        "CONTEST_CLARIFICATION",
        Some(thread_id),
        "更新竞赛答疑状态",
        Some(serde_json::json!({"status": request.status})),
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)
}

fn validate_status(status: i16) -> AppResult<()> {
    if !(0..=2).contains(&status) {
        return Err(validation_error("竞赛答疑状态无效"));
    }
    Ok(())
}

pub(super) async fn lock_thread(
    conn: &mut PgConnection,
    id: ContestId,
    thread_id: i64,
) -> AppResult<ClarificationThreadDto> {
    sqlx::query_as(concat!(
        thread_projection!("contest_clarification_thread"),
        " WHERE t.contest_id = $1 AND t.id = $2 FOR UPDATE OF t",
    ))
    .bind(id)
    .bind(thread_id)
    .fetch_optional(conn)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(not_found)
}

pub(super) async fn insert_message(
    conn: &mut PgConnection,
    thread_id: i64,
    sender: UserId,
    admin: bool,
    content: &str,
) -> AppResult<ClarificationMessageDto> {
    sqlx::query_as(concat!(
        "WITH inserted AS (INSERT INTO contest_clarification_message
            (thread_id, sender_id, is_from_admin, content)
         VALUES ($1,$2,$3,$4) RETURNING id, thread_id, sender_id, is_from_admin, content, created_at) ",
        message_projection!("inserted"),
    )).bind(thread_id).bind(sender).bind(admin).bind(content).fetch_one(conn).await.map_err(AppError::internal)
}

pub(super) fn require_running(phase: ContestPhase) -> AppResult<()> {
    match phase {
        ContestPhase::Upcoming => Err(AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始")),
        ContestPhase::Running => Ok(()),
        ContestPhase::Ended => Err(AppError::biz(ErrorCode::ContestEnded, "竞赛已结束")),
    }
}

pub(super) fn not_found() -> AppError {
    AppError::biz(ErrorCode::ClarificationNotFound, "竞赛答疑不存在")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(id: i64, permissions: &[&str]) -> AuthSession {
        AuthSession {
            user_id: UserId::new(id).unwrap(),
            username: format!("user{id}"),
            roles: vec![],
            perms: permissions.iter().map(ToString::to_string).collect(),
            login_ip: None,
            login_at: None,
        }
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    #[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
    async fn clarification_paths_enrich_rows_and_keep_participants_isolated(
        pool: PgPool,
    ) -> AppResult<()> {
        sqlx::raw_sql(
            "INSERT INTO user_account (id, username, nickname, student_no, password_hash, avatar_url)
             VALUES (1, 'user1', 'Student', '20260001', 'fixture', '/api/uploads/avatar/student.png'),
                    (2, 'user2', 'Other student', NULL, 'fixture', NULL),
                    (3, 'user3', 'Contest staff', NULL, 'fixture', '/api/uploads/avatar/staff.png');
             INSERT INTO contest (id, creator_id, title, start_time, end_time)
             VALUES (10, 3, 'Contest', NOW() - INTERVAL '1 hour', NOW() + INTERVAL '1 hour'),
                    (11, 3, 'Other contest', NOW() - INTERVAL '1 hour', NOW() + INTERVAL '1 hour');
             INSERT INTO contest_user (contest_id, user_id) VALUES (10, 1), (10, 2), (11, 1);
             INSERT INTO contest_collaborator (contest_id, user_id) VALUES (10, 3);
             INSERT INTO problem (id, title) VALUES (20, 'Problem');
             INSERT INTO contest_problem (contest_id, problem_id, display_seq)
             VALUES (10, 20, 0), (11, 20, 1);",
        )
        .execute(&pool)
        .await
        .map_err(AppError::internal)?;
        let id = ContestId::new(10).unwrap();
        let owner = actor(1, &[]);
        let monitor = actor(2, &[rhenium_auth::perm::MONITOR_VIEW]);
        let staff = actor(3, &[]);
        let owner_avatar = Some("/api/uploads/avatar/student.png");
        let staff_avatar = Some("/api/uploads/avatar/staff.png");
        let created = create(
            &pool,
            id,
            &owner,
            CreateClarificationRequest {
                title: "Question".into(),
                content: "Content".into(),
                problem_seq: Some(0),
            },
        )
        .await?;
        assert_eq!(created.thread.username.as_deref(), Some("user1"));
        assert_eq!(created.thread.nickname.as_deref(), Some("Student"));
        assert_eq!(created.thread.avatar_url.as_deref(), owner_avatar);
        assert_eq!(
            created.messages[0].sender_avatar_url.as_deref(),
            owner_avatar
        );
        assert_eq!(created.thread.student_no.as_deref(), Some("20260001"));
        assert_eq!(created.thread.problem_display_seq, Some(0));
        assert_eq!(created.thread.problem_title.as_deref(), Some("Problem"));
        assert_eq!(
            created.messages[0].sender_username.as_deref(),
            Some("user1")
        );
        assert_eq!(
            created.messages[0].sender_nickname.as_deref(),
            Some("Student")
        );
        let thread = created.thread.id;

        let query = || ClarificationsQuery {
            status: None,
            problem_seq: Some(0),
        };
        assert!(list(&pool, id, &monitor, query()).await?.is_empty());
        let staff_list = list(&pool, id, &staff, query()).await?;
        assert_eq!(staff_list.len(), 1);
        assert_eq!(staff_list[0].student_no.as_deref(), Some("20260001"));
        assert_eq!(staff_list[0].avatar_url.as_deref(), owner_avatar);
        assert!(matches!(
            detail(&pool, id, thread, &monitor).await,
            Err(AppError::Business {
                code: ErrorCode::ClarificationNotFound,
                ..
            })
        ));
        assert!(matches!(
            detail(&pool, ContestId::new(11).unwrap(), thread, &owner).await,
            Err(AppError::Business {
                code: ErrorCode::ClarificationNotFound,
                ..
            })
        ));

        let reply = super::super::reply::reply(
            &pool,
            id,
            thread,
            &staff,
            ReplyClarificationRequest {
                content: "Answer".into(),
            },
        )
        .await?;
        assert!(reply.is_from_admin);
        assert_eq!(reply.sender_username.as_deref(), Some("user3"));
        assert_eq!(reply.sender_nickname.as_deref(), Some("Contest staff"));
        assert_eq!(reply.sender_avatar_url.as_deref(), staff_avatar);
        let detail = detail(&pool, id, thread, &owner).await?;
        assert_eq!(detail.thread.user_unread_count, 0);
        assert_eq!(detail.thread.avatar_url.as_deref(), owner_avatar);
        assert_eq!(
            detail.messages[0].sender_avatar_url.as_deref(),
            owner_avatar
        );
        assert_eq!(
            detail.messages[1].sender_avatar_url.as_deref(),
            staff_avatar
        );
        assert_eq!(detail.thread.problem_display_seq, Some(0));
        assert_eq!(
            detail.messages[1].sender_nickname.as_deref(),
            Some("Contest staff")
        );
        Ok(())
    }
}
