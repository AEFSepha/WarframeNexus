use super::*;
use nexus_domain::mastery::{MasteryData, MasteryRecord};
use nexus_domain::profile::*;
use std::collections::{BTreeMap, BTreeSet};
pub const CREDITS: &str = "nexus:credits";
#[derive(Clone, Debug)]
pub enum ProfileChange {
    FoundryAdd {
        item_id: String,
        seconds: Option<u64>,
    },
    FoundryImport {
        item_id: String,
        seconds: u64,
        captured_at: i64,
    },
    FoundryAction {
        id: String,
        action: String,
    },
    Save {
        owned: Owned,
        identity: Identity,
    },
    RemoveOwned {
        item_id: String,
        rank: u32,
    },
    AddGoal {
        identity: Identity,
    },
    UpdateGoal(Goal),
    RemoveGoal {
        id: i64,
        item_id: String,
    },
    ExpandResources(bool),
    Import(Profile),
    MasterySettings {
        passed_rank: u32,
        extra_xp: u64,
    },
    MasteryRecord {
        identity: Identity,
        record: MasteryRecord,
    },
    BulkCollectionMark {
        item_ids: Vec<String>,
        mastered: bool,
    },
    ResetMastery {
        item_id: String,
    },
}
impl Database {
    pub async fn profile(&self) -> Result<Profile> {
        let mut tx = self.pool.begin().await?;
        let state = sqlx::query("SELECT * FROM profile_state WHERE id=1")
            .fetch_one(&mut *tx)
            .await?;
        let mut p = Profile {
            revision: state.get("revision"),
            expand_resources: state.get("expand_resources"),
            mastery: Some(MasteryData {
                passed_rank: state.get::<i64, _>("mastery_rank") as u32,
                extra_xp: state.get::<i64, _>("mastery_extra_xp") as u64,
                records: Vec::new(),
            }),
            ..Default::default()
        };
        p.identities = sqlx::query("SELECT * FROM user_items ORDER BY name,id")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|r| Identity {
                id: r.get("id"),
                name: r.get("name"),
                category: r.get("category"),
            })
            .collect();
        p.inventory = sqlx::query("SELECT * FROM inventory ORDER BY item_id,rank")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|r| Owned {
                item_id: r.get("item_id"),
                rank: r.get::<i64, _>("rank") as u32,
                quantity: r.get::<i64, _>("quantity") as u64,
                mastered: r.get("mastered"),
                locked: r.get("locked"),
                blueprint: r.get("blueprint"),
                build_status: r.get("build_status"),
                notes: r.get("notes"),
            })
            .collect();
        p.goals = sqlx::query("SELECT * FROM goals ORDER BY priority,id")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|r| Goal {
                id: r.get("id"),
                item_id: r.get("item_id"),
                quantity: r.get::<i64, _>("quantity") as u64,
                priority: r.get("priority"),
                active: r.get("active"),
                completed: r.get("completed"),
            })
            .collect();
        p.mastery.as_mut().unwrap().records =
            sqlx::query("SELECT * FROM mastery_records ORDER BY item_id")
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .map(|r| MasteryRecord {
                    item_id: r.get("item_id"),
                    rank: r.get::<i64, _>("rank") as u32,
                    gilded: r.get("gilded"),
                })
                .collect();
        p.foundry = Some(
            sqlx::query_scalar::<_, String>("SELECT payload FROM foundry_jobs ORDER BY rowid")
                .fetch_all(&mut *tx)
                .await?
                .iter()
                .map(|s| serde_json::from_str(s))
                .collect::<std::result::Result<Vec<_>, _>>()?,
        );
        tx.commit().await?;
        Ok(p)
    }
    pub async fn change_profile(&self, revision: i64, change: ProfileChange) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let updated =
            sqlx::query("UPDATE profile_state SET revision=revision+1 WHERE id=1 AND revision=?")
                .bind(revision)
                .execute(&mut *tx)
                .await?;
        ensure!(
            updated.rows_affected() == 1,
            "Профиль изменён в другом окне. Обновите коллекцию и повторите изменение."
        );
        async fn identity(
            tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
            i: &Identity,
        ) -> Result<()> {
            ensure!(
                !i.id.is_empty() && i.id.len() <= 1024 && i.name.len() <= 4096,
                "Неверный предмет"
            );
            sqlx::query("INSERT INTO user_items(id,name,category) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name,category=excluded.category").bind(&i.id).bind(&i.name).bind(&i.category).execute(&mut **tx).await?;
            Ok(())
        }
        async fn owned(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, i: &Owned) -> Result<()> {
            ensure!(i.notes.len() <= 16000, "Слишком длинная заметка");
            sqlx::query("INSERT INTO inventory(item_id,rank,quantity,mastered,locked,blueprint,build_status,notes) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(item_id,rank) DO UPDATE SET quantity=excluded.quantity,mastered=excluded.mastered,locked=excluded.locked,blueprint=excluded.blueprint,build_status=excluded.build_status,notes=excluded.notes").bind(&i.item_id).bind(i.rank as i64).bind(i.quantity as i64).bind(i.mastered).bind(i.locked).bind(i.blueprint).bind(&i.build_status).bind(&i.notes).execute(&mut **tx).await?;
            Ok(())
        }
        async fn mastery_record(
            tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
            r: &MasteryRecord,
        ) -> Result<()> {
            ensure!(r.rank <= 40, "Ранг мастерства предмета должен быть 0–40");
            sqlx::query("INSERT INTO mastery_records(item_id,rank,gilded) VALUES(?,?,?) ON CONFLICT(item_id) DO UPDATE SET rank=excluded.rank,gilded=excluded.gilded").bind(&r.item_id).bind(r.rank as i64).bind(r.gilded).execute(&mut **tx).await?;
            Ok(())
        }
        match change {
            ProfileChange::FoundryAdd { item_id, seconds } => {
                crate::foundry::add(&mut tx, &item_id, seconds).await?
            }
            ProfileChange::FoundryImport {
                item_id,
                seconds,
                captured_at,
            } => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs() as i64;
                crate::foundry::import_running(&mut tx, &item_id, seconds, captured_at, now)
                    .await?;
            }
            ProfileChange::FoundryAction { id, action } => {
                let payload: String =
                    sqlx::query_scalar("SELECT payload FROM foundry_jobs WHERE id=?")
                        .bind(id)
                        .fetch_one(&mut *tx)
                        .await?;
                let mut job: nexus_domain::foundry::Job = serde_json::from_str(&payload)?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs() as i64;
                job.transition(&action, now).map_err(anyhow::Error::msg)?;
                crate::foundry::save(&mut tx, &job).await?;
            }
            ProfileChange::MasterySettings {
                passed_rank,
                extra_xp,
            } => {
                ensure!(
                    passed_rank <= 60 && extra_xp <= 10_000_000,
                    "Неверный ранг или дополнительный XP"
                );
                sqlx::query(
                    "UPDATE profile_state SET mastery_rank=?,mastery_extra_xp=? WHERE id=1",
                )
                .bind(passed_rank as i64)
                .bind(extra_xp as i64)
                .execute(&mut *tx)
                .await?;
            }
            ProfileChange::MasteryRecord {
                identity: id,
                record,
            } => {
                ensure!(id.id == record.item_id, "Неверный предмет мастерства");
                identity(&mut tx, &id).await?;
                mastery_record(&mut tx, &record).await?;
            }
            ProfileChange::BulkCollectionMark { item_ids, mastered } => {
                // A finite, explicitly selected batch; one revision/transaction. Resolve
                // both rank caps and stable identities from the active game catalog.
                let ids: BTreeSet<_> = item_ids.into_iter().collect();
                ensure!(
                    !ids.is_empty() && ids.len() <= 24,
                    "Выберите от 1 до 24 предметов"
                );
                for id in ids {
                    let row = sqlx::query("SELECT * FROM items WHERE id=? AND active=1")
                        .bind(&id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or_else(|| {
                            anyhow::anyhow!("Предмет отсутствует в активном каталоге: {id}")
                        })?;
                    let item = crate::decode(row)?;
                    let rule = nexus_domain::mastery::MasteryItem::from_catalog(&item, true)
                        .map_err(anyhow::Error::msg)?
                        .ok_or_else(|| {
                            anyhow::anyhow!("Предмет не учитывается в мастерстве: {id}")
                        })?;
                    // Do not overwrite an existing user's identity/notes or unrelated rows.
                    sqlx::query("INSERT OR IGNORE INTO user_items(id,name,category) VALUES(?,?,?)")
                        .bind(&id)
                        .bind(&rule.identity.name)
                        .bind(&rule.identity.category)
                        .execute(&mut *tx)
                        .await?;
                    if mastered {
                        // Explicitly confirmed full XP, including gilding where applicable.
                        // Never lower an existing historical rank or imply ownership.
                        sqlx::query("INSERT INTO mastery_records(item_id,rank,gilded) VALUES(?,?,1) ON CONFLICT(item_id) DO UPDATE SET rank=max(mastery_records.rank,excluded.rank),gilded=1")
                            .bind(&id)
                            .bind(i64::from(rule.max_rank))
                            .execute(&mut *tx)
                            .await?;
                    } else {
                        let already_owned: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory WHERE item_id=? AND quantity>0 AND build_status!='building')")
                            .bind(&id)
                            .fetch_one(&mut *tx)
                            .await?;
                        if !already_owned {
                            let building: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory WHERE item_id=? AND build_status='building')")
                                .bind(&id)
                                .fetch_one(&mut *tx)
                                .await?;
                            ensure!(!building, "Предмет уже отмечен в изготовлении: {id}");
                            sqlx::query("INSERT INTO inventory(item_id,rank,quantity,mastered,locked,blueprint,build_status,notes) VALUES(?,0,1,0,0,0,'none','') ON CONFLICT(item_id,rank) DO UPDATE SET quantity=max(inventory.quantity,1)")
                                .bind(&id)
                                .execute(&mut *tx)
                                .await?;
                        }
                    }
                }
            }
            ProfileChange::ResetMastery { item_id } => {
                sqlx::query("DELETE FROM mastery_records WHERE item_id=?")
                    .bind(item_id)
                    .execute(&mut *tx)
                    .await?;
            }
            ProfileChange::Save {
                owned: i,
                identity: id,
            } => {
                ensure!(
                    i.item_id == id.id && i.quantity <= 1_000_000_000_000,
                    "Неверное количество/предмет"
                );
                identity(&mut tx, &id).await?;
                owned(&mut tx, &i).await?;
            }
            ProfileChange::RemoveOwned { item_id, rank } => {
                // Ownership is not mastery. Preserve any XP history inferred from
                // this item before removing its exact inventory row. An explicit
                // mastery record always takes precedence and is never overwritten.
                let before: (i64, bool) = sqlx::query_as("SELECT coalesce(max(rank),0),coalesce(max(mastered),0) FROM inventory WHERE item_id=?")
                    .bind(&item_id).fetch_one(&mut *tx).await?;
                ensure!(
                    sqlx::query("DELETE FROM inventory WHERE item_id=? AND rank=?")
                        .bind(&item_id)
                        .bind(i64::from(rank))
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                        == 1,
                    "Запись коллекции не найдена. Обновите коллекцию."
                );
                let manual: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM mastery_records WHERE item_id=?)",
                )
                .bind(&item_id)
                .fetch_one(&mut *tx)
                .await?;
                if !manual
                    && let Some(row) = sqlx::query("SELECT * FROM items WHERE id=?")
                        .bind(&item_id)
                        .fetch_optional(&mut *tx)
                        .await?
                {
                    let active: bool = row.get("active");
                    let item = crate::decode(row)?;
                    if let Ok(Some(rule)) =
                        nexus_domain::mastery::MasteryItem::from_catalog(&item, active)
                    {
                        let after: (i64, bool) = sqlx::query_as("SELECT coalesce(max(rank),0),coalesce(max(mastered),0) FROM inventory WHERE item_id=?")
                            .bind(&item_id).fetch_one(&mut *tx).await?;
                        let history = |(highest, mastered): (i64, bool)| {
                            (
                                if mastered {
                                    rule.max_rank
                                } else {
                                    (highest as u32).min(rule.max_rank)
                                },
                                !rule.gilding || mastered,
                            )
                        };
                        let (old_rank, old_gilded) = history(before);
                        let (new_rank, new_gilded) = history(after);
                        if old_rank > new_rank || (old_gilded && !new_gilded && old_rank > 0) {
                            mastery_record(
                                &mut tx,
                                &MasteryRecord {
                                    item_id,
                                    rank: old_rank,
                                    gilded: old_gilded,
                                },
                            )
                            .await?;
                        }
                    }
                }
                // user_items is intentionally kept: goals, history and other ranks
                // still refer to it. Only inventory ownership was removed.
            }
            ProfileChange::AddGoal { identity: id } => {
                let count: i64 = sqlx::query_scalar("SELECT count(*) FROM goals")
                    .fetch_one(&mut *tx)
                    .await?;
                ensure!(count < 1000, "Достигнут предел 1000 целей");
                identity(&mut tx, &id).await?;
                let priority: i64 =
                    sqlx::query_scalar("SELECT coalesce(max(priority),-1)+1 FROM goals")
                        .fetch_one(&mut *tx)
                        .await?;
                sqlx::query("INSERT INTO goals(item_id,quantity,priority,active,completed) VALUES(?,1,?,1,0)").bind(&id.id).bind(priority).execute(&mut *tx).await?;
            }
            ProfileChange::UpdateGoal(g) => {
                ensure!(
                    g.quantity > 0 && g.quantity <= 1_000_000,
                    "Количество цели должно быть от 1 до 1000000"
                );
                ensure!(sqlx::query("UPDATE goals SET quantity=?,priority=?,active=?,completed=? WHERE id=? AND item_id=?").bind(g.quantity as i64).bind(g.priority).bind(g.active).bind(g.completed).bind(g.id).bind(&g.item_id).execute(&mut *tx).await?.rows_affected()==1,"Цель не найдена");
            }
            ProfileChange::RemoveGoal { id, item_id } => {
                // Remove only this goal. Inventory, independent Foundry jobs,
                // saved farm routes and user_items remain intact.
                ensure!(id > 0 && !item_id.is_empty(), "Неверная цель");
                let affected = sqlx::query("DELETE FROM goals WHERE id=? AND item_id=?")
                    .bind(id)
                    .bind(&item_id)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
                ensure!(affected == 1, "Цель не найдена или уже удалена");
            }
            ProfileChange::ExpandResources(value) => {
                sqlx::query("UPDATE profile_state SET expand_resources=? WHERE id=1")
                    .bind(value)
                    .execute(&mut *tx)
                    .await?;
            }
            ProfileChange::Import(p) => {
                validate(&p).map_err(anyhow::Error::msg)?;
                // Merge by stable identity; never erase unrelated local entries/goals.
                sqlx::query("UPDATE profile_state SET expand_resources=? WHERE id=1")
                    .bind(p.expand_resources)
                    .execute(&mut *tx)
                    .await?;
                for i in &p.identities {
                    identity(&mut tx, i).await?;
                }
                for i in &p.inventory {
                    owned(&mut tx, i).await?;
                }
                if let Some(m) = &p.mastery {
                    sqlx::query(
                        "UPDATE profile_state SET mastery_rank=?,mastery_extra_xp=? WHERE id=1",
                    )
                    .bind(m.passed_rank as i64)
                    .bind(m.extra_xp as i64)
                    .execute(&mut *tx)
                    .await?;
                    for r in &m.records {
                        mastery_record(&mut tx, r).await?;
                    }
                }
                if let Some(jobs) = &p.foundry {
                    // Validate the final merged queue, allowing atomic state swaps on import.
                    for j in jobs {
                        sqlx::query("DELETE FROM foundry_jobs WHERE id=?")
                            .bind(&j.id)
                            .execute(&mut *tx)
                            .await?;
                    }
                    for j in jobs {
                        crate::foundry::save(&mut tx, j).await?;
                    }
                }
                for g in &p.goals {
                    sqlx::query("INSERT INTO goals(item_id,quantity,priority,active,completed) SELECT ?,?,?,?,? WHERE NOT EXISTS(SELECT 1 FROM goals WHERE item_id=? AND quantity=? AND priority=? AND active=? AND completed=?)").bind(&g.item_id).bind(g.quantity as i64).bind(g.priority).bind(g.active).bind(g.completed).bind(&g.item_id).bind(g.quantity as i64).bind(g.priority).bind(g.active).bind(g.completed).execute(&mut *tx).await?;
                }
            }
        }
        let counts: (i64, i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM goals), (SELECT count(*) FROM inventory), (SELECT count(*) FROM user_items)").fetch_one(&mut *tx).await?;
        ensure!(
            counts.0 <= 1000 && counts.1 <= 100_000 && counts.2 <= 100_000,
            "Превышен предел размера профиля"
        );
        let foundry_count: i64 = sqlx::query_scalar("SELECT count(*) FROM foundry_jobs")
            .fetch_one(&mut *tx)
            .await?;
        ensure!(
            foundry_count <= 5000,
            "Достигнут предел 5000 записей кузницы"
        );
        tx.commit().await?;
        Ok(())
    }
    pub async fn profile_identity(&self, id: &str) -> Result<Identity> {
        if id == CREDITS {
            return Ok(Identity {
                id: id.into(),
                name: "Кредиты".into(),
                category: "Resources".into(),
            });
        }
        if let Ok(item) = self.item(id).await {
            return Ok(Identity {
                id: item.id,
                name: if item.name_ru.is_empty() {
                    item.name
                } else {
                    item.name_ru
                },
                category: item.category,
            });
        }
        if let Some(r) = sqlx::query("SELECT * FROM user_items WHERE id=?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
        {
            return Ok(Identity {
                id: r.get("id"),
                name: r.get("name"),
                category: r.get("category"),
            });
        }
        // Missing ingredient identity remains explicit, never guessed into another item.
        Ok(Identity {
            id: id.into(),
            name: id.rsplit('/').next().unwrap_or(id).into(),
            category: "Components".into(),
        })
    }
    pub async fn profile_view(&self) -> Result<ProfileView> {
        self.profile_view_from(self.profile().await?).await
    }

    /// A read-only hypothetical target, allocated after the existing goals.
    pub async fn target_view(&self, item_id: &str) -> Result<(ProfileView, i64, bool)> {
        let mut profile = self.profile().await?;
        if let Some(goal) = profile
            .goals
            .iter()
            .filter(|g| g.item_id == item_id && g.active && !g.completed)
            .min_by_key(|g| (g.priority, g.id))
        {
            let id = goal.id;
            return Ok((self.profile_view_from(profile).await?, id, false));
        }
        let id = profile
            .goals
            .iter()
            .map(|g| g.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .context("Goal ID overflow")?;
        if !profile.identities.iter().any(|i| i.id == item_id) {
            profile
                .identities
                .push(self.profile_identity(item_id).await?);
        }
        profile.goals.push(Goal {
            id,
            item_id: item_id.into(),
            quantity: 1,
            priority: i64::MAX,
            active: true,
            completed: false,
        });
        Ok((self.profile_view_from(profile).await?, id, true))
    }

    /// Recalculate a specific existing active goal, never a title/name match.
    pub async fn companion_goal_view(&self, goal_id: i64) -> Result<(CatalogItem, ProfileView)> {
        let profile = self.profile().await?;
        let goal = profile
            .goals
            .iter()
            .find(|g| g.id == goal_id && g.active && !g.completed)
            .context("Goal is no longer active")?;
        let item = self.item(&goal.item_id).await?;
        Ok((item, self.profile_view_from(profile).await?))
    }

    /// Batch read exact IDs only. Archived catalogue records remain available for
    /// already-owned relics; this is not evidence that they currently drop.
    pub async fn companion_items(&self, ids: &[String]) -> Result<Vec<CatalogItem>> {
        ensure!(ids.len() <= 5000, "Too many companion item identities");
        let json = serde_json::to_string(ids)?;
        sqlx::query("SELECT * FROM items WHERE id IN (SELECT value FROM json_each(?))")
            .bind(json)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(decode)
            .collect()
    }

    async fn profile_view_from(&self, mut profile: Profile) -> Result<ProfileView> {
        // Refresh display names in the read-only view by exact catalogue ID; the
        // persisted profile (and imported labels if the catalogue is unavailable) is untouched.
        let current_names: BTreeMap<String, String> = sqlx::query("SELECT items.id, CASE WHEN items.name_ru <> '' THEN items.name_ru ELSE items.name END AS display_name FROM items JOIN user_items ON user_items.id=items.id")
            .fetch_all(&self.pool).await?.into_iter().map(|row| (row.get("id"), row.get("display_name"))).collect();
        for identity in &mut profile.identities {
            if let Some(name) = current_names.get(&identity.id) {
                identity.name.clone_from(name);
            }
        }
        let mut recipes = BTreeMap::new();
        let mut planner_sources = BTreeMap::new();
        let mut planner_resource_guidance = BTreeMap::new();
        let mut planner_resource_keys = BTreeMap::new();
        let mut planner_source_times = BTreeMap::new();
        let mut queue: Vec<_> = profile
            .goals
            .iter()
            .filter(|g| g.active && !g.completed)
            .map(|g| g.item_id.clone())
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = queue.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            ensure!(seen.len() <= 5000, "Слишком большой граф целей");
            let mut r = Recipe {
                name: self.profile_identity(&id).await?.name,
                known: id == CREDITS,
                output: 1,
                ..Default::default()
            };
            if let Ok(item) = self.item(&id).await {
                // An official set of alternative recipes without a selected exact
                // blueprint is not a verified terminal farming requirement.
                r.known = !item.data["_officialRecipeIds"]
                    .as_array()
                    .is_some_and(|ids| {
                        ids.len() > 1 && item.data["_recipeBlueprintId"].as_str().is_none()
                    });
                if let Some(guidance) = nexus_domain::acquisition::resource_guidance(&item) {
                    planner_resource_guidance.insert(id.clone(), guidance);
                }
                if let Some(key) = nexus_domain::acquisition::resource_lookup_key(&item) {
                    planner_resource_keys.insert(id.clone(), key);
                }
                let mut sources = nexus_domain::acquisition::sources(&item.data);
                sources.truncate(3);
                if !sources.is_empty() {
                    planner_sources.insert(id.clone(), sources);
                }
                r.resource = item.category == "Resources"
                    || item.data["type"].as_str() == Some("Resource")
                    || (id.starts_with("/Lotus/Types/Items/MiscItems/")
                        && item.data["masterable"].as_bool() != Some(true));
                r.output = item.data["buildQuantity"].as_u64().unwrap_or(1).max(1);
                r.seconds = item.data["buildTime"].as_u64().unwrap_or(0);
                for c in item.data["components"].as_array().into_iter().flatten() {
                    let child = c["uniqueName"]
                        .as_str()
                        .context("Нет uniqueName компонента рецепта")?;
                    let count = c["itemCount"].as_u64().unwrap_or(1);
                    ensure!(
                        count > 0 && count <= 1_000_000_000_000,
                        "Неверное количество ингредиента"
                    );
                    let reusable = item.data["consumeOnBuild"].as_bool() == Some(false)
                        && (child.ends_with("Blueprint") || c["_recipeBlueprint"] == true);
                    r.ingredients.push(Ingredient {
                        id: child.into(),
                        quantity: count,
                        consumed: !reusable,
                    });
                    queue.push(child.into());
                }
                if !r.ingredients.is_empty()
                    && let Some(price) = item.data["buildPrice"].as_u64().filter(|n| *n > 0)
                {
                    r.ingredients.push(Ingredient {
                        id: CREDITS.into(),
                        quantity: price,
                        consumed: true,
                    });
                    queue.push(CREDITS.into());
                }
            }
            recipes.insert(id, r);
        }
        let plan = plan(&profile, &recipes).map_err(anyhow::Error::msg)?;
        // Read only relevant named resource rows from the existing parsed drop-table
        // cache in one bounded query; no HTTP or full-index deserialization during
        // profile edits. Unavailable cache must never prevent collection loading.
        planner_resource_keys.retain(|id, _| plan.missing.contains_key(id));
        if !planner_resource_keys.is_empty() {
            let keys: BTreeSet<_> = planner_resource_keys.values().collect();
            let keys_json = serde_json::to_string(&keys)?;
            if let Ok(rows) = sqlx::query("SELECT j.key AS resource_name, j.value AS sources, c.fetched_at, c.key AS cache_key FROM http_cache c,json_each(c.data) j WHERE c.key=COALESCE((SELECT key FROM http_cache WHERE key=?),?) AND j.key IN (SELECT value FROM json_each(?))")
                .bind(nexus_domain::acquisition::CACHE_KEY)
                .bind(nexus_domain::acquisition::LEGACY_CACHE_KEY)
                .bind(keys_json)
                .fetch_all(&self.pool)
                .await
            {
                let mut by_name = BTreeMap::new();
                for row in rows {
                    let name: String = row.get("resource_name");
                    let raw: String = row.get("sources");
                    let at: i64 = row.get("fetched_at");
                    let cache_key: String = row.get("cache_key");
                    let legacy = cache_key == nexus_domain::acquisition::LEGACY_CACHE_KEY;
                    if let Ok(mut sources) = serde_json::from_str::<Vec<nexus_domain::acquisition::Source>>(&raw) {
                        if legacy {
                            sources = sources.into_iter().map(nexus_domain::acquisition::legacy_resource_row).collect();
                            sources.sort_by(|a,b| b.chance.partial_cmp(&a.chance).unwrap_or(std::cmp::Ordering::Equal).then(a.location.cmp(&b.location)));
                        }
                        sources.truncate(3);
                        if !sources.is_empty() {
                            by_name.insert(name, (sources, (at, legacy)));
                        }
                    }
                }
                for (id, name) in planner_resource_keys {
                    if let Some((sources, at)) = by_name.get(&name) {
                        planner_sources.insert(id.clone(), sources.clone());
                        planner_source_times.insert(id, *at);
                    }
                }
            }
        }
        let mastery = self.mastery_report(&profile).await?;
        let foundry_needs =
            nexus_domain::foundry::requirements(profile.foundry.as_deref().unwrap_or_default());
        let farm = self
            .farm_view(&plan, &planner_resource_guidance)
            .await
            .unwrap_or_default();
        Ok(ProfileView {
            farm,
            planner_resource_guidance,
            planner_source_times,
            planner_sources,
            foundry_needs,
            profile,
            plan,
            recipes,
            mastery,
        })
    }

    /// Same validated payload/timestamp for the display and route caches. A
    /// partial/failed refresh leaves both previously saved indices intact.
    pub async fn cache_acquisition_indexes(
        &self,
        key: &str,
        snapshot: &nexus_domain::live::Snapshot<nexus_domain::acquisition::Index>,
        raw: &serde_json::Value,
    ) -> Result<()> {
        let farm = nexus_domain::farm::parse(raw).context("Missing structured mission rewards")?;
        let entries = [
            (key, serde_json::to_string(&snapshot.data)?),
            (nexus_domain::farm::CACHE_KEY, serde_json::to_string(&farm)?),
        ];
        let mut tx = self.pool.begin().await?;
        for (key, data) in entries {
            sqlx::query("INSERT INTO http_cache(key,fetched_at,data) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET fetched_at=excluded.fetched_at,data=excluded.data")
                .bind(key).bind(snapshot.fetched_at).bind(data).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn farm_view(
        &self,
        plan: &nexus_domain::profile::Plan,
        guidance: &BTreeMap<String, nexus_domain::acquisition::ResourceGuidance>,
    ) -> Result<nexus_domain::farm::Data> {
        use nexus_domain::{farm, star_chart};
        let mut result = farm::Data::default();
        if plan.missing.is_empty() {
            return Ok(result);
        }
        let nodes = self.star_chart_nodes().await?;
        let region_names: BTreeSet<_> = nodes.iter().map(|n| n.region_en.clone()).collect();
        result.fetched_at = sqlx::query_scalar("SELECT fetched_at FROM http_cache WHERE key=?")
            .bind(farm::CACHE_KEY)
            .fetch_optional(&self.pool)
            .await?;
        let mut candidates: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for id in plan
            .missing
            .keys()
            .filter(|id| id.as_str() != CREDITS)
            .take(1000)
        {
            if let Some(g) = guidance.get(id) {
                result.guidance.insert(id.clone(), g.english.clone());
                if !g.blueprint_vendor && g.official_reference.is_none() {
                    let regions = farm::regions(&g.english, &region_names);
                    if !regions.is_empty() {
                        result.regional.insert(id.clone(), regions);
                    }
                }
            }
            if result.fetched_at.is_none() {
                continue;
            }
            let Ok(item) = self.item(id).await else {
                continue;
            };
            if item.id.contains("Tutorial")
                || item.id.contains("/Beginner/")
                || item.id.starts_with("/Lotus/StoreItems/")
                || item.id.ends_with("JunctionReward")
            {
                continue;
            }
            let mut keys = BTreeSet::<String>::new();
            if item.category == "Components" {
                // Generic component labels are ambiguous. A raw reward must be
                // explicitly named by this exact item's drop data and its known parent.
                let names: BTreeSet<_> = item.data["drops"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r["type"].as_str())
                    .map(farm::key)
                    .collect();
                for parent_id in item.data["parentUniqueNames"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r.as_str())
                {
                    if let Ok(parent) = self.item(parent_id).await {
                        for alias in [
                            format!("{} {}", parent.name, item.name),
                            format!("{} {} Blueprint", parent.name, item.name),
                        ] {
                            let alias = farm::key(&alias);
                            if names.contains(&alias) {
                                keys.insert(alias);
                            }
                        }
                    }
                }
            } else {
                // Do not guess among same-named catalogue IDs. Exclude only the
                // explicitly recognized tutorial/store/Junction reward copies.
                let count:i64=sqlx::query_scalar("SELECT count(*) FROM items WHERE active=1 AND name=? COLLATE NOCASE AND id NOT LIKE '%Tutorial%' AND id NOT LIKE '%/Beginner/%' AND id NOT LIKE '/Lotus/StoreItems/%' AND id NOT LIKE '%JunctionReward'")
                    .bind(&item.name).fetch_one(&self.pool).await?;
                if count == 1 && farm::key(&item.name) != "region resource" {
                    keys.insert(farm::key(&item.name));
                }
            }
            for k in keys {
                candidates.entry(k).or_default().insert(id.clone());
            }
        }
        candidates.retain(|_, ids| ids.len() == 1);
        if candidates.is_empty() {
            return Ok(result);
        }
        let keys_json = serde_json::to_string(&candidates.keys().collect::<Vec<_>>())?;
        let rows=sqlx::query("SELECT j.key AS reward_name,j.value AS source_rows FROM http_cache c,json_each(c.data) j WHERE c.key=? AND j.key IN (SELECT value FROM json_each(?))")
            .bind(farm::CACHE_KEY).bind(keys_json).fetch_all(&self.pool).await?;
        for row in rows {
            let name: String = row.get("reward_name");
            let raw: String = row.get("source_rows");
            let Some(id) = candidates.get(&name).and_then(|ids| ids.first()) else {
                continue;
            };
            let Ok(mut sources) = serde_json::from_str::<Vec<farm::RewardRow>>(&raw) else {
                continue;
            };
            for source in &mut sources {
                let name = if source.node.mode == "Caches" {
                    source
                        .node
                        .node
                        .strip_suffix(" (Caches)")
                        .unwrap_or(&source.node.node)
                } else {
                    &source.node.node
                };
                if let Some(node) = star_chart::resolve_node(&nodes, &source.node.area, name) {
                    source.node.node_id = Some(node.id.clone());
                    source.node.access_region = Some(node.region_en.clone());
                }
            }
            result.exact.entry(id.clone()).or_default().extend(sources);
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn farm_sources_match_exact_missing_ids_and_cache_age() -> Result<()> {
        use nexus_domain::{acquisition, farm, live::Snapshot};
        use serde_json::json;
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let node = CatalogItem {
            id: "SolNode28".into(),
            name: "Terminus".into(),
            name_ru: "Terminus".into(),
            category: "Node".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"systemName":"Mercury","systemIndex":0}),
        };
        let resource = CatalogItem {
            id: "/Lotus/Types/Items/MiscItems/TestOre".into(),
            name: "Test Ore".into(),
            name_ru: "Руда".into(),
            category: "Resources".into(),
            description: "Location: Mercury".into(),
            description_ru: String::new(),
            data: json!({"type":"Resource"}),
        };
        let goal = CatalogItem {
            id: "goal".into(),
            name: "Goal".into(),
            name_ru: String::new(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"components":[{"uniqueName":resource.id,"itemCount":3}]}),
        };
        db.replace_catalog(&[node, resource.clone(), goal], 1)
            .await?;
        db.change_profile(
            0,
            ProfileChange::AddGoal {
                identity: db.profile_identity("goal").await?,
            },
        )
        .await?;
        let raw = json!({"missionRewards":{"Mercury":{"Terminus (Caches)":{"gameMode":"Caches","isEvent":false,"rewards":{"C":[{"itemName":"2X Test Ore","chance":10.},{"itemName":"Other","chance":90.}]}}}}});
        let snapshot = Snapshot {
            data: acquisition::parse(&raw).unwrap(),
            fetched_at: 42,
        };
        db.cache_acquisition_indexes(acquisition::CACHE_KEY, &snapshot, &raw)
            .await?;
        let view = db.profile_view().await?;
        assert_eq!(view.farm.fetched_at, Some(42));
        let rows = &view.farm.exact[&resource.id];
        assert_eq!(rows[0].node.node_id.as_deref(), Some("SolNode28"));
        assert_eq!(rows[0].rotation.as_deref(), Some("C"));
        assert_eq!(rows[0].quantity, Some(2));
        assert_eq!(rows[0].chance, Some(10.));
        assert_eq!(view.farm.regional[&resource.id], ["Mercury"]);
        assert_eq!(view.plan.missing[&resource.id], 3);
        let invalid = json!({"missionRewards":{}});
        assert!(
            db.cache_acquisition_indexes(
                acquisition::CACHE_KEY,
                &Snapshot {
                    data: snapshot.data,
                    fetched_at: 84
                },
                &invalid
            )
            .await
            .is_err()
        );
        assert_eq!(db.profile_view().await?.farm.fetched_at, Some(42));
        let mut access = farm::Constraints::default();
        access.nodes.insert("SolNode28".into(), farm::Access::Open);
        let routes = farm::suggest(&view.farm, &view.plan.missing, &access);
        assert_eq!(routes.routes[0].covered.len(), 1);
        assert_eq!(db.profile().await?.revision, 1);
        Ok(())
    }
    #[tokio::test]
    async fn planner_resource_guidance_and_cached_sources_keep_exact_scope_and_age() -> Result<()> {
        use nexus_domain::{
            acquisition::{self, SourceScope},
            live::Snapshot,
        };
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let resource = CatalogItem {
            id: "/Lotus/Types/Items/MiscItems/TestCell".into(),
            name: "Test Cell".into(),
            name_ru: "Тестовый элемент".into(),
            category: "Misc".into(),
            description: "Description\n\nLocation: Saturn".into(),
            description_ru: "Описание\n\nМестонахождение: Сатурн".into(),
            data: serde_json::json!({"category":"Misc","type":"Resource","name":"Test Cell"}),
        };
        let goal = CatalogItem {
            id: "goal".into(),
            name: "Goal".into(),
            name_ru: String::new(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"components":[{"uniqueName":resource.id,"itemCount":2}]}),
        };
        db.replace_catalog(&[resource.clone(), goal], 1).await?;
        db.change_profile(
            0,
            ProfileChange::AddGoal {
                identity: db.profile_identity("goal").await?,
            },
        )
        .await?;
        let old_index: acquisition::Index = serde_json::from_value(
            serde_json::json!({"test cell":[{"location":"Known Enemy","reward":"Test Cell","chance":25.0,"detail":""},{"location":"Saturn/Test (Defense) · ротация A","reward":"Test Cell","chance":17.0,"detail":""}]}),
        )?;
        db.cache(
            acquisition::LEGACY_CACHE_KEY,
            &Snapshot {
                fetched_at: 42,
                data: old_index,
            },
        )
        .await?;
        let view = db.profile_view().await?;
        assert_eq!(
            view.planner_resource_guidance[&resource.id]
                .russian
                .as_deref(),
            Some("Сатурн")
        );
        assert_eq!(view.planner_source_times[&resource.id], (42, true));
        assert!(
            view.planner_sources[&resource.id]
                .iter()
                .any(|r| r.location == "Known Enemy" && r.chance.is_none())
        );
        assert!(
            view.planner_sources[&resource.id]
                .iter()
                .any(|r| r.scope == SourceScope::CatalogueReward && r.chance == Some(17.0))
        );
        let index=acquisition::parse(&serde_json::json!({"missionRewards":{"Saturn":{}},"resourceByAvatar":[{"source":"Known Enemy","items":[{"item":"Test Cell","chance":5.5},{"item":"Region Resource","chance":44.5}]}]})).unwrap();
        db.cache(
            acquisition::CACHE_KEY,
            &Snapshot {
                fetched_at: 84,
                data: index,
            },
        )
        .await?;
        let view = db.profile_view().await?;
        assert_eq!(view.planner_source_times[&resource.id], (84, false));
        assert_eq!(view.planner_sources[&resource.id][0].chance, Some(5.5));
        assert_eq!(
            view.planner_sources[&resource.id][0].scope,
            SourceScope::SourceRoll
        );
        assert!(
            db.cached::<acquisition::Index>(acquisition::LEGACY_CACHE_KEY)
                .await?
                .is_some()
        );
        Ok(())
    }

    #[tokio::test]
    async fn misc_resource_recipes_stop_at_resource_boundary() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let resource = "/Lotus/Types/Items/MiscItems/TestResource";
        let items = [
            ("gear", "Warframes", serde_json::json!({"components":[{"uniqueName":resource,"itemCount":2}]})),
            (resource, "Misc", serde_json::json!({"name":"TestResource","type":"Resource","components":[{"uniqueName":"ore","itemCount":3}],"drops":[{"type":"TestResource","location":"Test Node","chance":12.5},{"type":"OtherResource","location":"Wrong Node","chance":99.9}]})),
            ("ore", "Resources", serde_json::json!({})),
        ].into_iter().map(|(id,category,data)| CatalogItem { id:id.into(), name:id.into(), name_ru:String::new(), category:category.into(), description:String::new(), description_ru:String::new(), data }).collect::<Vec<_>>();
        db.replace_catalog(&items, 1).await?;
        db.change_profile(
            0,
            ProfileChange::AddGoal {
                identity: db.profile_identity("gear").await?,
            },
        )
        .await?;
        let view = db.profile_view().await?;
        assert!(view.recipes[resource].resource);
        assert_eq!(view.plan.missing[resource], 2);
        assert_eq!(view.planner_sources[resource].len(), 1);
        assert_eq!(view.planner_sources[resource][0].location, "Test Node");
        assert_eq!(view.planner_sources[resource][0].chance, Some(12.5));
        assert!(!view.plan.missing.contains_key("ore"));
        db.change_profile(1, ProfileChange::ExpandResources(true))
            .await?;
        assert_eq!(db.profile_view().await?.plan.missing["ore"], 6);
        Ok(())
    }
    #[tokio::test]
    async fn deleting_one_goal_is_identity_and_revision_checked() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let identity = Identity {
            id: "resource".into(),
            name: "Resource".into(),
            category: "Resources".into(),
        };
        db.change_profile(
            0,
            ProfileChange::Save {
                owned: Owned {
                    item_id: identity.id.clone(),
                    quantity: 42,
                    build_status: "none".into(),
                    ..Default::default()
                },
                identity: identity.clone(),
            },
        )
        .await?;
        db.change_profile(
            1,
            ProfileChange::AddGoal {
                identity: identity.clone(),
            },
        )
        .await?;
        db.change_profile(
            2,
            ProfileChange::AddGoal {
                identity: identity.clone(),
            },
        )
        .await?;
        let before = db.profile().await?;
        let id = before.goals[0].id;
        assert!(
            db.change_profile(
                2,
                ProfileChange::RemoveGoal {
                    id,
                    item_id: identity.id.clone()
                }
            )
            .await
            .is_err()
        );
        assert!(
            db.change_profile(
                3,
                ProfileChange::RemoveGoal {
                    id,
                    item_id: "different".into()
                }
            )
            .await
            .is_err()
        );
        assert_eq!(db.profile().await?.revision, 3);
        db.change_profile(
            3,
            ProfileChange::RemoveGoal {
                id,
                item_id: identity.id.clone(),
            },
        )
        .await?;
        let after = db.profile().await?;
        assert_eq!(after.revision, 4);
        assert_eq!(after.goals.len(), 1);
        assert_eq!(after.goals[0].id, before.goals[1].id);
        assert_eq!(after.inventory[0].quantity, 42);
        assert_eq!(after.identities.len(), before.identities.len());
        assert!(
            db.change_profile(
                4,
                ProfileChange::RemoveGoal {
                    id,
                    item_id: identity.id
                }
            )
            .await
            .is_err()
        );
        Ok(())
    }
    #[tokio::test]
    async fn profile_transactions_revisions_and_catalog_updates() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let id = Identity {
            id: "item".into(),
            name: "Item".into(),
            category: "Resources".into(),
        };
        let entry = Owned {
            item_id: id.id.clone(),
            quantity: 42,
            build_status: "none".into(),
            ..Default::default()
        };
        db.change_profile(
            0,
            ProfileChange::Save {
                owned: entry.clone(),
                identity: id.clone(),
            },
        )
        .await?;
        assert!(
            db.change_profile(
                0,
                ProfileChange::AddGoal {
                    identity: id.clone()
                }
            )
            .await
            .is_err()
        );
        db.change_profile(
            1,
            ProfileChange::AddGoal {
                identity: id.clone(),
            },
        )
        .await?;
        let mut invalid = entry;
        invalid.quantity = u64::MAX;
        assert!(
            db.change_profile(
                2,
                ProfileChange::Save {
                    owned: invalid,
                    identity: id
                }
            )
            .await
            .is_err()
        );
        let saved = db.profile().await?;
        assert_eq!(saved.revision, 2);
        assert_eq!(saved.inventory[0].quantity, 42);
        assert_eq!(saved.goals.len(), 1);
        db.replace_catalog(
            &[CatalogItem {
                id: "other".into(),
                name: "Other".into(),
                name_ru: String::new(),
                category: "Resources".into(),
                description: String::new(),
                description_ru: String::new(),
                data: serde_json::json!({}),
            }],
            10,
        )
        .await?;
        assert_eq!(db.profile().await?.inventory[0].quantity, 42);
        let text = serde_json::to_string(&saved)?;
        let imported: Profile = serde_json::from_str(&text)?;
        db.change_profile(2, ProfileChange::Import(imported))
            .await?;
        assert_eq!(db.profile().await?.goals.len(), 1);
        let view = db.profile_view().await?;
        assert_eq!(view.plan.reserved["item"], 1);
        let mut oversized_merge = saved;
        let template = oversized_merge.goals[0].clone();
        oversized_merge.goals = (1..=1000)
            .map(|id| Goal {
                id,
                priority: id,
                ..template.clone()
            })
            .collect();
        assert!(
            db.change_profile(3, ProfileChange::Import(oversized_merge))
                .await
                .is_err()
        );
        assert_eq!(db.profile().await?.revision, 3);
        assert_eq!(db.profile().await?.goals.len(), 1);
        Ok(())
    }
}
