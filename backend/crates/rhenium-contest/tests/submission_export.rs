use std::{
    error::Error,
    io::Read,
    sync::{mpsc, Arc},
    time::Duration,
};

use axum::{
    body::to_bytes,
    extract::Query,
    http::{header, Uri},
};
use rhenium_auth::{perm, AuthSession};
use rhenium_contest::rank::{
    export::{export_submissions_with_controls, MAX_EXPORT_CODE_BYTES},
    ContestSubmissionExportQuery, ContestSubmissionExportScope,
};
use rhenium_core::{AppError, ContestId, ErrorCode, RequestContext, UserId};
use rhenium_infra::db::PgPool;
use serde_json::Value;
use tokio::sync::Semaphore;
use zip::ZipArchive;

const START: i64 = 1_650_000_000;
const END: i64 = 1_650_003_600;

struct Fixture {
    contest: ContestId,
    manager: AuthSession,
    cpp_lang: i64,
    python_lang: i64,
    java_lang: i64,
}

fn id(value: i64) -> UserId {
    UserId::new(value).unwrap_or(UserId(std::num::NonZeroI64::MIN))
}

fn contest_id(value: i64) -> ContestId {
    ContestId::new(value).unwrap_or(ContestId(std::num::NonZeroI64::MIN))
}

fn at(value: i64) -> rhenium_core::UtcDateTime {
    rhenium_core::UtcDateTime::from_unix_timestamp(value).unwrap_or(
        rhenium_core::UtcDateTime::from_offset(time::OffsetDateTime::UNIX_EPOCH),
    )
}

fn session(user_id: i64, permissions: &[&str]) -> AuthSession {
    AuthSession {
        user_id: id(user_id),
        username: format!("fixture-{user_id}"),
        roles: Vec::new(),
        perms: permissions
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        login_ip: None,
        login_at: None,
    }
}

fn context() -> RequestContext {
    RequestContext {
        trace_id: "submission-export-test".to_owned(),
        client_ip: None,
    }
}

async fn fixture(pool: &PgPool) -> Result<Fixture, Box<dyn Error>> {
    for (user_id, username, nickname) in [
        (1, "manager", "Manager"),
        (2, "creator", "Creator"),
        (3, "subonly", "Subonly"),
        (4, "viewer", "Viewer"),
        (5, "teacher", "Teacher"),
        (6, "nosub", "No submission permission"),
        (7, "recheck", "Recheck"),
        (8, "author-one", "  @cmd"),
        (9, "author-two", "=1+1"),
        (10, "author-three", "Ordinary"),
    ] {
        sqlx::query(
            "INSERT INTO user_account (id, username, nickname, password_hash) VALUES ($1,$2,$3,'fixture')",
        )
        .bind(user_id)
        .bind(username)
        .bind(nickname)
        .execute(pool)
        .await?;
    }

    for (role_code, grants, users) in [
        (
            "export-manager",
            vec![perm::CONTEST_UPDATE, perm::SUBMISSION_VIEW_ALL],
            vec![1],
        ),
        (
            "export-submission-only",
            vec![perm::SUBMISSION_VIEW_ALL],
            vec![3],
        ),
        (
            "export-viewer",
            vec![perm::CONTEST_VIEW_ALL, perm::SUBMISSION_VIEW_ALL],
            vec![4],
        ),
        ("export-no-submission", vec![perm::CONTEST_UPDATE], vec![6]),
        (
            "export-recheck",
            vec![perm::CONTEST_UPDATE, perm::SUBMISSION_VIEW_ALL],
            vec![7],
        ),
        ("teacher", Vec::new(), vec![5]),
    ] {
        let role_id: i64 =
            sqlx::query_scalar("INSERT INTO role (name, code) VALUES ($1,$1) ON CONFLICT (code) DO UPDATE SET name=EXCLUDED.name RETURNING id")
                .bind(role_code)
                .fetch_one(pool)
                .await?;
        for grant in grants {
            let permission_id: i64 = sqlx::query_scalar(
                "INSERT INTO permission (name, code) VALUES ($1,$1) ON CONFLICT (code) DO UPDATE SET name=EXCLUDED.name RETURNING id",
            )
            .bind(grant)
            .fetch_one(pool)
            .await?;
            sqlx::query("INSERT INTO role_permission (role_id, permission_id) VALUES ($1,$2)")
                .bind(role_id)
                .bind(permission_id)
                .execute(pool)
                .await?;
        }
        for user_id in users {
            sqlx::query("INSERT INTO user_role (user_id, role_id) VALUES ($1,$2)")
                .bind(user_id)
                .bind(role_id)
                .execute(pool)
                .await?;
        }
    }

    sqlx::query(
        "INSERT INTO contest (id, creator_id, title, start_time, end_time) VALUES (1,2,'export fixture',$1,$2)",
    )
    .bind(at(START))
    .bind(at(END))
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO contest_collaborator (contest_id,user_id) VALUES (1,1),(1,3),(1,6),(1,7)",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO problem (id,title,created_by,updated_by) VALUES (1,'Quoted \"title\"',2,2),(2,'=1+1',2,2),(3,'Removed problem',2,2)",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO contest_problem (contest_id,problem_id,display_seq) VALUES (1,1,0),(1,2,1)",
    )
    .execute(pool)
    .await?;
    let cpp_lang = sqlx::query_scalar("SELECT id FROM language WHERE name='C++ 17'")
        .fetch_one(pool)
        .await?;
    let python_lang = sqlx::query_scalar("SELECT id FROM language WHERE name='Python 3'")
        .fetch_one(pool)
        .await?;
    let java_lang = sqlx::query_scalar("SELECT id FROM language WHERE name='Java 17'")
        .fetch_one(pool)
        .await?;
    Ok(Fixture {
        contest: contest_id(1),
        manager: session(1, &[perm::CONTEST_UPDATE, perm::SUBMISSION_VIEW_ALL]),
        cpp_lang,
        python_lang,
        java_lang,
    })
}

struct SubmissionSeed<'a> {
    submission_id: i64,
    problem_id: i64,
    user_id: i64,
    language_id: i64,
    status: i16,
    created_at: i64,
    code: &'a str,
}

async fn add_submission(pool: &PgPool, seed: SubmissionSeed<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO submission (id,problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at) VALUES ($1,$2,$3,1,$4,$5,$6,'127.0.0.1',$7)",
    )
    .bind(seed.submission_id)
    .bind(seed.problem_id)
    .bind(seed.user_id)
    .bind(seed.language_id)
    .bind(seed.status)
    .bind(seed.code)
    .bind(at(seed.created_at))
    .execute(pool)
    .await?;
    Ok(())
}

fn query(
    raw: &str,
) -> Result<Query<ContestSubmissionExportQuery>, axum::extract::rejection::QueryRejection> {
    let uri = match raw {
        "" => Uri::from_static("http://localhost/api/admin/contests/1/submissions/export"),
        "?scope=wrong" => {
            Uri::from_static("http://localhost/api/admin/contests/1/submissions/export?scope=wrong")
        }
        "?scope=bad" => {
            Uri::from_static("http://localhost/api/admin/contests/1/submissions/export?scope=bad")
        }
        "?scope=ac&extra=1" => Uri::from_static(
            "http://localhost/api/admin/contests/1/submissions/export?scope=ac&extra=1",
        ),
        _ => Uri::from_static("http://localhost/api/admin/contests/1/submissions/export?scope=ac"),
    };
    Query::try_from_uri(&uri)
}

fn valid_query(
    scope: ContestSubmissionExportScope,
) -> Result<Query<ContestSubmissionExportQuery>, axum::extract::rejection::QueryRejection> {
    Ok(Query(ContestSubmissionExportQuery { scope }))
}

async fn export(
    pool: &PgPool,
    actor: &AuthSession,
    id: ContestId,
    query: Result<Query<ContestSubmissionExportQuery>, axum::extract::rejection::QueryRejection>,
    semaphore: &Arc<Semaphore>,
    before_pack: Option<Box<dyn FnOnce() + Send + 'static>>,
) -> Result<axum::response::Response, AppError> {
    export_submissions_with_controls(pool, actor, id, query, &context(), semaphore, before_pack)
        .await
}

fn error_code(error: &AppError) -> ErrorCode {
    match error {
        AppError::Business { code, .. } => *code,
        AppError::Internal(_) => ErrorCode::InternalError,
    }
}

fn require_error<T>(
    result: Result<T, AppError>,
    message: &'static str,
) -> Result<AppError, std::io::Error> {
    result.err().ok_or_else(|| std::io::Error::other(message))
}

async fn audit_count(pool: &PgPool, contest: i64) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM operation_log WHERE op_type='EXPORT' AND target_type='contest' AND target_id=$1",
    )
    .bind(contest)
    .fetch_one(pool)
    .await
}

async fn archive_body(response: axum::response::Response) -> Result<Vec<u8>, Box<dyn Error>> {
    let body = to_bytes(response.into_body(), usize::MAX).await?;
    Ok(body.to_vec())
}

fn parse_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = input.trim_start_matches('\u{feff}').chars().peekable();
    let mut quoted = false;
    while let Some(character) = chars.next() {
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted && chars.peek() == Some(&'\n') => {
                chars.next();
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(character),
        }
    }
    rows
}

fn zip_entries(
    bytes: Vec<u8>,
) -> Result<ZipArchive<std::io::Cursor<Vec<u8>>>, zip::result::ZipError> {
    ZipArchive::new(std::io::Cursor::new(bytes))
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn scopes_windows_lineup_staff_order_csv_and_source_bytes(
    pool: PgPool,
) -> Result<(), Box<dyn Error>> {
    let fixture = fixture(&pool).await?;
    let code = "=1+1\n\"quoted\"\n";
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 1,
            problem_id: 2,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: START,
            code,
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 2,
            problem_id: 1,
            user_id: 9,
            language_id: fixture.python_lang,
            status: -1,
            created_at: START + 20,
            code: "print('wa')",
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 3,
            problem_id: 1,
            user_id: 10,
            language_id: fixture.java_lang,
            status: 1,
            created_at: START + 20,
            code: "class Tle {}",
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 4,
            problem_id: 1,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: -2,
            created_at: END,
            code: "compile error",
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 5,
            problem_id: 2,
            user_id: 1,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: START + 10,
            code: "staff ac",
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 6,
            problem_id: 1,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: START - 1,
            code: "before",
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 7,
            problem_id: 1,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: END + 1,
            code: "after",
        },
    )
    .await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 8,
            problem_id: 3,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: START + 5,
            code: "removed",
        },
    )
    .await?;
    let semaphore = Arc::new(Semaphore::new(1));

    let ac_response = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &semaphore,
        None,
    )
    .await?;
    assert_eq!(ac_response.status(), axum::http::StatusCode::OK);
    assert_eq!(
        ac_response.headers()[header::CONTENT_TYPE],
        "application/zip"
    );
    assert_eq!(
        ac_response.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"contest_1_ac_submissions.zip\""
    );
    assert_eq!(
        ac_response.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    assert_eq!(
        ac_response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    let ac_bytes = archive_body(ac_response).await?;
    let ac_len = ac_bytes.len();
    let mut ac_zip = zip_entries(ac_bytes)?;
    let mut csv = Vec::new();
    ac_zip.by_name("submissions.csv")?.read_to_end(&mut csv)?;
    assert!(csv.starts_with(&[0xef, 0xbb, 0xbf]));
    let csv_text = String::from_utf8(csv)?;
    assert!(csv_text.contains("\r\n"));
    let parsed = parse_csv(&csv_text);
    assert_eq!(
        parsed[0],
        [
            "提交编号",
            "题目ID",
            "比赛内题目编号",
            "题目名",
            "提交作者ID",
            "提交作者用户名",
            "提交作者昵称",
            "编程语言",
            "判题情况",
            "提交时间",
            "代码文件",
            "提交代码"
        ]
    );
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[1][0], "1");
    assert_eq!(parsed[2][0], "5");
    assert_eq!(parsed[1][3], "'=1+1");
    assert_eq!(parsed[1][6], "'  @cmd");
    assert!(parsed[1][9].ends_with('Z'));
    assert!(parsed[1][10].ends_with("_AC.cpp"));
    assert_eq!(parsed[1][11], "'=1+1\n\"quoted\"\n");
    let mut exported_code = Vec::new();
    ac_zip
        .by_name(&parsed[1][10])?
        .read_to_end(&mut exported_code)?;
    assert_eq!(exported_code, code.as_bytes());
    assert_eq!(ac_zip.len(), 3);
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM operation_log WHERE op_type='EXPORT' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(detail["scope"], "ac");
    assert_eq!(detail["submission_count"], 2);
    assert_eq!(detail["archive_bytes"], ac_len);

    let all_response = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::All),
        &semaphore,
        None,
    )
    .await?;
    let all_bytes = archive_body(all_response).await?;
    let mut all_zip = zip_entries(all_bytes)?;
    let mut all_csv = String::new();
    all_zip
        .by_name("submissions.csv")?
        .read_to_string(&mut all_csv)?;
    let rows = parse_csv(&all_csv);
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[1][0], "2");
    assert_eq!(rows[2][0], "3");
    assert_eq!(rows[3][0], "4");
    assert_eq!(rows[4][0], "1");
    assert_eq!(rows[5][0], "5");
    assert!(rows[2][10].ends_with("_TLE.java"));
    assert!(rows[3][10].ends_with("_CE.cpp"));
    for row in rows.iter().skip(1) {
        let mut source = Vec::new();
        all_zip.by_name(&row[10])?.read_to_end(&mut source)?;
        let original: String = sqlx::query_scalar("SELECT code FROM submission WHERE id=$1")
            .bind(row[0].parse::<i64>()?)
            .fetch_one(&pool)
            .await?;
        assert_eq!(source, original.as_bytes());
    }
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM operation_log WHERE op_type='EXPORT' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(detail["scope"], "all");
    assert_eq!(detail["submission_count"], 5);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn empty_export_returns_header_only_archive_and_audit(
    pool: PgPool,
) -> Result<(), Box<dyn Error>> {
    let fixture = fixture(&pool).await?;
    let response = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &Arc::new(Semaphore::new(1)),
        None,
    )
    .await?;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let mut archive = zip_entries(archive_body(response).await?)?;
    assert_eq!(archive.len(), 1);
    let mut csv = Vec::new();
    archive.by_name("submissions.csv")?.read_to_end(&mut csv)?;
    assert!(csv.starts_with(&[0xef, 0xbb, 0xbf]));
    let parsed = parse_csv(&String::from_utf8(csv)?);
    assert_eq!(parsed.len(), 1);
    assert_eq!(audit_count(&pool, 1).await?, 1);
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM operation_log WHERE op_type='EXPORT'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(detail["submission_count"], 0);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn authorization_and_query_validation_precede_source_and_audit(
    pool: PgPool,
) -> Result<(), Box<dyn Error>> {
    let fixture = fixture(&pool).await?;
    let semaphore = Arc::new(Semaphore::new(1));
    for (actor, expected) in [
        (
            session(3, &[perm::SUBMISSION_VIEW_ALL]),
            ErrorCode::PermForbidden,
        ),
        (session(2, &[]), ErrorCode::PermForbidden),
        (
            session(4, &[perm::CONTEST_VIEW_ALL, perm::SUBMISSION_VIEW_ALL]),
            ErrorCode::PermResourceOwnershipRequired,
        ),
        (session(5, &[]), ErrorCode::PermForbidden),
        (
            session(6, &[perm::CONTEST_UPDATE]),
            ErrorCode::PermForbidden,
        ),
    ] {
        let error = require_error(
            export(
                &pool,
                &actor,
                fixture.contest,
                query("?scope=wrong"),
                &semaphore,
                None,
            )
            .await,
            "unauthorized export rejected",
        )?;
        assert_eq!(error_code(&error), expected);
        assert_eq!(audit_count(&pool, 1).await?, 0);
    }

    let revoked_role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='export-recheck'")
        .fetch_one(&pool)
        .await?;
    sqlx::query("DELETE FROM role_permission WHERE role_id=$1 AND permission_id=(SELECT id FROM permission WHERE code=$2)")
        .bind(revoked_role)
        .bind(perm::CONTEST_UPDATE)
        .execute(&pool)
        .await?;
    let stale_session = session(7, &[perm::CONTEST_UPDATE, perm::SUBMISSION_VIEW_ALL]);
    let error = require_error(
        export(
            &pool,
            &stale_session,
            fixture.contest,
            query("?scope=wrong"),
            &semaphore,
            None,
        )
        .await,
        "live admin-read revocation rejected",
    )?;
    assert_eq!(error_code(&error), ErrorCode::PermForbidden);
    assert_eq!(audit_count(&pool, 1).await?, 0);
    let permission_id: i64 = sqlx::query_scalar("SELECT id FROM permission WHERE code=$1")
        .bind(perm::CONTEST_UPDATE)
        .fetch_one(&pool)
        .await?;
    sqlx::query("INSERT INTO role_permission (role_id,permission_id) VALUES ($1,$2)")
        .bind(revoked_role)
        .bind(permission_id)
        .execute(&pool)
        .await?;
    assert_eq!(
        export(
            &pool,
            &stale_session,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None
        )
        .await?
        .status(),
        axum::http::StatusCode::OK
    );

    let missing = require_error(
        export(
            &pool,
            &fixture.manager,
            contest_id(99),
            query("?scope=wrong"),
            &semaphore,
            None,
        )
        .await,
        "missing contest rejected",
    )?;
    assert_eq!(error_code(&missing), ErrorCode::ContestNotFound);
    for raw in ["", "?scope=bad", "?scope=ac&extra=1"] {
        let error = require_error(
            export(
                &pool,
                &fixture.manager,
                fixture.contest,
                query(raw),
                &semaphore,
                None,
            )
            .await,
            "invalid query rejected",
        )?;
        assert_eq!(error_code(&error), ErrorCode::BadRequest);
    }
    assert_eq!(audit_count(&pool, 1).await?, 1);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn exact_count_and_byte_bounds_are_allowed_and_overflow_is_rejected(
    pool: PgPool,
) -> Result<(), Box<dyn Error>> {
    let fixture = fixture(&pool).await?;
    sqlx::query("INSERT INTO submission (problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at) SELECT 1,8,1,$1,0,'x','127.0.0.1',$2 + g * interval '1 microsecond' FROM generate_series(1,10000) AS g")
        .bind(fixture.cpp_lang)
        .bind(at(START))
        .execute(&pool)
        .await?;
    let semaphore = Arc::new(Semaphore::new(1));
    let response = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &semaphore,
        None,
    )
    .await?;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let _ = archive_body(response).await?;
    assert_eq!(audit_count(&pool, 1).await?, 1);
    sqlx::query("INSERT INTO submission (problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at) VALUES (1,8,1,$1,0,'x','127.0.0.1',$2)")
        .bind(fixture.cpp_lang)
        .bind(at(START + 1))
        .execute(&pool)
        .await?;
    let error = require_error(
        export(
            &pool,
            &fixture.manager,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None,
        )
        .await,
        "count overflow",
    )?;
    assert_eq!(error_code(&error), ErrorCode::ValidationFailed);
    assert!(matches!(error, AppError::Business { message, .. } if message.contains("数量")));
    assert_eq!(audit_count(&pool, 1).await?, 1);

    sqlx::query("DELETE FROM submission").execute(&pool).await?;
    sqlx::query("INSERT INTO submission (problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at) SELECT 1,8,1,$1,0,repeat('x',65536),'127.0.0.1',$2 + g * interval '1 microsecond' FROM generate_series(1,512) AS g")
        .bind(fixture.cpp_lang)
        .bind(at(START))
        .execute(&pool)
        .await?;
    let response = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &semaphore,
        None,
    )
    .await?;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let _ = archive_body(response).await?;
    sqlx::query("INSERT INTO submission (problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at) VALUES (1,8,1,$1,0,'x','127.0.0.1',$2)")
        .bind(fixture.cpp_lang)
        .bind(at(START + 1))
        .execute(&pool)
        .await?;
    let error = require_error(
        export(
            &pool,
            &fixture.manager,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None,
        )
        .await,
        "byte overflow",
    )?;
    assert_eq!(error_code(&error), ErrorCode::ValidationFailed);
    assert!(matches!(error, AppError::Business { message, .. } if message.contains("代码总大小")));
    assert_eq!(MAX_EXPORT_CODE_BYTES, 32 * 1024 * 1024);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn concurrency_cancellation_and_response_body_hold_permit_until_drop(
    pool: PgPool,
) -> Result<(), Box<dyn Error>> {
    let fixture = fixture(&pool).await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 1,
            problem_id: 1,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: START,
            code: "x",
        },
    )
    .await?;
    let semaphore = Arc::new(Semaphore::new(1));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let first_pool = pool.clone();
    let first_actor = fixture.manager.clone();
    let first_sem = semaphore.clone();
    let first = tokio::spawn(async move {
        export(
            &first_pool,
            &first_actor,
            contest_id(1),
            valid_query(ContestSubmissionExportScope::Ac),
            &first_sem,
            Some(Box::new(move || {
                let _ = started_tx.send(());
                let _ = release_rx.recv();
            })),
        )
        .await
    });
    tokio::task::spawn_blocking(move || started_rx.recv_timeout(Duration::from_secs(5))).await??;
    let before = audit_count(&pool, 1).await?;
    let saturated = require_error(
        export(
            &pool,
            &fixture.manager,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None,
        )
        .await,
        "occupied permit returns 429",
    )?;
    assert_eq!(error_code(&saturated), ErrorCode::RateLimitExceeded);
    assert_eq!(audit_count(&pool, 1).await?, before);
    first.abort();
    let _ = first.await;
    let still_saturated = require_error(
        export(
            &pool,
            &fixture.manager,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None,
        )
        .await,
        "cancelled compression task still holds permit",
    )?;
    assert_eq!(error_code(&still_saturated), ErrorCode::RateLimitExceeded);
    assert_eq!(audit_count(&pool, 1).await?, before);
    release_tx.send(())?;
    tokio::time::timeout(Duration::from_secs(5), async {
        while semaphore.available_permits() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    let fourth = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &semaphore,
        None,
    )
    .await?;
    assert_eq!(fourth.status(), axum::http::StatusCode::OK);
    let error = require_error(
        export(
            &pool,
            &fixture.manager,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None,
        )
        .await,
        "response body retains permit",
    )?;
    assert_eq!(error_code(&error), ErrorCode::RateLimitExceeded);
    let _ = archive_body(fourth).await?;
    assert_eq!(semaphore.available_permits(), 1);
    let fifth = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &semaphore,
        None,
    )
    .await?;
    assert_eq!(fifth.status(), axum::http::StatusCode::OK);
    let _ = archive_body(fifth).await?;
    assert_eq!(audit_count(&pool, 1).await?, before + 2);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL"]
async fn audit_failure_fails_closed_and_releases_permit(
    pool: PgPool,
) -> Result<(), Box<dyn Error>> {
    let fixture = fixture(&pool).await?;
    add_submission(
        &pool,
        SubmissionSeed {
            submission_id: 1,
            problem_id: 1,
            user_id: 8,
            language_id: fixture.cpp_lang,
            status: 0,
            created_at: START,
            code: "x",
        },
    )
    .await?;
    let semaphore = Arc::new(Semaphore::new(1));
    sqlx::query(
        "ALTER TABLE operation_log ADD CONSTRAINT reject_export_test CHECK (op_type <> 'EXPORT')",
    )
    .execute(&pool)
    .await?;
    let error = require_error(
        export(
            &pool,
            &fixture.manager,
            fixture.contest,
            valid_query(ContestSubmissionExportScope::Ac),
            &semaphore,
            None,
        )
        .await,
        "audit failure prevents archive response",
    )?;
    assert!(matches!(error, AppError::Internal(_)));
    assert_eq!(semaphore.available_permits(), 1);
    sqlx::query("ALTER TABLE operation_log DROP CONSTRAINT reject_export_test")
        .execute(&pool)
        .await?;
    let response = export(
        &pool,
        &fixture.manager,
        fixture.contest,
        valid_query(ContestSubmissionExportScope::Ac),
        &semaphore,
        None,
    )
    .await?;
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let _ = archive_body(response).await?;
    assert_eq!(audit_count(&pool, 1).await?, 1);
    Ok(())
}
