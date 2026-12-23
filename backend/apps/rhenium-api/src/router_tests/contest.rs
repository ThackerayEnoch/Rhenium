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
        ("GET", "/api/admin/contests"),
        ("POST", "/api/admin/contests"),
        ("POST", "/api/admin/contests/users/resolve"),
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
        ("post", "/api/admin/uploads/contest"),
    ];
    for (method, path) in protected {
        assert_eq!(
            paths[path][method]["security"], protected_security,
            "{method} {path}"
        );
    }
    assert_eq!(optional.len(), 6);
    assert_eq!(protected.len(), 20);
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
    assert_eq!(paths.len(), 96);
    assert_eq!(operation_count, 117);
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
