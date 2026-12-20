use super::{
    locked::{now_ms, CacheEntry, CacheEnvelope},
    locked_versioned::CacheLoadSpec,
};

/// Absolute timestamps of a loaded snapshot, shared across processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheWindow {
    pub published_at_ms: i64,
    pub valid_until_ms: i64,
}

impl CacheWindow {
    pub(super) fn from_envelope<T>(envelope: &CacheEnvelope<T>) -> Option<Self> {
        Some(Self {
            published_at_ms: envelope.published_at_ms,
            valid_until_ms: envelope.valid_until_ms?,
        })
    }
}

pub(super) enum CacheLifetime {
    Fixed(u64),
    Windowed(u64),
}

impl CacheLifetime {
    pub(super) fn ttl_ms(&self) -> u64 {
        match *self {
            Self::Fixed(ttl_ms) | Self::Windowed(ttl_ms) => ttl_ms,
        }
    }
}

impl CacheLoadSpec<'_> {
    pub(super) fn window_deadline(&self, published_at_ms: i64) -> i64 {
        published_at_ms.saturating_add(i64::try_from(self.ttl_ms).unwrap_or(i64::MAX))
    }
}

pub(super) fn local_envelope<T>(spec: &CacheLoadSpec<'_>, value: Option<T>) -> CacheEnvelope<T> {
    let published_at_ms = now_ms();
    let valid_until_ms = if spec.windowed {
        Some(spec.window_deadline(published_at_ms))
    } else {
        spec.valid_until_ms
    };
    CacheEnvelope {
        schema_ver: 1,
        epoch_tuple: spec.epoch_tuple.to_owned(),
        published_at_ms,
        valid_until_ms,
        entry: value.map_or(CacheEntry::NotFound, CacheEntry::Found),
    }
}
