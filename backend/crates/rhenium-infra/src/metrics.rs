use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct ApiMetrics {
    inner: Arc<MetricsInner>,
}

struct MinuteSlot {
    requests: AtomicU64,
    errors_5xx: AtomicU64,
    timeouts: AtomicU64,
}

struct MetricsInner {
    started_at: Instant,
    total_requests: AtomicU64,
    status_2xx: AtomicU64,
    status_4xx: AtomicU64,
    status_5xx: AtomicU64,
    timeouts: AtomicU64,
    latency_lt_50ms: AtomicU64,
    latency_lt_200ms: AtomicU64,
    latency_lt_1000ms: AtomicU64,
    latency_ge_1000ms: AtomicU64,
    slots: [MinuteSlot; 5],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ApiMetricsSnapshot {
    pub uptime_secs: u64,
    pub total_requests: u64,
    pub status_2xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
    pub timeouts: u64,
    pub requests_5m: u64,
    pub errors_5xx_5m: u64,
    pub timeouts_5m: u64,
    pub latency_buckets: [u64; 4],
}

impl Default for ApiMetrics {
    fn default() -> Self {
        Self::new()
    }
}

impl ApiMetrics {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(MetricsInner {
                started_at: Instant::now(),
                total_requests: AtomicU64::new(0),
                status_2xx: AtomicU64::new(0),
                status_4xx: AtomicU64::new(0),
                status_5xx: AtomicU64::new(0),
                timeouts: AtomicU64::new(0),
                latency_lt_50ms: AtomicU64::new(0),
                latency_lt_200ms: AtomicU64::new(0),
                latency_lt_1000ms: AtomicU64::new(0),
                latency_ge_1000ms: AtomicU64::new(0),
                slots: std::array::from_fn(|_| MinuteSlot {
                    requests: AtomicU64::new(0),
                    errors_5xx: AtomicU64::new(0),
                    timeouts: AtomicU64::new(0),
                }),
            }),
        }
    }

    pub fn record(&self, status_code: u16, elapsed: Duration, timed_out: bool) {
        let i = &self.inner;
        i.total_requests.fetch_add(1, Ordering::Relaxed);
        match status_code {
            200..=299 => {
                i.status_2xx.fetch_add(1, Ordering::Relaxed);
            }
            400..=499 => {
                i.status_4xx.fetch_add(1, Ordering::Relaxed);
            }
            500..=599 => {
                i.status_5xx.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
        if timed_out {
            i.timeouts.fetch_add(1, Ordering::Relaxed);
        }
        match elapsed {
            d if d < Duration::from_millis(50) => {
                i.latency_lt_50ms.fetch_add(1, Ordering::Relaxed);
            }
            d if d < Duration::from_millis(200) => {
                i.latency_lt_200ms.fetch_add(1, Ordering::Relaxed);
            }
            d if d < Duration::from_secs(1) => {
                i.latency_lt_1000ms.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                i.latency_ge_1000ms.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.record_minute(self.minute_epoch(), status_code, timed_out);
    }

    fn record_minute(&self, epoch: u64, status_code: u16, timed_out: bool) {
        let i = &self.inner;
        let slot = &i.slots[(epoch % 5) as usize];
        increment_minute(&slot.requests, epoch);
        if (500..=599).contains(&status_code) {
            increment_minute(&slot.errors_5xx, epoch);
        }
        if timed_out {
            increment_minute(&slot.timeouts, epoch);
        }
    }

    fn minute_epoch(&self) -> u64 {
        self.inner.started_at.elapsed().as_secs() / 60 + 1
    }

    pub fn snapshot(&self) -> ApiMetricsSnapshot {
        let now = self.minute_epoch();
        let mut rolling = (0, 0, 0);
        for slot in &self.inner.slots {
            rolling.0 += minute_count(&slot.requests, now);
            rolling.1 += minute_count(&slot.errors_5xx, now);
            rolling.2 += minute_count(&slot.timeouts, now);
        }
        ApiMetricsSnapshot {
            uptime_secs: self.inner.started_at.elapsed().as_secs(),
            total_requests: self.inner.total_requests.load(Ordering::Relaxed),
            status_2xx: self.inner.status_2xx.load(Ordering::Relaxed),
            status_4xx: self.inner.status_4xx.load(Ordering::Relaxed),
            status_5xx: self.inner.status_5xx.load(Ordering::Relaxed),
            timeouts: self.inner.timeouts.load(Ordering::Relaxed),
            requests_5m: rolling.0,
            errors_5xx_5m: rolling.1,
            timeouts_5m: rolling.2,
            latency_buckets: [
                self.inner.latency_lt_50ms.load(Ordering::Relaxed),
                self.inner.latency_lt_200ms.load(Ordering::Relaxed),
                self.inner.latency_lt_1000ms.load(Ordering::Relaxed),
                self.inner.latency_ge_1000ms.load(Ordering::Relaxed),
            ],
        }
    }
}

// Epoch and count share one atomic word so rollover cannot erase a concurrent write.
const COUNT_BITS: u32 = 32;
const COUNT_MASK: u64 = u32::MAX as u64;

fn increment_minute(counter: &AtomicU64, epoch: u64) {
    let mut previous = counter.load(Ordering::Relaxed);
    loop {
        let previous_epoch = previous >> COUNT_BITS;
        if previous_epoch > epoch {
            return;
        }
        let count = if previous_epoch == epoch {
            previous & COUNT_MASK
        } else {
            0
        };
        let next = (epoch << COUNT_BITS) | count.saturating_add(1).min(COUNT_MASK);
        match counter.compare_exchange_weak(previous, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(actual) => previous = actual,
        }
    }
}

fn minute_count(counter: &AtomicU64, now: u64) -> u64 {
    let value = counter.load(Ordering::Relaxed);
    let epoch = value >> COUNT_BITS;
    if epoch <= now && now - epoch < 5 {
        value & COUNT_MASK
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monotonic_minute_epoch_starts_at_one_and_expires_old_slots() {
        let metrics = ApiMetrics::new();
        assert_eq!(metrics.minute_epoch(), 1);
        metrics.record_minute(1, 503, true);
        let slot = &metrics.inner.slots[1];
        assert_eq!(minute_count(&slot.requests, 5), 1);
        assert_eq!(minute_count(&slot.errors_5xx, 5), 1);
        assert_eq!(minute_count(&slot.timeouts, 5), 1);
        assert_eq!(minute_count(&slot.requests, 6), 0);
        metrics.record_minute(6, 200, false);
        assert_eq!(minute_count(&slot.requests, 6), 1);
        assert_eq!(minute_count(&slot.errors_5xx, 6), 0);
        assert_eq!(minute_count(&slot.timeouts, 6), 0);
    }

    #[test]
    fn records_cumulative_and_bucket_metrics() {
        let metrics = ApiMetrics::new();
        metrics.record(200, Duration::from_millis(10), false);
        metrics.record(500, Duration::from_secs(2), true);
        let snapshot = metrics.snapshot();
        assert_eq!(snapshot.total_requests, 2);
        assert_eq!(snapshot.status_2xx, 1);
        assert_eq!(snapshot.status_5xx, 1);
        assert_eq!(snapshot.timeouts, 1);
        assert_eq!(snapshot.latency_buckets, [1, 0, 0, 1]);
        assert_eq!(snapshot.requests_5m, 2);
    }

    #[test]
    fn clone_handles_share_status_and_latency_boundaries() {
        let metrics = ApiMetrics::new();
        let other = metrics.clone();
        other.record(400, Duration::from_millis(50), false);
        other.record(503, Duration::from_millis(200), false);
        other.record(204, Duration::from_millis(1000), true);
        other.record(302, Duration::from_millis(49), false);
        let snapshot = metrics.snapshot();
        assert_eq!(snapshot.total_requests, 4);
        assert_eq!(
            (
                snapshot.status_2xx,
                snapshot.status_4xx,
                snapshot.status_5xx
            ),
            (1, 1, 1)
        );
        assert_eq!(snapshot.latency_buckets, [1, 1, 1, 1]);
        assert_eq!((snapshot.errors_5xx_5m, snapshot.timeouts_5m), (1, 1));
    }

    #[test]
    fn tagged_counter_survives_concurrent_rollover_and_late_writers() {
        let counter = Arc::new(AtomicU64::new((100 << COUNT_BITS) | 7));
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let counter = counter.clone();
                scope.spawn(move || run_increments(&counter));
            }
        });
        increment_minute(&counter, 100);
        assert_eq!(minute_count(&counter, 105), 8000);
        assert_eq!(minute_count(&counter, 109), 8000);
        assert_eq!(minute_count(&counter, 110), 0);
        assert_eq!(minute_count(&counter, 104), 0);
    }

    fn run_increments(counter: &AtomicU64) {
        for _ in 0..1000 {
            increment_minute(counter, 105);
        }
    }
}
