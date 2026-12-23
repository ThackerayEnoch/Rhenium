use super::*;

#[tokio::test]
async fn production_login_wall_rejects_anonymous_business_routes_before_handlers() {
    let state = user_route_state().await;
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new().route("/health", get(health)).nest(
            "/api/auth",
            rhenium_user::auth_public_routes::<UserRouteState>(),
        ),
        optional_auth: None,
        authenticated: Router::new()
            .route("/api-docs/openapi.json", get(openapi_json))
            .nest(
                "/api/users",
                rhenium_user::user_public_routes::<UserRouteState>(),
            )
            .nest("/api", rhenium_problem::public_routes::<UserRouteState>())
            .nest(
                "/api",
                rhenium_user::notice_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_user::system_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_user::upload_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_user::issue_optional_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_problem::problem_optional_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_contest::contest_optional_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_submission::submission_optional_routes::<UserRouteState>(),
            ),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_five_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
        4096,
    );

    for path in [
        "/api/problems",
        "/api/submissions",
        "/api/contests",
        "/api/notices",
        "/api/system/config",
        "/api/users/rank",
        "/api-docs/openapi.json",
    ] {
        let response = response_for(&app, "GET", path, None, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "GET {path}");
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
    }

    assert_eq!(
        response_for(&app, "GET", "/health", None, None)
            .await
            .status(),
        StatusCode::OK
    );
    for (method, path) in [
        ("POST", "/api/auth/login"),
        ("POST", "/api/auth/register"),
        ("POST", "/api/auth/logout"),
    ] {
        assert_ne!(
            response_for(&app, method, path, None, None).await.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn user_routes_merge_public_and_authenticated_paths_with_static_precedence() {
    let state = user_route_state().await;
    let issued = state
        .sessions
        .issue_session(&test_session(42, "user", &["user"], &[]))
        .await
        .unwrap();
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new()
            .nest(
                "/api/auth",
                rhenium_user::auth_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api/users",
                rhenium_user::user_public_routes::<UserRouteState>(),
            )
            .route_layer(axum::middleware::from_fn(user_route_probe)),
        optional_auth: None,
        authenticated: Router::new()
            .nest(
                "/api/users",
                rhenium_user::user_authenticated_routes::<UserRouteState>(),
            )
            .route_layer(axum::middleware::from_fn(user_route_probe)),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    // The probe replaces business I/O after route matching and tier middleware.
    for (method, uri) in [
        ("POST", "/api/auth/login"),
        ("POST", "/api/auth/register"),
        ("POST", "/api/auth/logout"),
        ("GET", "/api/users/rank"),
        ("GET", "/api/users/42"),
    ] {
        for bearer in [None, Some("invalid-token")] {
            let response = response_for(&app, method, uri, bearer, None).await;
            assert_eq!(response.status(), StatusCode::OK, "{method} {uri}");
            assert_eq!(json_body(response).await["data"]["user_id"], Value::Null);
        }
    }
    for (method, uri) in [
        ("GET", "/api/users/me"),
        ("PUT", "/api/users/me"),
        ("PUT", "/api/users/me/password"),
        ("PUT", "/api/users/me/password/first"),
    ] {
        for bearer in [None, Some("invalid-token")] {
            let response = response_for(&app, method, uri, bearer, None).await;
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {uri}"
            );
        }
        for (bearer, cookie) in [
            (Some(issued.token.as_str()), None),
            (None, Some(issued.token.as_str())),
        ] {
            let response = response_for(&app, method, uri, bearer, cookie).await;
            assert_eq!(response.status(), StatusCode::OK, "{method} {uri}");
            assert_eq!(json_body(response).await["data"]["user_id"], 42);
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn user_admin_permissions_and_monitor_protection_remain_independent() {
    let state = user_route_state().await;
    let ordinary = state
        .sessions
        .issue_session(&test_session(1, "ordinary", &["user"], &[]))
        .await
        .unwrap();
    let online = state
        .sessions
        .issue_session(&test_session(
            2,
            "online",
            &["teacher"],
            &[perm::ONLINE_VIEW],
        ))
        .await
        .unwrap();
    let monitor = state
        .sessions
        .issue_session(&test_session(
            3,
            "monitor",
            &["teacher"],
            &[perm::MONITOR_VIEW],
        ))
        .await
        .unwrap();
    let sysadmin = state
        .sessions
        .issue_session(&test_session(4, "sysadmin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new()
            .nest("/api/admin", rhenium_user::admin_routes::<UserRouteState>()),
        authenticated_uploads: Some(Router::new().nest(
            "/api",
            rhenium_user::upload_authenticated_routes::<UserRouteState>(),
        )),
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new().nest(
            "/api/admin/monitor",
            rhenium_monitor::admin_routes::<UserRouteState>(),
        ),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    for (method, uri) in [
        ("GET", "/api/admin/users?page=bad"),
        ("POST", "/api/admin/users"),
        ("POST", "/api/admin/users/import"),
        ("PUT", "/api/admin/users/bad"),
        ("GET", "/api/admin/roles"),
        ("GET", "/api/admin/roles/bad/permissions"),
        ("PUT", "/api/admin/roles/bad/permissions"),
        ("GET", "/api/admin/roles/bad/users"),
        ("PUT", "/api/admin/users/bad/roles"),
        ("GET", "/api/admin/permissions"),
        ("GET", "/api/admin/online-users"),
        ("DELETE", "/api/admin/online-users/bad"),
        ("GET", "/api/admin/login-logs?size=bad"),
        ("GET", "/api/admin/login-logs/stats"),
        ("GET", "/api/admin/ip-strategies?page=bad"),
        ("GET", "/api/admin/users/bad/ip-strategy"),
        ("PUT", "/api/admin/users/bad/ip-strategy"),
        ("POST", "/api/admin/ip-strategies/import/parse"),
        ("POST", "/api/admin/ip-strategies/import"),
        ("GET", "/api/admin/notices?page=bad"),
        ("DELETE", "/api/admin/issues/bad"),
        ("PUT", "/api/admin/system-configs/site.basic"),
        ("POST", "/api/admin/uploads/site"),
    ] {
        for (token, status, code) in [
            (None, StatusCode::UNAUTHORIZED, "AUTH_UNAUTHORIZED"),
            (
                Some("invalid-token"),
                StatusCode::UNAUTHORIZED,
                "AUTH_TOKEN_EXPIRED",
            ),
            (
                Some(ordinary.token.as_str()),
                StatusCode::FORBIDDEN,
                "PERM_FORBIDDEN",
            ),
            (
                Some(monitor.token.as_str()),
                StatusCode::FORBIDDEN,
                "PERM_FORBIDDEN",
            ),
        ] {
            let response = response_for(&app, method, uri, token, None).await;
            assert_eq!(response.status(), status, "{method} {uri}");
            assert_eq!(json_body(response).await["code"], code, "{method} {uri}");
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    for (token, uri, status) in [
        (
            &online.token,
            "/api/admin/online-users?page=2&page_size=100",
            StatusCode::OK,
        ),
        (
            &online.token,
            "/api/admin/monitor/system",
            StatusCode::FORBIDDEN,
        ),
        (
            &sysadmin.token,
            "/api/admin/online-users?page=2&page_size=100",
            StatusCode::OK,
        ),
    ] {
        for (bearer, cookie) in [(Some(token.as_str()), None), (None, Some(token.as_str()))] {
            assert_eq!(
                response_for(&app, "GET", uri, bearer, cookie)
                    .await
                    .status(),
                status,
                "{uri}"
            );
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 4);
    for (method, uri, expected_status) in [
        (
            "GET",
            "/api/admin/notices?page=bad",
            StatusCode::BAD_REQUEST,
        ),
        ("DELETE", "/api/admin/issues/bad", StatusCode::BAD_REQUEST),
        (
            "PUT",
            "/api/admin/system-configs/%FF",
            StatusCode::BAD_REQUEST,
        ),
        ("POST", "/api/admin/uploads/site", StatusCode::BAD_REQUEST),
        (
            "GET",
            "/api/admin/ip-strategies?unknown=1",
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let response = response_for(&app, method, uri, Some(&sysadmin.token), None).await;
        assert_eq!(response.status(), expected_status, "{uri}");
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 9);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn user_admin_method_permissions_and_role_prefix_run_before_handler_extraction() {
    let state = user_route_state().await;
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new()
            .nest("/api/admin", rhenium_user::admin_routes::<UserRouteState>()),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    for (permission, method, uri) in [
        (perm::USER_VIEW_ALL, "POST", "/api/admin/users"),
        (perm::USER_CREATE, "GET", "/api/admin/users"),
        (
            perm::ROLE_VIEW_ALL,
            "PUT",
            "/api/admin/roles/bad/permissions",
        ),
        (perm::ROLE_UPDATE, "GET", "/api/admin/roles/bad/permissions"),
        (
            perm::WHITELIST_VIEW,
            "PUT",
            "/api/admin/users/bad/ip-strategy",
        ),
        (
            perm::WHITELIST_MANAGE,
            "GET",
            "/api/admin/users/bad/ip-strategy",
        ),
        ("role:viewing", "GET", "/api/admin/roles"),
    ] {
        let issued = state
            .sessions
            .issue_session(&test_session(42, "admin", &["teacher"], &[permission]))
            .await
            .unwrap();
        let response = response_for(&app, method, uri, Some(&issued.token), None).await;
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{permission} {method} {uri}"
        );
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }
    for permission in [perm::ROLE_VIEW, perm::ROLE_VIEW_ALL] {
        let issued = state
            .sessions
            .issue_session(&test_session(42, "admin", &["teacher"], &[permission]))
            .await
            .unwrap();
        let before = state.pool_extractions.load(Ordering::SeqCst);
        let response =
            response_for(&app, "GET", "/api/admin/roles", Some(&issued.token), None).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), before + 1);
    }
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
