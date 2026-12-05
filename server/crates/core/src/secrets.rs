//! Account secrets: sealed with the master key, stored in `account_secret`.

use mael_store::sqlx::{self, SqliteConnection};

use crate::crypto::{CryptoError, MasterKey};

/// Errors from reading or writing secrets.
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    /// Database failure.
    #[error(transparent)]
    Db(#[from] mael_store::sqlx::Error),
    /// Sealing or opening failure.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

fn aad(account_id: &str, kind: &str) -> Vec<u8> {
    format!("account_secret|{account_id}|{kind}").into_bytes()
}

/// Seals and stores `plaintext` for `(account_id, kind)`, replacing any previous value.
pub async fn put_secret(
    conn: &mut SqliteConnection,
    key: &MasterKey,
    user_id: &str,
    account_id: &str,
    kind: &str,
    plaintext: &[u8],
) -> Result<(), SecretError> {
    let sealed = key.seal(plaintext, &aad(account_id, kind));
    sqlx::query(
        "INSERT INTO account_secret (account_id, kind, user_id, sealed) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account_id, kind) DO UPDATE SET sealed = excluded.sealed",
    )
    .bind(account_id)
    .bind(kind)
    .bind(user_id)
    .bind(sealed)
    .execute(conn)
    .await?;
    Ok(())
}

/// Loads and opens the secret for `(account_id, kind)`.
pub async fn get_secret(
    conn: &mut SqliteConnection,
    key: &MasterKey,
    account_id: &str,
    kind: &str,
) -> Result<Option<Vec<u8>>, SecretError> {
    let sealed: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT sealed FROM account_secret WHERE account_id = ?1 AND kind = ?2")
            .bind(account_id)
            .bind(kind)
            .fetch_optional(conn)
            .await?;
    match sealed {
        Some(s) => Ok(Some(key.open(&s, &aad(account_id, kind))?)),
        None => Ok(None),
    }
}

/// Removes one stored secret.
pub async fn delete_secret(
    conn: &mut SqliteConnection,
    account_id: &str,
    kind: &str,
) -> Result<(), SecretError> {
    sqlx::query("DELETE FROM account_secret WHERE account_id = ?1 AND kind = ?2")
        .bind(account_id)
        .bind(kind)
        .execute(conn)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mael_store::Store;

    #[tokio::test]
    async fn stored_value_is_sealed_and_bound_to_its_row() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).await.unwrap();
        let mut conn = store.pool().acquire().await.unwrap();
        let key = MasterKey::from_bytes([3; 32]);
        put_secret(&mut conn, &key, "u1", "a1", "imap_password", b"s3cret")
            .await
            .unwrap();

        let raw: Vec<u8> = sqlx::query_scalar("SELECT sealed FROM account_secret")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        assert!(!raw.windows(6).any(|w| w == b"s3cret"));
        assert_eq!(
            get_secret(&mut conn, &key, "a1", "imap_password")
                .await
                .unwrap()
                .unwrap(),
            b"s3cret"
        );

        // Wrong key: typed error.
        let other = MasterKey::from_bytes([4; 32]);
        assert!(matches!(
            get_secret(&mut conn, &other, "a1", "imap_password").await,
            Err(SecretError::Crypto(CryptoError::WrongKey))
        ));

        // Moving the ciphertext to another account fails authentication.
        sqlx::query("UPDATE account_secret SET account_id = 'a2'")
            .execute(&mut *conn)
            .await
            .unwrap();
        assert!(matches!(
            get_secret(&mut conn, &key, "a2", "imap_password").await,
            Err(SecretError::Crypto(CryptoError::Tampered))
        ));
    }
}
