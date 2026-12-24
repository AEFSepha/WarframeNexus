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
        let mut result = report(profile, items);
        result.warnings.extend(warnings);
        Ok(result)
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
