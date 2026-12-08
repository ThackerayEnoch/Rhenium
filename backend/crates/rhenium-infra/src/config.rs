use crate::db::PgConfig;
use crate::mq::MqConfig;
use std::path::{Component, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpConfig {
    pub trust_proxy_headers: bool,
    pub cors_allowed_origins: Vec<String>,
    pub request_timeout_secs: u64,
    pub max_body_bytes: usize,
}

#[derive(Clone, Debug)]
pub struct ApiConfig {
    pub bind_addr: String,
    pub postgres: PgConfig,
    pub redis_url: String,
    pub mq: MqConfig,
    pub judger_internal_url: String,
    pub data_dir: PathBuf,
    pub http: HttpConfig,
}

#[derive(Clone, Debug)]
pub struct JudgerConfig {
    pub bind_addr: String,
    pub mq: MqConfig,
    pub go_judge_url: String,
    pub go_judge_token: String,
    pub max_concurrency: usize,
    pub data_dir: PathBuf,
}

fn value(lookup: &impl Fn(&str) -> Option<String>, key: &str, default: &str) -> String {
    lookup(key).unwrap_or_else(|| default.to_owned())
}

fn data_dir(lookup: &impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<PathBuf> {
    let raw = value(lookup, "DATA_DIR", "/data/rhenium");
    let trimmed = raw.trim();
    let path = PathBuf::from(trimmed);
    if trimmed.is_empty()
        || trimmed.contains(char::from(0))
        || !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(rhenium_core::AppError::internal(
            "invalid data directory configuration",
        ));
    }
    Ok(path)
}

fn http_config(lookup: &impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<HttpConfig> {
    let trust_proxy_headers = match value(lookup, "TRUST_PROXY_HEADERS", "true")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "true" => true,
        "false" => false,
        _ => return Err(invalid_http_config()),
    };
    let cors_allowed_origins = parse_cors_origins(&value(lookup, "CORS_ALLOWED_ORIGINS", ""))?;
    let request_timeout_secs = parsed_value(lookup, "HTTP_REQUEST_TIMEOUT_SECS", 30_u64)?;
    let max_body_bytes = parsed_value(lookup, "HTTP_MAX_BODY_BYTES", 2 * 1024 * 1024_usize)?;
    if request_timeout_secs == 0 || max_body_bytes == 0 {
        return Err(invalid_http_config());
    }
    Ok(HttpConfig {
        trust_proxy_headers,
        cors_allowed_origins,
        request_timeout_secs,
        max_body_bytes,
    })
}

fn parse_cors_origins(raw: &str) -> rhenium_core::AppResult<Vec<String>> {
    raw.split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            if is_valid_origin(origin) {
                Ok(origin.to_owned())
            } else {
                Err(invalid_http_config())
            }
        })
        .collect()
}

fn is_valid_origin(origin: &str) -> bool {
    if origin == "*" || origin.contains('*') || origin.chars().any(char::is_whitespace) {
        return false;
    }
    let host = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    host.is_some_and(|host| {
        !host.is_empty() && !host.contains(['/', '?', '#']) && !host.chars().any(char::is_control)
    })
}

fn invalid_http_config() -> rhenium_core::AppError {
    rhenium_core::AppError::internal("invalid HTTP configuration")
}

fn mq_config(lookup: &impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<MqConfig> {
    let consumer_prefetch = value(&lookup, "AMQP_CONSUMER_PREFETCH", "8")
        .parse::<u16>()
        .map_err(rhenium_core::AppError::internal)?;
    let config = MqConfig {
        amqp_url: value(&lookup, "AMQP_URL", &MqConfig::default().amqp_url),
        consumer_prefetch,
    };
    config.validate()?;
    Ok(config)
}

impl ApiConfig {
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<Self> {
        let defaults = PgConfig::default();
        let postgres = PgConfig {
            database_url: value(
                &lookup,
                "DATABASE_URL",
                "postgres://rhenium:rhenium@127.0.0.1:5432/rhenium",
            ),
            max_connections: parsed_value(&lookup, "DB_MAX_CONNECTIONS", defaults.max_connections)?,
            min_connections: parsed_value(&lookup, "DB_MIN_CONNECTIONS", defaults.min_connections)?,
            acquire_timeout_secs: parsed_value(
                &lookup,
                "DB_ACQUIRE_TIMEOUT_SECS",
                defaults.acquire_timeout_secs,
            )?,
            idle_timeout_secs: parsed_value(
                &lookup,
                "DB_IDLE_TIMEOUT_SECS",
                defaults.idle_timeout_secs,
            )?,
            max_lifetime_secs: parsed_value(
                &lookup,
                "DB_MAX_LIFETIME_SECS",
                defaults.max_lifetime_secs,
            )?,
        };
        let config = Self {
            bind_addr: value(&lookup, "API_BIND_ADDR", "0.0.0.0:8080"),
            postgres,
            redis_url: value(&lookup, "REDIS_URL", "redis://127.0.0.1:6379"),
            mq: mq_config(&lookup)?,
            judger_internal_url: value(&lookup, "JUDGER_INTERNAL_URL", "http://127.0.0.1:8090"),
            data_dir: data_dir(&lookup)?,
            http: http_config(&lookup)?,
        };
        config.postgres.validate()?;
        if config.redis_url.trim().is_empty()
            || config.bind_addr.trim().is_empty()
            || config.judger_internal_url.trim().is_empty()
            || !config.redis_url.starts_with("redis://")
                && !config.redis_url.starts_with("rediss://")
            || !is_http_url(&config.judger_internal_url)
        {
            return Err(rhenium_core::AppError::internal(
                "invalid API configuration",
            ));
        }
        Ok(config)
    }
}

fn parsed_value<T>(
    lookup: &impl Fn(&str) -> Option<String>,
    key: &str,
    default: T,
) -> rhenium_core::AppResult<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    lookup(key)
        .map(|raw| raw.parse::<T>().map_err(rhenium_core::AppError::internal))
        .unwrap_or(Ok(default))
}

fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

impl JudgerConfig {
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> rhenium_core::AppResult<Self> {
        let concurrency = value(&lookup, "JUDGER_MAX_CONCURRENCY", "8")
            .parse::<usize>()
            .map_err(rhenium_core::AppError::internal)?;
        let config = Self {
            bind_addr: value(&lookup, "JUDGER_BIND_ADDR", "0.0.0.0:8090"),
            mq: mq_config(&lookup)?,
            go_judge_url: value(&lookup, "GO_JUDGE_URL", "http://127.0.0.1:5050"),
            go_judge_token: value(&lookup, "GO_JUDGE_TOKEN", ""),
            max_concurrency: concurrency,
            data_dir: data_dir(&lookup)?,
        };
        if concurrency == 0
            || config.bind_addr.trim().is_empty()
            || config.go_judge_url.trim().is_empty()
            || !is_http_url(&config.go_judge_url)
        {
            return Err(rhenium_core::AppError::internal(
                "invalid judger configuration",
            ));
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::{ApiConfig, JudgerConfig};
    use std::collections::HashMap;

    #[test]
    fn judger_config_does_not_read_database_or_redis() {
        let values = HashMap::from([("AMQP_URL".to_owned(), "amqp://localhost".to_owned())]);
        let config = JudgerConfig::from_lookup(|key| values.get(key).cloned()).unwrap();
        assert_eq!(config.max_concurrency, 8);
        assert_eq!(config.mq.consumer_prefetch, 8);
        assert_eq!(config.data_dir, std::path::PathBuf::from("/data/rhenium"));
    }

    #[test]
    fn rejects_non_positive_concurrency() {
        let values = HashMap::from([("JUDGER_MAX_CONCURRENCY".to_owned(), "0".to_owned())]);
        assert!(JudgerConfig::from_lookup(|key| values.get(key).cloned()).is_err());
    }

    #[test]
    fn api_config_has_default_pool_settings() {
        let config = ApiConfig::from_lookup(|_| None).unwrap();
        assert_eq!(config.postgres.max_connections, 20);
        assert_eq!(config.postgres.min_connections, 2);
        assert_eq!(config.postgres.acquire_timeout_secs, 5);
        assert_eq!(config.postgres.idle_timeout_secs, 600);
        assert_eq!(config.postgres.max_lifetime_secs, 1800);
        assert_eq!(config.mq.consumer_prefetch, 8);
        assert_eq!(config.data_dir, std::path::PathBuf::from("/data/rhenium"));
    }

    #[test]
    fn both_configs_validate_data_directory() {
        let values = HashMap::from([("DATA_DIR".to_owned(), "/srv/rhenium-data".to_owned())]);
        let lookup = |key: &str| values.get(key).cloned();
        assert_eq!(
            ApiConfig::from_lookup(lookup).unwrap().data_dir,
            std::path::PathBuf::from("/srv/rhenium-data")
        );
        assert_eq!(
            JudgerConfig::from_lookup(lookup).unwrap().data_dir,
            std::path::PathBuf::from("/srv/rhenium-data")
        );

        for invalid in [
            "",
            "   ",
            "./data",
            "data/rhenium",
            "/srv/../data",
            "/tmp/..",
        ] {
            let values = HashMap::from([("DATA_DIR".to_owned(), invalid.to_owned())]);
            let lookup = |key: &str| values.get(key).cloned();
            assert!(ApiConfig::from_lookup(lookup).is_err());
            assert!(JudgerConfig::from_lookup(lookup).is_err());
        }
        let values = HashMap::from([(
            "DATA_DIR".to_owned(),
            format!("/tmp/bad{}path", char::from(0)),
        )]);
        let lookup = |key: &str| values.get(key).cloned();
        assert!(ApiConfig::from_lookup(lookup).is_err());
        assert!(JudgerConfig::from_lookup(lookup).is_err());
    }

    #[test]
    fn api_config_loads_all_postgres_pool_overrides() {
        let values = HashMap::from([
            ("DB_MAX_CONNECTIONS".to_owned(), "40".to_owned()),
            ("DB_MIN_CONNECTIONS".to_owned(), "4".to_owned()),
            ("DB_ACQUIRE_TIMEOUT_SECS".to_owned(), "9".to_owned()),
            ("DB_IDLE_TIMEOUT_SECS".to_owned(), "300".to_owned()),
            ("DB_MAX_LIFETIME_SECS".to_owned(), "1200".to_owned()),
        ]);
        let config = ApiConfig::from_lookup(|key| values.get(key).cloned()).unwrap();
        assert_eq!(config.postgres.max_connections, 40);
        assert_eq!(config.postgres.min_connections, 4);
        assert_eq!(config.postgres.acquire_timeout_secs, 9);
        assert_eq!(config.postgres.idle_timeout_secs, 300);
        assert_eq!(config.postgres.max_lifetime_secs, 1200);
    }

    #[test]
    fn api_config_rejects_malformed_or_invalid_postgres_pool_settings() {
        for (key, value) in [
            ("DB_MAX_CONNECTIONS", "invalid"),
            ("DB_MIN_CONNECTIONS", "invalid"),
            ("DB_ACQUIRE_TIMEOUT_SECS", "invalid"),
            ("DB_IDLE_TIMEOUT_SECS", "invalid"),
            ("DB_MAX_LIFETIME_SECS", "invalid"),
            ("DB_MAX_CONNECTIONS", "0"),
            ("DB_MIN_CONNECTIONS", "21"),
            ("DB_ACQUIRE_TIMEOUT_SECS", "0"),
            ("DB_IDLE_TIMEOUT_SECS", "0"),
            ("DB_MAX_LIFETIME_SECS", "0"),
            ("DB_MAX_CONNECTIONS", "4294967296"),
            ("DB_ACQUIRE_TIMEOUT_SECS", "18446744073709551616"),
        ] {
            let values = HashMap::from([(key.to_owned(), value.to_owned())]);
            assert!(ApiConfig::from_lookup(|name| values.get(name).cloned()).is_err());
        }
    }

    #[test]
    fn api_config_rejects_empty_judger_internal_url() {
        for value in ["", "   "] {
            let values = HashMap::from([("JUDGER_INTERNAL_URL".to_owned(), value.to_owned())]);
            assert!(ApiConfig::from_lookup(|key| values.get(key).cloned()).is_err());
        }
    }

    #[test]
    fn both_configs_load_custom_prefetch_and_reject_invalid_values() {
        let values = HashMap::from([("AMQP_CONSUMER_PREFETCH".to_owned(), "12".to_owned())]);
        let lookup = |key: &str| values.get(key).cloned();
        assert_eq!(
            ApiConfig::from_lookup(lookup).unwrap().mq.consumer_prefetch,
            12
        );
        assert_eq!(
            JudgerConfig::from_lookup(lookup)
                .unwrap()
                .mq
                .consumer_prefetch,
            12
        );

        for value in ["invalid", "0"] {
            let values = HashMap::from([("AMQP_CONSUMER_PREFETCH".to_owned(), value.to_owned())]);
            let lookup = |key: &str| values.get(key).cloned();
            assert!(ApiConfig::from_lookup(lookup).is_err());
            assert!(JudgerConfig::from_lookup(lookup).is_err());
        }
    }

    #[test]
    fn api_config_validates_redis_and_judger_url_schemes() {
        for (key, valid) in [
            ("REDIS_URL", "redis://localhost:6379"),
            ("REDIS_URL", "rediss://localhost:6379"),
            ("JUDGER_INTERNAL_URL", "http://localhost:8090"),
            ("JUDGER_INTERNAL_URL", "https://localhost:8090"),
        ] {
            let values = HashMap::from([(key.to_owned(), valid.to_owned())]);
            assert!(ApiConfig::from_lookup(|name| values.get(name).cloned()).is_ok());
        }
        for (key, invalid) in [
            ("REDIS_URL", ""),
            ("REDIS_URL", "localhost:6379"),
            ("REDIS_URL", "ftp://localhost:6379"),
            ("JUDGER_INTERNAL_URL", ""),
            ("JUDGER_INTERNAL_URL", "localhost:8090"),
            ("JUDGER_INTERNAL_URL", "ftp://localhost:8090"),
        ] {
            let values = HashMap::from([(key.to_owned(), invalid.to_owned())]);
            assert!(ApiConfig::from_lookup(|name| values.get(name).cloned()).is_err());
        }
    }

    #[test]
    fn judger_config_validates_go_judge_url_scheme() {
        for valid in ["http://localhost:5050", "https://localhost:5050"] {
            let values = HashMap::from([(String::from("GO_JUDGE_URL"), valid.to_owned())]);
            assert!(JudgerConfig::from_lookup(|key| values.get(key).cloned()).is_ok());
        }
        for invalid in ["", "localhost:5050", "ftp://localhost:5050"] {
            let values = HashMap::from([(String::from("GO_JUDGE_URL"), invalid.to_owned())]);
            assert!(JudgerConfig::from_lookup(|key| values.get(key).cloned()).is_err());
        }
    }

    #[test]
    fn api_http_configuration_has_defaults_and_accepts_custom_values() {
        let defaults = ApiConfig::from_lookup(|_| None).unwrap();
        assert_eq!(
            defaults.http,
            super::HttpConfig {
                trust_proxy_headers: true,
                cors_allowed_origins: Vec::new(),
                request_timeout_secs: 30,
                max_body_bytes: 2_097_152,
            }
        );
        let values = HashMap::from([
            ("TRUST_PROXY_HEADERS".to_owned(), "false".to_owned()),
            (
                "CORS_ALLOWED_ORIGINS".to_owned(),
                "http://localhost:5173, https://oj.example.com".to_owned(),
            ),
            ("HTTP_REQUEST_TIMEOUT_SECS".to_owned(), "45".to_owned()),
            ("HTTP_MAX_BODY_BYTES".to_owned(), "4096".to_owned()),
        ]);
        let config = ApiConfig::from_lookup(|key| values.get(key).cloned()).unwrap();
        assert!(!config.http.trust_proxy_headers);
        assert_eq!(
            config.http.cors_allowed_origins,
            ["http://localhost:5173", "https://oj.example.com"]
        );
        assert_eq!(config.http.request_timeout_secs, 45);
        assert_eq!(config.http.max_body_bytes, 4096);
    }

    #[test]
    fn api_http_configuration_rejects_invalid_values() {
        for (key, value) in [
            ("TRUST_PROXY_HEADERS", "yes"),
            ("CORS_ALLOWED_ORIGINS", "*"),
            ("CORS_ALLOWED_ORIGINS", "http://localhost:5173/path"),
            ("CORS_ALLOWED_ORIGINS", "ftp://a.com"),
            ("CORS_ALLOWED_ORIGINS", "http://"),
            ("HTTP_REQUEST_TIMEOUT_SECS", "0"),
            ("HTTP_MAX_BODY_BYTES", "0"),
        ] {
            let values = HashMap::from([(key.to_owned(), value.to_owned())]);
            assert!(ApiConfig::from_lookup(|name| values.get(name).cloned()).is_err());
        }
    }
}
