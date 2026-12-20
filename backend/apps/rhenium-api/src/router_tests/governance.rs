use super::*;

#[tokio::test]
async fn group_4_admin_monitor_enforces_auth_permission_and_sysadmin_bypass() {
    let sessions = SessionStore::in_memory();
    let expired = sessions
        .issue_session(&test_session(9, "expired", &["user"], &[]))
        .await
        .unwrap();
    sessions
        .revoke_user_sessions(UserId::new(9).unwrap())
        .await
        .unwrap();
    let ordinary = sessions
        .issue_session(&test_session(1, "ordinary", &["user"], &[]))
        .await
        .unwrap();
    let teacher = sessions
        .issue_session(&test_session(2, "teacher", &["teacher"], &[]))
        .await
        .unwrap();
    let permitted = sessions
        .issue_session(&test_session(
            3,
            "monitor",
            &["teacher"],
            &[perm::MONITOR_VIEW],
        ))
        .await
        .unwrap();
    let sysadmin = sessions
        .issue_session(&test_session(4, "sysadmin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, _records) = governance();
    let app = app(
        sessions,
        route_tiers(None, Router::new(), admin_routes(Arc::clone(&counter))),
        governance,
    );

    for (token, expected_code) in [
        (None, "AUTH_UNAUTHORIZED"),
        (Some("invalid-token"), "AUTH_TOKEN_EXPIRED"),
        (Some(expired.token.as_str()), "AUTH_TOKEN_EXPIRED"),
        (Some(ordinary.token.as_str()), "PERM_FORBIDDEN"),
        (Some(teacher.token.as_str()), "PERM_FORBIDDEN"),
    ] {
        let response = response_for(&app, "GET", "/api/admin/monitor/system", token, None).await;
        assert_eq!(
            response.status(),
            if expected_code == "PERM_FORBIDDEN" {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::UNAUTHORIZED
            }
        );
        assert_eq!(json_body(response).await["code"], expected_code);
    }
    assert_eq!(counter.load(Ordering::SeqCst), 0);
    for (bearer, cookie) in [
        (Some(permitted.token.as_str()), None),
        (None, Some(permitted.token.as_str())),
        (Some(sysadmin.token.as_str()), None),
    ] {
        let response = response_for(&app, "GET", "/api/admin/monitor/system", bearer, cookie).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], "monitor system");
    }
    assert_eq!(counter.load(Ordering::SeqCst), 3);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_5_internal_errors_redact_messages_and_record_user_context() {
    let sessions = SessionStore::in_memory();
    let issued = sessions
        .issue_session(&test_session(42, "context-user", &["user"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, records) = governance();
    let public_counter = Arc::clone(&counter);
    let public = public_tier().route(
        "/api/public/boom",
        get(move || {
            let public_counter = Arc::clone(&public_counter);
            async move {
                public_counter.fetch_add(1, Ordering::SeqCst);
                Err::<ApiResponse<()>, _>(AppError::internal("sensitive-pg-secret"))
            }
        }),
    );
    let tiers = route_tiers_with_public(
        public,
        Some(optional_routes(Arc::clone(&counter))),
        authenticated_routes(Arc::clone(&counter)),
        Router::new(),
    );
    let app = app(sessions, tiers, governance);
    let requests = [
        ("/api/submission/boom", Some(issued.token.as_str())),
        ("/api/optional/boom", Some(issued.token.as_str())),
        ("/api/optional/boom", None),
        ("/api/public/boom", None),
    ];
    let mut traces = Vec::new();
    for (uri, bearer) in requests {
        let response = response_for(&app, "GET", uri, bearer, None).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let header_trace = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = json_body(response).await;
        assert_eq!(body["code"], "INTERNAL_ERROR");
        assert_eq!(body["trace_id"], header_trace);
        assert!(!body.to_string().contains("sensitive-pg-secret"));
        traces.push(header_trace);
    }
    assert_eq!(counter.load(Ordering::SeqCst), 4);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 4);
    for (index, (uri, _)) in requests.iter().enumerate() {
        assert_eq!(
            records[index].trace_id.as_deref(),
            Some(traces[index].as_str())
        );
        assert_eq!(records[index].context["method"], "GET");
        assert_eq!(records[index].context["uri"], *uri);
        assert_eq!(
            records[index].detail.as_deref(),
            Some("sensitive-pg-secret")
        );
    }
    assert_eq!(records[0].context["user_id"], 42);
    assert_eq!(records[1].context["user_id"], 42);
    assert_eq!(records[2].context["user_id"], Value::Null);
    assert_eq!(records[3].context["user_id"], Value::Null);
}

#[tokio::test]
async fn group_6_empty_optional_and_protected_tiers_assemble_safely() {
    for optional_auth in [None, Some(Router::new())] {
        let sessions = SessionStore::in_memory();
        let ordinary = sessions
            .issue_session(&test_session(7, "ordinary", &["user"], &[]))
            .await
            .unwrap();
        let permitted = sessions
            .issue_session(&test_session(
                8,
                "monitor",
                &["user"],
                &[perm::MONITOR_VIEW],
            ))
            .await
            .unwrap();
        let counter = Arc::new(AtomicUsize::new(0));
        let (governance, logger, worker, _records) = governance();
        let app = app(
            sessions,
            route_tiers_with_public(
                counted_public_tier(Arc::clone(&counter)),
                optional_auth,
                authenticated_routes(Arc::clone(&counter)),
                admin_routes(Arc::clone(&counter)),
            ),
            governance,
        );

        let public = response_for(&app, "GET", "/health", None, None).await;
        assert_eq!(public.status(), StatusCode::OK);
        let public_body = json_body(public).await;
        assert_eq!(public_body["code"], "OK");
        assert_eq!(public_body["data"], "healthy");
        let missing_submission =
            response_for(&app, "GET", "/api/authenticated/probe", None, None).await;
        assert_eq!(missing_submission.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            json_body(missing_submission).await["code"],
            "AUTH_UNAUTHORIZED"
        );
        let authenticated_submission = response_for(
            &app,
            "GET",
            "/api/authenticated/probe",
            Some(&ordinary.token),
            None,
        )
        .await;
        assert_eq!(authenticated_submission.status(), StatusCode::OK);
        let authenticated_submission_body = json_body(authenticated_submission).await;
        assert_eq!(authenticated_submission_body["code"], "OK");
        assert_eq!(authenticated_submission_body["data"], "authenticated");
        let forbidden_monitor = response_for(
            &app,
            "GET",
            "/api/admin/monitor/system",
            Some(&ordinary.token),
            None,
        )
        .await;
        assert_eq!(forbidden_monitor.status(), StatusCode::FORBIDDEN);
        assert_eq!(json_body(forbidden_monitor).await["code"], "PERM_FORBIDDEN");
        let permitted_monitor = response_for(
            &app,
            "GET",
            "/api/admin/monitor/system",
            None,
            Some(&permitted.token),
        )
        .await;
        assert_eq!(permitted_monitor.status(), StatusCode::OK);
        let permitted_monitor_body = json_body(permitted_monitor).await;
        assert_eq!(permitted_monitor_body["code"], "OK");
        assert_eq!(permitted_monitor_body["data"], "monitor system");
        assert_eq!(counter.load(Ordering::SeqCst), 3);

        drop(app);
        drop(logger);
        worker.shutdown(Duration::from_secs(1)).await;
    }

    let (governance, logger, worker, _records) = governance();
    let empty = app(
        SessionStore::in_memory(),
        route_tiers(Some(Router::new()), Router::new(), Router::new()),
        governance,
    );
    let public = response_for(&empty, "GET", "/health", None, None).await;
    assert_eq!(public.status(), StatusCode::OK);
    let missing_submission =
        response_for(&empty, "GET", "/api/authenticated/probe", None, None).await;
    assert_eq!(missing_submission.status(), StatusCode::NOT_FOUND);
    let missing_monitor =
        response_for(&empty, "GET", "/api/admin/monitor/system", None, None).await;
    assert_eq!(missing_monitor.status(), StatusCode::NOT_FOUND);
    drop(empty);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
