use super::*;
use reqwest::Method;

pub(super) struct Catalog {
    pub tag: i64,
    pub problem: i64,
    pub contest: i64,
    pub language: i64,
    problem_body: Value,
    contest_body: Value,
}

impl Catalog {
    pub(super) async fn create(
        fixture: &Fixture,
        node: &Node,
        client: &Client,
        entrant_ids: &[i64],
    ) -> TestResult<Self> {
        let db = fixture.db().await?;
        let problem: i64 =
            sqlx::query_scalar("SELECT last_value + is_called::int FROM problem_id_seq")
                .fetch_one(&db)
                .await?;
        let contest: i64 =
            sqlx::query_scalar("SELECT last_value + is_called::int FROM contest_id_seq")
                .fetch_one(&db)
                .await?;
        for (path, code) in [
            (format!("/api/problems/{problem}"), "PROBLEM_NOT_FOUND"),
            (format!("/api/contests/{contest}"), "CONTEST_NOT_FOUND"),
        ] {
            rejected(
                client.get(format!("{}{path}", node.base)),
                StatusCode::NOT_FOUND,
                code,
            )
            .await?;
        }
        assert_negative(fixture, &format!("prob_st_v2:{problem}:")).await?;
        assert_negative(fixture, &format!("c_info:{contest}:")).await?;
        let language: i64 = sqlx::query_scalar("SELECT MIN(id) FROM language WHERE is_enabled")
            .fetch_one(&db)
            .await?;
        let tag = required_id(
            &send(
                client,
                Method::POST,
                &node.base,
                "/api/admin/tags",
                json!({"name":"Block3 tag","is_enabled":true}),
                StatusCode::CREATED,
            )
            .await?,
        )?;
        let problem_body = json!({
            "title":"Block3 problem","description":"Shared statement","examples":[],
            "visibility":1,"judge_mode":"default","time_limit_ms":1000,"memory_limit_mb":128,
            "stack_limit_mb":64,"remove_end_blank":false,"open_case_result":false,"code_share":false,
            "language_ids":[language],"tag_ids":[tag],
        });
        let created = send(
            client,
            Method::POST,
            &node.base,
            "/api/admin/problems",
            problem_body.clone(),
            StatusCode::CREATED,
        )
        .await?;
        let created_problem = required_id(&created)?;
        let now = time::OffsetDateTime::now_utc();
        let contest_body = json!({
            "title":"Block3 contest","description":"Protected description","access_mode":"protected",
            "password":"block3-entrant-password", "is_visible":true, "hide_admin_in_rank":true,
            "start_time":rhenium_core::UtcDateTime::from(now - time::Duration::minutes(5)),
            "end_time":rhenium_core::UtcDateTime::from(now + time::Duration::hours(1)),
            "language_ids":[language], "participant_ids":entrant_ids,
            "problems":[{"problem_id":created_problem,"display_seq":0,"time_limit_ms":2100,"memory_limit_mb":256,"stack_limit_mb":128}],
        });
        let created = send(
            client,
            Method::POST,
            &node.base,
            "/api/admin/contests",
            contest_body.clone(),
            StatusCode::CREATED,
        )
        .await?;
        assert_eq!(required_id(&created)?, contest);
        assert_eq!(created_problem, problem);
        Ok(Self {
            problem: created_problem,
            contest,
            tag,
            language,
            problem_body,
            contest_body,
        })
    }

    pub(super) async fn second_contest(&self, node: &Node, client: &Client) -> TestResult<i64> {
        let mut contest = self.contest_body.clone();
        contest["title"] = json!("Block3 second contest");
        contest["problems"][0]["time_limit_ms"] = json!(3200);
        contest["problems"][0]["memory_limit_mb"] = json!(384);
        contest["problems"][0]["stack_limit_mb"] = json!(160);
        required_id(
            &send(
                client,
                Method::POST,
                &node.base,
                "/api/admin/contests",
                contest,
                StatusCode::CREATED,
            )
            .await?,
        )
    }

    pub(super) fn paths(&self) -> [(String, String); 6] {
        let (pid, cid) = (self.problem, self.contest);
        [
            ("/api/tags".into(), "tags_en:".into()),
            (format!("/api/problems/{pid}"), format!("prob_st_v2:{pid}:")),
            (format!("/api/contests/{cid}"), format!("c_info:{cid}:")),
            (
                format!("/api/contests/{cid}/announcements"),
                format!("c_ann:{cid}:"),
            ),
            (
                format!("/api/contests/{cid}/problems"),
                format!("c_plist:{cid}:"),
            ),
            (
                format!("/api/contests/{cid}/problems/0"),
                format!("c_pdet_v2:{cid}:0:"),
            ),
        ]
    }

    pub(super) async fn announce(&self, client: &Client, node: &Node) -> TestResult {
        send(
            client,
            Method::POST,
            &node.base,
            &format!("/api/admin/contests/{}/announcements", self.contest),
            json!({"title":"Published announcement","content":"Block3 announcement"}),
            StatusCode::CREATED,
        )
        .await?;
        Ok(())
    }
}

pub(super) async fn run(fixture: &mut Fixture) -> TestResult {
    let a = fixture.start_node("a", true, "http://127.0.0.1:0").await?;
    let b = fixture.start_node("b", true, "http://127.0.0.1:0").await?;
    let admin = admin(fixture, &a).await?;
    let (entrant, student_a) = student(fixture, &a, "block3_entrant").await?;
    let (observer, student_b) = student(fixture, &b, "block3_observer").await?;
    let data = Catalog::create(fixture, &a, &admin, &[entrant]).await?;
    let db = fixture.db().await?;
    sqlx::query(
        "INSERT INTO user_solved_problem(user_id,problem_id,is_solved) VALUES ($1,$2,TRUE)",
    )
    .bind(entrant)
    .bind(data.problem)
    .execute(&db)
    .await?;
    sqlx::query(
        "INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip)
                 VALUES ($1,$2,$3,$4,0,'example','127.0.0.1')",
    )
    .bind(data.problem)
    .bind(entrant)
    .bind(data.contest)
    .bind(data.language)
    .execute(&db)
    .await?;

    let [tags, problem, overview, announcements, lineup, detail] = data.paths();
    for (path, prefix) in [&tags, &problem, &overview, &announcements, &lineup, &detail] {
        let count = if path == &tags.0 { 200 } else { 32 };
        burst(count, |i| {
            let client = student_a.clone();
            let base = if i % 2 == 0 { &a.base } else { &b.base }.clone();
            let path = path.clone();
            async move { get(&client, &base, &path).await }
        })
        .await?;
        // Count the current generations separately from the earlier negative entries.
        assert_loaders(&[&a, &b], &current_prefix(fixture, prefix).await?, 1).await?;
    }

    assert_eq!(
        get(&student_a, &a.base, &problem.0).await?["data"]["is_solved"],
        true
    );
    assert_eq!(
        get(&student_b, &b.base, &problem.0).await?["data"]["is_solved"],
        false
    );
    let enrolled = get(&student_a, &a.base, &overview.0).await?;
    let protected = get(&student_b, &b.base, &overview.0).await?;
    assert_eq!(enrolled["data"]["description"], "Protected description");
    assert_eq!(enrolled["data"]["solved_count"], 1);
    assert!(!enrolled["data"]["languages"]
        .as_array()
        .ok_or("missing languages")?
        .is_empty());
    assert_eq!(protected["data"]["description"], Value::Null);
    assert_eq!(protected["data"]["languages"], json!([]));
    assert_eq!(protected["data"]["is_registered"], false);
    assert_eq!(protected["data"]["solved_count"], 0);
    rejected(
        student_b.get(format!("{}{}", b.base, lineup.0)),
        StatusCode::FORBIDDEN,
        "CONTEST_ACCESS_DENIED",
    )
    .await?;
    send(
        &student_b,
        Method::POST,
        &b.base,
        &format!("{}/join", overview.0),
        json!({"password":"block3-entrant-password"}),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(
        get(&student_a, &a.base, &lineup.0).await?["data"][0]["progress"],
        "accepted"
    );
    let other = get(&student_b, &b.base, &lineup.0).await?;
    assert_eq!(other["data"][0]["progress"], Value::Null);
    assert_eq!(other["data"][0]["submission_count"], 1);
    assert_eq!(other["data"][0]["ac_count"], 1);
    assert_eq!(other["data"][0]["time_limit_ms"], 2100);

    data.announce(&admin, &a).await?;
    assert_eq!(
        get(&student_a, &b.base, &announcements.0).await?["data"][0]["title"],
        "Published announcement"
    );
    let keyword = format!("{}?keyword=Block3", tags.0);
    assert_eq!(
        get(&student_a, &b.base, &keyword).await?["data"][0]["id"],
        data.tag
    );
    assert_loaders(&[&a, &b], "tags_en:", 1).await?;
    let rank = format!("{}/rank", overview.0);
    get(&student_a, &b.base, &rank).await?;
    let before = get(&student_a, &b.base, &problem.0).await?;
    let version = before["data"]["judge_version"]
        .as_i64()
        .ok_or("missing judge version")?;
    let old_pair = (Some(1000), Some(version));
    let new_pair = (Some(1800), Some(version + 1));
    let pair = |response: &Value| {
        (
            response["data"]["time_limit_ms"].as_i64(),
            response["data"]["judge_version"].as_i64(),
        )
    };
    assert_eq!(pair(&before), old_pair);
    let mut edit = data.problem_body.clone();
    edit["title"] = json!("Edited problem");
    edit["time_limit_ms"] = json!(1800);
    let write_path = format!("/api/admin/problems/{}", data.problem);
    let start = std::sync::Arc::new(tokio::sync::Barrier::new(65));
    let (reads, written) = tokio::try_join!(
        burst(64, |_| {
            let (client, base, path) = (student_a.clone(), b.base.clone(), problem.0.clone());
            let start = start.clone();
            async move {
                start.wait().await;
                get(&client, &base, &path).await
            }
        }),
        async {
            start.wait().await;
            send(
                &admin,
                Method::PUT,
                &a.base,
                &write_path,
                edit,
                StatusCode::OK,
            )
            .await
        },
    )?;
    assert_eq!(pair(&written), new_pair);
    for response in reads {
        let actual = pair(&response);
        assert!(
            [old_pair, new_pair].contains(&actual),
            "mixed problem detail: {actual:?}"
        );
    }
    assert_eq!(pair(&get(&student_a, &b.base, &problem.0).await?), new_pair);
    for (path, pointer) in [
        (problem.0.as_str(), "/data/title"),
        (lineup.0.as_str(), "/data/0/title"),
        (detail.0.as_str(), "/data/title"),
        (rank.as_str(), "/data/problems/0/title"),
    ] {
        assert_eq!(
            get(&student_a, &b.base, path).await?.pointer(pointer),
            Some(&json!("Edited problem"))
        );
    }
    let tags_epoch = rhenium_infra::db::load_cache_epochs(&db, &[("tags_global", 0)]).await?;
    rejected(
        admin
            .post(format!("{}/api/admin/tags", a.base))
            .json(&json!({"name":"Block3 tag","is_enabled":true})),
        StatusCode::CONFLICT,
        "TAG_ALREADY_EXISTS",
    )
    .await?;
    rejected(
        admin.delete(format!("{}/api/admin/tags/999999", a.base)),
        StatusCode::NOT_FOUND,
        "TAG_NOT_FOUND",
    )
    .await?;
    assert_eq!(
        rhenium_infra::db::load_cache_epochs(&db, &[("tags_global", 0)]).await?,
        tags_epoch
    );
    send(
        &admin,
        Method::PUT,
        &a.base,
        &format!("/api/admin/tags/{}", data.tag),
        json!({"name":"Edited tag","is_enabled":true}),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(
        get(&student_a, &b.base, &tags.0).await?["data"][0]["name"],
        "Edited tag"
    );
    assert_eq!(
        get(&student_a, &b.base, &problem.0).await?["data"]["tags"][0]["name"],
        "Edited tag"
    );

    let creator = required_id(&get(&admin, &a.base, "/api/users/me").await?)?;
    for (path, name) in [
        ("/api/users/me".to_owned(), "Self edit"),
        (format!("/api/admin/users/{creator}"), "Admin edit"),
    ] {
        send(
            &admin,
            Method::PUT,
            &a.base,
            &path,
            json!({"nickname":name}),
            StatusCode::OK,
        )
        .await?;
        assert_eq!(
            get(&student_a, &b.base, &overview.0).await?["data"]["creator_nickname"],
            name
        );
        let scopes = [("contest_meta", data.contest)];
        let epoch = rhenium_infra::db::load_cache_epochs(&db, &scopes).await?;
        send(
            &admin,
            Method::PUT,
            &a.base,
            &path,
            json!({"nickname":name}),
            StatusCode::OK,
        )
        .await?;
        assert_eq!(
            rhenium_infra::db::load_cache_epochs(&db, &scopes).await?,
            epoch
        );
    }

    let rows = get(&student_a, &b.base, &rank).await?;
    assert!(rank_has(&rows, observer));
    let role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='sysadmin'")
        .fetch_one(&db)
        .await?;
    send(
        &admin,
        Method::PUT,
        &a.base,
        &format!("/api/admin/users/{observer}/roles"),
        json!({"role_ids":[role]}),
        StatusCode::OK,
    )
    .await?;
    assert!(!rank_has(&get(&student_a, &b.base, &rank).await?, observer));

    let missing = format!("{}/problems/1", overview.0);
    rejected(
        student_a.get(format!("{}{missing}", a.base)),
        StatusCode::NOT_FOUND,
        "PROBLEM_NOT_FOUND",
    )
    .await?;
    assert_negative(fixture, &format!("c_pdet_v2:{}:1:", data.contest)).await?;
    let mut edited_contest = data.contest_body.clone();
    edited_contest["problems"][0]["time_limit_ms"] = json!(2400);
    send(
        &admin,
        Method::PUT,
        &a.base,
        &format!("/api/admin/contests/{}", data.contest),
        edited_contest,
        StatusCode::OK,
    )
    .await?;
    assert_eq!(
        get(&student_a, &b.base, &detail.0).await?["data"]["time_limit_ms"],
        2400
    );
    Ok(())
}

fn rank_has(body: &Value, user: i64) -> bool {
    body["data"]["rows"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|row| row["user_id"] == user))
}

pub(super) async fn shared_keys(fixture: &Fixture, prefix: &str) -> TestResult<Vec<String>> {
    let mut redis = fixture.redis().await?;
    let mut cursor = 0_u64;
    let mut keys = Vec::new();
    loop {
        let (next, page): (u64, Vec<String>) = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg(format!("rhenium:cache:v2:{{{prefix}*}}:d"))
            .query_async(&mut redis)
            .await?;
        keys.extend(page);
        cursor = next;
        if cursor == 0 {
            break;
        }
    }
    keys.sort_unstable();
    Ok(keys)
}

async fn current_prefix(fixture: &Fixture, prefix: &str) -> TestResult<String> {
    let mut conn = fixture.redis().await?;
    for key in shared_keys(fixture, prefix).await? {
        let value: Option<String> = redis::cmd("GET").arg(&key).query_async(&mut conn).await?;
        if let Some(value) = value {
            let value: Value = serde_json::from_str(&value)?;
            if value["entry"]["kind"] == "found" {
                return Ok(key
                    .trim_start_matches("rhenium:cache:v2:{")
                    .trim_end_matches("}:d")
                    .to_owned()
                    + "\"");
            }
        }
    }
    Err(format!("no positive shared key for {prefix}").into())
}

async fn assert_negative(fixture: &Fixture, prefix: &str) -> TestResult {
    let keys = shared_keys(fixture, prefix).await?;
    assert_eq!(keys.len(), 1, "{prefix} keys");
    let mut conn = fixture.redis().await?;
    let ttl: i64 = redis::cmd("PTTL")
        .arg(&keys[0])
        .query_async(&mut conn)
        .await?;
    let raw: String = redis::cmd("GET")
        .arg(&keys[0])
        .query_async(&mut conn)
        .await?;
    assert!((1..=30_000).contains(&ttl), "negative TTL was {ttl}");
    assert_eq!(
        serde_json::from_str::<Value>(&raw)?["entry"]["kind"],
        "not_found"
    );
    Ok(())
}
