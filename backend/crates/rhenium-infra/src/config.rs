use crate::db::PgConfig;
use crate::mq::MqConfig;
use rhenium_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};

const SESSION_COOKIE_SECURE_ENV: &str = "AUTH_SESSION_COOKIE_SECURE";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HttpConfig {
    pub trust_proxy_headers: bool,
    pub cors_allowed_origins: Vec<String>,
    pub request_timeout_secs: u64,
    pub max_body_bytes: usize,
}
impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            trust_proxy_headers: true,
            cors_allowed_origins: Vec::new(),
            request_timeout_secs: 30,
            max_body_bytes: 2 * 1024 * 1024,
        }
    }
}
impl HttpConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if self.request_timeout_secs == 0 || self.max_body_bytes == 0 {
            return Err(rhenium_core::AppError::internal(
                "invalid HTTP configuration",
            ));
        }
        if self
            .cors_allowed_origins
            .iter()
            .any(|origin| !is_valid_origin(origin))
        {
            return Err(rhenium_core::AppError::internal(
                "invalid HTTP configuration",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    pub data_dir: PathBuf,
    pub max_image_bytes: usize,
    pub max_testcase_archive_bytes: usize,
    pub max_testcase_uncompressed_bytes: usize,
}
impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("/data/rhenium"),
            max_image_bytes: 10 * 1024 * 1024,
            max_testcase_archive_bytes: 100 * 1024 * 1024,
            max_testcase_uncompressed_bytes: 256 * 1024 * 1024,
        }
    }
}
impl StorageConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        validate_data_dir(&self.data_dir)?;
        if self.max_image_bytes == 0 {
            return Err(rhenium_core::AppError::internal(
                "max_image_bytes must be positive",
            ));
        }
        if self.max_testcase_archive_bytes == 0
            || self.max_testcase_uncompressed_bytes < self.max_testcase_archive_bytes
        {
            return Err(rhenium_core::AppError::internal(
                "testcase archive limit must be positive and no larger than the uncompressed limit",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionCookieSecure {
    Always,
    #[default]
    Never,
    Auto,
}

impl SessionCookieSecure {
    pub const fn is_secure(self, request_is_https: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::Auto => request_is_https,
        }
    }
}

impl Serialize for SessionCookieSecure {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Always => serializer.serialize_bool(true),
            Self::Never => serializer.serialize_bool(false),
            Self::Auto => serializer.serialize_str("auto"),
        }
    }
}

impl<'de> Deserialize<'de> for SessionCookieSecure {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged, expecting = "a boolean or the string 'auto'")]
        enum Value {
            Boolean(bool),
            Text(String),
        }

        match Value::deserialize(deserializer)? {
            Value::Boolean(true) => Ok(Self::Always),
            Value::Boolean(false) => Ok(Self::Never),
            Value::Text(value) if value.eq_ignore_ascii_case("auto") => Ok(Self::Auto),
            Value::Text(_) => Err(serde::de::Error::custom(
                "expected a boolean or the string 'auto'",
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SessionConfig {
    pub token_ttl_secs: u64,
    pub renew_threshold_secs: u64,
    pub cookie_secure: SessionCookieSecure,
}
impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            token_ttl_secs: 3600,
            renew_threshold_secs: 1800,
            cookie_secure: SessionCookieSecure::Never,
        }
    }
}
impl SessionConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if self.token_ttl_secs == 0
            || self.renew_threshold_secs == 0
            || self.token_ttl_secs > i64::MAX as u64
            || self.renew_threshold_secs > i64::MAX as u64
            || self.renew_threshold_secs >= self.token_ttl_secs
        {
            return Err(rhenium_core::AppError::internal(
                "invalid session configuration",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExemptIpCidr {
    address: IpAddr,
    prefix: u8,
}

impl ExemptIpCidr {
    pub fn parse_canonical(raw: &str) -> AppResult<Self> {
        let raw = trim_ip_list_whitespace(raw);
        let (address, prefix) = match raw.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (raw, None),
        };
        if address.contains(':') && address.contains('.') {
            return Err(invalid_exempt_cidr());
        }
        let address: IpAddr = address.parse().map_err(|_| invalid_exempt_cidr())?;
        let bits = if address.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            None => bits,
            Some(prefix)
                if !prefix.starts_with('0') && prefix.bytes().all(|b| b.is_ascii_digit()) =>
            {
                prefix.parse::<u8>().map_err(|_| invalid_exempt_cidr())?
            }
            Some(_) => return Err(invalid_exempt_cidr()),
        };
        if !(1..=bits).contains(&prefix) {
            return Err(invalid_exempt_cidr());
        }
        if matches!(address, IpAddr::V6(ip) if ip.to_canonical().is_ipv4()) {
            return Err(invalid_exempt_cidr());
        }
        let cidr = Self { address, prefix };
        if !cidr.contains(address) {
            return Err(invalid_exempt_cidr());
        }
        Ok(cidr)
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = match ip {
            IpAddr::V6(ip) => ip.to_canonical(),
            ip => ip,
        };
        match (self.address, ip) {
            (IpAddr::V4(network), IpAddr::V4(ip)) => {
                u32::from(ip) & (u32::MAX << (32 - self.prefix)) == u32::from(network)
            }
            (IpAddr::V6(network), IpAddr::V6(ip)) => {
                u128::from(ip) & (u128::MAX << (128 - self.prefix)) == u128::from(network)
            }
            _ => false,
        }
    }
}

impl fmt::Display for ExemptIpCidr {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.address, self.prefix)
    }
}

fn invalid_exempt_cidr() -> AppError {
    AppError::internal("invalid auth.login_guard.ip_exempt_list address or CIDR")
}

fn trim_ip_list_whitespace(raw: &str) -> &str {
    raw.trim_matches(|ch| matches!(ch, ' ' | '\t'..='\r'))
}

fn parse_ip_exempt_cidrs<'a>(
    entries: impl IntoIterator<Item = &'a str>,
) -> AppResult<Vec<ExemptIpCidr>> {
    let mut seen = HashSet::new();
    let mut cidrs = Vec::new();
    for raw in entries {
        let cidr = ExemptIpCidr::parse_canonical(raw)?;
        if seen.insert(cidr) {
            cidrs.push(cidr);
        }
    }
    Ok(cidrs)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LoginGuardConfig {
    pub max_fail_attempts: u64,
    pub fail_window_secs: u64,
    pub ip_rate_limit: u64,
    pub ip_window_secs: u64,
    pub ip_exempt_list: Vec<String>,
}
impl Default for LoginGuardConfig {
    fn default() -> Self {
        Self {
            max_fail_attempts: 5,
            fail_window_secs: 600,
            ip_rate_limit: 10,
            ip_window_secs: 60,
            ip_exempt_list: Vec::new(),
        }
    }
}
impl LoginGuardConfig {
    pub fn parsed_ip_exempt_cidrs(&self) -> AppResult<Vec<ExemptIpCidr>> {
        parse_ip_exempt_cidrs(self.ip_exempt_list.iter().map(String::as_str))
    }

    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if self.max_fail_attempts == 0
            || self.fail_window_secs == 0
            || self.ip_rate_limit == 0
            || self.ip_window_secs == 0
            || self.fail_window_secs > i64::MAX as u64
            || self.ip_window_secs > i64::MAX as u64
        {
            return Err(rhenium_core::AppError::internal(
                "invalid login guard configuration",
            ));
        }
        self.parsed_ip_exempt_cidrs()?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PasswordPolicyConfig {
    pub min_len: usize,
    pub max_len: usize,
}
impl Default for PasswordPolicyConfig {
    fn default() -> Self {
        Self {
            min_len: 8,
            max_len: 64,
        }
    }
}
impl PasswordPolicyConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if self.min_len < 8 || self.max_len < self.min_len || self.max_len > 128 {
            return Err(rhenium_core::AppError::internal(
                "invalid password policy configuration",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct BootstrapAdminConfig {
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for BootstrapAdminConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BootstrapAdminConfig")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    pub session: SessionConfig,
    pub login_guard: LoginGuardConfig,
    pub password: PasswordPolicyConfig,
}
impl AuthConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        self.session.validate()?;
        self.login_guard.validate()?;
        self.password.validate()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct GoJudgeConfig {
    pub url: String,
    pub token: String,
    pub http_timeout_secs: u64,
    pub file_timeout_secs: u64,
}
impl std::fmt::Debug for GoJudgeConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GoJudgeConfig")
            .field("url", &self.url)
            .field("token", &"[REDACTED]")
            .field("http_timeout_secs", &self.http_timeout_secs)
            .field("file_timeout_secs", &self.file_timeout_secs)
            .finish()
    }
}
impl Default for GoJudgeConfig {
    fn default() -> Self {
        Self {
            url: "http://127.0.0.1:5050".to_owned(),
            token: String::new(),
            http_timeout_secs: 180,
            file_timeout_secs: Self::DEFAULT_FILE_TIMEOUT_SECS,
        }
    }
}
impl GoJudgeConfig {
    const DEFAULT_FILE_TIMEOUT_SECS: u64 = 600;
    // Go stores time.Duration as signed 64-bit nanoseconds.
    const MAX_FILE_TIMEOUT_SECS: u64 = i64::MAX as u64 / 1_000_000_000;

    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if !is_http_url(&self.url) || self.http_timeout_secs == 0 {
            return Err(rhenium_core::AppError::internal(
                "invalid go-judge configuration",
            ));
        }
        if self.file_timeout_secs <= 60 {
            return Err(rhenium_core::AppError::internal(
                "GO_JUDGE_FILE_TIMEOUT must be at least 61 seconds",
            ));
        }
        if self.file_timeout_secs > Self::MAX_FILE_TIMEOUT_SECS {
            return Err(rhenium_core::AppError::internal(
                "GO_JUDGE_FILE_TIMEOUT exceeds the go-judge duration range",
            ));
        }
        Ok(())
    }
}

fn parse_go_judge_file_timeout(raw: &str) -> rhenium_core::AppResult<u64> {
    let (digits, seconds_per_unit) = match raw.as_bytes().last() {
        Some(b's') => (&raw[..raw.len() - 1], 1),
        Some(b'm') => (&raw[..raw.len() - 1], 60),
        Some(b'h') => (&raw[..raw.len() - 1], 3600),
        _ => (raw, 1),
    };
    if digits.bytes().all(|byte| byte.is_ascii_digit()) {
        if let Some(seconds) = digits
            .parse::<u64>()
            .ok()
            .and_then(|amount| amount.checked_mul(seconds_per_unit))
        {
            return Ok(seconds);
        }
    }
    Err(rhenium_core::AppError::internal(
        "GO_JUDGE_FILE_TIMEOUT must be integer seconds or have an s, m, or h suffix",
    ))
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SubmissionConfig {
    pub cooldown_secs: u64,
    pub max_per_minute: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CacheConfig {
    pub v2_read_enabled: bool,
    pub lock_lease_ms: u64,
    pub lock_renew_interval_ms: u64,
    pub lock_wait_budget_ms: u64,
    pub loader_deadline_ms: u64,
    pub negative_ttl_secs: u64,
    pub authz_max_ttl_secs: u64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            v2_read_enabled: true,
            lock_lease_ms: 5_000,
            lock_renew_interval_ms: 1_500,
            lock_wait_budget_ms: 3_000,
            loader_deadline_ms: 8_000,
            negative_ttl_secs: 30,
            authz_max_ttl_secs: 900,
        }
    }
}

impl CacheConfig {
    pub fn validate(&self) -> rhenium_core::AppResult<()> {
        if !(2_000..=60_000).contains(&self.lock_lease_ms)
            || self.lock_renew_interval_ms < 250
            || self.lock_renew_interval_ms.saturating_mul(2) >= self.lock_lease_ms
            || !(100..=30_000).contains(&self.lock_wait_budget_ms)
            || !(500..=60_000).contains(&self.loader_deadline_ms)
            || !(1..=300).contains(&self.negative_ttl_secs)
            || !(1..=900).contains(&self.authz_max_ttl_secs)
        {
            return Err(rhenium_core::AppError::internal(
                "invalid cache configuration",
            ));
        }
        Ok(())
    }
}

impl Default for SubmissionConfig {
    fn default() -> Self {
        Self {
            cooldown_secs: 3,
            max_per_minute: 20,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ApiConfig {
    pub bind_addr: String,
    pub postgres: PgConfig,
    pub redis_url: String,
    pub mq: MqConfig,
    pub judger_internal_url: String,
    pub judger_internal_token: Option<String>,
    pub storage: StorageConfig,
    pub auth: AuthConfig,
    pub http: HttpConfig,
    pub submission: SubmissionConfig,
    pub cache: CacheConfig,
    pub bootstrap_admin: Option<BootstrapAdminConfig>,
}

impl std::fmt::Debug for ApiConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ApiConfig")
            .field("bind_addr", &self.bind_addr)
            .field("postgres", &"[REDACTED]")
            .field("redis_url", &"[REDACTED]")
            .field("mq", &"[REDACTED]")
            .field("judger_internal_url", &"[REDACTED]")
            .field("judger_internal_token", &"[REDACTED]")
            .field("storage", &self.storage)
            .field("auth", &self.auth)
            .field("http", &self.http)
            .field("submission", &self.submission)
            .field("cache", &self.cache)
            .field("bootstrap_admin", &self.bootstrap_admin)
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct JudgerConfig {
    pub bind_addr: String,
    pub node_id: String,
    pub internal_token: Option<String>,
    pub languages_config: Option<PathBuf>,
    pub mq: MqConfig,
    pub go_judge: GoJudgeConfig,
    pub max_concurrency: usize,
    pub storage: StorageConfig,
}

impl std::fmt::Debug for JudgerConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("JudgerConfig")
            .field("bind_addr", &self.bind_addr)
            .field("node_id", &self.node_id)
            .field("internal_token", &"[REDACTED]")
            .field("languages_config", &self.languages_config)
            .field("mq", &self.mq)
            .field("go_judge", &self.go_judge)
            .field("max_concurrency", &self.max_concurrency)
            .field("storage", &self.storage)
            .finish()
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ApiFileConfig {
    server: ApiServerFile,
    http: ApiHttpFile,
    database: ApiDatabaseFile,
    mq: MqFileConfig,
    storage: StorageFileConfig,
    auth: AuthFileConfig,
    submission: SubmissionConfig,
    cache: CacheConfig,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ApiServerFile {
    bind_addr: Option<String>,
    judger_internal_url: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ApiDatabaseFile {
    max_connections: Option<u32>,
    min_connections: Option<u32>,
    acquire_timeout_secs: Option<u64>,
    idle_timeout_secs: Option<u64>,
    max_lifetime_secs: Option<u64>,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct MqFileConfig {
    consumer_prefetch: Option<u16>,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct JudgerFileConfig {
    server: JudgerServerFile,
    mq: MqFileConfig,
    storage: JudgerStorageFile,
    go_judge: JudgerGoJudgeFile,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct JudgerServerFile {
    bind_addr: Option<String>,
    node_id: Option<String>,
    max_concurrency: Option<usize>,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct JudgerStorageFile {
    data_dir: Option<PathBuf>,
}
#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct JudgerGoJudgeFile {
    url: Option<String>,
    http_timeout_secs: Option<u64>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ApiHttpFile {
    trust_proxy_headers: Option<bool>,
    cors_allowed_origins: Option<Vec<String>>,
    request_timeout_secs: Option<u64>,
    max_body_bytes: Option<usize>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct StorageFileConfig {
    data_dir: Option<PathBuf>,
    max_image_bytes: Option<usize>,
    max_testcase_archive_bytes: Option<usize>,
    max_testcase_uncompressed_bytes: Option<usize>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct AuthFileConfig {
    session: SessionFileConfig,
    login_guard: LoginGuardFileConfig,
    password: PasswordFileConfig,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct SessionFileConfig {
    token_ttl_secs: Option<u64>,
    renew_threshold_secs: Option<u64>,
    cookie_secure: SessionCookieSecure,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct LoginGuardFileConfig {
    max_fail_attempts: Option<u64>,
    fail_window_secs: Option<u64>,
    ip_rate_limit: Option<u64>,
    ip_window_secs: Option<u64>,
    ip_exempt_list: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct PasswordFileConfig {
    min_len: Option<usize>,
    max_len: Option<usize>,
}

fn value(lookup: &impl Fn(&str) -> Option<String>, key: &str, default: &str) -> String {
    lookup(key).unwrap_or_else(|| default.to_owned())
}

fn validate_data_dir(path: &Path) -> rhenium_core::AppResult<()> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty()
        || raw.contains(char::from(0))
        || !path.is_absolute()
        || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err(rhenium_core::AppError::internal(
            "invalid data directory configuration",
        ));
    }
    Ok(())
}
fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}
fn parse_origins(raw: &str) -> rhenium_core::AppResult<Vec<String>> {
    raw.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            if is_valid_origin(v) {
                Ok(v.to_owned())
            } else {
                Err(rhenium_core::AppError::internal(
                    "invalid HTTP configuration",
                ))
            }
        })
        .collect()
}
pub(crate) fn is_valid_origin(origin: &str) -> bool {
    if origin == "*" || origin.contains('*') || origin.chars().any(char::is_whitespace) {
        return false;
    }
    origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .is_some_and(|host| {
            !host.is_empty()
                && !host.contains(['/', '?', '#'])
                && !host.chars().any(char::is_control)
        })
}
fn env_or<T: std::str::FromStr>(
    lookup: &impl Fn(&str) -> Option<String>,
    key: &str,
    toml_or_default: T,
) -> rhenium_core::AppResult<T>
where
    T::Err: std::fmt::Display,
{
    match lookup(key) {
        Some(raw) => raw.parse().map_err(rhenium_core::AppError::internal),
        None => Ok(toml_or_default),
    }
}

fn env_bool(
    lookup: &impl Fn(&str) -> Option<String>,
    key: &str,
    toml_or_default: bool,
) -> rhenium_core::AppResult<bool> {
    match lookup(key) {
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(rhenium_core::AppError::internal(format!(
                "invalid {key} boolean"
            ))),
        },
        None => Ok(toml_or_default),
    }
}

fn read_config_file(path: Option<&Path>) -> rhenium_core::AppResult<Option<String>> {
    let Some(path) = path else {
        return Ok(None);
    };
    let Some(path_text) = path.to_str() else {
        return Err(rhenium_core::AppError::internal(
            "RHENIUM_CONFIG path must be valid UTF-8",
        ));
    };
    if path_text.trim().is_empty() {
        return Err(rhenium_core::AppError::internal(
            "RHENIUM_CONFIG must name a file",
        ));
    }
    std::fs::read_to_string(path)
        .map(Some)
        .map_err(rhenium_core::AppError::internal)
}

fn env_config_path() -> rhenium_core::AppResult<Option<PathBuf>> {
    match std::env::var_os("RHENIUM_CONFIG") {
        None => Ok(None),
        Some(value) => {
            let path = PathBuf::from(value);
            if path.to_str().is_none() {
                return Err(rhenium_core::AppError::internal(
                    "RHENIUM_CONFIG path must be valid UTF-8",
                ));
            }
            Ok(Some(path))
        }
    }
}

impl ApiConfig {
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<Self> {
        Self::from_toml_and_lookup(None, lookup)
    }

    pub fn load_from_env() -> rhenium_core::AppResult<Self> {
        Self::from_path_and_lookup(env_config_path()?.as_deref(), |key| {
            if key == SESSION_COOKIE_SECURE_ENV {
                // Keep malformed overrides present so the strict parser rejects them.
                std::env::var_os(key).map(|value| value.to_string_lossy().into_owned())
            } else {
                std::env::var(key).ok()
            }
        })
    }

    pub fn from_path_and_lookup(
        path: Option<&Path>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> rhenium_core::AppResult<Self> {
        let content = read_config_file(path)?;
        Self::from_toml_and_lookup(content.as_deref(), lookup)
    }

    pub fn from_toml_and_lookup(
        toml_content: Option<&str>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> rhenium_core::AppResult<Self> {
        let file = toml_content
            .map(toml::from_str::<ApiFileConfig>)
            .transpose()
            .map_err(rhenium_core::AppError::internal)?
            .unwrap_or_default();
        let defaults = PgConfig::default();
        let fdb = file.database;
        let postgres = PgConfig {
            database_url: value(
                &lookup,
                "DATABASE_URL",
                "postgres://rhenium:rhenium@127.0.0.1:5432/rhenium",
            ),
            max_connections: env_or(
                &lookup,
                "DB_MAX_CONNECTIONS",
                fdb.max_connections.unwrap_or(defaults.max_connections),
            )?,
            min_connections: env_or(
                &lookup,
                "DB_MIN_CONNECTIONS",
                fdb.min_connections.unwrap_or(defaults.min_connections),
            )?,
            acquire_timeout_secs: env_or(
                &lookup,
                "DB_ACQUIRE_TIMEOUT_SECS",
                fdb.acquire_timeout_secs
                    .unwrap_or(defaults.acquire_timeout_secs),
            )?,
            idle_timeout_secs: env_or(
                &lookup,
                "DB_IDLE_TIMEOUT_SECS",
                fdb.idle_timeout_secs.unwrap_or(defaults.idle_timeout_secs),
            )?,
            max_lifetime_secs: env_or(
                &lookup,
                "DB_MAX_LIFETIME_SECS",
                fdb.max_lifetime_secs.unwrap_or(defaults.max_lifetime_secs),
            )?,
        };
        let storage_defaults = StorageConfig::default();
        let storage = StorageConfig {
            data_dir: lookup("DATA_DIR")
                .map(|value| PathBuf::from(value.trim()))
                .or(file.storage.data_dir)
                .unwrap_or(storage_defaults.data_dir),
            max_image_bytes: env_or(
                &lookup,
                "STORAGE_MAX_IMAGE_BYTES",
                file.storage
                    .max_image_bytes
                    .unwrap_or(storage_defaults.max_image_bytes),
            )?,
            max_testcase_archive_bytes: env_or(
                &lookup,
                "STORAGE_MAX_TESTCASE_ARCHIVE_BYTES",
                file.storage
                    .max_testcase_archive_bytes
                    .unwrap_or(storage_defaults.max_testcase_archive_bytes),
            )?,
            max_testcase_uncompressed_bytes: env_or(
                &lookup,
                "STORAGE_MAX_TESTCASE_UNCOMPRESSED_BYTES",
                file.storage
                    .max_testcase_uncompressed_bytes
                    .unwrap_or(storage_defaults.max_testcase_uncompressed_bytes),
            )?,
        };
        let ip_exempt_cidrs = match lookup("AUTH_LOGIN_GUARD_IP_EXEMPT_LIST") {
            Some(raw) if trim_ip_list_whitespace(&raw).is_empty() => Vec::new(),
            Some(raw) => parse_ip_exempt_cidrs(raw.split(','))?,
            None => parse_ip_exempt_cidrs(
                file.auth
                    .login_guard
                    .ip_exempt_list
                    .iter()
                    .flatten()
                    .map(String::as_str),
            )?,
        };
        let auth = AuthConfig {
            session: SessionConfig {
                cookie_secure: match lookup(SESSION_COOKIE_SECURE_ENV) {
                    Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                        "true" => SessionCookieSecure::Always,
                        "false" => SessionCookieSecure::Never,
                        "auto" => SessionCookieSecure::Auto,
                        _ => {
                            return Err(rhenium_core::AppError::internal(
                                "invalid AUTH_SESSION_COOKIE_SECURE: expected true, false, or auto",
                            ));
                        }
                    },
                    None => file.auth.session.cookie_secure,
                },
                token_ttl_secs: env_or(
                    &lookup,
                    "AUTH_SESSION_TOKEN_TTL_SECS",
                    file.auth.session.token_ttl_secs.unwrap_or(3600),
                )?,
                renew_threshold_secs: env_or(
                    &lookup,
                    "AUTH_SESSION_RENEW_THRESHOLD_SECS",
                    file.auth.session.renew_threshold_secs.unwrap_or(1800),
                )?,
            },
            login_guard: LoginGuardConfig {
                max_fail_attempts: env_or(
                    &lookup,
                    "AUTH_LOGIN_GUARD_MAX_FAIL_ATTEMPTS",
                    file.auth.login_guard.max_fail_attempts.unwrap_or(5),
                )?,
                fail_window_secs: env_or(
                    &lookup,
                    "AUTH_LOGIN_GUARD_FAIL_WINDOW_SECS",
                    file.auth.login_guard.fail_window_secs.unwrap_or(600),
                )?,
                ip_rate_limit: env_or(
                    &lookup,
                    "AUTH_LOGIN_GUARD_IP_RATE_LIMIT",
                    file.auth.login_guard.ip_rate_limit.unwrap_or(10),
                )?,
                ip_window_secs: env_or(
                    &lookup,
                    "AUTH_LOGIN_GUARD_IP_WINDOW_SECS",
                    file.auth.login_guard.ip_window_secs.unwrap_or(60),
                )?,
                ip_exempt_list: ip_exempt_cidrs.iter().map(ToString::to_string).collect(),
            },
            password: PasswordPolicyConfig {
                min_len: env_or(
                    &lookup,
                    "AUTH_PASSWORD_MIN_LEN",
                    file.auth.password.min_len.unwrap_or(8),
                )?,
                max_len: env_or(
                    &lookup,
                    "AUTH_PASSWORD_MAX_LEN",
                    file.auth.password.max_len.unwrap_or(64),
                )?,
            },
        };
        let mut http = HttpConfig {
            trust_proxy_headers: file
                .http
                .trust_proxy_headers
                .unwrap_or(HttpConfig::default().trust_proxy_headers),
            cors_allowed_origins: file.http.cors_allowed_origins.unwrap_or_default(),
            request_timeout_secs: file
                .http
                .request_timeout_secs
                .unwrap_or(HttpConfig::default().request_timeout_secs),
            max_body_bytes: file
                .http
                .max_body_bytes
                .unwrap_or(HttpConfig::default().max_body_bytes),
        };
        if let Some(raw) = lookup("TRUST_PROXY_HEADERS") {
            http.trust_proxy_headers = match raw.trim().to_ascii_lowercase().as_str() {
                "true" => true,
                "false" => false,
                _ => return Err(rhenium_core::AppError::internal("invalid bool")),
            };
        }
        http.request_timeout_secs = env_or(
            &lookup,
            "HTTP_REQUEST_TIMEOUT_SECS",
            http.request_timeout_secs,
        )?;
        http.max_body_bytes = env_or(&lookup, "HTTP_MAX_BODY_BYTES", http.max_body_bytes)?;
        if let Some(raw) = lookup("CORS_ALLOWED_ORIGINS") {
            http.cors_allowed_origins = parse_origins(&raw)?;
        }
        let mq_defaults = MqConfig::default();
        let mq = MqConfig {
            amqp_url: value(&lookup, "AMQP_URL", &mq_defaults.amqp_url),
            consumer_prefetch: env_or(
                &lookup,
                "AMQP_CONSUMER_PREFETCH",
                file.mq
                    .consumer_prefetch
                    .unwrap_or(mq_defaults.consumer_prefetch),
            )?,
        };
        let submission = SubmissionConfig {
            cooldown_secs: env_or(
                &lookup,
                "SUBMISSION_COOLDOWN_SECS",
                file.submission.cooldown_secs,
            )?,
            max_per_minute: env_or(
                &lookup,
                "SUBMISSION_MAX_PER_MINUTE",
                file.submission.max_per_minute,
            )?,
        };
        let file_cache = file.cache;
        let cache = CacheConfig {
            v2_read_enabled: env_bool(
                &lookup,
                "CACHE_V2_READ_ENABLED",
                file_cache.v2_read_enabled,
            )?,
            lock_lease_ms: env_or(&lookup, "CACHE_LOCK_LEASE_MS", file_cache.lock_lease_ms)?,
            lock_renew_interval_ms: env_or(
                &lookup,
                "CACHE_LOCK_RENEW_INTERVAL_MS",
                file_cache.lock_renew_interval_ms,
            )?,
            lock_wait_budget_ms: env_or(
                &lookup,
                "CACHE_LOCK_WAIT_BUDGET_MS",
                file_cache.lock_wait_budget_ms,
            )?,
            loader_deadline_ms: env_or(
                &lookup,
                "CACHE_LOADER_DEADLINE_MS",
                file_cache.loader_deadline_ms,
            )?,
            negative_ttl_secs: env_or(
                &lookup,
                "CACHE_NEGATIVE_TTL_SECS",
                file_cache.negative_ttl_secs,
            )?,
            authz_max_ttl_secs: env_or(
                &lookup,
                "CACHE_AUTHZ_MAX_TTL_SECS",
                file_cache.authz_max_ttl_secs,
            )?,
        };
        cache.validate()?;
        let config = Self {
            bind_addr: value(
                &lookup,
                "API_BIND_ADDR",
                file.server.bind_addr.as_deref().unwrap_or("0.0.0.0:8080"),
            ),
            postgres,
            redis_url: value(&lookup, "REDIS_URL", "redis://127.0.0.1:6379"),
            mq,
            judger_internal_url: value(
                &lookup,
                "JUDGER_INTERNAL_URL",
                file.server
                    .judger_internal_url
                    .as_deref()
                    .unwrap_or("http://127.0.0.1:8090"),
            ),
            judger_internal_token: lookup("JUDGER_INTERNAL_TOKEN")
                .map(|raw| raw.trim().to_owned())
                .filter(|token| !token.is_empty()),
            storage,
            auth,
            http,
            submission,
            cache,
            bootstrap_admin: bootstrap_admin_config(&lookup)?,
        };
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> rhenium_core::AppResult<()> {
        self.postgres.validate()?;
        self.mq.validate()?;
        self.storage.validate()?;
        self.auth.validate()?;
        self.http.validate()?;
        self.cache.validate()?;
        if self.submission.cooldown_secs > 3600
            || !(1..=10_000).contains(&self.submission.max_per_minute)
        {
            return Err(rhenium_core::AppError::internal(
                "invalid submission rate limits",
            ));
        }
        if self.bind_addr.trim().is_empty()
            || !is_http_url(&self.judger_internal_url)
            || (!self.redis_url.starts_with("redis://") && !self.redis_url.starts_with("rediss://"))
        {
            return Err(rhenium_core::AppError::internal(
                "invalid API configuration",
            ));
        }
        Ok(())
    }
}

fn bootstrap_admin_config(
    lookup: &impl Fn(&str) -> Option<String>,
) -> rhenium_core::AppResult<Option<BootstrapAdminConfig>> {
    let username = lookup("RHENIUM_BOOTSTRAP_ADMIN_USERNAME");
    let password = lookup("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD");
    match (username, password) {
        (None, None) => Ok(None),
        (Some(username), Some(password))
            if !username.trim().is_empty() && !password.trim().is_empty() =>
        {
            Ok(Some(BootstrapAdminConfig {
                username: username.trim().to_owned(),
                password,
            }))
        }
        _ => Err(rhenium_core::AppError::internal(
            "bootstrap admin configuration requires both non-empty username and password",
        )),
    }
}

impl JudgerConfig {
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<Self> {
        Self::from_toml_and_lookup(None, lookup)
    }

    pub fn load_from_env() -> rhenium_core::AppResult<Self> {
        if std::env::var_os("GO_JUDGE_FILE_TIMEOUT").is_some_and(|value| value.to_str().is_none()) {
            return Err(rhenium_core::AppError::internal(
                "GO_JUDGE_FILE_TIMEOUT must be valid UTF-8",
            ));
        }
        if std::env::var_os("RHENIUM_LANGUAGES_CONFIG").is_some_and(|path| path.to_str().is_none())
        {
            return Err(rhenium_core::AppError::internal(
                "RHENIUM_LANGUAGES_CONFIG must be valid UTF-8",
            ));
        }
        Self::from_path_and_lookup(env_config_path()?.as_deref(), |key| std::env::var(key).ok())
    }

    pub fn from_path_and_lookup(
        path: Option<&Path>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> rhenium_core::AppResult<Self> {
        let content = read_config_file(path)?;
        Self::from_toml_and_lookup(content.as_deref(), lookup)
    }

    pub fn from_toml_and_lookup(
        toml_content: Option<&str>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> rhenium_core::AppResult<Self> {
        let file = toml_content
            .map(toml::from_str::<JudgerFileConfig>)
            .transpose()
            .map_err(rhenium_core::AppError::internal)?
            .unwrap_or_default();
        let storage = StorageConfig {
            data_dir: lookup("DATA_DIR")
                .map(|value| PathBuf::from(value.trim()))
                .or(file.storage.data_dir)
                .unwrap_or_else(|| StorageConfig::default().data_dir),
            ..StorageConfig::default()
        };
        let go_judge = GoJudgeConfig {
            url: value(
                &lookup,
                "GO_JUDGE_URL",
                file.go_judge
                    .url
                    .as_deref()
                    .unwrap_or("http://127.0.0.1:5050"),
            ),
            token: value(&lookup, "GO_JUDGE_TOKEN", ""),
            http_timeout_secs: env_or(
                &lookup,
                "GO_JUDGE_HTTP_TIMEOUT_SECS",
                file.go_judge.http_timeout_secs.unwrap_or(180),
            )?,
            file_timeout_secs: lookup("GO_JUDGE_FILE_TIMEOUT")
                .as_deref()
                .map(parse_go_judge_file_timeout)
                .transpose()?
                .unwrap_or(GoJudgeConfig::DEFAULT_FILE_TIMEOUT_SECS),
        };
        let mq_defaults = MqConfig::default();
        let mq = MqConfig {
            amqp_url: value(&lookup, "AMQP_URL", &mq_defaults.amqp_url),
            consumer_prefetch: env_or(
                &lookup,
                "AMQP_CONSUMER_PREFETCH",
                file.mq
                    .consumer_prefetch
                    .unwrap_or(mq_defaults.consumer_prefetch),
            )?,
        };
        let max_concurrency = env_or(
            &lookup,
            "JUDGER_MAX_CONCURRENCY",
            file.server.max_concurrency.unwrap_or(8),
        )?;
        let config = Self {
            bind_addr: value(
                &lookup,
                "JUDGER_BIND_ADDR",
                file.server.bind_addr.as_deref().unwrap_or("0.0.0.0:8090"),
            ),
            node_id: value(
                &lookup,
                "JUDGER_NODE_ID",
                file.server.node_id.as_deref().unwrap_or("rhenium-judger"),
            ),
            internal_token: lookup("JUDGER_INTERNAL_TOKEN")
                .map(|raw| raw.trim().to_owned())
                .filter(|token| !token.is_empty()),
            languages_config: lookup("RHENIUM_LANGUAGES_CONFIG").map(PathBuf::from),
            mq,
            go_judge,
            max_concurrency,
            storage,
        };
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> rhenium_core::AppResult<()> {
        self.mq.validate()?;
        self.storage.validate()?;
        self.go_judge.validate()?;
        if self.node_id.trim().is_empty()
            || self.node_id.chars().count() > 64
            || self.node_id.chars().any(char::is_control)
        {
            return Err(rhenium_core::AppError::internal("invalid judger node_id"));
        }
        if let Some(path) = &self.languages_config {
            let raw = path.to_str().ok_or_else(|| {
                rhenium_core::AppError::internal("RHENIUM_LANGUAGES_CONFIG must be valid UTF-8")
            })?;
            if raw.trim().is_empty() || raw.contains('\0') {
                return Err(rhenium_core::AppError::internal(
                    "invalid RHENIUM_LANGUAGES_CONFIG path",
                ));
            }
        }
        if self.max_concurrency == 0 || self.bind_addr.trim().is_empty() {
            return Err(rhenium_core::AppError::internal(
                "invalid judger configuration",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;
