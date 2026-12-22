use crate::sandbox::{
    delete_best_effort, SandboxClient, SandboxError, SandboxErrorKind, SandboxResult,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex as StdMutex,
    },
};
use tokio::sync::{Mutex, Notify};

const MAX_ENTRIES: usize = 256;
const MAX_BYTES: usize = 256 * 1024 * 1024;

struct CachedFile {
    digest: [u8; 32],
    guard: Arc<RemoteFileGuard>,
    bytes: usize,
}
struct CacheState {
    entries: VecDeque<CachedFile>,
    bytes: usize,
}

type InFlight = StdMutex<HashMap<[u8; 32], Arc<Notify>>>;

struct InFlightGuard<'a> {
    flights: &'a InFlight,
    digest: [u8; 32],
    notify: Arc<Notify>,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.flights
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.digest);
        self.notify.notify_waiters();
    }
}

pub struct RemoteFileCache {
    client: Arc<dyn SandboxClient>,
    state: Mutex<CacheState>,
    in_flight: InFlight,
}

impl RemoteFileCache {
    pub fn new(client: Arc<dyn SandboxClient>) -> Self {
        Self {
            client,
            state: Mutex::new(CacheState {
                entries: VecDeque::new(),
                bytes: 0,
            }),
            in_flight: StdMutex::default(),
        }
    }

    pub async fn get_or_upload(&self, bytes: &[u8]) -> SandboxResult<Arc<RemoteFileGuard>> {
        if bytes.len() > MAX_BYTES {
            return Err(SandboxError::new(
                SandboxErrorKind::InvalidInput,
                "remote testcase exceeds cache capacity",
            ));
        }
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        let leader = loop {
            let mut state = self.state.lock().await;
            if let Some(index) = state
                .entries
                .iter()
                .position(|entry| entry.digest == digest)
            {
                if let Some(entry) = state.entries.remove(index) {
                    let guard = Arc::clone(&entry.guard);
                    state.entries.push_back(entry);
                    return Ok(guard);
                }
            }
            let wait = {
                // Cache hits and leader election share the state lock. Never await
                // or acquire state while holding the synchronous in-flight lock.
                let mut flights = self
                    .in_flight
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(notify) = flights.get(&digest) {
                    Arc::clone(notify).notified_owned()
                } else {
                    let notify = Arc::new(Notify::new());
                    flights.insert(digest, Arc::clone(&notify));
                    break InFlightGuard {
                        flights: &self.in_flight,
                        digest,
                        notify,
                    };
                }
            };
            drop(state);
            wait.await;
        };

        let uploaded_id = self.client.upload_file(bytes).await?;
        let guard = Arc::new(RemoteFileGuard::new(self.client.clone(), uploaded_id));
        let mut state = self.state.lock().await;
        state.bytes = state.bytes.saturating_add(bytes.len());
        state.entries.push_back(CachedFile {
            digest,
            guard: Arc::clone(&guard),
            bytes: bytes.len(),
        });
        let mut evicted = Vec::new();
        while state.entries.len() > MAX_ENTRIES || state.bytes > MAX_BYTES {
            if let Some(entry) = state.entries.pop_front() {
                state.bytes = state.bytes.saturating_sub(entry.bytes);
                evicted.push(entry.guard);
            }
        }
        drop(leader);
        drop(state);
        for guard in evicted {
            cleanup_if_unreferenced(guard).await;
        }
        Ok(guard)
    }

    pub async fn invalidate(&self, id: &str) {
        let mut state = self.state.lock().await;
        let removed = state
            .entries
            .iter()
            .position(|entry| entry.guard.id() == Some(id))
            .and_then(|index| state.entries.remove(index));
        if let Some(entry) = removed {
            state.bytes = state.bytes.saturating_sub(entry.bytes);
            drop(state);
            cleanup_if_unreferenced(entry.guard).await;
        }
    }

    pub async fn cleanup(&self) {
        let entries = {
            let mut state = self.state.lock().await;
            state.bytes = 0;
            std::mem::take(&mut state.entries)
        };
        for entry in entries {
            entry.guard.cleanup_best_effort().await;
        }
    }
}

async fn cleanup_if_unreferenced(guard: Arc<RemoteFileGuard>) {
    if let Some(guard) = Arc::into_inner(guard) {
        guard.cleanup_best_effort().await;
    }
}

pub struct RemoteFileGuard {
    client: Arc<dyn SandboxClient>,
    runtime: Option<tokio::runtime::Handle>,
    id: String,
    pending_delete_id: StdMutex<Option<String>>,
    active: AtomicBool,
}

impl RemoteFileGuard {
    pub fn new(client: Arc<dyn SandboxClient>, id: String) -> Self {
        Self {
            client,
            runtime: tokio::runtime::Handle::try_current().ok(),
            pending_delete_id: StdMutex::new(Some(id.clone())),
            id,
            active: AtomicBool::new(true),
        }
    }

    pub fn id(&self) -> Option<&str> {
        self.active.load(Ordering::Acquire).then_some(&self.id)
    }

    pub async fn cleanup_best_effort(&self) {
        if let Err(error) = self.cleanup().await {
            tracing::warn!(%error, "remote sandbox file cleanup failed");
        }
    }

    pub async fn cleanup(&self) -> SandboxResult<()> {
        let id = self
            .pending_delete_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(id) = id {
            if let Err(error) = self.client.delete_file(&id).await {
                *self
                    .pending_delete_id
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(id);
                self.active.store(true, Ordering::Release);
                return Err(error);
            }
        }
        self.active.store(false, Ordering::Release);
        Ok(())
    }
}

impl Drop for RemoteFileGuard {
    fn drop(&mut self) {
        let id = self
            .pending_delete_id
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let Some(id) = id else {
            return;
        };
        if let Some(handle) = self.runtime.as_ref() {
            let client = self.client.clone();
            handle.spawn(async move {
                delete_best_effort(client, id).await;
            });
        }
    }
}
