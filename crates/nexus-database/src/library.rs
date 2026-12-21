use crate::{Database, decode};
use anyhow::{Result, ensure};
use nexus_domain::catalog::{CatalogItem, aliases, near, normalize};
use sqlx::Row;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum LibraryShelf {
    #[default]
    All,
    Favorites,
    Recent,
}
pub struct LibraryShortcuts {
    pub favorites: Vec<String>,
    pub recent_count: usize,
}
impl Database {
    pub async fn library_shortcuts(&self) -> Result<LibraryShortcuts> {
        Ok(LibraryShortcuts {
            favorites: sqlx::query_scalar("SELECT f.item_id FROM library_favorites f JOIN items i ON i.id=f.item_id WHERE i.active=1 ORDER BY f.item_id").fetch_all(&self.pool).await?,
            recent_count: sqlx::query_scalar::<_, i64>("SELECT count(*) FROM library_recent r JOIN items i ON i.id=r.item_id WHERE i.active=1").fetch_one(&self.pool).await? as usize,
        })
    }
    pub async fn set_library_favorite(&self, id: &str, favorite: bool) -> Result<()> {
        if favorite {
            ensure!(
                sqlx::query_scalar::<_, i64>("SELECT count(*) FROM items WHERE id=? AND active=1")
                    .bind(id)
                    .fetch_one(&self.pool)
                    .await?
                    == 1,
                "Предмет больше не доступен в каталоге"
            );
            sqlx::query("INSERT OR IGNORE INTO library_favorites(item_id) VALUES(?)")
                .bind(id)
                .execute(&self.pool)
                .await?;
        } else {
            sqlx::query("DELETE FROM library_favorites WHERE item_id=?")
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
    pub async fn visit_library_item(&self, id: &str) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        // Integer ordering also distinguishes several opens within one second.
        sqlx::query("INSERT INTO library_recent(item_id,position) SELECT id,(SELECT coalesce(max(position),0)+1 FROM library_recent) FROM items WHERE id=? AND active=1 ON CONFLICT(item_id) DO UPDATE SET position=excluded.position").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM library_recent WHERE item_id NOT IN (SELECT item_id FROM library_recent ORDER BY position DESC,item_id LIMIT 50)").execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn search_library(
        &self,
        shelf: LibraryShelf,
        query: &str,
        category: &str,
        offset: usize,
    ) -> Result<Vec<CatalogItem>> {
        if shelf == LibraryShelf::All {
            return self.search(query, category, offset).await;
        }
        let normalized = normalize(query);
        let alias = aliases(query);
        let tokens = |text: &str| {
            text.split_whitespace()
                .take(12)
                .map(|w| format!("\"{w}\"*"))
                .collect::<Vec<_>>()
                .join(" AND ")
        };
        let fts = if alias == normalized {
            tokens(&normalized)
        } else {
            format!("({}) OR ({})", tokens(&normalized), tokens(&alias))
        };
        let mut statement = shelf_query(shelf, category, (!normalized.is_empty()).then_some(fts));
        let rows = statement
            .push(" LIMIT 49 OFFSET ")
            .push_bind(offset as i64)
            .build()
            .fetch_all(&self.pool)
            .await?;
        let mut items = rows.into_iter().map(decode).collect::<Result<Vec<_>>>()?;
        if items.is_empty() && !normalized.is_empty() && offset == 0 {
            for row in shelf_query(shelf, category, None)
                .build()
                .fetch_all(&self.pool)
                .await?
            {
                let names = normalize(&format!(
                    "{} {}",
                    row.get::<String, _>("name"),
                    row.get::<String, _>("name_ru")
                ));
                if normalized
                    .split_whitespace()
                    .all(|q| names.split_whitespace().any(|n| near(q, n)))
                {
                    items.push(decode(row)?);
                    if items.len() == 48 {
                        break;
                    }
                }
            }
        }
        Ok(items)
    }
}

fn shelf_query(
    shelf: LibraryShelf,
    category: &str,
    fts: Option<String>,
) -> sqlx::QueryBuilder<sqlx::Sqlite> {
    let mut q = sqlx::QueryBuilder::new("SELECT i.* FROM items i JOIN ");
    q.push(if shelf == LibraryShelf::Favorites {
        "library_favorites"
    } else {
        "library_recent"
    });
    q.push(" s ON s.item_id=i.id WHERE i.active=1 AND (")
        .push_bind(category.to_owned())
        .push("='' OR i.category=")
        .push_bind(category.to_owned())
        .push(")");
    if let Some(fts) = fts {
        q.push(" AND i.id IN (SELECT id FROM item_search WHERE item_search MATCH ")
            .push_bind(fts)
            .push(")");
    }
    q.push(if shelf == LibraryShelf::Favorites {
        " ORDER BY i.name,i.id"
    } else {
        " ORDER BY s.position DESC,i.id"
    });
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    fn items() -> Vec<CatalogItem> {
        (0..60)
            .map(|n| CatalogItem {
                id: format!("/Lotus/{n:02}"),
                name: format!("Test Prime {n:02}"),
                name_ru: format!("Тест Прайм {n:02}"),
                category: if n % 2 == 0 { "Primary" } else { "Mods" }.into(),
                description: String::new(),
                description_ru: String::new(),
                data: serde_json::json!({"value":n}),
            })
            .collect()
    }
    async fn database() -> Result<Database> {
        Database::init(
            sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await
    }
    #[tokio::test]
    async fn favorites_and_recent_reopen_without_restoring_navigation() -> Result<()> {
        let path = std::env::temp_dir().join(format!(
            "nexus-shortcuts-{}-{}.sqlite3",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let db = Database::open(&path).await?;
        let items = items();
        db.replace_catalog(&items, 1).await?;
        db.set_library_favorite(&items[0].id, true).await?;
        db.set_library_favorite(&items[0].id, true).await?;
        db.visit_library_item(&items[2].id).await?;
        db.visit_library_item(&items[0].id).await?;
        db.pool.close().await;
        let db = Database::open(&path).await?;
        assert_eq!(
            db.library_shortcuts().await?.favorites,
            vec![items[0].id.clone()]
        );
        assert_eq!(
            db.search_library(LibraryShelf::Recent, "", "", 0)
                .await?
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            vec![items[0].id.as_str(), items[2].id.as_str()]
        );
        db.set_library_favorite(&items[0].id, false).await?;
        assert!(
            db.search_library(LibraryShelf::Favorites, "", "", 0)
                .await?
                .is_empty()
        );
        assert_eq!(db.library_shortcuts().await?.recent_count, 2);
        db.pool.close().await;
        std::fs::remove_file(path)?;
        Ok(())
    }
    #[tokio::test]
    async fn recent_is_unique_ordered_bounded_and_missing_ids_are_ignored() -> Result<()> {
        let db = database().await?;
        let items = items();
        db.replace_catalog(&items, 1).await?;
        for i in &items {
            db.visit_library_item(&i.id).await?;
        }
        assert_eq!(db.library_shortcuts().await?.recent_count, 50);
        let first = db.search_library(LibraryShelf::Recent, "", "", 0).await?;
        assert_eq!(first.len(), 49);
        assert_eq!(first[0].id, items[59].id);
        let last = db.search_library(LibraryShelf::Recent, "", "", 48).await?;
        assert_eq!(last.len(), 2);
        assert_eq!(last[1].id, items[10].id);
        db.visit_library_item(&items[35].id).await?;
        db.visit_library_item(&items[35].id).await?;
        db.visit_library_item("missing").await?;
        assert_eq!(db.library_shortcuts().await?.recent_count, 50);
        assert_eq!(
            db.search_library(LibraryShelf::Recent, "", "", 0).await?[0].id,
            items[35].id
        );
        assert!(db.set_library_favorite("missing", true).await.is_err());
        Ok(())
    }
    #[tokio::test]
    async fn saved_search_filters_pages_and_never_escapes_its_shelf() -> Result<()> {
        let db = database().await?;
        let mut items = items();
        items[59].name = "Exclusive Quasar".into();
        db.replace_catalog(&items, 1).await?;
        for i in items.iter().take(55) {
            db.set_library_favorite(&i.id, true).await?;
        }
        assert_eq!(
            db.search_library(LibraryShelf::Favorites, "", "", 0)
                .await?
                .len(),
            49
        );
        assert_eq!(
            db.search_library(LibraryShelf::Favorites, "", "", 48)
                .await?
                .len(),
            7
        );
        for q in ["test prime 02", "тест прайм 02", "test primf 02"] {
            assert!(
                db.search_library(LibraryShelf::Favorites, q, "Primary", 0)
                    .await?
                    .iter()
                    .any(|i| i.id == items[2].id)
            );
        }
        assert!(
            db.search_library(LibraryShelf::Favorites, "test prime 02", "Warframes", 0)
                .await?
                .is_empty()
        );
        assert!(
            db.search_library(LibraryShelf::Recent, "test", "", 0)
                .await?
                .is_empty()
        );
        assert!(
            db.search_library(LibraryShelf::Favorites, "' OR *", "", 0)
                .await?
                .is_empty()
        );
        assert!(
            db.search_library(LibraryShelf::Favorites, "exclusive quasar", "", 0)
                .await?
                .is_empty()
        );
        Ok(())
    }
    #[tokio::test]
    async fn sync_retains_shortcuts_but_only_shows_active_current_items() -> Result<()> {
        let db = database().await?;
        let mut items = items();
        db.replace_catalog(&items, 1).await?;
        db.set_library_favorite(&items[0].id, true).await?;
        db.visit_library_item(&items[0].id).await?;
        db.replace_catalog(&items[1..], 2).await?;
        assert!(db.library_shortcuts().await?.favorites.is_empty());
        assert_eq!(db.library_shortcuts().await?.recent_count, 0);
        assert!(
            db.search_library(LibraryShelf::Favorites, "", "", 0)
                .await?
                .is_empty()
        );
        items[0].name = "Updated item".into();
        db.replace_catalog(&items, 3).await?;
        assert_eq!(
            db.search_library(LibraryShelf::Favorites, "", "", 0)
                .await?[0]
                .name,
            "Updated item"
        );
        assert_eq!(db.library_shortcuts().await?.recent_count, 1);
        Ok(())
    }
}
