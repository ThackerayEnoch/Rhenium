use rhenium_auth::{
    authz::{contest_decision, AuthzContext, ContestPolicy},
    AuthSession,
};
use rhenium_core::{
    AppError, AppResult, ContestId, CursorPageData, JudgeStatus, ProblemId, SubmissionId, UserId,
    UtcDateTime,
};
use rhenium_infra::authz_read::AuthzResource;
use sqlx::PgPool;

use super::{SubmissionListItemDto, SubmissionListQuery};
use crate::shared::{auth_required, can_view_all, decode_status, load_contest_access};

#[derive(sqlx::FromRow)]
pub(super) struct SubmissionRow {
    id: SubmissionId,
    pub problem_id: ProblemId,
    problem_display_id: Option<String>,
    pub problem_title: String,
    pub user_id: UserId,
    pub username: String,
    pub nickname: String,
    pub contest_id: Option<ContestId>,
    language_id: i64,
    language_name: String,
    pub status: i16,
    code_bytes: i32,
    pub time_ms: i32,
    pub memory_kb: i32,
    created_at: UtcDateTime,
}

impl SubmissionRow {
    pub(super) fn into_dto(self) -> AppResult<SubmissionListItemDto> {
        Ok(SubmissionListItemDto {
            submit_id: self.id,
            problem_id: self.problem_id,
            problem_display_id: self.problem_display_id,
            problem_title: self.problem_title,
            user_id: self.user_id,
            username: self.username,
            nickname: self.nickname,
            contest_id: self.contest_id,
            language_id: self.language_id,
            language_name: self.language_name,
            status: decode_status(self.status)?,
            code_bytes: self.code_bytes,
            time_ms: self.time_ms,
            memory_kb: self.memory_kb,
            created_at: self.created_at,
        })
    }
}

pub(super) async fn list(
    pool: &PgPool,
    actor: Option<&AuthSession>,
    query: SubmissionListQuery,
) -> AppResult<CursorPageData<SubmissionListItemDto>> {
    let user = if query.mine == Some(true) {
        Some(actor.ok_or_else(auth_required)?.user_id)
    } else {
        query.user_id
    };
    let pagination = query.pagination();
    let limit = pagination.fetch_limit()?;
    let decision = if let Some(contest) = query.contest_id {
        AuthzContext::resource(
            actor,
            "submission:contest_list",
            AuthzResource::Contest(contest),
            move |conn, actor, _, at| {
                Box::pin(async move {
                    let view_all = can_view_all(Some(actor));
                    if !view_all {
                        contest_decision(conn, actor, contest, ContestPolicy::ContentRead, at)
                            .await?;
                    }
                    Ok(view_all)
                })
            },
        )
        .await?
    } else {
        None
    };
    let view_all = decision.unwrap_or_else(|| can_view_all(actor));
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    if let Some(contest) = query.contest_id.filter(|_| decision.is_none() && !view_all) {
        load_contest_access(&mut tx, contest, actor)
            .await?
            .check_content(actor)?;
    }
    let rows: Vec<SubmissionRow> = sqlx::query_as(
        "SELECT s.id, s.problem_id, p.display_id AS problem_display_id, COALESCE(p.title, '') AS problem_title,
                s.user_id, COALESCE(u.username, '') AS username, COALESCE(u.nickname, '') AS nickname,
                s.contest_id, s.language_id, COALESCE(l.name, s.language_id::text) AS language_name, s.status,
                s.code_bytes, s.time_ms, s.memory_kb, s.created_at
           FROM submission s LEFT JOIN problem p ON p.id = s.problem_id
           LEFT JOIN user_account u ON u.id = s.user_id
           LEFT JOIN language l ON l.id = s.language_id
          WHERE ($1::bigint IS NULL OR s.id < $1)
            AND ($2::bigint IS NULL OR s.problem_id = $2)
            AND ($3::bigint IS NULL OR s.contest_id = $3)
            AND ($4::bigint IS NULL OR s.user_id = $4)
            AND ($5::bigint IS NULL OR s.language_id = $5)
            AND ($6::smallint IS NULL OR s.status = $6)
            AND ($7 OR (s.contest_id IS NULL AND p.visibility = 1))
          ORDER BY s.id DESC LIMIT $8",
    )
    .bind(pagination.cursor)
    .bind(query.problem_id)
    .bind(query.contest_id)
    .bind(user)
    .bind(query.language_id)
    .bind(query.status.map(JudgeStatus::as_i16))
    .bind(view_all || query.contest_id.is_some())
    .bind(limit)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    tx.commit().await.map_err(AppError::internal)?;
    let items = rows
        .into_iter()
        .map(SubmissionRow::into_dto)
        .collect::<AppResult<Vec<_>>>()?;
    Ok(CursorPageData::from_fetched(
        items,
        pagination.size,
        |row| row.submit_id.get(),
    ))
}
