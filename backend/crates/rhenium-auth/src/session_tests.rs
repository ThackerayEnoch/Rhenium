use super::{login_user_key_prefix, AuthSession, Backend, SessionStore};
use rhenium_core::UserId;

fn session(id: i64, username: &str) -> AuthSession {
    AuthSession {
        login_ip: None,
        login_at: None,
        user_id: UserId::new(id).expect("valid user id"),
        username: username.to_owned(),
        roles: vec!["user".to_owned()],
        perms: vec![],
    }
}

#[tokio::test]
async fn tokens_are_url_safe_distinct_and_single_login_evicts_old_index_entry() {
    let store = SessionStore::in_memory_at(10_000);
    let first = store.issue_session(&session(7, "old")).await.unwrap();
    let second = store.issue_session(&session(7, "new")).await.unwrap();
    assert_eq!(first.token.len(), 43);
    assert!(first
        .token
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')));
    assert_ne!(first.token, second.token);
    assert!(store.get_session(&first.token).await.unwrap().is_none());
    assert_eq!(
        store
            .get_session(&second.token)
            .await
            .unwrap()
            .unwrap()
            .username,
        "new"
    );
    assert_eq!(store.count_online_sessions().await.unwrap(), 1);
}

#[tokio::test]
async fn renewal_obeys_inclusive_threshold_and_expiration() {
    let store = SessionStore::in_memory_at(1_000);
    let issued = store.issue_session(&session(1, "user")).await.unwrap();
    store.set_test_now(issued.expires_at_unix - 1801);
    assert!(store.get_and_renew(&issued.token).await.unwrap().is_some());
    let Backend::InMemory(shared) = &store.backend else {
        unreachable!()
    };
    assert_eq!(
        shared.lock().unwrap().tokens[&issued.token].expires_at_unix,
        issued.expires_at_unix
    );
    store.set_test_now(issued.expires_at_unix - 1800);
    assert!(store.get_and_renew(&issued.token).await.unwrap().is_some());
    assert_eq!(
        shared.lock().unwrap().tokens[&issued.token].expires_at_unix,
        issued.expires_at_unix - 1800 + 3600
    );
    store.set_test_now(issued.expires_at_unix - 1799);
    store.get_and_renew(&issued.token).await.unwrap().unwrap();
    let renewed = shared.lock().unwrap().tokens[&issued.token].expires_at_unix;
    assert!(renewed > issued.expires_at_unix);
    store.set_test_now(renewed + 1);
    assert!(store.get_session(&issued.token).await.unwrap().is_none());
    assert!(store.get_and_renew(&issued.token).await.unwrap().is_none());
}

#[tokio::test]
async fn custom_renewal_threshold_is_inclusive_and_validated() {
    let config = rhenium_infra::config::SessionConfig {
        token_ttl_secs: 7200,
        renew_threshold_secs: 1200,
        cookie_secure: crate::SessionCookieSecure::Never,
    };
    let store = SessionStore::in_memory_with_config(config).unwrap();
    let issued = store.issue_session(&session(2, "custom")).await.unwrap();
    let Backend::InMemory(shared) = &store.backend else {
        unreachable!()
    };
    let now = store.now();
    {
        let mut state = shared.lock().unwrap();
        state.tokens.get_mut(&issued.token).unwrap().expires_at_unix = now + 1201;
    }
    store.get_and_renew(&issued.token).await.unwrap().unwrap();
    assert_eq!(
        shared.lock().unwrap().tokens[&issued.token].expires_at_unix,
        now + 1201
    );
    {
        let mut state = shared.lock().unwrap();
        state.tokens.get_mut(&issued.token).unwrap().expires_at_unix = now + 1200;
    }
    store.get_and_renew(&issued.token).await.unwrap().unwrap();
    let renewed = shared.lock().unwrap().tokens[&issued.token].expires_at_unix;
    assert!(renewed >= store.now() + 7199);
}

#[test]
fn invalid_session_config_is_rejected_before_construction() {
    for config in [
        rhenium_infra::config::SessionConfig {
            token_ttl_secs: 0,
            renew_threshold_secs: 1,
            cookie_secure: crate::SessionCookieSecure::Never,
        },
        rhenium_infra::config::SessionConfig {
            token_ttl_secs: 7200,
            renew_threshold_secs: 0,
            cookie_secure: crate::SessionCookieSecure::Never,
        },
        rhenium_infra::config::SessionConfig {
            token_ttl_secs: 1200,
            renew_threshold_secs: 1200,
            cookie_secure: crate::SessionCookieSecure::Never,
        },
    ] {
        assert!(SessionStore::in_memory_with_config(config).is_err());
    }
}

#[tokio::test]
async fn logout_revoke_and_stale_token_cleanup_are_safe() {
    let store = SessionStore::in_memory();
    let first = store.issue_session(&session(1, "one")).await.unwrap();
    let current = store.issue_session(&session(1, "two")).await.unwrap();
    store.logout(&first.token).await.unwrap();
    assert_eq!(
        store
            .get_session(&current.token)
            .await
            .unwrap()
            .unwrap()
            .username,
        "two"
    );
    store.logout(&current.token).await.unwrap();
    assert!(store.get_session(&current.token).await.unwrap().is_none());
    assert_eq!(store.count_online_sessions().await.unwrap(), 0);

    let active = store.issue_session(&session(1, "active")).await.unwrap();
    assert!(store
        .revoke_user_sessions(UserId::new(1).unwrap())
        .await
        .unwrap());
    assert!(!store
        .revoke_user_sessions(UserId::new(1).unwrap())
        .await
        .unwrap());
    assert!(store.get_session(&active.token).await.unwrap().is_none());
    assert_eq!(store.count_online_sessions().await.unwrap(), 0);
    store.logout(&active.token).await.unwrap();
    assert!(store.get_session(&active.token).await.unwrap().is_none());
    assert_eq!(store.count_online_sessions().await.unwrap(), 0);
    assert!(store.get_session("").await.unwrap().is_none());
    assert!(store.get_and_renew("").await.unwrap().is_none());
    store.logout("").await.unwrap();
}

#[tokio::test]
async fn keep_ttl_update_changes_payload_and_rejects_missing_or_expired() {
    let store = SessionStore::in_memory_at(20_000);
    let issued = store.issue_session(&session(1, "before")).await.unwrap();
    assert!(store
        .update_session_keep_ttl(&issued.token, &session(1, "after"))
        .await
        .unwrap());
    assert_eq!(
        store
            .get_session(&issued.token)
            .await
            .unwrap()
            .unwrap()
            .username,
        "after"
    );
    let Backend::InMemory(shared) = &store.backend else {
        unreachable!()
    };
    assert_eq!(
        shared.lock().unwrap().tokens[&issued.token].expires_at_unix,
        issued.expires_at_unix
    );
    assert!(!store
        .update_session_keep_ttl("missing", &session(1, "x"))
        .await
        .unwrap());
    store.set_test_now(issued.expires_at_unix + 1);
    assert!(!store
        .update_session_keep_ttl(&issued.token, &session(1, "expired"))
        .await
        .unwrap());
    assert_eq!(store.count_online_sessions().await.unwrap(), 0);
}

#[test]
fn redis_key_namespaces_remain_stable() {
    use rhenium_infra::cache::RedisKey;
    let user = UserId::new(42).unwrap();
    assert_eq!(login_user_key_prefix().unwrap(), "rhenium:auth:user:");
    assert_eq!(RedisKey::LoginToken("").as_key(), "rhenium:auth:token:");
    assert_eq!(
        RedisKey::LoginToken("abc").as_key(),
        "rhenium:auth:token:abc"
    );
    assert_eq!(RedisKey::LoginUser(user).as_key(), "rhenium:auth:user:42");
    assert_eq!(
        RedisKey::OnlineTokenIndex.as_key(),
        "rhenium:auth:online_tokens"
    );
}

#[test]
fn legacy_sessions_default_login_metadata() {
    let decoded: AuthSession =
        serde_json::from_str(r#"{"user_id":1,"username":"legacy","roles":[],"perms":[]}"#).unwrap();
    assert_eq!(decoded.login_ip, None);
    assert_eq!(decoded.login_at, None);
}

#[tokio::test]
async fn online_listing_orders_paginates_and_cleans_expired_sessions() {
    use rhenium_core::PageQuery;
    let store = SessionStore::in_memory_at(1000);
    let mut one = session(1, "one");
    one.login_ip = Some("127.0.0.1".to_owned());
    one.login_at = Some(1000);
    let first = store.issue_session(&one).await.unwrap();
    let second = store.issue_session(&session(2, "two")).await.unwrap();
    store.set_test_now(1010);
    let third = store.issue_session(&session(3, "three")).await.unwrap();
    let page = store
        .list_online_sessions(
            PageQuery {
                page: 1,
                page_size: 2,
            }
            .validate()
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.items[0].session.username, "three");
    assert_eq!(page.items[0].ttl_secs, 3600);
    let tie_first = if first.token > second.token {
        "one"
    } else {
        "two"
    };
    assert_eq!(page.items[1].session.username, tie_first);
    let page = store
        .list_online_sessions(
            PageQuery {
                page: 2,
                page_size: 2,
            }
            .validate()
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].ttl_secs, 3590);
    let all = store
        .list_online_sessions(PageQuery::default().validate().unwrap())
        .await
        .unwrap();
    let metadata = all
        .items
        .iter()
        .find(|item| item.session.username == "one")
        .unwrap();
    assert_eq!(metadata.session.login_ip, one.login_ip);
    assert_eq!(metadata.session.login_at, one.login_at);
    assert_eq!(metadata.expires_at_unix, first.expires_at_unix);
    store.set_test_now(first.expires_at_unix);
    let remaining = store
        .list_online_sessions(PageQuery::default().validate().unwrap())
        .await
        .unwrap();
    assert_eq!(remaining.total, 1);
    assert_eq!(remaining.items[0].session.username, "three");
    assert_eq!(remaining.items[0].ttl_secs, 10);
    assert_eq!(store.count_online_sessions().await.unwrap(), 1);
    store.set_test_now(third.expires_at_unix);
    assert!(store
        .list_online_sessions(PageQuery::default().validate().unwrap())
        .await
        .unwrap()
        .items
        .is_empty());
}

#[tokio::test]
#[ignore = "requires dedicated Redis via RHENIUM_SNAPSHOT_HOOK_REDIS_URL"]
async fn redis_snapshot_handles_concurrent_changes_expiration_and_cancellation(
) -> Result<(), Box<dyn std::error::Error>> {
    use super::session_online::{
        is_privileged_online_session, redis_online_sessions, AfterFirstChunkFuture,
    };
    use redis::{aio::ConnectionManager, AsyncCommands};
    use rhenium_core::AppError;
    use rhenium_infra::cache::{CacheClient, RedisKey};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    async fn snapshots(conn: &mut ConnectionManager) -> redis::RedisResult<Vec<String>> {
        let mut cursor = 0;
        let mut snapshots = Vec::new();
        loop {
            let (next, keys): (u64, Vec<String>) = redis::cmd("SCAN")
                .arg(cursor)
                .arg("MATCH")
                .arg(RedisKey::OnlineTokenSnapshot("*").as_key())
                .query_async(conn)
                .await?;
            snapshots.extend(keys);
            cursor = next;
            if cursor == 0 {
                return Ok(snapshots);
            }
        }
    }

    let client = redis::Client::open(std::env::var("RHENIUM_SNAPSHOT_HOOK_REDIS_URL")?)?;
    let cache = CacheClient::new(ConnectionManager::new(client).await?);
    let store = SessionStore::new(cache.clone());
    let mut conn = cache.redis_conn();
    let index = RedisKey::OnlineTokenIndex.as_key();
    let now = store.now();
    let mut tokens = Vec::new();
    for id in 1..=259 {
        let mut actor = session(id, "snapshot-fixture");
        if id == 1 || id == 259 {
            actor.roles.push("teacher".to_owned());
        }
        let issued = store.issue_session(&actor).await?;
        let _: () = conn.zadd(&index, &issued.token, now + id).await?;
        tokens.push(issued.token);
    }
    let _: () = conn
        .expire(RedisKey::LoginToken(&tokens[1]).as_key(), 60)
        .await?;
    let _: () = conn.del(RedisKey::LoginToken(&tokens[2]).as_key()).await?;
    let _: () = conn
        .set_ex(
            RedisKey::LoginToken(&tokens[249]).as_key(),
            "invalid-json",
            600,
        )
        .await?;

    let change_store = store.clone();
    let extra_token = tokens[257].clone();
    let mutating = move |_| {
        let store = change_store.clone();
        let unread_logout = tokens[0].clone();
        let unread_renew = tokens[1].clone();
        let read_logout = tokens[258].clone();
        Box::pin(async move {
            store.logout(&read_logout).await?;
            store.logout(&unread_logout).await?;
            if store.get_and_renew(&unread_renew).await?.is_none() {
                return Err(AppError::internal("fixture renewal failed"));
            }
            Ok(())
        }) as AfterFirstChunkFuture
    };
    let valid = redis_online_sessions(&cache, now, Some(&mutating)).await?;
    let ids: Vec<_> = valid
        .iter()
        .map(|entry| entry.session.user_id.get())
        .collect();
    let expected: Vec<_> = (2..=259)
        .rev()
        .filter(|id| *id != 3 && *id != 250)
        .collect();
    assert_eq!(ids, expected);
    assert_eq!(valid[0].session.roles, ["user", "teacher"]);
    assert_eq!(valid[255].ttl_secs, 2);
    assert!(snapshots(&mut conn).await?.is_empty());

    // Replace fixture sessions so the second chunk has one privileged member.
    store.logout(&extra_token).await?;
    for id in 1..=257 {
        let mut actor = session(id, "retry-fixture");
        if id == 1 {
            actor.roles.push("admin".to_owned());
        }
        let issued = store.issue_session(&actor).await?;
        let _: () = conn.zadd(&index, &issued.token, now + id).await?;
    }
    let attempts = AtomicUsize::new(0);
    let delete_once = |key: String| {
        let first = attempts.fetch_add(1, Ordering::SeqCst) == 0;
        let mut conn = cache.redis_conn();
        Box::pin(async move {
            if first {
                let _: usize = conn.del(key).await.map_err(AppError::internal)?;
            }
            Ok(())
        }) as AfterFirstChunkFuture
    };
    let valid = redis_online_sessions(&cache, now, Some(&delete_once)).await?;
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert_eq!(valid.len(), 257);
    assert_eq!(valid[256].session.roles, ["user", "admin"]);
    assert_eq!(
        valid
            .iter()
            .filter(|e| is_privileged_online_session(&e.session.roles))
            .count(),
        1
    );
    assert!(snapshots(&mut conn).await?.is_empty());

    let attempts = AtomicUsize::new(0);
    let delete_always = |key: String| {
        attempts.fetch_add(1, Ordering::SeqCst);
        let mut conn = cache.redis_conn();
        Box::pin(async move {
            let _: usize = conn.del(key).await.map_err(AppError::internal)?;
            Ok(())
        }) as AfterFirstChunkFuture
    };
    assert!(redis_online_sessions(&cache, now, Some(&delete_always))
        .await
        .is_err());
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert!(snapshots(&mut conn).await?.is_empty());

    let corrupt_snapshot = |key: String| {
        let mut conn = cache.redis_conn();
        Box::pin(async move {
            redis::cmd("SET")
                .arg(key)
                .arg("fixture wrong type")
                .arg("KEEPTTL")
                .query_async(&mut conn)
                .await
                .map_err(AppError::internal)
        }) as AfterFirstChunkFuture
    };
    assert!(redis_online_sessions(&cache, now, Some(&corrupt_snapshot))
        .await
        .is_err());
    assert!(snapshots(&mut conn).await?.is_empty());

    let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
    let cancel_cache = cache.clone();
    let cancelled = tokio::spawn(async move {
        let hold = move |key| {
            let _result = started_tx.send(key);
            Box::pin(std::future::pending()) as AfterFirstChunkFuture
        };
        redis_online_sessions(&cancel_cache, now, Some(&hold)).await
    });
    let key: String = tokio::time::timeout(Duration::from_secs(5), started_rx.recv())
        .await?
        .ok_or_else(|| std::io::Error::other("snapshot did not start"))?;
    let ttl: i64 = conn.ttl(&key).await?;
    assert!((1..=10).contains(&ttl));
    cancelled.abort();
    assert!(cancelled.await.is_err_and(|error| error.is_cancelled()));
    assert_eq!(snapshots(&mut conn).await?, [key]);
    tokio::time::sleep(Duration::from_secs((ttl + 1) as u64)).await;
    assert!(snapshots(&mut conn).await?.is_empty());
    Ok(())
}
