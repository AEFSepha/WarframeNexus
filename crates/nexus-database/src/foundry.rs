use super::*;
use nexus_domain::foundry::{Job, Material};
pub(crate) async fn save(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, job: &Job) -> Result<()> {
    job.validate().map_err(anyhow::Error::msg)?;
    if job.state == "running" {
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM foundry_jobs WHERE item_id=? AND id<>? AND json_extract(payload,'$.state')='running'").bind(&job.item_id).bind(&job.id).fetch_one(&mut **tx).await?;
        ensure!(
            count == 0,
            "Этот предмет уже запущен. Перенесите предыдущий таймер в историю перед следующим запуском."
        );
    }
    sqlx::query("INSERT INTO foundry_jobs(id,item_id,payload) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET item_id=excluded.item_id,payload=excluded.payload").bind(&job.id).bind(&job.item_id).bind(serde_json::to_string(job)?).execute(&mut **tx).await?;
    Ok(())
}
/// Match OCR only against complete normalized catalog names (Russian or English).
/// No fuzzy, substring or alias guessing; ambiguous matches remain separate IDs.
impl Database {
    pub async fn foundry_matches(
        &self,
        names: &[String],
    ) -> Result<Vec<nexus_domain::profile::Identity>> {
        ensure!(
            names.len() <= 50 && names.iter().all(|n| n.len() <= 800),
            "Invalid OCR input"
        );
        let names: std::collections::BTreeSet<_> = names
            .iter()
            .map(|n| normalize(n))
            .filter(|n| !n.is_empty())
            .collect();
        if names.is_empty() {
            return Ok(vec![]);
        }
        let rows = sqlx::query("SELECT id,name,name_ru,category FROM items WHERE active=1 AND json_type(data,'$.components')='array' AND json_array_length(data,'$.components')>0 ORDER BY id")
            .fetch_all(&self.pool).await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let name: String = row.get("name");
                let ru: String = row.get("name_ru");
                (names.contains(&normalize(&name)) || names.contains(&normalize(&ru))).then(|| {
                    nexus_domain::profile::Identity {
                        id: row.get("id"),
                        category: row.get("category"),
                        name: if ru.is_empty() {
                            name
                        } else {
                            format!("{ru} / {name}")
                        },
                    }
                })
            })
            .collect())
    }
}

/// Import one explicitly reviewed running craft. One existing planned batch can
/// be linked without making a duplicate; an ambiguous or already running job
/// must be resolved manually. No inventory or goal writes.
pub(crate) async fn import_running(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: &str,
    seconds: u64,
    captured_at: i64,
    now: i64,
) -> Result<()> {
    ensure!(
        (1..=31_536_000).contains(&seconds)
            && captured_at > 0
            && captured_at <= now
            && now - captured_at <= 600,
        "Снимок устарел или время неверно. Сделай новый снимок."
    );
    let payloads: Vec<String> = sqlx::query_scalar("SELECT payload FROM foundry_jobs WHERE item_id=? AND json_extract(payload,'$.state') IN ('planned','running')")
        .bind(id).fetch_all(&mut **tx).await?;
    ensure!(
        payloads.len() <= 1,
        "Несколько партий уже есть. Сначала выбери или отмени лишние вручную."
    );
    let mut job: Job = if let Some(payload) = payloads.first() {
        let job: Job = serde_json::from_str(payload)?;
        ensure!(
            job.state == "planned",
            "Таймер уже существует. Повторный импорт не создан."
        );
        job
    } else {
        add(tx, id, Some(seconds)).await?;
        let payload: String = sqlx::query_scalar("SELECT payload FROM foundry_jobs WHERE item_id=? AND json_extract(payload,'$.state')='planned'")
            .bind(id).fetch_one(&mut **tx).await?;
        serde_json::from_str(&payload)?
    };
    job.seconds = seconds;
    job.manual_duration = true;
    job.transition("start", captured_at)
        .map_err(anyhow::Error::msg)?;
    save(tx, &job).await
}
pub(crate) async fn add(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: &str,
    duration: Option<u64>,
) -> Result<()> {
    let item = decode(
        sqlx::query("SELECT * FROM items WHERE id=? AND active=1")
            .bind(id)
            .fetch_one(&mut **tx)
            .await?,
    )?;
    let name = if item.name_ru.is_empty() {
        item.name
    } else {
        item.name_ru
    };
    let seconds = duration
        .or_else(|| item.data["buildTime"].as_u64())
        .unwrap_or(0);
    let mut materials = Vec::new();
    for c in item.data["components"].as_array().into_iter().flatten() {
        let child = c["uniqueName"]
            .as_str()
            .context("Нет ID компонента рецепта")?;
        let name = sqlx::query_scalar::<_, String>(
            "SELECT CASE WHEN name_ru<>'' THEN name_ru ELSE name END FROM items WHERE id=?",
        )
        .bind(child)
        .fetch_optional(&mut **tx)
        .await?
        .unwrap_or_else(|| child.into());
        materials.push(Material {
            id: child.into(),
            name,
            quantity: c["itemCount"].as_u64().unwrap_or(1),
            consumed: !(item.data["consumeOnBuild"].as_bool() == Some(false)
                && (child.ends_with("Blueprint") || c["_recipeBlueprint"] == true)),
        });
    }
    ensure!(
        !materials.is_empty(),
        "У предмета нет доступного рецепта изготовления"
    );
    if let Some(price) = item.data["buildPrice"].as_u64().filter(|n| *n > 0) {
        materials.push(Material {
            id: crate::profile::CREDITS.into(),
            name: "Кредиты".into(),
            quantity: price,
            consumed: true,
        });
    }
    let job = Job {
        id: sqlx::query_scalar("SELECT lower(hex(randomblob(16)))")
            .fetch_one(&mut **tx)
            .await?,
        item_id: id.into(),
        name: name.clone(),
        output: item.data["buildQuantity"].as_u64().unwrap_or(1).max(1),
        seconds,
        manual_duration: duration.is_some(),
        materials,
        state: "planned".into(),
        started_at: None,
        ends_at: None,
        finished_at: None,
    };
    sqlx::query(
        "INSERT INTO user_items(id,name,category) VALUES(?,?,?) ON CONFLICT(id) DO NOTHING",
    )
    .bind(id)
    .bind(name)
    .bind(item.category)
    .execute(&mut **tx)
    .await?;
    save(tx, &job).await
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfileChange;
    #[tokio::test]
    async fn reviewed_import_matches_and_reuses_planned_batch() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = nexus_domain::catalog::CatalogItem {
            id: "gear".into(),
            name: "Nova Prime".into(),
            name_ru: "Нова Прайм".into(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"buildTime":60,"components":[{"uniqueName":"ore","itemCount":2}]}),
        };
        db.replace_catalog(&[item], 1).await?;
        assert_eq!(
            db.foundry_matches(&["НОВА ПРАЙМ".into(), "Nova Prime".into()])
                .await?
                .len(),
            1
        );
        assert!(
            db.foundry_matches(&["Nova".into(), "Noav Prime".into()])
                .await?
                .is_empty()
        );
        db.change_profile(
            0,
            ProfileChange::FoundryAdd {
                item_id: "gear".into(),
                seconds: None,
            },
        )
        .await?;
        let old_id = db.profile().await?.foundry.unwrap()[0].id.clone();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs() as i64;
        db.change_profile(
            1,
            ProfileChange::FoundryImport {
                item_id: "gear".into(),
                seconds: 30,
                captured_at: now - 5,
            },
        )
        .await?;
        let p = db.profile().await?;
        let jobs = p.foundry.as_ref().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, old_id);
        assert_eq!(jobs[0].ends_at, Some(now + 25));
        assert!(p.inventory.is_empty() && p.goals.is_empty());
        assert!(
            db.change_profile(
                2,
                ProfileChange::FoundryImport {
                    item_id: "gear".into(),
                    seconds: 30,
                    captured_at: now
                }
            )
            .await
            .is_err()
        );
        assert_eq!(db.profile().await?.revision, 2);
        Ok(())
    }
    #[tokio::test]
    async fn queue_transactions_snapshot_restore_and_legacy_import() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = nexus_domain::catalog::CatalogItem {
            id: "gear".into(),
            name: "Gear".into(),
            name_ru: String::new(),
            category: "Gear".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"buildTime":60,"buildPrice":100,"buildQuantity":10,"components":[{"uniqueName":"ore","itemCount":2}]}),
        };
        db.replace_catalog(&[item], 1).await?;
        db.change_profile(
            0,
            ProfileChange::FoundryAdd {
                item_id: "gear".into(),
                seconds: None,
            },
        )
        .await?;
        let p = db.profile().await?;
        let j = p.foundry.as_ref().unwrap()[0].clone();
        assert_eq!(j.output, 10);
        assert_eq!(j.materials[1].quantity, 100);
        assert!(
            db.change_profile(
                0,
                ProfileChange::FoundryAction {
                    id: j.id.clone(),
                    action: "start".into()
                }
            )
            .await
            .is_err()
        );
        db.change_profile(
            1,
            ProfileChange::FoundryAction {
                id: j.id.clone(),
                action: "start".into(),
            },
        )
        .await?;
        assert!(
            db.change_profile(
                2,
                ProfileChange::FoundryAction {
                    id: j.id.clone(),
                    action: "complete".into()
                }
            )
            .await
            .is_err()
        );
        db.change_profile(
            2,
            ProfileChange::FoundryAdd {
                item_id: "gear".into(),
                seconds: Some(1),
            },
        )
        .await?;
        let jobs = db.profile().await?.foundry.unwrap();
        let other = jobs.iter().find(|r| r.id != j.id).unwrap();
        assert!(
            db.change_profile(
                3,
                ProfileChange::FoundryAction {
                    id: other.id.clone(),
                    action: "start".into()
                }
            )
            .await
            .is_err()
        );
        db.change_profile(
            3,
            ProfileChange::Import(nexus_domain::profile::Profile::default()),
        )
        .await?;
        assert_eq!(db.profile().await?.foundry.unwrap().len(), 2);
        let mut backup: nexus_domain::profile::Profile =
            serde_json::from_str(&serde_json::to_string(&db.profile().await?)?)?;
        let running = backup
            .foundry
            .as_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r.id == j.id)
            .unwrap();
        running.started_at = Some(100);
        running.ends_at = Some(160);
        db.change_profile(4, ProfileChange::Import(backup.clone()))
            .await?;
        db.change_profile(
            5,
            ProfileChange::FoundryAction {
                id: j.id.clone(),
                action: "complete".into(),
            },
        )
        .await?;
        assert_eq!(
            db.profile()
                .await?
                .foundry
                .unwrap()
                .iter()
                .find(|r| r.id == j.id)
                .unwrap()
                .state,
            "completed"
        );
        // Snapshots survive catalog changes and do not touch inventory or goals.
        db.replace_catalog(
            &[nexus_domain::catalog::CatalogItem {
                id: "replacement".into(),
                name: "Replacement".into(),
                name_ru: String::new(),
                category: "Misc".into(),
                description: String::new(),
                description_ru: String::new(),
                data: serde_json::json!({}),
            }],
            2,
        )
        .await?;
        let p = db.profile().await?;
        assert!(p.inventory.is_empty() && p.goals.is_empty());
        assert_eq!(p.foundry.unwrap().len(), 2);
        let mut bad = backup;
        bad.foundry.as_mut().unwrap()[0].seconds = 0;
        assert!(
            db.change_profile(6, ProfileChange::Import(bad))
                .await
                .is_err()
        );
        assert_eq!(db.profile().await?.revision, 6);
        Ok(())
    }
}
