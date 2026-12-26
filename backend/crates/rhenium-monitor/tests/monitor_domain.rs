#![cfg(test)]

use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{Request, StatusCode},
};
use rhenium_auth::{perm, AuthSession};
use rhenium_core::UserId;
use rhenium_infra::db::PgPool;
use rhenium_monitor::{
    errors::{dto::ResolveErrorLogBatchRequest, validation::normalize_batch},
    overview::service::today_window,
    system::service::{judger_label, parse_judger_metrics, parse_redis_info},
};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use time::OffsetDateTime;
use tower::ServiceExt;

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    rhenium_monitor::system::service::handler,
    rhenium_monitor::overview::service::handler,
    rhenium_monitor::stuck::service::handler,
    rhenium_monitor::errors::service::list_handler,
    rhenium_monitor::errors::service::detail_handler,
    rhenium_monitor::errors::resolve::resolve_handler,
    rhenium_monitor::errors::resolve::batch_resolve_handler,
    rhenium_monitor::operation_logs::service::handler
))]
struct MonitorApi;

#[test]
fn all_monitor_operations_have_distinct_nonempty_ids() {
    use utoipa::OpenApi;
    let api = serde_json::to_value(MonitorApi::openapi()).unwrap();
    let mut operation_ids = std::collections::HashSet::new();
    for path in api["paths"].as_object().unwrap().values() {
        for operation in path.as_object().unwrap().values() {
            let id = operation["operationId"].as_str().unwrap();
            assert!(!id.trim().is_empty());
            assert!(operation_ids.insert(id), "duplicate operationId {id}");
        }
    }
    assert_eq!(operation_ids.len(), 8);
    assert_eq!(
        operation_ids,
        std::collections::HashSet::from([
            "monitor_system_health",
            "monitor_overview",
            "monitor_stuck_submissions",
            "monitor_operation_logs",
            "monitor_list_errors",
            "monitor_error_detail",
            "monitor_resolve_error",
            "monitor_resolve_error_batch",
        ])
    );
}

#[test]
fn all_eight_operations_publish_auth_security_metadata() {
    use utoipa::OpenApi;
    let api = serde_json::to_value(MonitorApi::openapi()).unwrap();
    let paths = api["paths"].as_object().unwrap();
    assert_eq!(paths.len(), 8);
    for path in paths.values() {
        for operation in path.as_object().unwrap().values() {
            assert_eq!(
                operation["security"],
                serde_json::json!([{"bearer_auth":[]},{"cookie_auth":[]}])
            );
        }
    }
}

#[derive(Clone)]
struct TestState {
    pool: PgPool,
    extracted: Arc<AtomicUsize>,
}
impl FromRef<TestState> for PgPool {
    fn from_ref(state: &TestState) -> Self {
        state.extracted.fetch_add(1, Ordering::Relaxed);
        state.pool.clone()
    }
}

fn actor(manage: bool) -> AuthSession {
    let mut perms = vec![perm::MONITOR_VIEW.to_owned()];
    if manage {
        perms.push(perm::MONITOR_MANAGE.to_owned());
    }
    AuthSession {
        user_id: UserId::new(1).unwrap(),
        username: "admin".to_owned(),
        roles: vec![],
        perms,
        login_ip: None,
        login_at: None,
    }
}

fn state() -> TestState {
    // Lazy construction never opens a PostgreSQL connection.
    TestState {
        pool: sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgresql://unused:unused@127.0.0.1:1/unused")
            .unwrap(),
        extracted: Arc::new(AtomicUsize::new(0)),
    }
}

#[tokio::test]
async fn writes_reject_viewers_before_pool_extraction() {
    for (method, path, body) in [
        ("PATCH", "/errors/1/resolve", r#"{"is_resolved":true}"#),
        ("POST", "/errors/resolve-batch", r#"{"ids":[1]}"#),
    ] {
        let state = state();
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        request.extensions_mut().insert(actor(false));
        let response = rhenium_monitor::errors::routes::<TestState>()
            .with_state(state.clone())
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(state.extracted.load(Ordering::Relaxed), 0);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
            "PERM_FORBIDDEN"
        );
    }
}

#[tokio::test]
async fn batch_scope_validation_returns_400_without_database_io() {
    for body in [
        r#"{}"#,
        r#"{"ids":[1],"service":"api"}"#,
        r#"{"service":" "}"#,
        r#"{"ids":[0]}"#,
    ] {
        let state = state();
        let mut request = Request::builder()
            .method("POST")
            .uri("/errors/resolve-batch")
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        request.extensions_mut().insert(actor(true));
        let response = rhenium_monitor::errors::routes::<TestState>()
            .with_state(state)
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
            "VALIDATION_FAILED"
        );
    }
}

#[tokio::test]
async fn error_read_queries_reject_invalid_filters_without_database_io() {
    for path in [
        "/errors?size=0",
        "/errors?size=101",
        "/errors?cursor=-1",
        "/errors?service=unknown",
        "/errors?level=INFO",
        "/errors?trace_id=%20",
        "/errors?size=bad",
        "/errors/0",
        "/errors/not-a-number",
        "/errors/9223372036854775808",
    ] {
        let state = state();
        let mut request = Request::builder().uri(path).body(Body::empty()).unwrap();
        request.extensions_mut().insert(actor(false));
        let response = rhenium_monitor::errors::routes::<TestState>()
            .with_state(state)
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
            "VALIDATION_FAILED"
        );
    }
}

#[tokio::test]
async fn anonymous_write_is_unauthorized_before_pool_extraction() {
    let state = state();
    let response = rhenium_monitor::errors::routes::<TestState>()
        .with_state(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/errors/resolve-batch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(state.extracted.load(Ordering::Relaxed), 0);
}

#[test]
fn batch_ids_are_deduplicated_and_filters_trimmed() {
    let request: ResolveErrorLogBatchRequest =
        serde_json::from_value(serde_json::json!({"ids":[2,1,1]})).unwrap();
    assert_eq!(normalize_batch(request).unwrap().ids, Some(vec![1, 2]));
    let request = serde_json::from_value(
        serde_json::json!({"error_code":"  INTERNAL_ERROR  ","before":"2026-12-14T00:00:00Z"}),
    )
    .unwrap();
    assert_eq!(
        normalize_batch(request).unwrap().error_code.as_deref(),
        Some("INTERNAL_ERROR")
    );
}

#[test]
fn batch_ids_enforce_bounds_after_deduplication() {
    let payload = |ids: Vec<i64>| serde_json::from_value(serde_json::json!({"ids":ids})).unwrap();
    assert!(normalize_batch(payload(vec![])).is_err());
    assert!(normalize_batch(payload((1..=500).collect())).is_ok());
    assert!(normalize_batch(payload((1..=501).collect())).is_err());
    assert!(normalize_batch(payload(vec![1; 501])).is_ok());
    assert!(normalize_batch(payload(vec![-1])).is_err());
}

#[tokio::test]
async fn invalid_judger_url_degrades_and_returns_sanitized_error() {
    let runtime = rhenium_monitor::MonitorRuntime::new(vec![]).unwrap();
    let node =
        rhenium_monitor::system::service::probe_judger(&runtime, "file:///private/path/password")
            .await;
    assert!(!node.reachable);
    let encoded = serde_json::to_string(&node).unwrap();
    assert!(!encoded.contains("private"));
    assert!(!encoded.contains("password"));
}

#[test]
fn today_windows_cross_midnight_in_both_offset_directions() {
    let now = OffsetDateTime::parse(
        "2026-12-14T23:30:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let (start, end) = today_window(now, 480).unwrap();
    assert_eq!(
        start.unix_timestamp(),
        OffsetDateTime::parse(
            "2026-12-14T16:00:00Z",
            &time::format_description::well_known::Rfc3339
        )
        .unwrap()
        .unix_timestamp()
    );
    assert_eq!((end - start).whole_hours(), 24);
    let (negative, _) = today_window(now, -720).unwrap();
    assert_eq!(negative.hour(), 12);
    assert!(today_window(now, 841).is_err());
    assert!(today_window(now, -721).is_err());
}

#[test]
fn probe_parsers_ignore_unknown_fields_and_sensitive_text() {
    let redis = parse_redis_info("# Server\r\nredis_version:7.2\r\nuptime_in_seconds:42\r\nused_memory:bad\r\nconnected_clients:3\r\nmaxmemory:0\r\n");
    assert_eq!(redis.uptime_secs, Some(42));
    assert_eq!(redis.connected_clients, Some(3));
    assert_eq!(redis.used_memory_bytes, None);
    let (permits, extra) = parse_judger_metrics(
        &serde_json::json!({"available_sandbox_permits":4,"cpu_percent":1.5,"password":"secret","memory_used_mb":"invalid"}),
    );
    assert_eq!(permits, Some(4));
    assert_eq!(extra, serde_json::json!({"cpu_percent":1.5}));
    assert_eq!(
        judger_label("http://user:secret@node.local:8080/internal?token=secret"),
        "node.local:8080"
    );
}

#[test]
fn get_filter_parameters_are_declared_in_query() {
    use utoipa::OpenApi;
    let api = serde_json::to_value(MonitorApi::openapi()).unwrap();
    for path in ["overview", "stuck-submissions", "errors", "operation-logs"] {
        let operation = &api["paths"][format!("/api/admin/monitor/{path}")]["get"];
        let parameters = operation["parameters"].as_array().unwrap();
        assert!(!parameters.is_empty());
        for parameter in parameters {
            if parameter["name"] != "id" {
                assert_eq!(parameter["in"], "query", "{path} {parameter}");
            }
        }
    }
    assert!(
        api["paths"]["/api/admin/monitor/errors/{id}/resolve"]["patch"]["responses"]["404"]
            .is_object()
    );
}

#[test]
fn judger_metrics_accept_flat_and_api_response_payloads() {
    let payload = serde_json::json!({
        "available_sandbox_permits": 6, "max_concurrency": 8, "active_tasks": 2,
        "uptime_secs": 120, "memory_used_mb": 42.5, "cpu_percent": 1.5,
        "go_judge_reachable": true, "token": "secret"
    });
    let expected = serde_json::json!({
        "max_concurrency": 8, "active_tasks": 2, "uptime_secs": 120,
        "memory_used_mb": 42.5, "cpu_percent": 1.5, "go_judge_reachable": true
    });
    for value in [
        payload.clone(),
        serde_json::json!({"code": 0, "message": "ok", "data": payload, "available_sandbox_permits": 99}),
    ] {
        let (permits, extra) = parse_judger_metrics(&value);
        assert_eq!(permits, Some(6));
        assert_eq!(extra, expected);
    }
    for data in [
        serde_json::Value::Null,
        serde_json::json!([]),
        serde_json::json!("bad"),
    ] {
        let (permits, extra) = parse_judger_metrics(&serde_json::json!({
            "data": data, "available_sandbox_permits": 0, "active_tasks": "bad",
            "go_judge_reachable": false
        }));
        assert_eq!(permits, Some(0));
        assert_eq!(extra, serde_json::json!({"go_judge_reachable": false}));
    }
    assert_eq!(
        parse_judger_metrics(&serde_json::json!({
            "data": {"active_tasks": "bad", "go_judge_reachable": "true"}
        })),
        (None, serde_json::json!({}))
    );
}

#[tokio::test]
async fn invalid_resolve_paths_return_validation_envelope_without_database_io() {
    for path in [
        "/errors/no-id/resolve",
        "/errors/9223372036854775808/resolve",
    ] {
        let state = state();
        let mut request = Request::builder()
            .method("PATCH")
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(r#"{"is_resolved":true}"#))
            .unwrap();
        request.extensions_mut().insert(actor(true));
        let response = rhenium_monitor::errors::routes::<TestState>()
            .with_state(state)
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
            "VALIDATION_FAILED"
        );
    }
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn operation_logs_include_nickname_when_actor_exists(pool: PgPool) -> sqlx::Result<()> {
    use rhenium_monitor::operation_logs::service::{list, OperationLogQuery};

    sqlx::query(
        "INSERT INTO user_account (id, username, nickname, password_hash)
         VALUES (101, 'audit_actor', 'Audit nickname', 'fixture')",
    )
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO operation_log (user_id, op_type) VALUES (101, 'UPDATE'), (102, 'UPDATE')",
    )
    .execute(&pool)
    .await?;
    let page = list(
        &pool,
        &actor(false),
        OperationLogQuery {
            cursor: None,
            size: None,
            user_id: None,
            op_type: None,
            target_type: None,
            target_id: None,
            is_success: None,
        },
    )
    .await
    .expect("audit listing succeeds with a missing user row");
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].user_id.get(), 102);
    assert_eq!(page.items[0].username, None);
    assert_eq!(page.items[0].nickname, None);
    assert_eq!(page.items[1].user_id.get(), 101);
    assert_eq!(page.items[1].username.as_deref(), Some("audit_actor"));
    assert_eq!(page.items[1].nickname.as_deref(), Some("Audit nickname"));
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn operation_log_labels_enforce_clarification_privacy(pool: PgPool) -> sqlx::Result<()> {
    use rhenium_monitor::operation_logs::service::{list, OperationLogQuery};

    sqlx::raw_sql(
        r#"INSERT INTO contest (id, creator_id, title, start_time, end_time)
         VALUES (10, 2, 'Final', NOW(), NOW() + INTERVAL '1 hour'),
                (11, 5, 'Other contest', NOW(), NOW() + INTERVAL '1 hour');
         INSERT INTO contest_collaborator (contest_id, user_id) VALUES (10, 3), (11, 4);
         INSERT INTO contest_clarification_thread (id, contest_id, user_id, title)
         VALUES (20, 10, 6, 'Private title');
         INSERT INTO problem (id, title, display_id) VALUES (30, 'Sorting', 'A001');
         INSERT INTO problem_case (id, problem_id, input_file, output_file, sort_order)
         VALUES (40, 30, '1.in', '1.out', 1);
         INSERT INTO operation_log (id, user_id, op_type, target_type, target_id, detail)
         VALUES (301, 6, 'UPDATE', 'CONTEST_CLARIFICATION', 20, '{"status":2}'),
                (302, 6, 'UPDATE', 'CONTEST_CLARIFICATION', 21, '{"status":2}'),
                (303, 6, 'REJUDGE', 'contest_problem', 10, '{"scope":{"problem_id":30}}'),
                (304, 6, 'UPDATE', 'problem_case', 40, NULL);"#,
    )
    .execute(&pool)
    .await?;
    let query = || OperationLogQuery {
        cursor: None,
        size: None,
        user_id: None,
        op_type: None,
        target_type: None,
        target_id: None,
        is_success: None,
    };
    for (id, permission, expected) in [
        (1, None, "比赛答疑 #20"),
        (2, None, "比赛答疑 #20 Private title"),
        (3, None, "比赛答疑 #20 Private title"),
        (4, None, "比赛答疑 #20"),
        (6, None, "比赛答疑 #20"),
        (
            1,
            Some(perm::CONTEST_VIEW_ALL),
            "比赛答疑 #20 Private title",
        ),
        (
            1,
            Some(perm::CONTEST_UPDATE_ALL),
            "比赛答疑 #20 Private title",
        ),
    ] {
        let mut viewer = actor(false);
        viewer.user_id = UserId::new(id).unwrap();
        viewer.perms.extend(permission.map(ToString::to_string));
        let page = list(&pool, &viewer, query()).await.unwrap();
        let labels: Vec<_> = page
            .items
            .iter()
            .map(|row| row.target_label.as_deref())
            .collect();
        assert_eq!(
            labels,
            [
                Some("测试点 #2（题目 #A001 Sorting）"),
                Some("比赛 #10 Final · 题目 #A001 Sorting"),
                Some("比赛答疑 #21"),
                Some(expected),
            ]
        );
    }
    Ok(())
}
