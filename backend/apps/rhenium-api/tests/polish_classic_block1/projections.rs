use reqwest::Client;
use rhenium_core::{JudgeStatus as Status, SubmissionId, UtcDateTime};
use rhenium_infra::{cache::SharedCacheFamily, db::load_cache_epochs};
use serde_json::{json, Value};
use sqlx::PgPool;

use super::fixture::{
    assert_loaders, data, prewarm, Fixture, Node, TestResult, INDEX_MIGRATION, USER,
};

pub(super) struct Seed {
    pub user: i64,
    pub contest: i64,
    pub problems: [i64; 4],
    pub language: i64,
    pub original_ac: SubmissionId,
    legacy_submission: SubmissionId,
    unknown_language_submission: SubmissionId,
    updated_at: UtcDateTime,
}

impl Seed {
    pub(super) fn contest_path(&self) -> String {
        format!("/api/contests/{}", self.contest)
    }

    pub(super) async fn contest_submission(
        &self,
        fixture: &Fixture,
        problem: i64,
        status: Status,
        minute: i32,
    ) -> TestResult<SubmissionId> {
        insert_contest_submission(
            &fixture.db,
            self.contest,
            self.user,
            self.language,
            problem,
            status,
            minute,
        )
        .await
    }
}

async fn insert_contest_submission(
    db: &PgPool,
    contest: i64,
    user: i64,
    language: i64,
    problem: i64,
    status: Status,
    minute: i32,
) -> TestResult<SubmissionId> {
    Ok(sqlx::query_scalar(
        "INSERT INTO submission(problem_id,user_id,language_id,contest_id,status,code,client_ip,created_at)
         SELECT $1,$2,$3,c.id,$4,'fixture','127.0.0.1', c.start_time + make_interval(mins => $5)
         FROM contest c WHERE c.id=$6 RETURNING id",
    )
    .bind(problem).bind(user).bind(language).bind(status.as_i16()).bind(minute)
    .bind(contest).fetch_one(db).await?)
}

pub(super) async fn seed(fixture: &Fixture) -> TestResult<Seed> {
    let db = &fixture.db;
    let user: i64 = sqlx::query_scalar(
        "UPDATE user_account SET nickname='Classic nickname' WHERE username=$1 RETURNING id",
    )
    .bind(USER)
    .fetch_one(db)
    .await?;
    let (contest, updated_at) = sqlx::query_as(
        "INSERT INTO contest (creator_id,title,start_time,end_time,hide_admin_in_rank)
         VALUES ($1,'Classic contest',NOW()-INTERVAL '1 hour',NOW()+INTERVAL '1 hour',FALSE)
         RETURNING id,updated_at",
    )
    .bind(user)
    .fetch_one(db)
    .await?;
    let language: i64 = sqlx::query_scalar("SELECT min(id) FROM language WHERE is_enabled")
        .fetch_one(db)
        .await?;
    sqlx::query("INSERT INTO language(id,name,is_enabled) VALUES (48,'C++ 11 (Legacy)',FALSE)")
        .execute(db)
        .await?;
    sqlx::query("INSERT INTO contest_user(contest_id,user_id) VALUES ($1,$2)")
        .bind(contest)
        .bind(user)
        .execute(db)
        .await?;
    let mut problems = [0; 4];
    for (seq, problem) in problems.iter_mut().enumerate() {
        *problem =
            sqlx::query_scalar("INSERT INTO problem(title,created_by) VALUES ($1,$2) RETURNING id")
                .bind(format!("Classic problem {seq}"))
                .bind(user)
                .fetch_one(db)
                .await?;
        sqlx::query(
            "INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES ($1,$2,$3)",
        )
        .bind(contest)
        .bind(*problem)
        .bind(i32::try_from(seq)?)
        .execute(db)
        .await?;
        sqlx::query("INSERT INTO problem_language(problem_id,language_id) VALUES ($1,$2)")
            .bind(*problem)
            .bind(language)
            .execute(db)
            .await?;
        sqlx::query("INSERT INTO problem_case(problem_id,input_file,output_file) VALUES ($1,'case.in','case.out')")
            .bind(*problem).execute(db).await?;
    }
    let practice = async |language_id: i64| -> TestResult<SubmissionId> {
        Ok(sqlx::query_scalar(
            "INSERT INTO submission(problem_id,user_id,language_id,status,code,client_ip)
             VALUES ($1,$2,$3,-2,'fixture','127.0.0.1') RETURNING id",
        )
        .bind(problems[2])
        .bind(user)
        .bind(language_id)
        .fetch_one(db)
        .await?)
    };
    let submit = |problem, status, minute| {
        insert_contest_submission(db, contest, user, language, problem, status, minute)
    };
    let original_ac = submit(problems[0], Status::Accepted, 10).await?;
    for (problem, status, minute) in [
        (problems[0], Status::WrongAnswer, 20),
        (problems[0], Status::Accepted, 25),
        (problems[0], Status::Pending, 26),
        (problems[1], Status::WrongAnswer, 1),
        (problems[1], Status::Pending, 3),
        (problems[2], Status::TimeLimitExceeded, 2),
        (problems[2], Status::WrongAnswer, -1),
    ] {
        submit(problem, status, minute).await?;
    }
    let unknown_language_submission = practice(4048).await?;
    let legacy_submission = practice(48).await?;
    sqlx::query(
        "INSERT INTO user_solved_problem(user_id,problem_id,is_solved,submission_id) VALUES ($1,$2,TRUE,$3)",
    ).bind(user).bind(problems[0]).bind(original_ac).execute(db).await?;
    sqlx::query(
        "INSERT INTO problem_statistics(problem_id,submission_count,ce_count) VALUES ($1,4,2)",
    )
    .bind(problems[2])
    .execute(db)
    .await?;
    Ok(Seed {
        user,
        contest,
        problems,
        language,
        original_ac,
        legacy_submission,
        unknown_language_submission,
        updated_at,
    })
}

pub(super) async fn check(
    fixture: &Fixture,
    client: &Client,
    node: &Node,
    seed: &Seed,
) -> TestResult {
    let db = &fixture.db;
    let def: String =
        sqlx::query_scalar("SELECT pg_get_indexdef('idx_submission_user_problem_id'::regclass)")
            .fetch_one(db)
            .await?;
    assert!(
        def.ends_with("USING btree (user_id, problem_id, id DESC)"),
        "{def}"
    );
    let before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM submission")
        .fetch_one(db)
        .await?;
    sqlx::raw_sql(INDEX_MIGRATION).execute(db).await?;
    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM submission")
        .fetch_one(db)
        .await?;
    assert_eq!(before, after);

    let expected = seed
        .problems
        .into_iter()
        .zip([json!("AC"), json!("RE"), json!("CE"), Value::Null])
        .collect::<Vec<_>>();
    for (path, descending) in [("/api/problems", false), ("/api/admin/problems", true)] {
        let body = data(client.get(format!("{}{path}", node.base))).await?;
        let rows = body["items"].as_array().ok_or("missing problem rows")?;
        assert_eq!(rows.len(), expected.len());
        for (index, row) in rows.iter().enumerate() {
            let (id, status) = &expected[if descending {
                rows.len() - index - 1
            } else {
                index
            }];
            assert_eq!(row["id"], *id);
            assert_eq!(row["is_solved"], status == "AC");
            assert_eq!(&row["user_status"], status);
            assert_eq!(row["ce_count"], if status == "CE" { 2 } else { 0 });
        }
    }
    let problem_url = format!("{}/api/problems/{}", node.base, seed.problems[2]);
    assert_eq!(data(client.get(problem_url)).await?["ce_count"], 2);
    let request = json!({
        "title":"Classic problem 2", "examples":[], "visibility":1, "judge_mode":"default",
        "time_limit_ms":1000, "memory_limit_mb":256, "stack_limit_mb":128,
        "remove_end_blank":true, "code_share":false, "open_case_result":false,
        "language_ids":[seed.language], "tag_ids":[]
    });
    let admin_problems = format!("{}/api/admin/problems", node.base);
    let edited = data(
        client
            .put(format!("{admin_problems}/{}", seed.problems[2]))
            .json(&request),
    )
    .await?;
    assert_eq!(edited["user_status"], "CE");
    assert_eq!(edited["ce_count"], 2);
    super::admin_problem_catalog::assert_no_audit_fields(&edited);
    let created = data(client.post(admin_problems).json(&request)).await?;
    assert_eq!(created["user_status"], Value::Null);
    assert_eq!(created["ce_count"], 0);
    super::admin_problem_catalog::assert_no_audit_fields(&created);
    let body = data(client.get(format!("{}/api/submissions?language_id=48", node.base))).await?;
    assert_submission(&body["items"][0], seed.legacy_submission, "C++ 11 (Legacy)");
    for (id, name) in [
        (seed.legacy_submission, "C++ 11 (Legacy)"),
        (seed.unknown_language_submission, "4048"),
    ] {
        let result = data(client.get(format!("{}/api/submissions/{id}", node.base))).await?;
        assert_submission(&result, id, name);
    }
    let languages = data(client.get(format!("{}/api/languages", node.base))).await?;
    assert!(!languages
        .as_array()
        .ok_or("missing languages")?
        .iter()
        .any(|row| row["id"] == 48));

    let contest = format!("{}{}", node.base, seed.contest_path());
    let body = data(client.get(format!("{contest}/problems"))).await?;
    let rows = body.as_array().ok_or("missing contest lineup")?;
    for (row, (progress, status)) in rows.iter().zip([
        (json!("accepted"), json!("AC")),
        (json!("attempted"), Value::Null),
        (json!("attempted"), json!("TLE")),
        (Value::Null, Value::Null),
    ]) {
        assert_eq!(row["progress"], progress);
        assert_eq!(row["user_status"], status);
    }
    assert_eq!(rows.len(), 4);

    let epochs = load_cache_epochs(
        db,
        &[
            ("contest_create", 0),
            ("contest_meta", seed.contest),
            ("languages_global", 0),
        ],
    )
    .await?;
    let tag = format!(
        "{}:{}:e{}_{}_{}",
        SharedCacheFamily::ContestInfoStatic.tag_prefix(),
        seed.contest,
        epochs[0],
        epochs[1],
        epochs[2]
    );
    prewarm(&mut fixture.redis_conn().await?, &tag, json!({
        "schema_ver": 1, "epoch_tuple": format!("e{}_{}_{}", epochs[0], epochs[1], epochs[2]),
        "published_at_ms": 1, "valid_until_ms": null,
        "entry": { "kind":"found", "value": {
            "row": {
                "title":"Legacy contest title", "description":null, "has_password":false,
                "creator_id":seed.user, "creator_username":USER, "creator_nickname":"Classic nickname",
                "access_mode":"public", "is_visible":true, "start_time":"2026-01-01T10:00:00Z",
                "end_time":"2026-01-01T12:00:00Z", "problem_count":4, "hide_admin_in_rank":false,
                "open_case_result":false, "code_share":false
            }, "languages": []
        }}
    })).await?;
    let updated = serde_json::to_value(seed.updated_at)?;
    let overview = data(client.get(contest)).await?;
    assert_eq!(overview["title"], "Classic contest");
    assert_eq!(overview["updated_at"], updated);
    assert_loaders(&[node], &tag, 1).await?;
    let admin =
        data(client.get(format!("{}/api/admin/contests/{}", node.base, seed.contest))).await?;
    assert_eq!(admin["updated_at"], updated);
    let hall = data(client.get(format!("{}/api/contests", node.base))).await?;
    assert_eq!(hall["items"][0]["updated_at"], updated);
    Ok(())
}

fn assert_submission(row: &Value, id: SubmissionId, language: &str) {
    assert_eq!(row["submit_id"], id.get());
    assert_eq!(row["username"], USER);
    assert_eq!(row["nickname"], "Classic nickname");
    assert_eq!(row["language_name"], language);
}
