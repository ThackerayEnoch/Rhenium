use rhenium_infra::config::{ApiConfig, JudgerConfig};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use uuid::Uuid;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn helper_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run_helper(
    env_file: &Path,
    template_file: &Path,
    external_token: Option<&str>,
) -> Result<Output, Box<dyn std::error::Error>> {
    let mut command = Command::new("bash");
    command
        .current_dir(
            env_file
                .parent()
                .ok_or("test file has no parent directory")?,
        )
        .env_remove("BASH_ENV")
        .arg("-c")
        .arg("source \"$1\"; rhenium_ensure_judger_internal_token \"$2\" \"$3\"")
        .arg("rhenium-env-token-test")
        .arg(helper_path().join("scripts/lib/env-token.sh"))
        .arg(env_file)
        .arg(template_file);
    if let Some(value) = external_token {
        command.env("JUDGER_INTERNAL_TOKEN", value);
    } else {
        command.env_remove("JUDGER_INTERNAL_TOKEN");
    }
    let output = command.output()?;
    assert!(output.status.success(), "env helper failed");
    assert!(output.stdout.is_empty(), "env helper wrote to stdout");
    Ok(output)
}

fn token_lines(path: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|line| line.trim_start().starts_with("JUDGER_INTERNAL_TOKEN="))
        .map(str::to_owned)
        .collect())
}

fn load_shared_token(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    // Parser and config errors can contain values from the fixture.
    let entries = dotenvy::from_path_iter(path).map_err(|_| "could not open dotenv fixture")?;
    let mut values = HashMap::new();
    for entry in entries {
        let (key, value) = entry.map_err(|_| "could not parse dotenv fixture")?;
        // Both services keep the first assignment when loading with dotenvy.
        values.entry(key).or_insert(value);
    }
    let api = ApiConfig::from_lookup(|key| values.get(key).cloned())
        .map_err(|_| "could not load API config")?;
    let judger = JudgerConfig::from_lookup(|key| values.get(key).cloned())
        .map_err(|_| "could not load Judger config")?;
    let token = api.judger_internal_token.ok_or("API token is missing")?;
    assert!(
        judger.internal_token.as_deref() == Some(token.as_str()),
        "API and Judger tokens differ"
    );
    Ok(token)
}

fn assert_generated(path: &Path) -> TestResult {
    let lines = token_lines(path)?;
    let [assignment] = lines.as_slice() else {
        return Err("expected exactly one generated token assignment".into());
    };
    let token = load_shared_token(path)?;
    assert!(
        assignment
            .trim_start()
            .strip_prefix("JUDGER_INTERNAL_TOKEN=")
            == Some(token.as_str())
            && token.len() == 64
            && token.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "generated token must be 64 hexadecimal characters"
    );
    Ok(())
}

#[test]
fn helper_repairs_isolated_env_cases_and_is_idempotent() -> TestResult {
    let root = std::env::temp_dir().join(format!("rhenium-env-token-{}", Uuid::new_v4()));
    fs::create_dir(&root)?;
    let template = root.join(".env.example");
    fs::write(
        &template,
        "A=1\nJUDGER_INTERNAL_TOKEN=change_me_judger_internal_token\n",
    )?;

    let missing = root.join("missing.env");
    run_helper(&missing, &template, None)?;
    assert_generated(&missing)?;

    let absent = root.join("absent.env");
    fs::write(&absent, "A=1\n")?;
    run_helper(&absent, &template, None)?;
    assert_generated(&absent)?;

    for (name, contents) in [
        ("empty.env", "JUDGER_INTERNAL_TOKEN=   \n"),
        (
            "placeholder.env",
            "JUDGER_INTERNAL_TOKEN=change_me_judger_internal_token\n",
        ),
    ] {
        let path = root.join(name);
        fs::write(&path, contents)?;
        run_helper(&path, &template, None)?;
        assert_generated(&path)?;
    }

    let custom = root.join("custom.env");
    fs::write(&custom, "JUDGER_INTERNAL_TOKEN=custom-value\n")?;
    run_helper(&custom, &template, None)?;
    assert!(
        token_lines(&custom)? == ["JUDGER_INTERNAL_TOKEN=custom-value"],
        "custom token assignment changed"
    );
    assert!(
        load_shared_token(&custom)? == "custom-value",
        "custom token changed after loading"
    );

    let shadowed = root.join("shadowed.env");
    fs::write(
        &shadowed,
        "JUDGER_INTERNAL_TOKEN=\nJUDGER_INTERNAL_TOKEN=custom-value\n",
    )?;
    run_helper(&shadowed, &template, None)?;
    assert!(
        token_lines(&shadowed)? == ["JUDGER_INTERNAL_TOKEN=custom-value"],
        "expected only the custom assignment after removing the shadowing assignment"
    );
    assert!(
        load_shared_token(&shadowed)? == "custom-value",
        "custom token changed after removing the shadowing assignment"
    );

    let before = fs::read(&absent)?;
    run_helper(&absent, &template, None)?;
    assert!(
        before == fs::read(&absent)?,
        "second run changed the repaired dotenv file"
    );

    let external_empty = root.join("external-empty.env");
    fs::write(&external_empty, "JUDGER_INTERNAL_TOKEN=custom-value\n")?;
    for external_token in ["", "  \t"] {
        let output = run_helper(&external_empty, &template, Some(external_token))?;
        let warning = String::from_utf8_lossy(&output.stderr);
        assert!(
            warning.contains("empty JUDGER_INTERNAL_TOKEN"),
            "expected a warning for an empty or whitespace-only external token"
        );
        assert!(
            !warning.contains("custom-value") && !warning.contains("change_me"),
            "warning contains a token value"
        );
    }

    fs::remove_dir_all(root)?;
    Ok(())
}
