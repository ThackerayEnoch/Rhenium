use rhenium_core::{AppError, AppResult, ErrorCode, ProblemId, UserId};
use rhenium_infra::db::PgPool;
use sqlx::{Postgres, Transaction};
use std::collections::HashMap;

use super::dto::{
    AdminProblemDetailDto, AdminProblemListQuery, ProblemDetailDto, ProblemListItemDto,
    ProblemListQuery, ProblemListRow, ProblemPageDto,
};
use crate::{language::LanguageDto, tag::TagDto};

#[derive(sqlx::FromRow)]
struct ProblemDetailRow {
    id: i64,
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
    judge_case_mode: String,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
    remove_end_blank: bool,
    code_share: bool,
    open_case_result: bool,
    judge_version: i64,
    submission_count: i32,
    ac_count: i32,
    is_solved: bool,
    wa_count: i32,
    tle_count: i32,
    mle_count: i32,
    re_count: i32,
}

pub(super) async fn list(
    pool: &PgPool,
    can_see_all: bool,
    query: ProblemListQuery,
    judge_mode: Option<&str>,
    created_by: Option<UserId>,
    actor_id: Option<UserId>,
) -> AppResult<ProblemPageDto> {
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
    let sql = "SELECT p.id,p.display_id,p.title,p.visibility,p.judge_mode,p.time_limit_ms,p.memory_limit_mb,p.judge_version,COALESCE(s.submission_count,0) submission_count,COALESCE(s.ac_count,0) ac_count,COALESCE(usp.is_solved,FALSE) is_solved,COALESCE(s.wa_count,0) wa_count,COALESCE(s.tle_count,0) tle_count,COALESCE(s.mle_count,0) mle_count,COALESCE(s.re_count,0) re_count FROM problem p LEFT JOIN problem_statistics s ON s.problem_id=p.id LEFT JOIN user_solved_problem usp ON usp.user_id=$7 AND usp.problem_id=p.id WHERE ($1::boolean OR p.visibility=1) AND ($2::smallint IS NULL OR p.visibility=$2) AND ($3::text IS NULL OR p.title ILIKE $3 ESCAPE E'\\\\' OR p.display_id ILIKE $3 ESCAPE E'\\\\') AND ($4::bigint IS NULL OR EXISTS (SELECT 1 FROM problem_tag pt WHERE pt.problem_id=p.id AND pt.tag_id=$4)) AND ($5::text IS NULL OR p.judge_mode=$5) AND ($6::bigint IS NULL OR p.created_by=$6) ORDER BY p.id ASC LIMIT $8 OFFSET $9";
    let rows = sqlx::query_as::<_, ProblemListRow>(sql)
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
    let problem_ids = rows.iter().map(|item| item.id).collect::<Vec<_>>();
    let mut items = rows
        .into_iter()
        .map(ProblemListItemDto::from)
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
            item.tags = tags_by_problem.remove(&item.id).unwrap_or_default();
        }
    }
    Ok(ProblemPageDto {
        items,
        total,
        page,
        page_size,
    })
}

pub(super) async fn detail(
    pool: &PgPool,
    id: ProblemId,
    actor_id: Option<UserId>,
    can_see_all: bool,
    enabled_tags_only: bool,
) -> AppResult<ProblemDetailDto> {
    let row = sqlx::query_as::<_, ProblemDetailRow>("SELECT p.id,p.display_id,p.title,p.description,p.input_desc,p.output_desc,p.examples,p.hint,p.visibility,p.judge_mode,p.judge_case_mode,p.time_limit_ms,p.memory_limit_mb,p.stack_limit_mb,p.remove_end_blank,p.code_share,p.open_case_result,p.judge_version,COALESCE(s.submission_count,0) submission_count,COALESCE(s.ac_count,0) ac_count,COALESCE(usp.is_solved,FALSE) is_solved,COALESCE(s.wa_count,0) wa_count,COALESCE(s.tle_count,0) tle_count,COALESCE(s.mle_count,0) mle_count,COALESCE(s.re_count,0) re_count FROM problem p LEFT JOIN problem_statistics s ON s.problem_id=p.id LEFT JOIN user_solved_problem usp ON usp.user_id=$2 AND usp.problem_id=p.id WHERE p.id=$1")
        .bind(id).bind(actor_id).fetch_optional(pool).await.map_err(AppError::internal)?
        .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    if row.visibility == 2 && !can_see_all {
        return Err(AppError::biz(ErrorCode::ProblemHidden, "题目不可见"));
    }
    let languages = sqlx::query_as::<_, LanguageDto>("SELECT l.id,l.name,l.description,l.starter_code,l.is_spj,l.sort_order FROM problem_language pl JOIN language l ON l.id=pl.language_id WHERE pl.problem_id=$1 AND l.is_enabled=TRUE ORDER BY l.sort_order,l.id")
        .bind(id).fetch_all(pool).await.map_err(AppError::internal)?;
    let tags = tags_for_problem(pool, id, enabled_tags_only).await?;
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
        judge_case_mode: rhenium_core::JudgeCaseMode::parse(&row.judge_case_mode)
            .ok_or_else(|| AppError::internal("invalid stored judge case mode"))?,
        time_limit_ms: row.time_limit_ms,
        memory_limit_mb: row.memory_limit_mb,
        stack_limit_mb: row.stack_limit_mb,
        remove_end_blank: row.remove_end_blank,
        code_share: row.code_share,
        open_case_result: row.open_case_result,
        judge_version: row.judge_version,
        submission_count: row.submission_count,
        ac_count: row.ac_count,
        is_solved: row.is_solved,
        wa_count: row.wa_count,
        tle_count: row.tle_count,
        mle_count: row.mle_count,
        re_count: row.re_count,
        languages,
        tags,
    })
}

pub(super) async fn list_admin(
    pool: &PgPool,
    query: AdminProblemListQuery,
    actor_id: Option<UserId>,
) -> AppResult<ProblemPageDto> {
    let filters = ProblemListQuery {
        page: query.page,
        page_size: query.page_size,
        keyword: query.keyword,
        visibility: query.visibility,
        tag_id: query.tag_id,
    };
    list(
        pool,
        true,
        filters,
        query.judge_mode.as_deref(),
        query.created_by,
        actor_id,
    )
    .await
}

pub(super) async fn list_item(
    tx: &mut Transaction<'_, Postgres>,
    id: ProblemId,
    actor_id: Option<UserId>,
) -> AppResult<ProblemListItemDto> {
    let row = sqlx::query_as::<_, ProblemListRow>(
        "SELECT p.id,p.display_id,p.title,p.visibility,p.judge_mode,p.time_limit_ms,
                p.memory_limit_mb,p.judge_version,COALESCE(s.submission_count,0) submission_count,
                COALESCE(s.ac_count,0) ac_count,COALESCE(usp.is_solved,FALSE) is_solved,COALESCE(s.wa_count,0) wa_count,COALESCE(s.tle_count,0) tle_count,COALESCE(s.mle_count,0) mle_count,COALESCE(s.re_count,0) re_count
         FROM problem p LEFT JOIN problem_statistics s ON s.problem_id=p.id LEFT JOIN user_solved_problem usp ON usp.user_id=$2 AND usp.problem_id=p.id WHERE p.id=$1",
    )
    .bind(id)
    .bind(actor_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(AppError::internal)?;
    let mut item = ProblemListItemDto::from(row);
    item.tags = tags_for_problem(&mut **tx, id, false).await?;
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

    let problem = detail(pool, id, actor_id, true, false).await?;
    let fields = sqlx::query_as::<_, AdminFields>(
        "SELECT spj_code, spj_language, created_by, updated_by,
                ARRAY(SELECT language_id FROM problem_language
                      WHERE problem_id=p.id ORDER BY language_id) AS language_ids,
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
) -> AppResult<Vec<TagDto>> {
    sqlx::query_as::<_, TagDto>(
        "SELECT t.id,t.name,t.color,t.description FROM problem_tag pt JOIN tag t ON t.id=pt.tag_id
         WHERE pt.problem_id=$1 AND (NOT $2 OR t.is_enabled=TRUE) ORDER BY t.name,t.id",
    )
    .bind(id)
    .bind(enabled_only)
    .fetch_all(executor)
    .await
    .map_err(AppError::internal)
}
