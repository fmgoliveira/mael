//! Content-addressed blob store: `<root>/blobs/ab/cd/<sha256>`.
//!
//! Identical content is stored once. Writes stream into a temporary file while hashing, then
//! are renamed into place, so readers never see partial blobs and concurrent puts of the same
//! content are safe. Garbage collection is reference-driven: the caller supplies the set of
//! hashes still referenced (see [`Store::referenced_blobs`](crate::Store::referenced_blobs)).

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use tokio::fs::{self, File};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

/// Handle to the blob directory. Cheap to clone.
#[derive(Debug, Clone)]
pub struct BlobStore {
    root: PathBuf,
}

/// Result of a garbage-collection sweep.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GcReport {
    /// Blobs examined.
    pub scanned: u64,
    /// Blobs deleted.
    pub removed: u64,
    /// Bytes freed.
    pub freed_bytes: u64,
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 15) as usize] as char);
    }
    s
}

/// A blob being written piece by piece; see [`BlobStore::begin`].
pub struct PendingBlob {
    store: BlobStore,
    tmp: PathBuf,
    file: Option<File>,
    hasher: Sha256,
    len: u64,
    max: u64,
}

/// Why a piece could not be added to a [`PendingBlob`].
#[derive(Debug)]
pub enum PutError {
    /// More than the allowed number of bytes arrived (the partial file is already gone).
    TooLarge,
    /// The disk refused.
    Io(io::Error),
}

impl PendingBlob {
    /// Bytes written so far.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether nothing was written yet.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Appends a piece. On error the partial file is removed.
    pub async fn write(&mut self, chunk: &[u8]) -> Result<(), PutError> {
        if self.len + chunk.len() as u64 > self.max {
            self.abort().await;
            return Err(PutError::TooLarge);
        }
        let Some(file) = self.file.as_mut() else {
            return Err(PutError::Io(io::Error::other("blob already closed")));
        };
        if let Err(e) = file.write_all(chunk).await {
            self.abort().await;
            return Err(PutError::Io(e));
        }
        self.hasher.update(chunk);
        self.len += chunk.len() as u64;
        Ok(())
    }

    /// Throws the partial file away (also what happens on any write error).
    pub async fn abort(&mut self) {
        self.file = None;
        let _ = fs::remove_file(&self.tmp).await;
    }

    /// Moves the finished file into place; returns its hash.
    pub async fn finish(mut self) -> io::Result<String> {
        let Some(mut file) = self.file.take() else {
            return Err(io::Error::other("blob already closed"));
        };
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        let hash = hex(&self.hasher.clone().finalize());
        let dest = self.store.path_of(&hash);
        if fs::try_exists(&dest).await? {
            fs::remove_file(&self.tmp).await?;
            return Ok(hash);
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).await?;
        }
        fs::rename(&self.tmp, &dest).await?;
        Ok(hash)
    }
}

/// Whether `s` looks like a blob hash (64 lower-case hex characters). Guards against path tricks.
pub fn is_valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl BlobStore {
    /// Opens the store rooted at `data_dir` (blobs live under `data_dir/blobs`).
    pub async fn open(data_dir: &Path) -> io::Result<Self> {
        let root = data_dir.join("blobs");
        fs::create_dir_all(root.join("tmp")).await?;
        Ok(Self { root })
    }

    fn path_of(&self, hash: &str) -> PathBuf {
        self.root.join(&hash[0..2]).join(&hash[2..4]).join(hash)
    }

    /// Stores everything read from `reader`; returns the content hash.
    pub async fn put<R: AsyncRead + Unpin>(&self, mut reader: R) -> io::Result<String> {
        let tmp = self
            .root
            .join("tmp")
            .join(format!("{}.part", crate::new_id()));
        let mut file = File::create(&tmp).await?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        let result: io::Result<()> = async {
            loop {
                let n = reader.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                file.write_all(&buf[..n]).await?;
            }
            file.flush().await?;
            file.sync_all().await
        }
        .await;
        drop(file);
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp).await;
            return Err(e);
        }
        let hash = hex(&hasher.finalize());
        let dest = self.path_of(&hash);
        if fs::try_exists(&dest).await? {
            fs::remove_file(&tmp).await?;
            return Ok(hash);
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).await?;
        }
        // Rename is atomic and replaces an identical file if another put won the race.
        fs::rename(&tmp, &dest).await?;
        Ok(hash)
    }

    /// Starts a blob that arrives in pieces (a request body), refusing to grow past `max` bytes.
    /// Nothing is visible in the store until [`PendingBlob::finish`].
    pub async fn begin(&self, max: u64) -> io::Result<PendingBlob> {
        let tmp = self
            .root
            .join("tmp")
            .join(format!("{}.part", crate::new_id()));
        let file = File::create(&tmp).await?;
        Ok(PendingBlob {
            store: self.clone(),
            tmp,
            file: Some(file),
            hasher: Sha256::new(),
            len: 0,
            max,
        })
    }

    /// Deletes a blob. Callers must have checked that nothing refers to it
    /// ([`Store::blob_in_use`](crate::Store::blob_in_use)).
    pub async fn remove(&self, hash: &str) -> io::Result<()> {
        if !is_valid_hash(hash) {
            return Ok(());
        }
        match fs::remove_file(self.path_of(hash)).await {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Stores a byte slice; returns the content hash.
    pub async fn put_bytes(&self, data: &[u8]) -> io::Result<String> {
        self.put(data).await
    }

    /// Opens a blob for streaming. Returns `NotFound` for unknown or malformed hashes.
    pub async fn get(&self, hash: &str) -> io::Result<File> {
        if !is_valid_hash(hash) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "invalid blob hash"));
        }
        File::open(self.path_of(hash)).await
    }

    /// Reads a whole blob into memory (for small blobs such as sanitized bodies).
    pub async fn get_bytes(&self, hash: &str) -> io::Result<Vec<u8>> {
        let mut f = self.get(hash).await?;
        let mut out = Vec::new();
        f.read_to_end(&mut out).await?;
        Ok(out)
    }

    /// Whether a blob exists.
    pub async fn exists(&self, hash: &str) -> bool {
        is_valid_hash(hash) && fs::try_exists(self.path_of(hash)).await.unwrap_or(false)
    }

    /// Size in bytes of a stored blob.
    pub async fn size(&self, hash: &str) -> io::Result<u64> {
        if !is_valid_hash(hash) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "invalid blob hash"));
        }
        Ok(fs::metadata(self.path_of(hash)).await?.len())
    }

    /// Deletes every blob not in `referenced` that is at least `min_age` old. The age guard
    /// protects blobs stored moments ago whose database row is not committed yet.
    pub async fn gc(
        &self,
        referenced: &HashSet<String>,
        min_age: Duration,
    ) -> io::Result<GcReport> {
        let mut report = GcReport::default();
        let now = SystemTime::now();
        let mut level1 = fs::read_dir(&self.root).await?;
        while let Some(a) = level1.next_entry().await? {
            if a.file_name() == "tmp" || !a.file_type().await?.is_dir() {
                continue;
            }
            let mut level2 = fs::read_dir(a.path()).await?;
            while let Some(b) = level2.next_entry().await? {
                if !b.file_type().await?.is_dir() {
                    continue;
                }
                let mut files = fs::read_dir(b.path()).await?;
                while let Some(f) = files.next_entry().await? {
                    let name = f.file_name().to_string_lossy().into_owned();
                    if !is_valid_hash(&name) {
                        continue;
                    }
                    report.scanned += 1;
                    if referenced.contains(&name) {
                        continue;
                    }
                    let meta = f.metadata().await?;
                    let old_enough = meta
                        .modified()
                        .ok()
                        .and_then(|m| now.duration_since(m).ok())
                        .is_some_and(|age| age >= min_age);
                    if old_enough {
                        fs::remove_file(f.path()).await?;
                        report.removed += 1;
                        report.freed_bytes += meta.len();
                    }
                }
            }
        }
        // Clean abandoned partial writes older than a day.
        let mut tmp = fs::read_dir(self.root.join("tmp")).await?;
        while let Some(f) = tmp.next_entry().await? {
            let old = f
                .metadata()
                .await?
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age >= Duration::from_secs(86_400));
            if old {
                let _ = fs::remove_file(f.path()).await;
            }
        }
        Ok(report)
    }

    /// Root directory (used by backup).
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn store() -> (tempfile::TempDir, BlobStore) {
        let dir = tempfile::tempdir().unwrap();
        let s = BlobStore::open(dir.path()).await.unwrap();
        (dir, s)
    }

    #[tokio::test]
    async fn put_get_round_trip_and_layout() {
        let (_d, s) = store().await;
        let h = s.put_bytes(b"abc").await.unwrap();
        assert_eq!(
            h,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(s.root().join("ba").join("78").join(&h).exists());
        assert_eq!(s.get_bytes(&h).await.unwrap(), b"abc");
        assert_eq!(s.size(&h).await.unwrap(), 3);
        assert!(s.exists(&h).await);
        assert!(!s.exists(&"0".repeat(64)).await);
    }

    #[tokio::test]
    async fn same_content_uses_one_file() {
        let (_d, s) = store().await;
        let a = s.put_bytes(b"same").await.unwrap();
        let b = s.put_bytes(b"same").await.unwrap();
        assert_eq!(a, b);
        let mut count = 0;
        let mut stack = vec![s.root().to_path_buf()];
        while let Some(p) = stack.pop() {
            for e in std::fs::read_dir(p).unwrap() {
                let e = e.unwrap();
                if e.file_type().unwrap().is_dir() {
                    stack.push(e.path());
                } else {
                    count += 1;
                }
            }
        }
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn concurrent_puts_of_same_blob_are_safe() {
        let (_d, s) = store().await;
        let data = vec![7u8; 300_000];
        let mut tasks = Vec::new();
        for _ in 0..16 {
            let s = s.clone();
            let d = data.clone();
            tasks.push(tokio::spawn(async move { s.put_bytes(&d).await.unwrap() }));
        }
        let mut hashes = HashSet::new();
        for t in tasks {
            hashes.insert(t.await.unwrap());
        }
        assert_eq!(hashes.len(), 1);
        let h = hashes.into_iter().next().unwrap();
        assert_eq!(s.get_bytes(&h).await.unwrap(), data);
    }

    #[tokio::test]
    async fn rejects_path_tricks() {
        let (_d, s) = store().await;
        assert!(s.get("../../etc/passwd").await.is_err());
        assert!(!s.exists("../x").await);
    }

    #[tokio::test]
    async fn gc_removes_only_unreferenced_old_blobs() {
        let (_d, s) = store().await;
        let keep = s.put_bytes(b"keep").await.unwrap();
        let drop_ = s.put_bytes(b"drop").await.unwrap();
        let refs: HashSet<_> = [keep.clone()].into();
        // Too young: nothing is removed.
        let r = s.gc(&refs, Duration::from_secs(3600)).await.unwrap();
        assert_eq!((r.scanned, r.removed), (2, 0));
        let r = s.gc(&refs, Duration::ZERO).await.unwrap();
        assert_eq!((r.removed, r.freed_bytes), (1, 4));
        assert!(s.exists(&keep).await);
        assert!(!s.exists(&drop_).await);
    }
}
