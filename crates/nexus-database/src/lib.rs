use anyhow::{Context, Result, ensure};
mod editor;
mod foundry;
pub mod library;
mod live;
mod mastery;
pub mod profile;
mod star_chart;
use nexus_domain::catalog::{CatalogItem, CatalogStats, aliases, near, normalize};
use sqlx::{
    Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::{path::Path, time::Duration};

// Store product aliases are useful for reward IDs and saved references, but a
// second public catalogue card is misleading when the exact underlying item
// exists. Keep both database records; only exclude aliases from discovery.
// A StoreItems-only product and an alias whose canonical row is inactive stay visible.
macro_rules! public_catalog_item {
    () => {
        "(items.id NOT GLOB '/Lotus/StoreItems/*' OR NOT EXISTS (SELECT 1 FROM items canonical WHERE canonical.id='/Lotus/' || substr(items.id,19) AND canonical.active=1)) AND (items.id <> '/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeStockBlueprint' OR COALESCE(json_extract(items.data,'$._catalogAliasOf'),'') <> '/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeBarrelBlueprint' OR NOT EXISTS (SELECT 1 FROM items canonical WHERE canonical.id='/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeBarrelBlueprint' AND canonical.active=1))"
    };
}

// Only these byte-for-byte known historical SQL encodings differed (CRLF/mixed
// line endings). Their LF-normalized SQL is identical to the tracked migrations.
// Do not accept arbitrary checksum mismatches or change the actual schema.
const LEGACY_MIGRATION_CHECKSUMS: &[(i64, &str, &str)] = &[
    (
        3,
        "14B29289C6D8C48E8108688BA7ABF05AE9A845CF91839055BB24F3C21EAC516F695671A3F69F2B184E8F2CBDF6F3C373",
        "09C24D33E863FADC5DFE337E529BD49E5C8F1BA38B5AF9A3CDC5EB933E2D620E626B914EABE30533E0920A60D5762D6B",
    ),
    (
        4,
        "8FF5F0A7D90ACD8F983810603B08F4CB1F7264195FC992B07B2914E16C7610C8B6EE7058498998338642D7791ED5F36A",
        "0190F8CFD955480081B681BCC84E43524BFFBE3989E59E22BC8680D458FB43EBF8D5439470D571280E069B3CA34ED9E0",
    ),
    (
        5,
        "5BE7BB1D880671C687784042DD064072B5D9E788C27520046DBF9D5769685B7F8C25F869D6BC3D37970929A5012D1B06",
        "FFB2378797688502DE78382DCB95E55C653EE7690042BD97DF1A4E832C987608CF6EFDA9BEA111D512F22E4CD7ECB083",
    ),
    (
        6,
        "0C554FD642ABF43B76BA00F24ABDB2FA04DF7B02A7FF25BD660BCFC59E150E8BA1B5E86213F9D0E6F31947A17F92445A",
        "15DD805E30E289CF281B53FFC24A27E36216C1790600E94BAF966A8C702DF2DBB6C36345B5B745E31A64FFAD19470E97",
    ),
];
async fn normalize_legacy_migration_checksums(pool: &SqlitePool) -> Result<()> {
    let exists: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations'",
    )
    .fetch_one(pool)
    .await?;
    if exists == 0 {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    let rows =
        sqlx::query("SELECT version,success,hex(checksum) AS checksum FROM _sqlx_migrations")
            .fetch_all(&mut *tx)
            .await?;
    let migrator = sqlx::migrate!("../../migrations");
    for row in &rows {
        let version: i64 = row.get("version");
        let checksum: String = row.get("checksum");
        let success: bool = row.get("success");
        let current = migrator.iter().find(|m| m.version == version).map(|m| {
            m.checksum
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<String>()
        });
        let legacy = LEGACY_MIGRATION_CHECKSUMS.iter().any(|(v, old, new)| {
            *v == version && *old == checksum && current.as_deref() == Some(*new)
        });
        // Let SQLx report unknown, failed or unexpected migrations without writing anything.
        if !success || (current.as_deref() != Some(checksum.as_str()) && !legacy) {
            tx.rollback().await?;
            return Ok(());
        }
    }
    for (version, old, new) in LEGACY_MIGRATION_CHECKSUMS {
        let Some(migration) = migrator.iter().find(|m| m.version == *version) else {
            continue;
        };
        let current: String = migration
            .checksum
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        if current == *new {
            sqlx::query("UPDATE _sqlx_migrations SET checksum=? WHERE version=? AND success=1 AND hex(checksum)=?")
                .bind(migration.checksum.as_ref()).bind(version).bind(old)
                .execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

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
    /// Exact active catalogue labels; unlike name matching, duplicate display names are
    /// safe because callers retain the catalogue ID. No player/profile text is included.
    pub async fn display_labels(&self) -> Result<Vec<(String, String, String)>> {
        Ok(
            sqlx::query("SELECT id, name_ru, name FROM items WHERE active=1")
                .fetch_all(&self.pool)
                .await?
                .into_iter()
                .map(|r| (r.get("id"), r.get("name_ru"), r.get("name")))
                .collect(),
        )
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
        normalize_legacy_migration_checksums(&pool).await?;
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .context("SQLite migration failed")?;
        Ok(Self { pool })
    }

    pub async fn stats(&self) -> Result<CatalogStats> {
        let count = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM items WHERE active=1 AND ",
            public_catalog_item!()
        ))
        .fetch_one(&self.pool)
        .await?;
        let last_sync = sqlx::query_scalar("SELECT max(fetched_at) FROM sync_history")
            .fetch_one(&self.pool)
            .await?;
        let categories = sqlx::query(concat!(
            "SELECT category,count(*) AS n FROM items WHERE active=1 AND ",
            public_catalog_item!(),
            " GROUP BY category ORDER BY category"
        ))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|r| (r.get("category"), r.get("n")))
        .collect();
        Ok(CatalogStats {
            count,
            last_sync,
            categories,
        })
    }

    /// Read only active public catalogue records for bundled data enrichment.
    pub async fn active_catalog_for_enrichment(&self) -> Result<Vec<CatalogItem>> {
        sqlx::query("SELECT * FROM items WHERE active=1")
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(decode)
            .collect()
    }

    /// Supplement existing catalogues without changing their source freshness or
    /// deleting historical identities/profile references. Only exact IDs upsert.
    pub async fn enrich_catalog_items(&self, items: &[CatalogItem]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let mut tx = self.pool.begin().await?;
        for item in items {
            ensure!(
                !item.id.is_empty() && !item.name.is_empty(),
                "Invalid supplement identity"
            );
            let search = catalogue_search_text(item);
            sqlx::query("INSERT INTO items(id,name,name_ru,category,description,description_ru,data,search_text,active) VALUES(?,?,?,?,?,?,?,?,1) ON CONFLICT(id) DO UPDATE SET name=excluded.name,name_ru=excluded.name_ru,category=excluded.category,description=excluded.description,description_ru=excluded.description_ru,data=excluded.data,search_text=excluded.search_text,active=1")
                .bind(&item.id).bind(&item.name).bind(&item.name_ru).bind(&item.category)
                .bind(&item.description).bind(&item.description_ru).bind(serde_json::to_string(&item.data)?).bind(search).execute(&mut *tx).await?;
        }
        live::rebuild_links(&mut tx).await?;
        tx.commit().await?;
        Ok(())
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
            let search = catalogue_search_text(item);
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
        let exact_reward = category == "Relics"
            && query.starts_with(nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX);
        let make_fts = |s: &str| {
            s.split_whitespace()
                .take(12)
                .map(|w| format!("\"{w}\"*"))
                .collect::<Vec<_>>()
                .join(" AND ")
        };
        // The entire relic result is sorted before LIMIT/OFFSET, including search hits.
        // Names use an era, a letter+numeric series (or a Requiem Roman numeral), and a refinement.
        // Unknown/legacy names stay visible at the end of their era.
        // This macro expands only to a literal; every SQL statement remains static, and all
        // user-supplied values are bound separately rather than interpolated.
        macro_rules! relic_order_sql {
            () => { r#"CASE substr(items.name,1,instr(items.name,' ')-1)
            WHEN 'Lith' THEN 0 WHEN 'Meso' THEN 1 WHEN 'Neo' THEN 2 WHEN 'Axi' THEN 3
            WHEN 'Requiem' THEN 4 WHEN 'Vanguard' THEN 5 WHEN 'Void' THEN 6 ELSE 7 END,
            CASE WHEN substr(items.name,1,7)='Requiem' THEN '' ELSE substr(items.name,instr(items.name,' ')+1,1) END,
            CASE WHEN items.name LIKE 'Requiem I %' THEN 1 WHEN items.name LIKE 'Requiem II %' THEN 2
                WHEN items.name LIKE 'Requiem III %' THEN 3 WHEN items.name LIKE 'Requiem IV %' THEN 4
                WHEN substr(items.name,instr(items.name,' ')+2,1) BETWEEN '0' AND '9'
                THEN CAST(substr(items.name,instr(items.name,' ')+2) AS INTEGER) ELSE 2147483647 END,
            CASE WHEN items.name LIKE '% Intact' THEN 0 WHEN items.name LIKE '% Exceptional' THEN 1
                WHEN items.name LIKE '% Flawless' THEN 2 WHEN items.name LIKE '% Radiant' THEN 3 ELSE 4 END,
            items.name,items.id"# };
        }
        let empty_sql = if category == "Relics" {
            concat!(
                "SELECT * FROM items WHERE active=1 AND (?='' OR category=?) ORDER BY ",
                relic_order_sql!(),
                " LIMIT 49 OFFSET ?"
            )
        } else {
            concat!(
                "SELECT * FROM items WHERE active=1 AND ",
                public_catalog_item!(),
                " AND (?='' OR category=?) ORDER BY name,id LIMIT 49 OFFSET ?"
            )
        };
        let mut reward_matches = std::collections::BTreeMap::new();
        let rows = if normalized.is_empty() {
            sqlx::query(empty_sql)
                .bind(category)
                .bind(category)
                .bind(offset as i64)
                .fetch_all(&self.pool)
                .await?
        } else {
            let fts = if alias != normalized {
                format!("({}) OR ({})", make_fts(&normalized), make_fts(&alias))
            } else {
                make_fts(&normalized)
            };
            if category == "Relics" {
                const SEARCH_SQL: &str = concat!(
                    "SELECT items.* FROM items WHERE active=1 AND category='Relics' AND ((?=0 AND id IN (SELECT id FROM item_search WHERE item_search MATCH ?)) OR id IN (SELECT value FROM json_each(?))) ORDER BY ",
                    relic_order_sql!(),
                    " LIMIT 49 OFFSET ?"
                );
                reward_matches = self.relic_reward_matches(query).await?;
                let ids = serde_json::to_string(&reward_matches.keys().collect::<Vec<_>>())?;
                sqlx::query(SEARCH_SQL)
                    .bind(i64::from(exact_reward))
                    .bind(fts)
                    .bind(ids)
                    .bind(offset as i64)
                    .fetch_all(&self.pool)
                    .await?
            } else {
                // SQLite lower() is ASCII-only; FTS5's Unicode tokenizer is not.
                // Gather only lightweight phrase candidates from the existing index,
                // compare their complete labels using the same Rust Unicode normalizer
                // as the index, and rank exact names before partial hits globally.
                // Both queries share a read snapshot so concurrent catalogue refresh
                // cannot invalidate the exact-ID priority set mid-search.
                let mut tx = self.pool.begin().await?;
                let phrase = |s: &str| {
                    format!(
                        "\"{}\"",
                        s.split_whitespace().take(12).collect::<Vec<_>>().join(" ")
                    )
                };
                let exact_phrase = if alias == normalized {
                    phrase(&normalized)
                } else {
                    format!("{} OR {}", phrase(&normalized), phrase(&alias))
                };
                let candidates = sqlx::query(concat!(
                    "SELECT items.id,items.name,items.name_ru,",
                    "json_extract(items.data,'$._officialRecipeLabelEn') AS recipe_en,",
                    "json_extract(items.data,'$._officialRecipeLabelRu') AS recipe_ru ",
                    "FROM item_search JOIN items ON items.id=item_search.id WHERE item_search MATCH ? AND active=1 AND ",
                    public_catalog_item!(), " AND (?='' OR category=?)"
                ))
                    .bind(exact_phrase)
                    .bind(category)
                    .bind(category)
                    .fetch_all(&mut *tx)
                    .await?;
                let mut exact_ids = Vec::new();
                let mut alias_ids = Vec::new();
                for row in candidates {
                    let labels = [
                        Some(row.get::<String, _>("name")),
                        Some(row.get::<String, _>("name_ru")),
                        row.try_get::<Option<String>, _>("recipe_en")
                            .unwrap_or_default(),
                        row.try_get::<Option<String>, _>("recipe_ru")
                            .unwrap_or_default(),
                    ];
                    if labels
                        .iter()
                        .flatten()
                        .any(|label| normalize(label) == normalized)
                    {
                        exact_ids.push(row.get::<String, _>("id"));
                    } else if labels.iter().flatten().any(|label| aliases(label) == alias) {
                        alias_ids.push(row.get::<String, _>("id"));
                    }
                }
                let rows = sqlx::query(concat!(
                    "SELECT items.* FROM item_search JOIN items ON items.id=item_search.id WHERE item_search MATCH ? AND active=1 AND ",
                    public_catalog_item!(), " AND (?='' OR category=?) ORDER BY ",
                    "CASE WHEN items.id IN (SELECT value FROM json_each(?)) THEN 0 ",
                    "WHEN items.id IN (SELECT value FROM json_each(?)) THEN 1 ELSE 2 END,",
                    "bm25(item_search),name,id LIMIT 49 OFFSET ?"
                ))
                    .bind(fts)
                    .bind(category)
                    .bind(category)
                    .bind(serde_json::to_string(&exact_ids)?)
                    .bind(serde_json::to_string(&alias_ids)?)
                    .bind(offset as i64)
                    .fetch_all(&mut *tx)
                    .await?;
                tx.commit().await?;
                rows
            }
        };
        let mut items: Vec<_> = rows.into_iter().map(decode).collect::<Result<_>>()?;
        for item in &mut items {
            if let Some(matches) = reward_matches.remove(&item.id) {
                item.data["_relicSearchMatches"] = matches.into();
            }
        }
        if items.is_empty() && !normalized.is_empty() && offset == 0 && !exact_reward {
            let candidates_sql = if category == "Relics" {
                concat!(
                    "SELECT * FROM items WHERE active=1 AND (?='' OR category=?) ORDER BY ",
                    relic_order_sql!()
                )
            } else {
                concat!(
                    "SELECT * FROM items WHERE active=1 AND ",
                    public_catalog_item!(),
                    " AND (?='' OR category=?) ORDER BY name,id"
                )
            };
            let candidates = sqlx::query(candidates_sql)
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

fn catalogue_search_text(item: &CatalogItem) -> String {
    let recipe_en = nexus_domain::catalog::official_recipe_label(item, true).unwrap_or_default();
    let recipe_ru = nexus_domain::catalog::official_recipe_label(item, false).unwrap_or_default();
    normalize(&format!(
        "{} {} {} {} {} {} {} {}",
        item.name,
        item.name_ru,
        item.description,
        item.description_ru,
        aliases(&item.name_ru),
        recipe_en,
        recipe_ru,
        aliases(recipe_ru)
    ))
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
    async fn exact_store_aliases_are_hidden_in_discovery_but_saved_ids_survive() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let ids = [
            "/Lotus/Types/Foo",
            "/Lotus/StoreItems/Types/Foo",
            "/Lotus/StoreItems/Types/Unique",
        ];
        let entries: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| CatalogItem {
                id: (*id).into(),
                name: if index == 2 { "Unique" } else { "Forma" }.into(),
                name_ru: String::new(),
                category: "Misc".into(),
                description: String::new(),
                description_ru: String::new(),
                data: serde_json::json!({}),
            })
            .collect();
        db.replace_catalog(&entries, 1).await?;
        assert_eq!(db.stats().await?.count, 2);
        assert_eq!(db.search("", "Misc", 0).await?.len(), 2);
        for query in ["Forma", "Formx"] {
            let found = db.search(query, "Misc", 0).await?;
            assert_eq!(found.len(), 1, "{query}");
            assert_eq!(found[0].id, ids[0]);
        }
        assert_eq!(db.search("Unique", "", 0).await?[0].id, ids[2]);
        assert_eq!(db.item(ids[1]).await?.id, ids[1]);
        db.set_library_favorite(ids[1], true).await?;
        assert_eq!(
            db.search_library(crate::library::LibraryShelf::Favorites, "", "", 0)
                .await?[0]
                .id,
            ids[1]
        );
        db.replace_catalog(&entries[1..], 2).await?;
        assert_eq!(db.search("Forma", "Misc", 0).await?[0].id, ids[1]);
        let blueprint = CatalogItem {
            id: "/Lotus/Recipe".into(),
            name: "Blueprint".into(),
            name_ru: "Чертёж".into(),
            category: "Components".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"_recipeResultId":"/Lotus/Result","_officialRecipeLabelEn":"Nova Prime Blueprint","_officialRecipeLabelRu":"Нова Прайм (чертёж)"}),
        };
        db.enrich_catalog_items(std::slice::from_ref(&blueprint))
            .await?;
        for query in ["Nova Prime Blueprint", "Нова Прайм чертёж"] {
            assert_eq!(db.search(query, "Components", 0).await?[0].id, blueprint.id);
        }
        assert_eq!(db.item(&blueprint.id).await?.name, "Blueprint");
        Ok(())
    }
    #[tokio::test]
    async fn unicode_exact_name_precedes_components_across_pages_and_library() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let frame = CatalogItem {
            id: "nova-prime".into(),
            name: "Nova Prime".into(),
            name_ru: "Нова Прайм".into(),
            category: "Warframes".into(),
            description: "A Warframe with control over antimatter.".into(),
            description_ru: "Варфрейм. Управляет антиматерией.".into(),
            data: serde_json::json!({}),
        };
        let mut entries = vec![frame.clone()];
        for i in 0..60 {
            entries.push(CatalogItem {
                id: format!("component-{i:02}"),
                name: format!("Nova Prime Part {i}"),
                name_ru: format!("Нова Прайм — компонент {i}"),
                category: "Components".into(),
                description: "Nova Prime".into(),
                description_ru: "Нова Прайм".into(),
                data: serde_json::json!({}),
            });
        }
        let mut sagek = frame.clone();
        sagek.id = "sagek".into();
        sagek.name = "Sagek Prime".into();
        sagek.name_ru = "Сагек Прайм".into();
        sagek.category = "Primary".into();
        entries.push(sagek.clone());
        let mut barrel = sagek.clone();
        barrel.id = "sagek-barrel".into();
        barrel.name = "Sagek Prime Barrel Blueprint".into();
        barrel.name_ru = "Сагек Прайм — ствол (чертёж)".into();
        barrel.category = "Components".into();
        entries.push(barrel);
        db.replace_catalog(&entries, 1).await?;
        for query in ["Нова Прайм", "НОВА ПРАЙМ", "Нова-прайм", "Nova Prime"]
        {
            let first = db.search(query, "", 0).await?;
            assert_eq!(first.len(), 49);
            assert_eq!(first[0].id, frame.id, "{query}");
            let second = db.search(query, "", 49).await?;
            assert_eq!(second.len(), 12);
            assert!(second.iter().all(|i| first.iter().all(|f| f.id != i.id)));
            let library = db
                .search_library(crate::library::LibraryShelf::All, query, "", 0)
                .await?;
            assert_eq!(library[0].id, frame.id);
        }
        for query in ["Сагек Прайм", "сагек-прайм", "Sagek Prime"] {
            assert_eq!(db.search(query, "", 0).await?[0].id, sagek.id, "{query}");
        }
        let only_components = db.search("Нова Прайм", "Components", 0).await?;
        assert!(only_components.iter().all(|i| i.category == "Components"));
        Ok(())
    }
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
    async fn relic_search_orders_era_series_and_refinement_before_paging() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let mut items = Vec::new();
        for era in ["Axi", "Lith"] {
            for series in (1..=15).rev() {
                for quality in ["Radiant", "Flawless", "Exceptional", "Intact"] {
                    let name = format!("{era} A{series} {quality}");
                    items.push(CatalogItem {
                        id: format!("/Lotus/{}", name.replace(' ', "_")),
                        name,
                        name_ru: String::new(),
                        category: "Relics".into(),
                        description: String::new(),
                        description_ru: String::new(),
                        data: serde_json::json!({}),
                    });
                }
            }
        }
        db.replace_catalog(&items, 1).await?;
        let first = db.search("Axi", "Relics", 0).await?;
        let second = db.search("Axi", "Relics", 48).await?;
        let expected = ["Intact", "Exceptional", "Flawless", "Radiant"];
        for (index, quality) in expected.into_iter().enumerate() {
            assert_eq!(first[index].name, format!("Axi A1 {quality}"));
            assert_eq!(first[4 + index].name, format!("Axi A2 {quality}"));
            assert_eq!(first[36 + index].name, format!("Axi A10 {quality}"));
        }
        assert_eq!(first[48].id, second[0].id);
        assert_eq!(second[0].name, "Axi A13 Intact");
        assert_eq!(db.search("", "Relics", 0).await?[0].name, "Lith A1 Intact");
        Ok(())
    }
    #[tokio::test]
    async fn relic_search_matches_reward_and_localized_parent_part_without_guessing() -> Result<()>
    {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item =
            |id: &str, name: &str, ru: &str, category: &str, data: serde_json::Value| CatalogItem {
                id: id.into(),
                name: name.into(),
                name_ru: ru.into(),
                category: category.into(),
                description: String::new(),
                description_ru: String::new(),
                data,
            };
        let r = |id: &str, name: &str, reward_id: &str, reward_name: &str| {
            item(
                id,
                name,
                "",
                "Relics",
                serde_json::json!({"rewards":[{"item":{"uniqueName":reward_id,"name":reward_name},"chance":100}]}),
            )
        };
        db.replace_catalog(&[
            item("nova","Nova Prime","Нова Прайм","Warframes",serde_json::json!({})),
            item("partComponent","Neuroptics","Нейрооптика","Components",serde_json::json!({"parentUniqueNames":["nova"],"drops":[{"type":"Nova Prime Neuroptics Blueprint"}]})),
            item("otherComponent","Neuroptics","Нейрооптика","Components",serde_json::json!({"parentUniqueNames":["nova"],"drops":[{"type":"Different Reward"}]})),
            r("lithBronze","Lith A2 Intact","partBlueprint","Nova Prime Neuroptics Blueprint"),
            r("lithGold","Lith A2 Flawless","partBlueprint","Nova Prime Neuroptics Blueprint"),
            r("falseBronze","Lith A5 Intact","otherBlueprint","Unrelated Neuroptics Blueprint"),
        ], 1).await?;
        for query in [
            "Nova Prime",
            "Нова Прайм",
            "нова прайм нейрооптика",
            "Nova Prime Neuroptics Blueprint",
        ] {
            let found = db.search(query, "Relics", 0).await?;
            assert_eq!(found.len(), 2, "query: {query}");
            assert_eq!(found[0].id, "lithBronze");
            assert_eq!(found[1].id, "lithGold");
            assert_eq!(
                found[0].data["_relicSearchMatches"][0]["id"],
                "partBlueprint"
            );
        }
        assert_eq!(
            db.search("Unrelated Neuroptics", "Relics", 0).await?[0].id,
            "falseBronze"
        );
        assert_eq!(db.search("Lith A2", "Relics", 0).await?.len(), 2);
        assert!(db.search("Nova Prime", "Relics", 2).await?.is_empty());
        let exact = format!(
            "{}partBlueprint",
            nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX
        );
        assert_eq!(db.search(&exact, "Relics", 0).await?.len(), 2);
        let absent = format!(
            "{}Nova Prime",
            nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX
        );
        assert!(db.search(&absent, "Relics", 0).await?.is_empty());
        Ok(())
    }
    #[tokio::test]
    async fn legacy_line_ending_checksums_upgrade_without_accepting_unknowns() -> Result<()> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        let _db = Database::init(pool.clone()).await?;
        for (version, old, _) in LEGACY_MIGRATION_CHECKSUMS {
            let legacy: Vec<u8> = (0..old.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&old[i..i + 2], 16).unwrap())
                .collect();
            sqlx::query("UPDATE _sqlx_migrations SET checksum=? WHERE version=?")
                .bind(legacy)
                .bind(version)
                .execute(&pool)
                .await?;
        }
        let _db = Database::init(pool.clone()).await?;
        for (version, _, new) in LEGACY_MIGRATION_CHECKSUMS {
            let checksum: String =
                sqlx::query_scalar("SELECT hex(checksum) FROM _sqlx_migrations WHERE version=?")
                    .bind(version)
                    .fetch_one(&pool)
                    .await?;
            assert_eq!(checksum, *new);
        }
        sqlx::query("UPDATE _sqlx_migrations SET checksum=x'1234' WHERE version=3")
            .execute(&pool)
            .await?;
        assert!(Database::init(pool.clone()).await.is_err());
        let checksum: String =
            sqlx::query_scalar("SELECT hex(checksum) FROM _sqlx_migrations WHERE version=3")
                .fetch_one(&pool)
                .await?;
        assert_eq!(checksum, "1234");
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
