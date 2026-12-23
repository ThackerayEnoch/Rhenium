use redis::{aio::ConnectionManager, AsyncCommands};
use rhenium_auth::{AuthSession, SessionConfig, SessionStore};
use rhenium_core::{PageQuery, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use std::collections::HashSet;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const ROLE_SETS: [&[&str]; 7] = [
    &["user"],
    &["USER"],
    &[],
    &["admin", "user"],
    &["sysadmin"],
    &["teacher"],
    &["collaborator"],
];

fn session(id: usize) -> TestResult<AuthSession> {
    Ok(AuthSession {
        user_id: UserId::new(id as i64).ok_or("invalid fixture id")?,
        username: format!("snapshot_user_{id}"),
        roles: ROLE_SETS[id % ROLE_SETS.len()]
            .iter()
            .map(|role| (*role).to_owned())
            .collect(),
        perms: Vec::new(),
        login_ip: Some("192.0.2.11".to_owned()),
        login_at: Some(1_700_000_000),
    })
}

fn config() -> SessionConfig {
    SessionConfig {
        token_ttl_secs: 4800,
        ..SessionConfig::default()
    }
}

async fn verify_pages(store: &SessionStore, expected: &HashSet<i64>, admins: u64) -> TestResult {
    let mut seen = HashSet::new();
    for (page, expected_size) in [100, 100, expected.len() - 200, 0].into_iter().enumerate() {
        let result = store
            .list_online_sessions(
                PageQuery {
                    page: page as u32 + 1,
                    page_size: 100,
                }
                .validate()?,
            )
            .await?;
        assert_eq!(result.total, expected.len() as u64);
        assert_eq!(result.online_admin_count, admins);
        assert_eq!(result.token_ttl_secs, 4800);
        assert_eq!(result.items.len(), expected_size);
        for entry in result.items {
            assert_eq!(entry.session.login_ip.as_deref(), Some("192.0.2.11"));
            assert_eq!(entry.session.login_at, Some(1_700_000_000));
            assert!((1..=4800).contains(&entry.ttl_secs));
            assert!(seen.insert(entry.session.user_id.get()));
        }
    }
    assert_eq!(&seen, expected);
    Ok(())
}

fn expected_members() -> (HashSet<i64>, u64) {
    let ids: HashSet<_> = (1..=261)
        .filter(|id| ![2, 4, 259, 261].contains(id))
        .collect();
    let admins = ids.iter().filter(|id| *id % 7 >= 3).count() as u64;
    (ids, admins)
}

#[tokio::test]
async fn in_memory_online_pages_match_redis_filter_and_count_contract() -> TestResult {
    let store = SessionStore::in_memory_with_config(config())?;
    for id in 1..=261 {
        let issued = store.issue_session(&session(id)?).await?;
        if [2, 4, 259, 261].contains(&id) {
            store.logout(&issued.token).await?;
        }
    }
    let (ids, admins) = expected_members();
    verify_pages(&store, &ids, admins).await
}

#[tokio::test]
#[ignore = "requires dedicated Redis via RHENIUM_SNAPSHOT_TEST_REDIS_URL"]
async fn redis_online_pages_filter_missing_and_corrupt_tokens_across_chunks() -> TestResult {
    let client = redis::Client::open(std::env::var("RHENIUM_SNAPSHOT_TEST_REDIS_URL")?)?;
    let cache = CacheClient::new(ConnectionManager::new(client).await?);
    let store = SessionStore::with_config(cache.clone(), config())?;
    let mut conn = cache.redis_conn();
    let index = RedisKey::OnlineTokenIndex.as_key();
    let _: () = conn.zadd(&index, "expired-fixture", 1).await?;
    let empty = store
        .list_online_sessions(PageQuery::default().validate()?)
        .await?;
    assert_eq!(
        (empty.total, empty.online_admin_count, empty.token_ttl_secs),
        (0, 0, 4800)
    );
    assert!(empty.items.is_empty());
    let count: usize = conn.zcard(&index).await?;
    assert_eq!(count, 0);
    for id in 1..=261 {
        let issued = store.issue_session(&session(id)?).await?;
        let key = RedisKey::LoginToken(&issued.token).as_key();
        let score = issued.expires_at_unix - id as i64;
        let _: () = conn.zadd(&index, &issued.token, score).await?;
        match id {
            2 | 259 => {
                let _: () = conn.del(key).await?;
            }
            4 => {
                let _: () = conn.set_ex(key, "malformed-json", 600).await?;
            }
            261 => {
                let _: () = conn.set_ex(key, &[0xff_u8][..], 600).await?;
            }
            _ => (),
        }
    }
    let (ids, admins) = expected_members();
    verify_pages(&store, &ids, admins).await?;
    let mut cursor = 0;
    loop {
        let (next, keys): (u64, Vec<String>) = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg(RedisKey::OnlineTokenSnapshot("*").as_key())
            .query_async(&mut conn)
            .await?;
        assert!(keys.is_empty());
        cursor = next;
        if cursor == 0 {
            return Ok(());
        }
    }
}
