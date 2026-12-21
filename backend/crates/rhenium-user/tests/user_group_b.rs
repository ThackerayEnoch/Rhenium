#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use rhenium_user::config::validate_system_config_value;
use serde_json::json;

#[test]
fn system_config_validates_known_shapes_and_generic_objects() {
    for (key, value) in [
        ("site.basic", json!({"site_name": "Rhenium"})),
        (
            "auth.policy",
            json!({"allow_register": false, "require_student_no": true}),
        ),
        (
            "home.banners",
            json!({"items": [{"image_url": "/api/uploads/site/logo.png", "link_url": "/issues"}]}),
        ),
        ("other", json!({"extension": true})),
    ] {
        assert!(
            validate_system_config_value(key, &value).is_ok(),
            "{key}: {value}"
        );
    }
    for (key, value) in [
        ("site.basic", json!({"site_name": "  "})),
        (
            "site.basic",
            json!({"site_name": "Rhenium", "unknown": true}),
        ),
        ("auth.policy", json!({"allow_register": true})),
        (
            "auth.policy",
            json!({"allow_register": "yes", "require_student_no": false}),
        ),
        (
            "home.banners",
            json!({"items": [{"image_url": "javascript:alert(1)"}]}),
        ),
        (
            "home.banners",
            json!({"items": [{"image_url": "https://example.org/x", "link_url": "/\\example.org"}]}),
        ),
        (
            "home.banners",
            json!({"items": [{"image_url": "https://example.org/x", "extra": true}]}),
        ),
        (
            "home.banners",
            json!({"items": vec![json!({"image_url": "https://example.org/x"}); 21]}),
        ),
        ("other", json!(null)),
    ] {
        assert!(
            validate_system_config_value(key, &value).is_err(),
            "{key}: {value}"
        );
    }
    assert!(validate_system_config_value(
        "other",
        &json!({"items": ["safe", {"text": "bad\0text"}]})
    )
    .is_err());
    let mut nul_key = serde_json::Map::new();
    nul_key.insert("bad\0key".to_owned(), json!(true));
    assert!(validate_system_config_value("other", &serde_json::Value::Object(nul_key)).is_err());
}

#[test]
fn notice_content_and_pinning_follow_public_validation_rules() {
    use rhenium_user::notice::validate_notice;
    assert_eq!(
        validate_notice("  公告  ", "正文", false, 25).ok(),
        Some(("公告".to_owned(), "正文".to_owned(), 0))
    );
    assert_eq!(
        validate_notice("公告", "正文", true, i32::MAX)
            .ok()
            .map(|value| value.2),
        Some(i32::MAX)
    );
    assert!(validate_notice("公告", "正文", true, -1).is_err());
    assert!(validate_notice("空正文", "  ", false, 0).is_err());
    assert!(validate_notice(&"字".repeat(129), "正文", false, 0).is_err());
    assert!(validate_notice("公告", &"字".repeat(100_001), false, 0).is_err());
}

#[test]
fn issue_visibility_ownership_and_closed_guards_are_enforced() {
    use rhenium_auth::{perm, AuthSession};
    use rhenium_core::UserId;
    use rhenium_user::issue::{
        can_update_issue, can_view_issue, validate_comment, validate_issue, validate_issue_status,
        IssueEditRole,
    };
    let author = UserId::new(1).expect("positive id");
    let other = UserId::new(2).expect("positive id");
    let user = AuthSession {
        user_id: author,
        username: "a".into(),
        roles: vec![],
        perms: vec![],
        login_ip: None,
        login_at: None,
    };
    let manager = AuthSession {
        user_id: other,
        username: "m".into(),
        roles: vec![],
        perms: vec![perm::ISSUE_MANAGE.into(), perm::ISSUE_VIEW_ALL.into()],
        login_ip: None,
        login_at: None,
    };
    assert!(can_view_issue(None, author, true));
    assert!(!can_view_issue(None, author, false));
    assert!(can_view_issue(Some(&user), author, false));
    assert!(can_view_issue(Some(&manager), author, false));
    assert_eq!(
        can_update_issue(&user, author, 0).ok(),
        Some(IssueEditRole::Owner)
    );
    assert_eq!(
        can_update_issue(&manager, author, 4).ok(),
        Some(IssueEditRole::Manager)
    );
    assert!(can_update_issue(&user, other, 0).is_err());
    assert!(can_update_issue(&user, author, 4).is_err());
    assert!(validate_issue("title", Some("body"), 2, &[1, 2]).is_ok());
    assert!(validate_issue("title", None, 3, &[]).is_err());
    assert!(validate_issue("title", None, 0, &[1, 1]).is_ok());
    assert!(validate_issue("title", None, 0, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]).is_err());
    assert!(validate_issue_status(0).is_ok());
    assert!(validate_issue_status(4).is_ok());
    assert!(validate_issue_status(-1).is_err());
    assert!(validate_issue_status(5).is_err());
    assert!(validate_comment(" reply ", 0, false).is_ok());
    assert!(validate_comment("reply", 4, false).is_err());
    assert!(validate_comment("reply", 4, true).is_ok());
}

#[derive(Clone)]
struct UploadTestState {
    pool: rhenium_infra::db::PgPool,
    storage: rhenium_infra::storage::StoragePaths,
}

impl axum::extract::FromRef<UploadTestState> for rhenium_infra::db::PgPool {
    fn from_ref(state: &UploadTestState) -> Self {
        state.pool.clone()
    }
}
impl axum::extract::FromRef<UploadTestState> for rhenium_infra::storage::StoragePaths {
    fn from_ref(state: &UploadTestState) -> Self {
        state.storage.clone()
    }
}
impl axum::extract::FromRef<UploadTestState> for rhenium_infra::cache::CacheClient {
    fn from_ref(_: &UploadTestState) -> Self {
        panic!("unexpected cache access in upload route test")
    }
}

fn upload_actor(permissions: &[&str], sysadmin: bool) -> rhenium_auth::AuthSession {
    rhenium_auth::AuthSession {
        user_id: rhenium_core::UserId::new(1).expect("valid test ID"),
        username: "tester".to_owned(),
        roles: if sysadmin {
            vec![rhenium_auth::role::SYSADMIN.to_owned()]
        } else {
            Vec::new()
        },
        perms: permissions
            .iter()
            .map(|permission| (*permission).to_owned())
            .collect(),
        login_ip: None,
        login_at: None,
    }
}

async fn upload_test_state() -> (UploadTestState, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("rhenium-group-b-{}", uuid::Uuid::new_v4()));
    let storage = rhenium_infra::storage::StoragePaths::with_max_image_bytes(root.clone(), 64)
        .expect("temp storage path should be valid");
    storage
        .ensure_base_dirs()
        .expect("base directories should be created");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgresql://unused:unused@127.0.0.1:1/unused")
        .expect("lazy pool should be valid");
    (UploadTestState { pool, storage }, root)
}

fn multipart_request(
    uri: &str,
    field: &str,
    bytes: Vec<u8>,
    actor: Option<rhenium_auth::AuthSession>,
) -> axum::http::Request<axum::body::Body> {
    use axum::body::Body;
    use axum::http::Request;
    let boundary = "group-b-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"image.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend(bytes);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut request = Request::post(uri)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("multipart request should build");
    if let Some(actor) = actor {
        request.extensions_mut().insert(actor);
    }
    request
}

async fn call_upload<S>(
    mut service: S,
    request: axum::http::Request<axum::body::Body>,
) -> axum::response::Response
where
    S: axum::ServiceExt<
        axum::http::Request<axum::body::Body>,
        Response = axum::response::Response,
        Error = std::convert::Infallible,
    >,
{
    std::future::poll_fn(|context| service.poll_ready(context))
        .await
        .expect("router should be ready");
    service.call(request).await.expect("router should respond")
}

#[tokio::test]
async fn multipart_issue_upload_serves_verified_image_and_rejects_unsafe_paths() {
    use axum::body::to_bytes;
    let (state, root) = upload_test_state().await;
    let authenticated =
        rhenium_user::upload_authenticated_routes::<UploadTestState>().with_state(state.clone());
    let public = rhenium_user::upload_public_routes::<UploadTestState>().with_state(state.clone());
    let png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let filename = "fixture.png";
    let path = state
        .storage
        .upload_dir(rhenium_infra::storage::UploadCategory::Issue)
        .join(filename);
    tokio::fs::write(&path, &png)
        .await
        .expect("fixture image should be written");

    let uploaded = call_upload(
        authenticated.clone(),
        multipart_request(
            "/uploads/issue",
            "file",
            png.clone(),
            Some(upload_actor(&[], false)),
        ),
    )
    .await;
    assert_eq!(
        uploaded.status(),
        axum::http::StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        tokio::fs::read_dir(
            state
                .storage
                .upload_dir(rhenium_infra::storage::UploadCategory::Issue)
        )
        .await
        .unwrap()
        .next_entry()
        .await
        .unwrap()
        .unwrap()
        .file_name(),
        filename
    );

    let url = format!("/api/uploads/issue/{filename}");
    let served = call_upload(
        public.clone(),
        axum::http::Request::get(url.trim_start_matches("/api"))
            .body(axum::body::Body::empty())
            .expect("GET should build"),
    )
    .await;
    assert_eq!(served.status(), axum::http::StatusCode::OK);
    assert_eq!(served.headers()["content-type"], "image/png");
    assert_eq!(served.headers()["x-content-type-options"], "nosniff");
    assert_eq!(served.headers()["cache-control"], "private, no-store");
    assert_eq!(
        to_bytes(served.into_body(), usize::MAX)
            .await
            .expect("image body should read")
            .as_ref(),
        png.as_slice()
    );

    let fake = call_upload(
        authenticated.clone(),
        multipart_request(
            "/uploads/issue",
            "file",
            b"not png".to_vec(),
            Some(upload_actor(&[], false)),
        ),
    )
    .await;
    assert_eq!(fake.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
    let missing = call_upload(
        public.clone(),
        axum::http::Request::get("/uploads/issue/missing.png")
            .body(axum::body::Body::empty())
            .expect("GET should build"),
    )
    .await;
    assert_eq!(missing.status(), axum::http::StatusCode::NOT_FOUND);
    let traversal = call_upload(
        public,
        axum::http::Request::get("/uploads/issue/..%2Fsecret.png")
            .body(axum::body::Body::empty())
            .expect("GET should build"),
    )
    .await;
    assert_eq!(traversal.status(), axum::http::StatusCode::BAD_REQUEST);
    tokio::fs::remove_dir_all(root)
        .await
        .expect("temp tree should be removed");
}

#[tokio::test]
async fn multipart_upload_keeps_parser_limit_and_sanitizes_bad_fields() {
    use axum::body::{to_bytes, Body};
    use axum::extract::DefaultBodyLimit;
    use axum::http::{Request, StatusCode};
    use rhenium_core::ErrorCode;

    let (state, root) = upload_test_state().await;
    let authenticated =
        rhenium_user::upload_authenticated_routes::<UploadTestState>().with_state(state.clone());
    let limited = authenticated.clone().layer(DefaultBodyLimit::max(64));
    for (router, field, status, message) in [
        (
            limited,
            "file",
            StatusCode::PAYLOAD_TOO_LARGE,
            "请求体超过大小限制",
        ),
        (
            authenticated,
            "other",
            StatusCode::BAD_REQUEST,
            "上传字段必须为 file",
        ),
    ] {
        let response = call_upload(
            router,
            multipart_request(
                "/uploads/issue",
                field,
                vec![0; 16],
                Some(upload_actor(&[], false)),
            ),
        )
        .await;
        assert_eq!(response.status(), status);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], json!(ErrorCode::BadRequest));
        assert_eq!(body["message"], message);
    }

    let response = call_upload(
        rhenium_user::upload_public_routes::<UploadTestState>().with_state(state),
        Request::get("/uploads/issue/missing.txt")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], json!(ErrorCode::FilePathInvalid));
    tokio::fs::remove_dir_all(root).await.unwrap();
}

#[tokio::test]
async fn site_upload_permission_gate_runs_before_multipart_and_accepts_either_permission() {
    let (state, root) = upload_test_state().await;
    let router = rhenium_user::upload_authenticated_routes::<UploadTestState>().with_state(state);
    for (actor, expected) in [
        (upload_actor(&[], false), axum::http::StatusCode::FORBIDDEN),
        (
            upload_actor(&[rhenium_auth::perm::SYSTEM_CONFIG_UPDATE], false),
            axum::http::StatusCode::BAD_REQUEST,
        ),
        (
            upload_actor(&[rhenium_auth::perm::NOTICE_MANAGE], false),
            axum::http::StatusCode::BAD_REQUEST,
        ),
        (upload_actor(&[], true), axum::http::StatusCode::BAD_REQUEST),
    ] {
        let request = axum::http::Request::post("/admin/uploads/site")
            .header("content-type", "not-multipart")
            .body(axum::body::Body::from("not parsed when denied"))
            .expect("request should build");
        let mut request = request;
        request.extensions_mut().insert(actor);
        request
            .extensions_mut()
            .insert(rhenium_core::RequestContext {
                trace_id: "upload-test".to_owned(),
                client_ip: None,
            });
        let response = call_upload(router.clone(), request).await;
        assert_eq!(response.status(), expected);
        if expected == axum::http::StatusCode::FORBIDDEN {
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("permission error body should read");
            let value: serde_json::Value =
                serde_json::from_slice(&body).expect("permission error should be JSON");
            assert_eq!(value["code"], "PERM_FORBIDDEN");
        }
    }
    tokio::fs::remove_dir_all(root)
        .await
        .expect("temp tree should be removed");
}

#[tokio::test]
async fn new_admin_routes_reject_missing_permissions_before_parsing() {
    let (state, root) = upload_test_state().await;
    let routes = [
        (
            rhenium_user::notice::admin_routes::<UploadTestState>().with_state(state.clone()),
            axum::http::Method::GET,
            "/notices?page=bad",
            "notices",
        ),
        (
            rhenium_user::issue::admin_routes::<UploadTestState>().with_state(state.clone()),
            axum::http::Method::DELETE,
            "/issues/not-an-id",
            "issues",
        ),
        (
            rhenium_user::config::admin_routes::<UploadTestState>().with_state(state.clone()),
            axum::http::Method::GET,
            "/system-configs",
            "configs",
        ),
    ];
    for (router, method, uri, _) in routes {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(axum::body::Body::from("{invalid"))
            .expect("request should build");
        let mut request = request;
        request.extensions_mut().insert(upload_actor(&[], false));
        let response = call_upload(router, request).await;
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
    }
    tokio::fs::remove_dir_all(root)
        .await
        .expect("temp tree should be removed");
}

#[tokio::test]
async fn anonymous_mine_filter_requires_authentication_before_database_access() {
    let (state, root) = upload_test_state().await;
    state.pool.close().await;
    let router = rhenium_user::issue_optional_routes::<UploadTestState>().with_state(state);
    let request = axum::http::Request::get(
        "/issues?mine=true&page=2&page_size=10&priority=1&status=0&tag_id=2&keyword=bug",
    )
    .body(axum::body::Body::empty())
    .expect("request should build");
    let response = call_upload(router, request).await;
    assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("authentication error body should read");
    let value: serde_json::Value = serde_json::from_slice(&body).expect("error should be JSON");
    assert_eq!(value["code"], "AUTH_UNAUTHORIZED");
    tokio::fs::remove_dir_all(root)
        .await
        .expect("temp tree should be removed");
}
