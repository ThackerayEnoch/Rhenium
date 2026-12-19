use super::{isolated, support::*, *};
use reqwest::Method;

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_preserve_issue_and_submission_baseline() -> TestResult {
    isolated::run_review(|fixture| Box::pin(issue_and_submission(fixture)))
}

async fn issue_and_submission(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let store = session_store(fixture).await?;
    let owner_id = nodes.user("issue_owner", &[]).await?;
    let owner = client_for(&token(&store, owner_id).await?)?;
    let viewer_id = nodes.user("issue_viewer", &[]).await?;
    let viewer = client_for(&token(&store, viewer_id).await?)?;
    let manager_id = nodes
        .user("issue_manager", &["issue:manage", "issue:view:all"])
        .await?;
    let manager = client_for(&token(&store, manager_id).await?)?;
    let observer_id = nodes.user("issue_observer", &["issue:view:all"]).await?;
    let observer = client_for(&token(&store, observer_id).await?)?;
    let issue = expect(
        request(&owner, Method::POST, &nodes.a, "/issues").json(&json!({"title":"Public issue"})),
        201,
        "OK",
    )
    .await?;
    let path = format!("/issues/{}", issue["id"]);
    let comments = format!("{path}/comments");
    expect(request(&viewer, Method::GET, &nodes.b, &path), 200, "OK").await?;
    expect(
        request(&viewer, Method::POST, &nodes.b, &comments)
            .json(&json!({"content":"Normal viewer comment"})),
        201,
        "OK",
    )
    .await?;
    expect(
        request(&viewer, Method::PUT, &nodes.a, &path).json(&json!({"title":"denied"})),
        403,
        "PERM_RESOURCE_OWNERSHIP_REQUIRED",
    )
    .await?;
    expect(
        request(&owner, Method::PUT, &nodes.a, &path).json(&json!({"status":4})),
        200,
        "OK",
    )
    .await?;
    for actor in [&owner, &viewer] {
        expect(
            request(actor, Method::POST, &nodes.b, &comments)
                .json(&json!({"content":"closed comment"})),
            400,
            "BAD_REQUEST",
        )
        .await?;
    }
    expect(
        request(&owner, Method::PUT, &nodes.b, &path).json(&json!({"title":"closed edit"})),
        400,
        "BAD_REQUEST",
    )
    .await?;
    expect(
        request(&manager, Method::PUT, &nodes.b, &path)
            .json(&json!({"title":"Manager edit","is_visible":false})),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&manager, Method::POST, &nodes.a, &comments)
            .json(&json!({"content":"Manager reply"})),
        201,
        "OK",
    )
    .await?;
    expect(
        request(&viewer, Method::GET, &nodes.b, &path),
        404,
        "ISSUE_NOT_FOUND",
    )
    .await?;
    let updated = expect(request(&observer, Method::GET, &nodes.b, &path), 200, "OK").await?;
    assert_eq!(updated["title"], "Manager edit");
    assert_eq!(updated["status"], 4);
    assert_eq!(updated["comments"].as_array().map(Vec::len), Some(2));
    expect(
        request(&manager, Method::DELETE, &nodes.a, &format!("/admin{path}")),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&observer, Method::GET, &nodes.b, &path),
        404,
        "ISSUE_NOT_FOUND",
    )
    .await?;

    let problem: i64 = sqlx::query_scalar("INSERT INTO problem(title,visibility,created_by) VALUES('Hidden practice',2,$1) RETURNING id")
        .bind(owner_id).fetch_one(&nodes.db).await?;
    let submit: i64 = sqlx::query_scalar("INSERT INTO submission(problem_id,user_id,language_id,status,code,client_ip)
                                        VALUES($1,$2,1,0,'fixture source','127.0.0.1') RETURNING id")
        .bind(problem).bind(owner_id).fetch_one(&nodes.db).await?;
    let submit_path = format!("/submissions/{submit}");
    for base in [&nodes.a, &nodes.b] {
        let row = expect(request(&owner, Method::GET, base, &submit_path), 200, "OK").await?;
        assert_eq!(row["code"], "fixture source");
        assert_eq!(row["can_view_cases"], false);
        expect(
            request(&owner, Method::GET, base, &format!("/problems/{problem}")),
            403,
            "PROBLEM_HIDDEN",
        )
        .await?;
        expect(
            request(&viewer, Method::GET, base, &submit_path),
            403,
            "PROBLEM_HIDDEN",
        )
        .await?;
    }
    let auditor_id = nodes
        .user("submission_auditor", &["submission:view:all"])
        .await?;
    let auditor = client_for(&token(&store, auditor_id).await?)?;
    let all = expect(
        request(&auditor, Method::GET, &nodes.b, &submit_path),
        200,
        "OK",
    )
    .await?;
    assert_eq!(all["can_view_cases"], true);
    assert_eq!(all["can_view_error"], true);
    let hidden = nodes.contest("private", false, -60, 3600).await?;
    let list = format!("/submissions?contest_id={hidden}");
    expect(request(&auditor, Method::GET, &nodes.a, &list), 200, "OK").await?;
    expect(
        request(&viewer, Method::GET, &nodes.b, &list),
        404,
        "CONTEST_NOT_FOUND",
    )
    .await?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_preserve_clarification_order_phase_and_unread_semantics() -> TestResult {
    isolated::run_review(|fixture| Box::pin(clarifications(fixture)))
}

async fn clarifications(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let store = session_store(fixture).await?;
    let participant_id = nodes.user("clarification_participant", &[]).await?;
    let participant = client_for(&token(&store, participant_id).await?)?;
    let outsider_id = nodes.user("clarification_outsider", &[]).await?;
    let outsider = client_for(&token(&store, outsider_id).await?)?;
    for create_first in [true, false] {
        let contest = nodes.contest("public", true, -3600, -60).await?;
        nodes.enroll(contest, participant_id).await?;
        let path = format!("/contests/{contest}/clarifications");
        let create = || {
            request(&participant, Method::POST, &nodes.a, &path)
                .json(&json!({"title":"Question","content":"Details"}))
        };
        let list = || request(&participant, Method::GET, &nodes.b, &path);
        if create_first {
            expect(create(), 403, "CONTEST_ENDED").await?;
            expect(list(), 200, "OK").await?;
        } else {
            expect(list(), 200, "OK").await?;
            expect(create(), 403, "CONTEST_ENDED").await?;
        }
        let thread: i64 = sqlx::query_scalar(
            "INSERT INTO contest_clarification_thread(contest_id,user_id,title)
                                            VALUES($1,$2,'Question') RETURNING id",
        )
        .bind(contest)
        .bind(participant_id)
        .fetch_one(&nodes.db)
        .await?;
        let detail = format!("{path}/{thread}");
        let reply = format!("{detail}/messages");
        expect(
            request(&participant, Method::POST, &nodes.b, &reply)
                .json(&json!({"content":"too late"})),
            403,
            "CONTEST_ENDED",
        )
        .await?;
        expect(
            request(&outsider, Method::POST, &nodes.b, &reply).json(&json!({"content":"outside"})),
            404,
            "CLARIFICATION_NOT_FOUND",
        )
        .await?;
        let message = expect(
            request(&nodes.admin, Method::POST, &nodes.a, &reply)
                .json(&json!({"content":"Staff response"})),
            201,
            "OK",
        )
        .await?;
        assert_eq!(message["is_from_admin"], true);
        let viewed = expect(
            request(&participant, Method::GET, &nodes.b, &detail),
            200,
            "OK",
        )
        .await?;
        assert_eq!(viewed["thread"]["user_unread_count"], 0);
        assert_eq!(viewed["messages"].as_array().map(Vec::len), Some(1));
    }
    let running = nodes.contest("private", true, -60, 3600).await?;
    nodes.enroll(running, participant_id).await?;
    let path = format!("/contests/{running}/clarifications");
    let opened = expect(
        request(&participant, Method::POST, &nodes.a, &path)
            .json(&json!({"title":"Running","content":"Question"})),
        201,
        "OK",
    )
    .await?;
    let thread = &opened["thread"]["id"];
    let detail = format!("{path}/{thread}");
    expect(
        request(
            &participant,
            Method::POST,
            &nodes.b,
            &format!("{detail}/messages"),
        )
        .json(&json!({"content":"Participant follow-up"})),
        201,
        "OK",
    )
    .await?;
    let viewed = expect(
        request(&nodes.admin, Method::GET, &nodes.a, &detail),
        200,
        "OK",
    )
    .await?;
    assert_eq!(viewed["thread"]["admin_unread_count"], 0);
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_preserve_global_rbac_staff_tiers_and_contest_projections() -> TestResult {
    isolated::run_review(|fixture| Box::pin(rbac_and_contests(fixture)))
}

async fn rbac_and_contests(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let store = session_store(fixture).await?;
    let member_id = nodes.user("contest_member", &[]).await?;
    let member = client_for(&token(&store, member_id).await?)?;
    let viewer_id = nodes
        .user("contest_staff_view", &["contest:view:all", "user:view:all"])
        .await?;
    let viewer = client_for(&token(&store, viewer_id).await?)?;
    let editor_id = nodes
        .user("contest_staff_full", &["contest:update:all"])
        .await?;
    let editor = client_for(&token(&store, editor_id).await?)?;
    let collab_id = nodes
        .user("contest_staff_manage", &["contest:update"])
        .await?;
    let collab = client_for(&token(&store, collab_id).await?)?;
    let private = nodes.contest("private", false, 3600, 7200).await?;
    let protected = nodes.contest("protected", true, -60, 3600).await?;
    sqlx::query("INSERT INTO contest_collaborator(contest_id,user_id) VALUES($1,$2)")
        .bind(private)
        .bind(collab_id)
        .execute(&nodes.db)
        .await?;
    expect(
        request(&member, Method::GET, &nodes.a, "/admin/users"),
        403,
        "PERM_FORBIDDEN",
    )
    .await?;
    expect(
        request(&viewer, Method::GET, &nodes.b, "/admin/users"),
        200,
        "OK",
    )
    .await?;
    expect(
        request(
            &viewer,
            Method::POST,
            &nodes.b,
            "/admin/contests/users/resolve",
        )
        .json(&json!({"usernames":["missing"]})),
        403,
        "PERM_FORBIDDEN",
    )
    .await?;
    expect(
        request(
            &editor,
            Method::POST,
            &nodes.a,
            "/admin/contests/users/resolve",
        )
        .json(&json!({"usernames":["missing"]})),
        200,
        "OK",
    )
    .await?;
    for base in [&nodes.a, &nodes.b] {
        expect(
            request(&member, Method::GET, base, &format!("/contests/{private}")),
            404,
            "CONTEST_NOT_FOUND",
        )
        .await?;
        expect(
            request(
                &viewer,
                Method::GET,
                base,
                &format!("/admin/contests/{private}"),
            ),
            200,
            "OK",
        )
        .await?;
        expect(
            request(
                &viewer,
                Method::GET,
                base,
                &format!("/contests/{private}/rank"),
            ),
            200,
            "OK",
        )
        .await?;
        let overview = expect(
            request(
                &member,
                Method::GET,
                base,
                &format!("/contests/{protected}"),
            ),
            200,
            "OK",
        )
        .await?;
        assert_eq!(overview["description"], Value::Null);
        assert_eq!(overview["languages"], json!([]));
        assert_eq!(overview["can_join"], true);
        expect(
            request(
                &member,
                Method::GET,
                base,
                &format!("/contests/{protected}/rank"),
            ),
            403,
            "CONTEST_ACCESS_DENIED",
        )
        .await?;
    }
    let collabs = format!("/admin/contests/{private}/collaborators");
    expect(
        request(&collab, Method::PUT, &nodes.a, &collabs).json(&json!({"user_ids":[]})),
        403,
        "PERM_RESOURCE_OWNERSHIP_REQUIRED",
    )
    .await?;
    expect(
        request(
            &collab,
            Method::POST,
            &nodes.b,
            &format!("/admin/contests/{private}/participants"),
        )
        .json(&json!({"user_ids":[member_id]})),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&editor, Method::PUT, &nodes.b, &collabs).json(&json!({"user_ids":[collab_id]})),
        200,
        "OK",
    )
    .await?;
    let upcoming = nodes.contest("public", true, 3600, 7200).await?;
    nodes.enroll(upcoming, member_id).await?;
    let (problem, language) = judge_fixture(&nodes, &[upcoming, protected]).await?;
    let body = json!({"problem_id":problem,"language_id":language,"contest_id":upcoming,"code":"fixture source"});
    expect(
        request(&member, Method::POST, &nodes.a, "/submissions").json(&body),
        403,
        "CONTEST_NOT_STARTED",
    )
    .await?;
    expect(
        request(&editor, Method::POST, &nodes.b, "/submissions").json(&body),
        200,
        "OK",
    )
    .await?;
    nodes.enroll(protected, member_id).await?;
    let running = json!({"problem_id":problem,"language_id":language,"contest_id":protected,"code":"fixture source"});
    let submission = expect(
        request(&member, Method::POST, &nodes.a, "/submissions").json(&running),
        200,
        "OK",
    )
    .await?;
    assert!(submission["submit_id"].as_i64().is_some());
    Ok(())
}

async fn judge_fixture(nodes: &Nodes, contests: &[i64]) -> TestResult<(i64, i64)> {
    let language: i64 =
        sqlx::query_scalar("SELECT id FROM language WHERE is_enabled ORDER BY id LIMIT 1")
            .fetch_one(&nodes.db)
            .await?;
    let problem: i64 = sqlx::query_scalar(
        "INSERT INTO problem(title,created_by) VALUES('Submit fixture',$1) RETURNING id",
    )
    .bind(nodes.admin_id)
    .fetch_one(&nodes.db)
    .await?;
    sqlx::query("INSERT INTO problem_language(problem_id,language_id) VALUES($1,$2)")
        .bind(problem)
        .bind(language)
        .execute(&nodes.db)
        .await?;
    sqlx::query(
        "INSERT INTO problem_case(problem_id,input_file,output_file) VALUES($1,'1.in','1.out')",
    )
    .bind(problem)
    .execute(&nodes.db)
    .await?;
    sqlx::query(
        "INSERT INTO contest_language(contest_id,language_id) SELECT unnest($1::bigint[]),$2",
    )
    .bind(contests)
    .bind(language)
    .execute(&nodes.db)
    .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) SELECT unnest($1::bigint[]),$2,0")
        .bind(contests).bind(problem).execute(&nodes.db).await?;
    Ok((problem, language))
}
