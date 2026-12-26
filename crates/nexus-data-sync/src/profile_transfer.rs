use anyhow::{Context, Result, ensure};
use nexus_database::{
    Database,
    profile::{CREDITS, ProfileChange},
};
use nexus_domain::{
    profile::{Owned, Profile, ProfileView, validate},
    profile_csv,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct ImportRow {
    pub name: String,
    pub before: Option<Owned>,
    pub after: Owned,
}
#[derive(Clone, Debug)]
pub struct ImportPreview {
    pub source: String,
    pub revision: i64,
    pub profile: Profile,
    pub rows: Vec<ImportRow>,
    pub added: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub untouched: usize,
    pub new_goals: usize,
    pub skipped_goals: usize,
    pub settings_changed: bool,
    pub mastery_settings_changed: bool,
    pub mastery_changes: usize,
    pub foundry_changes: usize,
}

pub fn difference(base: &Profile, imported: Profile, source: String) -> Result<ImportPreview> {
    validate(&imported).map_err(anyhow::Error::msg)?;
    let inventory: BTreeMap<_, _> = base
        .inventory
        .iter()
        .map(|i| ((i.item_id.as_str(), i.rank), i))
        .collect();
    let names: BTreeMap<_, _> = imported
        .identities
        .iter()
        .map(|i| (i.id.as_str(), i.name.as_str()))
        .collect();
    let mut rows = Vec::new();
    let mut added = 0;
    let mut changed = 0;
    let mut unchanged = 0;
    for after in &imported.inventory {
        let before = inventory
            .get(&(after.item_id.as_str(), after.rank))
            .copied();
        match before {
            None => added += 1,
            Some(old) if old == after => unchanged += 1,
            _ => changed += 1,
        }
        rows.push(ImportRow {
            name: names[after.item_id.as_str()].into(),
            before: before.cloned(),
            after: after.clone(),
        });
    }
    let key = |g: &nexus_domain::profile::Goal| {
        (
            g.item_id.clone(),
            g.quantity,
            g.priority,
            g.active,
            g.completed,
        )
    };
    let mut goals: BTreeSet<_> = base.goals.iter().map(key).collect();
    let mut new_goals = 0;
    for g in &imported.goals {
        if goals.insert(key(g)) {
            new_goals += 1;
        }
    }
    let identities: BTreeSet<_> = base
        .identities
        .iter()
        .chain(imported.identities.iter())
        .map(|i| i.id.as_str())
        .collect();
    ensure!(
        base.inventory.len() + added <= 100_000
            && base.goals.len() + new_goals <= 1000
            && identities.len() <= 100_000,
        "Объединённый профиль превышает лимит записей или целей"
    );
    let skipped_goals = imported.goals.len() - new_goals;
    let untouched = base.inventory.len() - (imported.inventory.len() - added);
    let settings_changed = base.expand_resources != imported.expand_resources;
    let mastery_settings_changed = imported.mastery.as_ref().is_some_and(|m| {
        base.mastery
            .as_ref()
            .is_none_or(|b| m.passed_rank != b.passed_rank || m.extra_xp != b.extra_xp)
    });
    let old_mastery: BTreeMap<_, _> = base
        .mastery
        .iter()
        .flat_map(|m| &m.records)
        .map(|r| (r.item_id.as_str(), r))
        .collect();
    let mastery_changes = imported
        .mastery
        .iter()
        .flat_map(|m| &m.records)
        .filter(|r| {
            old_mastery
                .get(r.item_id.as_str())
                .is_none_or(|old| *old != *r)
        })
        .count();
    let old_jobs: BTreeMap<_, _> = base
        .foundry
        .iter()
        .flatten()
        .map(|j| (j.id.as_str(), j))
        .collect();
    let foundry_changes = imported
        .foundry
        .iter()
        .flatten()
        .filter(|j| old_jobs.get(j.id.as_str()).is_none_or(|old| *old != *j))
        .count();
    let mut merged_jobs = old_jobs;
    for j in imported.foundry.iter().flatten() {
        merged_jobs.insert(j.id.as_str(), j);
    }
    ensure!(
        merged_jobs.len() <= 5000,
        "Объединённая история кузницы превышает 5000 записей"
    );
    let mut running = BTreeSet::new();
    ensure!(
        merged_jobs
            .values()
            .filter(|j| j.state == "running")
            .all(|j| running.insert(&j.item_id)),
        "После импорта один предмет окажется запущен несколько раз"
    );
    Ok(ImportPreview {
        source,
        revision: base.revision,
        profile: imported,
        rows,
        added,
        changed,
        unchanged,
        untouched,
        new_goals,
        skipped_goals,
        settings_changed,
        mastery_settings_changed,
        mastery_changes,
        foundry_changes,
    })
}

pub async fn prepare(db: &Database, path: &Path) -> Result<ImportPreview> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 32 * 1024 * 1024, "Файл больше 32 МиБ");
    let base = db.profile().await?;
    let mut imported = match path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("json") => {
            serde_json::from_slice::<Profile>(&bytes).context("Неверный JSON профиля")?
        }
        Some("csv") => {
            let mut profile =
                profile_csv::parse(std::str::from_utf8(&bytes).context("CSV должен быть в UTF-8")?)
                    .map_err(anyhow::Error::msg)?;
            // Names never identify an item. Resolve each CSV ID exactly, with support
            // for retained personal objects removed from the current catalog.
            for id in &mut profile.identities {
                ensure!(
                    id.id == CREDITS
                        || db.item(&id.id).await.is_ok()
                        || base.identities.iter().any(|i| i.id == id.id),
                    "Неизвестный item_id в CSV: {}",
                    id.id
                );
                *id = db.profile_identity(&id.id).await?;
            }
            profile.expand_resources = base.expand_resources;
            profile
        }
        _ => anyhow::bail!("Выберите файл .csv или .json"),
    };
    imported.revision = 0; // Exported revision is not a write authorization.
    difference(&base, imported, path.display().to_string())
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}
pub fn output_path(directory: &Path, prefix: &str, extension: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    Ok(directory.join(format!("{prefix}-{stamp}.{extension}")))
}
pub async fn apply(
    db: &Database,
    directory: &Path,
    preview: ImportPreview,
) -> Result<(ProfileView, PathBuf)> {
    let current = db.profile().await?;
    ensure!(
        current.revision == preview.revision,
        "Профиль изменился после предпросмотра. Отмените импорт и откройте файл заново."
    );
    let path = output_path(&directory.join("backups"), "before-import", "json")?;
    write_new(&path, &serde_json::to_vec_pretty(&current)?)?;
    db.change_profile(preview.revision, ProfileChange::Import(preview.profile))
        .await?;
    Ok((db.profile_view().await?, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_domain::profile::{Goal, Identity};
    fn profile() -> Profile {
        Profile {
            identities: vec![Identity {
                id: "item".into(),
                name: "Item".into(),
                category: "Misc".into(),
            }],
            inventory: vec![Owned {
                item_id: "item".into(),
                quantity: 2,
                build_status: "none".into(),
                ..Default::default()
            }],
            goals: vec![Goal {
                id: 1,
                item_id: "item".into(),
                quantity: 1,
                priority: 0,
                active: true,
                completed: false,
            }],
            ..Default::default()
        }
    }
    #[tokio::test]
    async fn preview_apply_backup_stale_revision_and_bad_files() -> Result<()> {
        let folder = output_path(&std::env::temp_dir(), "nexus-transfer-test", "dir")?;
        std::fs::create_dir(&folder)?;
        let db = Database::open(&folder.join("nexus.sqlite3")).await?;
        let mut original = profile();
        original.mastery = Some(nexus_domain::mastery::MasteryData {
            passed_rank: 2,
            extra_xp: 42,
            records: vec![nexus_domain::mastery::MasteryRecord {
                item_id: "item".into(),
                rank: 5,
                gilded: true,
            }],
        });
        original.inventory[0].notes = "original note".into();
        db.change_profile(0, ProfileChange::Import(original.clone()))
            .await?;
        let mut changed = original.clone();
        changed.inventory[0].quantity = 7;
        changed.inventory[0].notes = "new, multiline\nзаметка".into();
        let csv = profile_csv::export(&changed).map_err(anyhow::Error::msg)?;
        let path = folder.join("input.csv");
        write_new(&path, csv.as_bytes())?;
        let prepared = prepare(&db, &path).await?;
        assert_eq!((prepared.changed, prepared.new_goals), (1, 0));
        assert_eq!(db.profile().await?.inventory[0].quantity, 2);
        let stale = prepared.clone();
        let (view, backup) = apply(&db, &folder, prepared).await?;
        assert_eq!(view.profile.inventory[0].quantity, 7);
        assert_eq!(view.profile.goals.len(), 1);
        assert_eq!(view.profile.mastery, original.mastery);
        let saved: Profile = serde_json::from_slice(&std::fs::read(backup)?)?;
        assert_eq!(saved.inventory, original.inventory);
        assert!(apply(&db, &folder, stale).await.is_err());
        assert_eq!(db.profile().await?.revision, 2);
        let repeated = prepare(&db, &path).await?;
        assert_eq!((repeated.changed, repeated.unchanged), (0, 1));
        let bad = folder.join("bad.csv");
        write_new(&bad, csv.replace(",\"7\",", ",\"-1\",").as_bytes())?;
        assert!(prepare(&db, &bad).await.is_err());
        let unknown = folder.join("unknown.csv");
        write_new(
            &unknown,
            csv.replace("\"item\"", "\"unknown-id\"").as_bytes(),
        )?;
        assert!(prepare(&db, &unknown).await.is_err());
        let json = folder.join("profile.json");
        write_new(&json, &serde_json::to_vec(&original)?)?;
        let p = prepare(&db, &json).await?;
        assert_eq!((p.changed, p.new_goals, p.skipped_goals), (1, 0, 1));
        assert_eq!(db.profile().await?.inventory[0].quantity, 7);
        assert_eq!(std::fs::read_dir(folder.join("backups"))?.count(), 1);
        let (restored, _) = apply(&db, &folder, p).await?;
        assert_eq!(restored.profile.inventory, original.inventory);
        assert_eq!(restored.profile.goals.len(), 1);
        assert_eq!(std::fs::read_dir(folder.join("backups"))?.count(), 2);
        drop(db);
        // Test artefacts remain in the unique OS temp directory until OS cleanup.
        Ok(())
    }
    #[tokio::test]
    async fn legacy_profile_merge_does_not_restore_or_modify_local_builds() -> Result<()> {
        use nexus_domain::{
            catalog::CatalogItem,
            editor::{self, Draft},
        };
        let folder = output_path(&std::env::temp_dir(), "nexus-backup-scope-test", "dir")?;
        std::fs::create_dir(&folder)?;
        let db = Database::open(&folder.join("nexus.sqlite3")).await?;
        let original = profile();
        db.change_profile(0, ProfileChange::Import(original.clone()))
            .await?;
        let item = CatalogItem {
            id: "frame".into(),
            name: "Frame".into(),
            name_ru: String::new(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        };
        let draft = Draft {
            id: "backup-scope-build".into(),
            revision: 0,
            title: "Local build".into(),
            category: "warframes".into(),
            configs: vec![editor::new_config(&item)],
            item,
            rules: editor::RULES.into(),
        };
        let initial = db.save_build(&draft, 1).await?;
        let path = folder.join("profile.json");
        write_new(&path, &serde_json::to_vec(&db.profile().await?)?)?;
        let encoded = std::fs::read_to_string(&path)?;
        assert!(!encoded.contains("backup-scope-build"));
        let preview = prepare(&db, &path).await?;
        let mut changed = initial;
        changed.title = "Edited after snapshot".into();
        let latest = db.save_build(&changed, 2).await?;
        let (_, prior) = apply(&db, &folder, preview).await?;
        assert!(!std::fs::read_to_string(prior)?.contains("backup-scope-build"));
        let builds = db.local_builds().await?;
        assert_eq!(builds.len(), 1);
        assert_eq!(
            (
                builds[0].id.as_str(),
                builds[0].title.as_str(),
                builds[0].revision
            ),
            (latest.id.as_str(), latest.title.as_str(), latest.revision)
        );
        assert_eq!(builds[0].configs, latest.configs);
        Ok(())
    }

    #[test]
    fn preview_includes_mastery_settings_and_records() {
        let base = profile();
        let mut imported = base.clone();
        imported.mastery = Some(nexus_domain::mastery::MasteryData {
            passed_rank: 12,
            extra_xp: 123,
            records: vec![nexus_domain::mastery::MasteryRecord {
                item_id: "item".into(),
                rank: 30,
                gilded: true,
            }],
        });
        let p = difference(&base, imported, "json".into()).unwrap();
        assert!(p.mastery_settings_changed);
        assert_eq!(p.mastery_changes, 1);
        let p = difference(&base, base.clone(), "legacy".into()).unwrap();
        assert!(!p.mastery_settings_changed);
        assert_eq!(p.mastery_changes, 0);
    }
    #[test]
    fn preview_counts_changes_and_preserves_absent_variants() {
        let base = profile();
        let mut imported = base.clone();
        imported.inventory[0].notes = "changed without quantity".into();
        imported.inventory.push(Owned {
            rank: 30,
            ..imported.inventory[0].clone()
        });
        imported.goals.push(Goal {
            id: 2,
            ..imported.goals[0].clone()
        });
        let p = difference(&base, imported, "test".into()).unwrap();
        assert_eq!(
            (
                p.added,
                p.changed,
                p.unchanged,
                p.untouched,
                p.new_goals,
                p.skipped_goals
            ),
            (1, 1, 0, 0, 0, 2)
        );
        let mut imported = base.clone();
        imported.inventory.clear();
        imported.goals.clear();
        let p = difference(&base, imported, "test".into()).unwrap();
        assert_eq!(p.untouched, 1);
        let mut imported = base.clone();
        imported.inventory[0].quantity = u64::MAX;
        assert!(difference(&base, imported, "test".into()).is_err());
    }
}

#[cfg(test)]
mod foundry_tests {
    use super::*;
    use nexus_domain::{
        foundry::{Job, Material},
        profile::Identity,
    };
    #[test]
    fn preview_merges_jobs_and_detects_conflicting_parallel_instances() {
        let job = Job {
            id: "a".into(),
            item_id: "gear".into(),
            name: "Gear".into(),
            output: 1,
            seconds: 60,
            manual_duration: false,
            materials: vec![Material {
                id: "ore".into(),
                name: "Ore".into(),
                quantity: 2,
                consumed: true,
            }],
            state: "running".into(),
            started_at: Some(100),
            ends_at: Some(160),
            finished_at: None,
        };
        let base = Profile {
            identities: vec![Identity {
                id: "gear".into(),
                name: "Gear".into(),
                category: "Gear".into(),
            }],
            foundry: Some(vec![job.clone()]),
            ..Default::default()
        };
        let mut imported = base.clone();
        imported.foundry.as_mut().unwrap()[0].state = "completed".into();
        imported.foundry.as_mut().unwrap()[0].finished_at = Some(200);
        assert_eq!(
            difference(&base, imported.clone(), "json".into())
                .unwrap()
                .foundry_changes,
            1
        );
        assert_eq!(
            difference(&base, Profile::default(), "legacy".into())
                .unwrap()
                .foundry_changes,
            0
        );
        imported.foundry = Some(vec![Job {
            id: "b".into(),
            ..job
        }]);
        assert!(difference(&base, imported, "conflict".into()).is_err());
    }
}
