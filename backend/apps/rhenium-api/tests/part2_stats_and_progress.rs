use axum::{body, extract::FromRef, http::Request, middleware, Router};
use redis::AsyncCommands;
use rhenium_auth::{require_auth_middleware, AuthSession, SessionStore};
use rhenium_core::{JudgeStatus, SubmissionId, UserId};
use rhenium_infra::{
    cache::{CacheClient, JudgeStatusCache, RedisKey},
    db::bump_cache_epoch,
};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const VERDICTS: [&str; 6] = [
    "ac_count",
    "wa_count",
    "tle_count",
    "mle_count",
    "re_count",
    "ce_count",
];

#[derive(Clone, FromRef)]
struct TestState {
    pool: PgPool,
    cache: CacheClient,
}

impl TestState {
    fn router(&self, sessions: SessionStore) -> Router {
        Router::new()
            .nest("/api", rhenium_problem::problem_optional_routes())
            .nest("/api", rhenium_contest::contest_optional_routes())
            .nest("/api", rhenium_submission::submission_optional_routes())
            .nest("/api/users", rhenium_user::user_public_routes())
            .route_layer(middleware::from_fn_with_state(
                sessions,
                require_auth_middleware,
            ))
            .with_state(self.clone())
    }
}

struct Fixture {
    state: TestState,
    authoritative: Router,
    fallback: Router,
    admin: String,
    student: String,
    student_id: UserId,
    creator: UserId,
    practice: i64,
    hidden: i64,
    contest: i64,
}

impl Fixture {
    async fn new() -> TestResult<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(4)
            .connect(&std::env::var("RHENIUM_PART2_PG_URL")?)
            .await?;
        let redis = redis::Client::open(std::env::var("RHENIUM_PART2_REDIS_URL")?)?;
        let cache = CacheClient::new(redis::aio::ConnectionManager::new(redis).await?);
        let keys: i64 = redis::cmd("DBSIZE")
            .query_async(&mut cache.redis_conn())
            .await?;
        let accounts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_account")
            .fetch_one(&pool)
            .await?;
        if keys != 0 || accounts != 0 {
            return Err(
                "Part 2 tests require isolated empty Redis and freshly migrated PostgreSQL".into(),
            );
        }
        let sessions = SessionStore::new(cache.clone());
        let admin_id = account(&pool, "part2_admin").await?;
        let student_id = account(&pool, "part2_student").await?;
        let creator = account(&pool, "part2_creator").await?;
        sqlx::query(
            "INSERT INTO user_role (user_id, role_id) SELECT $1,id FROM role WHERE code='sysadmin'",
        )
        .bind(admin_id)
        .execute(&pool)
        .await?;
        sqlx::query(
            "INSERT INTO user_role (user_id, role_id) SELECT $1,id FROM role WHERE code='user'",
        )
        .bind(student_id)
        .execute(&pool)
        .await?;
        let admin = session(&sessions, admin_id, "part2_admin", "sysadmin").await?;
        let student = session(&sessions, student_id, "part2_student", "user").await?;
        let practice = problem(&pool, creator, "P2000", 1).await?;
        let hidden = problem(&pool, creator, "P2001", 2).await?;
        let contest: i64 = sqlx::query_scalar(
            "INSERT INTO contest(creator_id,title,start_time,end_time)
             VALUES ($1,'Statistics contest',NOW()-INTERVAL '1 hour',NOW()+INTERVAL '1 hour')
             RETURNING id",
        )
        .bind(admin_id)
        .fetch_one(&pool)
        .await?;
        sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES ($1,$2,1),($1,$3,0)")
            .bind(contest).bind(practice).bind(hidden).execute(&pool).await?;
        let state = TestState { pool, cache };
        let fallback = state.router(sessions.clone());
        let authoritative = state.router(sessions.with_epoch_pool(state.pool.clone()));
        Ok(Self {
            state,
            authoritative,
            fallback,
            admin,
            student,
            student_id,
            creator,
            practice,
            hidden,
            contest,
        })
    }
}

async fn account(pool: &PgPool, name: &str) -> TestResult<UserId> {
    Ok(sqlx::query_scalar(
        "INSERT INTO user_account(username,password_hash,nickname,password_initialized)
         VALUES ($1,'test fixture',$1,TRUE) RETURNING id",
    )
    .bind(name)
    .fetch_one(pool)
    .await?)
}

async fn session(
    store: &SessionStore,
    user_id: UserId,
    name: &str,
    role: &str,
) -> TestResult<String> {
    Ok(store
        .issue_session(&AuthSession {
            user_id,
            username: name.to_owned(),
            roles: vec![role.to_owned()],
            perms: Vec::new(),
            login_ip: None,
            login_at: None,
        })
        .await?
        .token)
}

async fn problem(
    pool: &PgPool,
    creator: UserId,
    display: &str,
    visibility: i16,
) -> TestResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO problem(title,display_id,visibility,judge_mode,created_by)
         VALUES ($1,$1,$2,'spj',$3) RETURNING id",
    )
    .bind(display)
    .bind(visibility)
    .bind(creator)
    .fetch_one(pool)
    .await?)
}

async fn get(router: &Router, token: Option<&str>, path: &str, status: u16) -> TestResult<Value> {
    let mut request = Request::builder().uri(path);
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(body::Body::empty())?)
        .await?;
    let actual_status = response.status().as_u16();
    let payload: Value =
        serde_json::from_slice(&body::to_bytes(response.into_body(), 128 * 1024).await?)?;
    assert_eq!(actual_status, status, "{path}: {payload}");
    Ok(payload)
}

async fn problem_statistics(f: &Fixture) -> TestResult {
    let mut redis = f.state.cache.redis_conn();
    let hidden = format!("/api/problems/{}/statistics", f.hidden);
    let hidden_key = RedisKey::CacheV2Data(&format!("prob_stat_{}_e0", f.hidden)).as_key();
    assert_eq!(
        get(&f.authoritative, None, &hidden, 401).await?["code"],
        "AUTH_UNAUTHORIZED"
    );
    get(&f.authoritative, Some(&f.admin), &hidden, 200).await?;
    let cached: String = redis.get(&hidden_key).await?;
    for router in [&f.authoritative, &f.fallback] {
        let denial = get(router, Some(&f.student), &hidden, 403).await?;
        assert_eq!(denial["code"], "PROBLEM_HIDDEN");
        assert_eq!(redis.get::<_, String>(&hidden_key).await?, cached);
        let missing = "/api/problems/999999/statistics";
        assert_eq!(
            get(router, Some(&f.student), missing, 404).await?["code"],
            "PROBLEM_NOT_FOUND"
        );
        assert!(
            !redis
                .exists::<_, bool>(RedisKey::CacheV2Data("prob_stat_999999_e0").as_key())
                .await?
        );
    }

    let practice = format!("/api/problems/{}/statistics", f.practice);
    let counts = get(&f.authoritative, Some(&f.student), &practice, 200).await?;
    for key in VERDICTS.into_iter().chain(["submission_count"]) {
        assert_eq!(counts["data"][key], 0);
    }
    let practice_key = RedisKey::CacheV2Data(&format!("prob_stat_{}_e0", f.practice)).as_key();
    let mut tx = f.state.pool.begin().await?;
    sqlx::query("UPDATE problem SET visibility=2 WHERE id=$1")
        .bind(f.practice)
        .execute(&mut *tx)
        .await?;
    bump_cache_epoch(&mut tx, "problem_display", f.practice).await?;
    tx.commit().await?;
    for router in [&f.authoritative, &f.fallback] {
        assert_eq!(
            get(router, Some(&f.student), &practice, 403).await?["code"],
            "PROBLEM_HIDDEN"
        );
    }
    assert!((1..=30_000).contains(&redis.pttl::<_, i64>(practice_key).await?));
    get(&f.authoritative, Some(&f.admin), &practice, 200).await?;
    let mut tx = f.state.pool.begin().await?;
    sqlx::query("UPDATE problem SET visibility=1 WHERE id=$1")
        .bind(f.practice)
        .execute(&mut *tx)
        .await?;
    bump_cache_epoch(&mut tx, "problem_display", f.practice).await?;
    tx.commit().await?;
    Ok(())
}

async fn contest_statistics(f: &Fixture) -> TestResult {
    let path = format!("/api/contests/{}/problems/statistics", f.contest);
    assert_eq!(
        get(&f.authoritative, None, &path, 401).await?["code"],
        "AUTH_UNAUTHORIZED"
    );
    assert_eq!(
        get(&f.authoritative, Some(&f.student), &path, 403).await?["code"],
        "CONTEST_ACCESS_DENIED"
    );
    assert_eq!(
        get(
            &f.authoritative,
            Some(&f.student),
            "/api/contests/999999/problems/statistics",
            404
        )
        .await?["code"],
        "CONTEST_NOT_FOUND"
    );
    let mut redis = f.state.cache.redis_conn();
    let tag = format!("c_pstat:{}:e0_0", f.contest);
    let key = RedisKey::CacheV2Data(&tag).as_key();
    assert!(!redis.exists::<_, bool>(&key).await?);
    let mut tx = f.state.pool.begin().await?;
    sqlx::query("INSERT INTO contest_user(contest_id,user_id) VALUES ($1,$2)")
        .bind(f.contest)
        .bind(f.student_id)
        .execute(&mut *tx)
        .await?;
    bump_cache_epoch(&mut tx, "contest_rel", f.contest).await?;
    tx.commit().await?;
    sqlx::query(
        "INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at)
         SELECT $1,$2,c.id,1,v.status,'test','127.0.0.1',v.created_at FROM contest c
         CROSS JOIN LATERAL (VALUES (0,c.start_time),(-1,c.end_time),(1,NOW()),(2,NOW()),
            (3,NOW()),(-2,NOW()),(7,NOW()),(0,c.start_time-INTERVAL '1 second'),
            (0,c.end_time+INTERVAL '1 second')) AS v(status,created_at) WHERE c.id=$3",
    )
    .bind(f.hidden).bind(f.student_id).bind(f.contest).execute(&f.state.pool).await?;

    let counts = get(&f.authoritative, Some(&f.student), &path, 200).await?;
    assert_eq!(counts["data"][0]["problem_id"], f.hidden);
    assert_eq!(counts["data"][0]["display_seq"], 0);
    assert_eq!(counts["data"][0]["submission_count"], 7);
    assert_eq!(counts["data"][1]["problem_id"], f.practice);
    assert_eq!(counts["data"][1]["submission_count"], 0);
    for verdict in VERDICTS {
        assert_eq!(counts["data"][0][verdict], 1);
        assert_eq!(counts["data"][1][verdict], 0);
    }
    assert!((1..=30_000).contains(&redis.pttl::<_, i64>(&key).await?));
    let mut tx = f.state.pool.begin().await?;
    sqlx::query("UPDATE contest SET start_time=NOW()+INTERVAL '1 minute' WHERE id=$1")
        .bind(f.contest)
        .execute(&mut *tx)
        .await?;
    bump_cache_epoch(&mut tx, "contest_meta", f.contest).await?;
    tx.commit().await?;
    assert_eq!(
        get(&f.authoritative, Some(&f.student), &path, 403).await?["code"],
        "CONTEST_NOT_STARTED"
    );
    let moved = get(&f.authoritative, Some(&f.admin), &path, 200).await?;
    assert_eq!(moved["data"][0]["submission_count"], 1);
    Ok(())
}

async fn metadata(f: &Fixture) -> TestResult {
    let paths = [
        format!("/api/problems/{}", f.practice),
        format!("/api/contests/{}/problems/0", f.contest),
    ];
    for path in &paths {
        let detail = get(&f.authoritative, Some(&f.admin), path, 200).await?;
        assert_eq!(detail["data"]["judge_mode"], "spj");
        assert_eq!(detail["data"]["creator_username"], "part2_creator");
        assert_eq!(detail["data"]["creator_nickname"], "part2_creator");
    }
    sqlx::query("UPDATE user_account SET nickname='New creator nickname' WHERE id=$1")
        .bind(f.creator)
        .execute(&f.state.pool)
        .await?;
    for path in &paths {
        let detail = get(&f.authoritative, Some(&f.admin), path, 200).await?;
        assert_eq!(detail["data"]["creator_nickname"], "New creator nickname");
    }
    sqlx::query("DELETE FROM user_account WHERE id=$1")
        .bind(f.creator)
        .execute(&f.state.pool)
        .await?;
    for path in &paths {
        let detail = get(&f.authoritative, Some(&f.admin), path, 200).await?;
        assert_eq!(detail["data"]["creator_username"], Value::Null);
        assert_eq!(detail["data"]["creator_nickname"], Value::Null);
    }
    Ok(())
}

async fn ranking(f: &Fixture) -> TestResult {
    let mut redis = f.state.cache.redis_conn();
    let legacy_key = RedisKey::CacheV2Data("user_rank_page_1_e0").as_key();
    let legacy = json!({
        "schema_ver": 1, "epoch_tuple": "e0", "published_at_ms": 0,
        "entry": {"kind": "found", "value": {
            "items": [{"rank": 1, "id": 1, "username": "stale", "nickname": "Stale",
                "avatar_url": null, "solved_count": 0, "submission_count": 0, "ac_count": 0,
                "last_solved_at": null, "roles": [{"code": "sysadmin", "name": "SysAdmin"}]}],
            "total": 1, "page": 1, "page_size": 20
        }}
    });
    redis
        .set_ex::<_, _, ()>(&legacy_key, legacy.to_string(), 60)
        .await?;
    let v2_key = RedisKey::CacheV2Data("user_rank_page_1_v2_e0").as_key();
    let mut v2 = legacy.clone();
    v2["epoch_tuple"] = json!("v2_e0");
    redis
        .set_ex::<_, _, ()>(&v2_key, v2.to_string(), 60)
        .await?;
    for size in [20, 10] {
        let path = format!("/api/users/rank?page=1&page_size={size}");
        let result = get(&f.authoritative, Some(&f.student), &path, 200).await?;
        let items = result["data"]["items"]
            .as_array()
            .ok_or("missing rank items")?;
        assert!(items.iter().any(|item| item["nickname"] == "part2_admin"));
        for item in items {
            for field in ["username", "email", "student_no", "roles", "is_admin"] {
                assert!(item.get(field).is_none(), "{field}");
            }
        }
    }
    let unversioned: String = redis.get(legacy_key).await?;
    assert_eq!(unversioned, legacy.to_string());
    assert_eq!(redis.get::<_, String>(&v2_key).await?, v2.to_string());
    let cached: String = redis
        .get(RedisKey::CacheV2Data("user_rank_page_1_v3_e0").as_key())
        .await?;
    let cached: Value = serde_json::from_str(&cached)?;
    assert!(cached["entry"]["value"]["items"][0]
        .get("username")
        .is_none());
    let profile = format!("/api/users/{}", f.student_id);
    let detail = get(&f.authoritative, Some(&f.student), &profile, 200).await?;
    assert_eq!(detail["data"]["roles"][0]["code"], "user");
    Ok(())
}

async fn submission_progress(f: &Fixture) -> TestResult {
    let id: SubmissionId = sqlx::query_scalar(
        "INSERT INTO submission(problem_id,user_id,language_id,status,code,client_ip)
         VALUES ($1,$2,1,7,'test','127.0.0.1') RETURNING id",
    )
    .bind(f.practice)
    .bind(f.student_id)
    .fetch_one(&f.state.pool)
    .await?;
    let list = get(&f.authoritative, Some(&f.student), "/api/submissions", 200).await?;
    assert_eq!(list["data"]["items"][0]["problem_display_id"], "P2000");
    let detail = get(
        &f.authoritative,
        Some(&f.student),
        &format!("/api/submissions/{id}"),
        200,
    )
    .await?;
    assert_eq!(detail["data"]["problem_display_id"], "P2000");
    let path = format!("/api/submissions/{id}/status");
    let check = |completed: Option<i32>, passed: Option<i32>, total: Option<i32>| {
        let path = path.as_str();
        async move {
            let status = get(&f.authoritative, Some(&f.student), path, 200).await?;
            assert_eq!(status["data"]["completed_cases"], json!(completed));
            assert_eq!(status["data"]["passed_cases"], json!(passed));
            assert_eq!(status["data"]["total_cases"], json!(total));
            Ok::<(), Box<dyn std::error::Error>>(())
        }
    };
    check(None, None, None).await?;
    let mut redis = f.state.cache.redis_conn();
    let key = RedisKey::SubmissionStatus(id).as_key();
    let legacy = json!({"submit_id": id, "submission_judge_version": 1, "status": 7,
        "passed_cases": 3, "total_cases": 5, "updated_at": 1});
    redis
        .set_ex::<_, _, ()>(&key, legacy.to_string(), 60)
        .await?;
    check(None, Some(3), Some(5)).await?;
    let mut legacy = legacy;
    legacy["completed_cases"] = Value::Null;
    redis
        .set_ex::<_, _, ()>(&key, legacy.to_string(), 60)
        .await?;
    check(None, Some(3), Some(5)).await?;
    let payload = |completed_cases, passed_cases| JudgeStatusCache {
        submit_id: id,
        submission_judge_version: 1,
        status: JudgeStatus::Judging,
        completed_cases,
        passed_cases: Some(passed_cases),
        total_cases: Some(5),
        time_ms: None,
        memory_kb: None,
        judger_node: None,
        updated_at: 1,
    };
    let upsert = |completed, passed| {
        let update = payload(completed, passed);
        async move { f.state.cache.upsert_submission_status_cas(&update).await }
    };
    assert!(!upsert(Some(0), 0).await?);
    check(None, Some(3), Some(5)).await?;
    assert!(upsert(Some(3), 3).await?);
    check(Some(3), Some(3), Some(5)).await?;
    assert!(upsert(Some(4), 3).await?);
    check(Some(4), Some(3), Some(5)).await?;

    redis.del::<_, ()>(&key).await?;
    assert!(upsert(Some(2), 1).await?);
    check(Some(2), Some(1), Some(5)).await?;
    assert!(!upsert(None, 2).await?);
    check(Some(2), Some(1), Some(5)).await?;
    assert!(upsert(None, 3).await?);
    check(Some(3), Some(3), Some(5)).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires dedicated migrated PostgreSQL and empty Redis via RHENIUM_PART2_{PG,REDIS}_URL"]
async fn statistics_privacy_metadata_and_mixed_progress() -> TestResult {
    tokio::time::timeout(std::time::Duration::from_secs(40), async {
        let fixture = Fixture::new().await?;
        problem_statistics(&fixture).await?;
        contest_statistics(&fixture).await?;
        metadata(&fixture).await?;
        ranking(&fixture).await?;
        submission_progress(&fixture).await
    })
    .await?
}

#[test]
fn statistics_openapi_security_matches_the_router() -> TestResult {
    let openapi: Value = serde_json::from_str(include_str!("../../../../contracts/openapi.json"))?;
    for route in [
        "/api/problems/{id}/statistics",
        "/api/contests/{id}/problems/statistics",
    ] {
        assert_eq!(
            openapi["paths"][route]["get"]["security"],
            json!([{"bearer_auth": []}, {"cookie_auth": []}])
        );
    }
    Ok(())
}
