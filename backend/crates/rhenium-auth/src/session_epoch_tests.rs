use super::*;

fn session() -> AuthSession {
    AuthSession {
        login_ip: None,
        login_at: None,
        user_id: UserId::new(7).unwrap(),
        username: "alice".to_owned(),
        roles: vec!["user".to_owned()],
        perms: vec![],
    }
}

#[test]
fn stored_session_flattens_public_fields_and_reads_legacy_payloads() {
    let legacy = serde_json::to_value(session()).unwrap();
    let decoded: StoredSession = serde_json::from_value(legacy).unwrap();
    assert_eq!(decoded.session.username, "alice");
    assert_eq!(decoded.session_epoch, None);

    let versioned = serde_json::to_value(StoredSession::versioned(session(), 4)).unwrap();
    assert_eq!(versioned["session_epoch"], 4);
    assert_eq!(versioned["user_id"], 7);
    assert!(versioned.get("session").is_none());
}

#[tokio::test]
async fn older_epoch_cannot_replace_the_current_login() {
    let store = crate::SessionStore::in_memory();
    let current = store.issue_with_epoch(&session(), 2).await.unwrap();
    assert!(store.issue_with_epoch(&session(), 1).await.is_err());
    assert_eq!(
        store
            .get_session(&current.token)
            .await
            .unwrap()
            .unwrap()
            .username,
        "alice"
    );
}

#[tokio::test]
async fn revoked_epoch_floor_rejects_late_login_without_a_newer_session() {
    let store = crate::SessionStore::in_memory();
    let user_id = session().user_id;
    store
        .revoke_user_sessions_at_epoch(user_id, 1)
        .await
        .unwrap();
    assert!(store.issue_with_epoch(&session(), 0).await.is_err());
    let page = rhenium_core::PageQuery {
        page: 1,
        page_size: 20,
    }
    .validate()
    .unwrap();
    assert_eq!(store.list_online_sessions(page).await.unwrap().total, 0);
}

#[tokio::test]
#[ignore = "requires a dedicated Redis database via RHENIUM_SESSION_EPOCH_TEST_REDIS_URL"]
async fn redis_login_script_preserves_new_epochs_and_rejects_late_old_issuance() {
    use redis::AsyncCommands;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    tokio::time::timeout(Duration::from_secs(15), async {
        let redis_url = std::env::var("RHENIUM_SESSION_EPOCH_TEST_REDIS_URL").unwrap();
        let redis_client = redis::Client::open(redis_url).unwrap();
        let manager = redis::aio::ConnectionManager::new(redis_client)
            .await
            .unwrap();
        let cache = rhenium_infra::cache::CacheClient::new(manager);
        let store = crate::SessionStore::new(cache.clone());
        let base_id = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis()
            % 1_000_000_000) as i64
            + 1_000_000;
        let newer_user = UserId::new(base_id).unwrap();
        let no_new_login_user = UserId::new(base_id + 1).unwrap();
        let same_epoch_user = UserId::new(base_id + 2).unwrap();
        let interleaved_user = UserId::new(base_id + 3).unwrap();

        let newer = store
            .issue_with_epoch(&session_for(newer_user), 1)
            .await
            .unwrap();
        assert!(store
            .issue_with_epoch(&session_for(newer_user), 0)
            .await
            .is_err());
        assert_eq!(
            store
                .get_session(&newer.token)
                .await
                .unwrap()
                .unwrap()
                .username,
            "alice"
        );
        store.logout(&newer.token).await.unwrap();

        store
            .revoke_user_sessions_at_epoch(no_new_login_user, 1)
            .await
            .unwrap();
        assert!(store
            .issue_with_epoch(&session_for(no_new_login_user), 0)
            .await
            .is_err());

        let issue_barrier = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        let late_store = store.clone();
        let late_barrier = std::sync::Arc::clone(&issue_barrier);
        let late_login = tokio::spawn(async move {
            late_barrier.wait().await;
            late_store
                .issue_with_epoch(&session_for(interleaved_user), 0)
                .await
        });
        store
            .revoke_user_sessions_at_epoch(interleaved_user, 1)
            .await
            .unwrap();
        let current = store
            .issue_with_epoch(&session_for(interleaved_user), 1)
            .await
            .unwrap();
        issue_barrier.wait().await;
        assert!(late_login.await.unwrap().is_err());
        assert_eq!(
            store
                .get_session(&current.token)
                .await
                .unwrap()
                .unwrap()
                .user_id,
            interleaved_user
        );
        let mut connection = cache.redis_conn();
        let current_user_token: Option<String> = connection
            .get(rhenium_infra::cache::RedisKey::LoginUser(interleaved_user).as_key())
            .await
            .unwrap();
        assert_eq!(current_user_token.as_deref(), Some(current.token.as_str()));
        let online_score: Option<f64> = connection
            .zscore(
                rhenium_infra::cache::RedisKey::OnlineTokenIndex.as_key(),
                &current.token,
            )
            .await
            .unwrap();
        assert!(online_score.is_some());
        store.logout(&current.token).await.unwrap();

        let old_same_epoch = store
            .issue_with_epoch(&session_for(same_epoch_user), 1)
            .await
            .unwrap();
        let current_same_epoch = store
            .issue_with_epoch(&session_for(same_epoch_user), 1)
            .await
            .unwrap();
        assert!(store
            .get_session(&old_same_epoch.token)
            .await
            .unwrap()
            .is_none());
        assert!(store
            .get_session(&current_same_epoch.token)
            .await
            .unwrap()
            .is_some());

        store.logout(&current_same_epoch.token).await.unwrap();
        let mut connection = cache.redis_conn();
        let _: usize = connection
            .del(&[
                rhenium_infra::cache::RedisKey::UserMinEpoch(newer_user).as_key(),
                rhenium_infra::cache::RedisKey::UserMinEpoch(no_new_login_user).as_key(),
                rhenium_infra::cache::RedisKey::UserMinEpoch(interleaved_user).as_key(),
                rhenium_infra::cache::RedisKey::UserMinEpoch(same_epoch_user).as_key(),
            ])
            .await
            .unwrap();
    })
    .await
    .unwrap();
}

fn session_for(user_id: UserId) -> AuthSession {
    AuthSession {
        user_id,
        ..session()
    }
}
