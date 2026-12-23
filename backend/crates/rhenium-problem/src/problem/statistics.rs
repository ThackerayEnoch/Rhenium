use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ErrorCode, ProblemId};
use rhenium_infra::{
    cache::{CacheClient, CacheLoadSpec, SharedCacheFamily},
    db::PgPool,
};

use super::{dto::ProblemStatisticsDto, service};

#[derive(sqlx::FromRow)]
pub(super) struct ProblemProgress {
    pub(super) submission_count: i32,
    pub(super) ac_count: i32,
    pub(super) is_solved: bool,
    pub(super) wa_count: i32,
    pub(super) tle_count: i32,
    pub(super) mle_count: i32,
    pub(super) re_count: i32,
    pub(super) ce_count: i32,
    pub(super) creator_username: Option<String>,
    pub(super) creator_nickname: Option<String>,
}

pub(super) async fn load(
    pool: &PgPool,
    cache: &CacheClient,
    actor: &AuthSession,
    id: ProblemId,
) -> AppResult<ProblemStatisticsDto> {
    match service::cached_view(Some(actor), id).await? {
        Some(_) => {}
        None => {
            service::check_view(pool, actor, id).await?;
        }
    }
    let prefix = SharedCacheFamily::ProblemStatistics.tag_prefix();
    let key = format!("{prefix}_{id}_e0");
    cache
        .get_or_load_locked(
            CacheLoadSpec::new(
                &key,
                "e0",
                30_000,
                (ErrorCode::ProblemNotFound, "题目不存在"),
                cache.cache_config(),
            ),
            || async move {
                let counts = sqlx::query_as(
                    "SELECT p.id AS problem_id, COALESCE(s.submission_count,0) AS submission_count,
                            COALESCE(s.ac_count,0) AS ac_count, COALESCE(s.wa_count,0) AS wa_count,
                            COALESCE(s.tle_count,0) AS tle_count, COALESCE(s.mle_count,0) AS mle_count,
                            COALESCE(s.re_count,0) AS re_count, COALESCE(s.ce_count,0) AS ce_count
                     FROM problem p LEFT JOIN problem_statistics s ON s.problem_id = p.id
                     WHERE p.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await
                .map_err(AppError::internal)?
                .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
                Ok(Some(counts))
            },
        )
        .await
}
