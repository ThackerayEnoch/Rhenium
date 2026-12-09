use rhenium_infra::config::{ApiConfig, JudgerConfig};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const API: &str = include_str!("../../../../config/api.example.toml");
const JUDGER: &str = include_str!("../../../../config/judger.example.toml");

#[test]
fn checked_in_templates_parse_to_defaults() {
    let api = ApiConfig::from_toml_and_lookup(Some(API), |_| None).expect("API template parses");
    let judger =
        JudgerConfig::from_toml_and_lookup(Some(JUDGER), |_| None).expect("judger template parses");
    assert_eq!(api.auth.session.token_ttl_secs, 3600);
    assert_eq!(api.storage.max_image_bytes, 10 * 1024 * 1024);
    assert_eq!(judger.go_judge.http_timeout_secs, 180);
}

#[test]
fn environment_overrides_toml_and_empty_cors_clears_it() {
    let values = HashMap::from([
        ("AUTH_SESSION_TOKEN_TTL_SECS".to_owned(), "7200".to_owned()),
        ("CORS_ALLOWED_ORIGINS".to_owned(), String::new()),
    ]);
    let toml = API.replace(
        "cors_allowed_origins = []",
        "cors_allowed_origins = [\"https://oj.example.com\"]",
    );
    let api = ApiConfig::from_toml_and_lookup(Some(&toml), |key| values.get(key).cloned())
        .expect("config loads");
    assert_eq!(api.auth.session.token_ttl_secs, 7200);
    assert!(api.http.cors_allowed_origins.is_empty());
}

#[test]
fn path_loader_rejects_missing_and_blank_paths() {
    let missing =
        std::env::temp_dir().join(format!("rhenium-config-missing-{}", std::process::id()));
    assert!(ApiConfig::from_path_and_lookup(Some(&missing), |_| None).is_err());
    assert!(JudgerConfig::from_path_and_lookup(Some(&missing), |_| None).is_err());
    assert!(ApiConfig::from_path_and_lookup(Some(Path::new("")), |_| None).is_err());
    assert!(JudgerConfig::from_path_and_lookup(Some(Path::new("   ")), |_| None).is_err());
}

#[test]
fn path_loader_reads_each_service_schema() {
    let root = std::env::temp_dir().join(format!("rhenium-config-loading-{}", std::process::id()));
    fs::create_dir_all(&root).expect("temporary config directory should be created");
    let api_path = root.join("api.toml");
    let judger_path = root.join("judger.toml");
    fs::write(&api_path, API).expect("API config should be written");
    fs::write(&judger_path, JUDGER).expect("Judger config should be written");
    assert!(ApiConfig::from_path_and_lookup(Some(&api_path), |_| None).is_ok());
    assert!(JudgerConfig::from_path_and_lookup(Some(&judger_path), |_| None).is_ok());
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn path_loader_rejects_non_utf8_paths() {
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_vec(vec![
        b'/', b't', b'm', b'p', b'/', 0xff,
    ]));
    assert!(ApiConfig::from_path_and_lookup(Some(&path), |_| None).is_err());
    assert!(JudgerConfig::from_path_and_lookup(Some(&path), |_| None).is_err());
}

#[test]
fn rejects_syntax_unknown_and_credential_fields() {
    for input in [
        "[server\nbind_addr='bad'",
        "[server]\nunknown = 1",
        "[database]\ndatabase_url = 'postgres://secret'",
        "[auth.session]\ntoken = 'secret'",
    ] {
        assert!(ApiConfig::from_toml_and_lookup(Some(input), |_| None).is_err());
    }
    for input in [
        "[database]\nmax_connections = 1",
        "[redis]\nurl='redis://secret'",
        "[go_judge]\ntoken='secret'",
    ] {
        assert!(JudgerConfig::from_toml_and_lookup(Some(input), |_| None).is_err());
    }
}

#[test]
fn rejects_security_bound_violations() {
    assert!(
        ApiConfig::from_toml_and_lookup(Some("[auth.password]\nmin_len = 7"), |_| None).is_err()
    );
    assert!(ApiConfig::from_toml_and_lookup(
        Some("[auth.session]\ntoken_ttl_secs = 1200\nrenew_threshold_secs = 1200"),
        |_| None
    )
    .is_err());
}

#[test]
fn cookie_secure_toml_and_environment_precedence() {
    assert!(
        !ApiConfig::from_toml_and_lookup(Some(API), |_| None)
            .unwrap()
            .auth
            .session
            .cookie_secure
    );
    let toml = "[auth.session]\ncookie_secure = true";
    assert!(
        ApiConfig::from_toml_and_lookup(Some(toml), |_| None)
            .unwrap()
            .auth
            .session
            .cookie_secure
    );
    let overridden = ApiConfig::from_toml_and_lookup(Some(toml), |key| {
        (key == "AUTH_SESSION_COOKIE_SECURE").then(|| " FALSE ".to_owned())
    })
    .unwrap();
    assert!(!overridden.auth.session.cookie_secure);
    assert!(ApiConfig::from_toml_and_lookup(Some(toml), |key| (key
        == "AUTH_SESSION_COOKIE_SECURE")
        .then(|| "yes".to_owned()))
    .is_err());
    assert!(ApiConfig::from_toml_and_lookup(
        Some("[auth.session]\ncookie_secure = 'true'"),
        |_| None
    )
    .is_err());
}
