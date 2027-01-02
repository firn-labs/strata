//! Local-filesystem storage provider.

use std::path::PathBuf;

use strata_common::BlobId;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::{BlobReader, Result, StorageError, StorageProvider};

/// Stores blobs as files under a root directory.
///
/// Blobs are sharded into subdirectories by the first two characters of the
/// blob ID so a single directory never accumulates millions of entries.
pub struct LocalFsProvider {
    root: PathBuf,
}

/// Removes an unfinished file unless the write completed — also when the
/// writing future is dropped halfway.
struct Unfinished(Option<PathBuf>);

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl LocalFsProvider {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn blob_path(&self, id: BlobId) -> PathBuf {
        let name = id.to_string();
        self.root.join(&name[..2]).join(name)
    }
}

#[async_trait::async_trait]
impl StorageProvider for LocalFsProvider {
    fn name(&self) -> &'static str {
        "local-fs"
    }

    async fn free_space(&self) -> Result<Option<u64>> {
        #[cfg(unix)]
        {
            // Created with the first blob; until then, the place above counts.
            let existing = self.root.ancestors().find(|dir| dir.exists());
            let stat = rustix::fs::statvfs(existing.unwrap_or(&self.root))
                .map_err(std::io::Error::from)?;
            Ok(Some(stat.f_bavail.saturating_mul(stat.f_frsize)))
        }
        #[cfg(not(unix))]
        Ok(None)
    }

    async fn put(&self, id: BlobId, mut data: BlobReader) -> Result<()> {
        let path = self.blob_path(id);
        let dir = path.parent().expect("blob paths have a parent");
        tokio::fs::create_dir_all(dir).await?;

        // Write beside the target and rename, so a crash never leaves a
        // truncated file under a blob's name.
        let partial = dir.join(format!("{}.part", Uuid::new_v4()));
        let mut unfinished = Unfinished(Some(partial.clone()));
        let mut file = tokio::fs::File::create(&partial).await?;
        tokio::io::copy(&mut data, &mut file).await?;
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        tokio::fs::rename(&partial, &path).await?;
        unfinished.0 = None;
        // The new name itself must survive a power loss, too.
        #[cfg(unix)]
        tokio::fs::File::open(dir).await?.sync_all().await?;

        tracing::debug!(%id, path = %path.display(), "stored blob");
        Ok(())
    }

    async fn get(&self, id: BlobId) -> Result<BlobReader> {
        match tokio::fs::File::open(self.blob_path(id)).await {
            Ok(file) => Ok(Box::pin(file)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(StorageError::NotFound(id)),
            Err(e) => Err(e.into()),
        }
    }

    async fn delete(&self, id: BlobId) -> Result<()> {
        match tokio::fs::remove_file(self.blob_path(id)).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(StorageError::NotFound(id)),
            Err(e) => Err(e.into()),
        }
    }

    async fn exists(&self, id: BlobId) -> Result<bool> {
        Ok(tokio::fs::try_exists(self.blob_path(id)).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, ReadBuf};

    #[tokio::test]
    async fn roundtrip_put_get_delete() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFsProvider::new(dir.path());
        let id = BlobId::new();

        store.put(id, Box::pin(&b"hello strata"[..])).await.unwrap();
        assert!(store.exists(id).await.unwrap());
        let mut bytes = Vec::new();
        let mut reader = store.get(id).await.unwrap();
        reader.read_to_end(&mut bytes).await.unwrap();
        assert_eq!(bytes, b"hello strata");
        drop(reader);

        store.delete(id).await.unwrap();
        assert!(!store.exists(id).await.unwrap());
        assert!(matches!(
            store.get(id).await,
            Err(StorageError::NotFound(_))
        ));
    }

    /// Fails on the first read, like a client that disconnects mid-upload.
    struct Broken;

    impl tokio::io::AsyncRead for Broken {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            _buf: &mut ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            std::task::Poll::Ready(Err(std::io::Error::other("connection lost")))
        }
    }

    #[tokio::test]
    async fn an_interrupted_write_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFsProvider::new(dir.path());
        let id = BlobId::new();

        let data = AsyncReadExt::chain(&b"half of it"[..], Broken);
        assert!(store.put(id, Box::pin(data)).await.is_err());
        assert!(!store.exists(id).await.unwrap());
        let shard = store.blob_path(id).parent().unwrap().to_owned();
        assert_eq!(std::fs::read_dir(shard).unwrap().count(), 0);
    }
}
