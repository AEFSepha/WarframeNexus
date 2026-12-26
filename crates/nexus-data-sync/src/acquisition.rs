//! Cached reverse index of official drop tables via WFCD's public JSON mirror.
use crate::{Database, Http, live::now};
use anyhow::{Context, Result};
use nexus_domain::{
    acquisition::{self, Index},
    catalog::CatalogItem,
    live::Snapshot,
};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::Mutex;
const KEY: &str = acquisition::CACHE_KEY;
const URL: &str =
    "https://raw.githubusercontent.com/WFCD/warframe-drop-data/gh-pages/data/all.json";
type CachedIndex = (Snapshot<Index>, bool);

/// Exact catalogue parent/part names for matching published reward labels.
/// Avoid duplicating an already-qualified component name or Blueprint suffix.
fn qualified_part_names(parent: &str, part: &str) -> Vec<String> {
    let parent_key = acquisition::key(parent);
    let part_key = acquisition::key(part);
    if parent_key.is_empty() || part_key.is_empty() {
        return Vec::new();
    }
    let full = if part_key == parent_key || part_key.starts_with(&format!("{parent_key} ")) {
        part.to_owned()
    } else {
        format!("{parent} {part}")
    };
    let mut names = vec![full.clone()];
    if !acquisition::key(&full).ends_with(" blueprint") {
        names.push(format!("{full} Blueprint"));
    }
    names
}

#[derive(Clone)]
pub(crate) struct Service {
    db: Database,
    http: Http,
    index: Arc<Mutex<Option<CachedIndex>>>,
    retry_after: Arc<Mutex<i64>>,
}
impl Service {
    pub(crate) fn new(db: Database, http: Http) -> Self {
        Self {
            db,
            http,
            index: Arc::default(),
            retry_after: Arc::default(),
        }
    }
    pub(crate) async fn defer_refresh(&self) {
        if let Ok(mut retry) = self.retry_after.try_lock() {
            *retry = now() + 300;
        }
    }
    /// A fast restart may reuse both exact current-generation indexes, but
    /// never a partial/legacy/future-dated cache or mismatched timestamps.
    pub(crate) async fn reuse_recent(&self, ttl: i64) -> Option<i64> {
        let snapshot = self.db.cached::<Index>(KEY).await.ok()??;
        let farm = self
            .db
            .cached::<nexus_domain::farm::Index>(nexus_domain::farm::CACHE_KEY)
            .await
            .ok()??;
        let current = now();
        if snapshot.fetched_at <= 0
            || snapshot.fetched_at > current
            || snapshot.stale(current, ttl)
            || snapshot.data.len() <= 100
            || farm.data.is_empty()
            || farm.fetched_at != snapshot.fetched_at
        {
            return None;
        }
        let time = snapshot.fetched_at;
        *self.index.lock().await = Some((snapshot, false));
        Some(time)
    }
    pub(crate) async fn refresh(&self) -> Result<()> {
        let bytes = self.http.get(URL).await?;
        let value: Value = serde_json::from_slice(&bytes)?;
        let data = acquisition::parse(&value).context("Изменилась схема таблиц добычи")?;
        anyhow::ensure!(data.len() > 100, "Неполные таблицы добычи");
        let snapshot = Snapshot {
            data,
            fetched_at: now(),
        };
        self.db
            .cache_acquisition_indexes(KEY, &snapshot, &value)
            .await?;
        *self.index.lock().await = Some((snapshot, false));
        Ok(())
    }
    pub(crate) async fn enrich(&self, item: &mut CatalogItem) -> Result<()> {
        let mut guard = self.index.lock().await;
        if guard.is_none() {
            *guard = if let Some(snapshot) = self.db.cached(KEY).await? {
                Some((snapshot, false))
            } else {
                self.db
                    .cached(acquisition::LEGACY_CACHE_KEY)
                    .await?
                    .map(|snapshot| (snapshot, true))
            };
        }
        let mut retry = self.retry_after.lock().await;
        let mut warning = None;
        if guard
            .as_ref()
            .is_none_or(|(s, legacy)| *legacy || s.stale(now(), 86400))
            && now() >= *retry
        {
            let fetch = async {
                let bytes = self.http.get(URL).await?;
                let value: Value = serde_json::from_slice(&bytes)?;
                let data = acquisition::parse(&value).context("Изменилась схема таблиц добычи")?;
                anyhow::ensure!(data.len() > 100, "Неполные таблицы добычи");
                let snapshot = Snapshot {
                    data,
                    fetched_at: now(),
                };
                self.db
                    .cache_acquisition_indexes(KEY, &snapshot, &value)
                    .await?;
                Ok::<_, anyhow::Error>(snapshot)
            }
            .await;
            match fetch {
                Ok(s) => *guard = Some((s, false)),
                Err(e) => {
                    *retry = now() + 300;
                    warning = Some(format!("Таблицы не обновились: {e:#}"));
                }
            }
        }
        let Some((snapshot, legacy)) = guard.as_ref() else {
            anyhow::bail!(
                "{}",
                warning
                    .unwrap_or_else(|| "Таблицы временно недоступны; повтор через 5 минут".into())
            );
        };
        let mut names = if item.category == "Components" {
            Vec::new()
        } else {
            vec![item.name.clone()]
        };
        if item.category == "Relics" {
            names.clear();
        } else if acquisition::is_resource(item) {
            // Resource names are exact; a crafted parent or generic Region Resource is not a drop source.
            names = acquisition::resource_lookup_key(item).into_iter().collect();
        } else if item.data["uniqueName"]
            .as_str()
            .is_some_and(|s| s.contains("Beginner"))
        {
            names.clear();
        } else {
            for reward in item.data["drops"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r["type"].as_str())
            {
                if item.category == "Components"
                    || acquisition::key(reward.split(" (").next().unwrap_or(reward))
                        == acquisition::key(&item.name)
                {
                    names.push(reward.to_owned());
                }
            }
            if item.category != "Components" && item.id.contains("Recipes/") {
                names.push(format!("{} Blueprint", item.name));
            }
            for id in item.data["parentUniqueNames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if let Ok(parent) = self.db.item(id).await {
                    names.extend(qualified_part_names(&parent.name, &item.name));
                }
            }
        }
        // A crafted item may only have published part/blueprint rows. This
        // applies to resources like Forma as well as equipment. Only follow
        // exact recipe IDs and known catalogue component relationships.
        if item.category != "Relics" {
            for id in item.data["components"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["uniqueName"].as_str())
            {
                if let Ok(child) = self.db.item(id).await
                    && child.category == "Components"
                {
                    if child.data["parentUniqueNames"]
                        .as_array()
                        .is_some_and(|parents| {
                            parents
                                .iter()
                                .any(|parent| parent.as_str() == Some(item.id.as_str()))
                        })
                    {
                        names.extend(qualified_part_names(&item.name, &child.name));
                    }
                    names.extend(
                        child.data["drops"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| v["type"].as_str())
                            .map(str::to_owned),
                    );
                }
            }
        }
        names.sort_unstable();
        names.dedup();
        let mut rows = if item.category == "Relics" {
            acquisition::relic_index_sources(&item.name, &snapshot.data)
        } else {
            Vec::new()
        };
        for name in names {
            if let Some(s) = snapshot.data.get(&acquisition::key(&name)) {
                rows.extend(s.iter().cloned());
            }
        }
        if *legacy && acquisition::is_resource(item) {
            rows = rows
                .into_iter()
                .map(acquisition::legacy_resource_row)
                .collect();
        }
        rows.sort_by(|a, b| {
            b.chance
                .partial_cmp(&a.chance)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.location.cmp(&b.location))
                .then(a.reward.cmp(&b.reward))
                .then(a.detail.cmp(&b.detail))
        });
        rows.dedup_by(|a, b| {
            a.location == b.location
                && a.reward == b.reward
                && a.chance == b.chance
                && a.detail == b.detail
                && a.scope == b.scope
        });
        // A missing exact match does not erase the existing embedded catalogue.
        if !rows.is_empty() {
            item.data["_acquisition"] = serde_json::to_value(rows)?;
        }
        item.data["_acquisitionAt"] = snapshot.fetched_at.into();
        item.data["_acquisitionLegacy"] = (*legacy).into();
        if snapshot.stale(now(), 86400) || *legacy {
            item.data["_acquisitionWarning"] = warning
                .unwrap_or_else(|| {
                    if *legacy {
                        "Прежний сохранённый индекс; новый пока недоступен".into()
                    } else {
                        "Сохранённые таблицы старше суток; обновление временно недоступно".into()
                    }
                })
                .into();
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_part_labels_do_not_duplicate_parent_or_blueprint_suffix() {
        assert_eq!(
            qualified_part_names("Rhino Prime", "Neuroptics"),
            vec!["Rhino Prime Neuroptics", "Rhino Prime Neuroptics Blueprint"]
        );
        assert_eq!(
            qualified_part_names("Rhino Prime", "Rhino Prime Blueprint"),
            vec!["Rhino Prime Blueprint"]
        );
        assert_eq!(
            qualified_part_names("Forma", "Blueprint"),
            vec!["Forma Blueprint"]
        );
    }

    use serde_json::json;
    #[tokio::test]
    async fn resource_card_keeps_legacy_cache_offline_without_unscoped_chance() -> Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-acquisition-legacy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&folder)?;
        let db = Database::open(&folder.join("test.sqlite3")).await?;
        let mut item = CatalogItem {
            id: "/Lotus/Types/Items/MiscItems/TestCell".into(),
            name: "Test Cell".into(),
            name_ru: String::new(),
            category: "Misc".into(),
            description: "Location: Saturn".into(),
            description_ru: String::new(),
            data: json!({"category":"Misc","type":"Resource","name":"Test Cell"}),
        };
        let legacy: Index = serde_json::from_value(
            json!({"test cell":[{"location":"Known Enemy","reward":"Test Cell","chance":25.0,"detail":""}]}),
        )?;
        db.cache(
            acquisition::LEGACY_CACHE_KEY,
            &Snapshot {
                fetched_at: 42,
                data: legacy,
            },
        )
        .await?;
        let service = Service::new(db.clone(), Http::new()?);
        service.defer_refresh().await;
        service.enrich(&mut item).await?;
        assert_eq!(item.data["_acquisitionAt"], 42);
        assert_eq!(item.data["_acquisitionLegacy"], true);
        assert_eq!(acquisition::sources(&item.data)[0].chance, None);
        assert_eq!(acquisition::sources(&item.data)[0].location, "Known Enemy");
        assert!(acquisition::resource_guidance(&item).is_some());
        drop(service);
        drop(db);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }

    #[tokio::test]
    async fn cached_tables_resolve_generic_components_and_survive_reopening() -> Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-acquisition-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir_all(&folder)?;
        let db = Database::open(&folder.join("test.sqlite3")).await?;
        let parent = CatalogItem {
            id: "/Lotus/Rhino".into(),
            name: "Rhino".into(),
            name_ru: String::new(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"components":[{"uniqueName":"/Lotus/Recipes/RhinoHelmet"}]}),
        };
        let mut child = CatalogItem {
            id: "/Lotus/Recipes/RhinoHelmet".into(),
            name: "Neuroptics".into(),
            name_ru: String::new(),
            category: "Components".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"parentUniqueNames":["/Lotus/Rhino"],"drops":[{"type":"Rhino Neuroptics Blueprint"}]}),
        };
        db.replace_catalog(&[parent.clone(), child.clone()], now())
            .await?;
        let data=acquisition::parse(&json!({"missionRewards":{"Venus":{"Fossa":{"gameMode":"Assassination","rewards":[{"itemName":"Rhino Neuroptics Blueprint","chance":38.72}]}}}})).unwrap();
        db.cache(
            KEY,
            &Snapshot {
                data,
                fetched_at: now(),
            },
        )
        .await?;
        let service = Service::new(db.clone(), Http::new()?);
        service.enrich(&mut child).await?;
        assert_eq!(acquisition::sources(&child.data)[0].chance, Some(38.72));
        let mut parent = parent;
        // A fresh service reads SQLite, not a network response or in-memory index.
        Service::new(db, Http::new()?).enrich(&mut parent).await?;
        let rows = acquisition::sources(&parent.data);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reward, "Rhino Neuroptics Blueprint");
        assert_eq!(rows[0].location, "Venus/Fossa (Assassination)");
        drop(service);
        // SQLx closes pooled SQLite connections asynchronously on Windows.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        std::fs::remove_dir_all(folder)?;
        Ok(())
    }
}
