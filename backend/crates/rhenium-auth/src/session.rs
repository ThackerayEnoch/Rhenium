use crate::AuthSession;
use base64::Engine;
use rand::{rngs::OsRng, RngCore};
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, NormalizedPage, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::config::SessionConfig;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedSession {
    pub token: String,
    pub expires_at_unix: i64,
}

#[derive(Debug, Clone)]
pub struct OnlineSessionEntry {
    pub session: AuthSession,
    pub expires_at_unix: i64,
    pub ttl_secs: i64,
}

#[derive(Debug, Clone)]
pub struct OnlineSessionPage {
    pub items: Vec<OnlineSessionEntry>,
    pub total: u64,
}

#[derive(Clone)]
pub struct SessionStore {
    backend: Backend,
    config: SessionConfig,
    #[cfg(test)]
    test_now: Option<Arc<std::sync::atomic::AtomicI64>>,
    #[cfg(test)]
    corrupt_tokens: Arc<Mutex<HashSet<String>>>,
}

#[derive(Clone)]
enum Backend {
    Redis(Box<CacheClient>),
    InMemory(Arc<Mutex<MemorySessions>>),
}

#[derive(Default)]
struct MemorySessions {
    tokens: HashMap<String, MemorySession>,
    users: HashMap<UserId, String>,
    online: HashSet<String>,
}

struct MemorySession {
    session: AuthSession,
    expires_at_unix: i64,
}

impl SessionStore {
    pub fn new(cache: CacheClient) -> Self {
        Self {
            backend: Backend::Redis(Box::new(cache)),
            config: SessionConfig::default(),
            #[cfg(test)]
            test_now: None,
            #[cfg(test)]
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(MemorySessions::default()))),
            config: SessionConfig::default(),
            #[cfg(test)]
            test_now: None,
            #[cfg(test)]
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn with_config(cache: CacheClient, config: SessionConfig) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            backend: Backend::Redis(Box::new(cache)),
            config,
            #[cfg(test)]
            test_now: None,
            #[cfg(test)]
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    pub fn in_memory_with_config(config: SessionConfig) -> AppResult<Self> {
        config.validate()?;
        Ok(Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(MemorySessions::default()))),
            config,
            #[cfg(test)]
            test_now: None,
            #[cfg(test)]
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    #[cfg(test)]
    pub(crate) fn in_memory_at(now: i64) -> Self {
        Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(MemorySessions::default()))),
            config: SessionConfig::default(),
            test_now: Some(Arc::new(std::sync::atomic::AtomicI64::new(now))),
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    #[cfg(test)]
    pub(crate) fn set_test_now(&self, now: i64) {
        if let Some(clock) = &self.test_now {
            clock.store(now, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[cfg(test)]
    pub(crate) fn mark_corrupt_for_test(&self, token: &str) {
        if let Ok(mut tokens) = self.corrupt_tokens.lock() {
            tokens.insert(token.to_owned());
        }
    }

    #[cfg(test)]
    pub(crate) fn expires_at_for_test(&self, token: &str) -> Option<i64> {
        match &self.backend {
            Backend::InMemory(shared) => shared
                .lock()
                .ok()?
                .tokens
                .get(token)
                .map(|stored| stored.expires_at_unix),
            Backend::Redis(_) => None,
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

    pub async fn issue_session(&self, session: &AuthSession) -> AppResult<IssuedSession> {
        let token = generate_token();
        let expires_at_unix = self.now().saturating_add(self.config.token_ttl_secs as i64);
        match &self.backend {
            Backend::Redis(cache) => {
                const LUA_ISSUE: &str = r#"
                    local old = redis.call('GET', KEYS[2])
                    if old then
                        redis.call('DEL', ARGV[5] .. old)
                        redis.call('ZREM', KEYS[3], old)
                    end
                    redis.call('SET', KEYS[1], ARGV[1], 'EX', ARGV[2])
                    redis.call('SET', KEYS[2], ARGV[3], 'EX', ARGV[2])
                    redis.call('ZADD', KEYS[3], ARGV[4], ARGV[3])
                    return 1
                "#;
                let payload = serde_json::to_string(&session).map_err(AppError::internal)?;
                let _: i32 = Script::new(LUA_ISSUE)
                    .key(RedisKey::LoginToken(&token).as_key())
                    .key(RedisKey::LoginUser(session.user_id).as_key())
                    .key(RedisKey::OnlineTokenIndex.as_key())
                    .arg(payload)
                    .arg(self.config.token_ttl_secs as i64)
                    .arg(&token)
                    .arg(expires_at_unix)
                    // Redis is deployed as a single node, so KEYS contains only real keys.
                    .arg(RedisKey::LoginToken("").as_key())
                    .invoke_async(&mut cache.redis_conn())
                    .await
                    .map_err(|_| session_store_error())?;
            }
            Backend::InMemory(shared) => {
                let mut memory = shared.lock().map_err(AppError::internal)?;
                if let Some(old) = memory.users.remove(&session.user_id) {
                    memory.tokens.remove(&old);
                    memory.online.remove(&old);
                }
                memory.users.insert(session.user_id, token.clone());
                memory.online.insert(token.clone());
                memory.tokens.insert(
                    token.clone(),
                    MemorySession {
                        session: session.clone(),
                        expires_at_unix,
                    },
                );
            }
        }
        Ok(IssuedSession {
            token,
            expires_at_unix,
        })
    }

    pub async fn get_session(&self, token: &str) -> AppResult<Option<AuthSession>> {
        if token.is_empty() {
            return Ok(None);
        }
        match &self.backend {
            Backend::Redis(cache) => {
                let raw: Option<String> = cache
                    .redis_conn()
                    .get(RedisKey::LoginToken(token).as_key())
                    .await
                    .map_err(|_| session_store_error())?;
                raw.map(|value| serde_json::from_str(&value).map_err(AppError::internal))
                    .transpose()
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let memory = shared.lock().map_err(AppError::internal)?;
                Ok(memory.tokens.get(token).and_then(|stored| {
                    (stored.expires_at_unix > now).then(|| stored.session.clone())
                }))
            }
        }
    }

    pub async fn get_and_renew(&self, token: &str) -> AppResult<Option<AuthSession>> {
        if token.is_empty() {
            return Ok(None);
        }
        #[cfg(test)]
        if self
            .corrupt_tokens
            .lock()
            .map_err(AppError::internal)?
            .contains(token)
        {
            return Err(AppError::internal("invalid cached session payload"));
        }
        match &self.backend {
            Backend::Redis(cache) => {
                let session = self.get_session(token).await?;
                let Some(session) = session else {
                    return Ok(None);
                };
                const LUA_RENEW: &str = r#"
                    local token_key = KEYS[1]
                    local raw = redis.call('GET', token_key)
                    if not raw then return false end
                    local ttl = redis.call('TTL', token_key)
                    if ttl <= 0 then return false end
                    if ttl <= tonumber(ARGV[2]) then
                        redis.call('EXPIRE', token_key, ARGV[3])
                        if redis.call('GET', KEYS[2]) == ARGV[1] then
                            redis.call('EXPIRE', KEYS[2], ARGV[3])
                        end
                        redis.call('ZADD', KEYS[3], tonumber(ARGV[4]) + tonumber(ARGV[3]), ARGV[1])
                    end
                    return raw
                "#;
                let raw: Option<String> = Script::new(LUA_RENEW)
                    .key(RedisKey::LoginToken(token).as_key())
                    .key(RedisKey::LoginUser(session.user_id).as_key())
                    .key(RedisKey::OnlineTokenIndex.as_key())
                    .arg(token)
                    .arg(self.config.renew_threshold_secs as i64)
                    .arg(self.config.token_ttl_secs as i64)
                    .arg(self.now())
                    .invoke_async(&mut cache.redis_conn())
                    .await
                    .map_err(|_| session_store_error())?;
                raw.map(|value| serde_json::from_str(&value).map_err(AppError::internal))
                    .transpose()
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let mut memory = shared.lock().map_err(AppError::internal)?;
                let Some(stored) = memory.tokens.get(token) else {
                    return Ok(None);
                };
                if stored.expires_at_unix <= now {
                    return Ok(None);
                }
                let stored = memory
                    .tokens
                    .get_mut(token)
                    .ok_or_else(|| AppError::internal("session disappeared"))?;
                if stored.expires_at_unix - now <= self.config.renew_threshold_secs as i64 {
                    stored.expires_at_unix = now.saturating_add(self.config.token_ttl_secs as i64);
                }
                Ok(Some(stored.session.clone()))
            }
        }
    }

    pub async fn logout(&self, token: &str) -> AppResult<()> {
        if token.is_empty() {
            return Ok(());
        }
        match &self.backend {
            Backend::Redis(cache) => {
                const LUA_LOGOUT_SESSION: &str = r#"
                    local raw = redis.call('GET', KEYS[1])
                    redis.call('DEL', KEYS[1])
                    redis.call('ZREM', KEYS[2], ARGV[1])
                    if raw then
                        local ok, session = pcall(cjson.decode, raw)
                        if ok and type(session) == 'table' and session.user_id ~= nil then
                            local user_key = ARGV[2] .. tostring(session.user_id)
                            if redis.call('GET', user_key) == ARGV[1] then
                                redis.call('DEL', user_key)
                            end
                        end
                    end
                    return 1
                "#;
                let _: i32 = Script::new(LUA_LOGOUT_SESSION)
                    .key(RedisKey::LoginToken(token).as_key())
                    .key(RedisKey::OnlineTokenIndex.as_key())
                    .arg(token)
                    // Redis is deployed as a single node, so KEYS contains only real keys.
                    .arg(login_user_key_prefix()?)
                    .invoke_async(&mut cache.redis_conn())
                    .await
                    .map_err(|_| session_store_error())?;
            }
            Backend::InMemory(shared) => {
                let mut memory = shared.lock().map_err(AppError::internal)?;
                if let Some(stored) = memory.tokens.remove(token) {
                    if memory
                        .users
                        .get(&stored.session.user_id)
                        .map(String::as_str)
                        == Some(token)
                    {
                        memory.users.remove(&stored.session.user_id);
                    }
                }
                memory.online.remove(token);
                #[cfg(test)]
                self.corrupt_tokens
                    .lock()
                    .map_err(AppError::internal)?
                    .remove(token);
            }
        }
        Ok(())
    }

    pub async fn revoke_user_sessions(&self, user_id: UserId) -> AppResult<bool> {
        match &self.backend {
            Backend::Redis(cache) => {
                const LUA_REVOKE: &str = r#"
                    local token = redis.call('GET', KEYS[1])
                    if not token then return 0 end
                    redis.call('DEL', ARGV[1] .. token)
                    redis.call('DEL', KEYS[1])
                    redis.call('ZREM', KEYS[2], token)
                    return 1
                "#;
                let removed: i32 = Script::new(LUA_REVOKE)
                    .key(RedisKey::LoginUser(user_id).as_key())
                    .key(RedisKey::OnlineTokenIndex.as_key())
                    // Redis is deployed as a single node, so KEYS contains only real keys.
                    .arg(RedisKey::LoginToken("").as_key())
                    .invoke_async(&mut cache.redis_conn())
                    .await
                    .map_err(|_| session_store_error())?;
                Ok(removed == 1)
            }
            Backend::InMemory(shared) => {
                let mut memory = shared.lock().map_err(AppError::internal)?;
                let Some(token) = memory.users.remove(&user_id) else {
                    return Ok(false);
                };
                memory.tokens.remove(&token);
                memory.online.remove(&token);
                Ok(true)
            }
        }
    }

    pub async fn update_session_keep_ttl(
        &self,
        token: &str,
        session: &AuthSession,
    ) -> AppResult<bool> {
        if token.is_empty() {
            return Ok(false);
        }
        match &self.backend {
            Backend::Redis(cache) => {
                let key = RedisKey::LoginToken(token).as_key();
                let payload = serde_json::to_string(&session).map_err(AppError::internal)?;
                let updated: Option<String> = redis::cmd("SET")
                    .arg(key)
                    .arg(payload)
                    .arg("XX")
                    .arg("KEEPTTL")
                    .query_async(&mut cache.redis_conn())
                    .await
                    .map_err(|_| session_store_error())?;
                Ok(updated.as_deref() == Some("OK"))
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let mut memory = shared.lock().map_err(AppError::internal)?;
                let Some(existing) = memory.tokens.get_mut(token) else {
                    return Ok(false);
                };
                if existing.expires_at_unix <= now {
                    return Ok(false);
                }
                existing.session = session.clone();
                Ok(true)
            }
        }
    }

    pub async fn list_online_sessions(&self, page: NormalizedPage) -> AppResult<OnlineSessionPage> {
        let now = self.now();
        match &self.backend {
            Backend::Redis(cache) => {
                let key = RedisKey::OnlineTokenIndex.as_key();
                let mut conn = cache.redis_conn();
                let _: usize = conn
                    .zrembyscore(&key, "-inf", now)
                    .await
                    .map_err(|_| session_store_error())?;
                let total: u64 = conn.zcard(&key).await.map_err(|_| session_store_error())?;
                let entries: Vec<(String, i64)> = redis::cmd("ZREVRANGE")
                    .arg(&key)
                    .arg(page.offset)
                    .arg(page.offset + page.limit - 1)
                    .arg("WITHSCORES")
                    .query_async(&mut conn)
                    .await
                    .map_err(|_| session_store_error())?;
                if entries.is_empty() {
                    return Ok(OnlineSessionPage {
                        items: Vec::new(),
                        total,
                    });
                }
                let keys: Vec<String> = entries
                    .iter()
                    .map(|(token, _)| RedisKey::LoginToken(token).as_key())
                    .collect();
                let payloads: Vec<Option<String>> = redis::cmd("MGET")
                    .arg(&keys)
                    .query_async(&mut conn)
                    .await
                    .map_err(|_| session_store_error())?;
                let items = entries
                    .into_iter()
                    .zip(payloads)
                    .filter_map(|((_, expiry), raw)| {
                        let Some(raw) = raw else {
                            tracing::warn!("Skipping vanished online session");
                            return None;
                        };
                        match serde_json::from_str(&raw) {
                            Ok(session) => Some(OnlineSessionEntry {
                                session,
                                expires_at_unix: expiry,
                                ttl_secs: (expiry - now).max(0),
                            }),
                            Err(_) => {
                                tracing::warn!("Skipping corrupt online session");
                                None
                            }
                        }
                    })
                    .collect();
                Ok(OnlineSessionPage { items, total })
            }
            Backend::InMemory(shared) => {
                let mut memory = shared.lock().map_err(AppError::internal)?;
                let mut active: Vec<_> = memory
                    .tokens
                    .iter()
                    .filter(|(_, stored)| stored.expires_at_unix > now)
                    .map(|(token, stored)| {
                        (
                            token.clone(),
                            OnlineSessionEntry {
                                session: stored.session.clone(),
                                expires_at_unix: stored.expires_at_unix,
                                ttl_secs: (stored.expires_at_unix - now).max(0),
                            },
                        )
                    })
                    .collect();
                let valid: HashSet<_> = active.iter().map(|(token, _)| token.clone()).collect();
                memory.online.retain(|token| valid.contains(token));
                active.sort_by(|(a_token, a), (b_token, b)| {
                    b.expires_at_unix
                        .cmp(&a.expires_at_unix)
                        .then_with(|| a_token.cmp(b_token))
                });
                let total = active.len() as u64;
                let items = active
                    .into_iter()
                    .skip(page.offset as usize)
                    .take(page.limit as usize)
                    .map(|(_, item)| item)
                    .collect();
                Ok(OnlineSessionPage { items, total })
            }
        }
    }

    pub async fn count_online_sessions(&self) -> AppResult<usize> {
        match &self.backend {
            Backend::Redis(cache) => {
                let now = self.now();
                let key = RedisKey::OnlineTokenIndex.as_key();
                let mut conn = cache.redis_conn();
                let _: usize = conn
                    .zrembyscore(&key, "-inf", now)
                    .await
                    .map_err(|_| session_store_error())?;
                let count: usize = conn.zcard(key).await.map_err(|_| session_store_error())?;
                Ok(count)
            }
            Backend::InMemory(shared) => {
                let now = self.now();
                let mut memory = shared.lock().map_err(AppError::internal)?;
                let valid_tokens: HashSet<String> = memory
                    .tokens
                    .iter()
                    .filter(|(_, stored)| stored.expires_at_unix > now)
                    .map(|(token, _)| token.clone())
                    .collect();
                memory.online.retain(|token| valid_tokens.contains(token));
                Ok(memory.online.len())
            }
        }
    }
}

impl From<CacheClient> for SessionStore {
    fn from(cache: CacheClient) -> Self {
        Self::new(cache)
    }
}

fn generate_token() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn session_store_error() -> AppError {
    AppError::internal("session store operation failed")
}

fn login_user_key_prefix() -> AppResult<String> {
    let sample_user_id = UserId::new(1)
        .ok_or_else(|| AppError::internal("could not construct login user key prefix"))?;
    RedisKey::LoginUser(sample_user_id)
        .as_key()
        .strip_suffix('1')
        .map(str::to_owned)
        .ok_or_else(|| AppError::internal("could not derive login user key prefix"))
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
