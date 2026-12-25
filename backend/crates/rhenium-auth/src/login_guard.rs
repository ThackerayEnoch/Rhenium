use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, ErrorCode};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::config::{ExemptIpCidr, LoginGuardConfig};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub struct LoginGuard {
    backend: Backend,
    config: LoginGuardConfig,
    exempt_cidrs: Vec<ExemptIpCidr>,
    #[cfg(test)]
    test_now: Option<Arc<std::sync::atomic::AtomicI64>>,
}

#[derive(Clone)]
enum Backend {
    Redis(Box<CacheClient>),
    InMemory(Arc<Mutex<LoginCounters>>),
}

#[derive(Default)]
struct LoginCounters {
    failures: HashMap<String, Counter>,
    ips: HashMap<String, Counter>,
}

struct Counter {
    count: u64,
    expires_at: i64,
}

impl LoginGuard {
    pub fn new(cache: CacheClient) -> Self {
        Self {
            backend: Backend::Redis(Box::new(cache)),
            config: LoginGuardConfig::default(),
            exempt_cidrs: Vec::new(),
            #[cfg(test)]
            test_now: None,
        }
    }

    pub fn with_config(cache: CacheClient, config: LoginGuardConfig) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            backend: Backend::Redis(Box::new(cache)),
            exempt_cidrs: config.parsed_ip_exempt_cidrs()?,
            config,
            #[cfg(test)]
            test_now: None,
        })
    }

    pub fn in_memory(config: LoginGuardConfig) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(LoginCounters::default()))),
            exempt_cidrs: config.parsed_ip_exempt_cidrs()?,
            config,
            #[cfg(test)]
            test_now: None,
        })
    }

    pub fn in_memory_default() -> Self {
        Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(LoginCounters::default()))),
            config: LoginGuardConfig::default(),
            exempt_cidrs: Vec::new(),
            #[cfg(test)]
            test_now: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn in_memory_at(config: LoginGuardConfig, now: i64) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(LoginCounters::default()))),
            exempt_cidrs: config.parsed_ip_exempt_cidrs()?,
            config,
            test_now: Some(Arc::new(std::sync::atomic::AtomicI64::new(now))),
        })
    }

    #[cfg(test)]
    fn set_test_now(&self, now: i64) {
        if let Some(clock) = &self.test_now {
            clock.store(now, std::sync::atomic::Ordering::SeqCst);
        }
    }

    fn now(&self) -> i64 {
        #[cfg(test)]
        if let Some(clock) = &self.test_now {
            return clock.load(std::sync::atomic::Ordering::SeqCst);
        }
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or_default()
    }

    pub async fn check_ip_rate_limit(&self, ip: &str) -> AppResult<()> {
        let ip = normalize_ip(ip)?;
        if ip
            .parse::<IpAddr>()
            .is_ok_and(|address| self.exempt_cidrs.iter().any(|cidr| cidr.contains(address)))
        {
            return Ok(());
        }
        let count = match &self.backend {
            Backend::Redis(cache) => {
                const LUA_INCREMENT_FIRST_TTL: &str = r#"
                    local count = redis.call('INCR', KEYS[1])
                    if count == 1 then redis.call('EXPIRE', KEYS[1], ARGV[1]) end
                    return count
                "#;
                let count: u64 = Script::new(LUA_INCREMENT_FIRST_TTL)
                    .key(RedisKey::IpLoginSpeed(&ip).as_key())
                    .arg(self.config.ip_window_secs)
                    .invoke_async(&mut cache.redis_conn())
                    .await
                    .map_err(AppError::internal)?;
                count
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let window_secs =
                    i64::try_from(self.config.ip_window_secs).map_err(AppError::internal)?;
                let mut counters = shared.lock().map_err(AppError::internal)?;
                let counter = counters.ips.entry(ip).or_insert(Counter {
                    count: 0,
                    expires_at: now.saturating_add(window_secs),
                });
                if counter.expires_at <= now {
                    counter.count = 0;
                    counter.expires_at = now.saturating_add(window_secs);
                }
                counter.count = counter.count.saturating_add(1);
                counter.count
            }
        };
        if count > self.config.ip_rate_limit {
            Err(AppError::biz(
                ErrorCode::RateLimitExceeded,
                "登录请求过于频繁，请稍后再试",
            ))
        } else {
            Ok(())
        }
    }

    pub async fn ensure_account_not_locked(&self, username: &str) -> AppResult<()> {
        let username = normalize_username(username)?;
        let count = match &self.backend {
            Backend::Redis(cache) => {
                let count: Option<String> = cache
                    .redis_conn()
                    .get(RedisKey::LoginFailCount(&username).as_key())
                    .await
                    .map_err(AppError::internal)?;
                count
                    .map(|value| value.parse::<u64>().map_err(AppError::internal))
                    .transpose()?
                    .unwrap_or(0)
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let counters = shared.lock().map_err(AppError::internal)?;
                counters
                    .failures
                    .get(&username)
                    .filter(|counter| counter.expires_at > now)
                    .map_or(0, |counter| counter.count)
            }
        };
        if count >= self.config.max_fail_attempts {
            Err(AppError::biz(
                ErrorCode::AuthAccountLocked,
                "登录失败次数过多，账号已暂时锁定，请稍后再试",
            ))
        } else {
            Ok(())
        }
    }

    pub async fn record_login_failure(&self, username: &str) -> AppResult<u64> {
        let username = normalize_username(username)?;
        match &self.backend {
            Backend::Redis(cache) => {
                const LUA_INCREMENT_REFRESH_TTL: &str = r#"
                    local count = redis.call('INCR', KEYS[1])
                    redis.call('EXPIRE', KEYS[1], ARGV[1])
                    return count
                "#;
                let count: u64 = Script::new(LUA_INCREMENT_REFRESH_TTL)
                    .key(RedisKey::LoginFailCount(&username).as_key())
                    .arg(self.config.fail_window_secs)
                    .invoke_async(&mut cache.redis_conn())
                    .await
                    .map_err(AppError::internal)?;
                Ok(count)
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let window_secs =
                    i64::try_from(self.config.fail_window_secs).map_err(AppError::internal)?;
                let mut counters = shared.lock().map_err(AppError::internal)?;
                let counter = counters.failures.entry(username).or_insert(Counter {
                    count: 0,
                    expires_at: now,
                });
                if counter.expires_at <= now {
                    counter.count = 0;
                }
                counter.count = counter.count.saturating_add(1);
                counter.expires_at = now.saturating_add(window_secs);
                Ok(counter.count)
            }
        }
    }

    pub async fn clear_login_failures(&self, username: &str) -> AppResult<()> {
        let username = normalize_username(username)?;
        match &self.backend {
            Backend::Redis(cache) => {
                let _: usize = cache
                    .redis_conn()
                    .del(RedisKey::LoginFailCount(&username).as_key())
                    .await
                    .map_err(AppError::internal)?;
            }
            Backend::InMemory(shared) => {
                shared
                    .lock()
                    .map_err(AppError::internal)?
                    .failures
                    .remove(&username);
            }
        }
        Ok(())
    }
}

fn normalize_username(username: &str) -> AppResult<String> {
    let value = username.trim().to_ascii_lowercase();
    if value.is_empty() {
        return Err(AppError::biz(ErrorCode::ValidationFailed, "用户名不能为空"));
    }
    Ok(value)
}

fn normalize_ip(ip: &str) -> AppResult<String> {
    let value = ip.trim();
    if value.is_empty() {
        return Err(AppError::internal(
            "missing client IP for login rate limiting",
        ));
    }
    Ok(value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{Backend, LoginGuard, LoginGuardConfig};
    use rhenium_core::{AppError, ErrorCode};

    fn config() -> LoginGuardConfig {
        LoginGuardConfig {
            max_fail_attempts: 3,
            fail_window_secs: 600,
            ip_rate_limit: 10,
            ip_window_secs: 60,
            ip_exempt_list: Vec::new(),
        }
    }

    #[tokio::test]
    async fn username_normalization_lock_threshold_clear_and_expiry() {
        let guard = LoginGuard::in_memory_at(config(), 1_000).unwrap();
        assert_eq!(guard.record_login_failure(" Alice ").await.unwrap(), 1);
        assert_eq!(guard.record_login_failure("ALICE").await.unwrap(), 2);
        guard.ensure_account_not_locked(" alice ").await.unwrap();
        assert_eq!(guard.record_login_failure("alice").await.unwrap(), 3);
        assert!(matches!(
            guard.ensure_account_not_locked("Alice").await,
            Err(AppError::Business {
                code: ErrorCode::AuthAccountLocked,
                ..
            })
        ));
        let Backend::InMemory(shared) = &guard.backend else {
            unreachable!()
        };
        let expires_before = shared.lock().unwrap().failures["alice"].expires_at;
        guard.set_test_now(1_100);
        guard.record_login_failure("Alice").await.unwrap();
        assert!(shared.lock().unwrap().failures["alice"].expires_at > expires_before);
        guard.clear_login_failures(" ALICE ").await.unwrap();
        guard.ensure_account_not_locked("alice").await.unwrap();
        assert!(matches!(
            guard.ensure_account_not_locked("  ").await,
            Err(AppError::Business {
                code: ErrorCode::ValidationFailed,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn expired_failures_unlock_and_ip_window_accepts_ten_then_resets() {
        let guard = LoginGuard::in_memory_at(config(), 5_000).unwrap();
        for _ in 0..3 {
            guard.record_login_failure("bob").await.unwrap();
        }
        guard.set_test_now(5_601);
        guard.ensure_account_not_locked("bob").await.unwrap();
        for _ in 0..10 {
            guard.check_ip_rate_limit(" 192.0.2.1 ").await.unwrap();
        }
        let Backend::InMemory(shared) = &guard.backend else {
            unreachable!()
        };
        assert_eq!(shared.lock().unwrap().ips["192.0.2.1"].expires_at, 5_661);
        assert!(matches!(
            guard.check_ip_rate_limit("192.0.2.1").await,
            Err(AppError::Business {
                code: ErrorCode::RateLimitExceeded,
                ..
            })
        ));
        guard.set_test_now(5_661);
        guard.check_ip_rate_limit("192.0.2.1").await.unwrap();
    }

    #[tokio::test]
    async fn exempt_ips_skip_counters_and_keep_account_lockouts() {
        let guard = LoginGuard::in_memory(LoginGuardConfig {
            ip_rate_limit: 1,
            ip_exempt_list: vec!["172.16.226.97".into(), "192.0.2.0/24".into()],
            ..config()
        })
        .unwrap();

        for _ in 0..3 {
            for ip in ["172.16.226.97", "::ffff:172.16.226.97", "192.0.2.42"] {
                guard.check_ip_rate_limit(ip).await.unwrap();
            }
            guard.record_login_failure(" Alice ").await.unwrap();
        }
        let Backend::InMemory(shared) = &guard.backend else {
            unreachable!()
        };
        assert!(shared.lock().unwrap().ips.is_empty());
        assert!(matches!(
            guard.ensure_account_not_locked("ALICE").await,
            Err(AppError::Business {
                code: ErrorCode::AuthAccountLocked,
                ..
            })
        ));
        for ip in ["172.16.226.98", "unknown"] {
            guard.check_ip_rate_limit(ip).await.unwrap();
            assert!(matches!(
                guard.check_ip_rate_limit(ip).await,
                Err(AppError::Business {
                    code: ErrorCode::RateLimitExceeded,
                    ..
                })
            ));
        }
        assert!(guard.check_ip_rate_limit(" \t").await.is_err());
    }

    #[tokio::test]
    async fn zero_config_and_empty_ip_are_rejected() {
        let mut invalid = config();
        invalid.max_fail_attempts = 0;
        assert!(invalid.validate().is_err());
        assert!(LoginGuard::in_memory(invalid).is_err());
        invalid = config();
        invalid.fail_window_secs = 0;
        assert!(invalid.validate().is_err());
        assert!(LoginGuard::in_memory(invalid).is_err());
        invalid = config();
        invalid.ip_rate_limit = 0;
        assert!(invalid.validate().is_err());
        assert!(LoginGuard::in_memory(invalid).is_err());
        invalid = config();
        invalid.ip_window_secs = 0;
        assert!(invalid.validate().is_err());
        assert!(LoginGuard::in_memory(invalid).is_err());
        let valid_config = config();
        assert!(valid_config.validate().is_ok());
        let valid = LoginGuard::in_memory(LoginGuardConfig::default()).unwrap();
        assert!(valid.check_ip_rate_limit("  ").await.is_err());
    }

    #[test]
    fn redis_key_namespaces_are_exact() {
        use rhenium_infra::cache::RedisKey;
        assert_eq!(
            RedisKey::LoginFailCount("alice").as_key(),
            "rhenium:auth:fail:alice"
        );
        assert_eq!(
            RedisKey::IpLoginSpeed("192.0.2.1").as_key(),
            "rhenium:auth:ip_speed:192.0.2.1"
        );
    }
}
