use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{Method, Request},
    middleware, Extension, Router,
};
use rhenium_auth::{require_auth_middleware, AuthSession, SessionStore};
use rhenium_core::{InternalJudgeTask, RequestContext, UserId, UtcDateTime};
use rhenium_infra::{
    cache::CacheClient,
    config::SubmissionConfig,
    error_log::SystemErrorLogger,
    mq::{topology, MqClient, MqConfig, MqConsumer},
    storage::StoragePaths,
};
use rhenium_problem::testcase::export_zip;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{path::Path, time::Duration};
use tower::ServiceExt;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, FromRef)]
struct State {
    pool: PgPool,
    cache: CacheClient,
    storage: StoragePaths,
    mq: MqClient,
    errors: SystemErrorLogger,
    submission: SubmissionConfig,
}

impl State {
    fn router(&self, sessions: SessionStore) -> Router {
        Router::new()
            .nest("/api/admin", rhenium_problem::admin_routes())
            .nest("/api/admin", rhenium_submission::admin_routes())
            .nest("/api", rhenium_problem::testcase_upload_routes())
            .nest(
                "/api",
                rhenium_submission::submission_authenticated_routes(),
            )
            .route_layer(middleware::from_fn_with_state(
                sessions,
                require_auth_middleware,
            ))
            .layer(Extension(RequestContext {
                trace_id: "part3-testcase-reorder".to_owned(),
                client_ip: None,
            }))
            .with_state(self.clone())
    }
}

async fn account(
    pool: &PgPool,
    store: &SessionStore,
    name: &str,
    role: &str,
) -> TestResult<(UserId, String)> {
    let user_id = sqlx::query_scalar(
        "INSERT INTO user_account(username,password_hash,nickname,password_initialized)
         VALUES ($1,'test fixture',$1,TRUE) RETURNING id",
    )
    .bind(name)
    .fetch_one(pool)
    .await?;
    let assigned = sqlx::query(
        "INSERT INTO user_role (user_id, role_id) SELECT $1,id FROM role WHERE code=$2",
    )
    .bind(user_id)
    .bind(role)
    .execute(pool)
    .await?;
    assert_eq!(assigned.rows_affected(), 1);
    let epoch = store.authoritative_user_epoch(user_id).await?;
    let session = store
        .issue_with_epoch(
            &AuthSession {
                user_id,
                username: name.to_owned(),
                roles: vec![role.to_owned()],
                perms: Vec::new(),
                login_ip: None,
                login_at: None,
            },
            epoch,
        )
        .await?;
    Ok((user_id, session.token))
}

async fn problem(pool: &PgPool, owner: UserId) -> TestResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO problem(title,created_by) VALUES ('Reorder fixture',$1) RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await?)
}

async fn request(
    router: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    content_type: &str,
    body: Vec<u8>,
    status: u16,
) -> TestResult<Value> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", content_type);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body))?)
        .await?;
    let actual = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await?;
    assert_eq!(
        actual,
        status,
        "{path}: {}",
        String::from_utf8_lossy(&bytes)
    );
    if status == 422 {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

async fn reorder(
    router: &Router,
    problem: i64,
    token: Option<&str>,
    body: Value,
    status: u16,
) -> TestResult<Value> {
    request(
        router,
        Method::PUT,
        &format!("/api/admin/problems/{problem}/testcases/reorder"),
        token,
        "application/json",
        serde_json::to_vec(&body)?,
        status,
    )
    .await
}

fn fixture_zip(root: &Path, stems: &[&str]) -> TestResult<Vec<u8>> {
    let mut names = Vec::new();
    for stem in stems {
        for (suffix, bytes) in [
            ("in", format!("{stem}\n")),
            ("out", format!("结果 {stem}\n")),
        ] {
            let name = format!("{stem}.{suffix}");
            std::fs::write(root.join(&name), bytes)?;
            names.push(name);
        }
    }
    Ok(export_zip(root, names)?)
}

async fn upload(router: &Router, problem: i64, token: &str, mode: &str, zip: &[u8]) -> TestResult {
    let mut body = b"--part3-zip\r\nContent-Disposition: form-data; name=\"file\"; filename=\"cases.zip\"\r\nContent-Type: application/zip\r\n\r\n".to_vec();
    body.extend_from_slice(zip);
    body.extend_from_slice(b"\r\n--part3-zip--\r\n");
    let response = request(
        router,
        Method::POST,
        &format!("/api/admin/problems/{problem}/testcases/upload?mode={mode}"),
        Some(token),
        "multipart/form-data; boundary=part3-zip",
        body,
        200,
    )
    .await?;
    assert_eq!(response["code"], "OK");
    Ok(())
}

async fn cases(pool: &PgPool, problem: i64) -> TestResult<Vec<(i64, String, i32)>> {
    Ok(sqlx::query_as("SELECT id, input_file, sort_order FROM problem_case WHERE problem_id=$1 ORDER BY sort_order, id")
        .bind(problem).fetch_all(pool).await?)
}

fn names_and_order(rows: &[(i64, String, i32)]) -> Vec<(&str, i32)> {
    rows.iter()
        .map(|(_, input, order)| (input.as_str(), *order))
        .collect()
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    cases: Vec<Value>,
    version: i64,
    epoch: (i64, UtcDateTime),
    operations: Vec<Value>,
}

async fn snapshot(pool: &PgPool, problem: i64) -> TestResult<Snapshot> {
    let cases = sqlx::query_scalar(
        "SELECT to_jsonb(pc) FROM problem_case pc WHERE problem_id=$1 ORDER BY sort_order, id",
    )
    .bind(problem)
    .fetch_all(pool)
    .await?;
    let version = sqlx::query_scalar("SELECT judge_version FROM problem WHERE id=$1")
        .bind(problem)
        .fetch_one(pool)
        .await?;
    let epoch = sqlx::query_as(
        "SELECT version, updated_at FROM cache_epoch WHERE scope='problem_display' AND entity_id=$1",
    )
    .bind(problem)
    .fetch_one(pool)
    .await?;
    let operations = sqlx::query_scalar("SELECT to_jsonb(op) FROM operation_log op ORDER BY id")
        .fetch_all(pool)
        .await?;
    Ok(Snapshot {
        cases,
        version,
        epoch,
        operations,
    })
}

async fn next_task(consumer: &mut MqConsumer) -> TestResult<InternalJudgeTask> {
    let delivery = tokio::time::timeout(Duration::from_secs(10), consumer.next_delivery())
        .await?
        .ok_or("judge task consumer closed")??;
    let task = MqClient::deserialize(&delivery.data).await?;
    consumer.ack(delivery.delivery_tag).await?;
    Ok(task)
}

async fn submit(router: &Router, token: &str, problem: i64, language: i64) -> TestResult<i64> {
    let body =
        json!({"problem_id": problem, "language_id": language, "code": "int main() { return 0; }"});
    let response = request(
        router,
        Method::POST,
        "/api/submissions",
        Some(token),
        "application/json",
        serde_json::to_vec(&body)?,
        200,
    )
    .await?;
    assert_eq!(response["code"], "OK");
    response["data"]["submit_id"]
        .as_i64()
        .ok_or_else(|| "missing submission ID".into())
}

fn assert_task(
    task: &InternalJudgeTask,
    submission: i64,
    version: i64,
    expected: [(i64, &str, i32); 2],
) {
    assert_eq!(task.submit_id.get(), submission);
    assert_eq!(task.problem_judge_version, version);
    let cases: Vec<_> = task
        .cases
        .iter()
        .map(|case| (case.case_id, case.input_file.as_str(), case.seq))
        .collect();
    assert_eq!(cases, expected);
}

#[tokio::test]
#[ignore = "requires isolated migrated PostgreSQL, empty Redis/RabbitMQ and temporary storage via RHENIUM_PART3_* variables"]
async fn zip_reorder_rollback_authorization_and_judge_task_order() -> TestResult {
    let pool = PgPool::connect(&std::env::var("RHENIUM_PART3_PG_URL")?).await?;
    let redis = redis::Client::open(std::env::var("RHENIUM_PART3_REDIS_URL")?)?;
    let cache = CacheClient::new(redis::aio::ConnectionManager::new(redis).await?);
    let redis_keys: i64 = redis::cmd("DBSIZE")
        .query_async(&mut cache.redis_conn())
        .await?;
    let accounts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_account")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        (redis_keys, accounts),
        (0, 0),
        "use isolated fixture services"
    );
    let mq = MqClient::connect(&MqConfig {
        amqp_url: std::env::var("RHENIUM_PART3_AMQP_URL")?,
        ..MqConfig::default()
    })
    .await?;
    let mut consumer = mq
        .consume(topology::JUDGE_TASK_QUEUE, "part3-reorder")
        .await?;
    let root = std::path::PathBuf::from(
        std::env::var_os("RHENIUM_PART3_TEST_TMP").ok_or("missing temporary directory")?,
    );
    let zip_source = root.join("zip-source");
    tokio::fs::create_dir(&zip_source).await?;
    let storage = StoragePaths::new(root.join("storage"))?;
    let (errors, worker) = SystemErrorLogger::spawn(pool.clone());
    let state = State {
        pool: pool.clone(),
        cache: cache.clone(),
        storage: storage.clone(),
        mq,
        errors,
        submission: SubmissionConfig {
            cooldown_secs: 0,
            ..SubmissionConfig::default()
        },
    };
    let sessions = SessionStore::new(cache).with_epoch_pool(pool.clone());
    let router = state.router(sessions.clone());
    let (owner_id, owner) = account(&pool, &sessions, "p3_owner", "teacher").await?;
    let (_, non_owner) = account(&pool, &sessions, "p3_non_owner", "teacher").await?;
    let (_, collaborator) = account(&pool, &sessions, "p3_collaborator", "collaborator").await?;
    let (_, admin) = account(&pool, &sessions, "p3_admin", "sysadmin").await?;
    let target = problem(&pool, owner_id).await?;
    let other = problem(&pool, owner_id).await?;

    let existing_zip = fixture_zip(&zip_source, &["old"])?;
    let numbered_zip = fixture_zip(&zip_source, &["10", "2", "1"])?;
    upload(&router, target, &owner, "append", &existing_zip).await?;
    upload(&router, target, &owner, "replace", &numbered_zip).await?;
    upload(&router, other, &owner, "replace", &existing_zip).await?;
    upload(&router, other, &owner, "append", &numbered_zip).await?;
    let imported = cases(&pool, target).await?;
    let appended = cases(&pool, other).await?;
    assert_eq!(
        names_and_order(&imported),
        [("1.in", 0), ("2.in", 1), ("10.in", 2)]
    );
    assert_eq!(
        names_and_order(&appended),
        [("old.in", 0), ("1.in", 1), ("2.in", 2), ("10.in", 3)]
    );
    let (first, second, third) = (imported[0].0, imported[1].0, imported[2].0);
    let foreign = appended[0].0;

    let language: i64 =
        sqlx::query_scalar("SELECT id FROM language WHERE is_enabled ORDER BY id LIMIT 1")
            .fetch_one(&pool)
            .await?;
    sqlx::query("INSERT INTO problem_language (problem_id, language_id) VALUES ($1, $2)")
        .bind(target)
        .bind(language)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE problem_case SET is_enabled=FALSE WHERE id=$1")
        .bind(second)
        .execute(&pool)
        .await?;
    let before = snapshot(&pool, target).await?;
    let original_submission = submit(&router, &owner, target, language).await?;
    assert_task(
        &next_task(&mut consumer).await?,
        original_submission,
        before.version,
        [(first, "1.in", 1), (third, "10.in", 2)],
    );

    let permutation = json!({"case_ids": [third, second, first]});
    let response = reorder(&router, target, Some(&owner), permutation.clone(), 200).await?;
    let after = snapshot(&pool, target).await?;
    assert_eq!(after.version, before.version + 1);
    assert_eq!(after.epoch.0, before.epoch.0 + 1);
    assert_eq!(after.operations.len(), before.operations.len() + 1);
    assert!(after.operations.starts_with(&before.operations));
    let audit = after.operations.last().ok_or("missing audit record")?;
    assert_eq!(audit["user_id"], owner_id.get());
    assert_eq!(audit["op_type"], "UPDATE");
    assert_eq!(audit["target_type"], "problem");
    assert_eq!(audit["target_id"], target);
    assert_eq!(audit["summary"], "调整测试点顺序");
    assert_eq!(audit["detail"], json!({"count": 3}));
    assert_eq!(response["code"], "OK");
    let returned = response["data"].as_array().ok_or("missing rows")?;
    assert_eq!(returned.len(), 3);
    assert_eq!(after.cases.len(), 3);
    let directory = storage.problem_testcase_dir(target.try_into()?);
    for (position, (row, (id, stem))) in returned
        .iter()
        .zip([(third, "10"), (second, "2"), (first, "1")])
        .enumerate()
    {
        let input = format!("{stem}.in");
        let output = format!("{stem}.out");
        assert_eq!(row["id"], id);
        assert_eq!(row["sort_order"], position);
        assert_eq!(after.cases[position]["id"], id);
        assert_eq!(after.cases[position]["sort_order"], position);
        assert_eq!(row["is_enabled"], id != second);
        assert_eq!(row["input_file"], input);
        assert_eq!(row["output_file"], output);
        assert_eq!(
            row["input_size_bytes"],
            tokio::fs::metadata(directory.join(input)).await?.len()
        );
        assert_eq!(
            row["output_size_bytes"],
            tokio::fs::metadata(directory.join(output)).await?.len()
        );
    }

    for invalid in [
        vec![],
        vec![first, first, third],
        vec![first, second],
        vec![first, second, foreign],
        vec![first, second, third, foreign],
        vec![first, second, 0],
        vec![first, second, -1],
    ] {
        let body = json!({"case_ids": invalid});
        let response = reorder(&router, target, Some(&owner), body, 400).await?;
        assert_eq!(response["code"], "PROBLEM_TESTCASE_INVALID");
        assert_eq!(snapshot(&pool, target).await?, after);
    }
    let unknown_field = json!({"case_ids": [first, second, third], "unexpected": true});
    reorder(&router, target, Some(&owner), unknown_field, 422).await?;
    for (id, token, status, code) in [
        (target, None, 401, "AUTH_UNAUTHORIZED"),
        (target, Some(collaborator.as_str()), 403, "PERM_FORBIDDEN"),
        (
            target,
            Some(non_owner.as_str()),
            403,
            "PERM_RESOURCE_OWNERSHIP_REQUIRED",
        ),
        (i64::MAX, Some(owner.as_str()), 404, "PROBLEM_NOT_FOUND"),
        (0, Some(owner.as_str()), 404, "PROBLEM_NOT_FOUND"),
    ] {
        let response = reorder(&router, id, token, permutation.clone(), status).await?;
        assert_eq!(response["code"], code);
        assert_eq!(snapshot(&pool, target).await?, after);
    }

    tokio::fs::remove_file(directory.join("2.out")).await?;
    let new_order = json!({"case_ids": [first, third, second]});
    let failure = reorder(&router, target, Some(&owner), new_order, 404).await?;
    assert_eq!(failure["code"], "FILE_NOT_FOUND");
    assert_eq!(snapshot(&pool, target).await?, after);
    tokio::fs::write(directory.join("2.out"), "结果 2\n").await?;

    let ordered = [(third, "10.in", 1), (first, "1.in", 2)];
    let submission = submit(&router, &owner, target, language).await?;
    assert_task(
        &next_task(&mut consumer).await?,
        submission,
        after.version,
        ordered,
    );
    let body = json!({"scope": "submission", "submit_id": original_submission});
    let rejudge = request(
        &router,
        Method::POST,
        "/api/admin/rejudge",
        Some(&admin),
        "application/json",
        serde_json::to_vec(&body)?,
        200,
    )
    .await?;
    assert_eq!(
        rejudge["data"],
        json!({"total_count": 1, "failed_count": 0})
    );
    assert_task(
        &next_task(&mut consumer).await?,
        original_submission,
        after.version,
        ordered,
    );

    drop(router);
    drop(state);
    worker.shutdown(Duration::from_secs(2)).await;
    pool.close().await;
    Ok(())
}
