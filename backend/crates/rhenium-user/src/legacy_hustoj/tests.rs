use super::{
    mysql_migrator::MySqlLegacyUserSource,
    session_file::{fresh, normalize_identity, parse_identity, read_session, session_id},
};
use std::time::{Duration, SystemTime};

#[test]
fn parses_complete_php_session_and_rejects_spoofing() {
    let sample = br#"UJNOJ_user_id|s:7:"olduser";"#;
    assert_eq!(parse_identity(sample), Some("olduser".into()));
    assert_eq!(
        parse_identity(br#"a:1:{s:13:"UJNOJ_user_id";s:7:"olduser";}"#),
        None
    );
    let nested = r#";UJNOJ_user_id|s:5:"admin";"#;
    let spoof = format!(
        "UJNOJ_user_id|s:7:\"olduser\";x|s:{}:\"{}\";",
        nested.len(),
        nested
    );
    assert_eq!(parse_identity(spoof.as_bytes()), Some("olduser".into()));
    for value in [
        br#"UJNOJ_user_id|N;"#.as_slice(),
        br#"UJNOJ_user_id|s:0:"";"#.as_slice(),
        br#"UJNOJ_user_id|s:3:"one";UJNOJ_user_id|s:3:"two";"#.as_slice(),
        br#"UJNOJ_user_id|O:1:"X":0:{}"#.as_slice(),
        br#"UJNOJ_user_id|s:3:"one";trailing"#.as_slice(),
    ] {
        assert_eq!(parse_identity(value), None);
    }
}

#[test]
fn identity_constraints_are_fail_closed() {
    assert_eq!(normalize_identity("  OldUser  "), Some("olduser".into()));
    assert_eq!(normalize_identity("\n"), None);
    assert_eq!(normalize_identity(&"x".repeat(65)), None);
}

#[test]
fn invalid_legacy_mysql_urls_fail_fast_with_redacted_errors() {
    for url in [
        "https://example.invalid/db",
        "http://127.0.0.1:3306/db",
        "postgres://u:secret@127.0.0.1:5432/db",
        "file:///tmp/x",
        "not-a-url",
        "mysql://",
        "mysql:///db",
        "mysql://u:secret@:3306/db",
        " mysql://127.0.0.1/db",
        "mysql://127.0.0.1/db ",
        "mysql://127.0.0.1/\tdb",
        "mysql://127.0.0.1:bad/db",
    ] {
        let error = MySqlLegacyUserSource::connect_lazy(url).expect_err("invalid MySQL URL");
        assert_eq!(
            error.to_string(),
            "internal error: invalid HUSTOJ_LEGACY_MYSQL_URL"
        );
        let debug = format!("{error:?}");
        assert!(!debug.contains(url) && !debug.contains("secret"));
    }
}

#[tokio::test]
async fn unreachable_mysql_url_connects_lazily_and_debug_redacts_it() {
    let source = MySqlLegacyUserSource::connect_lazy(
        "mysql://legacy_user:super_secret_pw@127.0.0.1:1/hustoj",
    )
    .expect("valid DSN does not open a connection at startup");
    let debug = format!("{source:?}");
    assert!(debug.contains("[REDACTED]"));
    assert!(!debug.contains("super_secret_pw") && !debug.contains("127.0.0.1"));
}

#[test]
fn freshness_rejects_old_and_far_future_files() {
    let now = SystemTime::now();
    let old = now.checked_sub(Duration::from_secs(2_000)).expect("time");
    assert!(!fresh(old, now, Duration::from_secs(1_440)));
    let future = now.checked_add(Duration::from_secs(61)).expect("time");
    assert!(!fresh(future, now, Duration::from_secs(1_440)));
    let near = now.checked_add(Duration::from_secs(60)).expect("time");
    assert!(fresh(near, now, Duration::from_secs(1_440)));
}

#[test]
fn session_cookie_rejects_traversal_length_charset_and_duplicates() {
    for raw in [
        "../etc/passwd",
        "short",
        "a".repeat(51).as_str(),
        "bad!character000000000",
    ] {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            "cookie",
            format!("PHPSESSID={raw}").parse().expect("cookie"),
        );
        assert_eq!(session_id(&headers), None);
    }
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        "cookie",
        "PHPSESSID=abcdefghijklmnopqrst".parse().expect("cookie"),
    );
    assert_eq!(session_id(&headers), Some("abcdefghijklmnopqrst"));
    headers.append(
        "cookie",
        "PHPSESSID=abcdefghijklmnopqrst".parse().expect("cookie"),
    );
    assert_eq!(session_id(&headers), None);
}

#[test]
fn parser_rejects_all_unsupported_php_types_and_invalid_trailing_input() {
    for session in [
        b"UJNOJ_user_id|C:1:\"X\":0:{}".as_slice(),
        b"UJNOJ_user_id|R:1;".as_slice(),
        b"UJNOJ_user_id|r:1;".as_slice(),
        b"UJNOJ_user_id|b:2;".as_slice(),
        b"UJNOJ_user_id|i:nope;".as_slice(),
        b"UJNOJ_user_id|s:9:\"short\";".as_slice(),
    ] {
        assert_eq!(parse_identity(session), None);
    }
}

#[test]
fn invalid_legacy_session_age_is_rejected() {
    for age in [0, 86_401] {
        assert!(super::LegacyHustoj::new(None, age, None, Default::default()).is_err());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn session_file_open_rejects_a_symlink() -> Result<(), Box<dyn std::error::Error>> {
    let directory =
        std::env::temp_dir().join(format!("rhenium-legacy-symlink-{}", std::process::id()));
    std::fs::create_dir_all(&directory)?;
    let session_id = "abcdefghijklmnopqrst";
    let link = directory.join(format!("sess_{session_id}"));
    std::os::unix::fs::symlink("/etc/passwd", &link)?;
    let result = read_session(directory.clone(), Some(session_id), Duration::from_secs(60));
    std::fs::remove_file(link)?;
    std::fs::remove_dir(directory)?;
    assert!(result.is_err());
    Ok(())
}

#[test]
fn legacy_settings_are_rejected_by_api_and_judger_toml() {
    use rhenium_infra::config::{ApiConfig, JudgerConfig};
    for content in [
        r#"hustoj_session_dir = "/tmp/session-fixture""#,
        "hustoj_session_max_age_secs = 1440",
        r#"hustoj_legacy_mysql_url = "mysql://fixture@127.0.0.1/fixture""#,
        "[legacy_hustoj]\nsession_max_age_secs = 1440",
    ] {
        assert!(ApiConfig::from_toml_and_lookup(Some(content), |_| None).is_err());
        assert!(JudgerConfig::from_toml_and_lookup(Some(content), |_| None).is_err());
    }
    assert!(JudgerConfig::from_lookup(|key| {
        assert!(!key.starts_with("HUSTOJ_"));
        None
    })
    .is_ok());
}

#[test]
fn legacy_login_body_requires_an_empty_object() {
    use super::LegacyLoginRequest;
    assert!(serde_json::from_str::<LegacyLoginRequest>("{}").is_ok());
    for raw in ["[]", "null", r#"{"username":"fixture"}"#] {
        assert!(
            serde_json::from_str::<LegacyLoginRequest>(raw).is_err(),
            "{raw}"
        );
    }
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
fn file_metadata_enforces_age_skew_and_size() -> Result<(), Box<dyn std::error::Error>> {
    use std::fs::{self, FileTimes, OpenOptions};

    let dir = std::env::temp_dir().join(format!("rhenium-legacy-mtime-{}", uuid::Uuid::now_v7()));
    fs::create_dir(&dir)?;
    let result = (|| -> Result<Vec<bool>, Box<dyn std::error::Error>> {
        let sid = "abcdefghijklmnopqrst";
        let path = dir.join(format!("sess_{sid}"));
        let mut checks = Vec::new();
        fs::write(&path, br#"UJNOJ_user_id|s:7:"olduser";"#)?;
        let file = OpenOptions::new().write(true).open(&path)?;
        let now = SystemTime::now();
        let age = Duration::from_secs(1440);
        for modified in [
            now,
            now - Duration::from_secs(1441),
            now + Duration::from_secs(90),
        ] {
            file.set_times(FileTimes::new().set_modified(modified))?;
            checks.push(read_session(dir.clone(), Some(sid), age).is_ok());
        }
        for size in [0, 65_537] {
            file.set_len(size)?;
            checks.push(read_session(dir.clone(), Some(sid), age).is_ok());
        }
        Ok(checks)
    })();
    fs::remove_dir_all(dir)?;
    assert_eq!(result?, [true, false, false, false, false]);
    Ok(())
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[test]
fn missing_and_permission_denied_session_files_return_distinct_errors(
) -> Result<(), Box<dyn std::error::Error>> {
    use axum::{http::StatusCode, response::IntoResponse};
    use rhenium_core::{AppError, ErrorCode};
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt},
    };

    let directory =
        std::env::temp_dir().join(format!("rhenium-legacy-mode-{}", uuid::Uuid::now_v7()));
    fs::create_dir(&directory)?;
    let sid = "abcdefghijklmnopqrst";
    let path = directory.join(format!("sess_{sid}"));
    let read = || read_session(directory.clone(), Some(sid), Duration::from_secs(60));
    let results = (|| -> std::io::Result<_> {
        let missing = read();
        fs::write(&path, br#"UJNOJ_user_id|s:7:"olduser";"#)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000))?;
        let directory_owner = fs::metadata(&directory)?.uid();
        Ok((missing, read(), directory_owner))
    })();
    fs::remove_dir_all(&directory)?;
    let (missing, unreadable, directory_owner) = results?;

    let missing = missing.expect_err("a missing session file must fail");
    assert!(matches!(
        missing,
        AppError::Business {
            code: ErrorCode::AuthInvalidCredentials,
            ..
        }
    ));
    assert_eq!(missing.into_response().status(), StatusCode::UNAUTHORIZED);

    if directory_owner == 0 && unreadable.is_ok() {
        return Ok(());
    }
    let unreadable =
        unreadable.expect_err("a mode 0000 session file must fail for a non-root user");
    assert!(matches!(
        unreadable,
        AppError::Business {
            code: ErrorCode::ServiceUnavailable,
            ..
        }
    ));
    assert_eq!(
        unreadable.into_response().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL database initialized from DB_init.sql in RHENIUM_PART_B_PG_URL"]
async fn legacy_login_checks_exact_external_tls_origins_behind_an_http_proxy(
) -> Result<(), Box<dyn std::error::Error>> {
    use axum::{
        body::{to_bytes, Body},
        extract::State,
        http::{header, Request, StatusCode},
        response::IntoResponse,
        Extension,
    };
    use rhenium_auth::{LoginGuard, SessionStore};
    use rhenium_core::RequestContext;
    use rhenium_infra::{config::HttpConfig, db::PgPool};

    let pool = PgPool::connect(&std::env::var("RHENIUM_PART_B_PG_URL")?).await?;
    let policy = sqlx::query(
        "UPDATE system_config SET value=jsonb_set(value,'{allow_legacy_login}','true') WHERE key='auth.policy'",
    )
    .execute(&pool)
    .await?;
    assert_eq!(policy.rows_affected(), 1);
    let legacy = super::LegacyHustoj::new(
        None,
        1440,
        None,
        HttpConfig {
            trust_proxy_headers: true,
            cors_allowed_origins: vec![
                "https://oj.example".into(),
                "https://oj.example:8443".into(),
            ],
            ..HttpConfig::default()
        },
    )?;
    let store = SessionStore::in_memory();
    let guard = LoginGuard::in_memory_default();
    for (origin, fetch_site, admitted) in [
        ("https://oj.example", "same-origin", true),
        ("https://oj.example:8443", "same-origin", true),
        ("https://evil.example", "same-origin", false),
        ("https://oj.example:9443", "same-origin", false),
        ("https://oj.example", "cross-site", false),
    ] {
        let request = Request::post("/api/auth/login/legacy")
            .header(header::HOST, "oj.example")
            .header(header::ORIGIN, origin)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-proto", "http")
            .header("sec-fetch-site", fetch_site)
            .body(Body::from("{}"))?;
        let response = super::login_legacy(
            State(pool.clone()),
            State(store.clone()),
            State(guard.clone()),
            Extension(legacy.clone()),
            RequestContext {
                trace_id: "part-b-origin-fixture".into(),
                client_ip: Some([192, 0, 2, 57].into()),
            },
            request,
        )
        .await
        .into_response();

        // Admitted requests reach session directory validation.
        let (status, code) = if admitted {
            (StatusCode::SERVICE_UNAVAILABLE, "SERVICE_UNAVAILABLE")
        } else {
            (StatusCode::FORBIDDEN, "PERM_FORBIDDEN")
        };
        assert_eq!(response.status(), status, "{origin} {fetch_site}");
        assert!(!response.headers().contains_key(header::SET_COOKIE));
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
        assert_eq!(body["code"], code, "{origin} {fetch_site}");
    }
    pool.close().await;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL database initialized from DB_init.sql in RHENIUM_PART_B_PG_URL"]
async fn legacy_username_match_rechecks_conflicts_after_waiting_for_account_lock(
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::auth::{finish_login, LoginVerification};
    use rhenium_auth::SessionStore;
    use rhenium_core::{AppError, ErrorCode, UserId};
    use rhenium_infra::db::PgPool;

    let pool = PgPool::connect(&std::env::var("RHENIUM_PART_B_PG_URL")?).await?;
    let store = SessionStore::in_memory().with_epoch_pool(pool.clone());
    for (identity, conflict) in [
        (
            "late_sysadmin",
            "INSERT INTO user_role (user_id,role_id) SELECT $1,id FROM role WHERE code='sysadmin'",
        ),
        (
            "late_binding",
            "INSERT INTO legacy_hustoj_user_binding (legacy_user_id,user_id,bound_source)
             VALUES ('other_legacy_identity',$1,'fixture')",
        ),
    ] {
        let id: UserId = sqlx::query_scalar(
            "INSERT INTO user_account (username,nickname,password_hash)
             VALUES ($1,$1,'fixture') RETURNING id",
        )
        .bind(identity)
        .fetch_one(&pool)
        .await?;
        let account = super::mysql_migrator::resolve_account(&pool, None, identity).await?;
        assert_eq!(account.id, id);
        assert!(!account.explicitly_bound);
        let mut writer = pool.begin().await?;
        let writer_pid: i32 =
            sqlx::query_scalar("SELECT pg_backend_pid() FROM user_account WHERE id=$1 FOR UPDATE")
                .bind(id)
                .fetch_one(&mut *writer)
                .await?;
        let issuance = finish_login(
            &pool,
            &store,
            None,
            id,
            LoginVerification::LegacyUsername(identity),
            false,
        );
        let commit_conflict = async {
            wait_for_login_account_lock(&pool, writer_pid).await?;
            assert_eq!(
                sqlx::query(conflict)
                    .bind(id)
                    .execute(&mut *writer)
                    .await?
                    .rows_affected(),
                1
            );
            writer.commit().await
        };
        let (login, committed) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(issuance, commit_conflict)
        })
        .await?;
        committed?;
        assert!(
            matches!(
                login,
                Err(AppError::Business {
                    code: ErrorCode::UserAlreadyExists,
                    ..
                })
            ),
            "{identity} must reject the conflict found after locking the account"
        );
        assert_eq!(store.count_online_sessions().await?, 0);
    }
    Ok(())
}

async fn wait_for_login_account_lock(
    pool: &rhenium_infra::db::PgPool,
    writer_pid: i32,
) -> Result<(), sqlx::Error> {
    while !sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
         WHERE query LIKE 'SELECT username, nickname, %FOR UPDATE'
           AND $1=ANY(pg_blocking_pids(pid)))",
    )
    .bind(writer_pid)
    .fetch_one(pool)
    .await?
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Ok(())
}
