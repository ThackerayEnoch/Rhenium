use super::*;

#[tokio::test]
async fn contest_route_factories_enforce_five_tier_auth_and_openapi_contract() {
    let state = user_route_state().await;
    let ordinary = state
        .sessions
        .issue_session(&test_session(
            51,
            "contest-viewer",
            &["teacher"],
            &[perm::CONTEST_VIEW],
        ))
        .await
        .unwrap();
    let collaborator = state
        .sessions
        .issue_session(&test_session(
            52,
            "contest-collaborator",
            &["teacher"],
            &[perm::CONTEST_VIEW_ALL, perm::CONTEST_UPDATE],
        ))
        .await
        .unwrap();
    let sysadmin = state
        .sessions
        .issue_session(&test_session(53, "sysadmin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: Some(Router::new().nest(
            "/api",
            rhenium_contest::contest_optional_routes::<UserRouteState>(),
        )),
        authenticated: Router::new()
            .nest(
                "/api",
                rhenium_contest::contest_authenticated_routes::<UserRouteState>(),
            )
            .nest(
                "/api/admin",
                rhenium_contest::admin_routes::<UserRouteState>(),
            ),
        authenticated_uploads: Some(Router::new().nest(
            "/api",
            rhenium_contest::upload_authenticated_routes::<UserRouteState>(),
        )),
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_five_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        8192,
        8192,
    );

    for (method, path) in [
        ("POST", "/api/contests/1/join"),
        ("GET", "/api/contests/1/clarifications"),
        ("POST", "/api/contests/1/clarifications"),
        ("POST", "/api/contests/1/clarifications/images"),
        ("GET", "/api/admin/contests"),
        ("POST", "/api/admin/contests"),
        ("POST", "/api/admin/contests/users/resolve"),
        ("POST", "/api/admin/contests/1/participants/batch-remove"),
        ("GET", "/api/admin/contests/1/submissions/export?scope=ac"),
        ("POST", "/api/admin/uploads/contest"),
    ] {
        let response = response_for(&app, method, path, None, None).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for (method, path) in [
        ("POST", "/api/admin/contests"),
        ("PUT", "/api/admin/contests/1"),
        ("POST", "/api/admin/contests/1/participants"),
        ("POST", "/api/admin/contests/1/participants/batch-remove"),
        ("DELETE", "/api/admin/contests/1/participants/2"),
        ("PUT", "/api/admin/contests/1/collaborators"),
        ("POST", "/api/admin/contests/1/announcements"),
        ("PUT", "/api/admin/contests/1/announcements/2"),
        ("DELETE", "/api/admin/contests/1/announcements/2"),
        ("PUT", "/api/admin/contests/1/clarifications/2/status"),
        ("POST", "/api/admin/uploads/contest"),
    ] {
        let response = response_for(&app, method, path, Some(&ordinary.token), None).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for (method, path) in [
        ("POST", "/api/admin/contests/users/resolve"),
        ("GET", "/api/admin/contests"),
        ("GET", "/api/admin/contests/1"),
        ("GET", "/api/admin/contests/1/participants"),
        ("GET", "/api/admin/contests/1/statistics"),
        ("GET", "/api/admin/contests/1/submissions/export?scope=ac"),
        ("GET", "/api/admin/contests/1/submissions/export?scope=bad"),
    ] {
        let response = response_for(&app, method, path, Some(&ordinary.token), None).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    let cannot_create = response_for(
        &app,
        "POST",
        "/api/admin/contests",
        Some(&collaborator.token),
        None,
    )
    .await;
    assert_eq!(cannot_create.status(), StatusCode::FORBIDDEN);
    assert_eq!(json_body(cannot_create).await["code"], "PERM_FORBIDDEN");
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);

    let no_delete = response_for(
        &app,
        "DELETE",
        "/api/admin/contests/1",
        Some(&sysadmin.token),
        None,
    )
    .await;
    assert_eq!(no_delete.status(), StatusCode::METHOD_NOT_ALLOWED);

    let document: Value = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let paths = document["paths"].as_object().unwrap();
    let protected_security = json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    let optional = [
        ("get", "/api/contests"),
        ("get", "/api/contests/{id}"),
        ("get", "/api/contests/{id}/problems"),
        ("get", "/api/contests/{id}/problems/{seq}"),
        ("get", "/api/contests/{id}/announcements"),
        ("get", "/api/contests/{id}/rank"),
    ];
    for (method, path) in optional {
        assert_eq!(
            paths[path][method]["security"], protected_security,
            "{method} {path}"
        );
    }
    let protected = [
        ("post", "/api/contests/{id}/join"),
        ("get", "/api/contests/{id}/clarifications"),
        ("post", "/api/contests/{id}/clarifications"),
        ("post", "/api/contests/{id}/clarifications/images"),
        ("get", "/api/contests/{id}/clarifications/{thread_id}"),
        (
            "post",
            "/api/contests/{id}/clarifications/{thread_id}/messages",
        ),
        ("get", "/api/admin/contests"),
        ("get", "/api/admin/contests/{id}"),
        ("post", "/api/admin/contests"),
        ("put", "/api/admin/contests/{id}"),
        ("post", "/api/admin/contests/users/resolve"),
        ("get", "/api/admin/contests/{id}/participants"),
        ("post", "/api/admin/contests/{id}/participants"),
        ("post", "/api/admin/contests/{id}/participants/batch-remove"),
        ("delete", "/api/admin/contests/{id}/participants/{user_id}"),
        ("put", "/api/admin/contests/{id}/collaborators"),
        ("post", "/api/admin/contests/{id}/announcements"),
        (
            "put",
            "/api/admin/contests/{id}/announcements/{announcement_id}",
        ),
        (
            "delete",
            "/api/admin/contests/{id}/announcements/{announcement_id}",
        ),
        (
            "put",
            "/api/admin/contests/{id}/clarifications/{thread_id}/status",
        ),
        ("get", "/api/admin/contests/{id}/statistics"),
        ("get", "/api/admin/contests/{id}/submissions/export"),
        ("post", "/api/admin/uploads/contest"),
    ];
    for (method, path) in protected {
        assert_eq!(
            paths[path][method]["security"], protected_security,
            "{method} {path}"
        );
    }
    assert_eq!(optional.len(), 6);
    assert_eq!(protected.len(), 23);
    assert!(!paths.contains_key("/api/contest/ping"));
    assert!(!document["components"]["schemas"]
        .as_object()
        .unwrap()
        .contains_key("ContestSummaryDto"));
    assert!(!paths
        .get("/api/admin/contests/{id}")
        .unwrap()
        .as_object()
        .unwrap()
        .contains_key("delete"));
    let operation_count = paths
        .values()
        .map(|path| {
            path.as_object()
                .unwrap()
                .values()
                .filter(|operation| {
                    operation
                        .as_object()
                        .is_some_and(|fields| fields.contains_key("operationId"))
                })
                .count()
        })
        .sum::<usize>();
    assert_eq!(paths.len(), 104);
    assert_eq!(operation_count, 125);
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
#[ignore = "requires PostgreSQL and Redis via RHENIUM_PART_B_PG_URL and RHENIUM_PART_B_REDIS_URL"]
async fn live_keepalive_returns_nonces_renews_cookie_and_rejects_restricted_or_expired_sessions(
) -> Result<(), Box<dyn std::error::Error>> {
    use redis::{aio::ConnectionManager, AsyncCommands};
    use rhenium_auth::{require_auth_middleware, SessionConfig};
    use rhenium_infra::cache::{CacheClient, RedisKey};

    let pool = sqlx::PgPool::connect(&std::env::var("RHENIUM_PART_B_PG_URL")?).await?;
    let cache = CacheClient::new(
        ConnectionManager::new(redis::Client::open(std::env::var(
            "RHENIUM_PART_B_REDIS_URL",
        )?)?)
        .await?,
    );
    let config = SessionConfig {
        token_ttl_secs: 1200,
        renew_threshold_secs: 300,
        cookie_secure: rhenium_auth::SessionCookieSecure::Always,
    };
    let store = SessionStore::with_config(cache.clone(), config)?.with_epoch_pool(pool.clone());
    let app = Router::new()
        .route("/api/auth/keepalive", get(rhenium_user::auth::keepalive))
        .route_layer(axum::middleware::from_fn_with_state(
            store.clone(),
            require_auth_middleware,
        ));
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, nickname, password_hash)
        VALUES ('b1_keepalive', 'Keepalive', 'fixture') RETURNING id",
    )
    .fetch_one(&pool)
    .await?;
    let actor = test_session(id, "b1_keepalive", &[], &[]);
    let issued = store.issue_with_epoch(&actor, 0).await?;
    let request = || {
        Request::get("/api/auth/keepalive")
            .header(header::COOKIE, format!("Authorization={}", issued.token))
            .body(Body::empty())
    };
    let mut conn = cache.redis_conn();
    let token = RedisKey::LoginToken(&issued.token).as_key();
    let user = RedisKey::LoginUser(actor.user_id).as_key();
    let index = RedisKey::OnlineTokenIndex.as_key();

    let mut nonces = Vec::new();
    for renew in [false, false, true] {
        if renew {
            let _: bool = conn.expire(&token, 300).await?;
            let _: bool = conn.expire(&user, 300).await?;
        }
        let response = app.clone().oneshot(request()?).await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(response.headers().contains_key(header::SET_COOKIE), renew);
        if renew {
            assert!(response.headers()[header::SET_COOKIE]
                .to_str()?
                .contains("Max-Age=1200; Secure"));
            assert!(conn.ttl::<_, i64>(&token).await? > 1100);
            assert!(conn.ttl::<_, i64>(&user).await? > 1100);
        }
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
        let nonce = data["data"]
            .as_str()
            .ok_or("keepalive data should be a string")?;
        assert_eq!(nonce.len(), 32);
        assert!(nonce
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));
        assert!(!nonces.iter().any(|previous| previous == nonce));
        nonces.push(nonce.to_owned());
    }

    sqlx::query("UPDATE user_account SET must_change_initial_password=TRUE WHERE id=$1")
        .bind(id)
        .execute(&pool)
        .await?;
    let _: bool = conn.expire(&token, 300).await?;
    let _: bool = conn.expire(&user, 300).await?;
    let _: () = conn
        .zadd(&index, &issued.token, issued.expires_at_unix - 900)
        .await?;
    let score_before: f64 = conn.zscore(&index, &issued.token).await?;
    let response = app.clone().oneshot(request()?).await?;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
    assert_eq!(data["code"], "AUTH_FIRST_PASSWORD_REQUIRED");
    assert!((1..=300).contains(&conn.ttl::<_, i64>(&token).await?));
    assert!((1..=300).contains(&conn.ttl::<_, i64>(&user).await?));
    assert_eq!(
        conn.zscore::<_, _, f64>(&index, &issued.token).await?,
        score_before
    );

    let _: bool = conn.pexpire_at(&token, 1).await?;
    let response = app.oneshot(request()?).await?;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
    assert_eq!(data["code"], "AUTH_TOKEN_EXPIRED");
    Ok(())
}

#[tokio::test]
#[ignore = "requires PostgreSQL and Redis via RHENIUM_PART_B_PG_URL and RHENIUM_PART_B_REDIS_URL"]
async fn live_legacy_binding_issues_an_authorized_redis_session(
) -> Result<(), Box<dyn std::error::Error>> {
    use axum::{extract::State, Extension};
    use rhenium_auth::{require_auth_middleware, LoginGuard, SessionConfig};
    use rhenium_core::RequestContext;
    use rhenium_infra::cache::CacheClient;
    use rhenium_user::legacy_hustoj::{login_legacy, LegacyHustoj};

    let pool = sqlx::PgPool::connect(&std::env::var("RHENIUM_PART_B_PG_URL")?).await?;
    let manager = redis::aio::ConnectionManager::new(redis::Client::open(std::env::var(
        "RHENIUM_PART_B_REDIS_URL",
    )?)?)
    .await?;
    let cache = CacheClient::new(manager);
    let store = SessionStore::with_config(cache.clone(), SessionConfig::default())?
        .with_epoch_pool(pool.clone());
    let id: UserId = sqlx::query_scalar(
        "INSERT INTO user_account (username,nickname,password_hash)
        VALUES ('b1_mapped_legacy','Mapped','fixture') RETURNING id",
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO legacy_hustoj_user_binding (legacy_user_id,user_id,bound_source)
        VALUES ('old_fixture',$1,'fixture')",
    )
    .bind(id)
    .execute(&pool)
    .await?;
    let dir = std::env::temp_dir().join(format!("rhenium-b1-redis-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir(&dir)?;
    let sid = "abcdefghijklmnopqrstuvwxyz";
    std::fs::write(
        dir.join(format!("sess_{sid}")),
        br#"UJNOJ_user_id|s:11:"old_fixture";"#,
    )?;

    let adapter = LegacyHustoj::new(Some(dir.clone()), 1440, None, HttpConfig::default())?;
    let result = login_legacy(
        State(pool.clone()),
        State(store.clone()),
        State(LoginGuard::new(cache)),
        Extension(adapter),
        RequestContext {
            trace_id: "part-b-redis-fixture".into(),
            client_ip: Some([192, 0, 2, 57].into()),
        },
        Request::post("/api/auth/login/legacy")
            .header(header::COOKIE, format!("PHPSESSID={sid}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))?,
    )
    .await;
    std::fs::remove_dir_all(dir)?;
    let response = result?;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()[header::SET_COOKIE].to_str()?.to_owned();
    assert!(cookie.contains("; HttpOnly"));
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
    assert_eq!(data["data"]["id"], id.get());
    assert!(data["data"].get("token").is_none());

    let cookie_pair = cookie
        .split(';')
        .next()
        .ok_or("session cookie value missing")?;
    let app = Router::new()
        .route("/api/auth/keepalive", get(rhenium_user::auth::keepalive))
        .route_layer(axum::middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ));
    let response = app
        .oneshot(
            Request::get("/api/auth/keepalive")
                .header(header::COOKIE, cookie_pair)
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    Ok(())
}
