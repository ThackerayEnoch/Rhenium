use super::{isolated, support::*, *};
use reqwest::Method;

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn cached_and_bypass_nodes_preserve_problem_ownership_and_upload_permissions() -> TestResult {
    isolated::run_review(|fixture| Box::pin(ownership_and_uploads(fixture)))
}

async fn ownership_and_uploads(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start_with_modes(fixture, 900, [false, true]).await?;
    let store = session_store(fixture).await?;
    let permissions = ["problem:update", "problem:testcase:manage"];
    let owner_id = nodes.user("managed_problem_owner", &permissions).await?;
    let other_id = nodes.user("managed_problem_other", &permissions).await?;
    let owner = client_for(&token(&store, owner_id).await?)?;
    let other = client_for(&token(&store, other_id).await?)?;
    let language: i64 =
        sqlx::query_scalar("SELECT id FROM language WHERE is_enabled ORDER BY id LIMIT 1")
            .fetch_one(&nodes.db)
            .await?;
    for base in [&nodes.a, &nodes.b] {
        let problem: i64 = sqlx::query_scalar(
            "INSERT INTO problem(title,created_by) VALUES('Before',$1) RETURNING id",
        )
        .bind(owner_id)
        .fetch_one(&nodes.db)
        .await?;
        let path = format!("/admin/problems/{problem}");
        let body = json!({
            "title":"After","examples":[],"visibility":1,"judge_mode":"default",
            "time_limit_ms":1000,"memory_limit_mb":512,"stack_limit_mb":128,
            "remove_end_blank":true,"code_share":false,"open_case_result":false,
            "language_ids":[language],"tag_ids":[]
        });
        expect(
            request(&other, Method::PUT, base, &path).json(&body),
            403,
            "PERM_RESOURCE_OWNERSHIP_REQUIRED",
        )
        .await?;
        let edited = expect(
            request(&owner, Method::PUT, base, &path).json(&body),
            200,
            "OK",
        )
        .await?;
        assert_eq!(edited["title"], "After");
        let cases = format!("{path}/testcases");
        expect(
            request(&other, Method::GET, base, &cases),
            403,
            "PERM_RESOURCE_OWNERSHIP_REQUIRED",
        )
        .await?;
        let testcase =
            json!({"input_content":"1\n","output_content":"1\n","sort_order":0,"is_enabled":true});
        expect(
            request(&other, Method::POST, base, &cases).json(&testcase),
            403,
            "PERM_RESOURCE_OWNERSHIP_REQUIRED",
        )
        .await?;
        expect(
            request(&owner, Method::POST, base, &cases).json(&testcase),
            201,
            "OK",
        )
        .await?;
        let listed = expect(request(&owner, Method::GET, base, &cases), 200, "OK").await?;
        assert_eq!(listed.as_array().map(Vec::len), Some(1));
    }
    let plain_id = nodes.user("upload_plain", &[]).await?;
    let plain = client_for(&token(&store, plain_id).await?)?;
    for (name, permission) in [
        ("site", "system_config:update"),
        ("problem", "problem:update:all"),
        ("contest", "contest:update:all"),
    ] {
        let user = nodes.user(&format!("upload_{name}"), &[permission]).await?;
        let authorized = client_for(&token(&store, user).await?)?;
        let path = format!("/admin/uploads/{name}");
        for base in [&nodes.a, &nodes.b] {
            expect(image_request(&plain, base, &path), 403, "PERM_FORBIDDEN").await?;
            let uploaded = expect(image_request(&authorized, base, &path), 201, "OK").await?;
            let filename = uploaded["filename"].as_str().ok_or("missing file name")?;
            let stored = authorized
                .get(format!("{base}/api/uploads/{name}/{filename}"))
                .send()
                .await?;
            assert_eq!(stored.status(), StatusCode::OK);
            assert_eq!(stored.bytes().await?.as_ref(), PNG);
        }
    }
    let avatar = expect(
        image_request(&plain, &nodes.b, "/users/me/avatar"),
        200,
        "OK",
    )
    .await?;
    let profile = expect(
        request(&plain, Method::GET, &nodes.a, "/users/me"),
        200,
        "OK",
    )
    .await?;
    assert_eq!(profile["avatar_url"], avatar["url"]);
    Ok(())
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

fn image_request(client: &Client, base: &str, path: &str) -> reqwest::RequestBuilder {
    let mut body = b"--rhenium-fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"fixture.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
    body.extend(PNG);
    body.extend(b"\r\n--rhenium-fixture--\r\n");
    request(client, Method::POST, base, path)
        .header(
            header::CONTENT_TYPE,
            "multipart/form-data; boundary=rhenium-fixture",
        )
        .body(body)
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn first_password_preserves_session_and_regular_change_revokes_it() -> TestResult {
    isolated::run_review(|fixture| Box::pin(password_session_lifecycle(fixture)))
}

async fn password_session_lifecycle(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start_with_modes(fixture, 900, [false, true]).await?;
    let store = session_store(fixture).await?;
    let user = nodes.user("password_lifecycle", &[]).await?;
    sqlx::query("UPDATE user_account SET password_initialized=false WHERE id=$1")
        .bind(user)
        .execute(&nodes.db)
        .await?;
    let member = client_for(&token(&store, user).await?)?;
    let first = "Initial-Fix-6w!2026";
    let replacement = "Updated-Fix-8x!2026";
    expect(
        request(&member, Method::PUT, &nodes.b, "/users/me/password/first")
            .json(&json!({"new_password":first})),
        200,
        "OK",
    )
    .await?;
    let profile = expect(
        request(&member, Method::GET, &nodes.a, "/users/me"),
        200,
        "OK",
    )
    .await?;
    assert_eq!(profile["password_initialized"], true);
    let data = json!({"old_password":first,"new_password":replacement});
    expect(
        request(&member, Method::PUT, &nodes.a, "/users/me/password").json(&data),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&member, Method::GET, &nodes.b, "/users/me"),
        401,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    let login = fixture
        .client
        .post(format!("{}/api/auth/login", nodes.b))
        .json(&json!({"username":"password_lifecycle","password":replacement}));
    expect(login, 200, "OK").await?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn cached_and_bypass_nodes_preserve_clarification_and_join_boundaries() -> TestResult {
    isolated::run_review(|fixture| Box::pin(clarifications_and_join(fixture)))
}

async fn clarifications_and_join(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start_with_modes(fixture, 900, [false, true]).await?;
    let store = session_store(fixture).await?;
    let id = nodes.user("clarify_author", &[]).await?;
    let other_id = nodes.user("clarify_other", &[]).await?;
    let author = client_for(&token(&store, id).await?)?;
    let other = client_for(&token(&store, other_id).await?)?;
    for base in [&nodes.a, &nodes.b] {
        let upcoming = nodes.contest("public", true, 3600, 7200).await?;
        let contest_path = format!("/contests/{upcoming}");
        let resp = expect(
            request(&author, Method::GET, base, &contest_path),
            200,
            "OK",
        )
        .await?;
        assert_eq!(resp["can_join"], true);
        expect(
            request(&author, Method::POST, base, &format!("{contest_path}/join")).json(&json!({})),
            200,
            "OK",
        )
        .await?;
        let resp = expect(
            request(&author, Method::GET, base, &contest_path),
            200,
            "OK",
        )
        .await?;
        assert_eq!(resp["can_join"], false);
        let list = format!("{contest_path}/clarifications");
        expect(
            request(&author, Method::GET, base, &list),
            403,
            "CONTEST_NOT_STARTED",
        )
        .await?;
        let thread = insert_thread(&nodes.db, upcoming, id, 0).await?;
        let reply = expect(post_reply(&nodes.admin, base, &list, thread), 201, "OK").await?;
        assert_eq!(reply["is_from_admin"], true);

        let running = nodes.contest("private", true, -60, 3600).await?;
        nodes.enroll(running, id).await?;
        nodes.enroll(running, other_id).await?;
        let list = format!("/contests/{running}/clarifications");
        let thread = insert_thread(&nodes.db, running, id, 2).await?;
        for actor in [&nodes.admin, &author] {
            expect(post_reply(actor, base, &list, thread), 400, "BAD_REQUEST").await?;
        }
        let detail = format!("{list}/{thread}");
        expect(
            request(&other, Method::GET, base, &detail),
            404,
            "CLARIFICATION_NOT_FOUND",
        )
        .await?;
        let owner_view = expect(request(&author, Method::GET, base, &detail), 200, "OK").await?;
        assert_eq!(owner_view["thread"]["status"], 2);
        assert_eq!(owner_view["messages"], json!([]));

        let ended = nodes.contest("public", true, -3600, -60).await?;
        nodes.enroll(ended, id).await?;
        let resp = expect(
            request(&other, Method::GET, base, &format!("/contests/{ended}")),
            200,
            "OK",
        )
        .await?;
        assert_eq!(resp["can_join"], false);
        for actor in [&nodes.admin, &author] {
            let body = json!({"problem_id":1,"language_id":1,"contest_id":ended,"code":"fixture"});
            expect(
                request(actor, Method::POST, base, "/submissions").json(&body),
                403,
                "CONTEST_ENDED",
            )
            .await?;
        }
    }
    Ok(())
}

async fn insert_thread(pool: &PgPool, contest: i64, user: i64, status: i16) -> TestResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO contest_clarification_thread(contest_id,user_id,title,status)
         VALUES($1,$2,'Fixture question',$3) RETURNING id",
    )
    .bind(contest)
    .bind(user)
    .bind(status)
    .fetch_one(pool)
    .await?)
}

fn post_reply(client: &Client, base: &str, list: &str, thread: i64) -> reqwest::RequestBuilder {
    request(
        client,
        Method::POST,
        base,
        &format!("{list}/{thread}/messages"),
    )
    .json(&json!({"content":"Fixture reply"}))
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn cached_and_bypass_nodes_preserve_contest_content_and_submission_projection() -> TestResult {
    isolated::run_review(|fixture| Box::pin(content_and_submissions(fixture)))
}

async fn content_and_submissions(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start_with_modes(fixture, 900, [false, true]).await?;
    let store = session_store(fixture).await?;
    let owner = nodes.user("contest_submit_author", &[]).await?;
    let viewer_id = nodes
        .user("contest_submit_viewer", &["problem:view:all"])
        .await?;
    let viewer = client_for(&token(&store, viewer_id).await?)?;
    let shared = nodes.contest("private", true, -60, 3600).await?;
    let restricted = nodes.contest("private", true, -60, 3600).await?;
    for id in [shared, restricted] {
        nodes.enroll(id, viewer_id).await?;
    }
    sqlx::query("UPDATE contest SET code_share=true, open_case_result=true WHERE id=$1")
        .bind(shared)
        .execute(&nodes.db)
        .await?;
    let problem: i64 = sqlx::query_scalar("INSERT INTO problem(title,visibility,created_by) VALUES('Hidden fixture',2,$1) RETURNING id")
        .bind(owner).fetch_one(&nodes.db).await?;
    let language: i64 =
        sqlx::query_scalar("SELECT id FROM language WHERE is_enabled ORDER BY id LIMIT 1")
            .fetch_one(&nodes.db)
            .await?;
    sqlx::query("INSERT INTO problem_language(problem_id,language_id) VALUES($1,$2)")
        .bind(problem)
        .bind(language)
        .execute(&nodes.db)
        .await?;
    sqlx::query("INSERT INTO contest_language(contest_id,language_id) VALUES($1,$2)")
        .bind(shared)
        .bind(language)
        .execute(&nodes.db)
        .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,0)")
        .bind(shared)
        .bind(problem)
        .execute(&nodes.db)
        .await?;
    sqlx::query("INSERT INTO contest_notification(contest_id,author_id,title,content) VALUES($1,$2,'Announcement','Details')")
        .bind(shared).bind(nodes.admin_id).execute(&nodes.db).await?;
    let practice = insert_submission(&nodes.db, problem, owner, None, language).await?;
    let open = insert_submission(&nodes.db, problem, owner, Some(shared), language).await?;
    let closed = insert_submission(&nodes.db, problem, owner, Some(restricted), language).await?;
    sqlx::query("INSERT INTO submission_case(submission_id,case_id,seq,status) VALUES($1,1,1,0)")
        .bind(open)
        .execute(&nodes.db)
        .await?;
    for base in [&nodes.a, &nodes.b] {
        let path = format!("/contests/{shared}");
        let lineup = expect(
            request(&viewer, Method::GET, base, &format!("{path}/problems")),
            200,
            "OK",
        )
        .await?;
        assert_eq!(lineup[0]["problem_id"], problem);
        let detail = expect(
            request(&viewer, Method::GET, base, &format!("{path}/problems/0")),
            200,
            "OK",
        )
        .await?;
        assert_eq!(detail["display_seq"], 0);
        assert_eq!(detail["title"], "Hidden fixture");
        let notices = expect(
            request(&viewer, Method::GET, base, &format!("{path}/announcements")),
            200,
            "OK",
        )
        .await?;
        assert_eq!(notices[0]["title"], "Announcement");
        for (id, share) in [(practice, false), (open, true), (closed, false)] {
            let path = format!("/submissions/{id}");
            let detail = expect(request(&viewer, Method::GET, base, &path), 200, "OK").await?;
            assert_eq!(detail["can_view_code"], share);
            assert_eq!(detail["can_view_cases"], share);
            assert_eq!(detail["can_view_error"], false);
            assert_eq!(
                detail.get("code").and_then(Value::as_str),
                share.then_some("fixture source")
            );
            assert_eq!(
                detail.get("cases").and_then(Value::as_array).map(Vec::len),
                share.then_some(1)
            );
            let status = expect(
                request(&viewer, Method::GET, base, &format!("{path}/status")),
                200,
                "OK",
            )
            .await?;
            assert_eq!(status["submit_id"], id);
            assert_eq!(status["status"], json!(rhenium_core::JudgeStatus::Accepted));
        }
    }
    Ok(())
}

async fn insert_submission(
    pool: &PgPool,
    problem: i64,
    author: i64,
    contest: Option<i64>,
    language: i64,
) -> TestResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip)
         VALUES($1,$2,$3,$4,0,'fixture source','127.0.0.1') RETURNING id",
    )
    .bind(problem)
    .bind(author)
    .bind(contest)
    .bind(language)
    .fetch_one(pool)
    .await?)
}
