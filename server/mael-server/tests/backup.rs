use mael_core::crypto::MasterKey;
use mael_core::secrets::put_secret;
use mael_server::backup::{backup, restore};
use mael_server::DB_FILE;
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;

fn account() -> AccountRecord {
    AccountRecord {
        id: "a1".into(),
        user_id: "u1".into(),
        name: "Work".into(),
        email: "me@example.com".into(),
        provider: mael_proto::Provider::Imap,
        color: 2,
        config: serde_json::json!({"host": "imap.example.com"}),
        status: mael_proto::AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    }
}

#[tokio::test]
async fn backup_then_restore_on_a_fresh_directory_reproduces_the_data() {
    let src = tempfile::tempdir().unwrap();
    let key = MasterKey::from_bytes([1; 32]);
    let store = Store::open(&src.path().join(DB_FILE)).await.unwrap();
    let blobs = BlobStore::open(src.path()).await.unwrap();
    {
        let mut conn = store.pool().acquire().await.unwrap();
        upsert_account(&mut conn, &account()).await.unwrap();
        put_secret(&mut conn, &key, "u1", "a1", "imap_password", b"pw")
            .await
            .unwrap();
    }
    let hash = blobs.put_bytes(b"message body").await.unwrap();
    let modseq = store.current_modseq().await.unwrap();

    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("backup");
    let manifest = backup(src.path(), &dest).await.unwrap();
    assert_eq!(manifest.modseq, modseq);
    assert_eq!(manifest.blob_files, 1);
    // A second backup into the same place is refused rather than mixed.
    assert!(backup(src.path(), &dest).await.is_err());

    let fresh = tempfile::tempdir().unwrap();
    let (m, key_ok) = restore(&dest, fresh.path(), &key).await.unwrap();
    assert_eq!(m, manifest);
    assert_eq!(key_ok, Some(true));

    let restored = Store::open(&fresh.path().join(DB_FILE)).await.unwrap();
    assert_eq!(restored.current_modseq().await.unwrap(), modseq);
    let mut conn = restored.pool().acquire().await.unwrap();
    let a = mael_store::accounts::get_account(&mut conn, "a1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(a, account());
    let pw = mael_core::secrets::get_secret(&mut conn, &key, "a1", "imap_password")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pw, b"pw");
    let blobs2 = BlobStore::open(fresh.path()).await.unwrap();
    assert_eq!(blobs2.get_bytes(&hash).await.unwrap(), b"message body");

    // Restoring over an existing database is refused; a wrong key is reported.
    assert!(restore(&dest, fresh.path(), &key).await.is_err());
    let other = tempfile::tempdir().unwrap();
    let (_, key_ok) = restore(&dest, other.path(), &MasterKey::from_bytes([2; 32]))
        .await
        .unwrap();
    assert_eq!(key_ok, Some(false));
}

#[tokio::test]
async fn restore_rejects_non_backups() {
    let dir = tempfile::tempdir().unwrap();
    let key = MasterKey::from_bytes([1; 32]);
    assert!(
        restore(dir.path(), tempfile::tempdir().unwrap().path(), &key)
            .await
            .is_err()
    );
}
