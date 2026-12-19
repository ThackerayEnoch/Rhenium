use super::{dto::*, queries};
use crate::{invalid, ok, MonitorRuntime};
use axum::extract::{FromRef, Query, State};
use rhenium_auth::{CurrentUser, SessionStore};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode};
use rhenium_infra::{
    cache::{CacheClient, CacheLoadSpec, SharedCacheFamily},
    db::PgPool,
    mq::{topology, MqClient},
};
use serde::{Deserialize, Serialize};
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
    let first = Box::pin(load_overview(
        &runtime, &pool, &cache, &mq, &sessions, offset,
    ));
    let probes = crate::system::service::probe_judgers(&runtime);
    let (first, judgers) = tokio::join!(first, probes);
    let mut value = first?;
    if !value.is_fresh(OffsetDateTime::now_utc()) {
        value = Box::pin(load_overview(
            &runtime, &pool, &cache, &mq, &sessions, offset,
        ))
        .await?;
    }
    let mut result = value.data.into_dto();
    result.summary.total_judgers = judgers.len() as u32;
    result.summary.online_judgers = judgers.iter().filter(|node| node.reachable).count() as u32;
    Ok(ok(result))
}

#[derive(Clone)]
pub(crate) struct LocalOverview {
    data: SharedOverview,
    expires_at_ms: i64,
}

impl LocalOverview {
    fn is_fresh(&self, now: OffsetDateTime) -> bool {
        epoch_millis(now) < self.expires_at_ms
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct SharedSummary {
    total_users: i64,
    online_users: u64,
    total_problems: i64,
    public_problems: i64,
    active_contest_count: i64,
    today_submissions: i64,
    today_accepted: i64,
    total_submissions: i64,
    total_accepted: i64,
    stuck_count: i64,
    unresolved_error_count: i64,
    pending_queue_length: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
struct SharedOverview {
    summary: SharedSummary,
    today_verdicts: VerdictCounts,
    today_languages: Vec<LanguageSubmissionCountDto>,
    hourly_trend: Vec<HourlySubmissionTrendDto>,
    active_contests: Vec<ActiveContestDto>,
}

impl SharedOverview {
    fn into_dto(self) -> MonitorOverviewDto {
        let summary = self.summary;
        MonitorOverviewDto {
            summary: OverviewSummary {
                total_users: summary.total_users,
                online_users: summary.online_users,
                total_problems: summary.total_problems,
                public_problems: summary.public_problems,
                active_contest_count: summary.active_contest_count,
                today_submissions: summary.today_submissions,
                today_accepted: summary.today_accepted,
                total_submissions: summary.total_submissions,
                total_accepted: summary.total_accepted,
                stuck_count: summary.stuck_count,
                unresolved_error_count: summary.unresolved_error_count,
                pending_queue_length: summary.pending_queue_length,
                online_judgers: 0,
                total_judgers: 0,
            },
            today_verdicts: self.today_verdicts,
            today_languages: self.today_languages,
            hourly_trend: self.hourly_trend,
            active_contests: self.active_contests,
        }
    }
}

fn epoch_millis(time: OffsetDateTime) -> i64 {
    i64::try_from(time.unix_timestamp_nanos().div_euclid(1_000_000)).unwrap_or_else(|_| {
        if time.unix_timestamp() < 0 {
            i64::MIN
        } else {
            i64::MAX
        }
    })
}

fn local_expires_at(now_ms: i64, midnight_ms: i64) -> i64 {
    now_ms.saturating_add(2_000).min(midnight_ms)
}

fn day_bucket(window_start: OffsetDateTime, offset: i16) -> i32 {
    let date = (window_start + Duration::minutes(i64::from(offset))).date();
    date.year() * 10_000 + i32::from(date.month() as u8) * 100 + i32::from(date.day())
}

async fn load_overview(
    runtime: &MonitorRuntime,
    pool: &PgPool,
    cache: &CacheClient,
    mq: &MqClient,
    sessions: &SessionStore,
    offset: i16,
) -> AppResult<LocalOverview> {
    let config = cache.cache_config();
    for _ in 0..3 {
        let now = OffsetDateTime::now_utc();
        let window = today_window(now, offset)?;
        let midnight_ms = epoch_millis(window.1);
        if !config.v2_read_enabled {
            let data = Box::pin(load(pool, cache, mq, sessions, window)).await;
            let now_ms = epoch_millis(OffsetDateTime::now_utc());
            if now_ms >= midnight_ms {
                continue;
            }
            return Ok(LocalOverview {
                data: data?,
                expires_at_ms: local_expires_at(now_ms, midnight_ms),
            });
        }
        let day = day_bucket(window.0, offset);
        let key = (offset, day);
        // Keep loader state out of the nested cache and lock polling frames.
        let result = runtime
            .overview_cache
            .try_get_with(
                key,
                Box::pin(async {
                    let prefix = SharedCacheFamily::MonitorOverviewShared.tag_prefix();
                    let tag = format!("{prefix}:tz{offset}:d{day:08}");
                    let mut spec = CacheLoadSpec::new(
                        &tag,
                        &tag,
                        3_000,
                        (ErrorCode::ServiceUnavailable, "监控概览暂不可用"),
                        config,
                    );
                    spec.valid_until_ms = Some(midnight_ms);
                    let data = cache
                        .get_or_load_locked(spec, || {
                            Box::pin(async {
                                Ok(Some(load(pool, cache, mq, sessions, window).await?))
                            })
                        })
                        .await?;
                    Ok::<_, AppError>(LocalOverview {
                        data,
                        expires_at_ms: local_expires_at(
                            epoch_millis(OffsetDateTime::now_utc()),
                            midnight_ms,
                        ),
                    })
                }),
            )
            .await;
        let now = OffsetDateTime::now_utc();
        match result {
            Ok(value) if value.is_fresh(now) => return Ok(value),
            Ok(_) => runtime.overview_cache.invalidate(&key).await,
            Err(_) if epoch_millis(now) >= midnight_ms => continue,
            Err(error) => {
                return Err(match error.as_ref() {
                    AppError::Business {
                        code,
                        message,
                        details,
                    } => AppError::Business {
                        code: *code,
                        message: message.clone(),
                        details: details.clone(),
                    },
                    AppError::Internal(message) => AppError::internal(message),
                });
            }
        }
    }
    Err(AppError::biz(
        ErrorCode::ServiceUnavailable,
        "监控概览暂不可用",
    ))
}

async fn load(
    pool: &PgPool,
    cache: &CacheClient,
    mq: &MqClient,
    sessions: &SessionStore,
    window: (OffsetDateTime, OffsetDateTime),
) -> AppResult<SharedOverview> {
    let (
        summary,
        today_verdicts,
        today_languages,
        hourly_trend,
        active_contests,
        online_users,
        queue,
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
        crate::stuck::service::count_stuck(pool, cache)
    );
    let summary = summary?;
    let online_users = match online_users {
        Ok(Ok(count)) => count as u64,
        _ => {
            tracing::warn!("Online session count unavailable");
            0
        }
    };
    let pending_queue_length = queue
        .ok()
        .and_then(|queues| queues.first().map(|queue| queue.messages));
    Ok(SharedOverview {
        summary: SharedSummary {
            total_users: summary.total_users,
            online_users,
            total_problems: summary.total_problems,
            public_problems: summary.public_problems,
            active_contest_count: summary.active_contest_count,
            today_submissions: summary.today_submissions,
            today_accepted: summary.today_accepted,
            total_submissions: summary.total_submissions,
            total_accepted: summary.total_accepted,
            stuck_count: stuck_count?,
            unresolved_error_count: summary.unresolved_error_count,
            pending_queue_length,
        },
        today_verdicts: today_verdicts?,
        today_languages: today_languages?,
        hourly_trend: hourly_trend?,
        active_contests: active_contests?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_loader_futures_keep_bounded_inline_state() {
        // Inspect the concrete production future types without constructing clients
        // or polling anything that can perform I/O.
        type Inputs<'a> = (
            &'a MonitorRuntime,
            &'a PgPool,
            &'a CacheClient,
            &'a MqClient,
            &'a SessionStore,
        );
        let overview = future_size(|(runtime, pool, cache, mq, sessions): Inputs<'_>| {
            load_overview(runtime, pool, cache, mq, sessions, 0)
        });
        let aggregate = future_size(|(_, pool, cache, mq, sessions): Inputs<'_>| {
            load(
                pool,
                cache,
                mq,
                sessions,
                (OffsetDateTime::UNIX_EPOCH, OffsetDateTime::UNIX_EPOCH),
            )
        });
        assert!(
            overview < 16 * 1024 && aggregate < 16 * 1024,
            "overview loader future: {overview} bytes, aggregate future: {aggregate} bytes"
        );
    }

    fn future_size<A, F: std::future::Future>(_: impl FnOnce(A) -> F) -> usize {
        std::mem::size_of::<F>()
    }

    #[test]
    fn local_expiry_is_clamped_to_midnight_and_never_extends_two_seconds() {
        assert_eq!(local_expires_at(10_000, 10_250), 10_250);
        assert_eq!(local_expires_at(10_000, 20_000), 12_000);
        assert_eq!(local_expires_at(10_250, 10_250), 10_250);
    }

    #[test]
    fn day_bucket_advances_at_the_requested_local_midnight() {
        let midnight = OffsetDateTime::from_unix_timestamp(1_767_196_800).unwrap();
        let (end_of_yesterday, today) = (midnight - Duration::milliseconds(1), midnight);
        for (now, expected) in [(end_of_yesterday, 20251231), (today, 20260101)] {
            let (start, _) = today_window(now, 480).unwrap();
            assert_eq!(day_bucket(start, 480), expected);
        }
    }
}
