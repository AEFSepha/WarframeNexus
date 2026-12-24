use super::*;
use nexus_domain::{
    Refinement,
    live::{MarketItem, Snapshot},
    relic::family_name,
};
use serde::{Serialize, de::DeserializeOwned};

impl Database {
    pub async fn remove_cache(&self, key: &str) -> Result<()> {
        sqlx::query("DELETE FROM http_cache WHERE key=?")
            .bind(key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    pub async fn cached<T: DeserializeOwned>(&self, key: &str) -> Result<Option<Snapshot<T>>> {
        let row = sqlx::query("SELECT fetched_at,data FROM http_cache WHERE key=?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|r| {
            Ok(Snapshot {
                fetched_at: r.try_get("fetched_at")?,
                data: serde_json::from_str(r.try_get("data")?)?,
            })
        })
        .transpose()
    }
    pub async fn cache<T: Serialize>(&self, key: &str, snapshot: &Snapshot<T>) -> Result<()> {
        sqlx::query("INSERT INTO http_cache(key,fetched_at,data) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET fetched_at=excluded.fetched_at,data=excluded.data")
            .bind(key).bind(snapshot.fetched_at).bind(serde_json::to_string(&snapshot.data)?).execute(&self.pool).await?;
        Ok(())
    }
    pub async fn replace_market(&self, items: &[MarketItem], now: i64) -> Result<()> {
        ensure!(!items.is_empty(), "Пустой каталог Market");
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM market_links")
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM market_items")
            .execute(&mut *tx)
            .await?;
        for item in items {
            ensure!(
                !item.id.is_empty() && !item.slug.is_empty(),
                "Нет Market ID/slug"
            );
            let search = normalize(&format!(
                "{} {} {}",
                item.name(),
                item.english(),
                aliases(item.name())
            ));
            sqlx::query("INSERT INTO market_items(id,slug,game_ref,name,search_text,data) VALUES(?,?,?,?,?,?)")
                .bind(&item.id).bind(&item.slug).bind(&item.game_ref).bind(item.english()).bind(search).bind(serde_json::to_string(item)?).execute(&mut *tx).await?;
        }
        rebuild_links(&mut tx).await?;
        sqlx::query("INSERT INTO http_cache(key,fetched_at,data) VALUES('market-manifest',?,'{}') ON CONFLICT(key) DO UPDATE SET fetched_at=excluded.fetched_at").bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn market_search(&self, query: &str, offset: usize) -> Result<Vec<MarketItem>> {
        let tokens: Vec<_> = normalize(query)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        // Small manifest; filter normalized literal tokens in Rust, without SQL LIKE syntax.
        let rows = sqlx::query("SELECT search_text,data FROM market_items ORDER BY name,id")
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter()
            .filter(|r| {
                let s: String = r.get("search_text");
                tokens.iter().all(|t| s.contains(t))
            })
            .skip(offset)
            .take(49)
            .map(|r| Ok(serde_json::from_str(r.try_get("data")?)?))
            .collect()
    }
    pub async fn market_for_item(&self, id: &str) -> Result<Option<MarketItem>> {
        sqlx::query_scalar::<_,String>("SELECT m.data FROM market_links l JOIN market_items m ON l.market_id=m.id WHERE l.item_id=?").bind(id).fetch_optional(&self.pool).await?.map(|s|Ok(serde_json::from_str(&s)?)).transpose()
    }
    pub async fn market_by_game_ref(&self, id: &str) -> Result<Option<MarketItem>> {
        let rows = sqlx::query_scalar::<_, String>(
            "SELECT data FROM market_items WHERE game_ref=? LIMIT 2",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        if rows.len() == 1 {
            Ok(Some(serde_json::from_str(&rows[0])?))
        } else {
            Ok(None)
        }
    }
    pub async fn market_by_id(&self, id: &str) -> Result<Option<MarketItem>> {
        sqlx::query_scalar::<_, String>("SELECT data FROM market_items WHERE id=?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(|s| Ok(serde_json::from_str(&s)?))
            .transpose()
    }
    pub async fn relic_family(&self, id: &str) -> Result<Vec<CatalogItem>> {
        let item = self.item(id).await?;
        ensure!(item.category == "Relics", "Это не реликвия");
        if item.name == "Requiem Eterna Relic" {
            let mut item = item;
            if let Some(snapshot) = self
                .cached::<nexus_domain::acquisition::Index>(nexus_domain::acquisition::CACHE_KEY)
                .await
                .ok()
                .flatten()
            {
                let sources =
                    nexus_domain::acquisition::relic_index_sources(&item.name, &snapshot.data);
                if !sources.is_empty() {
                    item.data["_acquisition"] = serde_json::to_value(sources)?;
                    item.data["_acquisitionAt"] = snapshot.fetched_at.into();
                }
            }
            return Ok(vec![item]);
        }
        let base = family_name(&item.name).context("Неизвестный тип улучшения реликвии")?;
        let suffixes = ["Bronze", "Silver", "Gold", "Platinum"];
        let prefix = suffixes.iter().find_map(|s| item.id.strip_suffix(s));
        let cached = self
            .cached::<nexus_domain::acquisition::Index>(nexus_domain::acquisition::CACHE_KEY)
            .await
            .ok()
            .flatten();
        let mut variants = Vec::new();
        for (quality, suffix) in Refinement::ALL.into_iter().zip(suffixes) {
            let rows =
                sqlx::query("SELECT * FROM items WHERE active=1 AND category='Relics' AND name=?")
                    .bind(format!("{base} {}", quality.label()))
                    .fetch_all(&self.pool)
                    .await?;
            let candidates = rows
                .into_iter()
                .map(decode)
                .collect::<Result<Vec<CatalogItem>>>()?;
            let expected = prefix.map(|p| format!("{p}{suffix}"));
            let selected = candidates
                .iter()
                .find(|r| r.id == item.id || expected.as_ref() == Some(&r.id))
                .or_else(|| {
                    if candidates.len() == 1 {
                        candidates.first()
                    } else {
                        None
                    }
                });
            if let Some(mut variant) = selected.cloned() {
                if let Some(snapshot) = &cached
                    && candidates.len() == 1
                {
                    let sources = nexus_domain::acquisition::relic_index_sources(
                        &variant.name,
                        &snapshot.data,
                    );
                    if !sources.is_empty() {
                        variant.data["_acquisition"] = serde_json::to_value(sources)?;
                        variant.data["_acquisitionAt"] = snapshot.fetched_at.into();
                    }
                }
                variants.push(variant);
            }
        }
        ensure!(!variants.is_empty(), "В базе нет вариантов реликвии");
        Ok(variants)
    }
}

pub(super) async fn rebuild_links(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>) -> Result<()> {
    sqlx::query("DELETE FROM market_links")
        .execute(&mut **tx)
        .await?;
    // Only explicit WFCD IDs or an unambiguous exact gameRef. Never guess set names.
    sqlx::query("INSERT INTO market_links(item_id,market_id,method) SELECT i.id,m.id,'WFCD marketInfo.id' FROM items i JOIN market_items m ON m.id=json_extract(i.data,'$.marketInfo.id')").execute(&mut **tx).await?;
    sqlx::query("INSERT OR IGNORE INTO market_links(item_id,market_id,method) SELECT i.id,m.id,'gameRef' FROM items i JOIN market_items m ON m.game_ref=i.id WHERE m.game_ref<>'' AND (SELECT count(*) FROM market_items x WHERE x.game_ref=i.id)=1").execute(&mut **tx).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn relic_family_preserves_exact_id_and_scoped_drop_rows() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let mut items = Vec::new();
        for (family, prefix) in [
            ("Meso Y2", "TestY2"),
            ("Lith G12", "DuplicateA"),
            ("Lith G12", "DuplicateB"),
        ] {
            for (quality, suffix) in Refinement::ALL
                .into_iter()
                .zip(["Bronze", "Silver", "Gold", "Platinum"])
            {
                items.push(CatalogItem {
                    id: format!("{prefix}{suffix}"), name: format!("{family} {}", quality.label()),
                    category: "Relics".into(), name_ru: String::new(), description: String::new(), description_ru: String::new(),
                    data: serde_json::json!({"category":"Relics","name":format!("{family} {}",quality.label())}),
                });
            }
        }
        db.replace_catalog(&items, 10).await?;
        let index = nexus_domain::acquisition::parse(&serde_json::json!({"missionRewards":{"Earth":{"Test":{"gameMode":"Defense","rewards":{"A":[{"itemName":"Meso Y2 Relic","chance":12.5},{"itemName":"Meso Y2 Relic (Radiant)","chance":3.0}]}}}}})).unwrap();
        db.cache(
            nexus_domain::acquisition::CACHE_KEY,
            &Snapshot {
                fetched_at: 20,
                data: index,
            },
        )
        .await?;
        let variants = db.relic_family("TestY2Platinum").await?;
        assert_eq!(variants.len(), 4);
        assert_eq!(
            nexus_domain::acquisition::sources(&variants[0].data).len(),
            1
        );
        assert_eq!(
            nexus_domain::acquisition::sources(&variants[3].data).len(),
            2
        );
        assert_eq!(variants[3].data["_acquisitionAt"], 20);
        let duplicate = db.relic_family("DuplicateBGold").await?;
        assert_eq!(duplicate.len(), 4);
        assert!(duplicate.iter().all(|i| i.id.starts_with("DuplicateB")));
        Ok(())
    }
    #[tokio::test]
    async fn manifest_links_cache_and_invalid_refresh_are_atomic() -> Result<()> {
        let db = Database::init(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let item = CatalogItem {
            id: "/Lotus/Wisp".into(),
            name: "Wisp Prime".into(),
            name_ru: "Висп Прайм".into(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({}),
        };
        db.replace_catalog(std::slice::from_ref(&item), 10).await?;
        let market: MarketItem = serde_json::from_value(
            serde_json::json!({"id":"m1","slug":"wisp_prime_set","gameRef":"/Lotus/Wisp","i18n":{"en":{"name":"Wisp Prime Set"},"ru":{"name":"Висп Прайм: Комплект"}}}),
        )?;
        db.replace_market(std::slice::from_ref(&market), 20).await?;
        assert_eq!(db.market_search("висп", 0).await?[0].id, "m1");
        assert_eq!(
            db.market_for_item("/Lotus/Wisp").await?.unwrap().slug,
            "wisp_prime_set"
        );
        db.replace_catalog(&[item], 21).await?;
        assert_eq!(
            db.market_for_item("/Lotus/Wisp").await?.unwrap().id,
            "m1",
            "обновление WFCD сохраняет связь с каталогом Market"
        );
        assert!(db.replace_market(&[], 30).await.is_err());
        let mut bad = market.clone();
        bad.id = String::new();
        assert!(db.replace_market(&[market, bad], 40).await.is_err());
        assert_eq!(db.market_search("wisp", 0).await?.len(), 1);
        db.cache(
            "orders:pc",
            &Snapshot {
                fetched_at: 42,
                data: vec![1, 2],
            },
        )
        .await?;
        assert_eq!(
            db.cached::<Vec<i32>>("orders:pc").await?.unwrap().data,
            vec![1, 2]
        );
        assert!(db.cached::<Vec<i32>>("orders:switch").await?.is_none());
        assert_eq!(
            db.cached::<serde_json::Value>("market-manifest")
                .await?
                .unwrap()
                .fetched_at,
            20
        );
        Ok(())
    }
}
