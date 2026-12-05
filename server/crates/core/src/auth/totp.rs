//! TOTP (RFC 6238, SHA-1, 6 digits, 30 s) with replay protection.

use totp_rs::{Algorithm, Builder, Secret, Totp};

const STEP: u64 = 30;

fn build(secret: &[u8], issuer: &str, account: &str) -> Option<Totp> {
    // The library rejects ':' in issuer and account name.
    Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_digits(6)
        .with_skew(1)
        .with_step_duration(STEP)
        .with_secret(Secret::new(secret.to_vec().into_boxed_slice()))
        .with_issuer(Some(issuer.replace(':', "")))
        .with_account_name(account.replace(':', ""))
        .build()
        .ok()
}

/// A fresh random 20-byte secret.
pub(crate) fn new_secret() -> Vec<u8> {
    let r: [u8; 32] = rand::random();
    r[..20].to_vec()
}

/// The `otpauth://` URI authenticator apps import (also usable as a QR payload).
pub(crate) fn otpauth_uri(secret: &[u8], issuer: &str, account: &str) -> Option<String> {
    build(secret, issuer, account)?.to_url().ok()
}

/// Finds the 30-second step `code` is valid for within one step of `now_secs`, if any.
pub(crate) fn matching_step(secret: &[u8], code: &str, now_secs: u64) -> Option<u64> {
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    build(secret, "mael", "check")?.check(code, now_secs)
}

/// Generates the code for a given time (used by tests and tooling).
pub fn code_at(secret: &[u8], unix_secs: u64) -> String {
    build(secret, "mael", "check")
        .map(|t| t.generate(unix_secs).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_current_and_adjacent_step_only() {
        let secret = new_secret();
        let now = 1_700_000_000;
        let code = code_at(&secret, now);
        assert_eq!(code.len(), 6);
        assert_eq!(matching_step(&secret, &code, now), Some(now / 30));
        assert_eq!(matching_step(&secret, &code, now + 30), Some(now / 30));
        assert_eq!(matching_step(&secret, &code, now + 120), None);
        assert_eq!(matching_step(&secret, "12345", now), None);
        assert_eq!(matching_step(&secret, "abcdef", now), None);
    }

    #[test]
    fn uri_has_issuer_and_account() {
        let uri = otpauth_uri(&new_secret(), "Mael", "me@example.com").unwrap();
        assert!(uri.starts_with("otpauth://totp/"), "{uri}");
        assert!(uri.contains("issuer=Mael"), "{uri}");
    }
}
