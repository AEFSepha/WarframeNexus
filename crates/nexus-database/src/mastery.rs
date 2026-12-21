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
}
