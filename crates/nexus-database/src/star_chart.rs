//! Read-only chart projection of the public SQLite catalogue and existing drop cache.
use super::{Database, decode};
use anyhow::Result;
use nexus_domain::{
    acquisition,
    catalog::CatalogItem,
    star_chart::{self, ChartData, ChartNode},
};

impl Database {
    pub async fn star_chart_nodes(&self) -> Result<Vec<ChartNode>> {
        let rows = sqlx::query("SELECT id,name,name_ru,category,description,description_ru,data FROM items WHERE active=1 AND category='Node' ORDER BY id")
            .fetch_all(&self.pool).await?;
        let items = rows
            .into_iter()
            .map(decode)
            .collect::<Result<Vec<CatalogItem>>>()?;
        Ok(star_chart::chart_nodes(&items))
    }
    pub async fn star_chart_data(&self) -> Result<ChartData> {
        let rows=sqlx::query("SELECT id,name,name_ru,category,description,description_ru,data FROM items WHERE active=1 AND category IN ('Node','Resources','Misc') ORDER BY id")
            .fetch_all(&self.pool).await?;
        let items = rows
            .into_iter()
            .map(decode)
            .collect::<Result<Vec<CatalogItem>>>()?;
        let catalog_at = self.stats().await?.last_sync;
        // A malformed or unavailable drop cache is optional, not reason to hide the catalogue.
        // Legacy v2 is not used for map reward probabilities because it lacks scope metadata.
        let drop_table = self
            .cached::<acquisition::Index>(acquisition::CACHE_KEY)
            .await
            .ok()
            .flatten();
        Ok(ChartData::from_items(
            &items,
            catalog_at,
            drop_table.as_ref().map(|s| (&s.data, s.fetched_at)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[tokio::test]
    async fn chart_reads_local_catalogue_and_preserves_cache() -> Result<()> {
        let db = Database::init(
            sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect("sqlite::memory:")
                .await?,
        )
        .await?;
        let node = CatalogItem {
            id: "SolNode15".into(),
            name: "Pacific".into(),
            name_ru: "Pacific".into(),
            category: "Node".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"systemName":"Earth","systemIndex":2,"nodeType":0,"missionIndex":3,"factionIndex":0,"minEnemyLevel":3,"maxEnemyLevel":6}),
        };
        let resource = CatalogItem {
            id: "test-resource".into(),
            name: "Test Resource".into(),
            name_ru: "Тестовый ресурс".into(),
            category: "Resources".into(),
            description: "Location: Earth".into(),
            description_ru: "Местонахождение: Земля".into(),
            data: json!({"category":"Resources","uniqueName":"test-resource","name":"Test Resource"}),
        };
        db.replace_catalog(&[node, resource], 123).await?;
        let before = db.stats().await?;
        let chart = db.star_chart_data().await?;
        assert_eq!(chart.nodes.len(), 1);
        assert_eq!(chart.resources.len(), 1);
        assert_eq!(chart.resources[0].regions[0].region, 2);
        assert_eq!(chart.catalog_at, Some(123));
        assert!(chart.drop_table_at.is_none());
        assert_eq!(db.star_chart_nodes().await?[0].id, "SolNode15");
        assert_eq!(db.stats().await?.count, before.count);
        assert!(
            db.cached::<acquisition::Index>(acquisition::CACHE_KEY)
                .await?
                .is_none()
        );
        Ok(())
    }
}
