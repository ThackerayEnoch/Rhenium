use super::{
    generate_token, session_store_error, Backend, MemorySessions, OnlineSessionEntry,
    OnlineSessionPage, SessionStore,
};
use crate::AuthSession;
use redis::{aio::ConnectionManager, AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, NormalizedPage};
use rhenium_infra::cache::{CacheClient, RedisKey};

const CHUNK: usize = 256;
const LUA_SNAPSHOT_ONLINE_INDEX: &str = r#"
    redis.call('ZREMRANGEBYSCORE', KEYS[1], '-inf', ARGV[1])
    local n = redis.call('ZUNIONSTORE', KEYS[2], 1, KEYS[1])
    if n > 0 then
        redis.call('EXPIRE', KEYS[2], ARGV[2])
    else
        redis.call('DEL', KEYS[2])
    end
    return n
"#;

#[cfg(test)]
pub(super) type AfterFirstChunkFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = AppResult<()>> + Send>>;
#[cfg(test)]
type AfterFirstChunk<'a> = dyn Fn(String) -> AfterFirstChunkFuture + Sync + 'a;

pub fn is_privileged_online_session(roles: &[String]) -> bool {
    roles.iter().any(|code| !code.eq_ignore_ascii_case("user"))
}

impl SessionStore {
    pub fn token_ttl_secs(&self) -> i64 {
        self.config.token_ttl_secs as i64
    }

    pub async fn list_online_sessions(&self, page: NormalizedPage) -> AppResult<OnlineSessionPage> {
        let valid = match &self.backend {
            Backend::Redis(cache) => {
                redis_online_sessions(
                    cache,
                    self.now(),
                    #[cfg(test)]
                    None,
                )
                .await?
            }
            Backend::InMemory(shared) => {
                let mut memory = shared.lock().map_err(AppError::internal)?;
                memory_online_sessions(&mut memory, self.now())
            }
        };
        let total = valid.len() as u64;
        let online_admin_count = valid
            .iter()
            .filter(|entry| is_privileged_online_session(&entry.session.roles))
            .count() as u64;
        let items = valid
            .into_iter()
            .skip(page.offset as usize)
            .take(page.limit as usize)
            .collect();
        Ok(OnlineSessionPage {
            items,
            total,
            online_admin_count,
            token_ttl_secs: self.token_ttl_secs(),
        })
    }

    pub async fn count_online_sessions(&self) -> AppResult<usize> {
        let now = self.now();
        match &self.backend {
            Backend::Redis(cache) => {
                let key = RedisKey::OnlineTokenIndex.as_key();
                let mut conn = cache.redis_conn();
                let _: usize = conn
                    .zrembyscore(&key, "-inf", now)
                    .await
                    .map_err(|_| session_store_error())?;
                conn.zcard(key).await.map_err(|_| session_store_error())
            }
            Backend::InMemory(shared) => {
                let mut memory = shared.lock().map_err(AppError::internal)?;
                let MemorySessions { tokens, online, .. } = &mut *memory;
                online.retain(|token| tokens.get(token).is_some_and(|s| s.expires_at_unix > now));
                Ok(online.len())
            }
        }
    }
}

fn memory_online_sessions(memory: &mut MemorySessions, now: i64) -> Vec<OnlineSessionEntry> {
    let MemorySessions { tokens, online, .. } = memory;
    online.retain(|token| tokens.get(token).is_some_and(|s| s.expires_at_unix > now));
    let mut active: Vec<_> = online
        .iter()
        .filter_map(|token| tokens.get(token).map(|stored| (token, stored)))
        .collect();
    active.sort_by(|(a_token, a), (b_token, b)| {
        b.expires_at_unix
            .cmp(&a.expires_at_unix)
            .then_with(|| b_token.cmp(a_token))
    });
    active
        .into_iter()
        .map(|(_, stored)| entry(stored.session.session.clone(), stored.expires_at_unix, now))
        .collect()
}

fn entry(session: AuthSession, expires_at_unix: i64, now: i64) -> OnlineSessionEntry {
    OnlineSessionEntry {
        session,
        expires_at_unix,
        ttl_secs: expires_at_unix.saturating_sub(now).max(0),
    }
}

pub(super) async fn redis_online_sessions(
    cache: &CacheClient,
    now: i64,
    #[cfg(test)] after_first_chunk: Option<&AfterFirstChunk<'_>>,
) -> AppResult<Vec<OnlineSessionEntry>> {
    let mut conn = cache.redis_conn();
    for _ in 0..2 {
        let key = RedisKey::OnlineTokenSnapshot(&generate_token()).as_key();
        let count: redis::RedisResult<usize> = Script::new(LUA_SNAPSHOT_ONLINE_INDEX)
            .key(RedisKey::OnlineTokenIndex.as_key())
            .key(&key)
            .arg(now)
            .arg(RedisKey::ONLINE_TOKEN_SNAPSHOT_TTL_SECS)
            .invoke_async(&mut conn)
            .await;
        let result = match count {
            Ok(0) => return Ok(Vec::new()),
            Ok(count) => {
                read_snapshot(
                    &mut conn,
                    &key,
                    count,
                    now,
                    #[cfg(test)]
                    after_first_chunk,
                )
                .await
            }
            Err(_) => Err(session_store_error()),
        };
        let cleanup: redis::RedisResult<usize> = conn.del(&key).await;
        // The script sets a finite TTL even if the caller is cancelled before cleanup.
        let complete = result?;
        cleanup.map_err(|_| session_store_error())?;
        if let Some(valid) = complete {
            return Ok(valid);
        }
    }
    Err(AppError::internal(
        "online session snapshot became incomplete",
    ))
}

async fn read_snapshot(
    conn: &mut ConnectionManager,
    key: &str,
    count: usize,
    now: i64,
    #[cfg(test)] after_first_chunk: Option<&AfterFirstChunk<'_>>,
) -> AppResult<Option<Vec<OnlineSessionEntry>>> {
    let mut valid = Vec::new();
    for offset in (0..count).step_by(CHUNK) {
        let expected = (count - offset).min(CHUNK);
        let entries: Vec<(String, i64)> = redis::cmd("ZREVRANGE")
            .arg(key)
            .arg(offset)
            .arg(offset + expected - 1)
            .arg("WITHSCORES")
            .query_async(conn)
            .await
            .map_err(|_| session_store_error())?;
        if entries.len() != expected {
            return Ok(None);
        }
        let keys: Vec<_> = entries
            .iter()
            .map(|(token, _)| RedisKey::LoginToken(token).as_key())
            .collect();
        let payloads: Vec<Option<Vec<u8>>> = redis::cmd("MGET")
            .arg(&keys)
            .query_async(conn)
            .await
            .map_err(|_| session_store_error())?;
        for ((_, expiry), raw) in entries.into_iter().zip(payloads) {
            match raw.as_deref().map(serde_json::from_slice).transpose() {
                Ok(Some(session)) => valid.push(entry(session, expiry, now)),
                Ok(None) => (),
                Err(_) => tracing::warn!("Skipping corrupt online session"),
            }
        }
        #[cfg(test)]
        if offset == 0 {
            if let Some(after_first_chunk) = after_first_chunk {
                after_first_chunk(key.to_owned()).await?;
            }
        }
    }
    Ok(Some(valid))
}
