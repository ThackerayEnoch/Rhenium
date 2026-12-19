use super::{isolated, support::*, *};
use reqwest::Method;

const CONTEST: i64 = 1490;
const PROBLEM: i64 = 1491;
const VIEWER: i64 = 4201;
const MANAGER: i64 = 4202;
const FULL: i64 = 4203;
const MEMBER: i64 = 4204;
const TARGET: i64 = 4205;
const DETAIL: &str = "/admin/contests/1490";
const PARTICIPANTS: &str = "/admin/contests/1490/participants";
const COLLABORATORS: &str = "/admin/contests/1490/collaborators";
const RANK: &str = "/contests/1490/rank";
const TITLE: &str = "Private staff parity contest";

type Expected = (u16, Option<&'static str>);
const OK: Expected = (200, Some("OK"));
const CREATED: Expected = (201, Some("OK"));
const FORBIDDEN: Expected = (403, Some("PERM_FORBIDDEN"));
const OWNERSHIP: Expected = (403, Some("PERM_RESOURCE_OWNERSHIP_REQUIRED"));
const HIDDEN: Expected = (404, Some("CONTEST_NOT_FOUND"));
const METHOD_NOT_ALLOWED: Expected = (405, None);

const USERS: [(i64, &str, Option<&str>); 5] = [
    (VIEWER, "parity_staff_viewer", Some("contest:view:all")),
    (MANAGER, "parity_staff_manager", Some("contest:update")),
    (FULL, "parity_staff_full", Some("contest:update:all")),
    (MEMBER, "parity_staff_member", None),
    (TARGET, "parity_staff_target", None),
];

#[test]
#[ignore = "requires E2E_LEGACY_API_BIN from clean HEAD 4375815a and disposable infrastructure"]
fn original_binary_and_two_cached_nodes_match_contest_staff_tiers() -> TestResult {
    let legacy = baseline_binary()?;
    let baseline = isolated_result(move |fixture| {
        Box::pin(async move {
            let base = start_baseline(fixture, &legacy).await?;
            let db = PgPoolOptions::new().connect(&fixture.database_url).await?;
            replay(fixture, [&base, &base], &db).await
        })
    })?;
    let cached = isolated_result(|fixture| {
        Box::pin(async move {
            let nodes = Nodes::start(fixture, 900).await?;
            replay(fixture, [&nodes.a, &nodes.b], &nodes.db).await
        })
    })?;
    eprintln!(
        "legacy staff_scenes={} cached staff_scenes={}",
        baseline.0.len(),
        cached.0.len()
    );
    assert_eq!(baseline.0.len(), cached.0.len());
    for (legacy, cached) in baseline.0.iter().zip(&cached.0) {
        assert_eq!(legacy, cached, "contest staff parity at {}", legacy.label);
    }
    assert_eq!(baseline.1, cached.1, "contest staff database effects");
    Ok(())
}

struct StaffReplay<'a> {
    bases: [&'a str; 2],
    scenes: Vec<Observation>,
}

impl StaffReplay<'_> {
    async fn call(
        &mut self,
        actor: &Client,
        method: Method,
        path: &str,
        label: &str,
        payload: Option<&Value>,
        expected: Expected,
    ) -> TestResult<Value> {
        let base = self.bases[self.scenes.len() % 2];
        let request = request(actor, method, base, path);
        let request = if let Some(payload) = payload {
            request.json(payload)
        } else {
            request
        };
        let response = request.send().await?;
        let status = response.status().as_u16();
        let text = response.text().await?;
        assert_eq!(status, expected.0, "{label}: {path}: {text}");
        let mut body = if let Some(code) = expected.1 {
            let body: Value = serde_json::from_str(&text)?;
            assert_eq!(body["code"], code, "{label}: {path}");
            body
        } else {
            // Axum's method rejection has no business envelope.
            Value::String(text)
        };
        let data = body["data"].clone();
        normalize_times(&mut body);
        self.scenes.push(Observation {
            label: format!("{label} {path}"),
            status,
            body,
        });
        Ok(data)
    }
}

async fn replay(
    fixture: &isolated::Fixture,
    bases: [&str; 2],
    db: &PgPool,
) -> TestResult<(Vec<Observation>, Value)> {
    seed(db).await?;
    let mut actors = Vec::new();
    for (index, (_, username, _)) in USERS.iter().take(4).enumerate() {
        actors.push(login(&fixture.client, bases[index % 2], username, PASSWORD).await?);
    }
    let [viewer, manager, full, member] = actors.as_slice() else {
        return Err("missing staff parity actors".into());
    };
    let mut replay = StaffReplay {
        bases,
        scenes: Vec::new(),
    };
    for (actor, label, staff, can_manage, can_edit) in [
        (viewer, "viewer read", true, false, false),
        (manager, "manager read", true, true, false),
        (full, "full read", true, true, true),
        (member, "member read", false, false, false),
    ] {
        let expected = if staff { OK } else { FORBIDDEN };
        let detail = replay
            .call(actor, Method::GET, DETAIL, label, None, expected)
            .await?;
        if staff {
            assert_eq!(detail["id"], CONTEST);
            assert_eq!(detail["can_manage"], can_manage);
            assert_eq!(detail["can_edit_core"], can_edit);
            assert_eq!(user_ids(&detail["collaborators"])?, [MANAGER]);
        }
        replay
            .call(actor, Method::GET, PARTICIPANTS, label, None, expected)
            .await?;
        // The contest:update prefix guard runs before the method rejection.
        replay
            .call(
                actor,
                Method::GET,
                COLLABORATORS,
                label,
                None,
                if can_manage {
                    METHOD_NOT_ALLOWED
                } else {
                    FORBIDDEN
                },
            )
            .await?;
        let rank = replay
            .call(
                actor,
                Method::GET,
                RANK,
                label,
                None,
                if staff { OK } else { HIDDEN },
            )
            .await?;
        if staff {
            assert_eq!(rank["problems"][0]["problem_id"], PROBLEM);
        }
    }
    roster_and_announcements(&mut replay, viewer, manager, full, member).await?;
    assert_eq!(replay.scenes.len(), 31);
    Ok((replay.scenes, effects(db).await?))
}

async fn roster_and_announcements(
    replay: &mut StaffReplay<'_>,
    viewer: &Client,
    manager: &Client,
    full: &Client,
    member: &Client,
) -> TestResult {
    let add_member = json!({"user_ids": [MEMBER]});
    for (actor, label, expected) in [
        (member, "member add", FORBIDDEN),
        (viewer, "viewer add", FORBIDDEN),
        (manager, "manager add", OK),
    ] {
        replay
            .call(
                actor,
                Method::POST,
                PARTICIPANTS,
                label,
                Some(&add_member),
                expected,
            )
            .await?;
    }
    let participant = format!("{PARTICIPANTS}/{MEMBER}");
    for (actor, label, expected) in [
        (viewer, "viewer remove", FORBIDDEN),
        (manager, "manager remove", OK),
    ] {
        replay
            .call(actor, Method::DELETE, &participant, label, None, expected)
            .await?;
    }
    replay
        .call(
            full,
            Method::POST,
            PARTICIPANTS,
            "full adds member back",
            Some(&add_member),
            OK,
        )
        .await?;
    let announcement = json!({"title":"Staff notice","content":"Fixture announcement"});
    let announcements = format!("{DETAIL}/announcements");
    for (actor, label, expected) in [
        (viewer, "viewer publishes", FORBIDDEN),
        (manager, "manager publishes", CREATED),
    ] {
        replay
            .call(
                actor,
                Method::POST,
                &announcements,
                label,
                Some(&announcement),
                expected,
            )
            .await?;
    }
    let replacement = json!({"user_ids":[MANAGER, TARGET]});
    for (actor, label, expected) in [
        (member, "member replaces collaborators", FORBIDDEN),
        (viewer, "viewer replaces collaborators", FORBIDDEN),
        (manager, "manager replaces collaborators", OWNERSHIP),
        (full, "full replaces collaborators", OK),
    ] {
        replay
            .call(
                actor,
                Method::PUT,
                COLLABORATORS,
                label,
                Some(&replacement),
                expected,
            )
            .await?;
    }
    let detail = replay
        .call(
            viewer,
            Method::GET,
            DETAIL,
            "read back collaborators",
            None,
            OK,
        )
        .await?;
    assert_eq!(user_ids(&detail["collaborators"])?, [MANAGER, TARGET]);
    let roster = replay
        .call(
            viewer,
            Method::GET,
            PARTICIPANTS,
            "read back roster",
            None,
            OK,
        )
        .await?;
    assert_eq!(user_ids(&roster)?, [MEMBER]);
    let notices = replay
        .call(
            viewer,
            Method::GET,
            "/contests/1490/announcements",
            "read back announcement",
            None,
            OK,
        )
        .await?;
    assert_eq!(notices.as_array().map(Vec::len), Some(1));
    assert_eq!(notices[0]["author_id"], MANAGER);
    assert_eq!(notices[0]["title"], "Staff notice");
    Ok(())
}

fn user_ids(rows: &Value) -> TestResult<Vec<i64>> {
    rows.as_array()
        .ok_or("missing contest user array")?
        .iter()
        .map(|row| {
            row["user_id"]
                .as_i64()
                .ok_or_else(|| "missing contest user ID".into())
        })
        .collect()
}

async fn seed(db: &PgPool) -> TestResult {
    let password = rhenium_auth::hash_password(PASSWORD.to_owned()).await?;
    let mut tx = db.begin().await?;
    for (id, name, permission) in USERS {
        sqlx::query(
            "INSERT INTO user_account(id,username,nickname,password_hash,password_initialized)
            VALUES($1,$2,$2,$3,true)",
        )
        .bind(id)
        .bind(name)
        .bind(&password)
        .execute(&mut *tx)
        .await?;
        if let Some(permission) = permission {
            grant_staff_permission(&mut tx, id, name, permission).await?;
        }
    }
    let admin: i64 = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
        .bind(ADMIN_USERNAME)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO contest(id,creator_id,title,access_mode,is_visible,start_time,end_time)
        VALUES($1,$2,$3,'private',false,NOW()-interval '1 hour',NOW()+interval '1 hour')",
    )
    .bind(CONTEST)
    .bind(admin)
    .bind(TITLE)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO problem(id,title,visibility,created_by) VALUES($1,'Staff parity problem',2,$2)")
        .bind(PROBLEM).bind(admin).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES($1,$2,0)")
        .bind(CONTEST)
        .bind(PROBLEM)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO contest_language(contest_id,language_id)
        SELECT $1,id FROM language WHERE is_enabled ORDER BY id LIMIT 1",
    )
    .bind(CONTEST)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO contest_collaborator(contest_id,user_id) VALUES($1,$2)")
        .bind(CONTEST)
        .bind(MANAGER)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

async fn grant_staff_permission(
    conn: &mut sqlx::PgConnection,
    id: i64,
    name: &str,
    permission: &str,
) -> TestResult {
    sqlx::query("INSERT INTO role(id,name,code) VALUES($1,$2,$2)")
        .bind(id)
        .bind(name)
        .execute(&mut *conn)
        .await?;
    sqlx::query("INSERT INTO user_role(user_id,role_id) VALUES($1,$1)")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    let granted = sqlx::query(
        "INSERT INTO role_permission(role_id,permission_id)
        SELECT $1,id FROM permission WHERE code=$2",
    )
    .bind(id)
    .bind(permission)
    .execute(conn)
    .await?;
    assert_eq!(granted.rows_affected(), 1);
    Ok(())
}

async fn effects(db: &PgPool) -> TestResult<Value> {
    let actual: Value = sqlx::query_scalar("SELECT jsonb_build_object(
        'participants', (SELECT jsonb_agg(jsonb_build_array(contest_id,user_id) ORDER BY contest_id,user_id) FROM contest_user),
        'collaborators', (SELECT jsonb_agg(jsonb_build_array(contest_id,user_id) ORDER BY contest_id,user_id) FROM contest_collaborator),
        'contests', (SELECT jsonb_agg(jsonb_build_array(id,title,access_mode,is_visible) ORDER BY id) FROM contest),
        'audit', (SELECT jsonb_agg(jsonb_build_array(user_id,op_type,target_type,target_id,is_success) ORDER BY id) FROM operation_log)
    )").fetch_one(db).await?;
    assert_eq!(actual["participants"], json!([[CONTEST, MEMBER]]));
    assert_eq!(
        actual["collaborators"],
        json!([[CONTEST, MANAGER], [CONTEST, TARGET]])
    );
    assert_eq!(
        actual["contests"],
        json!([[CONTEST, TITLE, "private", false]])
    );
    assert_eq!(actual["audit"].as_array().map(Vec::len), Some(5));
    Ok(actual)
}
