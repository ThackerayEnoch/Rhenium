use rhenium_core::{AppError, AppResult, ErrorCode, JudgeCaseMode, ProblemId, UserId, UtcDateTime};
use rhenium_infra::{
    cache::{CacheClient, SharedCacheFamily},
    db::PgPool,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Postgres, Transaction};
use std::collections::HashMap;

use super::dto::{
    AdminProblemDetailDto, AdminProblemListItemDto, AdminProblemListQuery, AdminProblemPageDto,
    ProblemDetailDto, ProblemListItemDto, ProblemListQuery, ProblemListRow, ProblemPageDto,
};
use super::statistics::ProblemProgress;
use crate::{
    language::LanguageDto,
    tag::{EnabledTag, TagDto},
};

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct StaticProblemRow {
    id: i64,
    created_by: UserId,
    display_id: Option<String>,
    title: String,
    description: Option<String>,
    input_desc: Option<String>,
    output_desc: Option<String>,
    #[sqlx(json)]
    examples: Vec<super::dto::ProblemExampleDto>,
    hint: Option<String>,
    visibility: i16,
    judge_mode: String,
    #[serde(skip)]
    judge_case_mode: String,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
    judge_version: i64,
    remove_end_blank: bool,
    code_share: bool,
    open_case_result: bool,
}

#[derive(Serialize, Deserialize)]
pub(super) struct ProblemStaticDetail {
    row: StaticProblemRow,
    judge_case_mode: JudgeCaseMode,
    languages: Vec<LanguageDto>,
    tags: Vec<EnabledTag>,
}

#[derive(sqlx::FromRow)]
struct CatalogRow {
    #[sqlx(flatten)]
    problem: ProblemListRow,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
    created_by_nickname: Option<String>,
    updated_by_nickname: Option<String>,
}

enum CatalogScope<'a> {
    Public {
        can_see_all: bool,
    },
    Admin {
        judge_mode: Option<&'a str>,
        created_by: Option<UserId>,
    },
}

struct CatalogPage {
    items: Vec<AdminProblemListItemDto>,
    total: i64,
    page: i64,
    page_size: i64,
}

pub(super) async fn list(
    pool: &PgPool,
    can_see_all: bool,
    query: ProblemListQuery,
    actor_id: Option<UserId>,
) -> AppResult<ProblemPageDto> {
    let page = list_page(pool, query, CatalogScope::Public { can_see_all }, actor_id).await?;
    Ok(ProblemPageDto {
        items: page.items.into_iter().map(|item| item.problem).collect(),
        total: page.total,
        page: page.page,
        page_size: page.page_size,
    })
}

async fn list_page(
    pool: &PgPool,
    query: ProblemListQuery,
    scope: CatalogScope<'_>,
    actor_id: Option<UserId>,
) -> AppResult<CatalogPage> {
    let (can_see_all, judge_mode, created_by) = match scope {
        CatalogScope::Public { can_see_all } => (can_see_all, None, None),
        CatalogScope::Admin {
            judge_mode,
            created_by,
        } => (true, judge_mode, created_by),
    };
    let ProblemListQuery {
        page,
        page_size,
        keyword,
        visibility,
        tag_id,
    } = query;
    let page = page.unwrap_or(1);
    let page_size = page_size.unwrap_or(20);
    if page < 1
        || !(1..=100).contains(&page_size)
        || visibility.is_some_and(|value| !matches!(value, 1 | 2))
        || judge_mode.is_some_and(|value| !matches!(value, "default" | "spj" | "interactive"))
    {
        return Err(crate::shared::validation_error(
            "invalid problem list parameters",
        ));
    }
    let keyword = crate::shared::keyword_pattern(keyword.as_deref())?;
    let effective_visibility = can_see_all.then_some(visibility).flatten();
    let offset = (page - 1).saturating_mul(page_size);
    let count_sql = "SELECT COUNT(*) FROM problem p WHERE ($1::boolean OR p.visibility=1) AND ($2::smallint IS NULL OR p.visibility=$2) AND ($3::text IS NULL OR p.title ILIKE $3 ESCAPE E'\\\\' OR p.display_id ILIKE $3 ESCAPE E'\\\\') AND ($4::bigint IS NULL OR EXISTS (SELECT 1 FROM problem_tag pt WHERE pt.problem_id=p.id AND pt.tag_id=$4)) AND ($5::text IS NULL OR p.judge_mode=$5) AND ($6::bigint IS NULL OR p.created_by=$6)";
    let total: i64 = sqlx::query_scalar(count_sql)
        .bind(can_see_all)
        .bind(effective_visibility)
        .bind(&keyword)
        .bind(tag_id)
        .bind(judge_mode)
        .bind(created_by)
        .fetch_one(pool)
        .await
        .map_err(AppError::internal)?;
    // Use fixed SQL orderings to keep pagination eligible for the primary-key index.
    macro_rules! list_sql {
        ($direction:literal, $names:literal, $joins:literal) => {
            concat!("WITH page AS (
           SELECT p.id,p.display_id,p.title,p.visibility,p.judge_mode,p.time_limit_ms,
                  p.memory_limit_mb,p.judge_version,p.created_at,p.updated_at,p.created_by,p.updated_by
           FROM problem p
           WHERE ($1::boolean OR p.visibility=1) AND ($2::smallint IS NULL OR p.visibility=$2)
             AND ($3::text IS NULL OR p.title ILIKE $3 ESCAPE E'\\\\' OR p.display_id ILIKE $3 ESCAPE E'\\\\')
             AND ($4::bigint IS NULL OR EXISTS (
               SELECT 1 FROM problem_tag pt WHERE pt.problem_id=p.id AND pt.tag_id=$4
             ))
             AND ($5::text IS NULL OR p.judge_mode=$5) AND ($6::bigint IS NULL OR p.created_by=$6)
           ORDER BY p.id ", $direction, " LIMIT $8 OFFSET $9
         )
         SELECT p.*, COALESCE(s.submission_count,0) submission_count,
                COALESCE(s.ac_count,0) ac_count, COALESCE(usp.is_solved,FALSE) is_solved,
                COALESCE(s.wa_count,0) wa_count, COALESCE(s.tle_count,0) tle_count,
                COALESCE(s.mle_count,0) mle_count, COALESCE(s.re_count,0) re_count,
                COALESCE(s.ce_count,0) ce_count, latest.status latest_status,
                ", $names, "
         FROM page p LEFT JOIN problem_statistics s ON s.problem_id=p.id
         LEFT JOIN user_solved_problem usp ON usp.user_id=$7 AND usp.problem_id=p.id
         LEFT JOIN LATERAL (
             SELECT sub.status FROM submission sub
             WHERE sub.user_id=$7 AND sub.problem_id=p.id AND NOT COALESCE(usp.is_solved,FALSE)
             ORDER BY sub.id DESC LIMIT 1
         ) latest ON TRUE ", $joins, "
         ORDER BY p.id ", $direction)
        };
    }
    let sql = match scope {
        CatalogScope::Public { .. } => list_sql!(
            "ASC",
            "NULL::text AS created_by_nickname, NULL::text AS updated_by_nickname",
            ""
        ),
        CatalogScope::Admin { .. } => list_sql!(
            "DESC",
            "creator.nickname AS created_by_nickname, editor.nickname AS updated_by_nickname",
            "LEFT JOIN user_account creator ON creator.id=p.created_by
             LEFT JOIN user_account editor ON editor.id=p.updated_by"
        ),
    };
    let rows = sqlx::query_as::<_, CatalogRow>(sql)
        .bind(can_see_all)
        .bind(effective_visibility)
        .bind(&keyword)
        .bind(tag_id)
        .bind(judge_mode)
        .bind(created_by)
        .bind(actor_id)
        .bind(page_size)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(AppError::internal)?;
    let problem_ids = rows.iter().map(|item| item.problem.id).collect::<Vec<_>>();
    let mut items = rows
        .into_iter()
        .map(|row| AdminProblemListItemDto {
            problem: ProblemListItemDto::from(row.problem),
            created_at: row.created_at,
            updated_at: row.updated_at,
            created_by_nickname: nonblank_nickname(row.created_by_nickname),
            updated_by_nickname: nonblank_nickname(row.updated_by_nickname),
        })
        .collect::<Vec<_>>();
    if !problem_ids.is_empty() {
        let tag_rows = sqlx::query_as::<_, (i64, i64, String, Option<String>, Option<String>)>("SELECT pt.problem_id,t.id,t.name,t.color,t.description FROM problem_tag pt JOIN tag t ON t.id=pt.tag_id WHERE pt.problem_id=ANY($1) AND t.is_enabled=TRUE ORDER BY t.name,t.id")
            .bind(&problem_ids).fetch_all(pool).await.map_err(AppError::internal)?;
        let mut tags_by_problem: HashMap<i64, Vec<TagDto>> = HashMap::new();
        for (problem_id, id, name, color, description) in tag_rows {
            let tag = TagDto {
                id,
                name,
                color,
                description,
            };
            tags_by_problem.entry(problem_id).or_default().push(tag);
        }
        for item in &mut items {
            item.problem.tags = tags_by_problem.remove(&item.problem.id).unwrap_or_default();
        }
    }
    Ok(CatalogPage {
        items,
        total,
        page,
        page_size,
    })
}

fn nonblank_nickname(nickname: Option<String>) -> Option<String> {
    nickname.filter(|value| !value.trim().is_empty())
}

pub(super) async fn static_detail(
    pool: &PgPool,
    cache: &CacheClient,
    id: ProblemId,
) -> AppResult<ProblemStaticDetail> {
    let prefix = SharedCacheFamily::ProblemStaticDetail.tag_prefix();
    cache
        .get_or_load_versioned(
            pool,
            &[
                ("problem_create", 0),
                ("problem_display", id.get()),
                ("tags_global", 0),
                ("languages_global", 0),
            ],
            &format!("{prefix}:{id}:"),
            900_000,
            (ErrorCode::ProblemNotFound, "题目不存在"),
            move |conn| Box::pin(async move { load_static_detail(conn, id, true).await }),
        )
        .await
}

async fn load_static_detail(
    conn: &mut PgConnection,
    id: ProblemId,
    enabled_tags_only: bool,
) -> AppResult<Option<ProblemStaticDetail>> {
    let row = sqlx::query_as::<_, StaticProblemRow>(
        "SELECT id,created_by,display_id,title,description,input_desc,output_desc,examples,hint,visibility,
                judge_mode,judge_case_mode,time_limit_ms,memory_limit_mb,stack_limit_mb,judge_version,
                remove_end_blank,code_share,open_case_result FROM problem WHERE id=$1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let Some(row) = row else { return Ok(None) };
    let judge_case_mode = JudgeCaseMode::parse(&row.judge_case_mode)
        .ok_or_else(|| AppError::internal("invalid stored judge case mode"))?;
    let languages = sqlx::query_as::<_, LanguageDto>("SELECT l.id,l.name,l.description,l.starter_code,l.is_spj,l.sort_order FROM problem_language pl JOIN language l ON l.id=pl.language_id WHERE pl.problem_id=$1 AND l.is_enabled=TRUE ORDER BY l.sort_order,l.id")
        .bind(id).fetch_all(&mut *conn).await.map_err(AppError::internal)?;
    let tags = tags_for_problem(conn, id, enabled_tags_only).await?;
    Ok(Some(ProblemStaticDetail {
        row,
        judge_case_mode,
        languages,
        tags,
    }))
}

pub(super) async fn detail(
    pool: &PgPool,
    cache: &CacheClient,
    id: ProblemId,
    actor_id: Option<UserId>,
    can_see_all: bool,
) -> AppResult<ProblemDetailDto> {
    let detail = static_detail(pool, cache, id).await?;
    if detail.row.visibility != 1 && !can_see_all {
        return Err(AppError::biz(ErrorCode::ProblemHidden, "题目不可见"));
    }
    merge_detail(pool, id, actor_id, detail).await
}

async fn merge_detail(
    pool: &PgPool,
    id: ProblemId,
    actor_id: Option<UserId>,
    detail: ProblemStaticDetail,
) -> AppResult<ProblemDetailDto> {
    let ProblemStaticDetail {
        row,
        judge_case_mode,
        languages,
        tags,
    } = detail;
    let progress = sqlx::query_as::<_, ProblemProgress>(
        "SELECT COALESCE(s.submission_count,0) submission_count,
                COALESCE(s.ac_count,0) ac_count,COALESCE(usp.is_solved,FALSE) is_solved,
                COALESCE(s.wa_count,0) wa_count,COALESCE(s.tle_count,0) tle_count,
                COALESCE(s.mle_count,0) mle_count,COALESCE(s.re_count,0) re_count,
                COALESCE(s.ce_count,0) ce_count, u.username AS creator_username, u.nickname AS creator_nickname
         FROM (VALUES ($1::bigint)) AS p(id)
         LEFT JOIN problem_statistics s ON s.problem_id=p.id
         LEFT JOIN user_solved_problem usp ON usp.user_id=$2 AND usp.problem_id=p.id
         LEFT JOIN user_account u ON u.id=$3",
    )
    .bind(id)
    .bind(actor_id)
    .bind(row.created_by)
    .fetch_one(pool)
    .await
    .map_err(AppError::internal)?;
    Ok(ProblemDetailDto {
        id: row.id,
        display_id: row.display_id,
        title: row.title,
        description: row.description,
        input_desc: row.input_desc,
        output_desc: row.output_desc,
        examples: row.examples,
        hint: row.hint,
        visibility: row.visibility,
        judge_mode: row.judge_mode,
        creator_username: progress.creator_username,
        creator_nickname: progress.creator_nickname,
        judge_case_mode,
        time_limit_ms: row.time_limit_ms,
        memory_limit_mb: row.memory_limit_mb,
        stack_limit_mb: row.stack_limit_mb,
        remove_end_blank: row.remove_end_blank,
        code_share: row.code_share,
        open_case_result: row.open_case_result,
        judge_version: row.judge_version,
        submission_count: progress.submission_count,
        ac_count: progress.ac_count,
        is_solved: progress.is_solved,
        wa_count: progress.wa_count,
        tle_count: progress.tle_count,
        mle_count: progress.mle_count,
        re_count: progress.re_count,
        ce_count: progress.ce_count,
        languages,
        tags: tags.into_iter().map(TagDto::from).collect(),
    })
}

pub(super) async fn list_admin(
    pool: &PgPool,
    query: AdminProblemListQuery,
    actor_id: Option<UserId>,
) -> AppResult<AdminProblemPageDto> {
    let filters = ProblemListQuery {
        page: query.page,
        page_size: query.page_size,
        keyword: query.keyword,
        visibility: query.visibility,
        tag_id: query.tag_id,
    };
    let page = list_page(
        pool,
        filters,
        CatalogScope::Admin {
            judge_mode: query.judge_mode.as_deref(),
            created_by: query.created_by,
        },
        actor_id,
    )
    .await?;
    Ok(AdminProblemPageDto {
        items: page.items,
        total: page.total,
        page: page.page,
        page_size: page.page_size,
    })
}

pub(super) async fn list_item(
    tx: &mut Transaction<'_, Postgres>,
    id: ProblemId,
    actor_id: Option<UserId>,
) -> AppResult<ProblemListItemDto> {
    let row = sqlx::query_as::<_, ProblemListRow>(
        "SELECT p.id,p.display_id,p.title,p.visibility,p.judge_mode,p.time_limit_ms,
                p.memory_limit_mb,p.judge_version,COALESCE(s.submission_count,0) submission_count,
                COALESCE(s.ac_count,0) ac_count,COALESCE(usp.is_solved,FALSE) is_solved,COALESCE(s.wa_count,0) wa_count,COALESCE(s.tle_count,0) tle_count,COALESCE(s.mle_count,0) mle_count,COALESCE(s.re_count,0) re_count,
                COALESCE(s.ce_count,0) ce_count, latest.status latest_status
         FROM problem p LEFT JOIN problem_statistics s ON s.problem_id=p.id
         LEFT JOIN user_solved_problem usp ON usp.user_id=$2 AND usp.problem_id=p.id
         LEFT JOIN LATERAL (
             SELECT sub.status FROM submission sub
             WHERE sub.user_id=$2 AND sub.problem_id=p.id AND NOT COALESCE(usp.is_solved,FALSE)
             ORDER BY sub.id DESC LIMIT 1
         ) latest ON TRUE
         WHERE p.id=$1",
    )
    .bind(id)
    .bind(actor_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    let mut item = ProblemListItemDto::from(row);
    item.tags = tags_for_problem(&mut **tx, id, false)
        .await?
        .into_iter()
        .map(TagDto::from)
        .collect();
    Ok(item)
}

pub(super) async fn admin_detail(
    pool: &PgPool,
    id: ProblemId,
    actor_id: Option<UserId>,
) -> AppResult<AdminProblemDetailDto> {
    #[derive(sqlx::FromRow)]
    struct AdminFields {
        spj_code: Option<String>,
        spj_language: Option<String>,
        created_by: UserId,
        updated_by: UserId,
        language_ids: Vec<i64>,
        testcase_count: i64,
    }

    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let detail = load_static_detail(&mut conn, id, false)
        .await?
        .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    drop(conn);
    let problem = merge_detail(pool, id, actor_id, detail).await?;
    let fields = sqlx::query_as::<_, AdminFields>(
        "SELECT spj_code, spj_language, created_by, updated_by,
                ARRAY(SELECT pl.language_id FROM problem_language pl
                      JOIN language l ON l.id=pl.language_id
                      WHERE pl.problem_id=p.id AND l.is_enabled=TRUE
                      ORDER BY pl.language_id) AS language_ids,
                (SELECT COUNT(*) FROM problem_case WHERE problem_id=p.id) AS testcase_count
         FROM problem p WHERE id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    Ok(AdminProblemDetailDto {
        problem,
        spj_code: fields.spj_code,
        spj_language: fields.spj_language,
        created_by: fields.created_by,
        updated_by: fields.updated_by,
        language_ids: fields.language_ids,
        testcase_count: fields.testcase_count,
    })
}

async fn tags_for_problem<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    id: ProblemId,
    enabled_only: bool,
) -> AppResult<Vec<EnabledTag>> {
    sqlx::query_as::<_, EnabledTag>(
        "SELECT t.id,t.name,t.color,t.description FROM problem_tag pt JOIN tag t ON t.id=pt.tag_id
         WHERE pt.problem_id=$1 AND (NOT $2 OR t.is_enabled=TRUE) ORDER BY t.name,t.id",
    )
    .bind(id)
    .bind(enabled_only)
    .fetch_all(executor)
    .await
    .map_err(AppError::internal)
}
