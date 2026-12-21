use super::{Database, Event, Http};
use anyhow::{Context, Result, ensure};
use nexus_domain::{
    catalog::CatalogItem,
    live::{MarketItem, Order, Snapshot, timestamp},
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    sync::{Arc, atomic::AtomicU64, mpsc},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::Mutex;

pub enum LiveCommand {
    RewardPrices {
        generation: u64,
        rewards: Vec<nexus_domain::relic::Reward>,
        platform: String,
        crossplay: bool,
        method: nexus_domain::relic::PriceMethod,
        force: bool,
    },
    Manifest {
        force: bool,
    },
    MarketSearch {
        generation: u64,
        query: String,
        offset: usize,
    },
    Orders {
        generation: u64,
        item: Box<MarketItem>,
        platform: String,
        crossplay: bool,
        force: bool,
    },
    Link {
        generation: u64,
        id: String,
    },
    World {
        force: bool,
    },
    RelicSearch {
        generation: u64,
        query: String,
        offset: usize,
    },
    RelicFamily {
        generation: u64,
        id: String,
    },
}
pub enum LiveEvent {
    RewardPrice {
        generation: u64,
        quote: nexus_domain::relic::RewardQuote,
    },
    RewardPricesDone {
        generation: u64,
    },
    Manifest {
        i64_time: i64,
    },
    MarketResults {
        generation: u64,
        items: Vec<MarketItem>,
    },
    Orders {
        generation: u64,
        snapshot: Snapshot<Vec<Order>>,
    },
    Link {
        generation: u64,
        item: Option<MarketItem>,
    },
    World(Snapshot<Value>),
    RelicResults {
        generation: u64,
        items: Vec<CatalogItem>,
    },
    RelicFamily {
        generation: u64,
        items: Vec<CatalogItem>,
    },
    Error {
        operation: &'static str,
        generation: Option<u64>,
        message: String,
    },
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn envelope<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let v: Value = serde_json::from_slice(bytes)?;
    ensure!(v["error"].is_null(), "Market API: {}", v["error"]);
    Ok(serde_json::from_value(
        v.get("data").context("Нет data в ответе Market")?.clone(),
    )?)
}
pub fn parse_manifest(bytes: &[u8]) -> Result<Vec<MarketItem>> {
    let items: Vec<MarketItem> = envelope(bytes)?;
    ensure!(
        !items.is_empty()
            && items
                .iter()
                .all(|i| !i.id.is_empty() && valid_slug(&i.slug)),
        "Неверный каталог Market"
    );
    Ok(items)
}
pub fn parse_orders(bytes: &[u8]) -> Result<Vec<Order>> {
    envelope(bytes)
}
pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
pub fn parse_world(bytes: &[u8]) -> Result<Value> {
    let v: Value = serde_json::from_slice(bytes)?;
    ensure!(
        v["timestamp"].as_str().and_then(timestamp).is_some() && v["fissures"].is_array(),
        "Неверная схема Worldstate"
    );
    Ok(v)
}
#[derive(Clone)]
pub struct Service {
    pub(crate) db: Database,
    pub(crate) http: Http,
    manifest: Arc<Mutex<()>>,
    world: Arc<Mutex<()>>,
    pub(crate) orders: Arc<Mutex<()>>,
    pub(crate) price_generation: Arc<AtomicU64>,
}
impl Service {
    pub fn new(db: Database, http: Http) -> Self {
        Self {
            db,
            http,
            manifest: Arc::default(),
            world: Arc::default(),
            orders: Arc::default(),
            price_generation: Arc::default(),
        }
    }
    pub async fn handle(&self, command: LiveCommand, events: mpsc::Sender<Event>) {
        if let LiveCommand::RewardPrices {
            generation,
            rewards,
            platform,
            crossplay,
            method,
            force,
        } = command
        {
            self.reward_prices(
                generation, rewards, platform, crossplay, method, force, events,
            )
            .await;
            return;
        }
        let (op, generation) = match &command {
            LiveCommand::RewardPrices { .. } => unreachable!(),
            LiveCommand::Manifest { .. } => ("manifest", None),
            LiveCommand::World { .. } => ("world", None),
            LiveCommand::MarketSearch { generation, .. } => ("market-search", Some(*generation)),
            LiveCommand::Orders { generation, .. } => ("orders", Some(*generation)),
            LiveCommand::Link { generation, .. } => ("link", Some(*generation)),
            LiveCommand::RelicSearch { generation, .. } => ("relic-search", Some(*generation)),
            LiveCommand::RelicFamily { generation, .. } => ("relic-family", Some(*generation)),
        };
        let emit = |e| {
            let _ = events.send(Event::Live(e));
        };
        let result = async {
            match command {
                LiveCommand::RewardPrices { .. } => unreachable!(),
                LiveCommand::Manifest { force } => {
                    let Ok(_guard) = self.manifest.try_lock() else {
                        return Ok(());
                    };
                    let old = self.db.cached::<Value>("market-manifest").await?;
                    if let Some(old) = &old {
                        emit(LiveEvent::Manifest {
                            i64_time: old.fetched_at,
                        });
                    }
                    if force || old.as_ref().is_none_or(|s| s.stale(now(), 86400)) {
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
                        emit(LiveEvent::Manifest { i64_time: time });
                    }
                }
                LiveCommand::MarketSearch {
                    generation,
                    query,
                    offset,
                } => emit(LiveEvent::MarketResults {
                    generation,
                    items: self.db.market_search(&query, offset).await?,
                }),
                LiveCommand::Link { generation, id } => emit(LiveEvent::Link {
                    generation,
                    item: self.db.market_for_item(&id).await?,
                }),
                LiveCommand::Orders {
                    generation,
                    item,
                    platform,
                    crossplay,
                    force,
                } => {
                    ensure!(valid_slug(&item.slug), "Неверный slug Market");
                    ensure!(
                        ["pc", "ps4", "xbox", "switch", "mobile"].contains(&platform.as_str()),
                        "Неизвестная платформа"
                    );
                    let _guard = self.orders.lock().await;
                    let key = format!("orders:{}:{}:{}", item.id, platform, crossplay);
                    let old = self.db.cached::<Vec<Order>>(&key).await?;
                    if let Some(old) = &old {
                        emit(LiveEvent::Orders {
                            generation,
                            snapshot: old.clone(),
                        });
                    }
                    if force || old.as_ref().is_none_or(|s| s.stale(now(), 60)) {
                        let bytes = self
                            .http
                            .get_with_headers(
                                &format!(
                                    "https://api.warframe.market/v2/orders/item/{}",
                                    item.slug
                                ),
                                &[
                                    ("Platform", &platform),
                                    ("Crossplay", if crossplay { "true" } else { "false" }),
                                ],
                            )
                            .await?;
                        let snapshot = Snapshot {
                            fetched_at: now(),
                            data: parse_orders(&bytes)?,
                        };
                        self.db.cache(&key, &snapshot).await?;
                        emit(LiveEvent::Orders {
                            generation,
                            snapshot,
                        });
                    }
                }
                LiveCommand::World { force } => {
                    let Ok(_guard) = self.world.try_lock() else {
                        return Ok(());
                    };
                    let old = self.db.cached::<Value>("world:pc").await?;
                    if let Some(old) = &old {
                        emit(LiveEvent::World(old.clone()));
                    }
                    if force || old.as_ref().is_none_or(|s| s.stale(now(), 60)) {
                        let data = parse_world(
                            &self
                                .http
                                .get("https://api.warframestat.us/pc?language=ru")
                                .await?,
                        )?;
                        let snapshot = Snapshot {
                            fetched_at: now(),
                            data,
                        };
                        self.db.cache("world:pc", &snapshot).await?;
                        emit(LiveEvent::World(snapshot));
                    }
                }
                LiveCommand::RelicSearch {
                    generation,
                    query,
                    offset,
                } => emit(LiveEvent::RelicResults {
                    generation,
                    items: self.db.search(&query, "Relics", offset).await?,
                }),
                LiveCommand::RelicFamily { generation, id } => emit(LiveEvent::RelicFamily {
                    generation,
                    items: self.db.relic_family(&id).await?,
                }),
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        if let Err(e) = result {
            emit(LiveEvent::Error {
                operation: op,
                generation,
                message: format!("{e:#}"),
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_envelopes_and_preserves_empty_orders() {
        assert!(parse_manifest(br#"{"data":[],"error":null}"#).is_err());
        assert!(parse_orders(br#"{"data":null,"error":{"request":["error"]}}"#).is_err());
        assert!(
            parse_orders(br#"{"data":[],"error":null}"#)
                .unwrap()
                .is_empty()
        );
        assert!(!valid_slug("../../token"));
        assert!(parse_world(br#"{"timestamp":"bad","fissures":[]}"#).is_err());
    }
}
