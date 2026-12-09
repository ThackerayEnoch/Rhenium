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
        cookie_secure: false,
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
            cookie_secure: false,
        },
        rhenium_infra::config::SessionConfig {
            token_ttl_secs: 7200,
            renew_threshold_secs: 0,
            cookie_secure: false,
        },
        rhenium_infra::config::SessionConfig {
            token_ttl_secs: 1200,
            renew_threshold_secs: 1200,
            cookie_secure: false,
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
    let tie_first = if first.token < second.token {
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
