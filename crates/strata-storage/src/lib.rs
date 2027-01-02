//! Pluggable storage layer for Strata.
//!
//! The core API server never touches storage media directly — it talks to a
//! [`StorageProvider`]. Each supported medium (local filesystem, S3, SMB,
//! NFS, ...) is one implementation of that trait, selected and configured at
//! runtime. This is what makes the "Speicherverwaltung" layer swappable.
//!
//! Currently implemented providers:
//! - [`LocalFsProvider`] — stores blobs in a directory on the local
//!   filesystem (also covers NFS/SMB media mounted by the host).
//! - [`MemoryProvider`] — keeps blobs in process memory, for tests and
//!   local development.
//!
//! Planned providers: S3-compatible object storage, native SMB.

mod local_fs;
mod memory;

pub use local_fs::LocalFsProvider;
pub use memory::MemoryProvider;

use std::pin::Pin;

use strata_common::BlobId;
use tokio::io::AsyncRead;

/// Errors a storage provider can produce.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("blob {0} was not found")]
    NotFound(BlobId),
    #[error("storage backend I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("storage backend error: {0}")]
    Backend(String),
}

pub type Result<T> = std::result::Result<T, StorageError>;

/// The bytes of a blob, streamed so that content never has to fit in memory.
pub type BlobReader = Pin<Box<dyn AsyncRead + Send>>;

/// A storage backend that can persist and retrieve blobs.
///
/// Implementations must be safe to share across the async runtime.
/// Versioning, metadata, and permissions are *not* handled here — they are
/// the responsibility of the core server; providers only store bytes.
#[async_trait::async_trait]
pub trait StorageProvider: Send + Sync {
    /// Human-readable name of the backend (used in logs and health output).
    fn name(&self) -> &'static str;

    /// Persist a new blob, reading `data` to its end.
    ///
    /// All or nothing: when `data` or the medium fails midway, no blob may
    /// be left behind under `id`. Blobs are never overwritten — the server
    /// uses a fresh ID for every write.
    async fn put(&self, id: BlobId, data: BlobReader) -> Result<()>;

    /// Open a blob for reading.
    async fn get(&self, id: BlobId) -> Result<BlobReader>;

    /// Delete a blob. Deleting a missing blob is an error so that retention
    /// bookkeeping (Löschnachweis) stays truthful.
    async fn delete(&self, id: BlobId) -> Result<()>;

    /// How many more bytes fit, if the medium can tell. An error means that
    /// it cannot be used right now.
    async fn free_space(&self) -> Result<Option<u64>> {
        Ok(None)
    }

    /// Check whether a blob exists.
    async fn exists(&self, id: BlobId) -> Result<bool>;
}
