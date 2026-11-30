use rhenium_core::{ContestId, NoticeId, ProblemId, UserId};
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub enum TtlPolicy {
    Fixed(Duration),
    Jittered { base: Duration, jitter_ratio: f64 },
    KeepTtl,
}

impl TtlPolicy {
    pub fn resolve_secs(self) -> Option<u64> {
        match self {
            Self::Fixed(d) => Some(d.as_secs().max(1)),
            Self::Jittered { base, jitter_ratio } => {
                let base_secs = base.as_secs_f64();
                let delta = base_secs * jitter_ratio.clamp(0.0, 0.5);
                let factor: f64 = rand::random::<f64>() * 2.0 - 1.0;
                Some((base_secs + delta * factor).round().max(1.0) as u64)
            }
            Self::KeepTtl => None,
        }
    }
}

/// Centralized Redis key registry for the entire Rhenium backend.
#[derive(Debug, Clone, Copy)]
pub enum RedisKey<'a> {
    LoginToken(&'a str),
    LoginUser(UserId),
    OnlineTokenIndex,
    LoginFailCount(&'a str),
    IpLoginSpeed(&'a str),

    UserProfile(UserId),
    UserStats(UserId),
    UserRankPage(u32),
    NoticeInfo(NoticeId),
    NoticeList,

    AllLanguages,
    ProblemJudgeInfo {
        pid: ProblemId,
        version: i64,
    },
    ProblemTestcaseInfo {
        pid: ProblemId,
        version: i64,
    },

    ContestInfo(ContestId),
    /// Per-contest problem limit overrides (`time_limit_ms`, `memory_limit_mb`, `stack_limit_mb`),
    /// isolated from global problem cache to prevent cross-contest cache pollution.
    ContestProblemLimits {
        cid: ContestId,
        pid: ProblemId,
    },
    ContestRank(ContestId),
    ContestEndNotified(ContestId),

    SystemConfigPublic,
    ImageBytes {
        parent_dir: &'a str,
        file_name: &'a str,
    },

    LockContestRank(ContestId),
    LockCronJob(&'a str),
    CacheInvalidatePubSub,
}

impl<'a> RedisKey<'a> {
    pub const TOKEN_TTL_SECS: u64 = 3600;
    pub const TOKEN_RENEW_THRESHOLD_SECS: i64 = 1800;

    pub fn as_key(&self) -> String {
        match self {
            Self::LoginToken(token) => format!("rhenium:auth:token:{token}"),
            Self::LoginUser(uid) => format!("rhenium:auth:user:{uid}"),
            Self::OnlineTokenIndex => "rhenium:auth:online_tokens".to_owned(),
            Self::LoginFailCount(username) => format!("rhenium:auth:fail:{username}"),
            Self::IpLoginSpeed(ip) => format!("rhenium:auth:ip_speed:{ip}"),

            Self::UserProfile(uid) => format!("rhenium:user:profile:{uid}"),
            Self::UserStats(uid) => format!("rhenium:user:stats:{uid}"),
            Self::UserRankPage(page) => format!("rhenium:user:rank:page:{page}"),
            Self::NoticeInfo(nid) => format!("rhenium:notice:info:{nid}"),
            Self::NoticeList => "rhenium:notice:list".to_owned(),

            Self::AllLanguages => "rhenium:problem:languages:all".to_owned(),
            Self::ProblemJudgeInfo { pid, version } => {
                format!("rhenium:problem:{pid}:judge:v{version}")
            }
            Self::ProblemTestcaseInfo { pid, version } => {
                format!("rhenium:problem:{pid}:testcase:v{version}")
            }

            Self::ContestInfo(cid) => format!("rhenium:contest:{cid}:info"),
            Self::ContestProblemLimits { cid, pid } => {
                format!("rhenium:contest:{cid}:problem:{pid}:limits")
            }
            Self::ContestRank(cid) => format!("rhenium:contest:{cid}:rank"),
            Self::ContestEndNotified(cid) => format!("rhenium:contest:{cid}:end_notified"),

            Self::SystemConfigPublic => "rhenium:system:config:public".to_owned(),
            Self::ImageBytes {
                parent_dir,
                file_name,
            } => format!("rhenium:file:img:{parent_dir}:{file_name}"),

            Self::LockContestRank(cid) => format!("rhenium:lock:contest_rank:{cid}"),
            Self::LockCronJob(job_name) => format!("rhenium:lock:cron:{job_name}"),
            Self::CacheInvalidatePubSub => "rhenium:pubsub:cache_invalidate".to_owned(),
        }
    }

    pub fn default_ttl(&self) -> TtlPolicy {
        match self {
            Self::LoginToken(_) | Self::LoginUser(_) => {
                TtlPolicy::Fixed(Duration::from_secs(Self::TOKEN_TTL_SECS))
            }
            Self::OnlineTokenIndex => TtlPolicy::KeepTtl,
            Self::LoginFailCount(_) => TtlPolicy::Fixed(Duration::from_secs(600)),
            Self::IpLoginSpeed(_) => TtlPolicy::Fixed(Duration::from_secs(60)),

            Self::UserProfile(_)
            | Self::UserStats(_)
            | Self::NoticeInfo(_)
            | Self::NoticeList
            | Self::AllLanguages
            | Self::ContestInfo(_)
            | Self::ContestProblemLimits { .. }
            | Self::SystemConfigPublic => TtlPolicy::Jittered {
                base: Duration::from_secs(600),
                jitter_ratio: 0.15,
            },

            Self::UserRankPage(_) => TtlPolicy::Fixed(Duration::from_secs(15)),

            Self::ProblemJudgeInfo { .. } | Self::ProblemTestcaseInfo { .. } => {
                TtlPolicy::Jittered {
                    base: Duration::from_secs(1800),
                    jitter_ratio: 0.10,
                }
            }

            Self::ContestRank(_) => TtlPolicy::Jittered {
                base: Duration::from_secs(30),
                jitter_ratio: 0.15,
            },
            Self::ContestEndNotified(_) => TtlPolicy::Fixed(Duration::from_secs(86_400)),
            Self::ImageBytes { .. } => TtlPolicy::Jittered {
                base: Duration::from_secs(3600),
                jitter_ratio: 0.15,
            },

            Self::LockContestRank(_) | Self::LockCronJob(_) => {
                TtlPolicy::Fixed(Duration::from_secs(10))
            }
            Self::CacheInvalidatePubSub => TtlPolicy::KeepTtl,
        }
    }
}
