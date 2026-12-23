pub(super) async fn populate_file_sizes(
    directory: &std::path::Path,
    row: &mut dto::TestcaseDto,
) -> AppResult<()> {
    let input = rhenium_infra::storage::resolve_existing_file_within(directory, &row.input_file)?;
    let output = rhenium_infra::storage::resolve_existing_file_within(directory, &row.output_file)?;
    row.input_size_bytes = tokio::fs::metadata(input)
        .await
        .map_err(AppError::internal)?
        .len();
    row.output_size_bytes = tokio::fs::metadata(output)
        .await
        .map_err(AppError::internal)?
        .len();
    Ok(())
}

struct InstalledFile {
    target: std::path::PathBuf,
    backup: Option<std::path::PathBuf>,
}

pub(super) struct StagedFileChanges {
    stage: std::path::PathBuf,
    files: Vec<InstalledFile>,
    armed: bool,
}

impl StagedFileChanges {
    pub(super) fn new(stage: std::path::PathBuf) -> Self {
        Self {
            stage,
            files: Vec::new(),
            armed: true,
        }
    }

    pub(super) async fn install(
        &mut self,
        stage: &std::path::Path,
        directory: &std::path::Path,
        filename: &str,
    ) -> AppResult<()> {
        self.files
            .push(install_staged_file(stage, directory, filename).await?);
        Ok(())
    }

    pub(super) async fn rollback(&mut self) {
        restore_files(&mut self.files).await;
    }

    pub(super) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StagedFileChanges {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        while let Some(file) = self.files.pop() {
            if let Some(backup) = file.backup {
                if let Err(error) = std::fs::rename(backup, &file.target) {
                    tracing::error!(%error, path = %file.target.display(), "Failed to restore testcase file after cancellation");
                }
            } else if let Err(error) = std::fs::remove_file(&file.target) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::error!(%error, path = %file.target.display(), "Failed to remove testcase file after cancellation");
                }
            }
        }
        if let Err(error) = std::fs::remove_dir_all(&self.stage) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::error!(%error, path = %self.stage.display(), "Failed to remove testcase stage after cancellation");
            }
        }
    }
}

async fn install_staged_file(
    stage: &std::path::Path,
    directory: &std::path::Path,
    filename: &str,
) -> AppResult<InstalledFile> {
    let target = rhenium_infra::storage::resolve_safe_write_path(directory, filename)?;
    let backup = if tokio::fs::try_exists(&target)
        .await
        .map_err(AppError::internal)?
    {
        let backup = stage.join(format!(".{filename}.backup"));
        tokio::fs::hard_link(&target, &backup)
            .await
            .map_err(AppError::internal)?;
        Some(backup)
    } else {
        None
    };
    tokio::fs::rename(stage.join(filename), &target)
        .await
        .map_err(AppError::internal)?;
    Ok(InstalledFile { target, backup })
}

async fn restore_files(changes: &mut Vec<InstalledFile>) {
    while let Some(file) = changes.pop() {
        let result = if let Some(backup) = file.backup {
            tokio::fs::rename(backup, &file.target).await
        } else {
            tokio::fs::remove_file(&file.target).await
        };
        if let Err(error) = result {
            tracing::error!(%error, path = %file.target.display(), "Failed to restore testcase file");
        }
    }
}

pub(super) async fn lock_problem(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    problem_id: i64,
) -> AppResult<()> {
    let found: Option<i64> = sqlx::query_scalar("SELECT id FROM problem WHERE id=$1 FOR UPDATE")
        .bind(problem_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    found
        .map(|_| ())
        .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))
}

pub(super) async fn bump_problem_version(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    problem_id: i64,
) -> AppResult<()> {
    sqlx::query("UPDATE problem SET judge_version=judge_version+1 WHERE id=$1")
        .bind(problem_id)
        .execute(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    rhenium_infra::db::bump_cache_epoch(tx, "problem_display", problem_id).await?;
    Ok(())
}

pub(super) async fn reorder_cases(
    pool: &PgPool,
    directory: &std::path::Path,
    problem: ProblemId,
    actor: &AuthSession,
    context: &RequestContext,
    case_ids: &[i64],
) -> AppResult<Vec<dto::TestcaseDto>> {
    let requested: HashSet<_> = case_ids.iter().copied().collect();
    if case_ids.is_empty()
        || requested.len() != case_ids.len()
        || case_ids.iter().any(|&id| id <= 0)
    {
        return Err(invalid_case_order());
    }
    let count = i32::try_from(case_ids.len()).map_err(|_| invalid_case_order())?;
    crate::problem::cached_owner(actor, problem, true).await?;
    let problem_id = i64::from(problem);
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    lock_problem(&mut tx, problem_id).await?;
    require_locked_case_owner(&mut tx, problem_id, actor).await?;
    let existing: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM problem_case WHERE problem_id=$1 ORDER BY sort_order, id",
    )
    .bind(problem_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    if existing.len() != requested.len() || existing.iter().any(|id| !requested.contains(id)) {
        return Err(invalid_case_order());
    }

    let positions: Vec<i32> = (0..count).collect();
    sqlx::query(
        "UPDATE problem_case AS pc SET sort_order = ord.pos, updated_at = NOW()
         FROM unnest($2::bigint[], $3::integer[]) AS ord(id, pos)
         WHERE pc.problem_id = $1 AND pc.id = ord.id",
    )
    .bind(problem_id)
    .bind(case_ids)
    .bind(positions)
    .execute(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    bump_problem_version(&mut tx, problem_id).await?;
    crate::shared::record_admin_operation(
        &mut tx,
        actor.user_id,
        "UPDATE",
        "problem",
        Some(problem_id),
        "调整测试点顺序",
        Some(&serde_json::json!({"count": existing.len()})),
        context,
    )
    .await?;
    let mut rows = sqlx::query_as::<_, dto::TestcaseDto>(
        "SELECT id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at
         FROM problem_case WHERE problem_id=$1 ORDER BY sort_order, id",
    )
    .bind(problem_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    for row in &mut rows {
        populate_file_sizes(directory, row).await?;
    }
    tx.commit().await.map_err(AppError::internal)?;
    Ok(rows)
}

fn invalid_case_order() -> AppError {
    AppError::biz(
        ErrorCode::ProblemTestcaseInvalid,
        "必须提供该题目的全部测试点且不得重复",
    )
}

pub(super) async fn write_named_file(
    directory: &std::path::Path,
    filename: &str,
    bytes: &[u8],
) -> AppResult<std::path::PathBuf> {
    service::validate_testcase_filename(
        filename,
        if filename.ends_with(".in") {
            ".in"
        } else {
            ".out"
        },
    )?;
    let path = rhenium_infra::storage::resolve_safe_write_path(directory, filename)?;
    let temporary = directory.join(format!(
        ".{}.{}.tmp",
        uuid::Uuid::new_v4().simple(),
        filename
    ));
    let mut file = tokio::fs::File::create_new(&temporary)
        .await
        .map_err(AppError::internal)?;
    if let Err(error) = file.write_all(bytes).await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(AppError::internal(error));
    }
    if let Err(error) = file.sync_all().await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(AppError::internal(error));
    }
    drop(file);
    if let Err(error) = tokio::fs::rename(&temporary, &path).await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(AppError::internal(error));
    }
    Ok(path)
}

async fn cleanup_names(directory: &std::path::Path, filenames: &[String]) {
    for filename in filenames {
        if let Ok(path) = rhenium_infra::storage::resolve_existing_file_within(directory, filename)
        {
            let _ = tokio::fs::remove_file(path).await;
        }
    }
}

pub(super) async fn remove_unreferenced(
    pool: &PgPool,
    directory: &std::path::Path,
    problem_id: i64,
    candidates: &[String],
) {
    if candidates.is_empty() {
        return;
    }
    let result = async {
        let mut tx = pool.begin().await.map_err(AppError::internal)?;
        lock_problem(&mut tx, problem_id).await?;
        let filenames = sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT candidate FROM unnest($2::text[]) AS files(candidate)
             WHERE NOT EXISTS (SELECT 1 FROM problem_case WHERE problem_id=$1
                               AND (input_file=candidate OR output_file=candidate))",
        )
        .bind(problem_id)
        .bind(candidates)
        .fetch_all(&mut *tx)
        .await
        .map_err(AppError::internal)?;
        cleanup_names(directory, &filenames).await;
        tx.commit().await.map_err(AppError::internal)
    }
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, problem_id, "Testcase cleanup skipped");
    }
}

pub(super) async fn testcase_row<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    problem_id: i64,
    case_id: i64,
) -> AppResult<dto::TestcaseDto> {
    sqlx::query_as::<_, dto::TestcaseDto>("SELECT id,problem_id,input_file,output_file,sort_order,is_enabled,created_at,updated_at FROM problem_case WHERE problem_id=$1 AND id=$2")
        .bind(problem_id).bind(case_id).fetch_optional(executor).await.map_err(AppError::internal)?
        .ok_or_else(|| AppError::biz(ErrorCode::ProblemTestcaseMissing, "测试点不存在"))
}

pub(super) async fn require_case_owner(
    pool: &PgPool,
    problem_id: i64,
    actor: &AuthSession,
) -> AppResult<()> {
    let id = ProblemId::try_from(problem_id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    if crate::problem::cached_owner(actor, id, true)
        .await?
        .is_some()
    {
        return Ok(());
    }
    require_case_owner_in(pool, problem_id, actor).await
}

pub(super) async fn require_locked_case_owner(
    connection: &mut sqlx::PgConnection,
    problem_id: i64,
    actor: &AuthSession,
) -> AppResult<()> {
    let actor = rhenium_auth::authz::tx_check::actor(connection, actor).await?;
    PolicyGuard::require_permission_prefix(&actor, perm::PROBLEM_TESTCASE_MANAGE)?;
    require_case_owner_in(connection, problem_id, &actor).await
}

pub(super) async fn require_case_owner_in<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    problem_id: i64,
    actor: &AuthSession,
) -> AppResult<()> {
    let owner: Option<i64> = sqlx::query_scalar("SELECT created_by FROM problem WHERE id=$1")
        .bind(problem_id)
        .fetch_optional(executor)
        .await
        .map_err(AppError::internal)?;
    let owner = owner.ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    PolicyGuard::require_owner_or_permission(
        actor,
        rhenium_core::UserId::new(owner)
            .ok_or_else(|| AppError::internal("invalid problem owner"))?,
        perm::PROBLEM_TESTCASE_MANAGE_ALL,
    )
}

pub(crate) fn testcase_file_error(error: std::io::Error) -> AppError {
    if error.kind() == std::io::ErrorKind::NotFound {
        AppError::biz(ErrorCode::ProblemTestcaseMissing, "测试点文件不存在")
    } else {
        AppError::internal(error)
    }
}

pub(super) async fn read_preview(
    directory: &std::path::Path,
    filename: &str,
) -> AppResult<(String, u64, bool)> {
    let path = rhenium_infra::storage::resolve_existing_file_within(directory, filename)
        .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseMissing, "测试点文件不存在"))?;
    let file = tokio::fs::File::open(path)
        .await
        .map_err(testcase_file_error)?;
    let size = file.metadata().await.map_err(AppError::internal)?.len();
    let mut limited = file.take((service::TESTCASE_PREVIEW_MAX_BYTES + 4) as u64);
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .await
        .map_err(AppError::internal)?;
    let (text, truncated) = service::preview_bytes(&bytes);
    Ok((text, size, truncated || size > bytes.len() as u64))
}
use super::*;
use std::collections::HashSet;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
