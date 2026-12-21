use anyhow::{Context, Result, ensure};
mod editor;
mod foundry;
pub mod library;
mod live;
mod mastery;
pub mod profile;
use nexus_domain::catalog::{CatalogItem, CatalogStats, aliases, near, normalize};
use sqlx::{
    Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::{path::Path, time::Duration};

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Unambiguous catalog display names only; never includes profile or user text.
    pub async fn display_names(&self) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query("SELECT name_ru, min(name) AS name FROM items WHERE active=1 AND name_ru<>'' GROUP BY name_ru HAVING count(DISTINCT name)=1")
            .fetch_all(&self.pool).await?.into_iter()
            .map(|r| (r.get("name_ru"), r.get("name"))).collect())
    }
    pub async fn backup_for_update(&self, destination: &Path) -> Result<()> {
        ensure!(!destination.exists(), "Update backup already exists");
        std::fs::create_dir_all(destination.parent().context("Backup directory missing")?)?;
        sqlx::query("VACUUM INTO ?")
            .bind(destination.to_string_lossy().as_ref())
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(15));
        let pool = SqlitePoolOptions::new()
            .max_connections(3)
            .connect_with(options)
            .await?;
        Self::init(pool).await
    }

    async fn init(pool: SqlitePool) -> Result<Self> {
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .context("SQLite migration failed")?;
        Ok(Self { pool })
    }

    pub async fn stats(&self) -> Result<CatalogStats> {
        let count = sqlx::query_scalar("SELECT count(*) FROM items WHERE active=1")
            .fetch_one(&self.pool)
            .await?;
        let last_sync = sqlx::query_scalar("SELECT max(fetched_at) FROM sync_history")
            .fetch_one(&self.pool)
            .await?;
        let categories = sqlx::query("SELECT category,count(*) AS n FROM items WHERE active=1 GROUP BY category ORDER BY category")
            .fetch_all(&self.pool).await?.into_iter().map(|r| (r.get("category"),r.get("n"))).collect();
        Ok(CatalogStats {
            count,
            last_sync,
            categories,
        })
    }

    pub async fn replace_catalog(&self, items: &[CatalogItem], fetched_at: i64) -> Result<()> {
        ensure!(
            !items.is_empty(),
            "Refusing to replace catalog with empty data"
        );
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE items SET active=0")
            .execute(&mut *tx)
            .await?;
        for item in items {
            ensure!(
                !item.id.is_empty() && !item.name.is_empty(),
                "Invalid item identity"
            );
            let search = normalize(&format!(
                "{} {} {} {} {}",
                item.name,
                item.name_ru,
                item.description,
                item.description_ru,
                aliases(&item.name_ru)
            ));
            sqlx::query("INSERT INTO items(id,name,name_ru,category,description,description_ru,data,search_text,active) VALUES(?,?,?,?,?,?,?,?,1) ON CONFLICT(id) DO UPDATE SET name=excluded.name,name_ru=excluded.name_ru,category=excluded.category,description=excluded.description,description_ru=excluded.description_ru,data=excluded.data,search_text=excluded.search_text,active=1")
                .bind(&item.id).bind(&item.name).bind(&item.name_ru).bind(&item.category)
                .bind(&item.description).bind(&item.description_ru).bind(serde_json::to_string(&item.data)?).bind(search)
                .execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO sync_history(fetched_at,item_count,source) VALUES(?,?,'WFCD/warframe-items')")
            .bind(fetched_at).bind(items.len() as i64).execute(&mut *tx).await?;
        live::rebuild_links(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn item(&self, id: &str) -> Result<CatalogItem> {
        let r = sqlx::query("SELECT * FROM items WHERE id=?")
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        decode(r)
    }

    pub async fn search(
        &self,
        query: &str,
        category: &str,
        offset: usize,
    ) -> Result<Vec<CatalogItem>> {
        let normalized = normalize(query);
        let alias = aliases(query);
        let make_fts = |s: &str| {
            s.split_whitespace()
                .take(12)
                .map(|w| format!("\"{w}\"*"))
                .collect::<Vec<_>>()
                .join(" AND ")
        };
        let rows = if normalized.is_empty() {
            sqlx::query("SELECT * FROM items WHERE active=1 AND (?='' OR category=?) ORDER BY name,id LIMIT 49 OFFSET ?")
                .bind(category).bind(category).bind(offset as i64).fetch_all(&self.pool).await?
        } else {
            let fts = if alias != normalized {
                format!("({}) OR ({})", make_fts(&normalized), make_fts(&alias))
            } else {
                make_fts(&normalized)
            };
            sqlx::query("SELECT items.* FROM item_search JOIN items ON items.id=item_search.id WHERE item_search MATCH ? AND active=1 AND (?='' OR category=?) ORDER BY CASE WHEN lower(name)=? OR lower(name_ru)=? THEN 0 ELSE 1 END,bm25(item_search),name,id LIMIT 49 OFFSET ?")
                .bind(fts).bind(category).bind(category).bind(&alias).bind(&normalized).bind(offset as i64).fetch_all(&self.pool).await?
        };
        let mut items: Vec<_> = rows.into_iter().map(decode).collect::<Result<_>>()?;
        if items.is_empty() && !normalized.is_empty() && offset == 0 {
            let candidates = sqlx::query(
                "SELECT * FROM items WHERE active=1 AND (?='' OR category=?) ORDER BY name,id",
            )
            .bind(category)
            .bind(category)
            .fetch_all(&self.pool)
            .await?;
            for row in candidates {
                let names = normalize(&format!(
                    "{} {}",
                    row.get::<String, _>("name"),
                    row.get::<String, _>("name_ru")
                ));
                let tokens: Vec<_> = names.split_whitespace().collect();
                if normalized
                    .split_whitespace()
                    .all(|q| tokens.iter().any(|name| near(q, name)))
                {
                    items.push(decode(row)?);
                    // Typo fallback is deliberately limited to the first 48 suggestions.
                    if items.len() == 48 {
                        break;
                    }
                }
            }
        }
        Ok(items)
    }
}

fn decode(row: sqlx::sqlite::SqliteRow) -> Result<CatalogItem> {
    Ok(CatalogItem {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        name_ru: row.try_get("name_ru")?,
        category: row.try_get("category")?,
        description: row.try_get("description")?,
        description_ru: row.try_get("description_ru")?,
        data: serde_json::from_str(row.try_get("data")?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn localized_names_exclude_ambiguous_and_inactive_catalog_entries() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let items: Vec<_> = [
            ("a", "Wisp", "Висп"),
            ("b", "One", "Совпадение"),
            ("c", "Two", "Совпадение"),
        ]
        .into_iter()
        .map(|(id, en, ru)| CatalogItem {
            id: id.into(),
            name: en.into(),
            name_ru: ru.into(),
            category: "Misc".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        })
        .collect();
        db.replace_catalog(&items, 1).await?;
        assert_eq!(
            db.display_names().await?,
            vec![("Висп".into(), "Wisp".into())]
        );
        let mut replacement = items[0].clone();
        replacement.name_ru.clear();
        db.replace_catalog(&[replacement], 2).await?;
        assert!(db.display_names().await?.is_empty());
        Ok(())
    }
    #[tokio::test]
    async fn update_snapshot_includes_committed_wal_and_never_overwrites() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "NexusBackupTest-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&root)?;
        let db = Database::open(&root.join("live.sqlite3")).await?;
        sqlx::query("CREATE TABLE update_fixture (value TEXT NOT NULL)")
            .execute(&db.pool)
            .await?;
        sqlx::query("INSERT INTO update_fixture VALUES ('collection and builds')")
            .execute(&db.pool)
            .await?;
        let backup = root.join("backups/snapshot.sqlite3");
        db.backup_for_update(&backup).await?;
        assert!(db.backup_for_update(&backup).await.is_err());
        let copy = Database::open(&backup).await?;
        let value: String = sqlx::query_scalar("SELECT value FROM update_fixture")
            .fetch_one(&copy.pool)
            .await?;
        assert_eq!(value, "collection and builds");
        let integrity: String = sqlx::query_scalar("PRAGMA quick_check")
            .fetch_one(&copy.pool)
            .await?;
        assert_eq!(integrity, "ok");
        copy.pool.close().await;
        db.pool.close().await;
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
    #[tokio::test]
    async fn persisted_catalog_reopens_and_pages_without_network() -> Result<()> {
        let path = std::env::temp_dir().join(format!(
            "nexus-test-{}-{}.sqlite3",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let db = Database::open(&path).await?;
        let items: Vec<_> = (0..60)
            .map(|i| CatalogItem {
                id: format!("/Lotus/{i:02}"),
                name: format!("Test {i:02}"),
                name_ru: String::new(),
                category: "Mods".into(),
                description: String::new(),
                description_ru: String::new(),
                data: serde_json::json!({}),
            })
            .collect();
        db.replace_catalog(&items, 1).await?;
        db.pool.close().await;
        let db = Database::open(&path).await?;
        assert_eq!(db.stats().await?.count, 60);
        let first = db.search("test", "Mods", 0).await?;
        let second = db.search("test", "Mods", 48).await?;
        assert_eq!(first.len(), 49);
        assert_eq!(second.len(), 12);
        assert_eq!(first[48].id, second[0].id);
        db.replace_catalog(&items[..1], 2).await?;
        assert_eq!(db.search("test", "", 0).await?.len(), 1);
        assert_eq!(db.item(&items[59].id).await?.id, items[59].id);
        db.pool.close().await;
        std::fs::remove_file(path)?;
        Ok(())
    }
    #[tokio::test]
    async fn migrations_search_update_and_rollback() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = CatalogItem {
            id: "/Lotus/WispPrime".into(),
            name: "Wisp Prime".into(),
            name_ru: "Висп Прайм".into(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"health":370}),
        };
        db.replace_catalog(std::slice::from_ref(&item), 10).await?;
        for q in ["wisp prime", "висп прайм", "wis", "wisp primf"] {
            assert_eq!(db.search(q, "", 0).await?.len(), 1, "{q}");
        }
        assert!(db.search("' OR *", "", 0).await?.is_empty());
        assert!(db.search("wisp", "Mods", 0).await?.is_empty());
        let mut changed = item.clone();
        changed.name = "Updated Wisp".into();
        db.replace_catalog(&[changed], 20).await?;
        assert_eq!(db.stats().await?.count, 1);
        assert_eq!(db.stats().await?.last_sync, Some(20));
        let mut bad = item.clone();
        bad.id = String::new();
        assert!(db.replace_catalog(&[item, bad], 30).await.is_err());
        assert_eq!(db.item("/Lotus/WispPrime").await?.name, "Updated Wisp");
        assert_eq!(db.stats().await?.last_sync, Some(20));
        assert!(db.replace_catalog(&[], 40).await.is_err());
        Ok(())
    }
}
