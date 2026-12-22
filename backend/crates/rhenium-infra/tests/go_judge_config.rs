use rhenium_infra::config::{GoJudgeConfig, JudgerConfig};

fn load(timeout: Option<&str>) -> rhenium_core::AppResult<JudgerConfig> {
    JudgerConfig::from_toml_and_lookup(None, |key| match key {
        "DATA_DIR" => Some(std::env::temp_dir().display().to_string()),
        "GO_JUDGE_FILE_TIMEOUT" => timeout.map(str::to_owned),
        _ => None,
    })
}

#[test]
fn file_timeout_accepts_seconds_and_supported_units() -> rhenium_core::AppResult<()> {
    assert_eq!(GoJudgeConfig::default().file_timeout_secs, 600);
    for (input, expected) in [
        (None, 600),
        (Some("61s"), 61),
        (Some("5m"), 300),
        (Some("10m"), 600),
        (Some("600s"), 600),
        (Some("600"), 600),
        (Some("1h"), 3600),
        (Some("9223372036s"), 9_223_372_036),
    ] {
        assert_eq!(
            load(input)?.go_judge.file_timeout_secs,
            expected,
            "{input:?}"
        );
    }
    Ok(())
}

#[test]
fn file_timeout_rejects_invalid_values_before_startup() {
    for input in [
        "0s",
        "30s",
        "60s",
        "60",
        "1m",
        "",
        "1d",
        "-61s",
        "1.5m",
        "9223372037s",
        "18446744073709551615h",
    ] {
        assert!(load(Some(input)).is_err(), "accepted {input:?}");
    }
}
