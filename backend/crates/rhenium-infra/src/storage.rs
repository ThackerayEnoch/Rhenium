use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use rhenium_core::{AppError, AppResult, ErrorCode, ProblemId};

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
}

impl UploadCategory {
    pub fn as_dir_name(&self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Problem => "problem",
            Self::Contest => "contest",
            Self::Issue => "issue",
        }
    }

    pub fn parse(raw: &str) -> AppResult<Self> {
        match raw {
            "site" => Ok(Self::Site),
            "problem" => Ok(Self::Problem),
            "contest" => Ok(Self::Contest),
            "issue" => Ok(Self::Issue),
            _ => Err(invalid_path("invalid upload category")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths {
    root: PathBuf,
}

impl StoragePaths {
    pub fn new(root: PathBuf) -> AppResult<Self> {
        validate_root_path(&root)?;
        Ok(Self { root })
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

    pub fn ensure_base_dirs(&self) -> AppResult<()> {
        let directories = [
            self.upload_dir(UploadCategory::Site),
            self.upload_dir(UploadCategory::Problem),
            self.upload_dir(UploadCategory::Contest),
            self.upload_dir(UploadCategory::Issue),
            self.root.join("judge").join("testcase"),
            self.tmp_dir(),
        ];
        for directory in directories {
            fs::create_dir_all(directory).map_err(AppError::internal)?;
        }
        Ok(())
    }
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
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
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
mod tests {
    use super::{
        detect_image_format, resolve_archive_extract_path, resolve_existing_file_within,
        resolve_safe_write_path, validate_archive_entry_path, validate_image_upload,
        validate_safe_filename, ImageFormat, StoragePaths, UploadCategory, MAX_FILENAME_LEN,
        MAX_IMAGE_BYTES,
    };
    use rhenium_core::{AppError, ErrorCode, ProblemId};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("rhenium-storage-{}-{unique}", std::process::id()));
            fs::create_dir_all(&path).expect("test directory should be created");
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn code_of<T>(result: Result<T, AppError>) -> Option<ErrorCode> {
        match result {
            Err(AppError::Business { code, .. }) => Some(code),
            _ => None,
        }
    }

    #[test]
    fn storage_paths_build_and_create_the_standard_layout() {
        let temp = TestDir::new();
        let root = temp.path().join("data");
        let layout = StoragePaths::new(root.clone()).expect("absolute root should be accepted");
        assert_eq!(layout.root(), root.as_path());
        assert_eq!(
            layout.upload_dir(UploadCategory::Site),
            root.join("upload/site")
        );
        assert_eq!(
            layout.upload_dir(UploadCategory::Problem),
            root.join("upload/problem")
        );
        assert_eq!(
            layout.upload_dir(UploadCategory::Contest),
            root.join("upload/contest")
        );
        assert_eq!(
            layout.upload_dir(UploadCategory::Issue),
            root.join("upload/issue")
        );
        let problem_id = ProblemId::try_from(42).expect("positive test ID");
        assert_eq!(
            layout.problem_testcase_dir(problem_id),
            root.join("judge/testcase/problem_42")
        );
        assert_eq!(layout.tmp_dir(), root.join("tmp"));
        layout
            .ensure_base_dirs()
            .expect("base dirs should be created");
        layout
            .ensure_base_dirs()
            .expect("base dirs should be idempotent");
        assert!(layout.upload_dir(UploadCategory::Site).is_dir());
        assert!(root.join("judge/testcase").is_dir());
        assert!(layout.tmp_dir().is_dir());
        assert_eq!(
            UploadCategory::parse("issue").ok(),
            Some(UploadCategory::Issue)
        );
        assert_eq!(
            code_of(UploadCategory::parse("unknown")),
            Some(ErrorCode::FilePathInvalid)
        );
    }

    #[test]
    fn storage_root_rejects_relative_parent_and_nul_paths() {
        assert!(StoragePaths::new(PathBuf::from("relative/path")).is_err());
        let temp = TestDir::new();
        let parent = temp.path().join("../escape");
        assert!(StoragePaths::new(parent).is_err());
        let with_nul = format!("/tmp/bad{}path", char::from(0));
        assert!(StoragePaths::new(PathBuf::from(with_nul)).is_err());
    }

    #[test]
    fn filename_allowlist_accepts_expected_ascii_names() {
        assert_eq!(validate_safe_filename("abc.txt").ok(), Some("abc.txt"));
        assert_eq!(validate_safe_filename("a_b-c.Z9").ok(), Some("a_b-c.Z9"));
        let boundary = format!("{}{}.x", "a", "b".repeat(MAX_FILENAME_LEN - 3));
        assert_eq!(boundary.len(), MAX_FILENAME_LEN);
        assert!(validate_safe_filename(&boundary).is_ok());
    }

    #[test]
    fn filename_allowlist_rejects_traversal_and_malformed_names() {
        let too_long = "a".repeat(MAX_FILENAME_LEN + 1);
        let non_ascii = format!("{}.txt", char::from(233));
        let with_nul = format!("bad{}name.txt", char::from(0));
        for invalid in [
            "",
            "../evil.txt",
            "a/b.txt",
            "a\\\\b.txt",
            "a.b.c",
            ".hidden",
            "-start.txt",
            with_nul.as_str(),
            non_ascii.as_str(),
            too_long.as_str(),
        ] {
            assert_eq!(
                code_of(validate_safe_filename(invalid)),
                Some(ErrorCode::FilePathInvalid),
                "accepted invalid filename {invalid:?}"
            );
        }
    }

    #[test]
    fn existing_and_write_paths_reject_missing_directories_and_unsafe_types() {
        let temp = TestDir::new();
        let base = temp.path().join("base");
        fs::create_dir_all(&base).expect("base directory should exist");
        fs::write(base.join("ok.txt"), b"file").expect("test file should be written");
        fs::create_dir(base.join("folder.bin")).expect("test directory should be created");
        assert_eq!(
            resolve_existing_file_within(&base, "ok.txt").expect("regular file should resolve"),
            fs::canonicalize(base.join("ok.txt")).expect("file should canonicalize")
        );
        assert_eq!(
            code_of(resolve_existing_file_within(&base, "missing.txt")),
            Some(ErrorCode::FileNotFound)
        );
        assert_eq!(
            code_of(resolve_existing_file_within(&base, "folder.bin")),
            Some(ErrorCode::FilePathInvalid)
        );
        assert!(resolve_safe_write_path(&base, "new.txt").is_ok());
        assert!(resolve_safe_write_path(&base, "ok.txt").is_ok());
        assert_eq!(
            code_of(resolve_safe_write_path(&base, "folder.bin")),
            Some(ErrorCode::FilePathInvalid)
        );
    }

    #[cfg(unix)]
    #[test]
    fn file_and_archive_resolution_reject_symlinks() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let base = temp.path().join("base");
        let outside = temp.path().join("outside");
        fs::create_dir_all(&base).expect("base directory should exist");
        fs::create_dir_all(&outside).expect("outside directory should exist");
        fs::write(outside.join("secret.txt"), b"secret").expect("outside file should exist");
        symlink(outside.join("secret.txt"), base.join("alias.txt"))
            .expect("file symlink should exist");
        assert_eq!(
            code_of(resolve_existing_file_within(&base, "alias.txt")),
            Some(ErrorCode::FilePathInvalid)
        );
        assert_eq!(
            code_of(resolve_safe_write_path(&base, "alias.txt")),
            Some(ErrorCode::FilePathInvalid)
        );
        symlink(&outside, base.join("linked")).expect("directory symlink should exist");
        assert_eq!(
            code_of(resolve_archive_extract_path(&base, "linked/secret.txt")),
            Some(ErrorCode::FilePathInvalid)
        );
    }

    #[test]
    fn archive_entry_validation_rejects_zip_slip_paths() {
        assert_eq!(
            validate_archive_entry_path("tests/sample.in").ok(),
            Some(PathBuf::from("tests/sample.in"))
        );
        let with_nul = format!("bad{}entry", char::from(0));
        for invalid in [
            "",
            "../evil",
            "/etc/passwd",
            "a/../../b",
            "a\\\\b",
            "C:evil",
            with_nul.as_str(),
            "a//b",
            "./a",
            "a/../b",
            "bad\\nname",
        ] {
            assert_eq!(
                code_of(validate_archive_entry_path(invalid)),
                Some(ErrorCode::FilePathInvalid),
                "accepted invalid archive path {invalid:?}"
            );
        }
        let temp = TestDir::new();
        let target = temp.path().join("extract");
        fs::create_dir_all(&target).expect("extract directory should exist");
        assert_eq!(
            resolve_archive_extract_path(&target, "a/b.txt").ok(),
            Some(
                fs::canonicalize(&target)
                    .expect("target should canonicalize")
                    .join("a/b.txt")
            )
        );
    }

    #[test]
    fn image_upload_validation_matches_extensions_signatures_and_mime() {
        let jpeg = [0xff, 0xd8, 0xff, 0x00];
        let png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
        let gif87 = *b"GIF87a";
        let gif89 = *b"GIF89a";
        let webp = *b"RIFF\x04\x00\x00\x00WEBP";
        let cases = [
            (
                "photo.jpg",
                "IMAGE/JPEG; charset=binary",
                &jpeg[..],
                ImageFormat::Jpeg,
            ),
            ("photo.png", "image/png", &png[..], ImageFormat::Png),
            ("photo.gif", "image/gif", &gif87[..], ImageFormat::Gif),
            ("photo.gif", "image/gif", &gif89[..], ImageFormat::Gif),
            (
                "photo.webp",
                "image/webp; charset=binary",
                &webp[..],
                ImageFormat::Webp,
            ),
            ("photo.jpeg", "image/jpeg", &jpeg[..], ImageFormat::Jpeg),
        ];
        for (filename, mime, bytes, expected) in cases {
            assert_eq!(
                validate_image_upload(filename, Some(mime), bytes).ok(),
                Some(expected)
            );
        }
        assert_eq!(detect_image_format(&webp), Some(ImageFormat::Webp));
    }

    #[test]
    fn image_upload_validation_rejects_size_extension_and_mime_mismatches() {
        let jpeg = [0xff, 0xd8, 0xff, 0x00];
        assert_eq!(
            code_of(validate_image_upload("photo.png", None, &jpeg)),
            Some(ErrorCode::ValidationFailed)
        );
        assert_eq!(
            code_of(validate_image_upload("photo.jpg", Some("image/png"), &jpeg)),
            Some(ErrorCode::ValidationFailed)
        );
        assert_eq!(
            code_of(validate_image_upload("photo.jpg", None, &[])),
            Some(ErrorCode::ValidationFailed)
        );
        let oversized = vec![0_u8; MAX_IMAGE_BYTES + 1];
        assert_eq!(
            code_of(validate_image_upload("photo.jpg", None, &oversized)),
            Some(ErrorCode::ValidationFailed)
        );
    }
}
