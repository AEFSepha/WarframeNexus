//! Durable snapshots of explicitly saved farm routes. No inventory or goal writes.
use anyhow::{Context, Result, ensure};
use nexus_domain::farm::{NodeRef, RewardRow};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

pub(super) const MAX_SAVED: usize = 20;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const SCHEMA: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Target {
    pub id: String,
    pub label: String,
    /// Requirement at the moment of saving. Not an owned inventory count.
    pub requested: u64,
    pub rewards: Vec<RewardRow>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Stop {
    pub node: Option<NodeRef>,
    pub area: String,
    pub targets: Vec<Target>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Route {
    pub id: u64,
    pub saved_at: i64,
    pub source_at: Option<i64>,
    /// Currently only Normal has verified route tables. Keep mode explicit.
    pub steel_path: bool,
    pub stops: Vec<Stop>,
    pub uncovered: Vec<Target>,
}
type StopIdentity = (String, String, String, String, Vec<String>);

impl Route {
    fn identity(&self) -> Vec<StopIdentity> {
        let mut keys = self
            .stops
            .iter()
            .map(|stop| {
                let (node_id, node, mode) = stop
                    .node
                    .as_ref()
                    .map(|n| {
                        (
                            n.node_id.clone().unwrap_or_default(),
                            n.node.clone(),
                            n.mode.clone(),
                        )
                    })
                    .unwrap_or_default();
                let mut ids = stop
                    .targets
                    .iter()
                    .map(|t| t.id.clone())
                    .collect::<Vec<_>>();
                ids.sort();
                (stop.area.clone(), node_id, node, mode, ids)
            })
            .collect::<Vec<_>>();
        keys.sort();
        keys
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Store {
    version: u32,
    next_id: u64,
    pub routes: Vec<Route>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            version: SCHEMA,
            next_id: 1,
            routes: Vec::new(),
        }
    }
}
impl Store {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.version == SCHEMA,
            "Unsupported farm route file version"
        );
        ensure!(self.routes.len() <= MAX_SAVED, "Too many saved farm routes");
        let mut ids = std::collections::BTreeSet::new();
        for route in &self.routes {
            ensure!(
                route.id > 0 && route.id < self.next_id && ids.insert(route.id),
                "Invalid saved route identity"
            );
            ensure!(
                !route.stops.is_empty() && route.stops.len() <= nexus_domain::farm::MAX_STOPS,
                "Invalid saved route stop count"
            );
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        let meta = match fs::metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        ensure!(
            meta.is_file() && meta.len() <= MAX_FILE_BYTES,
            "Invalid or oversized saved farm route file"
        );
        let bytes = fs::read(path)?;
        ensure!(
            bytes.len() as u64 <= MAX_FILE_BYTES,
            "Oversized saved farm route file"
        );
        let store: Self =
            serde_json::from_slice(&bytes).context("Cannot read saved farm routes")?;
        store.validate()?;
        Ok(store)
    }
    /// Caller installs the returned store in memory only after an atomic save.
    /// Reload first, to reduce lost updates between two application instances.
    pub fn add(path: &Path, mut route: Route) -> Result<(Self, u64)> {
        let mut store = Self::load(path)?;
        if let Some(id) = store.find(&route) {
            return Ok((store, id));
        }
        ensure!(!route.steel_path, "Steel Path route tables unavailable");
        ensure!(store.routes.len() < MAX_SAVED, "Saved route limit reached");
        route.id = store.next_id;
        store.next_id = store
            .next_id
            .checked_add(1)
            .context("Saved route ID exhausted")?;
        let id = route.id;
        store.routes.insert(0, route);
        store.write(path)?;
        Ok((store, id))
    }
    pub fn remove(path: &Path, id: u64) -> Result<Self> {
        let mut store = Self::load(path)?;
        store.routes.retain(|route| route.id != id);
        store.write(path)?;
        Ok(store)
    }
    pub fn find(&self, route: &Route) -> Option<u64> {
        let identity = route.identity();
        self.routes
            .iter()
            .find(|r| r.steel_path == route.steel_path && r.identity() == identity)
            .map(|r| r.id)
    }
    fn write(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self)?;
        ensure!(
            bytes.len() as u64 <= MAX_FILE_BYTES,
            "Saved route file size limit reached"
        );
        let parent = path.parent().context("No saved route folder")?;
        fs::create_dir_all(parent)?;
        // Same-directory temporary file, explicit sync, then replace. A write
        // failure leaves the previously saved file and the UI state untouched.
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), suffix));
        let result = (|| -> Result<()> {
            let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

/// Snapshot only required item IDs/labels and evidence for the selected route.
/// No actual inventory is serialized, and frozen percentages cannot refresh.
pub(super) fn snapshot(
    route: &nexus_domain::farm::Route,
    missing: &BTreeMap<String, u64>,
    label: impl Fn(&str) -> String,
    source_at: Option<i64>,
    saved_at: i64,
) -> Route {
    let target = |id: &str, rewards: Vec<RewardRow>| Target {
        id: id.into(),
        label: label(id),
        requested: missing.get(id).copied().unwrap_or_default(),
        rewards,
    };
    Route {
        id: 0,
        saved_at,
        source_at,
        steel_path: false,
        stops: route
            .stops
            .iter()
            .map(|stop| Stop {
                node: stop.node.clone(),
                area: stop.area.clone(),
                targets: stop
                    .ids()
                    .iter()
                    .map(|id| target(id, stop.rewards.get(id).cloned().unwrap_or_default()))
                    .collect(),
            })
            .collect(),
        uncovered: route
            .uncovered
            .keys()
            .map(|id| target(id, Vec::new()))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route() -> Route {
        let node = NodeRef {
            area: "Mercury".into(),
            node: "Terminus (Caches)".into(),
            mode: "Caches".into(),
            node_id: Some("SolNode28".into()),
            ..Default::default()
        };
        Route {
            id: 0,
            saved_at: 99,
            source_at: Some(42),
            steel_path: false,
            uncovered: vec![],
            stops: vec![Stop {
                area: "Mercury".into(),
                node: Some(node.clone()),
                targets: vec![Target {
                    id: "/Lotus/Neurode".into(),
                    label: "Neurodes".into(),
                    requested: 3,
                    rewards: vec![RewardRow {
                        node,
                        rotation: Some("C".into()),
                        raw_reward: "2X Neurodes".into(),
                        ordinal: 1,
                        quantity: Some(2),
                        chance: Some(5.5),
                        complete_table: true,
                    }],
                }],
            }],
        }
    }
    #[test]
    fn saved_routes_roundtrip_without_recomputing_snapshot() -> Result<()> {
        let path = std::env::temp_dir()
            .join(format!(
                "nexus-saved-farm-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
            ))
            .join("saved-farm-routes.json");
        let (store, id) = Store::add(&path, route())?;
        assert_eq!(store.routes.len(), 1);
        let reopened = Store::load(&path)?;
        assert_eq!(reopened.routes[0].id, id);
        assert_eq!(reopened.routes[0].source_at, Some(42));
        let stop = &reopened.routes[0].stops[0];
        assert_eq!(
            stop.node.as_ref().unwrap().node_id.as_deref(),
            Some("SolNode28")
        );
        assert_eq!(stop.targets[0].requested, 3);
        assert_eq!(stop.targets[0].rewards[0].raw_reward, "2X Neurodes");
        assert_eq!(stop.targets[0].rewards[0].chance, Some(5.5));
        let (_, same) = Store::add(&path, route())?;
        assert_eq!(same, id);
        assert!(Store::remove(&path, id)?.routes.is_empty());
        assert!(Store::load(&path)?.routes.is_empty());
        fs::write(&path, b"invalid json")?;
        assert!(Store::add(&path, route()).is_err());
        assert_eq!(fs::read(&path)?, b"invalid json");
        fs::remove_dir_all(path.parent().unwrap())?;
        Ok(())
    }
}
