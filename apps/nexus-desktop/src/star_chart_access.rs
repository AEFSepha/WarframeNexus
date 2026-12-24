//! Local manual map marks, deliberately independent of account/profile and preferences.
//! Keep both paths in one versioned file so a path switch cannot overwrite the other.
use anyhow::{Context, Result, ensure};
use nexus_domain::farm::{Access, Constraints};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const VERSION: u32 = 1;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const FILE_NAME: &str = "star-chart-access.json";

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PathMarks {
    regions: BTreeMap<String, Access>,
    nodes: BTreeMap<String, Access>,
}
impl PathMarks {
    fn capture(constraints: &Constraints) -> Self {
        let explicit = |map: &BTreeMap<String, Access>| {
            map.iter()
                .filter(|(_, access)| **access != Access::Unknown)
                .map(|(key, access)| (key.clone(), access.clone()))
                .collect()
        };
        Self {
            regions: explicit(&constraints.regions),
            nodes: explicit(&constraints.nodes),
        }
    }
    fn apply(self, constraints: &mut Constraints) {
        // Unknown is the default when no entry exists. This does not alter any
        // of the separate session-only route filters or mission preferences.
        constraints.regions = self.regions;
        constraints.nodes = self.nodes;
    }
    fn validate(&self) -> Result<()> {
        for map in [&self.regions, &self.nodes] {
            ensure!(map.len() <= 10_000, "Too many saved Star Chart marks");
            ensure!(
                map.keys().all(|key| !key.is_empty() && key.len() <= 1024),
                "Invalid saved Star Chart mark key"
            );
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedAccess {
    version: u32,
    normal: PathMarks,
    steel: PathMarks,
}
impl SavedAccess {
    fn capture(active: &Constraints, other: &Constraints, steel: bool) -> Self {
        let (normal, steel_path) = if steel {
            (other, active)
        } else {
            (active, other)
        };
        Self {
            version: VERSION,
            normal: PathMarks::capture(normal),
            steel: PathMarks::capture(steel_path),
        }
    }
    fn apply(self, active: &mut Constraints, other: &mut Constraints, steel: bool) {
        if steel {
            self.steel.apply(active);
            self.normal.apply(other);
        } else {
            self.normal.apply(active);
            self.steel.apply(other);
        }
    }
    fn validate(&self) -> Result<()> {
        ensure!(
            self.version == VERSION,
            "Unsupported Star Chart mark format ({})",
            self.version
        );
        self.normal.validate()?;
        self.steel.validate()?;
        Ok(())
    }
}

fn path() -> PathBuf {
    // Same per-installation or NEXUS_DATA_DIR location as app preferences. The
    // separate file isn't overwritten by older releases or preference changes.
    crate::settings_ui::path().with_file_name(FILE_NAME)
}

pub(crate) fn load(active: &mut Constraints, other: &mut Constraints, steel: bool) -> Result<()> {
    load_from(&path(), active, other, steel)
}

pub(crate) fn save(active: &Constraints, other: &Constraints, steel: bool) -> Result<()> {
    save_to(&path(), active, other, steel)
}

fn read_saved(path: &Path) -> Result<Option<SavedAccess>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("Cannot open Star Chart marks"),
    };
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .context("Cannot read Star Chart marks")?;
    ensure!(
        bytes.len() <= MAX_BYTES,
        "Saved Star Chart marks are too large"
    );
    let saved: SavedAccess =
        serde_json::from_slice(&bytes).context("Invalid Star Chart mark file")?;
    saved.validate()?;
    Ok(Some(saved))
}

fn load_from(
    path: &Path,
    active: &mut Constraints,
    other: &mut Constraints,
    steel: bool,
) -> Result<()> {
    // Parse and validate the entire document before touching either path.
    if let Some(saved) = read_saved(path)? {
        saved.apply(active, other, steel);
    }
    Ok(())
}

fn save_to(path: &Path, active: &Constraints, other: &Constraints, steel: bool) -> Result<()> {
    let saved = SavedAccess::capture(active, other, steel);
    saved.validate()?;
    // Refuse to overwrite corrupt or unknown-version files. Marks made in this
    // session still work, but the caller must report the persistence error.
    if read_saved(path)?.as_ref() == Some(&saved) {
        return Ok(());
    }
    let bytes = serde_json::to_vec_pretty(&saved)?;
    ensure!(bytes.len() <= MAX_BYTES, "Star Chart marks are too large");
    fs::create_dir_all(path.parent().context("No Star Chart mark directory")?)?;
    // Unique sibling temp file, durable write, then atomic replacement of the
    // previous file. A failed operation leaves the original intact.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), stamp));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let write = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if write.is_err() {
        let _ = fs::remove_file(&temp);
    }
    write.context("Cannot save Star Chart marks")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let seq = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "nexus-map-marks-{}-{stamp}-{seq}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            for name in [FILE_NAME, "preferences.json", "profile-fixture.txt"] {
                let _ = fs::remove_file(self.0.join(name));
            }
            // No recursive deletion, even in a synthetic test directory.
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn separate_paths_roundtrip_and_keeps_unrelated_files_and_filters() -> Result<()> {
        let dir = TestDir::new();
        let path = dir.0.join(FILE_NAME);
        let preferences = dir.0.join("preferences.json");
        let profile = dir.0.join("profile-fixture.txt");
        fs::write(&preferences, b"unrelated preferences fixture")?;
        fs::write(&profile, b"unrelated profile fixture")?;
        let mut normal = Constraints::default();
        let mut steel = Constraints::default();
        normal.regions.insert("Earth".into(), Access::Open);
        normal
            .nodes
            .insert("E Prime (Earth)".into(), Access::Locked);
        steel.regions.insert("Earth".into(), Access::Locked);
        steel.nodes.insert("E Prime (Earth)".into(), Access::Open);
        steel.nodes.insert("unmarked".into(), Access::Unknown);
        save_to(&path, &normal, &steel, false)?;

        let mut active = Constraints {
            include_unknown: true,
            preferred_mode: Some("Capture".into()),
            ..Default::default()
        };
        let mut other = Constraints::default();
        // Restart while selecting the opposite path: never mix region/node access.
        load_from(&path, &mut active, &mut other, true)?;
        assert_eq!(active.regions.get("Earth"), Some(&Access::Locked));
        assert_eq!(active.nodes.get("E Prime (Earth)"), Some(&Access::Open));
        assert!(!active.nodes.contains_key("unmarked"));
        assert_eq!(other.regions.get("Earth"), Some(&Access::Open));
        assert_eq!(other.nodes.get("E Prime (Earth)"), Some(&Access::Locked));
        assert!(active.include_unknown);
        assert_eq!(active.preferred_mode.as_deref(), Some("Capture"));

        // Re-save after modifying Steel Path; Normal is unchanged.
        active
            .nodes
            .insert("E Prime (Earth)".into(), Access::Unknown);
        save_to(&path, &active, &other, true)?;
        load_from(&path, &mut normal, &mut steel, false)?;
        assert_eq!(normal.nodes.get("E Prime (Earth)"), Some(&Access::Locked));
        assert!(!steel.nodes.contains_key("E Prime (Earth)"));
        assert_eq!(steel.regions.get("Earth"), Some(&Access::Locked));
        assert_eq!(fs::read(&preferences)?, b"unrelated preferences fixture");
        assert_eq!(fs::read(&profile)?, b"unrelated profile fixture");
        Ok(())
    }

    #[test]
    fn failed_load_and_save_do_not_overwrite_unknown_or_corrupt_file() -> Result<()> {
        let dir = TestDir::new();
        let path = dir.0.join(FILE_NAME);
        let mut normal = Constraints::default();
        let mut steel = Constraints::default();
        normal.nodes.insert("E Prime (Earth)".into(), Access::Open);
        load_from(&path, &mut normal, &mut steel, false)?;
        assert!(!path.exists());
        for bytes in [
            b"broken json".as_slice(),
            br#"{"version":2,"normal":{"regions":{},"nodes":{}},"steel":{"regions":{},"nodes":{}}}"#.as_slice(),
        ] {
            fs::write(&path, bytes)?;
            assert!(load_from(&path, &mut normal, &mut steel, false).is_err());
            assert_eq!(normal.nodes.get("E Prime (Earth)"), Some(&Access::Open));
            assert!(steel.nodes.is_empty());
            assert!(save_to(&path, &normal, &steel, false).is_err());
            assert_eq!(fs::read(&path)?, bytes);
        }
        Ok(())
    }
}
