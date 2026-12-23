use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::storage::{validate_archive_entry_path, validate_safe_filename};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
    path::Path,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const TESTCASE_PREVIEW_MAX_BYTES: usize = 64 * 1024;
pub const TESTCASE_INLINE_MAX_BYTES: usize = 1024 * 1024;
pub const TESTCASE_ZIP_MAX_ENTRIES: usize = 1000;

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut a_chunks = a
        .as_bytes()
        .chunk_by(|left, right| left.is_ascii_digit() == right.is_ascii_digit());
    let mut b_chunks = b
        .as_bytes()
        .chunk_by(|left, right| left.is_ascii_digit() == right.is_ascii_digit());
    loop {
        match (a_chunks.next(), b_chunks.next()) {
            (Some(left), Some(right)) => {
                let order = if left[0].is_ascii_digit() && right[0].is_ascii_digit() {
                    digit_chunk_key(left).cmp(&digit_chunk_key(right))
                } else {
                    left.cmp(right)
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return a.cmp(b),
        }
    }
}

fn digit_chunk_key(chunk: &[u8]) -> (usize, &[u8], usize) {
    let leading_zeros = chunk.iter().take_while(|&&byte| byte == b'0').count();
    let digits = &chunk[leading_zeros..];
    (digits.len(), digits, chunk.len())
}

fn testcase_error() -> AppError {
    AppError::biz(ErrorCode::ProblemTestcaseInvalid, "测试数据包无效")
}

pub fn validate_testcase_filename(name: &str, suffix: &str) -> AppResult<()> {
    if name.len() > 64 || !name.ends_with(suffix) || name.len() <= suffix.len() {
        return Err(testcase_error());
    }
    validate_safe_filename(name).map_err(|_| testcase_error())?;
    Ok(())
}

pub fn preview_bytes(bytes: &[u8]) -> (String, bool) {
    let truncated = bytes.len() > TESTCASE_PREVIEW_MAX_BYTES;
    let preview = String::from_utf8_lossy(bytes);
    let end = next_preview_boundary(&preview, TESTCASE_PREVIEW_MAX_BYTES);
    (preview[..end].to_owned(), truncated || end < preview.len())
}

pub fn extract_zip<R: Read + std::io::Seek>(
    reader: R,
    max_bytes: usize,
) -> AppResult<BTreeMap<String, Vec<u8>>> {
    let mut archive = ZipArchive::new(reader).map_err(|_| testcase_error())?;
    if archive.len() > TESTCASE_ZIP_MAX_ENTRIES {
        return Err(testcase_error());
    }
    archive
        .validate_header_consistency()
        .map_err(|_| testcase_error())?;
    let mut staged = BTreeMap::new();
    let mut total = 0usize;
    let mut layout: Option<Option<String>> = None;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|_| testcase_error())?;
        let raw_name = entry.name().map_err(|_| testcase_error())?.into_owned();
        if entry.encrypted()
            || entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(testcase_error());
        }
        let _ = validate_archive_entry_path(if entry.is_dir() {
            raw_name.strip_suffix('/').unwrap_or(&raw_name)
        } else {
            &raw_name
        })
        .map_err(|_| testcase_error())?;
        if entry.is_dir() {
            continue;
        }
        if raw_name.starts_with("__MACOSX/")
            || raw_name.ends_with("/.DS_Store")
            || raw_name == ".DS_Store"
        {
            continue;
        }
        let (folder, basename) = match raw_name.split_once('/') {
            None => (None, raw_name.as_str()),
            Some((folder, file)) if !file.contains('/') => (Some(folder), file),
            _ => return Err(testcase_error()),
        };
        if layout
            .as_ref()
            .is_some_and(|previous| previous.as_deref() != folder)
        {
            return Err(testcase_error());
        }
        if layout.is_none() {
            layout = Some(folder.map(str::to_owned));
        }
        if basename.ends_with(".in") {
            validate_testcase_filename(basename, ".in")?;
        } else if basename.ends_with(".out") {
            validate_testcase_filename(basename, ".out")?;
        } else {
            return Err(testcase_error());
        }
        if staged.contains_key(basename) {
            return Err(testcase_error());
        }
        let mut contents = Vec::new();
        let remaining = max_bytes.saturating_sub(total);
        let mut bounded = (&mut entry).take(remaining.saturating_add(1) as u64);
        bounded
            .read_to_end(&mut contents)
            .map_err(|_| testcase_error())?;
        total = total
            .checked_add(contents.len())
            .ok_or_else(testcase_error)?;
        if total > max_bytes {
            return Err(testcase_error());
        }
        staged.insert(basename.to_owned(), contents);
    }
    let mut pairs = BTreeSet::new();
    for filename in staged.keys() {
        let stem = filename
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .ok_or_else(testcase_error)?;
        pairs.insert(stem.to_owned());
    }
    if pairs.is_empty()
        || pairs.iter().any(|stem| {
            !staged.contains_key(&format!("{stem}.in"))
                || !staged.contains_key(&format!("{stem}.out"))
        })
    {
        return Err(testcase_error());
    }
    Ok(staged)
}

pub fn next_preview_boundary(text: &str, max_bytes: usize) -> usize {
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

pub fn export_zip(
    directory: &Path,
    filenames: impl IntoIterator<Item = String>,
) -> AppResult<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut written = BTreeSet::new();
    for filename in filenames {
        if !written.insert(filename.clone()) {
            continue;
        }
        let path = rhenium_infra::storage::resolve_existing_file_within(directory, &filename)
            .map_err(|_| AppError::biz(ErrorCode::ProblemTestcaseMissing, "测试点文件不存在"))?;
        let mut file = std::fs::File::open(path).map_err(super::testcase_file_error)?;
        writer
            .start_file(filename, options)
            .map_err(AppError::internal)?;
        std::io::copy(&mut file, &mut writer).map_err(AppError::internal)?;
    }
    Ok(writer.finish().map_err(AppError::internal)?.into_inner())
}
