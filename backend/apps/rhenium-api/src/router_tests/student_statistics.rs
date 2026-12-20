use super::*;

const URI: &str = "/api/admin/contests/1/statistics/students";

#[tokio::test]
async fn student_statistics_requires_the_admin_gate_before_extracting_the_pool() {
    let state = user_route_state().await;
    let user = state
        .sessions
        .issue_session(&test_session(70, "participant", &["user"], &[]))
        .await
        .unwrap();
    let staff = state
        .sessions
        .issue_session(&test_session(
            71,
            "manager",
            &["teacher"],
            &[perm::CONTEST_UPDATE],
        ))
        .await
        .unwrap();
    let (governance, logger, worker, _) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new().nest(
            "/api/admin",
            rhenium_contest::admin_routes::<UserRouteState>(),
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
        8192,
        8192,
    );
    for (token, status, code) in [
        (None, StatusCode::UNAUTHORIZED, "AUTH_UNAUTHORIZED"),
        (
            Some(user.token.as_str()),
            StatusCode::FORBIDDEN,
            "PERM_FORBIDDEN",
        ),
    ] {
        let result = response_for(&app, "GET", URI, token, None).await;
        assert_eq!(result.status(), status);
        assert_eq!(json_body(result).await["code"], code);
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }
    for query in ["page=0", "page_size=101", "page=invalid"] {
        let result = response_for(
            &app,
            "GET",
            &format!("{URI}?{query}"),
            Some(&staff.token),
            None,
        )
        .await;
        assert_eq!(result.status(), StatusCode::BAD_REQUEST);
        assert_eq!(json_body(result).await["code"], "BAD_REQUEST");
    }
    let document = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let operation = &document["paths"]["/api/admin/contests/{id}/statistics/students"]["get"];
    assert_eq!(operation["operationId"], "contest_student_statistics");
    assert_eq!(
        operation["security"],
        json!([{"bearer_auth":[]},{"cookie_auth":[]}])
    );
    assert!(operation["responses"]["200"]["headers"]["Cache-Control"].is_object());
    assert_schema_refs_resolve(
        &document,
        document["components"]["schemas"].as_object().unwrap(),
    );
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
