#[path = "rejudge_fixture/channels.rs"]
mod channels;

#[path = "rejudge_fixture/mod.rs"]
mod fixture;

use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use fixture::{decode, Fixture, TestResult};
use rhenium_core::{ErrorCode, InternalJudgeTask, SubmissionId};
use rhenium_infra::cache::RedisKey;
use serde_json::json;

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn empty_practice_rejudge_is_audited_and_checks_scope_access() -> TestResult {
    let fixture = Fixture::start(None).await?;
    let contest = fixture.seed(2, 8).await?;
    let problem: i64 = sqlx::query_scalar(
        "SELECT problem_id FROM submission WHERE contest_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(contest)
    .fetch_one(&fixture.db)
    .await?;
    let before = fixture.rows(contest).await?;
    let practice_only = json!({"scope":"problem","problem_id":problem,"include_contest":false});
    let (status, body) = decode(
        fixture
            .request("/api/admin/rejudge", practice_only.clone())?
            .wait_with_output()
            .await?,
    )?;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"], json!({"total_count":0,"failed_count":0}));

    for (scope, code) in [
        (
            json!({"scope":"problem","problem_id":i64::MAX,"include_contest":false}),
            ErrorCode::ProblemNotFound,
        ),
        (
            json!({"scope":"submission","submit_id":i64::MAX}),
            ErrorCode::SubmissionNotFound,
        ),
    ] {
        let (status, body) = decode(
            fixture
                .request("/api/admin/rejudge", scope)?
                .wait_with_output()
                .await?,
        )?;
        assert_eq!(status, 404, "{body}");
        assert_eq!(body["code"], json!(code));
    }

    let audits: Vec<serde_json::Value> =
        sqlx::query_scalar("SELECT detail FROM operation_log WHERE op_type = 'REJUDGE'")
            .fetch_all(&fixture.db)
            .await?;
    assert_eq!(audits, [json!({"scope":practice_only,"total_count":0})]);

    // A teacher can reach the rejudge handler, but must own this problem.
    sqlx::raw_sql(
        "INSERT INTO user_account (username, nickname, password_hash, password_initialized)
         SELECT 'item63_other_teacher', 'Other teacher', u.password_hash, TRUE
         FROM problem p JOIN user_account u ON u.id = p.created_by ORDER BY p.id LIMIT 1;
         INSERT INTO user_role (user_id, role_id)
         SELECT u.id, r.id FROM user_account u CROSS JOIN role r
         WHERE u.username = 'item63_other_teacher' AND r.code = 'teacher';",
    )
    .execute(&fixture.db)
    .await?;
    fixture.login_as("item63_other_teacher").await?;
    let (status, body) = decode(
        fixture
            .request("/api/admin/rejudge", practice_only)?
            .wait_with_output()
            .await?,
    )?;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], json!(ErrorCode::PermForbidden));
    assert_eq!(fixture.rows(contest).await?, before);
    assert_eq!(fixture.queue_count().await?, 0);
    let audit_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM operation_log WHERE op_type = 'REJUDGE'")
            .fetch_one(&fixture.db)
            .await?;
    assert_eq!(audit_count, 1);
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn rejudge_historical_contest_submissions_and_validate_judge_metadata() -> TestResult {
    let fixture = Fixture::start(None).await?;
    let contest = fixture.seed(2, 8).await?;
    let (submission, problem, language): (SubmissionId, i64, i64) = sqlx::query_as(
        "SELECT id, problem_id, language_id FROM submission WHERE contest_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(contest)
    .fetch_one(&fixture.db)
    .await?;
    sqlx::query(
        "UPDATE problem SET time_limit_ms = 2522, memory_limit_mb = 321, stack_limit_mb = 23 WHERE id = $1",
    )
    .bind(problem)
    .execute(&fixture.db)
    .await?;
    let other_problem: i64 = sqlx::query_scalar(
        "UPDATE contest_problem SET time_limit_ms = 9100, memory_limit_mb = 416, stack_limit_mb = 12
         WHERE contest_id = $1 AND problem_id <> $2 RETURNING problem_id",
    )
    .bind(contest)
    .bind(problem)
    .fetch_one(&fixture.db)
    .await?;
    sqlx::query("DELETE FROM contest_problem WHERE contest_id = $1 AND problem_id = $2")
        .bind(contest)
        .bind(problem)
        .execute(&fixture.db)
        .await?;
    let by_problem = json!({"scope":"problem","problem_id":problem,"include_contest":true});
    let by_submission = json!({"scope":"submission","submit_id":submission});
    for (scope, version, count) in [
        (by_problem.clone(), 2, 1),
        (by_submission.clone(), 3, 1),
        (json!({"scope":"contest","contest_id":contest}), 4, 2),
    ] {
        let (status, body) = decode(
            fixture
                .request("/api/admin/rejudge", scope)?
                .wait_with_output()
                .await?,
        )?;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["data"]["total_count"], count);
        assert_eq!(body["data"]["failed_count"], 0);
        let mut problems = BTreeSet::new();
        for _ in 0..count {
            let task = fixture.next_task().await?.ok_or("missing judge task")?;
            let limits = (
                task.time_limit_ms,
                task.memory_limit_mb,
                task.stack_limit_mb,
            );
            assert_eq!(task.contest_id.map(|id| id.get()), Some(contest));
            assert!(problems.insert(task.problem_id.get()));
            if task.submit_id == submission {
                assert_eq!(task.problem_id.get(), problem);
                assert_eq!(task.submission_judge_version, version);
                assert_eq!(limits, (2522, 321, 23));
            } else {
                assert_eq!(task.problem_id.get(), other_problem);
                assert_eq!(task.submission_judge_version, 2);
                assert_eq!(limits, (9100, 416, 12));
            }
        }
        assert!(problems.contains(&problem));
    }
    let before = fixture.rows(contest).await?;
    sqlx::query("UPDATE problem_case SET is_enabled = FALSE WHERE problem_id = $1")
        .bind(problem)
        .execute(&fixture.db)
        .await?;
    let (status, body) = decode(
        fixture
            .request("/api/admin/rejudge", by_problem)?
            .wait_with_output()
            .await?,
    )?;
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["code"], json!(ErrorCode::ProblemTestcaseMissing));
    assert_eq!(body["message"], format!("题目 #{problem} 缺少启用的测试点"));
    assert_eq!(fixture.rows(contest).await?, before);
    assert!(fixture.next_task().await?.is_none());

    sqlx::query("UPDATE problem_case SET is_enabled = FALSE WHERE problem_id = $1")
        .bind(other_problem)
        .execute(&fixture.db)
        .await?;
    let (status, body) = fixture.rejudge_status(contest).await?;
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["code"], json!(ErrorCode::ProblemTestcaseMissing));
    assert_eq!(
        body["message"],
        format!("题目 #{problem}、#{other_problem} 缺少启用的测试点")
    );
    assert_eq!(fixture.rows(contest).await?, before);
    assert!(fixture.next_task().await?.is_none());

    sqlx::query("DELETE FROM language WHERE id = $1")
        .bind(language)
        .execute(&fixture.db)
        .await?;
    let (status, body) = decode(
        fixture
            .request("/api/admin/rejudge", by_submission.clone())?
            .wait_with_output()
            .await?,
    )?;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body["code"],
        json!(ErrorCode::SubmissionLanguageUnsupported)
    );
    assert!(body["message"]
        .as_str()
        .ok_or("missing message")?
        .contains(&format!("#{language}")));
    assert_eq!(fixture.rows(contest).await?, before);
    assert!(fixture.next_task().await?.is_none());

    sqlx::query("DELETE FROM problem WHERE id = $1")
        .bind(problem)
        .execute(&fixture.db)
        .await?;
    let (status, body) = decode(
        fixture
            .request("/api/admin/rejudge", by_submission)?
            .wait_with_output()
            .await?,
    )?;
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["code"], json!(ErrorCode::ProblemNotFound));
    assert_eq!(fixture.rows(contest).await?, before);
    assert!(fixture.next_task().await?.is_none());
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn rejudge_3270_and_5000_with_large_shared_spj() -> TestResult {
    tokio::time::timeout(Duration::from_secs(150), pressure()).await?
}

async fn pressure() -> TestResult {
    let fixture = Fixture::start(None).await?;
    for count in [3270, 5000] {
        let contest = fixture.seed(count, 65_536).await?;
        let started = Instant::now();
        let response = fixture.rejudge(contest).await?;
        let elapsed = started.elapsed();
        assert_eq!(response["data"]["total_count"], count, "{response}");
        assert_eq!(response["data"]["failed_count"], 0, "{response}");
        let rows = fixture.rows(contest).await?;
        let mut actual = BTreeSet::new();
        for _ in 0..count {
            let task: InternalJudgeTask = fixture
                .next_task()
                .await?
                .ok_or("undispatched pending submission")?;
            assert_eq!(task.submission_judge_version, 2);
            assert_eq!(task.contest_id.map(|id| id.get()), Some(contest));
            assert_eq!(task.spj_code.as_ref().map(String::len), Some(65_536));
            assert!([50, 100].contains(&task.cases.len()));
            assert!(actual.insert(task.submit_id));
        }
        assert!(fixture.next_task().await?.is_none());
        assert_eq!(actual, pending_ids(rows, 2));
        eprintln!("rejudge {count}: HTTP {elapsed:?}, reconciled {count} broker and PG IDs at version 2, zero undispatched pending submissions");
    }
    Ok(())
}

fn pending_ids(
    rows: Vec<(SubmissionId, i64, i16)>,
    expected_version: i64,
) -> BTreeSet<SubmissionId> {
    rows.into_iter()
        .map(|(id, version, status)| {
            assert_eq!((version, status), (expected_version, 5));
            id
        })
        .collect()
}

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn rejudge_commit_failure_and_disconnect_barriers() -> TestResult {
    tokio::time::timeout(Duration::from_secs(75), cancellation()).await?
}

async fn cancellation() -> TestResult {
    let fixture = Fixture::start(None).await?;
    let contest = fixture.seed(129, 4096).await?;
    fixture.set_stats(b"before-rejudge").await?;
    sqlx::raw_sql(
        "CREATE FUNCTION block1a_commit_fail() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'fixture commit failure'; END $$;
         CREATE CONSTRAINT TRIGGER block1a_commit_fail AFTER UPDATE ON submission
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION block1a_commit_fail();",
    )
    .execute(&fixture.db)
    .await?;
    assert_eq!(fixture.rejudge_status(contest).await?.0, 500);
    assert!(fixture
        .rows(contest)
        .await?
        .iter()
        .all(|row| (row.1, row.2) == (1, 0)));
    assert_eq!(fixture.stats().await?, b"before-rejudge");
    assert!(fixture.next_task().await?.is_none());
    sqlx::raw_sql(
        "DROP TRIGGER block1a_commit_fail ON submission;
         CREATE FUNCTION block1a_commit_gate() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN PERFORM pg_advisory_xact_lock(72200953); RETURN NEW; END $$;
         CREATE CONSTRAINT TRIGGER block1a_commit_gate AFTER UPDATE ON submission
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION block1a_commit_gate();",
    )
    .execute(&fixture.db)
    .await?;

    let mut guard = fixture.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(72200953)")
        .execute(&mut *guard)
        .await?;
    let mut request = fixture.request_rejudge(contest).await?;
    fixture.wait_until(async || {
        Ok(sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory' AND objid = 72200953 AND NOT granted)").fetch_one(&fixture.db).await?)
    }).await?;
    assert!(fixture.rows(contest).await?.iter().all(|row| row.1 == 1));
    assert_eq!(fixture.stats().await?, b"before-rejudge");
    assert!(fixture.next_task().await?.is_none());
    request.kill().await?;
    guard.rollback().await?;
    assert_dispatched_after_drop(&fixture, contest, 2).await?;

    fixture.set_stats(b"before-invalidation").await?;
    let mut guard = fixture.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(72200953)")
        .execute(&mut *guard)
        .await?;
    let mut request = fixture.request_rejudge(contest).await?;
    // Pause writes after auth/session refresh has completed and COMMIT is waiting.
    fixture.wait_until(async || {
        Ok(sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory' AND objid = 72200953 AND NOT granted)").fetch_one(&fixture.db).await?)
    }).await?;
    fixture.redis(&["CLIENT", "PAUSE", "4000", "WRITE"]).await?;
    guard.rollback().await?;
    fixture
        .wait_until(async || Ok(fixture.rows(contest).await?.iter().all(|row| row.1 == 3)))
        .await?;
    assert_eq!(fixture.stats().await?, b"before-invalidation");
    assert!(fixture.next_task().await?.is_none());
    request.kill().await?;
    fixture.redis(&["CLIENT", "UNPAUSE"]).await?;
    assert_dispatched_after_drop(&fixture, contest, 3).await?;
    assert!(fixture.stats().await?.is_empty());
    eprintln!("commit failure rolled back without invalidation or publish; disconnect at deferred COMMIT and Redis invalidation preserved all 129 task IDs");
    Ok(())
}

async fn assert_dispatched_after_drop(fixture: &Fixture, contest: i64, version: i64) -> TestResult {
    fixture
        .wait_until(async || Ok(fixture.queue_count().await? == 129))
        .await?;
    let mut actual = BTreeSet::new();
    for _ in 0..129 {
        let task = fixture
            .next_task()
            .await?
            .ok_or("orphan after disconnected HTTP request")?;
        assert_eq!(task.submission_judge_version, version);
        assert!(actual.insert(task.submit_id));
    }
    assert_eq!(actual, pending_ids(fixture.rows(contest).await?, version));
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn rejudge_compensation_preserves_advanced_rows_and_accounts_for_failures() -> TestResult {
    tokio::time::timeout(Duration::from_secs(60), compensation()).await?
}

async fn compensation() -> TestResult {
    let fixture = Fixture::start(None).await?;
    let contest = fixture.seed(9, 1024).await?;
    let rows = fixture.rows(contest).await?;
    let stale = rows[0].0;
    fixture
        .redis(&[
            "SET",
            &fixture.status_key(stale),
            &json!({
                "submit_id": stale, "submission_judge_version": 3, "status": 6, "updated_at": 1,
            })
            .to_string(),
        ])
        .await?;
    let broken_cache = rows[1].0;
    fixture
        .redis(&["LPUSH", &fixture.status_key(broken_cache), "wrong-type"])
        .await?;

    // Move selected rows atomically with the reset, ahead of compensation.
    sqlx::raw_sql(
        "CREATE TABLE block1a_cas_plan(id bigint PRIMARY KEY, status smallint, next_version boolean);
         CREATE FUNCTION block1a_cas_fixture() RETURNS trigger LANGUAGE plpgsql AS $$
         DECLARE plan block1a_cas_plan;
         BEGIN
           SELECT * INTO plan FROM block1a_cas_plan WHERE id = NEW.id;
           IF FOUND THEN
             IF NEW.status = 10 AND plan.status IS NULL THEN RAISE EXCEPTION 'fixture CAS write failure'; END IF;
             IF NEW.status = 5 AND OLD.status = 0 THEN
               NEW.status := COALESCE(plan.status, NEW.status);
               NEW.judge_version := NEW.judge_version + plan.next_version::int;
             END IF;
           END IF;
           RETURN NEW;
         END $$;
         CREATE TRIGGER block1a_cas_fixture BEFORE UPDATE ON submission FOR EACH ROW EXECUTE FUNCTION block1a_cas_fixture();",
    ).execute(&fixture.db).await?;
    for (index, status) in [
        (2, Some(6_i16)),
        (3, Some(7)),
        (4, Some(0)),
        (5, Some(5)),
        (6, None),
    ] {
        sqlx::query("INSERT INTO block1a_cas_plan VALUES ($1,$2,$3)")
            .bind(rows[index].0)
            .bind(status)
            .bind(index == 5)
            .execute(&fixture.db)
            .await?;
    }
    fixture.unbind_tasks().await?;
    let response = fixture.rejudge(contest).await?;
    assert_eq!(response["data"]["failed_count"], 8, "{response}");
    let actual = fixture.rows(contest).await?;
    assert_eq!(
        actual.iter().map(|row| (row.1, row.2)).collect::<Vec<_>>(),
        [
            (2, 5),
            (2, 10),
            (2, 6),
            (2, 7),
            (2, 0),
            (3, 5),
            (2, 5),
            (2, 10),
            (2, 10)
        ]
    );
    assert!(fixture.next_task().await?.is_none());
    let records = fixture.error_records(9).await?;
    let get = |id: SubmissionId, stage: &str| {
        records
            .iter()
            .find(|record| record["submit_id"] == id.get() && record["stage"] == stage)
    };
    assert!(records
        .iter()
        .all(|record| record["submit_id"] != stale.get()));
    let redis = get(broken_cache, "redis_index").ok_or("missing Redis error")?;
    assert_eq!(redis["error_kind"], "Redis");
    for row in &rows[2..] {
        let failed = get(row.0, "mq_publish").ok_or("missing publish failure")?;
        assert_eq!(failed["error_kind"], "Rejected");
        assert_eq!(failed["delivery_uncertain"], false);
        assert_eq!(failed["judge_version"], 2);
    }
    let secondary = get(rows[6].0, "compensation").ok_or("missing secondary CAS write error")?;
    assert_eq!(secondary["error_kind"], "Database");
    for row in &rows[7..] {
        let status: serde_json::Value =
            serde_json::from_slice(&fixture.redis(&["GET", &fixture.status_key(row.0)]).await?)?;
        assert_eq!(status["status"], 10);
        assert_eq!(status["submission_judge_version"], 2);
        let pending = fixture
            .redis(&[
                "ZSCORE",
                &RedisKey::JudgePendingQueue.as_key(),
                &row.0.to_string(),
            ])
            .await?;
        assert!(
            pending.is_empty(),
            "compensated submission remained in the pending index"
        );
    }
    eprintln!("reconciled 9 IDs: stale skipped, Redis failure compensated, four CAS misses preserved, one CAS write error logged and two later rows compensated");
    Ok(())
}
