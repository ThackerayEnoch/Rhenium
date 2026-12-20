use rhenium_auth::{perm, AuthSession, PolicyGuard};
use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, PageData, PageQuery, UserId, UtcDateTime,
};
use sqlx::PgPool;

use super::dto::*;
use crate::shared::{keyword_pattern, ContestAccessMode, ContestPhase, ContestStaffRole};

const LIST_QUERY: &str = "WITH scoped AS (
               SELECT c.id, c.creator_id, c.title, c.access_mode, c.is_visible, c.start_time, c.end_time, c.updated_at,
                 c.password_hash IS NOT NULL AS has_password,
                 EXISTS(SELECT 1 FROM contest_user cu WHERE cu.contest_id = c.id AND cu.user_id = $1) AS enrolled,
                 EXISTS(SELECT 1 FROM contest_collaborator cc WHERE cc.contest_id = c.id AND cc.user_id = $1) AS collaborator
               FROM contest c
               WHERE ($2::text IS NULL OR c.title ILIKE $2 ESCAPE E'\\\\')
                 AND ($3::text IS NULL OR (CASE WHEN $4 < start_time THEN 'upcoming'
                     WHEN $4 < end_time THEN 'running' ELSE 'ended' END) = $3)
                 AND ($5::text IS NULL OR c.access_mode = $5)
                 AND ($6::bool IS NULL OR c.is_visible = $6)
             ), filtered AS (
               SELECT *, COUNT(*) OVER() AS total FROM scoped
               WHERE CASE WHEN $7 THEN ((NOT $8 AND ($9 OR $10)) OR creator_id = $1 OR collaborator)
                 ELSE is_visible AND (access_mode <> 'private' OR enrolled OR collaborator OR $9 OR $10 OR (creator_id = $1 AND $11))
                   AND ($12::bool IS NULL OR enrolled = $12) END
               ORDER BY start_time DESC, id DESC LIMIT $13 OFFSET $14
             )
             SELECT f.*, COALESCE(u.username, '') AS creator_username,
                    COALESCE(u.nickname, '') AS creator_nickname,
                    (SELECT COUNT(*) FROM contest_user cu WHERE cu.contest_id = f.id) AS participant_count,
                    (SELECT COUNT(*) FROM contest_problem cp WHERE cp.contest_id = f.id) AS problem_count,
                    (SELECT COUNT(DISTINCT cp.problem_id)
                       FROM contest_problem cp
                       JOIN submission s ON s.contest_id = cp.contest_id
                                         AND s.problem_id = cp.problem_id
                      WHERE cp.contest_id = f.id AND s.user_id = $1 AND s.status = 0
                        AND s.created_at BETWEEN f.start_time AND f.end_time) AS solved_count
             FROM filtered f LEFT JOIN user_account u ON u.id = f.creator_id
             ORDER BY f.start_time DESC, f.id DESC";

#[derive(sqlx::FromRow)]
struct ListRow {
    id: ContestId,
    creator_id: UserId,
    creator_username: String,
    creator_nickname: String,
    title: String,
    access_mode: String,
    is_visible: bool,
    start_time: UtcDateTime,
    end_time: UtcDateTime,
    updated_at: UtcDateTime,
    has_password: bool,
    enrolled: bool,
    collaborator: bool,
    participant_count: i64,
    problem_count: i64,
    solved_count: i64,
    total: i64,
}

impl ListRow {
    fn into_dto(
        self,
        actor: Option<&AuthSession>,
        now: UtcDateTime,
    ) -> AppResult<ContestListItemDto> {
        let role = ContestStaffRole::resolve(actor, self.creator_id, self.collaborator);
        Ok(ContestListItemDto {
            id: self.id,
            creator_id: self.creator_id,
            creator_username: self.creator_username,
            creator_nickname: self.creator_nickname,
            title: self.title,
            access_mode: ContestAccessMode::from_db(&self.access_mode)?,
            is_visible: self.is_visible,
            start_time: self.start_time,
            end_time: self.end_time,
            updated_at: self.updated_at,
            phase: ContestPhase::at(now, self.start_time, self.end_time),
            has_password: self.has_password,
            is_registered: self.enrolled,
            participant_count: self.participant_count,
            problem_count: self.problem_count,
            solved_count: self.solved_count,
            can_manage: role.can_manage(),
            can_edit_core: role.can_edit_core(),
            server_time: now,
        })
    }
}

struct ListFilters {
    page: PageQuery,
    keyword: Option<String>,
    phase: Option<ContestPhase>,
    access_mode: Option<ContestAccessMode>,
    is_visible: Option<bool>,
    joined: Option<bool>,
    admin: bool,
    mine: bool,
}

pub(super) async fn hall(
    pool: &PgPool,
    actor: Option<&AuthSession>,
    query: ContestHallQuery,
) -> AppResult<PageData<ContestListItemDto>> {
    if query.joined == Some(true) && actor.is_none() {
        return Err(AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"));
    }
    list(
        pool,
        actor,
        ListFilters {
            page: page_query(query.page, query.page_size),
            keyword: query.keyword,
            phase: query.phase,
            access_mode: query.access_mode,
            joined: query.joined,
            is_visible: None,
            admin: false,
            mine: false,
        },
    )
    .await
}

pub(super) async fn admin_list(
    pool: &PgPool,
    actor: &AuthSession,
    query: AdminContestQuery,
) -> AppResult<PageData<ContestListItemDto>> {
    list(
        pool,
        Some(actor),
        ListFilters {
            page: page_query(query.page, query.page_size),
            keyword: query.keyword,
            phase: query.phase,
            access_mode: query.access_mode,
            joined: None,
            is_visible: query.is_visible,
            admin: true,
            mine: matches!(query.scope, Some(AdminContestScope::Mine)),
        },
    )
    .await
}

fn page_query(page: Option<u32>, size: Option<u32>) -> PageQuery {
    let defaults = PageQuery::default();
    PageQuery {
        page: page.unwrap_or(defaults.page),
        page_size: size.unwrap_or(defaults.page_size),
    }
}

async fn list(
    pool: &PgPool,
    actor: Option<&AuthSession>,
    filters: ListFilters,
) -> AppResult<PageData<ContestListItemDto>> {
    let page = filters.page.validate()?;
    let keyword = keyword_pattern(filters.keyword.as_deref())?;
    let now = UtcDateTime::now();
    let permission =
        |permission| actor.is_some_and(|actor| PolicyGuard::has_permission(actor, permission));
    let build_query = || {
        sqlx::query_as::<_, ListRow>(LIST_QUERY)
            .bind(actor.map(|actor| actor.user_id))
            .bind(keyword.as_deref())
            .bind(filters.phase.map(ContestPhase::as_str))
            .bind(now)
            .bind(filters.access_mode.map(ContestAccessMode::as_str))
            .bind(filters.is_visible)
            .bind(filters.admin)
            .bind(filters.mine)
            .bind(permission(perm::CONTEST_VIEW_ALL))
            .bind(permission(perm::CONTEST_UPDATE_ALL))
            .bind(permission(perm::CONTEST_UPDATE))
            .bind(filters.joined)
    };
    let rows = build_query()
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(pool)
        .await
        .map_err(AppError::internal)?;
    let total = match rows.first() {
        Some(row) => row.total,
        None if page.offset > 0 => build_query()
            .bind(1_i64)
            .bind(0_i64)
            .fetch_optional(pool)
            .await
            .map_err(AppError::internal)?
            .map_or(0, |row| row.total),
        None => 0,
    };
    let items = rows
        .into_iter()
        .map(|row| row.into_dto(actor, now))
        .collect::<AppResult<_>>()?;
    Ok(PageData::new(items, total, page.page, page.page_size))
}

#[cfg(test)]
mod tests {
    use super::LIST_QUERY;

    #[test]
    fn catalog_query_uses_postgres_escape_string_with_two_backslashes() {
        assert!(LIST_QUERY.contains("ESCAPE E'\\\\'"));
    }
}
