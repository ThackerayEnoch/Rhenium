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
        let path =
            std::env::temp_dir().join(format!("rhenium-storage-{}-{unique}", std::process::id()));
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
    let avatar = UploadCategory::parse("avatar").expect("avatar category should parse");
    assert_eq!(avatar, UploadCategory::Avatar);
    assert_eq!(layout.upload_dir(avatar), root.join("upload/avatar"));
    assert!(layout.upload_dir(avatar).is_dir());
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
fn usage_counts_real_layout_and_skips_symlinks() {
    let temp = TestDir::new();
    let layout = StoragePaths::new(temp.path().join("data")).unwrap();
    layout.ensure_base_dirs().unwrap();
    fs::write(layout.root().join("judge/testcase/input.txt"), b"1234").unwrap();
    fs::write(layout.root().join("upload/avatar/image.png"), b"123456").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            layout.root().join("upload"),
            layout.root().join("judge/testcase/link"),
        )
        .unwrap();
    }
    let stats = layout.measure_usage();
    assert_eq!((stats.testcases_bytes, stats.testcases_files), (4, 1));
    assert_eq!((stats.uploads_bytes, stats.uploads_files), (6, 1));
    assert!(!stats.truncated);
}

#[test]
fn usage_bounds_depth_and_entry_budget() {
    let temp = TestDir::new();
    let layout = StoragePaths::new(temp.path().join("data")).unwrap();
    layout.ensure_base_dirs().unwrap();
    let mut deep = layout.root().join("judge/testcase");
    for _ in 0..18 {
        deep.push("nested");
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("file"), b"ignored").unwrap();
    assert!(layout.measure_usage().truncated);
    let mut visited = 100_000;
    let (mut bytes, mut files, mut truncated) = (0, 0, false);
    super::measure_tree(
        layout.root(),
        0,
        &mut visited,
        &mut bytes,
        &mut files,
        &mut truncated,
    );
    assert!(truncated);
    assert_eq!((bytes, files), (0, 0));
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
    symlink(outside.join("secret.txt"), base.join("alias.txt")).expect("file symlink should exist");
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

#[test]
fn storage_paths_apply_configured_image_limit() {
    let temp = TestDir::new();
    let error = StoragePaths::with_max_image_bytes(temp.path().join("invalid"), 0)
        .expect_err("zero image limit should be rejected");
    assert_eq!(
        error.to_string(),
        "internal error: max_image_bytes must be positive"
    );
    let layout = StoragePaths::with_max_image_bytes(temp.path().join("data"), 4)
        .expect("configured image limit should be accepted");
    assert_eq!(layout.max_image_bytes(), 4);
    let jpeg = [0xff, 0xd8, 0xff, 0x00];
    assert!(layout
        .validate_image_upload("photo.jpg", None, &jpeg)
        .is_ok());
    assert_eq!(
        code_of(layout.validate_image_upload("photo.jpg", None, &[0xff, 0xd8, 0xff, 0, 1])),
        Some(ErrorCode::ValidationFailed)
    );
}
