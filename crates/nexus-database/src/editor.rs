use super::*;
use nexus_domain::editor::{self, Draft};
// Preserve exact localized rank effects for the editor and saved-draft hydration.
// Only drop bulky source rows and unrelated localized metadata.
fn compact_editor_metadata(data: &mut serde_json::Value) {
    if let Some(fields) = data.as_object_mut() {
        for key in ["drops", "introduced", "wikiaThumbnail", "description"] {
            fields.remove(key);
        }
        if let Some(localized) = fields
            .get_mut("_ru")
            .and_then(serde_json::Value::as_object_mut)
        {
            localized.retain(|key, _| matches!(key.as_str(), "name" | "levelStats"));
        }
    }
}
impl Database {
    pub async fn editor_mods(&self) -> Result<Vec<CatalogItem>> {
        let rows =
            sqlx::query("SELECT id FROM items WHERE active=1 AND category IN ('Mods','Arcanes') ORDER BY name,id")
                .fetch_all(&self.pool)
                .await?;
        let mut mods = Vec::new();
        for row in rows {
            let id: String = row.get("id");
            if ["/Beginner/", "/Intermediate/", "/Expert/"]
                .iter()
                .any(|s| id.contains(s))
            {
                continue;
            }
            if let Ok(mut item) = self.item(&id).await {
                compact_editor_metadata(&mut item.data);
                mods.push(item);
            }
        }
        Ok(mods)
    }
    pub async fn local_builds(&self) -> Result<Vec<Draft>> {
        sqlx::query_scalar::<_, String>(
            "SELECT payload FROM local_builds ORDER BY updated_at DESC,id",
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|s| Ok(serde_json::from_str(&s)?))
        .collect()
    }
    /// Delete only the version explicitly confirmed by the user.
    pub async fn delete_build(&self, id: &str, revision: u64) -> Result<()> {
        ensure!(
            revision > 0 && revision <= i64::MAX as u64,
            "Некорректная версия билда"
        );
        let affected = sqlx::query("DELETE FROM local_builds WHERE id=? AND revision=?")
            .bind(id)
            .bind(revision as i64)
            .execute(&self.pool)
            .await?
            .rows_affected();
        ensure!(affected == 1, "Билд изменился в другом окне или уже удалён");
        Ok(())
    }
    pub async fn save_build(&self, draft: &Draft, now: i64) -> Result<Draft> {
        editor::validate(draft).map_err(anyhow::Error::msg)?;
        let mut saved = draft.clone();
        saved.revision = saved.revision.checked_add(1).context("Revision overflow")?;
        let payload = serde_json::to_string(&saved)?;
        ensure!(payload.len() <= 2 * 1024 * 1024, "Билд превышает 2 МБ");
        let affected = if draft.revision == 0 {
            sqlx::query("INSERT INTO local_builds(id,revision,updated_at,payload) VALUES(?,?,?,?) ON CONFLICT(id) DO NOTHING").bind(&saved.id).bind(saved.revision as i64).bind(now).bind(payload).execute(&self.pool).await?.rows_affected()
        } else {
            sqlx::query("UPDATE local_builds SET revision=?,updated_at=?,payload=? WHERE id=? AND revision=?").bind(saved.revision as i64).bind(now).bind(payload).bind(&saved.id).bind(draft.revision as i64).execute(&self.pool).await?.rows_affected()
        };
        ensure!(
            affected == 1,
            "Билд изменился в другом окне; откройте сохранённую версию"
        );
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn compact_editor_preserves_exact_localized_rank_rows() {
        let mut data = json!({"uniqueName":"/Lotus/Upgrades/Mods/Warframe/AvatarHealthMaxMod","levelStats":[{"stats":["+45% Health"]}],"drops":[1],"_ru":{"name":"Живучесть","levelStats":[{"stats":["+45% к здоровью"]}],"description":"unneeded"}});
        compact_editor_metadata(&mut data);
        assert_eq!(data["levelStats"][0]["stats"][0], "+45% Health");
        assert_eq!(data["_ru"]["levelStats"][0]["stats"][0], "+45% к здоровью");
        assert_eq!(data["_ru"]["name"], "Живучесть");
        assert!(data.get("drops").is_none());
        assert!(data["_ru"].get("description").is_none());
    }

    #[tokio::test]
    async fn save_conflicts_and_invalid_edits_preserve_latest_snapshot() {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await
                .unwrap(),
        )
        .await
        .unwrap();
        let item = CatalogItem {
            id: "frame".into(),
            name: "Frame".into(),
            name_ru: String::new(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({}),
        };
        let mut upgraded = editor::new_config(&item);
        upgraded["shards"] = json!([
            nexus_domain::editor_upgrades::shard("azure", "armor"),
            nexus_domain::editor_upgrades::shard("topaz", "blast_health")
        ]);
        upgraded["shards"][0]["tauforged"] = true.into();
        upgraded["shards"][1]["progress"] = 70.into();
        upgraded["helminth"] = nexus_domain::editor_upgrades::helminth("defy");
        upgraded["helminth"]["active"] = true.into();
        upgraded["helminth"]["armor"] = 650.into();
        upgraded["helminth"]["slot"] = 2.into();
        let d = Draft {
            id: "local-test".into(),
            revision: 0,
            title: "My build".into(),
            category: "warframes".into(),
            configs: vec![upgraded, editor::new_config(&item)],
            item,
            rules: editor::RULES.into(),
        };
        let saved = db.save_build(&d, 1).await.unwrap();
        assert_eq!(saved.revision, 1);
        assert!(db.save_build(&d, 2).await.is_err());
        let mut changed = saved.clone();
        changed.title = "Latest".into();
        let saved = db.save_build(&changed, 3).await.unwrap();
        assert!(db.save_build(&changed, 4).await.is_err());
        let mut invalid = saved.clone();
        invalid.title.clear();
        assert!(db.save_build(&invalid, 5).await.is_err());
        let rows = db.local_builds().await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].revision, 2);
        assert_eq!(rows[0].title, "Latest");
        assert_eq!(rows[0].configs, saved.configs);
        assert!(db.delete_build(&saved.id, 1).await.is_err());
        assert_eq!(db.local_builds().await.unwrap().len(), 1);
        db.delete_build(&saved.id, saved.revision).await.unwrap();
        assert!(db.local_builds().await.unwrap().is_empty());
        assert!(db.delete_build(&saved.id, saved.revision).await.is_err());
    }
    #[tokio::test]
    async fn riven_arcane_conditions_and_independent_configs_survive_sqlite_roundtrip() {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await
                .unwrap(),
        )
        .await
        .unwrap();
        let items: Vec<CatalogItem> = serde_json::from_str(include_str!(
            "../../nexus-domain/tests/fixtures/editor-effects.json"
        ))
        .unwrap();
        let i = items.iter().find(|i| i.name == "Braton").unwrap().clone();
        let a = items
            .iter()
            .find(|i| i.name == "Primary Merciless")
            .unwrap();
        let mut c = editor::new_config(&i);
        c["slots"]["normal-0"] = nexus_domain::editor_effects::riven(
            &i,
            vec![
                ("Damage".into(), 100.),
                ("Critical Chance".into(), 125.5),
                ("Zoom".into(), -30.),
            ],
            "madurai",
        )
        .unwrap();
        nexus_domain::editor_effects::equip_arcane(&i, &mut c, 0, a.data.clone(), false).unwrap();
        let mut active = c.clone();
        let key = nexus_domain::editor_effects::all_conditions(&active)[0]
            .key
            .clone();
        active["conditions"][key]["stacks"] = 12.into();
        active["scenario"] = json!({"aiming":true,"combo":12,"statusTypes":3,
            "invisible":true,"overshields":true,"wallLatch":true});
        active["externalShards"] = json!([
            nexus_domain::editor_upgrades::shard("violet", "electric_weapon"),
            nexus_domain::editor_upgrades::shard("crimson", "primary_status")
        ]);
        active["externalShards"][0]["tauforged"] = true.into();
        active["externalHelminth"] = nexus_domain::editor_upgrades::helminth("eclipse");
        active["externalHelminth"]["active"] = true.into();
        active["externalHelminth"]["mode"] = "lunar".into();
        active["externalHelminth"]["strength"] = 175.into();
        active["shards"] = json!([{"color":"legacy","stat":"unknown"}]);
        active["helminth"] = json!({"0":{"name":"legacy"}});
        let draft = Draft {
            id: "boosts-test".into(),
            revision: 0,
            title: "Boosts".into(),
            item: i,
            category: "primary".into(),
            configs: vec![c.clone(), active.clone()],
            rules: editor::RULES.into(),
        };
        db.save_build(&draft, 1).await.unwrap();
        let saved = db.local_builds().await.unwrap().pop().unwrap();
        assert_eq!(saved.configs, vec![c, active]);
        let baseline = editor::stats(&saved.item, &saved.configs[0]);
        let active = editor::stats(&saved.item, &saved.configs[1]);
        let mut no_shards = saved.configs[1].clone();
        no_shards["externalShards"] = serde_json::Value::Null;
        no_shards["shards"] = serde_json::Value::Null;
        let without_shards = editor::stats(&saved.item, &no_shards);
        assert_eq!(active.values, without_shards.values);
        assert_eq!(active.damage, without_shards.damage);
        assert_eq!(active.applied, without_shards.applied);
        assert!(
            active
                .values
                .iter()
                .find(|(k, _, _)| k == "Урон / снаряд")
                .unwrap()
                .1
                > baseline
                    .values
                    .iter()
                    .find(|(k, _, _)| k == "Урон / снаряд")
                    .unwrap()
                    .1
        );
        let mut renamed = saved.clone();
        renamed.title = "Renamed legacy build".into();
        let renamed = db.save_build(&renamed, 2).await.unwrap();
        assert_eq!(renamed.configs, saved.configs);
        let mut bad = renamed.clone();
        bad.configs[1]["slots"]["normal-0"]["mod"]["nexusRiven"]["weaponId"] = "wrong".into();
        assert!(db.save_build(&bad, 2).await.is_err());
        assert_eq!(db.local_builds().await.unwrap()[0].revision, 2);
    }
}
