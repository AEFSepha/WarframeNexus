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
                && child.ends_with("Blueprint")),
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
