use super::*;

#[tokio::test]
async fn submission_route_factories_enforce_authentication_and_rejudge_permission() {
    let state = user_route_state().await;
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: Some(Router::new().nest(
            "/api",
            rhenium_submission::submission_optional_routes::<UserRouteState>(),
        )),
        authenticated: Router::new()
            .nest(
                "/api",
                rhenium_submission::submission_authenticated_routes::<UserRouteState>(),
            )
            .nest(
                "/api/admin",
                rhenium_submission::admin_routes::<UserRouteState>(),
            ),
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
    for path in ["/api/submissions", "/api/admin/rejudge"] {
        let response = response_for(&app, "POST", path, None, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "POST {path}");
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for actor in [
        test_session(61, "ordinary", &["user"], &[]),
        test_session(
            62,
            "contest-collaborator",
            &["teacher"],
            &[perm::CONTEST_VIEW_ALL, perm::CONTEST_UPDATE],
        ),
    ] {
        let token = state.sessions.issue_session(&actor).await.unwrap();
        let response =
            response_for(&app, "POST", "/api/admin/rejudge", Some(&token.token), None).await;
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{}",
            actor.username
        );
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    let response = response_for(&app, "GET", "/api/submissions?mine=true", None, None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
    let response = response_for(&app, "GET", "/api/submission/ping", None, None).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_3_authenticated_submission_routes_enforce_sessions_and_revoke_immediately() {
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
        .issue_session(&test_session(42, "submission-user", &["user"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, _records) = governance();
    let app = app(
        sessions.clone(),
        route_tiers(
            None,
            authenticated_routes(Arc::clone(&counter)),
            Router::new(),
        ),
        governance,
    );

    let missing = response_for(&app, "GET", "/api/authenticated/probe", None, None).await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(missing).await["code"], "AUTH_UNAUTHORIZED");
    assert_eq!(counter.load(Ordering::SeqCst), 0);

    let invalid = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some("invalid-token"),
        None,
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(invalid).await["code"], "AUTH_TOKEN_EXPIRED");

    let expired_response = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&expired.token),
        None,
    )
    .await;
    assert_eq!(expired_response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(expired_response).await["code"],
        "AUTH_TOKEN_EXPIRED"
    );
    assert_eq!(counter.load(Ordering::SeqCst), 0);

    for response in [
        response_for(
            &app,
            "GET",
            "/api/authenticated/probe",
            Some(&valid.token),
            None,
        )
        .await,
        response_for(
            &app,
            "GET",
            "/api/authenticated/probe",
            None,
            Some(&valid.token),
        )
        .await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], "authenticated");
    }
    let me = response_for(&app, "GET", "/api/submission/me", Some(&valid.token), None).await;
    assert_eq!(me.status(), StatusCode::OK);
    assert_eq!(json_body(me).await["data"]["user_id"], 42);

    let old = sessions
        .issue_session(&test_session(42, "old", &["user"], &[]))
        .await
        .unwrap();
    let new = sessions
        .issue_session(&test_session(42, "new", &["user"], &[]))
        .await
        .unwrap();
    let old_response = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&old.token),
        None,
    )
    .await;
    assert_eq!(old_response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(old_response).await["code"], "AUTH_TOKEN_EXPIRED");
    let new_response = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&new.token),
        None,
    )
    .await;
    assert_eq!(new_response.status(), StatusCode::OK);
    assert_eq!(json_body(new_response).await["code"], "OK");
    sessions
        .revoke_user_sessions(UserId::new(42).unwrap())
        .await
        .unwrap();
    let revoked = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&new.token),
        None,
    )
    .await;
    assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(revoked).await["code"], "AUTH_TOKEN_EXPIRED");
    assert_eq!(counter.load(Ordering::SeqCst), 4);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
