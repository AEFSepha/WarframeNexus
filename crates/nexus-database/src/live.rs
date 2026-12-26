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
    async fn active_reward_item(&self, id: &str) -> Result<Option<CatalogItem>> {
        sqlx::query("SELECT * FROM items WHERE active=1 AND id=?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(decode)
            .transpose()
    }

    async fn relic_reward_display(
        &self,
        id: &str,
        raw: &str,
    ) -> Result<(Option<String>, Option<String>)> {
        let (quantity, name) = raw
            .split_once("X ")
            .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            .map_or((None, raw), |(n, name)| (Some(n), name));
        let mut item = self.active_reward_item(id).await?;
        let mut art = None;
        if item.is_none()
            && let Some(prefix) = id.strip_suffix("Blueprint")
        {
            let alternative = format!("{prefix}Component");
            if let Some(candidate) = self.active_reward_item(&alternative).await?
                && candidate.category == "Components"
                && candidate.data["drops"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|d| d["type"].as_str() == Some(name))
            {
                art = Some(candidate.id.clone());
                item = Some(candidate);
            }
        }
        let Some(item) = item else {
            return Ok((None, None));
        };
        let local = if item.name == name && !item.name_ru.is_empty() {
            Some(item.name_ru.clone())
        } else {
            let mut candidates = std::collections::BTreeSet::new();
            for parent_id in item.data["parentUniqueNames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
            {
                if let Some(parent) = self.active_reward_item(parent_id).await?
                    && !parent.name_ru.is_empty()
                    && let Some(suffix) = name
                        .strip_prefix(&parent.name)
                        .and_then(|s| s.strip_prefix(' '))
                {
                    let part = if suffix == "Blueprint" && item.name == "Blueprint" {
                        Some("Чертёж".to_owned())
                    } else if suffix == item.name && !item.name_ru.is_empty() {
                        Some(item.name_ru.clone())
                    } else if suffix == format!("{} Blueprint", item.name)
                        && !item.name_ru.is_empty()
                    {
                        Some(format!("{} (чертёж)", item.name_ru))
                    } else {
                        None
                    };
                    if let Some(part) = part {
                        candidates.insert(format!("{} · {part}", parent.name_ru));
                    }
                }
            }
            if candidates.len() == 1 {
                candidates.into_iter().next()
            } else {
                None
            }
        };
        Ok((
            local.map(|label| {
                if let Some(count) = quantity {
                    format!("{count}× {label}")
                } else {
                    label
                }
            }),
            art,
        ))
    }

    async fn enrich_relic_reward_display(&self, variants: &mut [CatalogItem]) -> Result<()> {
        let mut labels = std::collections::BTreeMap::new();
        for variant in variants {
            if let Some(rows) = variant.data["rewards"].as_array_mut() {
                for row in rows {
                    let data = &mut row["item"];
                    let (Some(id), Some(name)) =
                        (data["uniqueName"].as_str(), data["name"].as_str())
                    else {
                        continue;
                    };
                    let key = (id.to_owned(), name.to_owned());
                    if !labels.contains_key(&key) {
                        let value = self.relic_reward_display(id, name).await?;
                        labels.insert(key.clone(), value);
                    }
                    if let Some((ru, art)) = labels.get(&key) {
                        if let Some(ru) = ru {
                            data["_nameRu"] = ru.clone().into();
                        }
                        if let Some(art) = art {
                            data["_artId"] = art.clone().into();
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// A reward search indexes the source's exact reward IDs and names. The
    /// blueprint-to-component association is the same verified presentation-only
    /// alias as the detail page: exact expected ID *and* matching source drop name.
    pub(super) async fn relic_reward_matches(
        &self,
        query: &str,
    ) -> Result<std::collections::BTreeMap<String, Vec<serde_json::Value>>> {
        let exact_id = query.strip_prefix(nexus_domain::relic::EXACT_REWARD_QUERY_PREFIX);
        let query = normalize(query);
        let alias = aliases(&query);
        let rows = sqlx::query(r#"
            WITH reward_rows AS MATERIALIZED (
                SELECT relic.id AS relic_id,
                    json_extract(reward.value,'$.item.uniqueName') AS reward_id,
                    COALESCE(json_extract(reward.value,'$.item.name'),'') AS reward_name
                FROM items relic JOIN json_each(relic.data,'$.rewards') reward
                WHERE relic.active=1 AND relic.category='Relics'
            ), identities AS MATERIALIZED (
                SELECT DISTINCT reward_id,reward_name FROM reward_rows
            ), labels AS MATERIALIZED (
                SELECT identities.reward_id,identities.reward_name,
                    COALESCE(exact.name,fallback.name,'') AS part,
                    COALESCE(exact.name_ru,fallback.name_ru,'') AS part_ru,
                    COALESCE(parent.name,'') AS parent,
                    COALESCE(parent.name_ru,'') AS parent_ru,
                    COALESCE(parent.id,'') AS parent_id,
                    COALESCE(json_extract(exact.data,'$._recipeResultId'),'') AS crafted_id
                FROM identities
                LEFT JOIN items exact ON exact.active=1 AND exact.id=identities.reward_id
                LEFT JOIN items fallback ON exact.id IS NULL AND fallback.active=1
                    AND fallback.category='Components'
                    AND substr(identities.reward_id,-9)='Blueprint'
                    AND fallback.id=substr(identities.reward_id,1,length(identities.reward_id)-9)||'Component'
                    AND EXISTS(SELECT 1 FROM json_each(fallback.data,'$.drops') drop_row
                        WHERE json_extract(drop_row.value,'$.type')=identities.reward_name)
                LEFT JOIN json_each(COALESCE(exact.data,fallback.data),'$.parentUniqueNames') link
                LEFT JOIN items parent ON parent.active=1 AND parent.id=link.value
            ) SELECT relic_id,reward_rows.reward_id,reward_rows.reward_name,part,part_ru,parent,parent_ru,parent_id,crafted_id
              FROM reward_rows JOIN labels ON labels.reward_id=reward_rows.reward_id
                AND labels.reward_name=reward_rows.reward_name
            "#)
            .fetch_all(&self.pool)
            .await?;
        let matches = |s: &str, q: &str| {
            let name = normalize(s);
            q.split_whitespace()
                .all(|word| name.split_whitespace().any(|token| token.starts_with(word)))
        };
        let mut result = std::collections::BTreeMap::<String, Vec<serde_json::Value>>::new();
        for row in rows {
            let relic: String = row.try_get("relic_id")?;
            let id: String = row.try_get("reward_id")?;
            let name: String = row.try_get("reward_name")?;
            let part: String = row.try_get("part")?;
            let part_ru: String = row.try_get("part_ru")?;
            let parent: String = row.try_get("parent")?;
            let parent_ru: String = row.try_get("parent_ru")?;
            let crafted_id: String = row.try_get("crafted_id")?;
            let parent_id: String = row.try_get("parent_id")?;
            // Never match a part to an unrelated parent merely by a similar name.
            let localized = if name == part && !part_ru.is_empty() {
                Some(part_ru)
            } else if !parent.is_empty() && !parent_ru.is_empty() {
                name.strip_prefix(&parent)
                    .and_then(|s| s.strip_prefix(' '))
                    .and_then(|suffix| {
                        if suffix == part && !part_ru.is_empty() {
                            Some(format!("{parent_ru} · {part_ru}"))
                        } else if suffix == format!("{part} Blueprint") && !part_ru.is_empty() {
                            Some(format!("{parent_ru} · {part_ru} (чертёж)"))
                        } else if suffix == "Blueprint" && part == "Blueprint" {
                            Some(format!("{parent_ru} · Чертёж"))
                        } else {
                            None
                        }
                    })
            } else {
                None
            };
            let matched = if let Some(exact_id) = exact_id {
                exact_id == id || exact_id == crafted_id || exact_id == parent_id
            } else {
                matches(&name, &query)
                    || matches(&name, &alias)
                    || localized.as_ref().is_some_and(|ru| matches(ru, &query))
            };
            if !matched {
                continue;
            }
            let entries = result.entry(relic).or_default();
            if !entries
                .iter()
                .any(|v| v["id"].as_str() == Some(id.as_str()))
            {
                entries.push(serde_json::json!({"id":id,"name":name,"name_ru":localized}));
            }
        }
        Ok(result)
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
            let mut variants = vec![item];
            self.enrich_relic_reward_display(&mut variants).await?;
            return Ok(variants);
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
        self.enrich_relic_reward_display(&mut variants).await?;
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
    async fn relic_reward_presentation_keeps_quantities_and_blueprint_identity() -> Result<()> {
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
        let parent = item(
            "PrimeFrame",
            "Test Prime",
            "Тест Прайм",
            "Warframes",
            serde_json::json!({}),
        );
        let component = item(
            "PrimeFrameChassisComponent",
            "Chassis",
            "Каркас",
            "Components",
            serde_json::json!({"parentUniqueNames":["PrimeFrame"],"drops":[{"type":"Test Prime Chassis Blueprint"}]}),
        );
        let forma = item("Forma", "Forma", "Форма", "Misc", serde_json::json!({}));
        db.replace_catalog(&[parent, component, forma], 10).await?;
        assert_eq!(
            db.relic_reward_display("PrimeFrameChassisBlueprint", "Test Prime Chassis Blueprint")
                .await?,
            (
                Some("Тест Прайм · Каркас (чертёж)".into()),
                Some("PrimeFrameChassisComponent".into())
            )
        );
        assert_eq!(
            db.relic_reward_display(
                "PrimeFrameChassisBlueprint",
                "Other Prime Chassis Blueprint"
            )
            .await?,
            (None, None)
        );
        assert_eq!(
            db.relic_reward_display("Forma", "2X Forma").await?,
            (Some("2× Форма".into()), None)
        );
        let relic = item(
            "Relic",
            "Lith A1 Intact",
            "Лит A1",
            "Relics",
            serde_json::json!({"rewards":[
                {"item":{"uniqueName":"PrimeFrameChassisBlueprint","name":"Test Prime Chassis Blueprint"},"chance":100}
            ]}),
        );
        let mut family = vec![relic];
        db.enrich_relic_reward_display(&mut family).await?;
        let reward = &nexus_domain::relic::rewards(&family[0]).unwrap()[0];
        assert_eq!(reward.id, "PrimeFrameChassisBlueprint");
        assert_eq!(reward.image_id(), "PrimeFrameChassisComponent");
        assert_eq!(reward.display_name(false), "Тест Прайм · Каркас (чертёж)");
        assert_eq!(reward.display_name(true), "Test Prime Chassis Blueprint");
        Ok(())
    }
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
