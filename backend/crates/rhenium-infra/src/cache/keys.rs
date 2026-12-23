use rhenium_core::{ContestId, JudgeStatus, NoticeId, ProblemId, SubmissionId, UserId};
use std::time::Duration;

pub(super) fn authz_decision_tag(
    policy: &str,
    user: i64,
    resource: Option<i64>,
    epochs: &str,
    phase: i64,
) -> String {
    let resource = resource.unwrap_or(0);
    if phase < 0 {
        format!("authz:{policy}:{user}:{resource}:{epochs}")
    } else {
        format!("authz:{policy}:{user}:{resource}:{epochs}:p{phase}")
    }
}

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
    UserMinEpoch(UserId),
    OnlineTokenIndex,
    OnlineTokenSnapshot(&'a str),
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

    JudgePendingQueue,
    SubmissionStatus(SubmissionId),
    SubmissionCooldown(UserId),
    SubmissionMinuteWindow(UserId),

    SystemConfigPublic,
    CacheV2Data(&'a str),
    CacheV2Lock(&'a str),
    ImageBytes {
        parent_dir: &'a str,
        file_name: &'a str,
    },

    LockContestRank(ContestId),
    LockCronJob(&'a str),
    CacheInvalidatePubSub,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block1CacheFamily {
    SystemConfigPublic,
    NoticeList,
    NoticeInfo,
    UserProfile,
    UserRankPage,
    AllLanguages,
    ContestRank,
}

impl Block1CacheFamily {
    pub const ALL: [Self; 7] = [
        Self::SystemConfigPublic,
        Self::NoticeList,
        Self::NoticeInfo,
        Self::UserProfile,
        Self::UserRankPage,
        Self::AllLanguages,
        Self::ContestRank,
    ];

    pub const fn tag_prefix(self) -> &'static str {
        match self {
            Self::SystemConfigPublic => "config_public",
            Self::NoticeList => "notices_global",
            Self::NoticeInfo => "notice_info",
            Self::UserProfile => "user_profile",
            Self::UserRankPage => "user_rank_page",
            Self::AllLanguages => "languages_global",
            Self::ContestRank => "contest_rank",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedCacheFamily {
    SystemConfigPublic,
    NoticeList,
    NoticeInfo,
    UserProfile,
    UserRankPage,
    AllLanguages,
    ContestRank,
    AuthzDecision,
    AllEnabledTags,
    ProblemStaticDetail,
    ProblemStatistics,
    ProblemJudgeInfo,
    ProblemTestcaseInfo,
    ContestInfoStatic,
    ContestAnnouncements,
    ContestProblemListStatic,
    ContestProblemDetailStatic,
    ContestProblemStatistics,
    MonitorOverviewShared,
}

impl SharedCacheFamily {
    pub const ALL: [Self; 19] = [
        Self::SystemConfigPublic,
        Self::NoticeList,
        Self::NoticeInfo,
        Self::UserProfile,
        Self::UserRankPage,
        Self::AllLanguages,
        Self::ContestRank,
        Self::AuthzDecision,
        Self::AllEnabledTags,
        Self::ProblemStaticDetail,
        Self::ProblemStatistics,
        Self::ProblemJudgeInfo,
        Self::ProblemTestcaseInfo,
        Self::ContestInfoStatic,
        Self::ContestAnnouncements,
        Self::ContestProblemListStatic,
        Self::ContestProblemDetailStatic,
        Self::ContestProblemStatistics,
        Self::MonitorOverviewShared,
    ];

    pub const fn tag_prefix(self) -> &'static str {
        match self {
            Self::SystemConfigPublic => Block1CacheFamily::SystemConfigPublic.tag_prefix(),
            Self::NoticeList => Block1CacheFamily::NoticeList.tag_prefix(),
            Self::NoticeInfo => Block1CacheFamily::NoticeInfo.tag_prefix(),
            Self::UserProfile => Block1CacheFamily::UserProfile.tag_prefix(),
            Self::UserRankPage => Block1CacheFamily::UserRankPage.tag_prefix(),
            Self::AllLanguages => Block1CacheFamily::AllLanguages.tag_prefix(),
            Self::ContestRank => Block1CacheFamily::ContestRank.tag_prefix(),
            Self::AuthzDecision => "authz",
            Self::AllEnabledTags => "tags_en",
            Self::ProblemStaticDetail => "prob_st_v2",
            Self::ProblemStatistics => "prob_stat",
            Self::ProblemJudgeInfo => "prob_judge",
            Self::ProblemTestcaseInfo => "prob_tc",
            Self::ContestInfoStatic => "c_info",
            Self::ContestAnnouncements => "c_ann",
            Self::ContestProblemListStatic => "c_plist",
            Self::ContestProblemDetailStatic => "c_pdet_v2",
            Self::ContestProblemStatistics => "c_pstat",
            Self::MonitorOverviewShared => "mon_ov",
        }
    }
}

impl<'a> RedisKey<'a> {
    pub fn is_lock_key(&self) -> bool {
        matches!(
            self,
            Self::LockContestRank(_) | Self::LockCronJob(_) | Self::CacheV2Lock(_)
        )
    }

    pub const TOKEN_TTL_SECS: u64 = 3600;
    pub const ONLINE_TOKEN_SNAPSHOT_TTL_SECS: u64 = 10;
    pub const TOKEN_RENEW_THRESHOLD_SECS: i64 = 1800;
    pub const JUDGE_INTERMEDIATE_TTL_SECS: u64 = 30;
    pub const JUDGE_TERMINAL_TTL_SECS: u64 = 1800;

    pub fn as_key(&self) -> String {
        match self {
            Self::LoginToken(token) => format!("rhenium:auth:token:{token}"),
            Self::LoginUser(uid) => format!("rhenium:auth:user:{uid}"),
            Self::UserMinEpoch(uid) => format!("rhenium:auth:user_min_epoch:{uid}"),
            Self::OnlineTokenIndex => "rhenium:auth:online_tokens".to_owned(),
            Self::OnlineTokenSnapshot(id) => format!("rhenium:auth:online_snapshot:{id}"),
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

            Self::SubmissionCooldown(uid) => format!("rhenium:submission:cooldown:{uid}"),
            Self::SubmissionMinuteWindow(uid) => format!("rhenium:submission:rate_min:{uid}"),
            Self::JudgePendingQueue => "rhenium:judge:queue:pending".to_owned(),
            Self::SubmissionStatus(submission_id) => {
                format!("rhenium:judge:status:{submission_id}")
            }

            Self::SystemConfigPublic => "rhenium:system:config:public".to_owned(),
            Self::CacheV2Data(tag) => format!("rhenium:cache:v2:{{{tag}}}:d"),
            Self::CacheV2Lock(tag) => format!("rhenium:cache:v2:{{{tag}}}:l"),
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
            Self::OnlineTokenIndex | Self::UserMinEpoch(_) => TtlPolicy::KeepTtl,
            Self::OnlineTokenSnapshot(_) => {
                TtlPolicy::Fixed(Duration::from_secs(Self::ONLINE_TOKEN_SNAPSHOT_TTL_SECS))
            }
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

            Self::ContestRank(_) => TtlPolicy::Fixed(Duration::from_secs(5)),
            Self::ContestEndNotified(_) => TtlPolicy::Fixed(Duration::from_secs(86_400)),
            Self::JudgePendingQueue => TtlPolicy::KeepTtl,
            Self::SubmissionCooldown(_) => TtlPolicy::Fixed(Duration::from_secs(3)),
            Self::SubmissionMinuteWindow(_) => TtlPolicy::Fixed(Duration::from_secs(60)),
            Self::SubmissionStatus(_) => {
                TtlPolicy::Fixed(Duration::from_secs(Self::JUDGE_INTERMEDIATE_TTL_SECS))
            }
            Self::ImageBytes { .. } => TtlPolicy::Jittered {
                base: Duration::from_secs(3600),
                jitter_ratio: 0.15,
            },

            Self::LockContestRank(_) | Self::LockCronJob(_) => {
                TtlPolicy::Fixed(Duration::from_secs(10))
            }
            Self::CacheInvalidatePubSub | Self::CacheV2Data(_) | Self::CacheV2Lock(_) => {
                TtlPolicy::KeepTtl
            }
        }
    }

    pub fn judge_status_ttl(status: JudgeStatus) -> TtlPolicy {
        if status.is_intermediate() {
            TtlPolicy::Fixed(Duration::from_secs(Self::JUDGE_INTERMEDIATE_TTL_SECS))
        } else {
            TtlPolicy::Jittered {
                base: Duration::from_secs(Self::JUDGE_TERMINAL_TTL_SECS),
                jitter_ratio: 0.15,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Block1CacheFamily, RedisKey, TtlPolicy};
    use rhenium_core::{JudgeStatus, SubmissionId};
    use std::num::NonZeroI64;
    use std::time::Duration;

    #[test]
    fn authorization_data_and_lease_use_the_same_operation_and_phase_tag() {
        let tag = super::authz_decision_tag("contest:clarify_create", 7, Some(9), "e3_4", 2);
        assert_eq!(
            RedisKey::CacheV2Data(&tag).as_key(),
            "rhenium:cache:v2:{authz:contest:clarify_create:7:9:e3_4:p2}:d"
        );
        assert_eq!(
            RedisKey::CacheV2Lock(&tag).as_key(),
            "rhenium:cache:v2:{authz:contest:clarify_create:7:9:e3_4:p2}:l"
        );
        assert_ne!(
            tag,
            super::authz_decision_tag("contest:clarify_list", 7, Some(9), "e3_4", 2)
        );
    }

    #[test]
    fn contest_rank_has_fixed_ttl() {
        let id = rhenium_core::ContestId(NonZeroI64::MIN);
        assert!(matches!(
            RedisKey::ContestRank(id).default_ttl(),
            TtlPolicy::Fixed(ttl) if ttl == Duration::from_secs(5)
        ));
    }

    #[test]
    fn block_one_cache_registry_contains_exactly_the_seven_migrated_families() {
        assert_eq!(
            Block1CacheFamily::ALL.map(Block1CacheFamily::tag_prefix),
            [
                "config_public",
                "notices_global",
                "notice_info",
                "user_profile",
                "user_rank_page",
                "languages_global",
                "contest_rank",
            ]
        );
    }

    #[test]
    fn lock_key_classification_is_explicit() {
        let id = rhenium_core::ContestId(std::num::NonZeroI64::MIN);
        assert!(RedisKey::LockContestRank(id).is_lock_key());
        assert!(RedisKey::LockCronJob("contest_rank_flush").is_lock_key());
        assert!(!RedisKey::LoginToken("token").is_lock_key());
        assert!(!RedisKey::UserProfile(rhenium_core::UserId(
            std::num::NonZeroI64::new(1).unwrap()
        ))
        .is_lock_key());
        assert!(!RedisKey::SubmissionStatus(SubmissionId(std::num::NonZeroI64::MIN)).is_lock_key());
        assert!(!RedisKey::JudgePendingQueue.is_lock_key());
        assert!(!RedisKey::CacheInvalidatePubSub.is_lock_key());
    }

    #[test]
    fn cache_v2_keys_share_a_hash_slot_and_session_epoch_floor_is_stable() {
        let user = rhenium_core::UserId(std::num::NonZeroI64::new(42).unwrap());
        let data = RedisKey::CacheV2Data("profile_u42_e3");
        let lock = RedisKey::CacheV2Lock("profile_u42_e3");
        assert_eq!(data.as_key(), "rhenium:cache:v2:{profile_u42_e3}:d");
        assert_eq!(lock.as_key(), "rhenium:cache:v2:{profile_u42_e3}:l");
        assert!(lock.is_lock_key());
        assert!(!data.is_lock_key());
        assert_eq!(
            RedisKey::UserMinEpoch(user).as_key(),
            "rhenium:auth:user_min_epoch:42"
        );
    }

    #[test]
    fn judge_key_formats_and_ttls_are_stable() {
        let submission_id = SubmissionId(NonZeroI64::new(42).unwrap());
        assert_eq!(
            RedisKey::JudgePendingQueue.as_key(),
            "rhenium:judge:queue:pending"
        );
        assert_eq!(
            RedisKey::SubmissionStatus(submission_id).as_key(),
            "rhenium:judge:status:42"
        );
        assert_eq!(
            RedisKey::judge_status_ttl(JudgeStatus::Compiling).resolve_secs(),
            Some(30)
        );
        assert!(
            matches!(RedisKey::judge_status_ttl(JudgeStatus::Accepted), TtlPolicy::Jittered { base, jitter_ratio } if base == Duration::from_secs(1800) && jitter_ratio == 0.15)
        );
        let ttl = RedisKey::judge_status_ttl(JudgeStatus::Accepted).resolve_secs();
        assert!(ttl.is_some_and(|seconds| (1530..=2070).contains(&seconds)));
    }
}
