use super::*;
use rhenium_core::UserId;
use rhenium_infra::cache::RedisKey;

const USER: &str = "e2e_policy_user";
const NEW_USER: &str = "e2e_policy_new";
const SETTINGS: &str = "/api/admin/system-configs";

struct Peer {
    child: Child,
    url: String,
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn peer(fixture: &Fixture) -> TestResult<Peer> {
    let bind = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let peer = Peer {
        child: fixture.launch_api(bind, true)?,
        url: format!("http://{bind}"),
    };
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&fixture.client, &peer.url).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await?;
    Ok(peer)
}

pub(crate) async fn update_policy(
    f: &Fixture,
    admin: &Client,
    key: &str,
    value: Value,
) -> TestResult {
    let rows = get(admin, f, SETTINGS).await?;
    let revision = rows["data"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["key"] == key))
        .and_then(|row| row["revision"].as_str())
        .ok_or("policy revision missing")?;
    envelope(
        admin
            .put(format!("{}{SETTINGS}/{key}", f.base_url))
            .json(&json!({"expected_revision": revision, "value": value})),
        StatusCode::OK,
    )
    .await?;
    Ok(())
}

fn register(
    client: &Client,
    base: &str,
    name: &str,
    student_no: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut body = json!({"username": name, "password": STUDENT_PASSWORD});
    if let Some(student_no) = student_no {
        body["student_no"] = json!(student_no);
    }
    client.post(format!("{base}/api/auth/register")).json(&body)
}

pub(crate) async fn rejected(
    request: reqwest::RequestBuilder,
    status: StatusCode,
    code: &str,
) -> TestResult<Value> {
    let response = request.send().await?;
    let received = response.status();
    let body: Value = response.json().await?;
    assert_eq!(
        received, status,
        "unexpected response code {}",
        body["code"]
    );
    assert_eq!(body["code"], code);
    Ok(body["data"].clone())
}

async fn account_snapshot(db: &PgPool, id: UserId) -> TestResult<Value> {
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'account', to_jsonb(u) - 'password_hash',
            'profile_epoch', (SELECT version FROM cache_epoch WHERE scope='user_profile' AND entity_id=u.id)
        ) FROM user_account u WHERE id=$1",
    ).bind(id).fetch_one(db).await?)
}

async fn registration_snapshot(db: &PgPool) -> TestResult<Value> {
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'accounts', (SELECT COUNT(*) FROM user_account),
            'roles', (SELECT COUNT(*) FROM user_role),
            'stats', (SELECT COUNT(*) FROM user_statistics),
            'epoch', (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)
        )",
    )
    .fetch_one(db)
    .await?)
}

async fn registration(
    f: &Fixture,
    admin: &Client,
    remote: &str,
    user: &Client,
    db: &PgPool,
) -> TestResult {
    let write = |number| register(&f.client, remote, NEW_USER, number);
    let policy_url = format!("{remote}/api/auth/registration-policy");
    let before = registration_snapshot(db).await?;
    update_policy(
        f,
        admin,
        "auth.policy",
        json!({"allow_register":false,"require_student_no":false}),
    )
    .await?;
    assert_eq!(
        envelope(f.client.get(&policy_url), StatusCode::OK).await?["data"]["allow_register"],
        false
    );
    rejected(
        write(Some("C1-2026")),
        StatusCode::FORBIDDEN,
        "PERM_FORBIDDEN",
    )
    .await?;
    assert_eq!(registration_snapshot(db).await?, before);
    envelope(user.get(format!("{remote}/api/users/me")), StatusCode::OK).await?;
    envelope(
        admin
            .post(format!("{}/api/admin/users", f.base_url))
            .json(&json!({"username":"e2e_policy_managed","password":STUDENT_PASSWORD})),
        StatusCode::CREATED,
    )
    .await?;
    let existing = login(&f.client, remote, "e2e_policy_managed", STUDENT_PASSWORD).await?;
    assert_eq!(existing.status(), StatusCode::OK);
    let managed = authenticated_client(existing).await?;
    let changed = managed
        .put(format!("{remote}/api/users/me/password/first"))
        .json(&json!({"new_password":"E2e-policy-replacement-42!"}))
        .send()
        .await?;
    assert_eq!(changed.status(), StatusCode::OK);
    let before = registration_snapshot(db).await?;

    // Corrupt only the disposable row to prove GET and POST share the fail-closed parser.
    sqlx::query("UPDATE system_config SET value = $1 WHERE key = 'auth.policy'")
        .bind(json!({"allow_register":"false"}))
        .execute(db)
        .await?;
    rejected(
        f.client.get(&policy_url),
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
    )
    .await?;
    rejected(
        write(Some("C1-2026")),
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
    )
    .await?;
    assert_eq!(registration_snapshot(db).await?, before);

    update_policy(
        f,
        admin,
        "auth.policy",
        json!({"allow_register":true,"require_student_no":true}),
    )
    .await?;
    assert_eq!(
        envelope(f.client.get(&policy_url), StatusCode::OK).await?["data"],
        json!({
            "allow_register":true,"require_student_no":true,
        })
    );
    for number in [None, Some("   "), Some("invalid spaces")] {
        rejected(write(number), StatusCode::BAD_REQUEST, "VALIDATION_FAILED").await?;
    }
    assert_eq!(registration_snapshot(db).await?, before);
    let created = write(Some("  C1-2026  ")).send().await?;
    assert_eq!(created.status(), StatusCode::CREATED);
    assert!(created.headers().get(header::SET_COOKIE).is_none());
    let student_no: Option<String> =
        sqlx::query_scalar("SELECT student_no FROM user_account WHERE username=$1")
            .bind(NEW_USER)
            .fetch_one(db)
            .await?;
    assert_eq!(student_no.as_deref(), Some("C1-2026"));
    let after = registration_snapshot(db).await?;
    for field in ["accounts", "roles", "stats", "epoch"] {
        assert_eq!(
            after[field].as_i64(),
            before[field].as_i64().map(|number| number + 1)
        );
    }
    println!("PASS registration policy parity, close/reopen, normalized required student number and zero rejected writes; existing session, management and first password work while closed");
    Ok(())
}

fn feature_flags(avatar: bool, profile: bool) -> Value {
    json!({
        "allow_avatar_upload": avatar, "allow_issue_feedback": true,
        "allow_profile_update": profile, "allow_submission": true,
    })
}

fn avatar_upload(client: &Client, base: &str) -> reqwest::RequestBuilder {
    let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x01];
    let mut body = b"--FixtureBoundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"head.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
    body.extend_from_slice(&png);
    body.extend_from_slice(b"\r\n--FixtureBoundary--\r\n");
    client
        .post(format!("{base}/api/users/me/avatar"))
        .header(
            header::CONTENT_TYPE,
            "multipart/form-data; boundary=FixtureBoundary",
        )
        .body(body)
}

async fn avatar_files(f: &Fixture) -> TestResult<Vec<String>> {
    let mut directory = tokio::fs::read_dir(f.data_dir.join("upload/avatar")).await?;
    let mut entries = Vec::new();
    while let Some(entry) = directory.next_entry().await? {
        let path = entry.path();
        let url = format!(
            "/api/uploads/avatar/{}",
            entry.file_name().to_string_lossy()
        );
        entries.push(format!("{url}:{:?}", tokio::fs::read(path).await?));
    }
    entries.sort();
    Ok(entries)
}

async fn profile_policy(
    f: &Fixture,
    admin: &Client,
    base: &str,
    user: &Client,
    db: &PgPool,
) -> TestResult {
    let current = envelope(user.get(format!("{base}/api/users/me")), StatusCode::OK).await?;
    let id = UserId::try_from(
        current["data"]["id"]
            .as_i64()
            .ok_or("fixture user ID missing")?,
    )?;
    let update = |body| user.put(format!("{base}/api/users/me")).json(&body);
    let upload = || avatar_upload(user, base);

    update_policy(f, admin, "site.features", feature_flags(true, false)).await?;
    let first_avatar = envelope(upload(), StatusCode::OK).await?;
    let original_url = first_avatar["data"]["url"]
        .as_str()
        .ok_or("avatar URL missing")?;

    let before = account_snapshot(db, id).await?;
    let data = rejected(
        update(
            json!({"nickname":"blocked change","email":"draft@example.test",
        "profile":{"signature":"blocked"}}),
        ),
        StatusCode::FORBIDDEN,
        "FEATURE_DISABLED",
    )
    .await?;
    assert_eq!(data, json!({"feature":"profile_update"}));
    assert_eq!(account_snapshot(db, id).await?, before);

    envelope(
        admin.put(format!("{base}/api/users/me")).json(&json!({
            "profile": {"signature": "privileged self-service"}
        })),
        StatusCode::OK,
    )
    .await?;

    update_policy(f, admin, "site.features", feature_flags(false, true)).await?;
    let before = account_snapshot(db, id).await?;
    let files = avatar_files(f).await?;
    let mut redis = redis::Client::open(f.redis_url.as_str())?
        .get_multiplexed_async_connection()
        .await?;
    let key = RedisKey::UserProfile(id).as_key();
    redis::cmd("SET")
        .arg(&key)
        .arg("policy-fixture-cache")
        .query_async::<()>(&mut redis)
        .await?;
    assert_eq!(
        rejected(upload(), StatusCode::FORBIDDEN, "FEATURE_DISABLED").await?,
        json!({"feature":"avatar_upload"}),
    );
    assert_eq!(account_snapshot(db, id).await?, before);
    assert_eq!(avatar_files(f).await?, files);
    let cached: String = redis::cmd("GET").arg(&key).query_async(&mut redis).await?;
    assert_eq!(cached, "policy-fixture-cache");
    let previous = user.get(format!("{base}{original_url}")).send().await?;
    assert_eq!(previous.status(), StatusCode::OK);

    envelope(
        update(
            json!({"nickname":"reopened edit","email":"new@example.test",
        "profile":{"signature":"reopened"}}),
        ),
        StatusCode::OK,
    )
    .await?;
    let updated = account_snapshot(db, id).await?;
    assert_eq!(updated["account"]["nickname"], "reopened edit");
    assert_eq!(updated["account"]["email"], "new@example.test");
    assert_eq!(updated["account"]["profile"]["signature"], "reopened");
    assert_ne!(updated["profile_epoch"], before["profile_epoch"]);

    update_policy(f, admin, "site.features", feature_flags(true, true)).await?;
    let reopened = envelope(upload(), StatusCode::OK).await?;
    assert_ne!(reopened["data"]["url"], original_url);
    assert_eq!(avatar_files(f).await?.len(), 1);
    assert_eq!(
        account_snapshot(db, id).await?["account"]["avatar_url"],
        reopened["data"]["url"]
    );

    // Closed self-service must not revoke a session or gate a privileged administrative edit.
    update_policy(f, admin, "site.features", feature_flags(false, false)).await?;
    let admin_update = admin
        .put(format!("{}/api/admin/users/{}", f.base_url, id.get()))
        .json(&json!({"nickname":"management stays available"}));
    envelope(admin_update, StatusCode::OK).await?;
    let current = envelope(user.get(format!("{base}/api/users/me")), StatusCode::OK).await?;
    assert_eq!(current["data"]["nickname"], "management stays available");
    // The profile cache must also stay untouched on a rejected profile PUT.
    let before = account_snapshot(db, id).await?;
    let files = avatar_files(f).await?;
    redis::cmd("SET")
        .arg(&key)
        .arg("policy-fixture-cache")
        .query_async::<()>(&mut redis)
        .await?;
    rejected(
        update(json!({"profile":{"signature":"must not persist"}})),
        StatusCode::FORBIDDEN,
        "FEATURE_DISABLED",
    )
    .await?;
    assert_eq!(account_snapshot(db, id).await?, before);
    assert_eq!(avatar_files(f).await?, files);
    let cached: String = redis::cmd("GET").arg(&key).query_async(&mut redis).await?;
    assert_eq!(cached, "policy-fixture-cache");
    sqlx::query("UPDATE system_config SET value = $1 WHERE key = 'site.features'")
        .bind(json!({"allow_profile_update":"false","allow_avatar_upload":true}))
        .execute(db)
        .await?;
    rejected(
        update(json!({"profile":{"signature":"must not persist"}})),
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
    )
    .await?;
    assert_eq!(account_snapshot(db, id).await?, before);
    assert_eq!(avatar_files(f).await?, files);
    let cached: String = redis::cmd("GET").arg(&key).query_async(&mut redis).await?;
    assert_eq!(cached, "policy-fixture-cache");
    envelope(upload(), StatusCode::OK).await?;
    println!("PASS malformed profile policy returns sanitized 503 without mutations and leaves separately enabled avatar available");
    println!("PASS independent avatar/profile gates, reopened operations, untouched DB/files/cache on reject, authorized management and existing session");
    Ok(())
}

pub(super) use submission_policy_boundaries::run as submission_policy;

pub(super) async fn run(f: &mut Fixture, admin: &Client) -> TestResult {
    let other = peer(f).await?;
    let db = PgPool::connect(&f.database_url).await?;
    envelope(
        register(&f.client, &other.url, USER, None),
        StatusCode::CREATED,
    )
    .await?;
    let user =
        authenticated_client(login(&f.client, &other.url, USER, STUDENT_PASSWORD).await?).await?;
    registration(f, admin, &other.url, &user, &db).await?;
    profile_policy(f, admin, &other.url, &user, &db).await?;
    super::issue_policy::run(f, admin, &other.url, &user, &db).await?;
    let (problem_id, practice_language, contest_language) =
        journeys::problem_journey(f, admin).await?;
    let contest_id =
        journeys::contest_journey(f, admin, &user, problem_id, contest_language).await?;
    submission_policy(
        f,
        admin,
        &user,
        &db,
        super::submission_policy_boundaries::SubmissionPolicyInputs {
            problem_id,
            practice_language,
            contest_language,
            contest_id,
        },
    )
    .await?;
    db.close().await;
    Ok(())
}
