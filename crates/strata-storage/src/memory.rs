//! In-memory storage provider.

use std::collections::HashMap;
use std::sync::Mutex;

use strata_common::BlobId;
use tokio::io::AsyncReadExt;

use crate::{BlobReader, Result, StorageError, StorageProvider};

/// Stores blobs in process memory.
///
/// Nothing survives a restart — this backend exists for tests and local
/// development, where it stands in for any real medium (in particular for
/// exercising multi-backend placement, STORE-04, without external services).
#[derive(Default)]
pub struct MemoryProvider {
    blobs: Mutex<HashMap<BlobId, Vec<u8>>>,
}

impl MemoryProvider {
    pub fn new() -> Self {
        Self::default()
    }

    /// The raw bytes of every blob held, for tests that must see exactly
    /// what reached the medium.
    pub fn stored(&self) -> Vec<Vec<u8>> {
        let blobs = self.blobs.lock().expect("blob map lock poisoned");
        blobs.values().cloned().collect()
    }
}

#[async_trait::async_trait]
impl StorageProvider for MemoryProvider {
    fn name(&self) -> &'static str {
        "memory"
    }

    async fn put(&self, id: BlobId, mut data: BlobReader) -> Result<()> {
        let mut bytes = Vec::new();
        data.read_to_end(&mut bytes).await?;
        self.blobs
            .lock()
            .expect("blob map lock poisoned")
            .insert(id, bytes);
        Ok(())
    }

    async fn get(&self, id: BlobId) -> Result<BlobReader> {
        self.blobs
            .lock()
            .expect("blob map lock poisoned")
            .get(&id)
            .cloned()
            .map(|bytes| Box::pin(std::io::Cursor::new(bytes)) as BlobReader)
            .ok_or(StorageError::NotFound(id))
    }

    async fn delete(&self, id: BlobId) -> Result<()> {
        self.blobs
            .lock()
            .expect("blob map lock poisoned")
            .remove(&id)
            .map(|_| ())
            .ok_or(StorageError::NotFound(id))
    }

    async fn exists(&self, id: BlobId) -> Result<bool> {
        Ok(self
            .blobs
            .lock()
            .expect("blob map lock poisoned")
            .contains_key(&id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn roundtrip_put_get_delete() {
        let store = MemoryProvider::new();
        let id = BlobId::new();

        store.put(id, Box::pin(&b"hello strata"[..])).await.unwrap();
        assert!(store.exists(id).await.unwrap());
        assert_eq!(store.stored(), [b"hello strata"]);

        store.delete(id).await.unwrap();
        assert!(!store.exists(id).await.unwrap());
        assert!(matches!(
            store.get(id).await,
            Err(StorageError::NotFound(_))
        ));
        assert!(matches!(
            store.delete(id).await,
            Err(StorageError::NotFound(_))
        ));
    }
}
