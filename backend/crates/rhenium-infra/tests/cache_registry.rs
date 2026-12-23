use rhenium_core::{ContestId, SubmissionId, UserId};
use rhenium_infra::cache::{RedisKey, SharedCacheFamily};
use std::{fs, path::Path};

#[test]
fn shared_families_match_the_approved_registry() {
    assert_eq!(
        SharedCacheFamily::ALL.map(SharedCacheFamily::tag_prefix),
        [
            "config_public",
            "notices_global",
            "notice_info",
            "user_profile",
            "user_rank_page",
            "languages_global",
            "contest_rank",
            "authz",
            "tags_en",
            "prob_st_v2",
            "prob_stat",
            "prob_judge",
            "prob_tc",
            "c_info",
            "c_ann",
            "c_plist",
            "c_pdet_v2",
            "c_pstat",
            "mon_ov",
        ]
    );
}

#[test]
fn runtime_keys_stay_outside_the_shared_registry() {
    let id = std::num::NonZeroI64::MIN;
    let user = UserId(id);
    let keys = [
        RedisKey::LoginToken("token"),
        RedisKey::LoginUser(user),
        RedisKey::UserMinEpoch(user),
        RedisKey::OnlineTokenIndex,
        RedisKey::LoginFailCount("user"),
        RedisKey::IpLoginSpeed("127.0.0.1"),
        RedisKey::SubmissionCooldown(user),
        RedisKey::SubmissionMinuteWindow(user),
        RedisKey::JudgePendingQueue,
        RedisKey::SubmissionStatus(SubmissionId(id)),
        RedisKey::ContestEndNotified(ContestId(id)),
        RedisKey::ImageBytes {
            parent_dir: "images",
            file_name: "cover.png",
        },
        RedisKey::LockContestRank(ContestId(id)),
        RedisKey::LockCronJob("cron"),
        RedisKey::CacheV2Lock("tags_en:e1"),
        RedisKey::CacheInvalidatePubSub,
    ];
    for key in keys {
        let raw = key.as_key();
        for family in SharedCacheFamily::ALL {
            let prefix = format!("rhenium:cache:v2:{{{}", family.tag_prefix());
            assert!(!(raw.starts_with(&prefix) && raw.ends_with("}:d")), "{raw}");
        }
    }
}

#[test]
fn business_sources_do_not_use_unlocked_json_cache_io() -> std::io::Result<()> {
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for root in [
        "crates/rhenium-user/src",
        "crates/rhenium-problem/src",
        "crates/rhenium-contest/src",
        "crates/rhenium-submission/src",
        "crates/rhenium-monitor/src",
        "crates/rhenium-auth/src",
        "apps/rhenium-api/src",
    ] {
        assert_locked_cache_sources(&backend.join(root))?;
    }
    Ok(())
}

fn assert_locked_cache_sources(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            assert_locked_cache_sources(&path)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = fs::read_to_string(&path)?;
            for method in ["get_json", "set_json"] {
                assert!(!source.contains(method), "{} uses {method}", path.display());
            }
        }
    }
    Ok(())
}
