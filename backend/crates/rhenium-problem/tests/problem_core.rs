use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
    middleware,
    routing::get,
    Router,
};
use rhenium_auth::{perm, AuthSession};
use rhenium_core::UserId;
use rhenium_problem::{problem, tag, testcase};
use std::io::{Cursor, Write};
use tower::ServiceExt;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in entries {
        if writer.start_file(*name, options).is_err() || writer.write_all(content).is_err() {
            return Vec::new();
        }
    }
    writer.finish().map(Cursor::into_inner).unwrap_or_default()
}

#[test]
fn testcase_names_and_previews_enforce_limits() {
    assert!(testcase::validate_testcase_filename("a-1.in", ".in").is_ok());
    assert!(testcase::validate_testcase_filename("../a.in", ".in").is_err());
    assert!(
        testcase::validate_testcase_filename(&format!("{}.in", "a".repeat(63)), ".in").is_err()
    );
    let bytes = vec![b'a'; testcase::TESTCASE_PREVIEW_MAX_BYTES + 1];
    let (preview, truncated) = testcase::preview_bytes(&bytes);
    assert_eq!(preview.len(), testcase::TESTCASE_PREVIEW_MAX_BYTES);
    assert!(truncated);
}

#[test]
fn testcase_zip_accepts_pairs_and_rejects_slip_unpaired_and_bombs() {
    let valid = archive(&[("1.in", b"input"), ("1.out", b"output")]);
    let extracted = testcase::extract_zip(Cursor::new(valid), 32).expect("valid pair");
    assert_eq!(extracted.len(), 2);
    let slip = archive(&[("../1.in", b"x"), ("../1.out", b"y")]);
    assert!(testcase::extract_zip(Cursor::new(slip), 32).is_err());
    let unpaired = archive(&[("1.in", b"x")]);
    assert!(testcase::extract_zip(Cursor::new(unpaired), 32).is_err());
    let bomb = archive(&[("1.in", b"12345"), ("1.out", b"67890")]);
    assert!(testcase::extract_zip(Cursor::new(bomb), 8).is_err());
}

#[test]
fn zip_allows_a_single_wrapper_and_rejects_multiple_wrappers() {
    let valid = archive(&[("data/1.in", b"i"), ("data/1.out", b"o")]);
    assert_eq!(
        testcase::extract_zip(Cursor::new(valid), 8)
            .expect("wrapper")
            .len(),
        2
    );
    let invalid_archives: [[(&str, &[u8]); 2]; 3] = [
        [("data/1.in", b"i"), ("other/1.out", b"o")],
        [("1.in", b"i"), ("data/1.out", b"o")],
        [("/1.in", b"i"), ("/1.out", b"o")],
    ];
    for entries in invalid_archives {
        assert!(testcase::extract_zip(Cursor::new(archive(&entries)), 8).is_err());
    }
    let metadata = archive(&[
        ("data/1.in", b"i"),
        ("data/1.out", b"o"),
        ("__MACOSX/data/._1.in", b"ignored"),
        ("data/.DS_Store", b"ignored"),
    ]);
    assert_eq!(
        testcase::extract_zip(Cursor::new(metadata), 2)
            .expect("metadata is ignored")
            .len(),
        2
    );
    let empty = archive(&[]);
    assert!(testcase::extract_zip(Cursor::new(empty), 8).is_err());
}

#[test]
fn testcase_zip_rejects_symlinks_and_entry_count_overflow() {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .add_symlink("1.in", "target", SimpleFileOptions::default())
        .expect("zip symlink");
    writer
        .start_file("1.out", SimpleFileOptions::default())
        .expect("zip entry");
    writer.write_all(b"output").expect("zip content");
    let symlink = writer.finish().expect("zip finish").into_inner();
    assert!(testcase::extract_zip(Cursor::new(symlink), 32).is_err());

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..=testcase::TESTCASE_ZIP_MAX_ENTRIES {
        writer
            .start_file(format!("{index}.in"), SimpleFileOptions::default())
            .expect("zip entry");
    }
    let too_many = writer.finish().expect("zip finish").into_inner();
    assert!(testcase::extract_zip(Cursor::new(too_many), usize::MAX).is_err());
}

#[test]
fn preview_boundary_never_splits_utf8() {
    let text = format!("{}語", "a".repeat(testcase::TESTCASE_PREVIEW_MAX_BYTES - 1));
    let boundary = testcase::next_preview_boundary(&text, testcase::TESTCASE_PREVIEW_MAX_BYTES);
    assert!(text.is_char_boundary(boundary));
    assert_eq!(boundary, testcase::TESTCASE_PREVIEW_MAX_BYTES - 1);
    let (preview, truncated) = testcase::preview_bytes(text.as_bytes());
    assert_eq!(preview, text[..boundary]);
    assert!(truncated);
}

#[tokio::test]
async fn uploaded_archive_can_be_staged_and_exported_from_a_temp_directory() {
    let archive_bytes = archive(&[("1.in", b"input"), ("1.out", b"output")]);
    let directory = std::env::temp_dir().join(format!("rhenium-problem-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(&directory)
        .await
        .expect("temp dir");
    let archive_path = directory.join("upload.zip");
    tokio::fs::write(&archive_path, archive_bytes)
        .await
        .expect("write uploaded archive");
    let bytes = tokio::fs::read(&archive_path)
        .await
        .expect("read uploaded archive");
    let files = testcase::extract_zip(Cursor::new(bytes), 64).expect("extract archive");
    for (filename, contents) in &files {
        let safe_path = rhenium_infra::storage::resolve_safe_write_path(&directory, filename)
            .expect("safe testcase path");
        tokio::fs::write(safe_path, contents)
            .await
            .expect("persist testcase");
    }
    let exported = testcase::export_zip(&directory, files.keys().cloned()).expect("export");
    assert_eq!(
        testcase::extract_zip(Cursor::new(exported), 64).expect("export round trip"),
        files
    );
    tokio::fs::remove_dir_all(directory)
        .await
        .expect("remove temp dir");
}

#[tokio::test]
async fn testcase_route_guard_rejects_missing_and_wrong_permission_sessions() {
    async fn ok() -> StatusCode {
        StatusCode::OK
    }
    let app = Router::new()
        .route("/admin/problems/{id}/testcases", get(ok))
        .route_layer(middleware::from_fn_with_state(
            perm::PROBLEM_TESTCASE_MANAGE,
            rhenium_auth::require_permission_prefix_middleware,
        ));
    let unauthenticated = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/admin/problems/1/testcases")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
    let mut request = Request::builder()
        .uri("/admin/problems/1/testcases")
        .body(Body::empty())
        .expect("request");
    request.extensions_mut().insert(AuthSession {
        user_id: UserId::new(7).expect("id"),
        username: "test".into(),
        roles: vec!["collaborator".into()],
        perms: vec![perm::PROBLEM_VIEW.into()],
        login_ip: None,
        login_at: None,
    });
    let forbidden = app.oneshot(request).await.expect("response");
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
}

#[test]
fn problem_limits_reject_invalid_title_spj_and_examples() {
    let request = problem::ProblemWrite {
        display_id: Some("P_1".into()),
        title: " title ".into(),
        description: None,
        input_desc: None,
        output_desc: None,
        examples: vec![],
        hint: None,
        visibility: 1,
        judge_mode: "default".into(),
        judge_case_mode: rhenium_core::JudgeCaseMode::FailFast,
        spj_code: None,
        spj_language: None,
        time_limit_ms: 1000,
        memory_limit_mb: 512,
        stack_limit_mb: 128,
        remove_end_blank: true,
        code_share: false,
        open_case_result: false,
        language_ids: vec![1],
        tag_ids: vec![],
    };
    assert!(problem::validate_problem(&request).is_ok());
    let mut invalid = request.clone();
    invalid.title = "x".repeat(129);
    assert!(problem::validate_problem(&invalid).is_err());
    let mut invalid = request.clone();
    invalid.display_id = Some("x".repeat(33));
    assert!(problem::validate_problem(&invalid).is_err());
    let mut invalid = request.clone();
    invalid.examples.push(problem::ProblemExampleDto {
        input: "x".repeat(65_537),
        output: String::new(),
    });
    assert!(problem::validate_problem(&invalid).is_err());
    let mut invalid = request;
    invalid.judge_mode = "interactive".into();
    assert!(problem::validate_problem(&invalid).is_err());
}

#[test]
fn problem_write_case_mode_defaults_and_rejects_unknown_values() {
    let mut json = serde_json::json!({
        "title": "Problem", "examples": [], "visibility": 1, "judge_mode": "default",
        "time_limit_ms": 1000, "memory_limit_mb": 512, "stack_limit_mb": 128,
        "remove_end_blank": true, "code_share": false, "open_case_result": false,
        "language_ids": [1], "tag_ids": []
    });
    let request: problem::ProblemWrite = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(
        request.judge_case_mode,
        rhenium_core::JudgeCaseMode::FailFast
    );
    json["judge_case_mode"] = serde_json::json!("all_cases");
    let request: problem::ProblemWrite = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(
        request.judge_case_mode,
        rhenium_core::JudgeCaseMode::AllCases
    );
    json["judge_case_mode"] = serde_json::json!("unknown");
    assert!(serde_json::from_value::<problem::ProblemWrite>(json).is_err());
}

#[test]
fn tag_validation_enforces_name_color_and_description_limits() {
    let valid = tag::TagWrite {
        name: " graphs ".into(),
        color: Some(" #aBc123 ".into()),
        description: Some(" category ".into()),
        is_enabled: true,
    };
    let normalized = tag::validate_tag(&valid).expect("valid tag");
    assert_eq!(normalized.0, "graphs");
    assert_eq!(normalized.1.as_deref(), Some("#aBc123"));
    assert_eq!(normalized.2.as_deref(), Some("category"));
    let mut empty_color = valid.clone();
    empty_color.color = Some("  ".into());
    assert_eq!(
        tag::validate_tag(&empty_color)
            .expect("empty color is omitted")
            .1,
        None
    );

    let mut invalid = valid.clone();
    invalid.name = "x".repeat(33);
    assert!(tag::validate_tag(&invalid).is_err());
    let mut invalid = valid.clone();
    invalid.name = "bad\0name".into();
    assert!(tag::validate_tag(&invalid).is_err());
    let mut invalid = valid.clone();
    invalid.color = Some("#12xz56".into());
    assert!(tag::validate_tag(&invalid).is_err());
    let mut invalid = valid;
    invalid.description = Some("x".repeat(129));
    assert!(tag::validate_tag(&invalid).is_err());
}

#[test]
fn problem_judge_version_changes_only_for_judging_fields() {
    let base = problem::ProblemWrite {
        display_id: Some("P_1".into()),
        title: "Problem".into(),
        description: None,
        input_desc: None,
        output_desc: None,
        examples: vec![],
        hint: None,
        visibility: 1,
        judge_mode: "default".into(),
        judge_case_mode: rhenium_core::JudgeCaseMode::FailFast,
        spj_code: None,
        spj_language: None,
        time_limit_ms: 1000,
        memory_limit_mb: 512,
        stack_limit_mb: 128,
        remove_end_blank: true,
        code_share: false,
        open_case_result: false,
        language_ids: vec![1, 2],
        tag_ids: vec![3],
    };
    let mut edited = base.clone();
    edited.title = "Renamed problem".into();
    edited.tag_ids = vec![5];
    assert!(!problem::judge_configuration_changed(&base, &edited));

    edited.language_ids.reverse();
    assert!(!problem::judge_configuration_changed(&base, &edited));
    edited.language_ids.push(2);
    assert!(!problem::judge_configuration_changed(&base, &edited));
    edited.language_ids = vec![1, 3];
    assert!(problem::judge_configuration_changed(&base, &edited));

    let mut edited = base.clone();
    edited.judge_case_mode = rhenium_core::JudgeCaseMode::AllCases;
    assert!(problem::judge_configuration_changed(&base, &edited));
    assert!(problem::validate_problem(&edited).is_ok());

    let mut edited = base.clone();
    edited.time_limit_ms += 1;
    assert!(problem::judge_configuration_changed(&base, &edited));
}

#[tokio::test]
async fn problem_routes_require_update_permission_and_omit_delete() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgresql://127.0.0.1/rhenium")
        .expect("lazy pool");
    #[derive(Clone)]
    struct RouteState(sqlx::PgPool);
    impl axum::extract::FromRef<RouteState> for sqlx::PgPool {
        fn from_ref(state: &RouteState) -> Self {
            state.0.clone()
        }
    }
    impl axum::extract::FromRef<RouteState> for rhenium_infra::cache::CacheClient {
        fn from_ref(_: &RouteState) -> Self {
            panic!("rejected requests must not extract the cache")
        }
    }
    let app = problem::admin_routes().with_state(RouteState(pool));
    for (method, session, expected) in [
        (Method::PUT, None, StatusCode::UNAUTHORIZED),
        (Method::PUT, Some(perm::PROBLEM_VIEW), StatusCode::FORBIDDEN),
        (
            Method::PUT,
            Some(perm::PROBLEM_UPDATE),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (
            Method::DELETE,
            Some(perm::PROBLEM_UPDATE_ALL),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
    ] {
        let mut request = Request::builder()
            .method(method)
            .uri("/problems/1")
            .body(Body::empty())
            .expect("request");
        request
            .extensions_mut()
            .insert(rhenium_core::RequestContext {
                trace_id: "test".into(),
                client_ip: None,
            });
        if let Some(permission) = session {
            request
                .extensions_mut()
                .insert(session_with(UserId::new(7).expect("id"), permission));
        }
        assert_eq!(
            app.clone()
                .oneshot(request)
                .await
                .expect("response")
                .status(),
            expected
        );
    }
}

#[derive(Clone)]
struct ProblemRouteState {
    pool: sqlx::PgPool,
    storage: rhenium_infra::storage::StoragePaths,
}

impl axum::extract::FromRef<ProblemRouteState> for sqlx::PgPool {
    fn from_ref(state: &ProblemRouteState) -> Self {
        state.pool.clone()
    }
}

impl axum::extract::FromRef<ProblemRouteState> for rhenium_infra::storage::StoragePaths {
    fn from_ref(state: &ProblemRouteState) -> Self {
        state.storage.clone()
    }
}

#[tokio::test]
async fn testcase_upload_routes_require_authenticated_permission() {
    let state = ProblemRouteState {
        pool: sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgresql://127.0.0.1/rhenium")
            .expect("lazy pool"),
        storage: rhenium_infra::storage::StoragePaths::new(std::env::temp_dir())
            .expect("storage paths"),
    };
    let app = rhenium_problem::testcase_upload_routes::<ProblemRouteState>().with_state(state);
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/admin/problems/1/testcases/upload?mode=append")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn problem_image_permission_accepts_create_and_update_prefix() {
    use rhenium_problem::upload::allow_problem_image_upload;
    let app = Router::new()
        .route(
            "/admin/uploads/problem",
            axum::routing::post(|| async { StatusCode::OK }),
        )
        .route_layer(middleware::from_fn(allow_problem_image_upload));
    for (permission, expected) in [
        (perm::PROBLEM_CREATE, StatusCode::OK),
        (perm::PROBLEM_UPDATE_ALL, StatusCode::OK),
        (perm::PROBLEM_VIEW, StatusCode::FORBIDDEN),
    ] {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/admin/uploads/problem")
            .body(Body::empty())
            .expect("request");
        request
            .extensions_mut()
            .insert(session_with(UserId::new(7).expect("id"), permission));
        assert_eq!(
            app.clone()
                .oneshot(request)
                .await
                .expect("response")
                .status(),
            expected
        );
    }
}

fn session_with(user_id: UserId, permission: &str) -> AuthSession {
    AuthSession {
        user_id,
        username: "test".into(),
        roles: vec![],
        perms: vec![permission.to_owned()],
        login_ip: None,
        login_at: None,
    }
}

#[tokio::test]
async fn image_storage_validates_writes_and_compensates() {
    use rhenium_infra::storage::{StoragePaths, UploadCategory};
    use rhenium_problem::upload::{remove_problem_image, store_problem_image};

    let directory = std::env::temp_dir().join(format!("rhenium-image-{}", uuid::Uuid::new_v4()));
    let storage = StoragePaths::new(directory.clone()).expect("storage");
    let png = b"\x89PNG\r\n\x1a\n";
    assert!(
        store_problem_image(&storage, "../bad.png", Some("image/png"), png)
            .await
            .is_err()
    );
    assert!(
        store_problem_image(&storage, "bad.png", Some("image/jpeg"), png)
            .await
            .is_err()
    );
    let uploaded = store_problem_image(&storage, "statement.png", Some("image/png"), png)
        .await
        .expect("valid PNG");
    let stem = uploaded
        .filename
        .strip_suffix(".png")
        .expect("PNG extension");
    assert!(uuid::Uuid::parse_str(stem).is_ok());
    assert_eq!(
        uploaded.url,
        format!("/api/uploads/problem/{}", uploaded.filename)
    );
    let path = storage
        .upload_dir(UploadCategory::Problem)
        .join(&uploaded.filename);
    assert_eq!(tokio::fs::read(&path).await.expect("image"), png);
    remove_problem_image(&storage, &uploaded.filename).await;
    assert!(!tokio::fs::try_exists(&path).await.expect("path lookup"));
    tokio::fs::remove_dir_all(directory).await.expect("cleanup");
}
