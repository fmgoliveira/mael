//! Sealing of secrets at rest with AES-256-GCM.
//!
//! Sealed layout: `version (1) | key id (4) | nonce (12) | ciphertext + tag`.
//! The key id is the first four bytes of SHA-256 of the key, so a value sealed under another
//! key is reported as [`CryptoError::WrongKey`] rather than as a generic failure, and a future
//! rotation can pick the right key from a key ring. Callers bind each value to its purpose by
//! passing associated data (for example `account_id|kind`), so a sealed password cannot be
//! swapped onto another row.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use base64::Engine;
use sha2::{Digest, Sha256};

const VERSION: u8 = 1;
const KEY_ID_LEN: usize = 4;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = 1 + KEY_ID_LEN + NONCE_LEN;

/// Why sealing or opening failed. Never contains key or plaintext material.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CryptoError {
    /// `MAEL_MASTER_KEY` is not base64 of exactly 32 bytes.
    #[error("master key must be base64 of exactly 32 bytes (generate one with `openssl rand -base64 32`)")]
    InvalidKey,
    /// The sealed value was produced with a different master key.
    #[error("value was sealed with a different master key")]
    WrongKey,
    /// The sealed value is too short or has an unknown version.
    #[error("sealed value is malformed")]
    Malformed,
    /// Authentication failed: the value or its associated data was modified.
    #[error("sealed value failed authentication")]
    Tampered,
}

/// The server master key. Its `Debug` output is redacted.
#[derive(Clone)]
pub struct MasterKey {
    cipher: Aes256Gcm,
    id: [u8; KEY_ID_LEN],
    raw: [u8; 32],
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(<redacted>)")
    }
}

impl MasterKey {
    /// Parses a base64 (standard alphabet, padding optional) 32-byte key.
    pub fn from_base64(s: &str) -> Result<Self, CryptoError> {
        let s = s.trim();
        let bytes = STANDARD
            .decode(s)
            .or_else(|_| STANDARD_NO_PAD.decode(s))
            .map_err(|_| CryptoError::InvalidKey)?;
        let raw: [u8; 32] = bytes.try_into().map_err(|_| CryptoError::InvalidKey)?;
        Ok(Self::from_bytes(raw))
    }

    /// Builds a key from raw bytes.
    pub fn from_bytes(raw: [u8; 32]) -> Self {
        let cipher = Aes256Gcm::new_from_slice(&raw).expect("32-byte key");
        let digest = Sha256::digest(raw);
        let mut id = [0u8; KEY_ID_LEN];
        id.copy_from_slice(&digest[..KEY_ID_LEN]);
        Self { cipher, id, raw }
    }

    /// Derives a purpose-specific 32-byte key (for example the image-proxy HMAC key) so one
    /// master secret serves several uses without reusing the key itself.
    pub fn derive(&self, purpose: &str) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"mael-derive-v1\0");
        h.update(purpose.as_bytes());
        h.update([0]);
        h.update(self.raw);
        h.finalize().into()
    }

    /// Encrypts `plaintext` bound to `aad`, using a fresh random nonce.
    pub fn seal(&self, plaintext: &[u8], aad: &[u8]) -> Vec<u8> {
        let nonce_bytes: [u8; NONCE_LEN] = rand::random();
        let nonce = Nonce::from(nonce_bytes);
        let ct = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .expect("AES-GCM encryption of in-memory data cannot fail");
        let mut out = Vec::with_capacity(HEADER_LEN + ct.len());
        out.push(VERSION);
        out.extend_from_slice(&self.id);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ct);
        out
    }

    /// Decrypts a value produced by [`MasterKey::seal`] with the same `aad`.
    pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError> {
        if sealed.len() < HEADER_LEN + 16 || sealed[0] != VERSION {
            return Err(CryptoError::Malformed);
        }
        if sealed[1..1 + KEY_ID_LEN] != self.id {
            return Err(CryptoError::WrongKey);
        }
        let nonce_bytes: [u8; NONCE_LEN] = sealed[1 + KEY_ID_LEN..HEADER_LEN]
            .try_into()
            .map_err(|_| CryptoError::Malformed)?;
        self.cipher
            .decrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: &sealed[HEADER_LEN..],
                    aad,
                },
            )
            .map_err(|_| CryptoError::Tampered)
    }
}

/// Generates `n` random bytes encoded as URL-safe base64 (tokens, ids).
pub fn random_token(n: usize) -> String {
    let mut buf = vec![0u8; n];
    for chunk in buf.chunks_mut(32) {
        let r: [u8; 32] = rand::random();
        chunk.copy_from_slice(&r[..chunk.len()]);
    }
    URL_SAFE_NO_PAD.encode(buf)
}

/// Lower-case hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 15) as usize] as char);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(b: u8) -> MasterKey {
        MasterKey::from_bytes([b; 32])
    }

    #[test]
    fn round_trip() {
        let k = key(1);
        let sealed = k.seal(b"hunter2", b"acct|imap");
        assert_eq!(k.open(&sealed, b"acct|imap").unwrap(), b"hunter2");
    }

    #[test]
    fn sealed_value_never_contains_plaintext() {
        let secret = b"correct horse battery staple";
        let sealed = key(1).seal(secret, b"");
        assert!(!sealed.windows(secret.len()).any(|w| w == secret));
        // Fresh nonce every time.
        assert_ne!(sealed, key(1).seal(secret, b""));
    }

    #[test]
    fn wrong_key_is_typed_error() {
        let sealed = key(1).seal(b"x", b"");
        assert_eq!(key(2).open(&sealed, b""), Err(CryptoError::WrongKey));
    }

    #[test]
    fn tampering_and_wrong_aad_are_detected() {
        let k = key(1);
        let mut sealed = k.seal(b"x", b"a");
        assert_eq!(k.open(&sealed, b"b"), Err(CryptoError::Tampered));
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert_eq!(k.open(&sealed, b"a"), Err(CryptoError::Tampered));
    }

    #[test]
    fn malformed_inputs_do_not_panic() {
        let k = key(1);
        for input in [&b""[..], &[1, 2, 3], &[9; 40], &[1; 31]] {
            assert!(k.open(input, b"").is_err());
        }
    }

    #[test]
    fn key_parsing() {
        let good = STANDARD.encode([7u8; 32]);
        assert!(MasterKey::from_base64(&good).is_ok());
        assert!(MasterKey::from_base64(&format!("  {good}\n")).is_ok());
        assert_eq!(
            MasterKey::from_base64("short").unwrap_err(),
            CryptoError::InvalidKey
        );
        assert_eq!(
            MasterKey::from_base64(&STANDARD.encode([7u8; 16])).unwrap_err(),
            CryptoError::InvalidKey
        );
        assert_eq!(format!("{:?}", key(1)), "MasterKey(<redacted>)");
    }

    #[test]
    fn derived_keys_differ_per_purpose() {
        let k = key(1);
        assert_ne!(k.derive("img"), k.derive("other"));
        assert_eq!(k.derive("img"), k.derive("img"));
        assert_ne!(k.derive("img"), key(2).derive("img"));
    }

    #[test]
    fn tokens_are_unique_and_sized() {
        let a = random_token(32);
        assert_eq!(a.len(), 43);
        assert_ne!(a, random_token(32));
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
