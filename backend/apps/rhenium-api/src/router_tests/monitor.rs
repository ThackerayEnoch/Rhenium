use super::*;

#[tokio::test]
async fn actual_monitor_routes_enforce_read_and_manage_permissions_before_extractors() {
    let state = user_route_state().await;
    let ordinary = state
        .sessions
        .issue_session(&test_session(90, "ordinary", &["user"], &[]))
        .await
        .unwrap();
    let viewer = state
        .sessions
        .issue_session(&test_session(
            91,
            "viewer",
            &["teacher"],
            &[perm::MONITOR_VIEW],
        ))
        .await
        .unwrap();
    let (governance, logger, worker, _) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new(),
        authenticated_uploads: None,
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
    for (method, path) in [
        ("GET", "system"),
        ("GET", "overview"),
        ("GET", "stuck-submissions"),
        ("GET", "errors"),
        ("GET", "errors/1"),
        ("PATCH", "errors/1/resolve"),
        ("POST", "errors/resolve-batch"),
        ("GET", "operation-logs"),
    ] {
        let uri = format!("/api/admin/monitor/{path}");
        for (token, status, code) in [
            (None, StatusCode::UNAUTHORIZED, "AUTH_UNAUTHORIZED"),
            (
                Some(ordinary.token.as_str()),
                StatusCode::FORBIDDEN,
                "PERM_FORBIDDEN",
            ),
        ] {
            let response = response_for(&app, method, &uri, token, None).await;
            assert_eq!(response.status(), status, "{method} {uri}");
            assert_eq!(json_body(response).await["code"], code);
        }
    }
    for (method, path) in [
        ("PATCH", "errors/1/resolve"),
        ("POST", "errors/resolve-batch"),
    ] {
        let response = response_for(
            &app,
            method,
            &format!("/api/admin/monitor/{path}"),
            Some(&viewer.token),
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    for token in [None, Some(viewer.token.as_str())] {
        let response = response_for(&app, "GET", "/api/admin/monitor/ping", token, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
