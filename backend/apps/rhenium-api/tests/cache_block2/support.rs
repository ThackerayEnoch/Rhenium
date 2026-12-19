use super::*;
use reqwest::Method;
use rhenium_auth::{AuthSession, SessionStore};
use rhenium_core::UserId;
use rhenium_infra::cache::CacheClient;
use std::path::Path;

pub(super) async fn ensure_success(response: reqwest::Response, operation: &str) -> TestResult {
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("{operation} returned HTTP {}", response.status()).into())
    }
}

pub(super) fn env_or_default(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default.to_owned())
}

pub(super) async fn is_healthy(client: &Client, base: &str) -> bool {
    matches!(client.get(format!("{base}/health")).send().await, Ok(response) if response.status() == StatusCode::OK)
}

pub(super) async fn reap_child(child: &mut Child) -> std::io::Result<()> {
    while child.try_wait()?.is_none() {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Ok(())
}

pub(super) fn replace_database(url: &str, database: &str) -> TestResult<String> {
    let mut url = reqwest::Url::parse(url)?;
    url.set_path(&format!("/{database}"));
    Ok(url.to_string())
}

pub(super) fn urlencoding_path(value: &str) -> String {
    value.replace('%', "%25").replace('/', "%2F")
}

pub(super) fn repo_path(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(path)
}

pub(super) struct Nodes {
    pub a: String,
    pub b: String,
    pub log_a: PathBuf,
    pub log_b: PathBuf,
    pub db: PgPool,
    pub admin: Client,
    pub admin_id: i64,
}

impl Nodes {
    pub async fn start(fixture: &mut isolated::Fixture, ttl_b: u64) -> TestResult<Self> {
        Self::start_with_modes(fixture, ttl_b, [true, true]).await
    }

    pub async fn start_with_modes(
        fixture: &mut isolated::Fixture,
        ttl_b: u64,
        cache: [bool; 2],
    ) -> TestResult<Self> {
        let log_a = fixture.data_dir.join("block2-a.log");
        let log_b = fixture.data_dir.join("block2-b.log");
        let bin = Path::new(env!("CARGO_BIN_EXE_rhenium-api"));
        let a = start_node(fixture, bin, &log_a, 900, true, cache[0]).await?;
        let b = start_node(fixture, bin, &log_b, ttl_b, false, cache[1]).await?;
        let admin = login(&fixture.client, &a, ADMIN_USERNAME, ADMIN_PASSWORD).await?;
        let db = PgPoolOptions::new()
            .max_connections(4)
            .connect(&fixture.database_url)
            .await?;
        let admin_id = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
            .bind(ADMIN_USERNAME)
            .fetch_one(&db)
            .await?;
        Ok(Self {
            a,
            b,
            log_a,
            log_b,
            db,
            admin,
            admin_id,
        })
    }

    pub async fn user(&self, username: &str, permissions: &[&str]) -> TestResult<i64> {
        let mut tx = self.db.begin().await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO user_account(username,password_hash,nickname,password_initialized)
             VALUES($1,'unused',$1,true) RETURNING id",
        )
        .bind(username)
        .fetch_one(&mut *tx)
        .await?;
        if !permissions.is_empty() {
            let role: i64 =
                sqlx::query_scalar("INSERT INTO role(name,code) VALUES($1,$1) RETURNING id")
                    .bind(username)
                    .fetch_one(&mut *tx)
                    .await?;
            sqlx::query("INSERT INTO user_role(user_id,role_id) VALUES($1,$2)")
                .bind(id)
                .bind(role)
                .execute(&mut *tx)
                .await?;
            let count = sqlx::query(
                "INSERT INTO role_permission(role_id,permission_id)
                                      SELECT $1,id FROM permission WHERE code=ANY($2)",
            )
            .bind(role)
            .bind(permissions)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            assert_eq!(count as usize, permissions.len());
        }
        tx.commit().await?;
        Ok(id)
    }

    pub async fn contest(
        &self,
        mode: &str,
        visible: bool,
        start_secs: i64,
        end_secs: i64,
    ) -> TestResult<i64> {
        Ok(sqlx::query_scalar(
            "INSERT INTO contest(creator_id,title,description,access_mode,is_visible,start_time,end_time)
             VALUES($1,'Block 2 fixture','Protected statement',$2,$3,
                    clock_timestamp()+$4::bigint*interval '1 second', clock_timestamp()+$5::bigint*interval '1 second')
             RETURNING id",
        ).bind(self.admin_id).bind(mode).bind(visible).bind(start_secs).bind(end_secs).fetch_one(&self.db).await?)
    }

    pub async fn enroll(&self, contest: i64, user: i64) -> TestResult {
        sqlx::query("INSERT INTO contest_user(contest_id,user_id) VALUES($1,$2)")
            .bind(contest)
            .bind(user)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub fn logs(&self) -> TestResult<String> {
        let log = format!(
            "{}\n{}",
            std::fs::read_to_string(&self.log_a)?,
            std::fs::read_to_string(&self.log_b)?
        );
        Ok(log)
    }
}

pub(super) fn baseline_binary() -> TestResult<PathBuf> {
    if env::var_os("E2E_LEGACY_API_BIN").is_none() {
        return Err("set E2E_LEGACY_API_BIN to rhenium-api built from clean HEAD 4375815a".into());
    }
    let legacy = isolated::legacy_api_binary()?;
    if legacy == Path::new(env!("CARGO_BIN_EXE_rhenium-api")).canonicalize()? {
        return Err("E2E_LEGACY_API_BIN points at the current API binary".into());
    }
    Ok(legacy)
}

pub(super) async fn start_baseline(
    fixture: &mut isolated::Fixture,
    bin: &Path,
) -> TestResult<String> {
    let log = fixture.data_dir.join("block2-baseline.log");
    start_node(fixture, bin, &log, 900, true, true).await
}

pub(super) async fn login(
    client: &Client,
    base: &str,
    username: &str,
    password: &str,
) -> TestResult<Client> {
    let response = client
        .post(format!("{base}/api/auth/login"))
        .json(&json!({"username": username, "password": password}))
        .send()
        .await?;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "login failed for {username}"
    );
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .ok_or("missing session cookie")?
        .to_str()?
        .split(';')
        .next()
        .ok_or("empty session cookie")?;
    let mut headers = header::HeaderMap::new();
    headers.insert(header::COOKIE, header::HeaderValue::from_str(cookie)?);
    Ok(Client::builder()
        .default_headers(headers)
        .timeout(REQUEST_TIMEOUT)
        .build()?)
}

async fn start_node(
    f: &mut isolated::Fixture,
    bin: &Path,
    path: &Path,
    ttl: u64,
    bootstrap: bool,
    cache: bool,
) -> TestResult<String> {
    let addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let log = std::fs::File::create(path)?;
    let mut command = Command::new(bin);
    command
        .env_remove("RHENIUM_CONFIG")
        .env("DATABASE_URL", &f.database_url)
        .env("REDIS_URL", &f.redis_url)
        .env("AMQP_URL", &f.rabbit_base_url)
        .env("DATA_DIR", &f.data_dir)
        .env("API_BIND_ADDR", addr.to_string())
        .env("CACHE_V2_READ_ENABLED", cache.to_string())
        .env("CACHE_AUTHZ_MAX_TTL_SECS", ttl.to_string())
        .env("SUBMISSION_COOLDOWN_SECS", "0")
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    if bootstrap {
        command
            .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", ADMIN_USERNAME)
            .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", ADMIN_PASSWORD);
    } else {
        command
            .env_remove("RHENIUM_BOOTSTRAP_ADMIN_USERNAME")
            .env_remove("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD");
    }
    f.extra_children.push(command.spawn()?);
    let base = format!("http://{addr}");
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&f.client, &base).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await?;
    Ok(base)
}

pub(super) async fn session_store(fixture: &isolated::Fixture) -> TestResult<SessionStore> {
    let manager = redis::Client::open(fixture.redis_url.as_str())?
        .get_connection_manager()
        .await?;
    Ok(SessionStore::new(CacheClient::new(manager)))
}

pub(super) async fn token(store: &SessionStore, id: i64) -> TestResult<String> {
    let session = AuthSession {
        user_id: UserId::try_from(id)?,
        username: format!("fixture-{id}"),
        roles: vec![],
        perms: vec![],
        login_ip: None,
        login_at: None,
    };
    Ok(store.issue_session(&session).await?.token)
}

pub(super) fn client_for(token: &str) -> TestResult<Client> {
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        header::HeaderValue::from_str(&format!("Bearer {token}"))?,
    );
    Ok(Client::builder()
        .default_headers(headers)
        .timeout(REQUEST_TIMEOUT)
        .build()?)
}

pub(super) async fn expect(
    request: reqwest::RequestBuilder,
    status: u16,
    code: &str,
) -> TestResult<Value> {
    let response = request.send().await?;
    let path = response.url().path().to_owned();
    let actual = response.status().as_u16();
    let body: Value = response.json().await?;
    assert_eq!(actual, status, "{path} returned {body}");
    assert_eq!(body["code"], code, "{path}");
    Ok(body["data"].clone())
}

pub(super) fn request(
    client: &Client,
    method: Method,
    base: &str,
    path: &str,
) -> reqwest::RequestBuilder {
    client.request(method, format!("{base}/api{path}"))
}

pub(super) const PASSWORD: &str = "Parity-fixture-42!";
const OWNER: i64 = 4101;
const VIEWER: i64 = 4102;
const OUTSIDER: i64 = 4103;
const AUDITOR: i64 = 4104;
#[derive(Debug, PartialEq)]
pub(super) struct Observation {
    pub label: String,
    pub status: u16,
    pub body: Value,
}

// The databases start with identical fixtures and sequences, so numeric IDs
// and their relationships compare directly across both runs.
pub(super) fn normalize_times(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(normalize_times),
        Value::Object(fields) => {
            for (name, field) in fields {
                if matches!(
                    name.as_str(),
                    "trace_id"
                        | "server_time"
                        | "created_at"
                        | "updated_at"
                        | "start_time"
                        | "end_time"
                        | "last_message_at"
                        | "last_login_at"
                        | "last_solved_at"
                ) {
                    if !field.is_null() {
                        *field = json!("<dynamic>");
                    }
                } else {
                    normalize_times(field);
                }
            }
        }
        _ => {}
    }
}

pub(super) async fn seed_baseline(db: &PgPool, admin: i64) -> TestResult<i64> {
    let hash = rhenium_auth::hash_password(PASSWORD.to_owned()).await?;
    for (id, name, perms) in [
        (
            OWNER,
            "parity_owner",
            &["problem:update", "problem:testcase:manage"][..],
        ),
        (VIEWER, "parity_viewer", &[][..]),
        (
            OUTSIDER,
            "parity_outsider",
            &["problem:update", "problem:testcase:manage"][..],
        ),
        (
            AUDITOR,
            "parity_auditor",
            &[
                "user:view:all",
                "role:view:all",
                "contest:update:all",
                "issue:view:all",
                "submission:view:all",
                "system_config:update",
            ][..],
        ),
    ] {
        sqlx::query("INSERT INTO user_account(id,username,nickname,password_hash,password_initialized) VALUES($1,$2,$2,$3,true)")
            .bind(id).bind(name).bind(&hash).execute(db).await?;
        sqlx::query("INSERT INTO role(id,name,code) VALUES($1,$2,$2)")
            .bind(id)
            .bind(name)
            .execute(db)
            .await?;
        sqlx::query("INSERT INTO user_role(user_id,role_id) VALUES($1,$1)")
            .bind(id)
            .execute(db)
            .await?;
        let count = sqlx::query("INSERT INTO role_permission(role_id,permission_id) SELECT $1,id FROM permission WHERE code=ANY($2)")
            .bind(id).bind(perms).execute(db).await?.rows_affected();
        assert_eq!(count as usize, perms.len());
    }
    let language: i64 = sqlx::query_scalar("SELECT min(id) FROM language WHERE is_enabled")
        .fetch_one(db)
        .await?;
    seed_contests(db, admin, language).await?;
    sqlx::query("INSERT INTO issue(id,user_id,title,is_visible) VALUES(1301,$1,'Public issue',true),(1302,$1,'Private issue',false)")
        .bind(OWNER).execute(db).await?;
    sqlx::query(
        "INSERT INTO submission(id,problem_id,user_id,contest_id,language_id,status,code,client_ip)
        VALUES(1601,1201,$1,NULL,$2,0,'practice source','127.0.0.1'),
              (1602,1202,$1,1405,$2,0,'contest source','127.0.0.1')",
    )
    .bind(OWNER)
    .bind(language)
    .execute(db)
    .await?;
    Ok(language)
}

async fn seed_contests(db: &PgPool, admin: i64, language: i64) -> TestResult {
    sqlx::query("INSERT INTO contest(id,creator_id,title,description,access_mode,is_visible,start_time,end_time)
        SELECT id,$1,'Fixture contest','Fixture rules',mode,id<>1405,
               now()+s*interval '1 hour',now()+e*interval '1 hour'
        FROM (VALUES (1401,'public',1,2),(1402,'protected',-1,1),(1403,'public',-2,-1),
                     (1404,'public',-2,-1),(1405,'private',-1,1)) AS c(id,mode,s,e)")
        .bind(admin).execute(db).await?;
    sqlx::query("INSERT INTO contest_user(contest_id,user_id) SELECT c,$1 FROM generate_series(1401,1404) c")
        .bind(VIEWER).execute(db).await?;
    sqlx::query("INSERT INTO contest_clarification_thread(id,contest_id,user_id,title,status,admin_unread_count)
        VALUES(1501,1401,$1,'Upcoming',0,1),(1502,1403,$1,'Ended',0,1),
              (1503,1402,$1,'Running',0,1),(1504,1402,$1,'Closed',2,0)")
        .bind(VIEWER).execute(db).await?;
    sqlx::query("INSERT INTO problem(id,title,visibility,created_by) VALUES(1201,'Hidden practice',2,$1),(1202,'Contest task',1,$1)")
        .bind(OWNER).execute(db).await?;
    sqlx::query("INSERT INTO problem_language(problem_id,language_id) VALUES(1201,$1),(1202,$1)")
        .bind(language)
        .execute(db)
        .await?;
    sqlx::query(
        "INSERT INTO problem_case(problem_id,input_file,output_file) VALUES(1202,'1.in','1.out')",
    )
    .execute(db)
    .await?;
    sqlx::query("INSERT INTO contest_language(contest_id,language_id) SELECT id,$1 FROM contest")
        .bind(language)
        .execute(db)
        .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) SELECT id,1202,0 FROM contest")
        .execute(db).await?;
    sqlx::query("INSERT INTO contest_notification(contest_id,author_id,title,content) VALUES(1402,$1,'Reminder','Read the rules')")
        .bind(admin).execute(db).await?;
    Ok(())
}

pub(super) async fn baseline_effects(db: &PgPool) -> TestResult<Value> {
    let value: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object(
         'issue', (SELECT jsonb_agg(jsonb_build_array(id,title,status,is_visible) ORDER BY id) FROM issue),
         'comments', (SELECT jsonb_agg(jsonb_build_array(issue_id,user_id,content) ORDER BY id) FROM issue_comment),
         'threads', (SELECT jsonb_agg(jsonb_build_array(id,status,admin_unread_count,user_unread_count,last_replied_by) ORDER BY id)
                       FROM contest_clarification_thread),
         'messages', (SELECT jsonb_agg(jsonb_build_array(thread_id,sender_id,content,is_from_admin) ORDER BY id)
                        FROM contest_clarification_message),
         'submissions', (SELECT jsonb_agg(jsonb_build_array(problem_id,user_id,contest_id,language_id,status,code) ORDER BY id)
                           FROM submission),
         'problems', (SELECT jsonb_agg(jsonb_build_array(id,title,visibility,judge_version) ORDER BY id) FROM problem),
         'testcases', (SELECT jsonb_agg(jsonb_build_array(problem_id,input_file,output_file,sort_order,is_enabled)
                                        ORDER BY problem_id,id) FROM problem_case),
         'audit', (SELECT jsonb_agg(jsonb_build_array(user_id,op_type,target_type,target_id,is_success) ORDER BY id)
                     FROM operation_log))",
    ).fetch_one(db).await?;
    assert_eq!(value["comments"].as_array().map(Vec::len), Some(2));
    assert_eq!(value["messages"].as_array().map(Vec::len), Some(2));
    assert_eq!(value["submissions"].as_array().map(Vec::len), Some(5));
    Ok(value)
}

pub(super) fn isolated_result<T: Send + 'static>(
    run: impl for<'a> FnOnce(
            &'a mut isolated::Fixture,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = TestResult<T>> + 'a>>
        + 'static,
) -> TestResult<T> {
    let (send, receive) = std::sync::mpsc::channel();
    isolated::run_review(move |fixture| {
        Box::pin(async move {
            send.send(run(fixture).await?)
                .map_err(|_| "missing baseline result receiver")?;
            Ok(())
        })
    })?;
    Ok(receive.recv()?)
}
