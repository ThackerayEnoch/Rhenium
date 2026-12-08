use crate::AuthSession;
use base64::Engine;
use rand::{rngs::OsRng, RngCore};
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const SESSION_TTL: i64 = RedisKey::TOKEN_TTL_SECS as i64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedSession {
    pub token: String,
    pub expires_at_unix: i64,
}

#[derive(Clone)]
pub struct SessionStore {
    backend: Backend,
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
            #[cfg(test)]
            test_now: None,
            #[cfg(test)]
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(MemorySessions::default()))),
            #[cfg(test)]
            test_now: None,
            #[cfg(test)]
            corrupt_tokens: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    #[cfg(test)]
    pub(crate) fn in_memory_at(now: i64) -> Self {
        Self {
            backend: Backend::InMemory(Arc::new(Mutex::new(MemorySessions::default()))),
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
        let expires_at_unix = self.now().saturating_add(SESSION_TTL);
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
                    .arg(SESSION_TTL)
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
                    if ttl < tonumber(ARGV[2]) then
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
                    .arg(RedisKey::TOKEN_RENEW_THRESHOLD_SECS)
                    .arg(SESSION_TTL)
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
                if stored.expires_at_unix - now < RedisKey::TOKEN_RENEW_THRESHOLD_SECS {
                    stored.expires_at_unix = now.saturating_add(SESSION_TTL);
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
mod tests {
    use super::{login_user_key_prefix, AuthSession, Backend, SessionStore, SESSION_TTL};
    use rhenium_core::UserId;

    fn session(id: i64, username: &str) -> AuthSession {
        AuthSession {
            user_id: UserId::new(id).expect("valid user id"),
            username: username.to_owned(),
            roles: vec!["user".to_owned()],
            perms: vec![],
        }
    }

    #[tokio::test]
    async fn tokens_are_url_safe_distinct_and_single_login_evicts_old_index_entry() {
        let store = SessionStore::in_memory_at(10_000);
        let first = store.issue_session(&session(7, "old")).await.unwrap();
        let second = store.issue_session(&session(7, "new")).await.unwrap();
        assert_eq!(first.token.len(), 43);
        assert!(first
            .token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')));
        assert_ne!(first.token, second.token);
        assert!(store.get_session(&first.token).await.unwrap().is_none());
        assert_eq!(
            store
                .get_session(&second.token)
                .await
                .unwrap()
                .unwrap()
                .username,
            "new"
        );
        assert_eq!(store.count_online_sessions().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn renewal_obeys_strict_threshold_and_expiration() {
        let store = SessionStore::in_memory_at(1_000);
        let issued = store.issue_session(&session(1, "user")).await.unwrap();
        store.set_test_now(issued.expires_at_unix - 1800);
        assert!(store.get_and_renew(&issued.token).await.unwrap().is_some());
        let Backend::InMemory(shared) = &store.backend else {
            unreachable!()
        };
        assert_eq!(
            shared.lock().unwrap().tokens[&issued.token].expires_at_unix,
            issued.expires_at_unix
        );
        store.set_test_now(issued.expires_at_unix - 1799);
        store.get_and_renew(&issued.token).await.unwrap().unwrap();
        let renewed = shared.lock().unwrap().tokens[&issued.token].expires_at_unix;
        assert_eq!(renewed, issued.expires_at_unix - 1799 + SESSION_TTL);
        store.set_test_now(renewed + 1);
        assert!(store.get_session(&issued.token).await.unwrap().is_none());
        assert!(store.get_and_renew(&issued.token).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn logout_revoke_and_stale_token_cleanup_are_safe() {
        let store = SessionStore::in_memory();
        let first = store.issue_session(&session(1, "one")).await.unwrap();
        let current = store.issue_session(&session(1, "two")).await.unwrap();
        store.logout(&first.token).await.unwrap();
        assert_eq!(
            store
                .get_session(&current.token)
                .await
                .unwrap()
                .unwrap()
                .username,
            "two"
        );
        store.logout(&current.token).await.unwrap();
        assert!(store.get_session(&current.token).await.unwrap().is_none());
        assert_eq!(store.count_online_sessions().await.unwrap(), 0);

        let active = store.issue_session(&session(1, "active")).await.unwrap();
        assert!(store
            .revoke_user_sessions(UserId::new(1).unwrap())
            .await
            .unwrap());
        assert!(!store
            .revoke_user_sessions(UserId::new(1).unwrap())
            .await
            .unwrap());
        assert!(store.get_session(&active.token).await.unwrap().is_none());
        assert_eq!(store.count_online_sessions().await.unwrap(), 0);
        store.logout(&active.token).await.unwrap();
        assert!(store.get_session(&active.token).await.unwrap().is_none());
        assert_eq!(store.count_online_sessions().await.unwrap(), 0);
        assert!(store.get_session("").await.unwrap().is_none());
        assert!(store.get_and_renew("").await.unwrap().is_none());
        store.logout("").await.unwrap();
    }

    #[tokio::test]
    async fn keep_ttl_update_changes_payload_and_rejects_missing_or_expired() {
        let store = SessionStore::in_memory_at(20_000);
        let issued = store.issue_session(&session(1, "before")).await.unwrap();
        assert!(store
            .update_session_keep_ttl(&issued.token, &session(1, "after"))
            .await
            .unwrap());
        assert_eq!(
            store
                .get_session(&issued.token)
                .await
                .unwrap()
                .unwrap()
                .username,
            "after"
        );
        let Backend::InMemory(shared) = &store.backend else {
            unreachable!()
        };
        assert_eq!(
            shared.lock().unwrap().tokens[&issued.token].expires_at_unix,
            issued.expires_at_unix
        );
        assert!(!store
            .update_session_keep_ttl("missing", &session(1, "x"))
            .await
            .unwrap());
        store.set_test_now(issued.expires_at_unix + 1);
        assert!(!store
            .update_session_keep_ttl(&issued.token, &session(1, "expired"))
            .await
            .unwrap());
        assert_eq!(store.count_online_sessions().await.unwrap(), 0);
    }

    #[test]
    fn redis_key_namespaces_remain_stable() {
        use rhenium_infra::cache::RedisKey;
        let user = UserId::new(42).unwrap();
        assert_eq!(login_user_key_prefix().unwrap(), "rhenium:auth:user:");
        assert_eq!(RedisKey::LoginToken("").as_key(), "rhenium:auth:token:");
        assert_eq!(
            RedisKey::LoginToken("abc").as_key(),
            "rhenium:auth:token:abc"
        );
        assert_eq!(RedisKey::LoginUser(user).as_key(), "rhenium:auth:user:42");
        assert_eq!(
            RedisKey::OnlineTokenIndex.as_key(),
            "rhenium:auth:online_tokens"
        );
    }
}
