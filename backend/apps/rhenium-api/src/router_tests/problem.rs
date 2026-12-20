use super::*;

#[tokio::test]
async fn problem_route_factories_enforce_auth_permissions_and_openapi_parity() {
    let state = user_route_state().await;
    let anonymous_sessions = state.sessions.clone();
    let user = anonymous_sessions
        .issue_session(&test_session(21, "user", &["user"], &[]))
        .await
        .unwrap();
    let collaborator = anonymous_sessions
        .issue_session(&test_session(
            22,
            "collaborator",
            &["collaborator"],
            &["problem:view:all"],
        ))
        .await
        .unwrap();
    let sysadmin = anonymous_sessions
        .issue_session(&test_session(23, "admin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let public = Router::<UserRouteState>::new()
        .nest("/api", rhenium_problem::public_routes::<UserRouteState>());
    let tiers = RouteTiers {
        public,
        optional_auth: Some(Router::new().nest(
            "/api",
            rhenium_problem::problem_optional_routes::<UserRouteState>(),
        )),
        authenticated: Router::new().nest(
            "/api/admin",
            rhenium_problem::admin_routes::<UserRouteState>(),
        ),
        authenticated_uploads: Some(Router::new().nest(
            "/api",
            rhenium_problem::upload_authenticated_routes::<UserRouteState>(),
        )),
        authenticated_testcase_uploads: Some(Router::new().nest(
            "/api",
            rhenium_problem::testcase_upload_routes::<UserRouteState>(),
        )),
        admin_monitor: Router::new(),
    };
    let (governance, logger, worker, _records) = governance();
    let app = assemble_five_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        8192,
        8192,
    );

    for (method, path) in [
        ("GET", "/api/admin/tags"),
        ("GET", "/api/admin/problems"),
        ("GET", "/api/admin/problems/1/testcases"),
        ("POST", "/api/admin/uploads/problem"),
        ("POST", "/api/admin/problems/1/testcases/upload"),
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

    for token in [&user.token, &collaborator.token] {
        for (method, path) in [
            ("PUT", "/api/admin/problems/1"),
            ("POST", "/api/admin/problems/1/testcases"),
            ("PUT", "/api/admin/problems/1/testcases/1"),
            ("DELETE", "/api/admin/problems/1/testcases/1"),
            ("PUT", "/api/admin/problems/1/testcases/1/files"),
            ("POST", "/api/admin/problems/1/testcases/upload"),
            ("GET", "/api/admin/tags"),
            ("POST", "/api/admin/uploads/problem"),
        ] {
            let response = response_for(&app, method, path, Some(token), None).await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
            assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
        }
    }

    let delete_problem = response_for(
        &app,
        "DELETE",
        "/api/admin/problems/1",
        Some(&sysadmin.token),
        None,
    )
    .await;
    assert_eq!(delete_problem.status(), StatusCode::METHOD_NOT_ALLOWED);

    let document: Value = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let paths = document["paths"].as_object().unwrap();
    let problem_operations = [
        ("get", "/api/languages", Some("protected")),
        ("get", "/api/tags", Some("protected")),
        ("get", "/api/problems", Some("protected")),
        ("get", "/api/problems/{id}", Some("protected")),
        ("get", "/api/admin/tags", Some("protected")),
        ("post", "/api/admin/tags", Some("protected")),
        ("put", "/api/admin/tags/{id}", Some("protected")),
        ("delete", "/api/admin/tags/{id}", Some("protected")),
        ("get", "/api/admin/problems", Some("protected")),
        ("get", "/api/admin/problems/{id}", Some("protected")),
        ("post", "/api/admin/problems", Some("protected")),
        ("put", "/api/admin/problems/{id}", Some("protected")),
        (
            "get",
            "/api/admin/problems/{id}/testcases",
            Some("protected"),
        ),
        (
            "post",
            "/api/admin/problems/{id}/testcases",
            Some("protected"),
        ),
        (
            "get",
            "/api/admin/problems/{id}/testcases/{case_id}",
            Some("protected"),
        ),
        (
            "put",
            "/api/admin/problems/{id}/testcases/{case_id}",
            Some("protected"),
        ),
        (
            "delete",
            "/api/admin/problems/{id}/testcases/{case_id}",
            Some("protected"),
        ),
        (
            "get",
            "/api/admin/problems/{id}/testcases/{case_id}/download",
            Some("protected"),
        ),
        (
            "get",
            "/api/admin/problems/{id}/testcases/export",
            Some("protected"),
        ),
        (
            "post",
            "/api/admin/problems/{id}/testcases/upload",
            Some("protected"),
        ),
        (
            "put",
            "/api/admin/problems/{id}/testcases/{case_id}/files",
            Some("protected"),
        ),
        ("post", "/api/admin/uploads/problem", Some("protected")),
    ];
    assert_eq!(problem_operations.len(), 22);
    for (method, path, tier) in problem_operations {
        let operation = &paths[path][method];
        assert!(operation.is_object(), "{method} {path}");
        match tier {
            None => assert!(operation.get("security").is_none(), "{method} {path}"),
            Some("optional") => assert_eq!(
                operation["security"],
                json!([{}, {"bearer_auth": []}, {"cookie_auth": []}]),
                "{method} {path}"
            ),
            Some("protected") => assert_eq!(
                operation["security"],
                json!([{"bearer_auth": []}, {"cookie_auth": []}]),
                "{method} {path}"
            ),
            _ => unreachable!(),
        }
    }
    assert!(paths.get("/api/problem/ping").is_none());
    assert!(document["components"]["schemas"]
        .get("ProblemSummaryDto")
        .is_none());
    assert!(paths["/api/admin/problems/{id}"].get("delete").is_none());
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
