use rhenium_infra::config::{ApiConfig, JudgerConfig, SessionConfig, SessionCookieSecure};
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
    assert_eq!(api.storage.max_testcase_archive_bytes, 100 * 1024 * 1024);
    assert_eq!(
        api.storage.max_testcase_uncompressed_bytes,
        256 * 1024 * 1024
    );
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
fn testcase_storage_limits_support_toml_environment_and_validation() {
    let toml = API
        .replace(
            "max_testcase_archive_bytes = 104857600",
            "max_testcase_archive_bytes = 4096",
        )
        .replace(
            "max_testcase_uncompressed_bytes = 268435456",
            "max_testcase_uncompressed_bytes = 8192",
        );
    let from_toml = ApiConfig::from_toml_and_lookup(Some(&toml), |_| None)
        .expect("testcase storage TOML loads");
    assert_eq!(from_toml.storage.max_testcase_archive_bytes, 4096);
    assert_eq!(from_toml.storage.max_testcase_uncompressed_bytes, 8192);

    let from_env = ApiConfig::from_toml_and_lookup(Some(&toml), |key| match key {
        "STORAGE_MAX_TESTCASE_ARCHIVE_BYTES" => Some("2048".to_owned()),
        "STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES" => Some("16384".to_owned()),
        _ => None,
    })
    .expect("environment overrides testcase storage TOML");
    assert_eq!(from_env.storage.max_testcase_archive_bytes, 2048);
    assert_eq!(from_env.storage.max_testcase_uncompressed_bytes, 16384);

    for invalid in [
        "[storage]\nmax_testcase_archive_bytes = 0",
        "[storage]\nmax_testcase_uncompressed_bytes = 0",
        "[storage]\nmax_testcase_archive_bytes = 8192\nmax_testcase_uncompressed_bytes = 4096",
    ] {
        assert!(ApiConfig::from_toml_and_lookup(Some(invalid), |_| None).is_err());
    }
    assert!(ApiConfig::from_toml_and_lookup(Some(API), |key| {
        (key == "STORAGE_MAX_TESTCASE_ARCHIVE_BYTES").then(|| "0".to_owned())
    })
    .is_err());
    assert!(ApiConfig::from_toml_and_lookup(Some(API), |key| {
        (key == "STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES").then(|| "104857599".to_owned())
    })
    .is_err());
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
    use SessionCookieSecure::{Always, Auto, Never};
    for (raw, expected) in [("true", Always), ("false", Never), ("\"aUtO\"", Auto)] {
        let input = format!("[auth.session]\ncookie_secure = {raw}");
        let config = ApiConfig::from_toml_and_lookup(Some(&input), |_| None).unwrap();
        assert_eq!(config.auth.session.cookie_secure, expected);

        for (raw, override_mode) in [("TRUE ", Always), (" fAlSe", Never), (" AuTo ", Auto)] {
            let override_config = ApiConfig::from_toml_and_lookup(Some(&input), |key| {
                (key == "AUTH_SESSION_COOKIE_SECURE").then(|| raw.to_owned())
            })
            .unwrap();
            assert_eq!(override_config.auth.session.cookie_secure, override_mode);
        }
    }
}

#[test]
fn cookie_secure_rejects_unsupported_toml_types_and_strings() {
    for raw in [
        "'true'",
        "'false'",
        "'yes'",
        "'1'",
        "''",
        "' auto '",
        "1",
        "1.0",
        "[]",
        "{}",
        "1979-05-27",
    ] {
        let input = format!("[auth.session]\ncookie_secure = {raw}");
        assert!(
            ApiConfig::from_toml_and_lookup(Some(&input), |_| None).is_err(),
            "{raw}"
        );
    }
    let input = "[auth.session]\ncookie_secure = true";
    assert!(ApiConfig::from_toml_and_lookup(Some(input), |key| {
        (key == "AUTH_SESSION_COOKIE_SECURE").then(String::new)
    })
    .is_err());
}

#[test]
fn cookie_secure_serializes_to_canonical_toml_values() {
    use SessionCookieSecure::{Always, Auto, Never};
    for (cookie_secure, value) in [
        (Always, toml::Value::Boolean(true)),
        (Never, toml::Value::Boolean(false)),
        (Auto, toml::Value::String("auto".to_owned())),
    ] {
        let config = SessionConfig {
            cookie_secure,
            ..SessionConfig::default()
        };
        let serialized = toml::Value::try_from(config).unwrap();
        assert_eq!(serialized.get("cookie_secure"), Some(&value));
        assert_eq!(serialized.try_into::<SessionConfig>().unwrap(), config);
    }
}
