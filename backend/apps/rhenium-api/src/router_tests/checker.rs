use super::*;

const COMPILE_SPJ: &str = "/api/admin/problems/compile-spj";
const COMPILE_INTERACTIVE: &str = "/api/admin/problems/compile-interactive";
const INTERNAL_TOKEN: &str = "test-internal-compile-token";

async fn checker_app(base_url: &str, internal_token: Option<&str>) -> (Router, String, String) {
    let sessions = SessionStore::in_memory();
    let editor = sessions
        .issue_session(&test_session(
            1,
            "editor",
            &["user"],
            &[perm::PROBLEM_UPDATE],
        ))
        .await
        .unwrap();
    let viewer = sessions
        .issue_session(&test_session(2, "viewer", &["user"], &[]))
        .await
        .unwrap();
    let client = JudgerCompileClient::new(base_url, internal_token.map(str::to_owned)).unwrap();
    assert!(!format!("{client:?}").contains(INTERNAL_TOKEN));
    let (governance, _, _, _) = governance_with_body_limit(128 * 1024);
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new().nest("/api/admin", checker_compile::admin_routes()),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    (
        assemble_four_tier_router(client, sessions, tiers, governance, 128 * 1024),
        editor.token,
        viewer.token,
    )
}

async fn checker_request(
    app: &Router,
    path: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    (response.status(), json_body(response).await)
}

fn assert_checker_error(response: (StatusCode, Value), status: StatusCode, code: ErrorCode) {
    assert_eq!(response.0, status);
    assert_eq!(response.1["code"], json!(code));
    assert_eq!(response.1["data"], Value::Null);
}

#[tokio::test]
async fn checker_compile_routes_require_authentication_permission_and_token() {
    for internal_token in [None, Some("")] {
        let (app, editor, viewer) = checker_app("invalid-base-url", internal_token).await;
        for path in [COMPILE_SPJ, COMPILE_INTERACTIVE] {
            for (session, status, code, code_message) in [
                (
                    None,
                    StatusCode::UNAUTHORIZED,
                    ErrorCode::AuthUnauthorized,
                    None,
                ),
                (
                    Some(viewer.as_str()),
                    StatusCode::FORBIDDEN,
                    ErrorCode::PermForbidden,
                    None,
                ),
                (
                    Some(editor.as_str()),
                    StatusCode::SERVICE_UNAVAILABLE,
                    ErrorCode::ServiceUnavailable,
                    Some("judger compile service is not configured"),
                ),
            ] {
                let response = checker_request(
                    &app,
                    path,
                    session,
                    json!({"code": "valid code", "language": "C++ 17"}),
                )
                .await;
                let message_matches =
                    code_message.is_none_or(|message| response.1["message"] == message);
                assert!(message_matches);
                assert_checker_error(response, status, code);
            }
        }
    }
}

#[tokio::test]
async fn checker_compile_rejects_invalid_fields_before_forwarding() {
    let (app, editor, _) = checker_app("invalid-base-url", Some(INTERNAL_TOKEN)).await;
    for body in [
        json!({"code": " \t", "language": "C++ 17"}),
        json!({"code": "é".repeat(32_769), "language": "C++ 17"}),
        json!({"code": "test\0", "language": "C++ 17"}),
        json!({"code": "test", "language": " "}),
        json!({"code": "test", "language": "é".repeat(33)}),
        json!({"code": "test", "language": "C++\0"}),
        json!({"code": "test", "language": "C++ 17", "extra": true}),
    ] {
        assert_checker_error(
            checker_request(&app, COMPILE_SPJ, Some(&editor), body).await,
            StatusCode::BAD_REQUEST,
            ErrorCode::ValidationFailed,
        );
    }
}

#[tokio::test]
async fn checker_compile_proxies_both_routes_and_redacts_upstream_errors() -> std::io::Result<()> {
    use axum::{extract::OriginalUri, http::HeaderMap, routing::post, Json};
    const PRIVATE: &str = "private-upstream-detail";
    let mock = |OriginalUri(uri): OriginalUri, headers: HeaderMap, Json(body): Json<Value>| async move {
        assert_eq!(headers["x-internal-token"], INTERNAL_TOKEN);
        assert!(!headers.contains_key(header::AUTHORIZATION));
        assert_eq!(body["language"], "C++ 17");
        match body["code"].as_str().unwrap() {
            "spj code" => {
                assert_eq!(uri.path(), "/internal/compile-spj");
                (
                    StatusCode::OK,
                    Json(json!({"code":"OK", "message": PRIVATE, "trace_id": PRIVATE,
                    "data":{"ok": true, "compile_output": null}})),
                )
                    .into_response()
            }
            "interactive code" => {
                assert_eq!(uri.path(), "/internal/compile-interactive");
                (
                    StatusCode::OK,
                    Json(json!({"code":"OK", "message": PRIVATE, "trace_id": PRIVATE,
                    "data":{"ok": false, "compile_output": "compiler diagnostic"}})),
                )
                    .into_response()
            }
            "invalid checker" => (StatusCode::BAD_REQUEST, PRIVATE).into_response(),
            "unauthorized" => (StatusCode::UNAUTHORIZED, PRIVATE).into_response(),
            "unavailable" => (StatusCode::SERVICE_UNAVAILABLE, PRIVATE).into_response(),
            "internal error" => (StatusCode::INTERNAL_SERVER_ERROR, PRIVATE).into_response(),
            "malformed" => (StatusCode::OK, PRIVATE).into_response(),
            "missing data" => (
                StatusCode::OK,
                Json(json!({"code":"OK", "message":PRIVATE,
                "trace_id": PRIVATE, "data":null})),
            )
                .into_response(),
            _ => StatusCode::NOT_FOUND.into_response(),
        }
    };
    use axum::response::IntoResponse;
    let upstream = Router::new()
        .route("/internal/compile-spj", post(mock))
        .route("/internal/compile-interactive", post(mock));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let (app, editor, _) = checker_app(
        &format!("http://{}///", listener.local_addr()?),
        Some(INTERNAL_TOKEN),
    )
    .await;
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await });
    for (path, code, expected) in [
        (
            COMPILE_SPJ,
            "spj code",
            json!({"ok":true,"compile_output":null}),
        ),
        (
            COMPILE_INTERACTIVE,
            "interactive code",
            json!({"ok":false,"compile_output":"compiler diagnostic"}),
        ),
    ] {
        let (status, body) = checker_request(
            &app,
            path,
            Some(&editor),
            json!({"code":code, "language":"C++ 17"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"], expected);
        assert_eq!(body["code"], json!(ErrorCode::Ok));
        assert!(!body.to_string().contains(PRIVATE));
    }
    for code in [
        "invalid checker",
        "unauthorized",
        "unavailable",
        "internal error",
        "malformed",
        "missing data",
    ] {
        let response = checker_request(
            &app,
            COMPILE_SPJ,
            Some(&editor),
            json!({"code":code, "language":"C++ 17"}),
        )
        .await;
        let serialized = response.1.to_string();
        assert!(!serialized.contains(PRIVATE));
        assert!(!serialized.contains(INTERNAL_TOKEN));
        if code == "invalid checker" {
            assert_checker_error(
                response,
                StatusCode::BAD_REQUEST,
                ErrorCode::ValidationFailed,
            );
        } else {
            assert_eq!(
                response.1["message"],
                "judger compile service is unavailable"
            );
            assert_checker_error(
                response,
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorCode::ServiceUnavailable,
            );
        }
    }
    server.abort();
    Ok(())
}
