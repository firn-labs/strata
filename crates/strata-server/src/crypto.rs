//! Operator-owned encryption key (STORE-04).
//!
//! Blob encryption at rest uses XChaCha20-Poly1305 with a single key the
//! operating organization holds — bytes are encrypted *before* they reach a
//! storage provider, so no backend (in particular no external one) ever sees
//! plaintext the placement policy wants protected. Providers stay pure
//! byte stores and never know whether they hold ciphertext.
//!
//! Content is encrypted in chunks (the STREAM construction), so files of any
//! size pass through without being held in memory, and reordered, missing,
//! or appended chunks are detected. Format of an encrypted blob: one format
//! byte, a 19-byte random nonce, then chunks of 64 KiB plaintext, each with
//! its 16-byte tag. The blob's ID is authenticated along with every chunk,
//! so one blob cannot be passed off as another. Whether a blob is encrypted
//! is recorded with its placement, not guessed from bytes.
//!
//! Department-held keys (STORE-05), where administrators cannot decrypt,
//! are a separate later step — this key deliberately belongs to the
//! operator.

use bytes::Bytes;
use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::stream::{DecryptorBE32, EncryptorBE32};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use sha2::{Digest, Sha256};
use strata_common::BlobId;
use strata_storage::BlobReader;
use tokio::io::AsyncReadExt;
use tokio_util::io::StreamReader;

const FORMAT: u8 = 1;
const NONCE_LEN: usize = 19;
const CHUNK_LEN: usize = 64 * 1024;
const TAG_LEN: usize = 16;

/// The operator-owned key all at-rest encryption derives from.
pub struct OperatorKey {
    cipher: XChaCha20Poly1305,
    fingerprint: String,
}

impl OperatorKey {
    /// Parse a key from 64 hex characters (32 bytes), as configured via
    /// `STRATA_OPERATOR_KEY`.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let hex = hex.trim();
        let digits = hex.as_bytes();
        if digits.len() != 64 {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            let hi = (digits[2 * i] as char).to_digit(16)?;
            let lo = (digits[2 * i + 1] as char).to_digit(16)?;
            *byte = (hi * 16 + lo) as u8;
        }
        Some(Self::from_bytes(&bytes))
    }

    fn from_bytes(bytes: &[u8; 32]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(b"strata operator key fingerprint");
        hasher.update(bytes);
        Self {
            cipher: XChaCha20Poly1305::new(Key::from_slice(bytes)),
            fingerprint: hex(&hasher.finalize()),
        }
    }

    /// Identifies the key without revealing it, so that the server can
    /// notice a changed key before anything is encrypted with the wrong one.
    pub(crate) fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// A fresh random key. Blobs encrypted with it are unreadable once the
    /// key is dropped — fine for tests and development, and honest about it:
    /// production deployments configure a persistent key.
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        Self::from_bytes(&bytes)
    }

    /// Encrypt something small for the database. It can only be read again
    /// with the same `context`, which says what it is for.
    pub(crate) fn seal(&self, context: &str, plaintext: &[u8]) -> std::io::Result<Vec<u8>> {
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let payload = Payload {
            msg: plaintext,
            aad: context.as_bytes(),
        };
        let sealed = self
            .cipher
            .encrypt(&nonce, payload)
            .map_err(|_| std::io::Error::other("encryption failed"))?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub(crate) fn unseal(&self, context: &str, sealed: &[u8]) -> std::io::Result<Vec<u8>> {
        let (nonce, msg) = sealed.split_at_checked(24).ok_or_else(unreadable)?;
        let aad = context.as_bytes();
        self.cipher
            .decrypt(XNonce::from_slice(nonce), Payload { msg, aad })
            .map_err(|_| unreadable())
    }

    /// Encrypt `plaintext` for storage as blob `id`.
    pub(crate) fn encrypt(&self, id: BlobId, plaintext: BlobReader) -> BlobReader {
        let mut header = [0u8; 1 + NONCE_LEN];
        header[0] = FORMAT;
        OsRng.fill_bytes(&mut header[1..]);
        let encryptor = EncryptorBE32::from_aead(self.cipher.clone(), header[1..].into());

        let chunks = stream::try_unfold(
            Some((plaintext, encryptor, None)),
            move |state| async move {
                let Some((mut reader, mut encryptor, chunk)) = state else {
                    return Ok(None);
                };
                let chunk = match chunk {
                    Some(chunk) => chunk,
                    None => read_chunk(&mut reader, CHUNK_LEN).await?,
                };
                // Only looking ahead tells whether this chunk is the last.
                let next = read_chunk(&mut reader, CHUNK_LEN).await?;
                let payload = Payload {
                    msg: &chunk,
                    aad: id.0.as_bytes(),
                };
                let (sealed, state) = if next.is_empty() {
                    (encryptor.encrypt_last(payload), None)
                } else {
                    let sealed = encryptor.encrypt_next(payload);
                    (sealed, Some((reader, encryptor, Some(next))))
                };
                let sealed = sealed.map_err(|_| std::io::Error::other("encryption failed"))?;
                Ok(Some((Bytes::from(sealed), state)))
            },
        );
        let header =
            stream::once(async move { Ok::<_, std::io::Error>(Bytes::copy_from_slice(&header)) });
        Box::pin(StreamReader::new(Box::pin(header.chain(chunks))))
    }

    /// Decrypt blob `id`.
    ///
    /// The first chunk is checked right away, so a wrong key or a foreign
    /// blob is reported here; damage further in surfaces as a read error at
    /// that point.
    pub(crate) async fn decrypt(
        &self,
        id: BlobId,
        mut sealed: BlobReader,
    ) -> std::io::Result<BlobReader> {
        let mut header = [0u8; 1 + NONCE_LEN];
        sealed.read_exact(&mut header).await?;
        if header[0] != FORMAT {
            return Err(unreadable());
        }
        let decryptor = DecryptorBE32::from_aead(self.cipher.clone(), header[1..].into());

        let chunks = stream::try_unfold(Some((sealed, decryptor, None)), move |state| async move {
            let Some((mut reader, mut decryptor, chunk)) = state else {
                return Ok(None);
            };
            let chunk = match chunk {
                Some(chunk) => chunk,
                None => read_chunk(&mut reader, CHUNK_LEN + TAG_LEN).await?,
            };
            let next = read_chunk(&mut reader, CHUNK_LEN + TAG_LEN).await?;
            let payload = Payload {
                msg: &chunk,
                aad: id.0.as_bytes(),
            };
            let (plain, state) = if next.is_empty() {
                (decryptor.decrypt_last(payload), None)
            } else {
                let plain = decryptor.decrypt_next(payload);
                (plain, Some((reader, decryptor, Some(next))))
            };
            let plain = plain.map_err(|_| unreadable())?;
            Ok(Some((Bytes::from(plain), state)))
        });
        let mut chunks = Box::pin(chunks);
        let first = chunks.try_next().await?.ok_or_else(unreadable)?;
        let first = stream::once(async move { Ok::<_, std::io::Error>(first) });
        Ok(Box::pin(StreamReader::new(Box::pin(first.chain(chunks)))))
    }
}

fn unreadable() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "encrypted blob is damaged or belongs to another key",
    )
}

/// Read until `len` bytes are there or the input ends.
async fn read_chunk(reader: &mut BlobReader, len: usize) -> std::io::Result<Vec<u8>> {
    let mut chunk = Vec::with_capacity(len);
    reader.take(len as u64).read_to_end(&mut chunk).await?;
    Ok(chunk)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn seal(key: &OperatorKey, id: BlobId, plaintext: &[u8]) -> Vec<u8> {
        let reader = Box::pin(std::io::Cursor::new(plaintext.to_vec()));
        let mut sealed = Vec::new();
        let mut encrypted = key.encrypt(id, reader);
        encrypted.read_to_end(&mut sealed).await.unwrap();
        sealed
    }

    async fn open(key: &OperatorKey, id: BlobId, sealed: &[u8]) -> std::io::Result<Vec<u8>> {
        let reader = Box::pin(std::io::Cursor::new(sealed.to_vec()));
        let mut plaintext = Vec::new();
        let mut decrypted = key.decrypt(id, reader).await?;
        decrypted.read_to_end(&mut plaintext).await?;
        Ok(plaintext)
    }

    #[tokio::test]
    async fn encrypt_then_decrypt_roundtrips_at_every_chunk_boundary() {
        let key = OperatorKey::generate();
        let id = BlobId::new();
        for len in [0, 1, CHUNK_LEN - 1, CHUNK_LEN, CHUNK_LEN + 1, 3 * CHUNK_LEN] {
            let plaintext: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let sealed = seal(&key, id, &plaintext).await;
            assert_eq!(open(&key, id, &sealed).await.unwrap(), plaintext, "{len}");
        }
    }

    #[tokio::test]
    async fn decryption_needs_the_same_key_and_the_same_blob() {
        let key = OperatorKey::generate();
        let id = BlobId::new();
        let sealed = seal(&key, id, b"secret").await;
        assert!(open(&OperatorKey::generate(), id, &sealed).await.is_err());
        assert!(open(&key, BlobId::new(), &sealed).await.is_err());
    }

    #[tokio::test]
    async fn tampered_or_truncated_blobs_are_rejected() {
        let key = OperatorKey::generate();
        let id = BlobId::new();
        let sealed = seal(&key, id, &vec![7; 2 * CHUNK_LEN]).await;

        let mut flipped = sealed.clone();
        *flipped.last_mut().unwrap() ^= 0x01;
        assert!(open(&key, id, &flipped).await.is_err());

        // Cut exactly between two chunks: each remaining one is intact.
        let first_chunk_only = &sealed[..1 + NONCE_LEN + CHUNK_LEN + TAG_LEN];
        assert!(open(&key, id, first_chunk_only).await.is_err());
        assert!(open(&key, id, b"too short").await.is_err());
    }

    #[test]
    fn what_is_sealed_for_one_purpose_cannot_be_used_for_another() {
        let key = OperatorKey::generate();
        let sealed = key.seal("a", b"secret").unwrap();
        assert!(!sealed.windows(6).any(|part| part == b"secret"));
        assert_eq!(key.unseal("a", &sealed).unwrap(), b"secret");
        assert!(key.unseal("b", &sealed).is_err());
        assert!(OperatorKey::generate().unseal("a", &sealed).is_err());
        assert!(key.unseal("a", b"short").is_err());
    }

    #[test]
    fn hex_keys_parse_strictly() {
        let hex = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
        let key = OperatorKey::from_hex(hex).unwrap();
        let again = OperatorKey::from_hex(hex).unwrap();
        assert_eq!(key.fingerprint(), again.fingerprint());
        assert_ne!(key.fingerprint(), OperatorKey::generate().fingerprint());

        assert!(OperatorKey::from_hex("deadbeef").is_none(), "too short");
        assert!(
            OperatorKey::from_hex(&"zz".repeat(32)).is_none(),
            "not hex digits"
        );
    }
}
