use super::{dto::*, queries};
use crate::{invalid, ok, MonitorRuntime};
use axum::extract::{FromRef, Query, State};
use rhenium_auth::{CurrentUser, SessionStore};
use rhenium_core::{ApiResponse, AppError, AppResult};
use rhenium_infra::{
    cache::CacheClient,
    db::PgPool,
    mq::{topology, MqClient},
};
use serde::Deserialize;
use time::{Duration, OffsetDateTime, UtcOffset};

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OverviewQuery {
    pub tz_offset_mins: Option<i16>,
}

pub fn today_window(
    now: OffsetDateTime,
    offset_mins: i16,
) -> AppResult<(OffsetDateTime, OffsetDateTime)> {
    if !(-720..=840).contains(&offset_mins) {
        return Err(invalid("invalid timezone offset"));
    }
    let offset =
        UtcOffset::from_whole_seconds(i32::from(offset_mins) * 60).map_err(AppError::internal)?;
    let start = now
        .to_offset(offset)
        .date()
        .midnight()
        .assume_offset(offset)
        .to_offset(UtcOffset::UTC);
    Ok((start, start + Duration::days(1)))
}

#[utoipa::path(get, path="/api/admin/monitor/overview", operation_id="monitor_overview", tag="monitor", params(OverviewQuery), security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200, body=ApiResponse<MonitorOverviewDto>)))]
pub async fn handler<S>(
    State(runtime): State<MonitorRuntime>,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(mq): State<MqClient>,
    State(sessions): State<SessionStore>,
    query: Result<Query<OverviewQuery>, axum::extract::rejection::QueryRejection>,
    _user: CurrentUser,
) -> AppResult<axum::Json<ApiResponse<MonitorOverviewDto>>>
where
    S: Clone + Send + Sync + 'static,
    MonitorRuntime: FromRef<S>,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    MqClient: FromRef<S>,
    SessionStore: FromRef<S>,
{
    let Query(query) = query.map_err(|_| invalid("invalid overview query"))?;
    let offset = query.tz_offset_mins.unwrap_or(0);
    let window = today_window(OffsetDateTime::now_utc(), offset)?;
    let value = runtime
        .overview_cache
        .try_get_with(
            offset,
            load(&runtime, &pool, &cache, &mq, &sessions, window),
        )
        .await
        .map_err(|error| AppError::internal(error.to_string()))?;
    Ok(ok(value))
}

async fn load(
    runtime: &MonitorRuntime,
    pool: &PgPool,
    cache: &CacheClient,
    mq: &MqClient,
    sessions: &SessionStore,
    window: (OffsetDateTime, OffsetDateTime),
) -> AppResult<MonitorOverviewDto> {
    let (
        summary,
        today_verdicts,
        today_languages,
        hourly_trend,
        active_contests,
        online_users,
        queue,
        judgers,
        stuck_count,
    ) = tokio::join!(
        queries::summary(pool, window),
        queries::verdicts(pool, window),
        queries::languages(pool, window),
        queries::hourly(pool),
        queries::contests(pool),
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            sessions.count_online_sessions()
        ),
        mq.inspect_queues(&[topology::JUDGE_TASK_QUEUE]),
        crate::system::service::probe_judgers(runtime),
        crate::stuck::service::count_stuck(pool, cache)
    );
    let mut summary = summary?;
    summary.online_users = match online_users {
        Ok(Ok(count)) => count as u64,
        _ => {
            tracing::warn!("Online session count unavailable");
            0
        }
    };
    summary.pending_queue_length = queue
        .ok()
        .and_then(|queues| queues.first().map(|queue| queue.messages));
    summary.total_judgers = judgers.len() as u32;
    summary.online_judgers = judgers.iter().filter(|node| node.reachable).count() as u32;
    summary.stuck_count = stuck_count?;
    Ok(MonitorOverviewDto {
        summary,
        today_verdicts: today_verdicts?,
        today_languages: today_languages?,
        hourly_trend: hourly_trend?,
        active_contests: active_contests?,
    })
}
