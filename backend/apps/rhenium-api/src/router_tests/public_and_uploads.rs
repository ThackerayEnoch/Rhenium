use super::*;

#[test]
fn group_b_openapi_security_and_schema_references_match_route_tiers() {
    let document = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let paths = &document["paths"];
    let protected = json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    for (method, path) in [
        ("get", "/api/admin/notices"),
        ("post", "/api/admin/notices"),
        ("put", "/api/admin/notices/{id}"),
        ("delete", "/api/admin/notices/{id}"),
        ("post", "/api/issues"),
        ("put", "/api/issues/{id}"),
        ("post", "/api/issues/{id}/comments"),
        ("delete", "/api/admin/issues/{id}"),
        ("delete", "/api/admin/issues/{id}/comments/{comment_id}"),
        ("get", "/api/admin/system-configs"),
        ("put", "/api/admin/system-configs/{key}"),
        ("post", "/api/users/me/avatar"),
        ("post", "/api/uploads/issue"),
        ("post", "/api/admin/uploads/site"),
        ("post", "/api/submissions"),
        ("post", "/api/admin/rejudge"),
    ] {
        assert_eq!(
            paths[path][method]["security"], protected,
            "{method} {path}"
        );
    }
    for path in [
        "/api/submissions",
        "/api/submissions/{id}",
        "/api/submissions/{id}/status",
    ] {
        assert_eq!(paths[path]["get"]["security"], protected, "GET {path}");
    }
    for path in [
        "/api/languages",
        "/api/tags",
        "/api/notices",
        "/api/notices/{id}",
        "/api/system/config",
        "/api/uploads/{category}/{filename}",
        "/api/users/rank",
        "/api/users/{id}",
    ] {
        let operation = &paths[path]["get"];
        assert!(operation.is_object(), "GET {path}");
        assert_eq!(operation["security"], protected, "GET {path}");
    }
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(paths.get("/api/submission/ping").is_none());
    assert!(!schemas.contains_key("JudgeTaskMessage"));
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);
}

#[tokio::test]
async fn group_1_public_routes_and_openapi_metadata_are_governed() {
    let (governance, logger, worker, _records) = governance();
    let counter = Arc::new(AtomicUsize::new(0));
    let app = app(
        SessionStore::in_memory(),
        route_tiers_with_public(
            counted_public_tier(Arc::clone(&counter)),
            None,
            Router::new(),
            Router::new(),
        ),
        governance,
    );

    for uri in ["/health", "/api/languages"] {
        let response = response_for(&app, "GET", uri, None, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        let trace_id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = json_body(response).await;
        assert_eq!(body["trace_id"].as_str(), Some(trace_id.as_str()));
    }

    for uri in ["/health", "/api/languages"] {
        let response = response_for(&app, "GET", uri, Some("invalid-token"), None).await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    let response = response_for(&app, "GET", "/api-docs/openapi.json", None, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .is_empty());
    let document = json_body(response).await;
    assert!(document.get("trace_id").is_none());
    assert_eq!(document["openapi"], "3.1.0");
    assert!(document["components"]["securitySchemes"]["bearer_auth"].is_object());
    assert!(document["components"]["securitySchemes"]["cookie_auth"].is_object());
    for (method, path) in [
        ("post", "/api/submissions"),
        ("get", "/api/admin/monitor/system"),
    ] {
        let security = document["paths"][path][method]["security"]
            .as_array()
            .expect("protected operation security");
        assert!(security
            .iter()
            .any(|entry| entry == &json!({"bearer_auth": []})));
        assert!(security
            .iter()
            .any(|entry| entry == &json!({"cookie_auth": []})));
    }
    assert_eq!(
        document["paths"]["/api/languages"]["get"]["security"],
        json!([{"bearer_auth": []}, {"cookie_auth": []}])
    );
    assert_eq!(counter.load(Ordering::SeqCst), 5);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_2_optional_auth_supports_missing_invalid_expired_bearer_and_cookie() {
    let sessions = SessionStore::in_memory();
    let expired = sessions
        .issue_session(&test_session(9, "expired", &["user"], &[]))
        .await
        .unwrap();
    sessions
        .revoke_user_sessions(UserId::new(9).unwrap())
        .await
        .unwrap();
    let valid = sessions
        .issue_session(&test_session(42, "optional-user", &["user"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, _records) = governance();
    let app = app(
        sessions,
        route_tiers(
            Some(optional_routes(Arc::clone(&counter))),
            Router::new(),
            Router::new(),
        ),
        governance,
    );

    for response in [
        response_for(&app, "GET", "/api/optional/me", None, None).await,
        response_for(&app, "GET", "/api/optional/me", Some("invalid-token"), None).await,
        response_for(&app, "GET", "/api/optional/me", Some(&expired.token), None).await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], Value::Null);
    }
    for response in [
        response_for(&app, "GET", "/api/optional/me", Some(&valid.token), None).await,
        response_for(&app, "GET", "/api/optional/me", None, Some(&valid.token)).await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        let body = json_body(response).await;
        assert_eq!(body["data"]["user_id"], 42);
        assert_eq!(body["data"]["username"], "optional-user");
    }
    assert_eq!(counter.load(Ordering::SeqCst), 5);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_b_optional_auth_and_upload_body_limits_are_separate() {
    let sessions = SessionStore::in_memory();
    let expired = sessions
        .issue_session(&test_session(9, "expired", &["user"], &[]))
        .await
        .unwrap();
    sessions
        .revoke_user_sessions(UserId::new(9).unwrap())
        .await
        .unwrap();
    let valid = sessions
        .issue_session(&test_session(42, "optional-user", &["user"], &[]))
        .await
        .unwrap();
    let upload_count = Arc::new(AtomicUsize::new(0));
    let upload_handler_count = Arc::clone(&upload_count);
    let upload_routes = Router::new().route(
        "/api/uploads/issue",
        axum::routing::post(
            move |CurrentUser(actor): CurrentUser, body: axum::body::Bytes| {
                let upload_handler_count = Arc::clone(&upload_handler_count);
                async move {
                    upload_handler_count.fetch_add(1, Ordering::SeqCst);
                    ApiResponse::ok(json!({"user_id": actor.user_id.get(), "size": body.len()}))
                }
            },
        ),
    );
    let testcase_count = Arc::new(AtomicUsize::new(0));
    let testcase_handler_count = Arc::clone(&testcase_count);
    let testcase_routes = Router::new().route(
        "/api/admin/problems/{id}/testcases/upload",
        axum::routing::post(move |body: axum::body::Bytes| {
            let testcase_handler_count = Arc::clone(&testcase_handler_count);
            async move {
                testcase_handler_count.fetch_add(1, Ordering::SeqCst);
                ApiResponse::ok(json!({"size": body.len()}))
            }
        }),
    );
    let standard = public_tier().route(
        "/api/standard",
        axum::routing::post(|body: axum::body::Bytes| async move {
            ApiResponse::ok(json!({"size": body.len()}))
        }),
    );
    let optional = Router::new().route(
        "/api/issues",
        get(
            |OptionalUser(actor): OptionalUser,
             Query(query): Query<std::collections::HashMap<String, String>>| async move {
                if query.get("mine").is_some_and(|value| value == "true") && actor.is_none() {
                    return Err(AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"));
                }
                Ok::<_, AppError>(ApiResponse::ok(
                    actor.map(|session| json!({"user_id": session.user_id.get()})),
                ))
            },
        ),
    );
    let mut tiers = route_tiers_with_public(standard, Some(optional), Router::new(), Router::new());
    tiers.authenticated_uploads = Some(upload_routes);
    tiers.authenticated_testcase_uploads = Some(testcase_routes);
    let (governance, logger, worker, _records) = governance_with_body_limit(512);
    let app = assemble_five_tier_router((), sessions, tiers, governance, 4096, 8192);

    for token in [None, Some("invalid-token"), Some(expired.token.as_str())] {
        let response = response_for(&app, "GET", "/api/issues", token, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], Value::Null);
    }
    let optional_user = response_for(&app, "GET", "/api/issues", Some(&valid.token), None).await;
    assert_eq!(optional_user.status(), StatusCode::OK);
    assert_eq!(json_body(optional_user).await["data"]["user_id"], 42);
    let mine = response_for(&app, "GET", "/api/issues?mine=true", None, None).await;
    assert_eq!(mine.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(mine).await["code"], "AUTH_UNAUTHORIZED");

    let ordinary_large = response_with_body(&app, "/api/standard", None, vec![b'x'; 1024]).await;
    assert_eq!(ordinary_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let anonymous_upload =
        response_with_body(&app, "/api/uploads/issue", None, vec![b'x'; 32]).await;
    assert_eq!(anonymous_upload.status(), StatusCode::UNAUTHORIZED);
    let accepted_upload = response_with_body(
        &app,
        "/api/uploads/issue",
        Some(&valid.token),
        vec![b'x'; 1024],
    )
    .await;
    assert_eq!(accepted_upload.status(), StatusCode::OK);
    assert_eq!(json_body(accepted_upload).await["data"]["size"], 1024);
    let oversized_upload = response_with_body(
        &app,
        "/api/uploads/issue",
        Some(&valid.token),
        vec![b'x'; 5000],
    )
    .await;
    assert_eq!(oversized_upload.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(upload_count.load(Ordering::SeqCst), 1);

    let anonymous_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        None,
        vec![b'x'; 32],
    )
    .await;
    assert_eq!(anonymous_testcase.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(anonymous_testcase).await["code"],
        "AUTH_UNAUTHORIZED"
    );
    assert_eq!(testcase_count.load(Ordering::SeqCst), 0);
    let invalid_token_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        Some("invalid-token"),
        vec![b'x'; 32],
    )
    .await;
    assert_eq!(invalid_token_testcase.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(invalid_token_testcase).await["code"],
        "AUTH_TOKEN_EXPIRED"
    );
    assert_eq!(testcase_count.load(Ordering::SeqCst), 0);
    let accepted_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        Some(&valid.token),
        vec![b'x'; 5000],
    )
    .await;
    assert_eq!(accepted_testcase.status(), StatusCode::OK);
    assert_eq!(json_body(accepted_testcase).await["data"]["size"], 5000);
    let oversized_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        Some(&valid.token),
        vec![b'x'; 9000],
    )
    .await;
    assert_eq!(oversized_testcase.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(testcase_count.load(Ordering::SeqCst), 1);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
