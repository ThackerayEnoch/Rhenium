use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Default)]
pub struct CacheMetrics {
    hits: AtomicU64,
    misses: AtomicU64,
    business_loader_calls: AtomicU64,
    entry_authz_loader_calls: AtomicU64,
    resource_authz_loader_calls: AtomicU64,
    authoritative_epoch_queries: AtomicU64,
    lock_waits: AtomicU64,
    lock_timeouts: AtomicU64,
    renew_failures: AtomicU64,
    stale_publish_rejections: AtomicU64,
    redis_errors: AtomicU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheMetricsSnapshot {
    pub hits: u64,
    pub misses: u64,
    pub business_loader_calls: u64,
    pub entry_authz_loader_calls: u64,
    pub resource_authz_loader_calls: u64,
    pub authoritative_epoch_queries: u64,
    pub lock_waits: u64,
    pub lock_timeouts: u64,
    pub renew_failures: u64,
    pub stale_publish_rejections: u64,
    pub redis_errors: u64,
}

impl CacheMetrics {
    pub(super) fn record_redis_error(&self, cache_tag: &str, op: &str, reason: &str) {
        self.redis_errors.fetch_add(1, Ordering::Relaxed);
        // Callers supply a fixed reason or the Redis error category, never its details.
        tracing::warn!(target: "rhenium_cache", cache_tag, op, reason, "Redis cache operation failed");
    }

    pub fn snapshot(&self) -> CacheMetricsSnapshot {
        CacheMetricsSnapshot {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            business_loader_calls: self.business_loader_calls.load(Ordering::Relaxed),
            entry_authz_loader_calls: self.entry_authz_loader_calls.load(Ordering::Relaxed),
            resource_authz_loader_calls: self.resource_authz_loader_calls.load(Ordering::Relaxed),
            authoritative_epoch_queries: self.authoritative_epoch_queries.load(Ordering::Relaxed),
            lock_waits: self.lock_waits.load(Ordering::Relaxed),
            lock_timeouts: self.lock_timeouts.load(Ordering::Relaxed),
            renew_failures: self.renew_failures.load(Ordering::Relaxed),
            stale_publish_rejections: self.stale_publish_rejections.load(Ordering::Relaxed),
            redis_errors: self.redis_errors.load(Ordering::Relaxed),
        }
    }

    pub(super) fn count(&self, counter: CacheCounter, cache_tag: &str) {
        macro_rules! event {
            ($field:ident, $level:ident) => {{
                tracing::$level!(target: "rhenium_cache", cache_tag, $field = 1);
                &self.$field
            }};
        }
        let target = match counter {
            CacheCounter::Hit => &self.hits,
            CacheCounter::Miss => &self.misses,
            CacheCounter::BusinessLoaderCall => event!(business_loader_calls, info),
            CacheCounter::EntryAuthzLoaderCall => event!(entry_authz_loader_calls, info),
            CacheCounter::ResourceAuthzLoaderCall => event!(resource_authz_loader_calls, info),
            CacheCounter::AuthoritativeEpochQuery => event!(authoritative_epoch_queries, info),
            CacheCounter::LockWait => event!(lock_waits, info),
            CacheCounter::LockTimeout => event!(lock_timeouts, warn),
            CacheCounter::RenewFailure => event!(renew_failures, warn),
            CacheCounter::StalePublishRejection => event!(stale_publish_rejections, warn),
        };
        target.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy)]
pub(super) enum CacheCounter {
    Hit,
    Miss,
    BusinessLoaderCall,
    EntryAuthzLoaderCall,
    ResourceAuthzLoaderCall,
    AuthoritativeEpochQuery,
    LockWait,
    LockTimeout,
    RenewFailure,
    StalePublishRejection,
}
