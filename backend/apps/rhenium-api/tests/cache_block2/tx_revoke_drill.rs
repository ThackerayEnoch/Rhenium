use super::{isolated, support::*, *};
use reqwest::Method;

async fn wait_for_pg_lock(db: &PgPool, pattern: &str) -> TestResult {
    tokio::time::timeout(REQUEST_TIMEOUT, async {
        loop {
            let waiters: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database()
                   AND pid <> pg_backend_pid()
                   AND wait_event_type = 'Lock'
                   AND query LIKE $1",
            )
            .bind(pattern)
            .fetch_one(db)
            .await?;
            if waiters >= 1 {
                return Ok::<_, sqlx::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await??;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_reject_in_flight_writes_revoked_between_precheck_and_tx_lock() -> TestResult {
    isolated::run_review(|fixture| Box::pin(run_tx_revoke_drills(fixture)))
}

async fn run_tx_revoke_drills(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let pid_a = fixture.extra_children[0].id();
    let pid_b = fixture.extra_children[1].id();
    assert_ne!(pid_a, pid_b);
    let store = session_store(fixture).await?;

    // Drill A: concurrent role/session revocation between cached issue:edit_role pre-check and FOR UPDATE lock.
    let editor_id = nodes.user("race_issue_mgr", &["issue:manage"]).await?;
    let editor = client_for(&token(&store, editor_id).await?)?;
    let issue_id: i64 = sqlx::query_scalar(
        "INSERT INTO issue(user_id,title,description,priority,status,is_visible)
         VALUES($1,'Before race','Original body',1,0,true) RETURNING id",
    )
    .bind(nodes.admin_id)
    .fetch_one(&nodes.db)
    .await?;
    let issue_path = format!("/issues/{issue_id}");
    expect(
        request(&editor, Method::GET, &nodes.a, &issue_path),
        200,
        "OK",
    )
    .await?;

    let mut issue_barrier = nodes.db.begin().await?;
    sqlx::query("SELECT id FROM issue WHERE id = $1 FOR UPDATE")
        .bind(issue_id)
        .execute(&mut *issue_barrier)
        .await?;
    let in_flight_edit = tokio::spawn({
        let (client, base, path) = (editor.clone(), nodes.a.clone(), issue_path.clone());
        async move {
            request(&client, Method::PUT, &base, &path)
                .json(&json!({"title":"Revoked edit"}))
                .send()
                .await
        }
    });
    wait_for_pg_lock(&nodes.db, "%FROM issue%FOR UPDATE%").await?;
    assert!(!in_flight_edit.is_finished());

    let user_role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code = 'user'")
        .fetch_one(&nodes.db)
        .await?;
    expect(
        request(
            &nodes.admin,
            Method::PUT,
            &nodes.b,
            &format!("/admin/users/{editor_id}/roles"),
        )
        .json(&json!({"role_ids":[user_role]})),
        200,
        "OK",
    )
    .await?;
    issue_barrier.commit().await?;

    let edit_resp = tokio::time::timeout(REQUEST_TIMEOUT, in_flight_edit).await???;
    let edit_status = edit_resp.status().as_u16();
    let edit_body: Value = edit_resp.json().await?;
    assert_eq!(
        edit_status, 401,
        "revoked in-flight issue edit: {edit_body}"
    );
    assert_eq!(edit_body["code"], "AUTH_TOKEN_EXPIRED");
    let title_after: String = sqlx::query_scalar("SELECT title FROM issue WHERE id = $1")
        .bind(issue_id)
        .fetch_one(&nodes.db)
        .await?;
    assert_eq!(title_after, "Before race");

    // Drill B: concurrent participant removal between cached contest:submit pre-check and FOR SHARE lock.
    let competitor_id = nodes.user("race_submitter", &[]).await?;
    let competitor = client_for(&token(&store, competitor_id).await?)?;
    let contest_id = nodes.contest("private", true, -60, 600).await?;
    nodes.enroll(contest_id, competitor_id).await?;
    let problem_id: i64 = sqlx::query_scalar(
        "INSERT INTO problem(title,visibility,created_by) VALUES('Race problem',1,$1) RETURNING id",
    )
    .bind(nodes.admin_id)
    .fetch_one(&nodes.db)
    .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,0)")
        .bind(contest_id)
        .bind(problem_id)
        .execute(&nodes.db)
        .await?;
    sqlx::query("INSERT INTO contest_language(contest_id,language_id) VALUES($1,1)")
        .bind(contest_id)
        .execute(&nodes.db)
        .await?;
    expect(
        request(
            &competitor,
            Method::GET,
            &nodes.a,
            &format!("/contests/{contest_id}"),
        ),
        200,
        "OK",
    )
    .await?;

    let mut contest_barrier = nodes.db.begin().await?;
    sqlx::query("SELECT id FROM contest WHERE id = $1 FOR UPDATE")
        .bind(contest_id)
        .execute(&mut *contest_barrier)
        .await?;
    let in_flight_submit = tokio::spawn({
        let (client, base) = (competitor.clone(), nodes.a.clone());
        async move {
            request(&client, Method::POST, &base, "/submissions")
                .json(&json!({
                    "problem_id": problem_id,
                    "contest_id": contest_id,
                    "language_id": 1,
                    "code": "int main(){return 0;}"
                }))
                .send()
                .await
        }
    });
    wait_for_pg_lock(&nodes.db, "%FROM contest%FOR SHARE%").await?;
    assert!(!in_flight_submit.is_finished());

    sqlx::query("DELETE FROM contest_user WHERE contest_id = $1 AND user_id = $2")
        .bind(contest_id)
        .bind(competitor_id)
        .execute(&mut *contest_barrier)
        .await?;
    rhenium_infra::db::bump_cache_epoch(&mut contest_barrier, "contest_rel", contest_id).await?;
    contest_barrier.commit().await?;

    let sub_resp = tokio::time::timeout(REQUEST_TIMEOUT, in_flight_submit).await???;
    let sub_status = sub_resp.status().as_u16();
    let sub_body: Value = sub_resp.json().await?;
    assert_eq!(sub_status, 403, "removed participant submit: {sub_body}");
    assert_eq!(sub_body["code"], "CONTEST_ACCESS_DENIED");
    let sub_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM submission WHERE contest_id = $1 AND user_id = $2",
    )
    .bind(contest_id)
    .bind(competitor_id)
    .fetch_one(&nodes.db)
    .await?;
    assert_eq!(sub_count, 0);

    println!(
        "tx_revoke_drill pid_a={pid_a} pid_b={pid_b} issue_edit=401_zero_write contest_submit=403_zero_insert"
    );
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn submit_overrides_repeatable_read_database_default_to_read_committed() -> TestResult {
    isolated::run_review(|fixture| Box::pin(run_submit_non_default_isolation(fixture)))
}

async fn run_submit_non_default_isolation(fixture: &mut isolated::Fixture) -> TestResult {
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("psql")
        .args(["-X", "-v", "ON_ERROR_STOP=1", "-v"])
        .arg(format!("db={}", fixture.database_name))
        .arg("-d")
        .arg(&fixture.database_url)
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or("psql stdin unavailable")?;
    stdin
        .write_all(
            b"ALTER DATABASE :\"db\" SET default_transaction_isolation = 'repeatable read';\n",
        )
        .await?;
    drop(stdin);
    assert!(
        child.wait().await?.success(),
        "ALTER DATABASE isolation failed"
    );

    let nodes = Nodes::start(fixture, 900).await?;
    let default_iso: String = sqlx::query_scalar("SHOW default_transaction_isolation")
        .fetch_one(&nodes.db)
        .await?;
    assert_eq!(default_iso, "repeatable read");
    let store = session_store(fixture).await?;

    let competitor_id = nodes.user("iso_submitter", &[]).await?;
    let competitor = client_for(&token(&store, competitor_id).await?)?;
    let contest_id = nodes.contest("private", true, -60, 600).await?;
    nodes.enroll(contest_id, competitor_id).await?;
    let problem_id: i64 = sqlx::query_scalar(
        "INSERT INTO problem(title,visibility,created_by) VALUES('Iso problem',1,$1) RETURNING id",
    )
    .bind(nodes.admin_id)
    .fetch_one(&nodes.db)
    .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,0)")
        .bind(contest_id)
        .bind(problem_id)
        .execute(&nodes.db)
        .await?;
    sqlx::query("INSERT INTO contest_language(contest_id,language_id) VALUES($1,1)")
        .bind(contest_id)
        .execute(&nodes.db)
        .await?;

    let mut barrier = nodes.db.begin().await?;
    sqlx::query("SELECT id FROM contest WHERE id = $1 FOR UPDATE")
        .bind(contest_id)
        .execute(&mut *barrier)
        .await?;
    let in_flight_submit = tokio::spawn({
        let (client, base) = (competitor.clone(), nodes.a.clone());
        async move {
            request(&client, Method::POST, &base, "/submissions")
                .json(&json!({
                    "problem_id": problem_id,
                    "contest_id": contest_id,
                    "language_id": 1,
                    "code": "int main(){return 0;}"
                }))
                .send()
                .await
        }
    });
    wait_for_pg_lock(&nodes.db, "%FROM contest%FOR SHARE%").await?;
    assert!(!in_flight_submit.is_finished());

    sqlx::query("DELETE FROM contest_user WHERE contest_id = $1 AND user_id = $2")
        .bind(contest_id)
        .bind(competitor_id)
        .execute(&mut *barrier)
        .await?;
    rhenium_infra::db::bump_cache_epoch(&mut barrier, "contest_rel", contest_id).await?;
    barrier.commit().await?;

    let resp = tokio::time::timeout(REQUEST_TIMEOUT, in_flight_submit).await???;
    let status = resp.status().as_u16();
    let body: Value = resp.json().await?;
    assert_eq!(status, 403, "non-default RR db submit: {body}");
    assert_eq!(body["code"], "CONTEST_ACCESS_DENIED");
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM submission WHERE contest_id = $1 AND user_id = $2",
    )
    .bind(contest_id)
    .bind(competitor_id)
    .fetch_one(&nodes.db)
    .await?;
    assert_eq!(count, 0);
    println!(
        "submit_non_default_isolation db_default=repeatable_read submit_result=403_zero_insert"
    );
    Ok(())
}
