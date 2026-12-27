use super::unavailable;
use crate::auth::invalid_credentials;
use axum::http::{header::COOKIE, HeaderMap};
use rhenium_core::{AppError, AppResult};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const MAX_BYTES: u64 = 65_536;
const MAX_DEPTH: usize = 16;

pub(super) async fn read_identity(
    directory: Option<PathBuf>,
    max_age: Duration,
    headers: &HeaderMap,
) -> AppResult<String> {
    let session_id = session_id(headers).map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        let directory = directory.ok_or_else(|| {
            tracing::warn!(
                reason = "session_directory_unconfigured",
                "Legacy HUSTOJ session directory is unconfigured"
            );
            unavailable()
        })?;
        let content = read_session(directory, session_id.as_deref(), max_age)?;
        parse_identity(&content).ok_or_else(|| invalid_session("session_file_parse_failed"))
    })
    .await
    .map_err(AppError::internal)?
}

pub(super) fn session_id(headers: &HeaderMap) -> Option<&str> {
    let mut candidates = headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name.trim() == "PHPSESSID").then_some(value)
        });
    let problem = match candidates.next() {
        None => "missing",
        Some(_) if candidates.next().is_some() => "multiple",
        Some(sid) if !(20..=50).contains(&sid.len()) => "invalid_length",
        Some(sid)
            if !sid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b',' | b'-')) =>
        {
            "invalid_characters"
        }
        Some(sid) => return Some(sid),
    };
    tracing::warn!(
        reason = "missing_or_invalid_phpsessid",
        problem,
        "Legacy HUSTOJ session cookie was rejected"
    );
    None
}

fn invalid_session(reason: &'static str) -> AppError {
    tracing::warn!(reason, "Legacy HUSTOJ session file was rejected");
    invalid_credentials()
}

// Linux ABI flags for the two API container architectures. Open the directory first
// and keep its descriptor alive so a rename cannot redirect the child lookup.
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(super) fn read_session(
    directory: PathBuf,
    session_id: Option<&str>,
    max_age: Duration,
) -> AppResult<Vec<u8>> {
    use std::fs::OpenOptions;
    use std::io::{ErrorKind, Read};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    #[cfg(target_arch = "x86_64")]
    const O_DIRECTORY: i32 = 0o200000;
    #[cfg(target_arch = "x86_64")]
    const O_NOFOLLOW: i32 = 0o400000;
    #[cfg(target_arch = "aarch64")]
    const O_DIRECTORY: i32 = 0o40000;
    #[cfg(target_arch = "aarch64")]
    const O_NOFOLLOW: i32 = 0o100000;
    const O_NONBLOCK: i32 = 0o4000;

    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(O_DIRECTORY | O_NOFOLLOW)
        .open(directory)
        .map_err(|_| {
            tracing::warn!(
                reason = "session_directory_unreadable",
                "Legacy HUSTOJ session directory is not accessible"
            );
            unavailable()
        })?;
    let sid = session_id.ok_or_else(invalid_credentials)?;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(format!(
            "/proc/self/fd/{}/sess_{sid}",
            directory.as_raw_fd()
        ))
        .map_err(|error| match error.kind() {
            ErrorKind::PermissionDenied => {
                tracing::warn!(
                    reason = "session_file_permission_denied",
                    "Legacy HUSTOJ session file is not readable by rhenium-api"
                );
                unavailable()
            }
            ErrorKind::NotFound => invalid_session("session_file_not_found"),
            _ => invalid_session("session_file_unreadable"),
        })?;
    let invalid_meta = |_| invalid_session("session_file_invalid_meta_or_expired");
    let metadata = file.metadata().map_err(invalid_meta)?;
    let modified = metadata.modified().map_err(invalid_meta)?;
    if !metadata.is_file()
        || !(1..=MAX_BYTES).contains(&metadata.len())
        || !fresh(modified, SystemTime::now(), max_age)
    {
        return Err(invalid_session("session_file_invalid_meta_or_expired"));
    }

    let mut content = Vec::new();
    (&file)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut content)
        .map_err(|_| invalid_session("session_file_unreadable"))?;
    let after = file.metadata().map_err(invalid_meta)?;
    if content.len() as u64 != metadata.len()
        || after.len() != metadata.len()
        || after.modified().ok() != Some(modified)
    {
        return Err(invalid_session("session_file_changed_during_read"));
    }
    Ok(content)
}

#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn read_session(_: PathBuf, _: Option<&str>, _: Duration) -> AppResult<Vec<u8>> {
    Err(unavailable())
}

pub(super) fn fresh(modified: SystemTime, now: SystemTime, max_age: Duration) -> bool {
    match now.duration_since(modified) {
        Ok(age) => age <= max_age,
        Err(future) => future.duration() <= Duration::from_secs(60),
    }
}

pub(super) fn normalize_identity(raw: &str) -> Option<String> {
    let identity = raw.trim();
    (!identity.is_empty()
        && identity.chars().count() <= 64
        && !identity.chars().any(char::is_control))
    .then(|| identity.to_ascii_lowercase())
}

pub(super) fn parse_identity(content: &[u8]) -> Option<String> {
    if content.len() as u64 > MAX_BYTES || content.starts_with(b"a:") {
        return None;
    }
    let mut parser = Parser(content);
    let mut identity = None;
    while !parser.0.is_empty() {
        let key = std::str::from_utf8(parser.until(b'|')?).ok()?;
        if key.is_empty() || key.starts_with('!') || key.chars().any(char::is_control) {
            return None;
        }
        let value = parser.value(0)?;
        if key == "UJNOJ_user_id" {
            if identity.is_some() {
                return None;
            }
            let Value::String(bytes) = value else {
                return None;
            };
            identity = Some(normalize_identity(std::str::from_utf8(bytes).ok()?)?);
        }
    }
    identity
}

enum Value<'a> {
    String(&'a [u8]),
    Integer,
    Other,
}

struct Parser<'a>(&'a [u8]);

impl<'a> Parser<'a> {
    fn until(&mut self, delimiter: u8) -> Option<&'a [u8]> {
        let end = self.0.iter().position(|byte| *byte == delimiter)?;
        let (out, rest) = self.0.split_at(end);
        self.0 = rest.get(1..)?;
        Some(out)
    }

    fn eat(&mut self, bytes: &[u8]) -> Option<()> {
        self.0 = self.0.strip_prefix(bytes)?;
        Some(())
    }

    fn count(&mut self) -> Option<usize> {
        let bytes = self.until(b':')?;
        if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(bytes).ok()?.parse().ok()
    }

    fn value(&mut self, depth: usize) -> Option<Value<'a>> {
        if depth > MAX_DEPTH {
            return None;
        }
        let (kind, rest) = self.0.split_first()?;
        self.0 = rest;
        if *kind == b'N' {
            self.eat(b";")?;
            return Some(Value::Other);
        }
        self.eat(b":")?;
        match kind {
            b'b' => match self.until(b';')? {
                b"0" | b"1" => Some(Value::Other),
                _ => None,
            },
            b'i' => {
                std::str::from_utf8(self.until(b';')?)
                    .ok()?
                    .parse::<i64>()
                    .ok()?;
                Some(Value::Integer)
            }
            b'd' => {
                let float = std::str::from_utf8(self.until(b';')?).ok()?;
                if !matches!(float, "NAN" | "INF" | "-INF") {
                    let value = float.parse::<f64>().ok()?;
                    if !value.is_finite() {
                        return None;
                    }
                }
                Some(Value::Other)
            }
            b's' => {
                let bytes = self.count()?;
                self.eat(b"\"")?;
                let (value, rest) = self.0.split_at_checked(bytes)?;
                self.0 = rest;
                self.eat(b"\";")?;
                Some(Value::String(value))
            }
            b'a' => {
                let pairs = self.count()?;
                self.eat(b"{")?;
                if depth == MAX_DEPTH || pairs > self.0.len() / 6 {
                    return None;
                }
                for _ in 0..pairs {
                    if matches!(self.value(depth + 1)?, Value::Other) {
                        return None;
                    }
                    self.value(depth + 1)?;
                }
                self.eat(b"}")?;
                Some(Value::Other)
            }
            _ => None,
        }
    }
}
