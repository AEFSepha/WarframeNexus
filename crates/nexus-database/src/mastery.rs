use super::*;
use nexus_domain::{
    mastery::{MasteryItem, MasteryReport, report},
    profile::Profile,
};
impl Database {
    pub async fn mastery_report(&self, profile: &Profile) -> Result<MasteryReport> {
        let rows=sqlx::query("SELECT * FROM items WHERE json_extract(data,'$.masterable')=1 AND (active=1 OR id IN(SELECT id FROM user_items))").fetch_all(&self.pool).await?;
        let mut items = Vec::new();
        let mut warnings = Vec::new();
        for row in rows {
            let active: bool = row.get("active");
            let item = decode(row)?;
            match MasteryItem::from_catalog(&item, active) {
                Ok(Some(rule)) => items.push(rule),
                Err(e) => warnings.push(e),
                _ => {}
            }
        }
        let mut relic_names = std::collections::BTreeMap::new();
        match self
            .prime_mission_evidence(&mut items, &mut relic_names)
            .await
        {
            Ok(()) => {}
            Err(e) => warnings.push(format!("Prime availability: {e}")),
        }
        let mut result = report(profile, items);
        result.prime_relic_names = relic_names;
        result.warnings.extend(warnings);
        Ok(result)
    }
    /// Join the cached DE acquisition index with exact catalogue relic identities.
    /// A duplicate relic display name is not an identity: ambiguous matches are
    /// deliberately omitted. The only counted mission rows are positive reward
    /// rolls, excluding event-only tables. No data migration is needed.
    async fn prime_mission_evidence(
        &self,
        items: &mut [MasteryItem],
        relic_names: &mut std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        use nexus_domain::acquisition::{CACHE_KEY, key, relic_aliases};
        use std::collections::{BTreeMap, BTreeSet};
        fn family(id: &str) -> &str {
            ["Bronze", "Silver", "Gold", "Platinum"]
                .into_iter()
                .find_map(|s| id.strip_suffix(s))
                .unwrap_or(id)
        }
        let rows = sqlx::query("SELECT id,name FROM items WHERE active=1 AND category='Relics'")
            .fetch_all(&self.pool)
            .await?;
        let mut aliases = BTreeMap::<String, BTreeSet<String>>::new();
        for row in rows {
            let id: String = row.get("id");
            let name: String = row.get("name");
            if name.ends_with(" Intact") {
                relic_names.insert(id.clone(), name.clone());
            }
            if let Some((exact, _)) = relic_aliases(&name) {
                aliases
                    .entry(key(&exact))
                    .or_default()
                    .insert(family(&id).to_owned());
            }
        }
        let Some(at) =
            sqlx::query_scalar::<_, i64>("SELECT fetched_at FROM http_cache WHERE key=?")
                .bind(CACHE_KEY)
                .fetch_optional(&self.pool)
                .await?
        else {
            return Ok(());
        };
        let keys = sqlx::query_scalar::<_, String>(
            "SELECT k.key FROM http_cache h, json_each(h.data) k WHERE h.key=? AND k.key GLOB '* relic*' AND EXISTS (SELECT 1 FROM json_each(k.value) s WHERE json_extract(s.value,'$.scope')='reward_roll' AND CAST(json_extract(s.value,'$.chance') AS REAL)>0 AND instr(json_extract(s.value,'$.location'),' · событие')=0 AND instr(lower(json_extract(s.value,'$.location')),' · event')=0)",
        ).bind(CACHE_KEY).fetch_all(&self.pool).await?;
        let available: BTreeSet<_> = keys
            .iter()
            .filter_map(|k| aliases.get(k))
            .filter(|ids| ids.len() == 1)
            .flat_map(|ids| ids.iter().cloned())
            .collect();
        if available.is_empty() {
            return Ok(());
        }
        // Resolve actual reward IDs, not stale catalogue vaulted flags or
        // display-name-only component matches. New component drops may omit
        // uniqueName; only an unambiguous exact relic label AND an exact
        // parent-qualified reward ID/name can corroborate that blueprint.
        let rows = sqlx::query(
            "SELECT i.id,json_extract(j.value,'$.item.uniqueName') AS reward,json_extract(j.value,'$.item.name') AS name FROM items i,json_each(i.data,'$.rewards') j WHERE i.active=1 AND i.category='Relics' AND i.name LIKE '% Intact' AND json_type(j.value,'$.item.uniqueName')='text' AND json_type(j.value,'$.item.name')='text'",
        ).fetch_all(&self.pool).await?;
        let mut components = BTreeSet::new();
        let mut rewards = BTreeMap::<String, BTreeSet<(String, String)>>::new();
        for row in rows {
            let id: String = row.get("id");
            let root = family(&id);
            if available.contains(root) {
                let reward: String = row.get("reward");
                let name: String = row.get("name");
                components.insert(reward.clone());
                rewards
                    .entry(root.to_owned())
                    .or_default()
                    .insert((reward, name));
            }
        }
        let rows = sqlx::query(
            "SELECT DISTINCT i.id,json_extract(j.value,'$.uniqueName') AS relic,json_extract(j.value,'$.location') AS location,json_extract(j.value,'$.type') AS reward FROM items i,json_each(i.data,'$.drops') j WHERE i.active=1 AND i.category='Components' AND i.id LIKE '%Component' AND json_type(j.value,'$.type')='text'",
        ).fetch_all(&self.pool).await?;
        for row in rows {
            let id: String = row.get("id");
            let Some(prefix) = id.strip_suffix("Component") else {
                continue;
            };
            let relic: Option<String> = row.get("relic");
            let location: Option<String> = row.get("location");
            let name: String = row.get("reward");
            let root = relic
                .as_deref()
                .filter(|s| s.starts_with("/Lotus/Types/Game/Projections/"))
                .map(family)
                .or_else(|| {
                    location
                        .as_deref()
                        .and_then(|s| aliases.get(&key(s)))
                        .filter(|ids| ids.len() == 1)
                        .and_then(|ids| ids.iter().next().map(String::as_str))
                });
            let Some(root) = root else { continue };
            let bp = format!("{prefix}Blueprint");
            if rewards
                .get(root)
                .is_some_and(|rows| rows.contains(&(bp, name)))
            {
                components.insert(id);
            }
        }
        for item in items.iter_mut().filter(|i| i.prime && i.active) {
            let parts: BTreeSet<_> = item.prime_part_ids.iter().collect();
            let found = parts
                .iter()
                .filter(|id| components.contains(id.as_str()))
                .count();
            item.prime_mission = nexus_domain::prime_vault::MissionEvidence {
                found,
                total: parts.len(),
                snapshot_at: Some(at),
            };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfileChange;
    use nexus_domain::{
        mastery::{MasteryData, MasteryRecord},
        profile::{Identity, Owned},
    };
    #[tokio::test]
    async fn prime_mission_evidence_uses_exact_reward_and_unique_relic_label() -> Result<()> {
        use nexus_domain::{acquisition::CACHE_KEY, live::Snapshot};
        use serde_json::json;
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        fn item(id: &str, name: &str, category: &str, data: serde_json::Value) -> CatalogItem {
            CatalogItem {
                id: id.into(),
                name: name.into(),
                name_ru: String::new(),
                category: category.into(),
                description: String::new(),
                description_ru: String::new(),
                data,
            }
        }
        let part = "/Lotus/Types/Recipes/WarframeRecipes/TestPrimeHelmetComponent";
        let bp = "/Lotus/Types/Recipes/WarframeRecipes/TestPrimeHelmetBlueprint";
        let item_id = "/Lotus/Powersuits/Test/TestPrime";
        let relic = "/Lotus/Types/Game/Projections/T1VoidProjectionTestBronze";
        let source_key = "lith t1 relic";
        let mut catalog = vec![
            item(
                item_id,
                "Test Prime",
                "Warframes",
                json!({"isPrime":true,"masterable":true,"components":[{"uniqueName":part}],"vaulted":true}),
            ),
            item(
                part,
                "Neuroptics",
                "Components",
                json!({"drops":[{"location":"Lith T1 Relic","type":"Test Prime Neuroptics Blueprint","uniqueName":""}]}),
            ),
            item(
                relic,
                "Lith T1 Intact",
                "Relics",
                json!({"rewards":[{"item":{"uniqueName":bp,"name":"Test Prime Neuroptics Blueprint"}}]}),
            ),
        ];
        db.replace_catalog(&catalog, 1).await?;
        db.cache(CACHE_KEY,&Snapshot{fetched_at:42,data:json!({(source_key):[{"scope":"reward_roll","chance":10.0,"location":"Earth/Test (Capture)"}]})}).await?;
        let result = db.mastery_report(&Profile::default()).await?;
        assert_eq!(
            result.prime_relic_names.get(relic).map(String::as_str),
            Some("Lith T1 Intact")
        );
        assert_eq!(
            result.entries[0].item.prime_mission,
            nexus_domain::prime_vault::MissionEvidence {
                found: 1,
                total: 1,
                snapshot_at: Some(42)
            }
        );
        // Same label, different exact relic family: never attribute a drop.
        catalog.push(item(
            "/Lotus/Types/Game/Projections/T1VoidProjectionOtherBronze",
            "Lith T1 Intact",
            "Relics",
            json!({}),
        ));
        db.replace_catalog(&catalog, 2).await?;
        let result = db.mastery_report(&Profile::default()).await?;
        assert_eq!(result.entries[0].item.prime_mission.found, 0);
        // A published event-only row does not establish a normal drop.
        catalog.pop();
        db.replace_catalog(&catalog, 3).await?;
        db.cache(CACHE_KEY,&Snapshot{fetched_at:43,data:json!({(source_key):[{"scope":"reward_roll","chance":10.0,"location":"Earth/Test · событие"}]})}).await?;
        assert_eq!(
            db.mastery_report(&Profile::default()).await?.entries[0]
                .item
                .prime_mission
                .found,
            0
        );
        Ok(())
    }
    #[tokio::test]
    async fn mastery_ledger_revision_import_and_catalog_refresh() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = CatalogItem {
            id: "weapon".into(),
            name: "Weapon".into(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"masterable":true,"type":"Rifle"}),
        };
        let identity = Identity {
            id: item.id.clone(),
            name: item.name.clone(),
            category: item.category.clone(),
        };
        db.replace_catalog(std::slice::from_ref(&item), 1).await?;
        db.change_profile(
            0,
            ProfileChange::Save {
                identity: identity.clone(),
                owned: Owned {
                    item_id: item.id.clone(),
                    rank: 15,
                    quantity: 0,
                    build_status: "none".into(),
                    ..Default::default()
                },
            },
        )
        .await?;
        assert_eq!(db.profile_view().await?.mastery.earned, 1500);
        db.change_profile(
            1,
            ProfileChange::MasterySettings {
                passed_rank: 10,
                extra_xp: 12345,
            },
        )
        .await?;
        db.change_profile(
            2,
            ProfileChange::MasteryRecord {
                identity: identity.clone(),
                record: MasteryRecord {
                    item_id: item.id.clone(),
                    rank: 30,
                    gilded: false,
                },
            },
        )
        .await?;
        let saved = db.profile().await?;
        assert_eq!(db.profile_view().await?.mastery.earned, 3000);
        assert_eq!(saved.mastery.as_ref().unwrap().extra_xp, 12345);
        assert!(
            db.change_profile(
                2,
                ProfileChange::MasterySettings {
                    passed_rank: 11,
                    extra_xp: 0
                }
            )
            .await
            .is_err()
        );
        assert!(
            db.change_profile(
                3,
                ProfileChange::MasteryRecord {
                    identity: identity.clone(),
                    record: MasteryRecord {
                        item_id: item.id.clone(),
                        rank: 41,
                        gilded: false
                    }
                }
            )
            .await
            .is_err()
        );
        assert_eq!(db.profile().await?.revision, 3);
        let mut legacy = serde_json::to_value(&saved)?;
        legacy.as_object_mut().unwrap().remove("mastery");
        let legacy: Profile = serde_json::from_value(legacy)?;
        assert!(legacy.mastery.is_none());
        db.change_profile(3, ProfileChange::Import(legacy)).await?;
        assert_eq!(db.profile().await?.mastery, saved.mastery);
        let mut newer = saved.clone();
        newer.mastery = Some(MasteryData {
            passed_rank: 11,
            extra_xp: 1,
            records: vec![MasteryRecord {
                item_id: item.id.clone(),
                rank: 5,
                gilded: true,
            }],
        });
        db.change_profile(4, ProfileChange::Import(newer)).await?;
        assert_eq!(db.profile_view().await?.mastery.earned, 500);
        db.replace_catalog(
            &[CatalogItem {
                id: "other".into(),
                ..item
            }],
            2,
        )
        .await?;
        let view = db.profile_view().await?;
        assert!(
            view.mastery
                .entries
                .iter()
                .any(|e| e.item.identity.id == "weapon" && !e.item.active && e.earned == 500)
        );
        db.change_profile(
            5,
            ProfileChange::ResetMastery {
                item_id: "weapon".into(),
            },
        )
        .await?;
        assert_eq!(db.profile_view().await?.mastery.earned, 1500);
        assert_eq!(db.profile().await?.inventory, saved.inventory);
        Ok(())
    }
    #[tokio::test]
    async fn bulk_collection_marks_are_atomic_without_overwriting_local_records() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let weapon = CatalogItem {
            id: "owned".into(),
            name: "Owned".into(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"masterable":true,"type":"Rifle"}),
        };
        let missing = CatalogItem {
            id: "missing".into(),
            name: "Missing".into(),
            ..weapon.clone()
        };
        let mech = CatalogItem {
            id: "mech".into(),
            name: "Mech".into(),
            category: "Warframes".into(),
            data: serde_json::json!({"masterable":true,"type":"Necramech"}),
            ..weapon.clone()
        };
        db.replace_catalog(&[weapon.clone(), missing.clone(), mech.clone()], 1)
            .await?;
        let owned_record = Owned {
            item_id: weapon.id.clone(),
            rank: 15,
            quantity: 2,
            locked: true,
            notes: "keep this".into(),
            build_status: "none".into(),
            ..Default::default()
        };
        let missing_record = Owned {
            item_id: missing.id.clone(),
            rank: 0,
            quantity: 0,
            notes: "zero retained".into(),
            blueprint: true,
            build_status: "none".into(),
            ..Default::default()
        };
        for (rev, record, item) in [
            (0, owned_record.clone(), weapon.clone()),
            (1, missing_record.clone(), missing.clone()),
        ] {
            db.change_profile(
                rev,
                ProfileChange::Save {
                    owned: record,
                    identity: Identity {
                        id: item.id,
                        name: item.name,
                        category: item.category,
                    },
                },
            )
            .await?;
        }
        db.change_profile(
            2,
            ProfileChange::BulkCollectionMark {
                item_ids: vec![weapon.id.clone(), missing.id.clone(), missing.id.clone()],
                mastered: false,
            },
        )
        .await?;
        let inventory = db.profile().await?.inventory;
        assert_eq!(inventory.len(), 2);
        assert!(inventory.contains(&owned_record));
        assert!(inventory.contains(&Owned {
            quantity: 1,
            ..missing_record
        }));
        db.change_profile(
            3,
            ProfileChange::BulkCollectionMark {
                item_ids: vec![weapon.id.clone(), mech.id.clone()],
                mastered: true,
            },
        )
        .await?;
        let profile = db.profile().await?;
        assert_eq!(profile.inventory, inventory);
        let records = profile.mastery.as_ref().unwrap().records.clone();
        assert!(records.contains(&MasteryRecord {
            item_id: weapon.id.clone(),
            rank: 30,
            gilded: true
        }));
        assert!(records.contains(&MasteryRecord {
            item_id: mech.id.clone(),
            rank: 40,
            gilded: true
        }));
        assert!(
            db.change_profile(
                4,
                ProfileChange::BulkCollectionMark {
                    item_ids: vec![missing.id.clone(), "zz-invalid".into()],
                    mastered: true
                }
            )
            .await
            .is_err()
        );
        assert!(
            db.change_profile(
                3,
                ProfileChange::BulkCollectionMark {
                    item_ids: vec![missing.id.clone()],
                    mastered: true
                }
            )
            .await
            .is_err()
        );
        let after = db.profile().await?;
        assert_eq!(after.revision, 4);
        assert_eq!(after.inventory, inventory);
        assert_eq!(after.mastery, profile.mastery);
        Ok(())
    }
    #[tokio::test]
    async fn remove_owned_exact_rank_preserves_mastery_and_other_profile_data() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = CatalogItem {
            id: "weapon".into(),
            name: "Weapon".into(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"masterable":true,"type":"Rifle"}),
        };
        let identity = Identity {
            id: item.id.clone(),
            name: item.name.clone(),
            category: item.category.clone(),
        };
        db.replace_catalog(std::slice::from_ref(&item), 1).await?;
        let lower_rank = Owned {
            item_id: item.id.clone(),
            rank: 12,
            quantity: 3,
            notes: "keep this other rank".into(),
            locked: true,
            build_status: "none".into(),
            ..Default::default()
        };
        let higher_rank = Owned {
            rank: 30,
            quantity: 2,
            mastered: true,
            notes: "remove only this row".into(),
            ..lower_rank.clone()
        };
        for (rev, record) in [(0, lower_rank.clone()), (1, higher_rank)] {
            db.change_profile(
                rev,
                ProfileChange::Save {
                    owned: record,
                    identity: identity.clone(),
                },
            )
            .await?;
        }
        db.change_profile(
            2,
            ProfileChange::AddGoal {
                identity: identity.clone(),
            },
        )
        .await?;
        let before = db.profile().await?;
        assert_eq!(db.profile_view().await?.mastery.earned, 3000);
        assert!(
            db.change_profile(
                2,
                ProfileChange::RemoveOwned {
                    item_id: item.id.clone(),
                    rank: 30
                }
            )
            .await
            .is_err()
        );
        assert!(
            db.change_profile(
                3,
                ProfileChange::RemoveOwned {
                    item_id: item.id.clone(),
                    rank: 29
                }
            )
            .await
            .is_err()
        );
        assert_eq!(db.profile().await?.revision, 3);
        db.change_profile(
            3,
            ProfileChange::RemoveOwned {
                item_id: item.id.clone(),
                rank: 30,
            },
        )
        .await?;
        let remaining = db.profile().await?;
        assert_eq!(remaining.inventory, vec![lower_rank]);
        assert_eq!(remaining.goals, before.goals);
        assert_eq!(remaining.identities.len(), before.identities.len());
        assert_eq!(db.item(&item.id).await?.id, item.id);
        assert_eq!(db.profile_view().await?.mastery.earned, 3000);
        assert_eq!(
            remaining.mastery.unwrap().records,
            vec![MasteryRecord {
                item_id: item.id.clone(),
                rank: 30,
                gilded: true
            }]
        );
        // If a player corrects an erroneous XP entry, removal of ownership must not
        // replace their explicit correction with an inferred rank.
        let corrected = MasteryRecord {
            item_id: item.id.clone(),
            rank: 5,
            gilded: true,
        };
        db.change_profile(
            4,
            ProfileChange::MasteryRecord {
                identity,
                record: corrected.clone(),
            },
        )
        .await?;
        db.change_profile(
            5,
            ProfileChange::RemoveOwned {
                item_id: item.id.clone(),
                rank: 12,
            },
        )
        .await?;
        let after = db.profile().await?;
        assert!(after.inventory.is_empty());
        assert_eq!(after.goals, before.goals);
        assert_eq!(after.mastery.unwrap().records, vec![corrected]);
        assert_eq!(db.profile_view().await?.mastery.earned, 500);
        // Existing separate reset remains available for mistaken XP marks.
        db.change_profile(
            6,
            ProfileChange::ResetMastery {
                item_id: item.id.clone(),
            },
        )
        .await?;
        assert_eq!(db.profile_view().await?.mastery.earned, 0);
        Ok(())
    }
}
