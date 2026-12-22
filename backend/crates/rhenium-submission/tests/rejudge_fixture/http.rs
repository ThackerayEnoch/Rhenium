use super::TestResult;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::process::Command;

pub(super) struct Scratch(pub(super) PathBuf);

impl Scratch {
    pub(super) fn new() -> TestResult<Self> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = std::env::temp_dir().join(format!("rhenium-block1a-{nonce}"));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn curl(dir: &Path, base: &str, path: &str, body: Option<Value>) -> TestResult<Command> {
    let mut command = Command::new("curl");
    command
        .args([
            "--noproxy",
            "*",
            "-sS",
            "--max-time",
            "28",
            "-w",
            "\n%{http_code}",
        ])
        .arg("--cookie")
        .arg(dir.join("cookies"))
        .arg("--cookie-jar")
        .arg(dir.join("cookies"))
        .arg(format!("{base}{path}"))
        .kill_on_drop(true);
    if let Some(body) = body {
        command
            .args(["-H", "Content-Type: application/json", "-d"])
            .arg(body.to_string());
    }
    Ok(command)
}

pub fn decode(output: std::process::Output) -> TestResult<(u16, Value)> {
    if !output.status.success() {
        return Err(format!("fixture HTTP request failed with {}", output.status).into());
    }
    let (body, status) = std::str::from_utf8(&output.stdout)?
        .rsplit_once('\n')
        .ok_or("missing HTTP status")?;
    Ok((status.parse()?, serde_json::from_str(body)?))
}
