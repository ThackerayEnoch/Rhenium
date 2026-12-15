use crate::sandbox::{delete_best_effort, SandboxClient};
use rhenium_core::{AppError, AppResult};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex as StdMutex,
    },
};
use tokio::sync::Mutex;

const MAX_ENTRIES: usize = 256;
const MAX_BYTES: usize = 256 * 1024 * 1024;

struct CachedFile {
    digest: [u8; 32],
    id: String,
    bytes: usize,
}
struct CacheState {
    entries: VecDeque<CachedFile>,
    bytes: usize,
}

pub struct RemoteFileCache {
    client: Arc<dyn SandboxClient>,
    state: Mutex<CacheState>,
}

impl RemoteFileCache {
    pub fn new(client: Arc<dyn SandboxClient>) -> Self {
        Self {
            client,
            state: Mutex::new(CacheState {
                entries: VecDeque::new(),
                bytes: 0,
            }),
        }
    }

    pub async fn get_or_upload(&self, bytes: &[u8]) -> AppResult<RemoteFileGuard> {
        if bytes.len() > MAX_BYTES {
            return Err(AppError::internal("remote testcase exceeds cache capacity"));
        }
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        if let Some(id) = self.touch(digest).await? {
            return Ok(RemoteFileGuard::borrowed(self.client.clone(), id));
        }
        let uploaded_id = self.client.upload_file(bytes).await?;
        let mut state = self.state.lock().await;
        if let Some(index) = state
            .entries
            .iter()
            .position(|entry| entry.digest == digest)
        {
            let entry = state
                .entries
                .remove(index)
                .ok_or_else(|| AppError::internal("remote cache state changed"))?;
            let id = entry.id.clone();
            state.entries.push_back(entry);
            drop(state);
            delete_best_effort(self.client.clone(), uploaded_id).await;
            return Ok(RemoteFileGuard::borrowed(self.client.clone(), id));
        }
        state.bytes = state.bytes.saturating_add(bytes.len());
        state.entries.push_back(CachedFile {
            digest,
            id: uploaded_id.clone(),
            bytes: bytes.len(),
        });
        let mut evicted = Vec::new();
        while state.entries.len() > MAX_ENTRIES || state.bytes > MAX_BYTES {
            if let Some(entry) = state.entries.pop_front() {
                state.bytes = state.bytes.saturating_sub(entry.bytes);
                evicted.push(entry.id);
            }
        }
        drop(state);
        for id in evicted {
            delete_best_effort(self.client.clone(), id).await;
        }
        Ok(RemoteFileGuard::borrowed(self.client.clone(), uploaded_id))
    }

    async fn touch(&self, digest: [u8; 32]) -> AppResult<Option<String>> {
        let mut state = self.state.lock().await;
        let Some(index) = state
            .entries
            .iter()
            .position(|entry| entry.digest == digest)
        else {
            return Ok(None);
        };
        let entry = state
            .entries
            .remove(index)
            .ok_or_else(|| AppError::internal("remote cache state changed"))?;
        let id = entry.id.clone();
        state.entries.push_back(entry);
        Ok(Some(id))
    }

    pub async fn invalidate(&self, id: &str) {
        let mut state = self.state.lock().await;
        let removed = state
            .entries
            .iter()
            .position(|entry| entry.id == id)
            .and_then(|index| state.entries.remove(index));
        if let Some(entry) = removed {
            state.bytes = state.bytes.saturating_sub(entry.bytes);
            drop(state);
            delete_best_effort(self.client.clone(), entry.id).await;
        }
    }

    pub async fn cleanup(&self) {
        let entries = {
            let mut state = self.state.lock().await;
            state.bytes = 0;
            std::mem::take(&mut state.entries)
        };
        for entry in entries {
            delete_best_effort(self.client.clone(), entry.id).await;
        }
    }
}

pub struct RemoteFileGuard {
    client: Arc<dyn SandboxClient>,
    id: String,
    pending_delete_id: StdMutex<Option<String>>,
    active: AtomicBool,
}

impl RemoteFileGuard {
    pub fn new(client: Arc<dyn SandboxClient>, id: String) -> Self {
        Self {
            client,
            pending_delete_id: StdMutex::new(Some(id.clone())),
            id,
            active: AtomicBool::new(true),
        }
    }
    fn borrowed(client: Arc<dyn SandboxClient>, id: String) -> Self {
        Self {
            client,
            id,
            pending_delete_id: StdMutex::new(None),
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
    pub async fn cleanup(&self) -> AppResult<()> {
        let id = {
            self.pending_delete_id
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
        };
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
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let client = self.client.clone();
            handle.spawn(async move {
                delete_best_effort(client, id).await;
            });
        }
    }
}
