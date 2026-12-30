//! Passwords of built-in accounts, stored as salted Argon2id hashes.

use std::sync::LazyLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::error::ApiError;

const MIN_CHARACTERS: usize = 12;
/// Far beyond any passphrase; keeps requests from hashing megabytes.
const MAX_BYTES: usize = 1024;

/// One hash takes about 20 MB and a full CPU core, so only a few at a time.
static SLOTS: Semaphore = Semaphore::const_new(4);

/// Compared against when there is no hash, so that the answer takes equally
/// long whether or not an account exists.
static NOBODY: LazyLock<String> =
    LazyLock::new(|| compute("nobody's password").expect("default parameters are valid"));

fn compute(password: &str) -> Result<String, argon2::password_hash::Error> {
    Ok(Argon2::default()
        .hash_password(password.as_bytes())?
        .to_string())
}

async fn on_a_worker<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    let _slot = SLOTS.acquire().await.map_err(|_| ApiError::Internal)?;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ApiError::Internal)
}

/// Hash a new password, if it is acceptable.
pub(crate) async fn hash(password: String) -> Result<String, ApiError> {
    if password.chars().count() < MIN_CHARACTERS || password.len() > MAX_BYTES {
        return Err(ApiError::Invalid(format!(
            "a password needs at least {MIN_CHARACTERS} characters and at most {MAX_BYTES} bytes"
        )));
    }
    on_a_worker(move || compute(&password))
        .await?
        .map_err(|error| {
            tracing::error!(%error, "hashing a password failed");
            ApiError::Internal
        })
}

/// Whether `password` belongs to `hash`; never true without a hash.
pub(crate) async fn verify(password: String, hash: Option<String>) -> Result<bool, ApiError> {
    if password.len() > MAX_BYTES {
        return Ok(false);
    }
    on_a_worker(move || {
        let known = hash.is_some();
        let hash = hash.as_deref().unwrap_or(&NOBODY);
        let matches = PasswordHash::new(hash).is_ok_and(|hash| {
            Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        });
        known && matches
    })
    .await
}
