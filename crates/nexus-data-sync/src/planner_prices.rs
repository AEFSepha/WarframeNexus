//! Explicit, bounded Planner quote requests. Shares Market's rate-limited service and cache.
use crate::{
    Event,
    live::{LiveEvent, Service, now, parse_manifest, parse_orders, valid_slug},
};
use nexus_domain::{
    live::{Order, Snapshot},
    planner_market::{PAGE_SIZE, PlannerQuote, PurchaseEstimate, estimate},
};
use std::{collections::BTreeSet, sync::mpsc, time::Duration};

impl Service {
    pub(crate) async fn planner_prices(
        &self,
        generation: u64,
        requests: Vec<(String, u64)>,
        platform: String,
        crossplay: bool,
        events: mpsc::Sender<Event>,
    ) {
        let mut seen = BTreeSet::new();
        // Planner is usable before the user has ever visited the Market tab. Load the
        // same exact manifest once if it does not yet exist; never guess links by name.
        let manifest_result = tokio::time::timeout(Duration::from_secs(12), async {
            let _guard = self.manifest.lock().await;
            if self
                .db
                .cached::<serde_json::Value>("market-manifest")
                .await?
                .is_none()
            {
                let rows = parse_manifest(
                    &self
                        .http
                        .get_with_headers(
                            "https://api.warframe.market/v2/items",
                            &[("Language", "ru")],
                        )
                        .await?,
                )?;
                let time = now();
                self.db.replace_market(&rows, time).await?;
                let _ = events.send(Event::Live(LiveEvent::Manifest {
                    i64_time: time,
                    cached: false,
                    refreshing: false,
                }));
            }
            Ok::<_, anyhow::Error>(())
        })
        .await;
        let manifest_error = match manifest_result {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("{e:#}")),
            Err(_) => Some("Market manifest timeout".into()),
        };
        let mut network_failed = manifest_error.is_some();
        let valid_platform = ["pc", "ps4", "xbox", "switch", "mobile"].contains(&platform.as_str());
        for (id, quantity) in requests.into_iter().take(PAGE_SIZE) {
            if quantity == 0 || !seen.insert(id.clone()) {
                continue;
            }
            let mut quote = PlannerQuote {
                id: id.clone(),
                market: None,
                estimate: PurchaseEstimate {
                    requested: quantity,
                    ..Default::default()
                },
                fetched_at: None,
                error: None,
            };
            let result = async {
                anyhow::ensure!(valid_platform, "Invalid Market platform");
                let Some(item) = self.db.market_for_item(&id).await? else {
                    quote.error = manifest_error.clone();
                    return Ok::<(), anyhow::Error>(());
                };
                anyhow::ensure!(valid_slug(&item.slug), "Invalid Market slug");
                quote.market = Some(item.clone());
                let key = format!("orders:{}:{}:{}", item.id, platform, crossplay);
                let _guard = self.orders.lock().await;
                let cached = self.db.cached::<Vec<Order>>(&key).await?;
                if let Some(snapshot) = &cached {
                    quote.estimate = estimate(&snapshot.data, quantity);
                    quote.fetched_at = Some(snapshot.fetched_at);
                }
                if cached.as_ref().is_none_or(|s| s.stale(now(), 60)) {
                    // If one source request failed, do not hammer it for every remaining item.
                    // Remaining cached data is still usable and marked by its actual age.
                    if network_failed {
                        quote.error = Some("Market refresh deferred".into());
                        return Ok(());
                    }
                    let url = format!("https://api.warframe.market/v2/orders/item/{}", item.slug);
                    let headers = [
                        ("Platform", platform.as_str()),
                        ("Crossplay", if crossplay { "true" } else { "false" }),
                    ];
                    let fetch = async {
                        let bytes = self.http.get_with_headers(&url, &headers).await?;
                        let snapshot = Snapshot {
                            fetched_at: now(),
                            data: parse_orders(&bytes)?,
                        };
                        self.db.cache(&key, &snapshot).await?;
                        Ok::<_, anyhow::Error>(snapshot)
                    };
                    match tokio::time::timeout(Duration::from_secs(8), fetch).await {
                        Ok(Ok(snapshot)) => {
                            quote.estimate = estimate(&snapshot.data, quantity);
                            quote.fetched_at = Some(snapshot.fetched_at);
                        }
                        Ok(Err(e)) => {
                            network_failed = true;
                            quote.error = Some(format!("{e:#}"));
                        }
                        Err(_) => {
                            network_failed = true;
                            quote.error = Some("Market request timeout".into());
                        }
                    }
                }
                Ok(())
            }
            .await;
            if let Err(error) = result {
                quote.error = Some(format!("{error:#}"));
            }
            let _ = events.send(Event::Live(LiveEvent::PlannerPrice { generation, quote }));
        }
        let _ = events.send(Event::Live(LiveEvent::PlannerPricesDone { generation }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Http, live::LiveCommand};
    use nexus_database::Database;
    use nexus_domain::catalog::CatalogItem;
    use serde_json::json;
    #[tokio::test]
    async fn cached_planner_estimates_keep_platform_and_missing_links_separate()
    -> anyhow::Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-planner-price-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&folder)?;
        let db = Database::open(&folder.join("test.sqlite3")).await?;
        let catalog = CatalogItem {
            id: "item-a".into(),
            name: "Part A".into(),
            name_ru: String::new(),
            category: "Components".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({}),
        };
        db.replace_catalog(&[catalog], now()).await?;
        let market = serde_json::from_value(
            json!({"id":"m1","gameRef":"item-a","slug":"part_a","i18n":{"en":{"name":"Part A"}}}),
        )?;
        db.replace_market(&[market], now()).await?;
        let orders: Vec<Order> = serde_json::from_value(json!([
            {"id":"a","type":"sell","platinum":5,"quantity":1,"visible":true,"user":{"ingameName":"Test","status":"ingame","platform":"pc"}},
            {"id":"b","type":"sell","platinum":8,"quantity":2,"visible":true,"user":{"ingameName":"TestB","status":"online","platform":"pc"}}
        ]))?;
        db.cache(
            "orders:m1:pc:false",
            &Snapshot {
                fetched_at: now(),
                data: orders,
            },
        )
        .await?;
        let service = Service::new(db.clone(), Http::new()?);
        let (sender, receiver) = mpsc::channel();
        service
            .handle(
                LiveCommand::PlannerPrices {
                    generation: 1,
                    requests: vec![("item-a".into(), 2), ("unknown".into(), 3)],
                    platform: "pc".into(),
                    crossplay: false,
                },
                sender,
            )
            .await;
        let mut results = std::collections::BTreeMap::new();
        let mut done = false;
        for event in receiver.try_iter() {
            match event {
                Event::Live(LiveEvent::PlannerPrice { quote, .. }) => {
                    results.insert(quote.id.clone(), quote);
                }
                Event::Live(LiveEvent::PlannerPricesDone { generation: 1 }) => done = true,
                _ => {}
            }
        }
        assert!(done);
        assert_eq!(results["item-a"].estimate.platinum, 13);
        assert_eq!(results["item-a"].estimate.covered, 2);
        assert!(results["unknown"].market.is_none());
        assert!(results["unknown"].fetched_at.is_none());
        assert!(
            db.cached::<Vec<Order>>("orders:m1:switch:false")
                .await?
                .is_none()
        );
        drop(service);
        drop(db);
        let _ = std::fs::remove_dir_all(&folder);
        Ok(())
    }
}
