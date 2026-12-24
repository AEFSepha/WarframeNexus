use crate::{
    Event,
    live::{LiveEvent, Service, now, parse_orders, valid_slug},
};
use nexus_domain::{
    live::{Order, Snapshot},
    relic::{PriceMethod, Reward, RewardQuote, reward_price},
};
use std::{
    collections::HashSet,
    sync::{atomic::Ordering, mpsc},
};

impl Service {
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn reward_prices(
        &self,
        generation: u64,
        rewards: Vec<Reward>,
        platform: String,
        crossplay: bool,
        method: PriceMethod,
        force: bool,
        events: mpsc::Sender<Event>,
    ) {
        self.price_generation
            .fetch_max(generation, Ordering::SeqCst);
        let emit = |quote| {
            let _ = events.send(Event::Live(LiveEvent::RewardPrice { generation, quote }));
        };
        let mut seen = HashSet::new();
        for reward in rewards {
            if self.price_generation.load(Ordering::SeqCst) != generation {
                break;
            }
            if !seen.insert(reward.id.clone()) {
                continue;
            }
            let mut quote = RewardQuote {
                id: reward.id.clone(),
                slug: None,
                platinum: None,
                ducats: None,
                count: 0,
                fetched_at: None,
                note: String::new(),
                error: None,
            };
            // Exact non-tradable Forma recipe identity, never inferred from a missing Market link.
            if reward.id == "/Lotus/Types/Recipes/Components/FormaBlueprint" {
                quote.platinum = Some(0.);
                quote.ducats = Some(0.);
                quote.note = "Необмениваемый чертёж Формы: 0 платины / 0 дукатов".into();
                emit(quote);
                continue;
            }
            let result = async {
                anyhow::ensure!(
                    ["pc", "ps4", "xbox", "switch", "mobile"].contains(&platform.as_str()),
                    "Неизвестная платформа"
                );
                let item = if let Some(id) = &reward.market_id {
                    self.db.market_by_id(id).await?
                } else {
                    self.db.market_for_item(&reward.id).await?
                };
                let Some(item) = item else {
                    quote.note = "Нет точного соответствия в каталоге Market".into();
                    return Ok::<_, anyhow::Error>(());
                };
                anyhow::ensure!(valid_slug(&item.slug), "Неверный slug Market");
                quote.slug = Some(item.slug.clone());
                quote.ducats = item.extra.get("ducats").and_then(|v| v.as_f64());
                let key = format!("orders:{}:{}:{}", item.id, platform, crossplay);
                let _guard = self.orders.lock().await;
                if self.price_generation.load(Ordering::SeqCst) != generation {
                    return Ok(());
                }
                let old = self.db.cached::<Vec<Order>>(&key).await?;
                let apply = |q: &mut RewardQuote, s: &Snapshot<Vec<Order>>| {
                    let (price, count) = reward_price(&s.data, method);
                    q.platinum = price;
                    q.count = count;
                    q.fetched_at = Some(s.fetched_at);
                    q.note = if count == 0 {
                        "Нет подходящих онлайн-ордеров".into()
                    } else {
                        format!("{} · {} ордеров · за 1 шт.", method.label(), count)
                    };
                };
                if let Some(old) = &old {
                    apply(&mut quote, old);
                    emit(quote.clone());
                }
                if force || old.as_ref().is_none_or(|s| s.stale(now(), 60)) {
                    let bytes = self
                        .http
                        .get_with_headers(
                            &format!("https://api.warframe.market/v2/orders/item/{}", item.slug),
                            &[
                                ("Platform", platform.as_str()),
                                ("Crossplay", if crossplay { "true" } else { "false" }),
                            ],
                        )
                        .await?;
                    let snapshot = Snapshot {
                        fetched_at: now(),
                        data: parse_orders(&bytes)?,
                    };
                    self.db.cache(&key, &snapshot).await?;
                    apply(&mut quote, &snapshot);
                }
                Ok(())
            }
            .await;
            if let Err(e) = result {
                quote.error = Some(format!("{e:#}"));
            }
            emit(quote);
        }
        let _ = events.send(Event::Live(LiveEvent::RewardPricesDone { generation }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Http, live::LiveCommand};
    use nexus_database::Database;
    #[tokio::test]
    async fn cached_reward_prices_are_deduplicated_and_keep_unknowns() -> anyhow::Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-ev-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&folder)?;
        let db = Database::open(&folder.join("test.sqlite3")).await?;
        let market = serde_json::from_value(
            serde_json::json!({"id":"m1","slug":"test_reward","gameRef":"reward","ducats":45,"i18n":{"en":{"name":"Test"}}}),
        )?;
        db.replace_market(&[market], now()).await?;
        let order: Order = serde_json::from_value(
            serde_json::json!({"id":"o1","type":"sell","platinum":24,"quantity":1,"visible":true,"user":{"ingameName":"Test","status":"ingame","platform":"pc"}}),
        )?;
        db.cache(
            "orders:m1:pc:false",
            &Snapshot {
                fetched_at: now(),
                data: vec![order],
            },
        )
        .await?;
        let reward = Reward {
            id: "reward".into(),
            name: "Reward".into(),
            name_ru: None,
            art_id: None,
            chance: 0.5,
            rarity: String::new(),
            market_id: Some("m1".into()),
        };
        let unknown = Reward {
            id: "unknown".into(),
            market_id: None,
            ..reward.clone()
        };
        let service = Service::new(db.clone(), Http::new()?);
        let (sender, receiver) = mpsc::channel();
        service
            .handle(
                LiveCommand::RewardPrices {
                    generation: 1,
                    rewards: vec![reward.clone(), reward, unknown],
                    platform: "pc".into(),
                    crossplay: false,
                    method: PriceMethod::MedianSell,
                    force: false,
                },
                sender,
            )
            .await;
        let mut quotes = std::collections::HashMap::new();
        let mut done = false;
        for event in receiver.try_iter() {
            match event {
                Event::Live(LiveEvent::RewardPrice { quote, .. }) => {
                    quotes.insert(quote.id.clone(), quote);
                }
                Event::Live(LiveEvent::RewardPricesDone { .. }) => done = true,
                _ => {}
            }
        }
        assert!(done);
        assert_eq!(quotes.len(), 2);
        assert_eq!(quotes["reward"].platinum, Some(24.));
        assert_eq!(quotes["reward"].ducats, Some(45.));
        assert_eq!(quotes["unknown"].platinum, None);
        assert!(quotes["unknown"].note.contains("Нет точного"));
        assert!(
            db.cached::<Vec<Order>>("orders:m1:switch:false")
                .await?
                .is_none()
        );
        drop(service);
        drop(db);
        // The temporary directory is owned by this test; SQLite may release handles asynchronously.
        let _ = std::fs::remove_dir_all(&folder);
        Ok(())
    }
}
