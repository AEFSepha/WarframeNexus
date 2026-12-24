//! Read-only chart projection of the public SQLite catalogue and existing drop cache.
use super::{Database, decode};
use anyhow::Result;
use nexus_domain::{
    acquisition,
    catalog::CatalogItem,
    star_chart::{self, ChartData, ChartNode},
};
use std::collections::{BTreeMap, BTreeSet};

type RewardLabels = BTreeMap<String, Option<(String, String)>>;
fn register_reward_label(
    unique: &mut RewardLabels,
    common: &mut BTreeMap<String, BTreeSet<String>>,
    key: String,
    id: String,
    ru: String,
) {
    common.entry(key.clone()).or_default().insert(ru.clone());
    unique
        .entry(key)
        .and_modify(|v| {
            if v.as_ref().is_some_and(|(existing, _)| existing != &id) {
                *v = None;
            }
        })
        .or_insert(Some((id, ru)));
}

/// The DE reward tables use 'Lith ... Relic' for Intact and explicit quality for
/// pre-refined drops. Match only a complete known catalogue family and quality.
fn relic_alias(name: &str, ru: &str) -> Option<(String, String)> {
    let (exact, _) = acquisition::relic_aliases(name)?;
    let alias = nexus_domain::farm::key(&exact);
    let label = if ru.is_empty() {
        String::new()
    } else if name == "Requiem Eterna Relic" {
        ru.to_owned()
    } else {
        format!("{ru} · {}", name.rsplit_once(' ')?.1)
    };
    Some((alias, label))
}

impl Database {
    pub async fn star_chart_nodes(&self) -> Result<Vec<ChartNode>> {
        let rows = sqlx::query("SELECT id,name,name_ru,category,description,description_ru,data FROM items WHERE active=1 AND category='Node' ORDER BY id")
            .fetch_all(&self.pool).await?;
        let items = rows
            .into_iter()
            .map(decode)
            .collect::<Result<Vec<CatalogItem>>>()?;
        Ok(star_chart::chart_nodes(&items))
    }
    pub async fn star_chart_data(&self) -> Result<ChartData> {
        let rows=sqlx::query("SELECT id,name,name_ru,category,description,description_ru,data FROM items WHERE active=1 AND category IN ('Node','Resources','Misc') ORDER BY id")
            .fetch_all(&self.pool).await?;
        let items = rows
            .into_iter()
            .map(decode)
            .collect::<Result<Vec<CatalogItem>>>()?;
        let catalog_at = self.stats().await?.last_sync;
        // A malformed or unavailable drop cache is optional, not reason to hide the catalogue.
        // Legacy v2 is not used for map reward probabilities because it lacks scope metadata.
        let drop_table = self
            .cached::<acquisition::Index>(acquisition::CACHE_KEY)
            .await
            .ok()
            .flatten();
        let mut chart = ChartData::from_items(
            &items,
            catalog_at,
            drop_table.as_ref().map(|s| (&s.data, s.fetched_at)),
        );
        if let Some(snapshot) = self
            .cached::<nexus_domain::farm::Index>(nexus_domain::farm::CACHE_KEY)
            .await
            .ok()
            .flatten()
        {
            let labels = sqlx::query_as::<_, (String, String, String, String)>(
                "SELECT id,name,name_ru,category FROM items WHERE active=1 AND category != 'Node'",
            )
            .fetch_all(&self.pool)
            .await?;
            let mut unique = BTreeMap::new();
            let mut common = BTreeMap::new();
            let mut relic_ids = BTreeSet::new();
            for (id, name, ru, category) in labels {
                if category == "Relics" && acquisition::relic_aliases(&name).is_some() {
                    relic_ids.insert(id.clone());
                }
                let key = nexus_domain::farm::key(&name);
                if snapshot.data.contains_key(&key) {
                    register_reward_label(&mut unique, &mut common, key, id.clone(), ru.clone());
                }
                if category == "Relics"
                    && let Some((alias, label)) = relic_alias(&name, &ru)
                    && snapshot.data.contains_key(&alias)
                {
                    register_reward_label(&mut unique, &mut common, alias, id, label);
                }
            }
            // Component reward names require an exact confirmed parent and a raw drop alias,
            // not a fuzzy match for generic Chassis/Systems/Neuroptics names.
            let components=sqlx::query_as::<_, (String,String,String,String,String,String)>(
                "SELECT c.id,c.name,c.name_ru,p.name,p.name_ru,json_extract(CASE WHEN d.type='object' THEN d.value ELSE '{}' END,'$.type') FROM items c JOIN json_each(c.data,'$.parentUniqueNames') parents JOIN items p ON p.id=parents.value JOIN json_each(c.data,'$.drops') d WHERE c.active=1 AND c.category='Components' AND p.active=1 AND d.type='object' AND json_type(CASE WHEN d.type='object' THEN d.value ELSE '{}' END,'$.type')='text' AND c.id NOT LIKE '%Tutorial%' AND c.id NOT LIKE '%/Beginner/%' AND c.id NOT LIKE '/Lotus/StoreItems/%' AND c.id NOT LIKE '%JunctionReward'"
            ).fetch_all(&self.pool).await?;
            for (id, name, ru, parent, parent_ru, raw) in components {
                let key = nexus_domain::farm::key(&raw);
                let exact = nexus_domain::farm::key(&format!("{parent} {name}"));
                let blueprint = nexus_domain::farm::key(&format!("{parent} {name} Blueprint"));
                if !snapshot.data.contains_key(&key) || (key != exact && key != blueprint) {
                    continue;
                }
                let label = if parent_ru.is_empty() || ru.is_empty() {
                    String::new()
                } else if key == blueprint {
                    format!("{parent_ru} · {ru} (чертёж)")
                } else {
                    format!("{parent_ru} · {ru}")
                };
                register_reward_label(&mut unique, &mut common, key, id, label);
            }
            chart.mission_rewards =
                star_chart::chart_mission_rewards(&chart.nodes, &snapshot.data, &unique);
            // The same display translation may be safe even when variant ID is ambiguous.
            // Never fabricate a Library link for this case. Currencies have scoped labels.
            for rewards in chart.mission_rewards.values_mut() {
                for reward in rewards {
                    reward.is_relic = reward
                        .catalog_id
                        .as_ref()
                        .is_some_and(|id| relic_ids.contains(id));
                    if reward.localized_name.is_some() {
                        continue;
                    }
                    let Some((key, _)) = nexus_domain::farm::reward_name(&reward.row.raw_reward)
                    else {
                        continue;
                    };
                    reward.localized_name = common
                        .get(&key)
                        .filter(|names| names.len() == 1)
                        .and_then(|names| names.first())
                        .filter(|name| !name.is_empty())
                        .cloned()
                        .or_else(|| match key.as_str() {
                            "endo" => Some("Эндо".into()),
                            "credits cache" => Some("Кредиты (тайник)".into()),
                            "credits" => Some("Кредиты".into()),
                            _ => None,
                        });
                }
            }
            chart.mission_table_at = Some(snapshot.fetched_at);
        }
        Ok(chart)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn relic_refinement_alias_and_ambiguous_names_are_distinct() {
        assert_eq!(
            relic_alias("Meso Y2 Intact", "Реликвия Мезо Y2"),
            Some(("meso y2 relic".into(), "Реликвия Мезо Y2 · Intact".into()))
        );
        assert_eq!(
            relic_alias("Meso Y2 Radiant", "Реликвия Мезо Y2")
                .unwrap()
                .0,
            "meso y2 relic (radiant)"
        );
        assert!(relic_alias("Void Relic", "Реликвия").is_none());
        let mut unique = RewardLabels::new();
        let mut common = BTreeMap::new();
        register_reward_label(
            &mut unique,
            &mut common,
            "lanthorn".into(),
            "a".into(),
            "Лампа Энтрати".into(),
        );
        register_reward_label(
            &mut unique,
            &mut common,
            "lanthorn".into(),
            "b".into(),
            "Лампа Энтрати".into(),
        );
        assert_eq!(unique["lanthorn"], None);
        assert_eq!(common["lanthorn"].len(), 1);
        register_reward_label(
            &mut unique,
            &mut common,
            "lanthorn".into(),
            "c".into(),
            "Другое".into(),
        );
        assert_eq!(common["lanthorn"].len(), 2);
    }
    #[tokio::test]
    async fn exact_parent_and_drop_alias_localize_component_reward() -> Result<()> {
        let db = Database::init(
            sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item =
            |id: &str, name: &str, ru: &str, category: &str, data: serde_json::Value| CatalogItem {
                id: id.into(),
                name: name.into(),
                name_ru: ru.into(),
                category: category.into(),
                description: String::new(),
                description_ru: String::new(),
                data,
            };
        db.replace_catalog(&[
            item("SolNode104","Fossa","Fossa","Node",json!({"systemName":"Venus","systemIndex":1})),
            item("rhino","Rhino","Рино","Warframes",json!({})),
            item("rhino-chassis","Chassis","Каркас","Components",json!({"parentUniqueNames":["rhino"],"drops":[{"type":"Rhino Chassis Blueprint"}]})),
            item("other-chassis","Chassis","Каркас","Components",json!({"parentUniqueNames":["rhino"],"drops":[{"type":"Other Chassis Blueprint"},"invalid"]})),
        ],123).await?;
        let raw = json!({"missionRewards":{"Venus":{"Fossa":{"gameMode":"Assassination","isEvent":false,"rewards":[{"itemName":"Rhino Chassis Blueprint","chance":38.72},{"itemName":"Other Chassis Blueprint","chance":61.28}]}}}});
        let index = nexus_domain::farm::parse(&raw).unwrap();
        db.cache(
            nexus_domain::farm::CACHE_KEY,
            &nexus_domain::live::Snapshot {
                fetched_at: 125,
                data: index,
            },
        )
        .await?;
        let chart = db.star_chart_data().await?;
        let rows = &chart.mission_rewards["SolNode104"];
        assert_eq!(rows[0].catalog_id.as_deref(), Some("rhino-chassis"));
        assert_eq!(
            rows[0].localized_name.as_deref(),
            Some("Рино · Каркас (чертёж)")
        );
        assert_eq!(rows[0].row.chance, Some(38.72));
        assert_eq!(rows[1].catalog_id, None);
        Ok(())
    }
    #[tokio::test]
    async fn chart_marks_only_exact_relic_reward_as_relic_route() -> Result<()> {
        let db = Database::init(
            sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = |id: &str, name: &str, category: &str, data: serde_json::Value| CatalogItem {
            id: id.into(),
            name: name.into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        };
        db.replace_catalog(
            &[
                item(
                    "SolNode104",
                    "Fossa",
                    "Node",
                    json!({"systemName":"Venus","systemIndex":1}),
                ),
                item("Y2Bronze", "Meso Y2 Intact", "Relics", json!({})),
                item("Y2Platinum", "Meso Y2 Radiant", "Relics", json!({})),
                item("ordinary", "Some Item", "Misc", json!({})),
            ],
            10,
        )
        .await?;
        let raw = json!({"missionRewards":{"Venus":{"Fossa":{"gameMode":"Assassination","rewards":[
            {"itemName":"Meso Y2 Relic","chance":30},
            {"itemName":"Meso Y2 Relic (Radiant)","chance":10},
            {"itemName":"Some Item","chance":60}
        ]}}}});
        db.cache(
            nexus_domain::farm::CACHE_KEY,
            &nexus_domain::live::Snapshot {
                fetched_at: 20,
                data: nexus_domain::farm::parse(&raw).unwrap(),
            },
        )
        .await?;
        let chart = db.star_chart_data().await?;
        let rows = &chart.mission_rewards["SolNode104"];
        for (id, expected) in [
            ("Y2Bronze", true),
            ("Y2Platinum", true),
            ("ordinary", false),
        ] {
            let row = rows
                .iter()
                .find(|r| r.catalog_id.as_deref() == Some(id))
                .unwrap();
            assert_eq!(row.is_relic, expected);
        }
        Ok(())
    }
    #[tokio::test]
    async fn chart_reads_local_catalogue_and_preserves_cache() -> Result<()> {
        let db = Database::init(
            sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let node = CatalogItem {
            id: "SolNode15".into(),
            name: "Pacific".into(),
            name_ru: "Pacific".into(),
            category: "Node".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"systemName":"Earth","systemIndex":2,"nodeType":0,"missionIndex":3,"factionIndex":0,"minEnemyLevel":3,"maxEnemyLevel":6}),
        };
        let resource = CatalogItem {
            id: "test-resource".into(),
            name: "Test Resource".into(),
            name_ru: "Тестовый ресурс".into(),
            category: "Resources".into(),
            description: "Location: Earth".into(),
            description_ru: "Местонахождение: Земля".into(),
            data: json!({"category":"Resources","uniqueName":"test-resource","name":"Test Resource"}),
        };
        db.replace_catalog(&[node, resource], 123).await?;
        let before = db.stats().await?;
        let chart = db.star_chart_data().await?;
        assert_eq!(chart.nodes.len(), 1);
        assert_eq!(chart.resources.len(), 1);
        assert_eq!(chart.resources[0].regions[0].region, 2);
        assert_eq!(chart.catalog_at, Some(123));
        assert!(chart.drop_table_at.is_none());
        assert_eq!(db.star_chart_nodes().await?[0].id, "SolNode15");
        assert_eq!(db.stats().await?.count, before.count);
        assert!(
            db.cached::<acquisition::Index>(acquisition::CACHE_KEY)
                .await?
                .is_none()
        );
        Ok(())
    }
}
