use std::{
    collections::BTreeSet,
    io::Write,
    sync::{Arc, OnceLock},
};

use axum::{
    body::{Body, Bytes},
    extract::{rejection::QueryRejection, Path, Query, State},
    http::{header, HeaderValue},
    response::Response,
    Extension,
};
use futures_lite::stream;
use rhenium_auth::{
    authz::{contest_decision, tx_check, ContestPolicy},
    perm, CurrentUser, PolicyGuard,
};
use rhenium_core::{
    AppError, AppResult, ContestId, ErrorCode, JudgeStatus, RequestContext, SubmissionId, UserId,
    UtcDateTime,
};
use rhenium_infra::{db::PgPool, storage::validate_archive_entry_path};
use sqlx::FromRow;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use super::dto::{ContestSubmissionExportQuery, ContestSubmissionExportScope};
use crate::shared::{record_admin_operation, Audit};

pub const MAX_EXPORT_SUBMISSIONS: usize = 10_000;
pub const MAX_EXPORT_CODE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_CONCURRENT_SUBMISSION_EXPORTS: usize = 2;
const HEADERS: [&str; 12] = [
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
    "提交代码",
];
static EXPORTS: OnceLock<Arc<Semaphore>> = OnceLock::new();

#[derive(FromRow)]
struct ExportRow {
    id: SubmissionId,
    problem_id: rhenium_core::ProblemId,
    display_seq: i32,
    title: String,
    user_id: UserId,
    username: Option<String>,
    nickname: Option<String>,
    language_name: String,
    status: i16,
    created_at: UtcDateTime,
    code: String,
}

const BOUNDS: &str = "WITH lineup AS (
 SELECT cp.problem_id FROM contest_problem cp JOIN problem p ON p.id=cp.problem_id WHERE cp.contest_id=$1
), eligible AS (
 SELECT s.code FROM submission s JOIN lineup p ON p.problem_id=s.problem_id
 WHERE s.contest_id=$1 AND s.created_at BETWEEN $2 AND $3 AND ($4::boolean = false OR s.status=0)
) SELECT COUNT(*)::bigint, COALESCE(SUM(OCTET_LENGTH(code)),0)::bigint FROM eligible";
const ROWS: &str = "WITH lineup AS (
 SELECT cp.problem_id,cp.display_seq,p.title FROM contest_problem cp JOIN problem p ON p.id=cp.problem_id WHERE cp.contest_id=$1
) SELECT s.id,s.problem_id,p.display_seq,p.title,s.user_id,u.username,u.nickname,
 s.status,s.created_at,s.code,COALESCE(l.name,s.language_id::text) AS language_name
 FROM submission s JOIN lineup p ON p.problem_id=s.problem_id
 LEFT JOIN user_account u ON u.id=s.user_id LEFT JOIN language l ON l.id=s.language_id
 WHERE s.contest_id=$1 AND s.created_at BETWEEN $2 AND $3 AND ($4::boolean=false OR s.status=0)
 ORDER BY p.display_seq ASC,s.created_at ASC,s.id ASC LIMIT 10001";

#[utoipa::path(
    get, operation_id = "export_contest_submissions", path = "/api/admin/contests/{id}/submissions/export", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ContestSubmissionExportQuery),
    responses(
        (status = 200, description = "ZIP archive", body = Vec<u8>, content_type = "application/zip", headers(("Content-Disposition" = String), ("Cache-Control" = String, description = "private, no-store"), ("X-Content-Type-Options" = String, description = "nosniff"))),
        (status = 400, description = "Invalid scope or export exceeds limits"), (status = 401, description = "Authentication required"),
        (status = 403, description = "Contest management permission required"), (status = 404, description = "Contest not found"), (status = 429, description = "Export capacity is full")
    )
)]
pub async fn export_submissions(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    query: Result<Query<ContestSubmissionExportQuery>, QueryRejection>,
    Extension(context): Extension<RequestContext>,
) -> AppResult<Response> {
    let semaphore =
        EXPORTS.get_or_init(|| Arc::new(Semaphore::new(MAX_CONCURRENT_SUBMISSION_EXPORTS)));
    export_submissions_with_controls(&pool, &actor, id, query, &context, semaphore, None).await
}

#[doc(hidden)]
pub async fn export_submissions_with_controls(
    pool: &PgPool,
    actor: &rhenium_auth::AuthSession,
    id: ContestId,
    query: Result<Query<ContestSubmissionExportQuery>, QueryRejection>,
    context: &RequestContext,
    semaphore: &Arc<Semaphore>,
    before_pack: Option<Box<dyn FnOnce() + Send + 'static>>,
) -> AppResult<Response> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let live_actor = tx_check::actor(&mut tx, actor).await?;
    if !(PolicyGuard::has_permission(&live_actor, perm::CONTEST_CREATE)
        || PolicyGuard::has_permission_prefix(&live_actor, perm::CONTEST_UPDATE)
        || PolicyGuard::has_permission(&live_actor, perm::CONTEST_VIEW_ALL))
    {
        return Err(AppError::biz(ErrorCode::PermForbidden, "无权执行此操作"));
    }
    let now_ms = UtcDateTime::now().unix_timestamp() * 1_000;
    let decision =
        contest_decision(&mut tx, &live_actor, id, ContestPolicy::StaffManage, now_ms).await?;
    PolicyGuard::require_permission(&live_actor, perm::SUBMISSION_VIEW_ALL)?;
    let Query(query) = query
        .map_err(|_| AppError::biz(ErrorCode::BadRequest, "导出范围参数无效，仅支持 ac 或 all"))?;
    let ac_only = matches!(query.scope, ContestSubmissionExportScope::Ac);
    let (count, bytes): (i64, i64) = sqlx::query_as(BOUNDS)
        .bind(id)
        .bind(decision.facts.start_time)
        .bind(decision.facts.end_time)
        .bind(ac_only)
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    if count > MAX_EXPORT_SUBMISSIONS as i64 {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "待导出提交数量超过上限（最多 10000 条），请仅导出 AC 提交或联系系统管理员处理",
        ));
    }
    if bytes > MAX_EXPORT_CODE_BYTES as i64 {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "待导出代码总大小超过上限（最多 32 MiB），请仅导出 AC 提交或联系系统管理员处理",
        ));
    }
    let permit = Arc::clone(semaphore)
        .try_acquire_owned()
        .map_err(|_| AppError::biz(ErrorCode::RateLimitExceeded, "当前导出任务较多，请稍后重试"))?;
    let rows = sqlx::query_as::<_, ExportRow>(ROWS)
        .bind(id)
        .bind(decision.facts.start_time)
        .bind(decision.facts.end_time)
        .bind(ac_only)
        .fetch_all(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let loaded_bytes = rows.iter().map(|row| row.code.len()).sum::<usize>();
    if rows.len() > MAX_EXPORT_SUBMISSIONS {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "待导出提交数量超过上限（最多 10000 条），请仅导出 AC 提交或联系系统管理员处理",
        ));
    }
    if loaded_bytes > MAX_EXPORT_CODE_BYTES {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "待导出代码总大小超过上限（最多 32 MiB），请仅导出 AC 提交或联系系统管理员处理",
        ));
    }
    for row in &rows {
        if JudgeStatus::from_i16(row.status).is_none() {
            return Err(AppError::internal("unknown submission status"));
        }
    }
    tx.commit().await.map_err(AppError::internal)?;
    let submission_count = rows.len();
    let (archive, permit) = tokio::task::spawn_blocking(move || {
        if let Some(before_pack) = before_pack {
            before_pack();
        }
        build_archive(rows, permit)
    })
    .await
    .map_err(AppError::internal)??;
    let archive_bytes = archive.len();
    let mut audit_tx = pool.begin().await.map_err(AppError::internal)?;
    record_admin_operation(
        &mut audit_tx,
        Audit {
            actor: &live_actor,
            context,
        },
        "EXPORT",
        "contest",
        Some(id.get()),
        "导出比赛提交记录",
        Some(serde_json::json!({
            "scope": query.scope.as_str(),
            "submission_count": submission_count,
            "archive_bytes": archive_bytes
        })),
    )
    .await?;
    audit_tx.commit().await.map_err(AppError::internal)?;
    let body = Body::from_stream(stream::unfold(
        (archive, 0usize, Some(permit)),
        |(bytes, offset, permit)| async move {
            if offset >= bytes.len() {
                return None;
            }
            let end = (offset + 64 * 1024).min(bytes.len());
            let chunk = Bytes::copy_from_slice(&bytes[offset..end]);
            Some((
                Ok::<_, std::convert::Infallible>(chunk),
                (bytes, end, permit),
            ))
        },
    ));
    let mut response = Response::new(body);
    *response.status_mut() = axum::http::StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"contest_{}_{}_submissions.zip\"",
            id.get(),
            query.scope.as_str()
        ))
        .map_err(AppError::internal)?,
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(response)
}

fn build_archive(
    rows: Vec<ExportRow>,
    permit: OwnedSemaphorePermit,
) -> AppResult<(Vec<u8>, OwnedSemaphorePermit)> {
    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut paths = BTreeSet::new();
    add_entry(&mut zip, &mut paths, "submissions.csv", options)?;
    zip.write_all("\u{feff}".as_bytes())
        .map_err(AppError::internal)?;
    write_csv_row(&mut zip, &HEADERS)?;
    for row in &rows {
        let status = status_label(
            JudgeStatus::from_i16(row.status)
                .ok_or_else(|| AppError::internal("unknown submission status"))?,
        );
        let code_path = format!(
            "codes/{}_{}/{}/{}_{}.{}",
            sequence_label(row.display_seq),
            row.problem_id.get(),
            author_dir(row.user_id.get(), row.username.as_deref().unwrap_or("")),
            row.id.get(),
            status,
            language_extension(&row.language_name)
        );
        let time = row
            .created_at
            .into_inner()
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(AppError::internal)?;
        let submit_id = row.id.get().to_string();
        let problem_id = row.problem_id.get().to_string();
        let problem_seq = sequence_label(row.display_seq);
        let user_id = row.user_id.get().to_string();
        let username = row.username.as_deref().unwrap_or("");
        let nickname = row.nickname.as_deref().unwrap_or("");
        let language = row.language_name.as_str();
        let values = [
            submit_id.as_str(),
            problem_id.as_str(),
            problem_seq.as_str(),
            row.title.as_str(),
            user_id.as_str(),
            username,
            nickname,
            language,
            status,
            time.as_str(),
            code_path.as_str(),
            row.code.as_str(),
        ];
        write_csv_row(&mut zip, &values)?;
    }
    for row in &rows {
        let status = status_label(
            JudgeStatus::from_i16(row.status)
                .ok_or_else(|| AppError::internal("unknown submission status"))?,
        );
        let code_path = format!(
            "codes/{}_{}/{}/{}_{}.{}",
            sequence_label(row.display_seq),
            row.problem_id.get(),
            author_dir(row.user_id.get(), row.username.as_deref().unwrap_or("")),
            row.id.get(),
            status,
            language_extension(&row.language_name)
        );
        add_entry(&mut zip, &mut paths, &code_path, options)?;
        zip.write_all(row.code.as_bytes())
            .map_err(AppError::internal)?;
    }
    drop(rows);
    let bytes = zip.finish().map_err(AppError::internal)?.into_inner();
    Ok((bytes, permit))
}

fn add_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    paths: &mut BTreeSet<String>,
    path: &str,
    options: SimpleFileOptions,
) -> AppResult<()> {
    validate_archive_entry_path(path)?;
    if !paths.insert(path.to_owned()) {
        return Err(AppError::internal("duplicate archive path"));
    }
    zip.start_file(path, options).map_err(AppError::internal)
}

fn write_csv_row<W: Write>(writer: &mut W, values: &[impl AsRef<str>]) -> AppResult<()> {
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            writer.write_all(b",").map_err(AppError::internal)?;
        }
        let value = value.as_ref();
        let formula = value.starts_with(['=', '+', '-', '@', '\t', '\r'])
            || value.trim_start().starts_with(['=', '+', '-', '@']);
        let value = if formula {
            format!("'{value}")
        } else {
            value.to_owned()
        };
        writer.write_all(b"\"").map_err(AppError::internal)?;
        writer
            .write_all(value.replace('"', "\"\"").as_bytes())
            .map_err(AppError::internal)?;
        writer.write_all(b"\"").map_err(AppError::internal)?;
    }
    writer.write_all(b"\r\n").map_err(AppError::internal)
}

fn sequence_label(seq: i32) -> String {
    if seq < 0 {
        return format!("P{seq}");
    }
    let mut value = seq as u32 + 1;
    let mut label = String::new();
    while value > 0 {
        value -= 1;
        label.insert(0, char::from(b'A' + (value % 26) as u8));
        value /= 26;
    }
    label
}

fn author_dir(user_id: i64, username: &str) -> String {
    let mut safe = String::new();
    let mut last_underscore = false;
    for ch in username.bytes() {
        let ch = if ch.is_ascii_alphanumeric() || b"._-".contains(&ch) {
            ch as char
        } else {
            '_'
        };
        if ch == '_' && last_underscore {
            continue;
        }
        safe.push(ch);
        last_underscore = ch == '_';
        if safe.len() == 32 {
            break;
        }
    }
    let safe = safe.trim_matches(['.', '_', '-']);
    let mut safe = safe.to_owned();
    while safe.contains("..") {
        safe = safe.replace("..", "_");
    }
    let upper = safe.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    let reserved = matches!(stem, "CON" | "PRN" | "AUX" | "NUL")
        || (1..=9).any(|n| stem == format!("COM{n}") || stem == format!("LPT{n}"));
    if safe.is_empty() || reserved {
        format!("u{user_id}")
    } else {
        format!("u{user_id}_{safe}")
    }
}

fn language_extension(language: &str) -> &'static str {
    let name = language.trim().to_ascii_lowercase();
    if name.contains("c++") || name.contains("cpp") || name.contains("g++") {
        "cpp"
    } else if name == "c" || name.starts_with("c ") || name.starts_with("gcc") {
        "c"
    } else if name.contains("python") || name.contains("pypy") {
        "py"
    } else if name.contains("typescript") {
        "ts"
    } else if name.contains("javascript") || name.contains("node") {
        "js"
    } else if name.contains("java") {
        "java"
    } else if name.contains("rust") {
        "rs"
    } else if name == "go" || name.starts_with("go ") || name.contains("golang") {
        "go"
    } else if name.contains("pascal") {
        "pas"
    } else if name.contains("kotlin") {
        "kt"
    } else if name.contains("c#") || name.contains("csharp") {
        "cs"
    } else {
        "txt"
    }
}

fn status_label(status: JudgeStatus) -> &'static str {
    match status {
        JudgeStatus::Accepted => "AC",
        JudgeStatus::WrongAnswer => "WA",
        JudgeStatus::TimeLimitExceeded => "TLE",
        JudgeStatus::MemoryLimitExceeded => "MLE",
        JudgeStatus::RuntimeError => "RE",
        JudgeStatus::CompileError => "CE",
        JudgeStatus::PresentationError => "PE",
        JudgeStatus::SystemError => "SE",
        JudgeStatus::Pending => "Pending",
        JudgeStatus::Compiling => "Compiling",
        JudgeStatus::Judging => "Judging",
        JudgeStatus::Cancelled => "Cancelled",
        JudgeStatus::SubmittedFailed => "Failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn sequence_language_and_author_paths_are_sanitized() {
        assert_eq!(sequence_label(0), "A");
        assert_eq!(sequence_label(25), "Z");
        assert_eq!(sequence_label(26), "AA");
        assert_eq!(sequence_label(-1), "P-1");
        assert_eq!(author_dir(7, "alice /.."), "u7_alice");
        assert_eq!(author_dir(7, "CON"), "u7");
        assert_eq!(author_dir(7, "CON.txt"), "u7");
        assert_eq!(author_dir(7, "aux.1"), "u7");
        assert_eq!(author_dir(7, "foo..bar"), "u7_foo_bar");
        assert_eq!(language_extension("C++ 17"), "cpp");
        assert_eq!(language_extension("C++ 20 With O2"), "cpp");
        assert_eq!(language_extension("C 11"), "c");
        assert_eq!(language_extension("Python 3"), "py");
        assert_eq!(language_extension("JavaScript"), "js");
        assert_eq!(language_extension("Java 17"), "java");
        assert_eq!(language_extension("TypeScript"), "ts");
        assert_eq!(language_extension("Rust"), "rs");
        assert_eq!(language_extension("Go"), "go");
        assert_eq!(language_extension("Free Pascal"), "pas");
        assert_eq!(language_extension("Kotlin 2"), "kt");
        assert_eq!(language_extension("Node.js"), "js");
        assert_eq!(language_extension("UnknownLang"), "txt");
    }

    #[test]
    fn csv_writer_quotes_and_neutralizes_formula_cells() {
        let mut csv = Vec::new();
        write_csv_row(&mut csv, &["=1+1", "a,\"b\"", "  @x"]).expect("CSV writes");
        assert_eq!(
            String::from_utf8(csv).expect("UTF-8"),
            "\"'=1+1\",\"a,\"\"b\"\"\",\"'  @x\"\r\n"
        );
    }

    #[test]
    fn empty_export_is_a_bom_header_only_zip() {
        let permit = Arc::new(Semaphore::new(1))
            .try_acquire_owned()
            .expect("permit available");
        let (bytes, permit) = build_archive(Vec::new(), permit).expect("archive builds");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("valid zip");
        assert_eq!(archive.len(), 1);
        let mut csv = String::new();
        archive
            .by_name("submissions.csv")
            .expect("CSV exists")
            .read_to_string(&mut csv)
            .expect("CSV reads");
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.ends_with("\r\n"));
        assert_eq!(csv.matches(',').count(), 11);
        drop(permit);
    }
}
