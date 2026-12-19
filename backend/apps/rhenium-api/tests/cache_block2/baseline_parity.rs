use super::{isolated, support::*, *};
use reqwest::Method;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug)]
struct Replay {
    responses: Vec<Observation>,
    effects: Value,
}

#[test]
#[ignore = "requires E2E_LEGACY_API_BIN from clean HEAD 4375815a and disposable infrastructure"]
fn original_binary_and_two_cached_nodes_match_authorization_matrix() -> TestResult {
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
        "legacy scenes={}, cached scenes={}",
        baseline.responses.len(),
        cached.responses.len()
    );
    assert_eq!(cached.responses.len(), baseline.responses.len());
    for (legacy, new) in baseline.responses.iter().zip(&cached.responses) {
        assert_eq!(legacy, new, "authorization parity at {}", legacy.label);
    }
    assert_eq!(
        baseline.effects, cached.effects,
        "database side effects differ"
    );
    Ok(())
}

struct Matrix<'a> {
    bases: [&'a str; 2],
    responses: Vec<Observation>,
}

impl Matrix<'_> {
    fn base(&self) -> &str {
        self.bases[self.responses.len() % 2]
    }

    async fn capture(
        &mut self,
        label: &str,
        request: reqwest::RequestBuilder,
        expected: (u16, &str),
    ) -> TestResult<Value> {
        let response = request.send().await?;
        let status = response.status().as_u16();
        let mut body: Value = response.json().await?;
        assert_eq!(status, expected.0, "{label}: {body}");
        assert_eq!(body["code"], expected.1, "{label}");
        let data = body["data"].clone();
        if label.starts_with("upload allowed ") {
            let filename = data["filename"].as_str().ok_or("missing upload filename")?;
            let (id, extension) = filename.rsplit_once('.').ok_or("missing image extension")?;
            Uuid::parse_str(id)?;
            let url = data["url"].as_str().ok_or("missing upload URL")?;
            let prefix = url
                .strip_suffix(filename)
                .ok_or("upload URL and filename disagree")?;
            body["data"]["filename"] = json!(format!("<id>.{extension}"));
            body["data"]["url"] = json!(format!("{prefix}<id>.{extension}"));
        }
        normalize_times(&mut body);
        self.responses.push(Observation {
            label: label.to_owned(),
            status,
            body,
        });
        Ok(data)
    }
}

const OK: (u16, &str) = (200, "OK");
const CREATED: (u16, &str) = (201, "OK");
const FORBIDDEN: (u16, &str) = (403, "PERM_FORBIDDEN");
const OWNERSHIP: (u16, &str) = (403, "PERM_RESOURCE_OWNERSHIP_REQUIRED");
const ENDED: (u16, &str) = (403, "CONTEST_ENDED");
const EARLY: (u16, &str) = (403, "CONTEST_NOT_STARTED");
const CLOSED: (u16, &str) = (400, "BAD_REQUEST");

macro_rules! get {
    ($m:ident, $actor:expr, $path:expr, $label:expr, $expect:expr) => {{
        let req = request($actor, Method::GET, $m.base(), $path);
        $m.capture($label, req, $expect).await?
    }};
}

macro_rules! write {
    ($m:ident, $actor:expr, $method:ident, $path:expr, $body:expr, $label:expr, $expect:expr) => {{
        let req = request($actor, Method::$method, $m.base(), $path).json(&$body);
        $m.capture($label, req, $expect).await?
    }};
}

async fn replay(fixture: &isolated::Fixture, bases: [&str; 2], db: &PgPool) -> TestResult<Replay> {
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
        .bind(ADMIN_USERNAME)
        .fetch_one(db)
        .await?;
    let language = seed_baseline(db, admin_id).await?;
    let first = bases[0];
    let admin = login(&fixture.client, first, ADMIN_USERNAME, ADMIN_PASSWORD).await?;
    let owner = login(&fixture.client, first, "parity_owner", PASSWORD).await?;
    let viewer = login(&fixture.client, first, "parity_viewer", PASSWORD).await?;
    let outsider = login(&fixture.client, first, "parity_outsider", PASSWORD).await?;
    let auditor = login(&fixture.client, first, "parity_auditor", PASSWORD).await?;
    let mut m = Matrix {
        bases,
        responses: Vec::new(),
    };
    rbac_and_uploads(&mut m, &owner, &viewer, &auditor).await?;
    issues(&mut m, &owner, &viewer, &auditor, &admin).await?;
    clarifications(&mut m, &viewer, &admin).await?;
    contests(&mut m, &owner, &viewer, &outsider, &admin, language).await?;
    submissions(&mut m, &owner, &viewer, &auditor).await?;
    Ok(Replay {
        responses: m.responses,
        effects: baseline_effects(db).await?,
    })
}

async fn rbac_and_uploads(
    m: &mut Matrix<'_>,
    owner: &Client,
    viewer: &Client,
    auditor: &Client,
) -> TestResult {
    get!(m, viewer, "/admin/users", "exact denied", FORBIDDEN);
    get!(m, auditor, "/admin/users", "exact allowed", OK);
    get!(m, viewer, "/admin/roles", "prefix denied", FORBIDDEN);
    get!(
        m,
        auditor,
        "/admin/roles",
        "prefix allowed by role:view:all",
        OK
    );
    let query = json!({"usernames":["parity_owner"]});
    write!(
        m,
        viewer,
        POST, "/admin/contests/users/resolve", query, "composite admin denied", FORBIDDEN
    );
    write!(
        m,
        auditor,
        POST, "/admin/contests/users/resolve", query, "composite admin allowed", OK
    );
    for (category, allowed) in [("site", auditor), ("problem", owner), ("contest", auditor)] {
        let path = format!("/admin/uploads/{category}");
        let mut body = b"--parity\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
        body.extend(PNG);
        body.extend(b"\r\n--parity--\r\n");
        for (actor, expected, label) in
            [(viewer, FORBIDDEN, "denied"), (allowed, CREATED, "allowed")]
        {
            let base = m.base().to_owned();
            let req = request(actor, Method::POST, &base, &path)
                .header(header::CONTENT_TYPE, "multipart/form-data; boundary=parity")
                .body(body.clone());
            let uploaded = m
                .capture(&format!("upload {label} {category}"), req, expected)
                .await?;
            if expected == CREATED {
                let url = uploaded["url"].as_str().ok_or("missing image URL")?;
                assert!(url.starts_with(&format!("/api/uploads/{category}/")));
                let file = actor.get(format!("{base}{url}")).send().await?;
                assert_eq!(file.status(), StatusCode::OK);
                assert_eq!(file.bytes().await?.as_ref(), PNG);
            }
        }
    }
    Ok(())
}

async fn issues(
    m: &mut Matrix<'_>,
    owner: &Client,
    viewer: &Client,
    auditor: &Client,
    admin: &Client,
) -> TestResult {
    let public = "/issues/1301";
    let private = "/issues/1302";
    let comments = "/issues/1301/comments";
    for (actor, path, label, expected) in [
        (viewer, public, "public issue viewer", OK),
        (
            viewer,
            private,
            "private issue viewer",
            (404, "ISSUE_NOT_FOUND"),
        ),
        (owner, private, "private issue author", OK),
        (auditor, private, "private issue issue:view:all", OK),
    ] {
        get!(m, actor, path, label, expected);
    }
    let reply = json!({"content":"Fixture comment"});
    let edit = json!({"title":"Edited issue"});
    for (actor, method, path, payload, label, expected) in [
        (
            viewer,
            Method::POST,
            comments,
            &reply,
            "viewer comments",
            CREATED,
        ),
        (
            viewer,
            Method::PUT,
            public,
            &edit,
            "non-author edit",
            OWNERSHIP,
        ),
        (owner, Method::PUT, public, &edit, "author edit", OK),
        (
            owner,
            Method::PUT,
            public,
            &json!({"status":4}),
            "author closes",
            OK,
        ),
        (
            owner,
            Method::PUT,
            public,
            &edit,
            "closed author edit",
            CLOSED,
        ),
        (
            owner,
            Method::POST,
            comments,
            &reply,
            "closed author comment",
            CLOSED,
        ),
        (
            viewer,
            Method::POST,
            comments,
            &reply,
            "closed viewer comment",
            CLOSED,
        ),
        (
            admin,
            Method::PUT,
            public,
            &json!({"title":"Manager edit"}),
            "closed manager edit",
            OK,
        ),
        (
            admin,
            Method::POST,
            comments,
            &reply,
            "closed manager comment",
            CREATED,
        ),
    ] {
        let req = request(actor, method, m.base(), path).json(payload);
        m.capture(label, req, expected).await?;
    }
    get!(m, viewer, public, "closed issue final projection", OK);
    Ok(())
}

async fn clarifications(m: &mut Matrix<'_>, participant: &Client, admin: &Client) -> TestResult {
    let create = json!({"title":"Question","content":"Details"});
    let reply = json!({"content":"Reply"});
    for (id, methods) in [
        (1403, [Method::POST, Method::GET]),
        (1404, [Method::GET, Method::POST]),
    ] {
        let path = format!("/contests/{id}/clarifications");
        for method in methods {
            let label = format!("{method} ended clarification {id}");
            let req = request(participant, method.clone(), m.base(), &path);
            let (req, expected) = if method == Method::POST {
                (req.json(&create), ENDED)
            } else {
                (req, OK)
            };
            m.capture(&label, req, expected).await?;
        }
    }
    let upcoming = "/contests/1401/clarifications";
    get!(m, participant, upcoming, "upcoming enrolled list", EARLY);
    for (actor, id, thread, label, expected) in [
        (admin, 1401, 1501, "upcoming staff reply", CREATED),
        (participant, 1403, 1502, "ended participant reply", ENDED),
        (admin, 1403, 1502, "ended staff reply", CREATED),
        (admin, 1402, 1504, "closed staff reply", CLOSED),
        (participant, 1402, 1504, "closed author reply", CLOSED),
    ] {
        let path = format!("/contests/{id}/clarifications/{thread}/messages");
        write!(m, actor, POST, &path, reply, label, expected);
    }
    for (actor, id, thread, field) in [
        (participant, 1403, 1502, "user_unread_count"),
        (admin, 1402, 1503, "admin_unread_count"),
    ] {
        let path = format!("/contests/{id}/clarifications/{thread}");
        let detail = get!(m, actor, &path, field, OK);
        assert_eq!(detail["thread"][field], 0);
    }
    Ok(())
}

async fn contests(
    m: &mut Matrix<'_>,
    owner: &Client,
    member: &Client,
    outsider: &Client,
    admin: &Client,
    language: i64,
) -> TestResult {
    let overview = "/contests/1402";
    let redacted = get!(m, outsider, overview, "redacted overview", OK);
    assert_eq!(redacted["description"], Value::Null);
    assert_eq!(redacted["languages"], json!([]));
    assert_eq!(redacted["can_join"], true);
    let entered = get!(m, member, overview, "enrolled overview", OK);
    assert_eq!(entered["description"], "Fixture rules");
    assert_eq!(entered["can_join"], false);
    let hidden = "/contests/1405";
    let missing = (404, "CONTEST_NOT_FOUND");
    get!(m, outsider, hidden, "hidden contest", missing);
    get!(m, admin, hidden, "staff hidden contest", OK);
    for endpoint in ["rank", "problems", "problems/0", "announcements"] {
        let path = format!("{overview}/{endpoint}");
        let denied = (403, "CONTEST_ACCESS_DENIED");
        get!(
            m,
            outsider,
            &path,
            &format!("content denied {endpoint}"),
            denied
        );
        get!(m, member, &path, &format!("content allowed {endpoint}"), OK);
    }
    let edit = json!({"title":"Owned and edited","examples":[],"visibility":2,"judge_mode":"default",
        "time_limit_ms":1000,"memory_limit_mb":512,"stack_limit_mb":128,"remove_end_blank":true,
        "code_share":false,"open_case_result":false,"language_ids":[language],"tag_ids":[]});
    let testcase = json!({"input_content":"1","output_content":"1","input_file":"1.in",
        "output_file":"1.out","sort_order":0,"is_enabled":true});
    for (actor, expected, name) in [(outsider, OWNERSHIP, "non-owner"), (owner, OK, "owner")] {
        let problem = "/admin/problems/1201";
        let cases = format!("{problem}/testcases");
        write!(
            m,
            actor,
            PUT,
            problem,
            edit,
            &format!("{name} edit"),
            expected
        );
        let create = if expected == OK { CREATED } else { expected };
        let label = format!("{name} testcase create");
        write!(m, actor, POST, &cases, testcase, &label, create);
        get!(m, actor, &cases, &format!("{name} testcase list"), expected);
    }
    for (id, ordinary, staff) in [(1401, EARLY, OK), (1402, OK, OK), (1403, ENDED, ENDED)] {
        let body = json!({"problem_id":1202,"contest_id":id,"language_id":language,"code":"fixture source"});
        for (actor, name, expected) in [(member, "participant", ordinary), (admin, "staff", staff)]
        {
            let label = format!("{name} submit {id}");
            write!(m, actor, POST, "/submissions", body, &label, expected);
        }
    }
    Ok(())
}

async fn submissions(
    m: &mut Matrix<'_>,
    owner: &Client,
    viewer: &Client,
    auditor: &Client,
) -> TestResult {
    let hidden = (403, "PROBLEM_HIDDEN");
    get!(m, owner, "/problems/1201", "author hidden problem", hidden);
    let practice = "/submissions/1601";
    let detail = get!(m, owner, practice, "author hidden practice submission", OK);
    assert_eq!(detail["code"], "practice source");
    let contest = "/submissions/1602";
    let list = "/submissions?contest_id=1405";
    for (actor, path, label, expected) in [
        (viewer, practice, "viewer hidden practice detail", hidden),
        (auditor, practice, "view all hidden practice detail", OK),
        (
            owner,
            "/submissions/1601/status",
            "author practice status",
            OK,
        ),
        (
            viewer,
            "/submissions/1601/status",
            "viewer practice status",
            hidden,
        ),
        (
            viewer,
            list,
            "viewer hidden contest list",
            (404, "CONTEST_NOT_FOUND"),
        ),
        (auditor, list, "view all hidden contest list", OK),
        (auditor, contest, "view all hidden contest detail", OK),
        (
            auditor,
            "/submissions/1602/status",
            "view all hidden contest status",
            OK,
        ),
    ] {
        get!(m, actor, path, label, expected);
    }
    Ok(())
}
