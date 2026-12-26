//! Best-effort ownership ledger for regenerable artwork derivatives. Originals,
//! arbitrary files, links and mismatched records are never deleted.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const INDEX_NAME: &str = ".nexus-artwork-index-v1.json";
const INDEX_LIMIT: u64 = 8 * 1024 * 1024;
const MAX_RECORDS: usize = 32768;
pub(super) const DISK_SOFT_LIMIT: u64 = 512 * 1024 * 1024;
pub(super) const DISK_TARGET: u64 = 384 * 1024 * 1024;
pub(super) const KEEP_SECONDS: u64 = 7 * 24 * 60 * 60;
const MAX_DELETIONS: usize = 128;
#[derive(Clone, Copy)]
struct Policy {
    limit: u64,
    target: u64,
    keep: u64,
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn reparse(meta: &Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes junctions and other reparse points, not just symbolic links.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}
fn regular(meta: &Metadata) -> bool {
    meta.is_file() && !reparse(meta)
}
fn derivative_name(name: &str) -> bool {
    name.strip_suffix(".png")
        .is_some_and(|stem| stem.len() == 16 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn original_name(name: &str) -> bool {
    super::catalog_name(name)
        || name
            .strip_prefix("remote-")
            .and_then(|s| s.strip_suffix(".img"))
            .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn derivative_key(key: &str) -> Option<(&str, &str)> {
    let (parent, name) = key.split_once('/')?;
    (matches!(parent, "thumb-v1" | "detail-v1") && derivative_name(name)).then_some((parent, name))
}
fn key_for(root: &Path, path: &Path) -> Option<String> {
    let mut parts = path.strip_prefix(root).ok()?.components();
    let (Some(Component::Normal(parent)), Some(Component::Normal(name)), None) =
        (parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let key = format!("{}/{}", parent.to_str()?, name.to_str()?);
    derivative_key(&key)?;
    Some(key)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    modified_ns: u64,
}
impl Stamp {
    fn from_metadata(meta: &Metadata) -> Option<Self> {
        regular(meta).then_some(Self {
            bytes: meta.len(),
            modified_ns: u64::try_from(
                meta.modified()
                    .ok()?
                    .duration_since(UNIX_EPOCH)
                    .ok()?
                    .as_nanos(),
            )
            .ok()?,
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    stamp: Stamp,
    accessed_at: u64,
    source_name: String,
    source_stamp: Stamp,
}
#[derive(Debug, Serialize, Deserialize)]
struct Index {
    version: u8,
    entries: BTreeMap<String, Record>,
}
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SizeReport {
    pub managed_bytes: u64,
    pub unknown_derivative_bytes: u64,
    pub original_bytes: u64,
    pub reclaimed_bytes: u64,
}
pub(super) struct Ledger {
    root: PathBuf,
    canonical_root: PathBuf,
    index: Index,
    index_stamp: Option<Stamp>,
    dirty: bool,
}
impl Ledger {
    pub(super) fn open(data: &Path) -> Option<Self> {
        let canonical_data = data.canonicalize().ok()?;
        let root = data.join("images");
        fs::create_dir_all(&root).ok()?;
        let meta = fs::symlink_metadata(&root).ok()?;
        if !meta.is_dir() || reparse(&meta) {
            return None;
        }
        let canonical_root = root.canonicalize().ok()?;
        if canonical_root.parent()? != canonical_data {
            return None;
        }
        let index_path = root.join(INDEX_NAME);
        let (index, index_stamp) = match fs::symlink_metadata(&index_path) {
            Ok(meta) => {
                if !regular(&meta) || meta.len() > INDEX_LIMIT {
                    return None;
                }
                let mut bytes = Vec::new();
                File::open(&index_path)
                    .ok()?
                    .take(INDEX_LIMIT + 1)
                    .read_to_end(&mut bytes)
                    .ok()?;
                if bytes.len() as u64 > INDEX_LIMIT {
                    return None;
                }
                let index: Index = serde_json::from_slice(&bytes).ok()?;
                // Never overwrite unknown/future/corrupt formats.
                if index.version != 1
                    || index.entries.len() > MAX_RECORDS
                    || index.entries.iter().any(|(key, record)| {
                        derivative_key(key).is_none() || !original_name(&record.source_name)
                    })
                {
                    return None;
                }
                let stamp = Stamp::from_metadata(&meta)?;
                if Stamp::from_metadata(&fs::symlink_metadata(&index_path).ok()?) != Some(stamp) {
                    return None;
                }
                (index, Some(stamp))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (
                Index {
                    version: 1,
                    entries: BTreeMap::new(),
                },
                None,
            ),
            Err(_) => return None,
        };
        Some(Self {
            root,
            canonical_root,
            index,
            index_stamp,
            dirty: false,
        })
    }
    fn index_unchanged(&self) -> bool {
        match fs::symlink_metadata(self.root.join(INDEX_NAME)) {
            Ok(meta) => {
                Stamp::from_metadata(&meta).is_some_and(|stamp| Some(stamp) == self.index_stamp)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.index_stamp.is_none()
            }
            Err(_) => false,
        }
    }
    fn root_valid(&self) -> bool {
        fs::symlink_metadata(&self.root).is_ok_and(|meta| meta.is_dir() && !reparse(&meta))
            && self.root.canonicalize().ok().as_ref() == Some(&self.canonical_root)
    }
    fn directory(&self, parent: &str) -> Option<PathBuf> {
        if !self.root_valid() || !matches!(parent, "thumb-v1" | "detail-v1") {
            return None;
        }
        let dir = self.root.join(parent);
        let meta = fs::symlink_metadata(&dir).ok()?;
        if !meta.is_dir() || reparse(&meta) {
            return None;
        }
        let resolved = dir.canonicalize().ok()?;
        (resolved.parent()? == self.canonical_root).then_some(dir)
    }
    fn file(&self, key: &str) -> Option<(PathBuf, Stamp)> {
        let (parent, name) = derivative_key(key)?;
        let dir = self.directory(parent)?;
        let path = dir.join(name);
        let stamp = Stamp::from_metadata(&fs::symlink_metadata(&path).ok()?)?;
        let canonical = path.canonicalize().ok()?;
        if canonical.parent()? != dir.canonicalize().ok()? {
            return None;
        }
        Some((path, stamp))
    }

    fn original_stamp(&self, name: &str) -> Option<Stamp> {
        if !self.root_valid() || !original_name(name) {
            return None;
        }
        let path = self.root.join(name);
        let stamp = Stamp::from_metadata(&fs::symlink_metadata(&path).ok()?)?;
        if path.canonicalize().ok()?.parent()? != self.canonical_root {
            return None;
        }
        Some(stamp)
    }
    /// Enrol only a successfully prepared derivative of a validated image.
    pub(super) fn observe(&mut self, path: &Path, source: &Path) {
        self.observe_at(path, source, now_seconds());
    }
    fn observe_at(&mut self, path: &Path, source: &Path, now: u64) {
        let Some(key) = key_for(&self.root, path) else {
            return;
        };
        let Some(name) = source
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| original_name(name))
        else {
            return;
        };
        if source.parent() != Some(self.root.as_path()) {
            return;
        }
        let Some(source_stamp) = self.original_stamp(name) else {
            return;
        };
        let Some((_, stamp)) = self.file(&key) else {
            return;
        };
        if let Some(record) = self.index.entries.get_mut(&key)
            && record.stamp == stamp
            && record.source_name == name
            && record.source_stamp == source_stamp
        {
            if now.saturating_sub(record.accessed_at) >= 60 {
                record.accessed_at = now;
                self.dirty = true;
            }
            return;
        }
        // Untracked assets stay on disk; forgetting a record can never delete it.
        if self.index.entries.len() >= MAX_RECORDS
            && !self.index.entries.contains_key(&key)
            && let Some(old) = self
                .index
                .entries
                .iter()
                .min_by_key(|(_, record)| record.accessed_at)
                .map(|(key, _)| key.clone())
        {
            self.index.entries.remove(&old);
        }
        self.index.entries.insert(
            key,
            Record {
                stamp,
                accessed_at: now,
                source_name: name.to_owned(),
                source_stamp,
            },
        );
        self.dirty = true;
    }
    /// Visible path heartbeats refresh only already-enrolled records; they do not
    /// turn arbitrary user-supplied paths into managed artwork.
    pub(super) fn touch(&mut self, paths: &[PathBuf]) {
        let now = now_seconds();
        for path in paths {
            let Some(key) = key_for(&self.root, path) else {
                continue;
            };
            if let Some(record) = self.index.entries.get_mut(&key)
                && now.saturating_sub(record.accessed_at) >= 60
            {
                record.accessed_at = now;
                self.dirty = true;
            }
        }
    }
    pub(super) fn flush(&mut self) {
        // A second process may have opened this profile or a newer application
        // may have replaced the ledger. Do not overwrite or trust stale records.
        if !self.dirty || !self.root_valid() || !self.index_unchanged() {
            return;
        }
        let path = self.root.join(INDEX_NAME);
        if fs::symlink_metadata(&path).is_ok_and(|meta| !regular(&meta)) {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(&self.index) else {
            return;
        };
        if bytes.len() as u64 > INDEX_LIMIT {
            return;
        }
        // Atomic replacement, with create_new to avoid touching a previous temp
        // or other process's files. A write failure keeps the last good ledger.
        let temp = self.root.join(format!(
            ".nexus-artwork-{}-{}.tmp",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(&temp) else {
            return;
        };
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        if result.is_ok() && self.index_unchanged() && fs::rename(&temp, &path).is_ok() {
            self.index_stamp = fs::symlink_metadata(&path)
                .ok()
                .and_then(|meta| Stamp::from_metadata(&meta));
            self.dirty = false;
        } else {
            let _ = fs::remove_file(&temp);
        }
    }

    pub(super) fn maintain(
        &mut self,
        protected: &[PathBuf],
        still_idle: impl Fn() -> bool,
    ) -> (SizeReport, Vec<PathBuf>) {
        self.maintain_at(
            protected,
            now_seconds(),
            Policy {
                limit: DISK_SOFT_LIMIT,
                target: DISK_TARGET,
                keep: KEEP_SECONDS,
            },
            still_idle,
        )
    }
    fn maintain_at(
        &mut self,
        protected: &[PathBuf],
        now: u64,
        policy: Policy,
        still_idle: impl Fn() -> bool,
    ) -> (SizeReport, Vec<PathBuf>) {
        let mut report = SizeReport::default();
        if !self.root_valid() {
            return (report, vec![]);
        }
        let protected: BTreeSet<_> = protected
            .iter()
            .filter_map(|path| key_for(&self.root, path))
            .collect();
        let mut candidates = Vec::new();
        // Non-recursive scans only in the two application-owned derivative dirs.
        for parent in ["thumb-v1", "detail-v1"] {
            let Some(dir) = self.directory(parent) else {
                continue;
            };
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if !derivative_name(&name) {
                    continue;
                }
                let key = format!("{parent}/{name}");
                // Counting does not require resolving every file. The directory
                // was already validated; links and changed records are skipped,
                // and any deletion performs a full canonical scope check below.
                let Some(stamp) = fs::symlink_metadata(entry.path())
                    .ok()
                    .and_then(|meta| Stamp::from_metadata(&meta))
                else {
                    continue;
                };
                if let Some(record) = self.index.entries.get(&key).filter(|r| r.stamp == stamp) {
                    report.managed_bytes = report.managed_bytes.saturating_add(stamp.bytes);
                    let age = now.saturating_sub(record.accessed_at);
                    let file_age = now.saturating_sub(stamp.modified_ns / 1_000_000_000);
                    if !protected.contains(&key) && age >= policy.keep && file_age >= policy.keep {
                        candidates.push((record.accessed_at, key, stamp));
                    }
                } else {
                    report.unknown_derivative_bytes =
                        report.unknown_derivative_bytes.saturating_add(stamp.bytes);
                }
            }
        }
        // Original downloaded artwork is reported, not deleted.
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if !original_name(name) {
                    continue;
                }
                if let Ok(meta) = fs::symlink_metadata(entry.path())
                    && regular(&meta)
                {
                    report.original_bytes = report.original_bytes.saturating_add(meta.len());
                }
            }
        }
        let mut deleted = Vec::new();
        if still_idle() && self.index_unchanged() && report.managed_bytes > policy.limit {
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            for (_, key, recorded) in candidates.into_iter().take(MAX_DELETIONS) {
                if report.managed_bytes <= policy.target || !still_idle() || !self.index_unchanged()
                {
                    break;
                }
                // Recheck identity, scope and exact stamp immediately before remove.
                if protected.contains(&key) {
                    continue;
                }
                // Regeneration must remain possible offline. A removed or replaced
                // original can leave a derivative as the last local copy; keep it.
                let Some(record) = self.index.entries.get(&key) else {
                    continue;
                };
                if self.original_stamp(&record.source_name) != Some(record.source_stamp) {
                    continue;
                }
                let Some((path, actual)) = self.file(&key) else {
                    continue;
                };
                if actual != recorded {
                    continue;
                }
                if fs::remove_file(&path).is_ok() {
                    report.managed_bytes = report.managed_bytes.saturating_sub(actual.bytes);
                    report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(actual.bytes);
                    self.index.entries.remove(&key);
                    self.dirty = true;
                    deleted.push(path);
                }
            }
        }
        self.flush();
        (report, deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "nexus-artwork-ledger-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("images/thumb-v1")).unwrap();
        fs::create_dir_all(root.join("images/detail-v1")).unwrap();
        root
    }
    #[test]
    fn only_owned_cold_derivatives_are_pruned_and_protection_survives() {
        let root = fixture();
        let images = root.join("images");
        let cold = images.join("thumb-v1/0123456789abcdef.png");
        let protected = images.join("thumb-v1/1123456789abcdef.png");
        let recent = images.join("detail-v1/2123456789abcdef.png");
        let unknown = images.join("thumb-v1/3123456789abcdef.png");
        let changed = images.join("thumb-v1/4123456789abcdef.png");
        let original = images.join("Excalibur.png");
        let missing_original = images.join("Removed.png");
        let orphan = images.join("thumb-v1/5123456789abcdef.png");
        let unrelated = root.join("profile.json");
        for path in [
            &cold,
            &protected,
            &recent,
            &unknown,
            &changed,
            &original,
            &missing_original,
            &orphan,
            &unrelated,
        ] {
            fs::write(path, vec![1; 64]).unwrap();
        }
        let future = now_seconds() + KEEP_SECONDS + 10;
        let mut ledger = Ledger::open(&root).unwrap();
        for path in [&cold, &protected, &changed] {
            ledger.observe_at(path, &original, future - KEEP_SECONDS - 1);
        }
        ledger.observe_at(&recent, &original, future);
        ledger.observe_at(&orphan, &missing_original, future - KEEP_SECONDS - 1);
        ledger.flush();
        let mut ledger = Ledger::open(&root).unwrap();
        fs::write(&changed, b"changed after enrolment").unwrap();
        fs::remove_file(&missing_original).unwrap();
        let policy = Policy {
            limit: 100,
            target: 64,
            keep: KEEP_SECONDS,
        };
        let (_, cancelled) =
            ledger.maintain_at(std::slice::from_ref(&protected), future, policy, || false);
        assert!(cancelled.is_empty());
        let (_, removed) =
            ledger.maintain_at(std::slice::from_ref(&protected), future, policy, || true);
        assert_eq!(removed, vec![cold.clone()]);
        assert!(!cold.exists());
        for path in [
            &protected, &recent, &unknown, &changed, &original, &orphan, &unrelated,
        ] {
            assert!(path.exists(), "{path:?}");
        }
        assert_eq!(ledger.index.entries.len(), 4);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn another_process_index_update_cancels_pruning_and_preserves_new_bytes() {
        let root = fixture();
        let derivative = root.join("images/thumb-v1/0123456789abcdef.png");
        fs::write(&derivative, vec![0; 64]).unwrap();
        let original = root.join("images/Excalibur.png");
        fs::write(&original, vec![1; 64]).unwrap();
        let now = now_seconds() + KEEP_SECONDS + 2;
        let mut ledger = Ledger::open(&root).unwrap();
        ledger.observe_at(&derivative, &original, now - KEEP_SECONDS);
        ledger.flush();
        let index = root.join("images").join(INDEX_NAME);
        let replacement = b"{\"version\":2,\"entries\":{}}";
        fs::write(&index, replacement).unwrap();
        let (_, removed) = ledger.maintain_at(
            &[],
            now,
            Policy {
                limit: 1,
                target: 0,
                keep: KEEP_SECONDS,
            },
            || true,
        );
        assert!(removed.is_empty());
        assert!(derivative.exists());
        assert_eq!(fs::read(&index).unwrap(), replacement);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn malformed_index_and_outside_keys_never_authorize_cleanup() {
        let root = fixture();
        assert!(derivative_key("thumb-v1/../0123456789abcdef.png").is_none());
        assert!(derivative_key("other/0123456789abcdef.png").is_none());
        assert!(derivative_key("thumb-v1/0123456789abcdef.png:other").is_none());
        assert!(derivative_key("thumb-v1/0123456789abcdef.png/extra").is_none());
        let index = root.join("images").join(INDEX_NAME);
        fs::write(&index, b"{invalid").unwrap();
        assert!(Ledger::open(&root).is_none());
        assert_eq!(fs::read(&index).unwrap(), b"{invalid");
        fs::remove_dir_all(root).unwrap();
    }
}
