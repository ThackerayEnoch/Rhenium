use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use rhenium_core::{AppError, AppResult, ErrorCode, ProblemId};

use crate::config::StorageConfig;

pub const MAX_FILENAME_LEN: usize = 128;
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

fn invalid_path(message: &'static str) -> AppError {
    AppError::biz(ErrorCode::FilePathInvalid, message)
}

fn invalid_upload(message: &'static str) -> AppError {
    AppError::biz(ErrorCode::ValidationFailed, message)
}

fn validate_root_path(root: &Path) -> AppResult<()> {
    let raw = root.as_os_str().to_string_lossy();
    if raw.trim().is_empty()
        || raw.contains(char::from(0))
        || !root.is_absolute()
        || root
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(invalid_path("invalid storage root path"));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadCategory {
    Site,
    Problem,
    Contest,
    Issue,
    Avatar,
}

impl UploadCategory {
    pub fn as_dir_name(&self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Problem => "problem",
            Self::Contest => "contest",
            Self::Issue => "issue",
            Self::Avatar => "avatar",
        }
    }

    pub fn parse(raw: &str) -> AppResult<Self> {
        match raw {
            "site" => Ok(Self::Site),
            "problem" => Ok(Self::Problem),
            "contest" => Ok(Self::Contest),
            "issue" => Ok(Self::Issue),
            "avatar" => Ok(Self::Avatar),
            _ => Err(invalid_path("invalid upload category")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths {
    root: PathBuf,
    max_image_bytes: usize,
    max_testcase_archive_bytes: usize,
    max_testcase_uncompressed_bytes: usize,
}

impl StoragePaths {
    pub fn new(root: PathBuf) -> AppResult<Self> {
        Self::with_max_image_bytes(root, MAX_IMAGE_BYTES)
    }

    pub fn with_max_image_bytes(root: PathBuf, max_image_bytes: usize) -> AppResult<Self> {
        validate_root_path(&root)?;
        Self::with_config(&StorageConfig {
            data_dir: root,
            max_image_bytes,
            ..StorageConfig::default()
        })
    }

    pub fn with_config(config: &StorageConfig) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            root: config.data_dir.clone(),
            max_image_bytes: config.max_image_bytes,
            max_testcase_archive_bytes: config.max_testcase_archive_bytes,
            max_testcase_uncompressed_bytes: config.max_testcase_uncompressed_bytes,
        })
    }

    pub fn max_image_bytes(&self) -> usize {
        self.max_image_bytes
    }

    pub fn max_testcase_archive_bytes(&self) -> usize {
        self.max_testcase_archive_bytes
    }

    pub fn max_testcase_uncompressed_bytes(&self) -> usize {
        self.max_testcase_uncompressed_bytes
    }

    pub fn validate_image_upload(
        &self,
        filename: &str,
        declared_mime: Option<&str>,
        bytes: &[u8],
    ) -> AppResult<ImageFormat> {
        validate_image_upload_with_limit(filename, declared_mime, bytes, self.max_image_bytes)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn upload_dir(&self, category: UploadCategory) -> PathBuf {
        self.root.join("upload").join(category.as_dir_name())
    }

    pub fn problem_testcase_dir(&self, problem_id: ProblemId) -> PathBuf {
        self.root
            .join("judge")
            .join("testcase")
            .join(format!("problem_{problem_id}"))
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    pub fn measure_usage(&self) -> StorageUsageStats {
        let mut stats = StorageUsageStats::default();
        if is_symlink(&self.root) {
            return stats;
        }
        let mut visited = 0usize;
        if !is_symlink(&self.root.join("judge")) {
            measure_tree(
                &self.root.join("judge").join("testcase"),
                0,
                &mut visited,
                &mut stats.testcases_bytes,
                &mut stats.testcases_files,
                &mut stats.truncated,
            );
        }
        measure_tree(
            &self.root.join("upload"),
            0,
            &mut visited,
            &mut stats.uploads_bytes,
            &mut stats.uploads_files,
            &mut stats.truncated,
        );
        stats
    }

    pub fn ensure_base_dirs(&self) -> AppResult<()> {
        let directories = [
            self.upload_dir(UploadCategory::Site),
            self.upload_dir(UploadCategory::Problem),
            self.upload_dir(UploadCategory::Contest),
            self.upload_dir(UploadCategory::Issue),
            self.upload_dir(UploadCategory::Avatar),
            self.root.join("judge").join("testcase"),
            self.tmp_dir(),
        ];
        for directory in directories {
            fs::create_dir_all(directory).map_err(AppError::internal)?;
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StorageUsageStats {
    pub testcases_bytes: u64,
    pub testcases_files: u64,
    pub uploads_bytes: u64,
    pub uploads_files: u64,
    pub truncated: bool,
}

fn measure_tree(
    path: &Path,
    depth: usize,
    visited: &mut usize,
    bytes: &mut u64,
    files: &mut u64,
    truncated: &mut bool,
) {
    if depth > 16 || *visited >= 100_000 {
        *truncated = true;
        return;
    }
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => return,
        Err(error) if error.kind() == ErrorKind::NotFound => return,
        Err(_) => {
            *truncated = true;
            return;
        }
        _ => {}
    }
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => {
            *truncated = true;
            return;
        }
    };
    for entry in entries {
        if *visited >= 100_000 {
            *truncated = true;
            return;
        }
        *visited += 1;
        let Ok(entry) = entry else {
            *truncated = true;
            continue;
        };
        let metadata = match fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            Err(_) => {
                *truncated = true;
                continue;
            }
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            measure_tree(&entry.path(), depth + 1, visited, bytes, files, truncated);
        } else if metadata.is_file() {
            *bytes = bytes.saturating_add(metadata.len());
            *files = files.saturating_add(1);
        }
    }
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

pub fn validate_safe_filename(name: &str) -> AppResult<&str> {
    if name.is_empty() || name.len() > MAX_FILENAME_LEN || !name.is_ascii() {
        return Err(invalid_path("invalid filename"));
    }
    let Some((stem, extension)) = name.split_once('.') else {
        return Err(invalid_path("invalid filename"));
    };
    let mut stem_chars = stem.chars();
    let Some(first) = stem_chars.next() else {
        return Err(invalid_path("invalid filename"));
    };
    if !(first.is_ascii_alphanumeric() || first == '_')
        || !stem_chars.all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
        || extension.is_empty()
        || !extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err(invalid_path("invalid filename"));
    }
    Ok(name)
}

fn canonical_directory(path: &Path) -> AppResult<PathBuf> {
    let canonical = fs::canonicalize(path).map_err(AppError::internal)?;
    if !canonical.is_dir() {
        return Err(invalid_path("storage base is not a directory"));
    }
    Ok(canonical)
}

fn path_metadata(path: &Path) -> AppResult<fs::Metadata> {
    fs::symlink_metadata(path).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            AppError::biz(ErrorCode::FileNotFound, "file not found")
        } else {
            AppError::internal(error)
        }
    })
}

fn reject_symlink_or_non_file(metadata: &fs::Metadata) -> AppResult<()> {
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(invalid_path("path is not a regular file"));
    }
    Ok(())
}

pub fn resolve_existing_file_within(base_dir: &Path, filename: &str) -> AppResult<PathBuf> {
    validate_safe_filename(filename)?;
    let canonical_base = canonical_directory(base_dir)?;
    let target = canonical_base.join(filename);
    let metadata = path_metadata(&target)?;
    reject_symlink_or_non_file(&metadata)?;
    let canonical_file = fs::canonicalize(&target).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            AppError::biz(ErrorCode::FileNotFound, "file not found")
        } else {
            AppError::internal(error)
        }
    })?;
    if !canonical_file.starts_with(&canonical_base) {
        return Err(invalid_path("file path escapes storage base"));
    }
    Ok(canonical_file)
}

pub fn resolve_safe_write_path(base_dir: &Path, filename: &str) -> AppResult<PathBuf> {
    validate_safe_filename(filename)?;
    let canonical_base = canonical_directory(base_dir)?;
    let target = canonical_base.join(filename);
    match fs::symlink_metadata(&target) {
        Ok(metadata) => reject_symlink_or_non_file(&metadata)?,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(AppError::internal(error)),
    }
    if target.parent() != Some(canonical_base.as_path()) {
        return Err(invalid_path("write path escapes storage base"));
    }
    Ok(target)
}

pub fn validate_archive_entry_path(entry: &str) -> AppResult<PathBuf> {
    if entry.is_empty()
        || entry.starts_with('/')
        || entry.contains('\\')
        || entry.contains(char::from(0))
        || entry.chars().any(char::is_control)
    {
        return Err(invalid_path("invalid archive entry path"));
    }
    let mut segments = entry.split('/');
    let first = segments.next().unwrap_or_default();
    if first.is_empty() || first.contains(':') {
        return Err(invalid_path("invalid archive entry path"));
    }
    if entry
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(invalid_path("invalid archive entry path"));
    }
    let path = PathBuf::from(entry);
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(invalid_path("invalid archive entry path"));
    }
    Ok(path)
}

pub fn resolve_archive_extract_path(target_dir: &Path, entry: &str) -> AppResult<PathBuf> {
    let relative = validate_archive_entry_path(entry)?;
    let canonical_base = canonical_directory(target_dir)?;
    let components: Vec<_> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_owned()),
            _ => None,
        })
        .collect();
    let mut target = canonical_base.clone();
    for (index, component) in components.iter().enumerate() {
        target.push(component);
        match fs::symlink_metadata(&target) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink()
                    || (index + 1 < components.len() && !metadata.is_dir())
                {
                    return Err(invalid_path("archive path crosses an unsafe entry"));
                }
                let canonical_entry = fs::canonicalize(&target).map_err(AppError::internal)?;
                if !canonical_entry.starts_with(&canonical_base) {
                    return Err(invalid_path("archive path escapes target directory"));
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(AppError::internal(error)),
        }
    }
    Ok(target)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Jpeg,
    Png,
    Gif,
    Webp,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        if extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg") {
            Some(Self::Jpeg)
        } else if extension.eq_ignore_ascii_case("png") {
            Some(Self::Png)
        } else if extension.eq_ignore_ascii_case("gif") {
            Some(Self::Gif)
        } else if extension.eq_ignore_ascii_case("webp") {
            Some(Self::Webp)
        } else {
            None
        }
    }
}

pub fn detect_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageFormat::Gif)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else {
        None
    }
}

pub fn validate_image_upload(
    filename: &str,
    declared_mime: Option<&str>,
    bytes: &[u8],
) -> AppResult<ImageFormat> {
    validate_image_upload_with_limit(filename, declared_mime, bytes, MAX_IMAGE_BYTES)
}

pub fn validate_image_upload_with_limit(
    filename: &str,
    declared_mime: Option<&str>,
    bytes: &[u8],
    max_image_bytes: usize,
) -> AppResult<ImageFormat> {
    if max_image_bytes == 0 || bytes.is_empty() || bytes.len() > max_image_bytes {
        return Err(invalid_upload("image payload size is invalid"));
    }
    validate_safe_filename(filename).map_err(|_| invalid_upload("image filename is invalid"))?;
    let extension = filename
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or_default();
    let extension_format = ImageFormat::from_extension(extension)
        .ok_or_else(|| invalid_upload("unsupported image extension"))?;
    let detected =
        detect_image_format(bytes).ok_or_else(|| invalid_upload("image signature is invalid"))?;
    if extension_format != detected {
        return Err(invalid_upload("image extension does not match its content"));
    }
    if let Some(declared) = declared_mime {
        let media_type = declared
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if media_type != detected.mime_type() {
            return Err(invalid_upload("image MIME type does not match its content"));
        }
    }
    Ok(detected)
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod storage_tests;
