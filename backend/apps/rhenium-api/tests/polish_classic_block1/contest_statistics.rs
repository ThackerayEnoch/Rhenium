use super::fixture::{data, Fixture, Node, TestResult, USER};
use reqwest::Client;
use serde_json::{json, Value};

pub(super) const CONTEST: i64 = 809_001;
pub(super) const OWNER: i64 = 809_010;
pub(super) const COLLABORATOR: i64 = 809_011;
pub(super) const PARTICIPANT: i64 = 809_012;
pub(super) const VIEWER: i64 = 809_013;
pub(super) const CREATOR_ONLY: i64 = 809_014;
pub(super) const OTHER_OWNER: i64 = 809_015;
pub(super) const GLOBAL_MANAGER: i64 = 809_016;
pub(super) const UNGATED_COLLABORATOR: i64 = 809_017;
pub(super) const MISSING_ACCOUNT: i64 = 809_099;
pub(super) const PASSWORD: &str = "Statistics-fixture-pass-42!";
const FIRST_PROBLEM: i64 = 809_101;
const SECOND_PROBLEM: i64 = 809_102;
const MISSING_PROBLEM: i64 = 809_199;

async fn seed(fixture: &Fixture) -> TestResult<i64> {
    let db = &fixture.db;
    let password = rhenium_auth::hash_password(PASSWORD.to_owned()).await?;
    for (id, name, permission) in [
        (OWNER, "stats_owner", Some("contest:update")),
        (COLLABORATOR, "stats_collab", Some("contest:update")),
        (PARTICIPANT, "stats_participant", None),
        (VIEWER, "stats_viewer", Some("contest:view:all")),
        (CREATOR_ONLY, "stats_creator", Some("contest:create")),
        (OTHER_OWNER, "stats_other", Some("contest:update")),
        (GLOBAL_MANAGER, "stats_global", Some("contest:update:all")),
        (UNGATED_COLLABORATOR, "stats_ungated", None),
    ] {
        sqlx::query("INSERT INTO user_account(id,username,nickname,password_hash,password_initialized,student_no)
            VALUES($1,$2,$2,$3,true,$1::text)")
            .bind(id).bind(name).bind(&password).execute(db).await?;
        let role: i64 =
            sqlx::query_scalar("INSERT INTO role(name,code) VALUES($1,$1) RETURNING id")
                .bind(name)
                .fetch_one(db)
                .await?;
        sqlx::query("INSERT INTO user_role(user_id,role_id) VALUES($1,$2)")
            .bind(id)
            .bind(role)
            .execute(db)
            .await?;
        if let Some(permission) = permission {
            sqlx::query("INSERT INTO role_permission(role_id,permission_id) SELECT $1,id FROM permission WHERE code=$2")
                .bind(role).bind(permission).execute(db).await?;
        }
    }
    let sysadmin: i64 = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
        .bind(USER)
        .fetch_one(db)
        .await?;
    sqlx::query("INSERT INTO contest(id,creator_id,title,start_time,end_time,is_visible,hide_admin_in_rank)
        VALUES($1,$2,'Statistics DST fixture','2026-03-08 01:00:00-05','2026-03-08 04:00:00-04',true,true),
              ($1+1,$3,'Other contest','2026-03-08 01:00:00-05','2026-03-08 04:00:00-04',true,true)")
        .bind(CONTEST).bind(OWNER).bind(OTHER_OWNER).execute(db).await?;
    sqlx::query("INSERT INTO problem(id,title) VALUES($1,'First'),($2,'Second')")
        .bind(FIRST_PROBLEM)
        .bind(SECOND_PROBLEM)
        .execute(db)
        .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,0),($1,$3,1),($1,$4,2),($1+1,$2,0)")
        .bind(CONTEST).bind(FIRST_PROBLEM).bind(SECOND_PROBLEM).bind(MISSING_PROBLEM)
        .execute(db).await?;
    sqlx::query("INSERT INTO contest_user(contest_id,user_id) VALUES($1,$2),($1,$3)")
        .bind(CONTEST)
        .bind(OWNER)
        .bind(PARTICIPANT)
        .execute(db)
        .await?;
    sqlx::query("INSERT INTO contest_collaborator(contest_id,user_id) VALUES($1,$2),($1,$3)")
        .bind(CONTEST)
        .bind(COLLABORATOR)
        .bind(UNGATED_COLLABORATOR)
        .execute(db)
        .await?;

    for (problem, user, status, seconds) in [
        (FIRST_PROBLEM, OWNER, 0_i16, 0),
        (FIRST_PROBLEM, OWNER, 0, 360),
        (FIRST_PROBLEM, OWNER, -1, 7200),
        (SECOND_PROBLEM, OWNER, 0, 600),
        (FIRST_PROBLEM, COLLABORATOR, 2, 361),
        (FIRST_PROBLEM, COLLABORATOR, 10, 380),
        (FIRST_PROBLEM, MISSING_ACCOUNT, 1, 540),
        (FIRST_PROBLEM, MISSING_ACCOUNT, -2, 610),
        (FIRST_PROBLEM, sysadmin, 3, 3600),
        (FIRST_PROBLEM, OWNER, 0, -1),
        (FIRST_PROBLEM, OWNER, 0, 7201),
        (MISSING_PROBLEM, OWNER, 0, 300),
    ] {
        sqlx::query("INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at)
            VALUES($1,$2,$3,1,$4,'fixture','127.0.0.1', '2026-03-08 06:00:00+00'::timestamptz + make_interval(secs => $5))")
            .bind(problem).bind(user).bind(CONTEST).bind(status).bind(f64::from(seconds))
            .execute(db).await?;
    }
    sqlx::query("INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at)
        VALUES ($1,$2,NULL,1,0,'fixture','127.0.0.1','2026-03-08 06:01:00+00'),
               ($1,$2,$3+1,1,0,'fixture','127.0.0.1','2026-03-08 06:01:00+00')")
        .bind(FIRST_PROBLEM).bind(OWNER).bind(CONTEST).execute(db).await?;
    Ok(sysadmin)
}

fn assert_reconciled(body: &Value, expected: i64) -> TestResult {
    assert_eq!(body["total_submissions"], expected);
    for (key, field) in [
        ("problems", "submission_count"),
        ("trend", "submission_count"),
    ] {
        let items = body[key].as_array().ok_or("missing statistics array")?;
        let total: i64 = items
            .iter()
            .map(|item| item[field].as_i64().unwrap_or(-1))
            .sum();
        assert_eq!(total, expected, "{key}");
    }
    Ok(())
}

pub(super) async fn check(fixture: &Fixture, admin: &Client, node: &Node) -> TestResult<i64> {
    let sysadmin = seed(fixture).await?;
    let endpoint = format!("{}/api/admin/contests/{CONTEST}/statistics", node.base);
    let body = data(admin.get(&endpoint)).await?;
    assert_reconciled(&body, 9)?;
    assert_eq!(body["registered_count"], 2);
    assert_eq!(body["active_submitter_count"], 4);
    assert_eq!(body["total_ac"], 3);
    assert_eq!(body["can_view_student_statistics"], true);
    assert!(body.get("items").is_none() && body.get("students").is_none());
    assert_eq!(body["problems"].as_array().ok_or("problems")?.len(), 2);
    let first = &body["problems"][0];
    assert_eq!(first["problem_id"], FIRST_PROBLEM);
    assert_eq!(first["ac_count"], 2);
    for field in [
        "wa_count",
        "tle_count",
        "mle_count",
        "re_count",
        "ce_count",
        "other_count",
    ] {
        assert_eq!(first[field], 1, "{field}");
    }
    let trend = &body["trend"];
    assert_eq!(trend.as_array().ok_or("trend")?.len(), 20);
    assert_eq!(
        trend[0],
        json!({"start_at":"2026-03-08T06:00:00Z","end_at":"2026-03-08T06:06:00Z","submission_count":1})
    );
    assert_eq!(trend[1]["submission_count"], 6);
    assert_eq!(trend[2]["submission_count"], 0);
    assert_eq!(trend[19]["submission_count"], 1);
    assert_eq!(trend[19]["end_at"], "2026-03-08T08:00:00Z");

    // Rejudge's in-place pending state must move verdict counts without adding attempts.
    sqlx::query(
        "UPDATE submission SET status=5, judge_version=judge_version+1
        WHERE contest_id=$1 AND problem_id=$2 AND created_at='2026-03-08 06:00:00+00'",
    )
    .bind(CONTEST)
    .bind(FIRST_PROBLEM)
    .execute(&fixture.db)
    .await?;
    let pending = data(admin.get(&endpoint)).await?;
    assert_reconciled(&pending, 9)?;
    assert_eq!(pending["total_ac"], 2);
    assert_eq!(pending["problems"][0]["other_count"], 2);
    sqlx::query(
        "UPDATE submission SET status=0 WHERE contest_id=$1 AND problem_id=$2
        AND created_at='2026-03-08 06:00:00+00'",
    )
    .bind(CONTEST)
    .bind(FIRST_PROBLEM)
    .execute(&fixture.db)
    .await?;

    sqlx::query("DELETE FROM contest_problem WHERE contest_id=$1 AND problem_id=$2")
        .bind(CONTEST)
        .bind(SECOND_PROBLEM)
        .execute(&fixture.db)
        .await?;
    assert_reconciled(&data(admin.get(&endpoint)).await?, 8)?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,1)")
        .bind(CONTEST)
        .bind(SECOND_PROBLEM)
        .execute(&fixture.db)
        .await?;
    check_windows(fixture, admin, node).await?;
    Ok(sysadmin)
}

async fn check_windows(fixture: &Fixture, admin: &Client, node: &Node) -> TestResult {
    let db = &fixture.db;
    let id = CONTEST + 2;
    let endpoint = format!("{}/api/admin/contests/{id}/statistics", node.base);
    sqlx::query(
        "INSERT INTO contest(id,creator_id,title,start_time,end_time)
        VALUES($1,$2,'Short fixture','2026-12-20T00:00:00Z','2026-12-20T00:00:00.000003Z')",
    )
    .bind(id)
    .bind(OWNER)
    .execute(db)
    .await?;
    let short = data(admin.get(&endpoint)).await?;
    assert_reconciled(&short, 0)?;
    assert_eq!(short["trend"].as_array().ok_or("short trend")?.len(), 3);
    assert_eq!(short["trend"][0]["end_at"], "2026-12-20T00:00:00.000001Z");
    sqlx::query("UPDATE contest SET end_time=start_time WHERE id=$1")
        .bind(id)
        .execute(db)
        .await?;
    let invalid = data(admin.get(&endpoint)).await?;
    assert!(invalid["trend"].is_null());
    assert_eq!(invalid["total_submissions"], 0);

    sqlx::query("UPDATE contest SET start_time=NOW() - interval '2 days', end_time=NOW() + interval '40 days' WHERE id=$1")
        .bind(id).execute(db).await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,0)")
        .bind(id)
        .bind(FIRST_PROBLEM)
        .execute(db)
        .await?;
    sqlx::query("INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at)
        SELECT $2,$3,$1,1,0,'fixture','127.0.0.1', c.start_time + make_interval(secs => g)
        FROM contest c CROSS JOIN generate_series(0, 3999) g WHERE c.id=$1")
        .bind(id).bind(FIRST_PROBLEM).bind(OWNER).execute(db).await?;
    let long = data(admin.get(&endpoint)).await?;
    assert_reconciled(&long, 4000)?;
    assert_eq!(long["trend"].as_array().ok_or("long trend")?.len(), 20);
    assert_eq!(long["trend"][0]["submission_count"], 4000);
    assert_eq!(long["trend"][19]["submission_count"], 0);
    let plan: Value = sqlx::query_scalar(
        "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON)
         WITH lineup AS (
             SELECT cp.problem_id FROM contest_problem cp JOIN problem p ON p.id=cp.problem_id
             WHERE cp.contest_id=$1
         )
         SELECT COUNT(DISTINCT s.user_id), COUNT(*) FROM submission s
         JOIN lineup p ON p.problem_id=s.problem_id
         WHERE s.contest_id=$1 AND s.created_at BETWEEN
             (SELECT start_time FROM contest WHERE id=$1) AND (SELECT end_time FROM contest WHERE id=$1)"
    ).bind(id).fetch_one(db).await?;
    assert_eq!(plan[0]["Plan"]["Actual Rows"], 1);
    println!("4,000 submissions / 20 buckets, representative eligible-set plan: {plan}");
    Ok(())
}
