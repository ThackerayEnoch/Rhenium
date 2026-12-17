use crate::sandbox::{
    files::{RemoteFileCache, RemoteFileGuard},
    protocol::File,
    SandboxError, SandboxErrorKind, SandboxResult,
};
use rhenium_core::{AppError, AppResult, ProblemId};
use rhenium_infra::storage::{resolve_existing_file_within, StoragePaths};
use std::{fs, path::Path, sync::Arc};

pub const INLINE_LIMIT: usize = 1024 * 1024;
pub const FILE_LIMIT: u64 = 64 * 1024 * 1024;

pub struct Testcase {
    pub input: File,
    pub input_guard: Option<Arc<RemoteFileGuard>>,
    pub answer_file: Option<File>,
    pub answer_guard: Option<Arc<RemoteFileGuard>>,
    pub input_bytes: Vec<u8>,
    pub answer: Vec<u8>,
}

pub async fn load(
    storage: &StoragePaths,
    problem_id: ProblemId,
    input_name: &str,
    answer_name: &str,
    cache: &Arc<RemoteFileCache>,
    need_remote_answer: bool,
) -> SandboxResult<Testcase> {
    let directory = storage.problem_testcase_dir(problem_id);
    let input_name = input_name.to_owned();
    let answer_name = answer_name.to_owned();
    let (input, answer) = tokio::task::spawn_blocking(move || {
        Ok::<_, rhenium_core::AppError>((
            safe_read(&directory, &input_name)?,
            safe_read(&directory, &answer_name)?,
        ))
    })
    .await
    .map_err(|error| SandboxError::new(SandboxErrorKind::InvalidInput, error.to_string()))?
    .map_err(|error| SandboxError::new(SandboxErrorKind::InvalidInput, error.to_string()))?;
    let (input_file, input_guard) = transfer("stdin", &input, cache).await?;
    let (answer_file, answer_guard) = if need_remote_answer {
        let (file, guard) = transfer("ans", &answer, cache).await?;
        (Some(file), guard)
    } else {
        (None, None)
    };
    Ok(Testcase {
        input: input_file,
        input_guard,
        answer_file,
        answer_guard,
        input_bytes: input,
        answer,
    })
}

async fn transfer(
    name: &str,
    bytes: &[u8],
    cache: &Arc<RemoteFileCache>,
) -> SandboxResult<(File, Option<Arc<RemoteFileGuard>>)> {
    if bytes.len() <= INLINE_LIMIT {
        if let Ok(content) = std::str::from_utf8(bytes) {
            return Ok((File::inline(name, content.to_owned()), None));
        }
    }
    let guard = cache.get_or_upload(bytes).await?;
    let id = guard.id().map(str::to_owned).ok_or_else(|| {
        SandboxError::new(
            SandboxErrorKind::InvalidResponse,
            "remote testcase cache returned no file id",
        )
    })?;
    Ok((File::remote(id), Some(guard)))
}

fn safe_read(directory: &Path, name: &str) -> AppResult<Vec<u8>> {
    let path = resolve_existing_file_within(directory, name)?;
    let metadata = fs::metadata(&path).map_err(AppError::internal)?;
    if metadata.len() > FILE_LIMIT {
        return Err(AppError::internal("testcase exceeds 64 MiB"));
    }
    fs::read(path).map_err(AppError::internal)
}
