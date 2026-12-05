//! `mael-server backup` and `restore`.
//!
//! A backup directory holds `mael.db` (a consistent SQLite snapshot taken with `VACUUM INTO`,
//! safe while the server runs), a copy of `blobs/`, and `MANIFEST.json`. The master key is
//! deliberately not part of it: keep `MAEL_MASTER_KEY` somewhere separate, because without it
//! sealed account passwords and tokens in the backup cannot be read.

use std::fs;
use std::path::Path;

use anyhow::{bail, Context};
use mael_core::crypto::{CryptoError, MasterKey};
use mael_store::sqlx;
use mael_store::Store;

use crate::DB_FILE;

/// Name of the manifest file inside a backup.
pub const MANIFEST: &str = "MANIFEST.json";

/// What a backup contains, for sanity checks on restore.
#[derive(Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Manifest {
    /// Server version that wrote the backup.
    pub version: String,
    /// Highest modseq in the snapshot.
    pub modseq: u64,
    /// Number of blob files copied.
    pub blob_files: u64,
    /// Creation time, unix seconds.
    pub created_at: u64,
}

fn copy_dir(from: &Path, to: &Path) -> anyhow::Result<u64> {
    fs::create_dir_all(to)?;
    let mut files = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            files += copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).with_context(|| format!("copying {}", src.display()))?;
            files += 1;
        }
    }
    Ok(files)
}

fn is_empty_dir(p: &Path) -> anyhow::Result<bool> {
    Ok(!p.exists() || fs::read_dir(p)?.next().is_none())
}

/// Writes a backup of `data_dir` into `dest` (which must be empty or absent).
pub async fn backup(data_dir: &Path, dest: &Path) -> anyhow::Result<Manifest> {
    if !is_empty_dir(dest)? {
        bail!("backup destination {} is not empty", dest.display());
    }
    fs::create_dir_all(dest)?;
    let store = Store::open(&data_dir.join(DB_FILE)).await?;
    // Database first, blobs second: every blob the snapshot references already exists, and blobs
    // added in between are merely unreferenced extras that garbage collection removes.
    store.backup_to(&dest.join(DB_FILE)).await?;
    let modseq = store.current_modseq().await?;
    store.close().await;
    let blob_src = data_dir.join("blobs");
    let blob_files = if blob_src.exists() {
        let tmp = blob_src.join("tmp");
        let mut n = 0;
        for entry in fs::read_dir(&blob_src)? {
            let entry = entry?;
            if entry.path() == tmp {
                continue;
            }
            let dst = dest.join("blobs").join(entry.file_name());
            if entry.file_type()?.is_dir() {
                n += copy_dir(&entry.path(), &dst)?;
            }
        }
        n
    } else {
        0
    };
    let manifest = Manifest {
        version: crate::VERSION.to_owned(),
        modseq,
        blob_files,
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    };
    fs::write(dest.join(MANIFEST), serde_json::to_vec_pretty(&manifest)?)?;
    Ok(manifest)
}

/// Restores a backup into `data_dir`, which must not contain a database yet. Returns the manifest
/// and whether the configured master key can open the restored secrets (`None`: no secrets stored).
pub async fn restore(
    from: &Path,
    data_dir: &Path,
    key: &MasterKey,
) -> anyhow::Result<(Manifest, Option<bool>)> {
    let manifest: Manifest =
        serde_json::from_slice(&fs::read(from.join(MANIFEST)).with_context(|| {
            format!("{} is not a Mael backup (no {MANIFEST})", from.display())
        })?)?;
    if data_dir.join(DB_FILE).exists() {
        bail!(
            "{} already contains a database; restore into an empty data directory",
            data_dir.display()
        );
    }
    fs::create_dir_all(data_dir)?;
    fs::copy(from.join(DB_FILE), data_dir.join(DB_FILE)).context("copying database")?;
    if from.join("blobs").exists() {
        copy_dir(&from.join("blobs"), &data_dir.join("blobs"))?;
    }
    // Opening applies any newer migrations and checks the file is a valid database.
    let store = Store::open(&data_dir.join(DB_FILE)).await?;
    let sealed: Option<(String, String, Vec<u8>)> =
        sqlx::query_as("SELECT account_id, kind, sealed FROM account_secret LIMIT 1")
            .fetch_optional(store.pool())
            .await?;
    let key_ok = sealed.map(|(account_id, kind, sealed)| {
        let aad = format!("account_secret|{account_id}|{kind}");
        !matches!(
            key.open(&sealed, aad.as_bytes()),
            Err(CryptoError::WrongKey)
        )
    });
    store.close().await;
    Ok((manifest, key_ok))
}
