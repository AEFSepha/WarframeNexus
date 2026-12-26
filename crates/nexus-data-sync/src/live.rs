pub mod world_cycles;
mod world_events;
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
    PlannerPrices {
        generation: u64,
        requests: Vec<(String, u64)>,
        platform: String,
        crossplay: bool,
    },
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
        language: &'static str,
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
    PlannerPrice {
        generation: u64,
        quote: nexus_domain::planner_market::PlannerQuote,
    },
    PlannerPricesDone {
        generation: u64,
    },
    RewardPrice {
        generation: u64,
        quote: nexus_domain::relic::RewardQuote,
    },
    RewardPricesDone {
        generation: u64,
    },
    Manifest {
        i64_time: i64,
        cached: bool,
        refreshing: bool,
    },
    MarketResults {
        generation: u64,
        items: Vec<MarketItem>,
    },
    Orders {
        generation: u64,
        snapshot: Snapshot<Vec<Order>>,
        cached: bool,
        refreshing: bool,
    },
    Link {
        generation: u64,
        item: Option<MarketItem>,
    },
    World {
        language: &'static str,
        snapshot: Snapshot<Value>,
        cached: bool,
        refreshing: bool,
    },
    WorldCycles {
        snapshot: Option<Snapshot<world_cycles::CycleSnapshot>>,
        error: Option<String>,
    },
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
        status: Option<u16>,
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
// Worldstate is small and time-sensitive. Do not queue it behind bulk catalog
// downloads or let the generic 60-second retries consume the launch deadline.
const WORLD_ATTEMPT: std::time::Duration = std::time::Duration::from_secs(12);
async fn fetch_world_from(http: &Http, urls: &[&str]) -> Result<Value> {
    let mut last = anyhow::anyhow!("No Worldstate source configured");
    for (attempt, url) in urls.iter().enumerate() {
        let result = tokio::time::timeout(WORLD_ATTEMPT, async {
            let mut response = http
                .client
                .get(*url)
                .header("Accept", "application/json")
                .send()
                .await?
                .error_for_status()?;
            const MAX: usize = 8 * 1024 * 1024;
            ensure!(
                response.content_length().unwrap_or(0) <= MAX as u64,
                "Worldstate response too large"
            );
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                ensure!(
                    bytes.len() + chunk.len() <= MAX,
                    "Worldstate response too large"
                );
                bytes.extend_from_slice(&chunk);
            }
            parse_world(&bytes)
        })
        .await;
        match result {
            Ok(Ok(mut world)) => {
                // The default endpoint may return English; preserve this provenance.
                if attempt > 0 {
                    world["_nexus_default_locale"] = Value::Bool(true);
                }
                return Ok(world);
            }
            Ok(Err(error)) => {
                // Do not retry a rate-limited endpoint using a different query.
                if http_error_status(&error) == Some(429) {
                    return Err(error);
                }
                last = error.context(format!("Worldstate: {url}"));
            }
            Err(error) => {
                last = anyhow::Error::new(error).context(format!("Worldstate deadline: {url}"))
            }
        }
        eprintln!("{last:#}");
    }
    Err(last)
}
// A successful HTTP transfer is not proof that the upstream snapshot is current.
// Keep the event clock separate from both transfer time and cycle recalculation time.
fn world_data_time(data: &Value, fetched_at: i64, current: i64) -> Option<i64> {
    data["timestamp"].as_str().and_then(timestamp).filter(|&t| {
        t <= current.saturating_add(60)
            && t <= fetched_at.saturating_add(60)
            && fetched_at <= current.saturating_add(60)
    })
}
fn world_server_time(snapshot: &Snapshot<Value>, current: i64) -> Option<i64> {
    world_data_time(&snapshot.data, snapshot.fetched_at, current)
}
fn world_data_current(data: &Value, fetched_at: i64, current: i64) -> bool {
    world_data_time(data, fetched_at, current).is_some_and(|t| {
        fetched_at.saturating_sub(t) <= 180
            && current.saturating_sub(t) <= 660
            && current.saturating_sub(fetched_at) <= 660
    })
}
fn world_current(snapshot: &Snapshot<Value>, current: i64) -> bool {
    world_data_current(&snapshot.data, snapshot.fetched_at, current)
}
fn official_events(snapshot: Snapshot<world_cycles::CycleSnapshot>) -> Option<Snapshot<Value>> {
    let mut data = snapshot.data.world_events?;
    if data["_nexus_source"] != "Digital Extremes" {
        return None;
    }
    let fetched_at = data["_nexus_de_fetched_at"]
        .as_i64()
        .unwrap_or(snapshot.fetched_at);
    data["_nexus_de_fetched_at"] = fetched_at.into();
    Some(Snapshot { fetched_at, data })
}
fn fresher_official_events(
    primary: &Snapshot<Value>,
    direct: &Snapshot<Value>,
    current: i64,
) -> bool {
    direct.data["_nexus_source"] == "Digital Extremes"
        && world_current(direct, current)
        && !world_current(primary, current)
        && world_server_time(direct, current) > world_server_time(primary, current)
}
fn localized_market_name(item: &MarketItem) -> Option<String> {
    item.i18n["ru"]["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .filter(|s| s.chars().any(|c| ('\u{0400}'..='\u{04ff}').contains(&c)))
        .map(str::to_owned)
}

fn collect_world_labels(
    value: &Value,
    nodes: &mut std::collections::BTreeSet<String>,
    rewards: &mut std::collections::BTreeMap<String, String>,
    unkeyed: &mut std::collections::BTreeSet<String>,
) {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_world_labels(value, nodes, rewards, unkeyed);
            }
        }
        Value::Object(object) => {
            if let Some(node) = value["node"].as_str().filter(|s| !s.is_empty()) {
                nodes.insert(node.to_owned());
            }
            if let Some(counted) = value["countedItems"].as_array() {
                for item in counted {
                    if let Some(name) = item["type"].as_str().filter(|s| !s.is_empty()) {
                        if let Some(id) = item["uniqueName"].as_str().filter(|s| !s.is_empty()) {
                            rewards.insert(id.to_owned(), name.to_owned());
                        } else {
                            unkeyed.insert(name.to_owned());
                        }
                    }
                }
            }
            // Some reward payloads omit countedItems entirely.
            if object.contains_key("countedItems") || object.contains_key("credits") {
                for name in value["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    unkeyed.insert(name.to_owned());
                }
            }
            for child in object.values() {
                collect_world_labels(child, nodes, rewards, unkeyed);
            }
        }
        _ => {}
    }
}

fn http_error_status(error: &anyhow::Error) -> Option<u16> {
    error.chain().find_map(|cause| {
        cause
            .downcast_ref::<reqwest::Error>()
            .and_then(|e| e.status())
            .map(|s| s.as_u16())
    })
}
#[derive(Clone)]
pub struct Service {
    pub(crate) db: Database,
    pub(crate) http: Http,
    pub(crate) manifest: Arc<Mutex<()>>,
    world: Arc<Mutex<()>>,
    world_en: Arc<Mutex<()>>,
    cycle_attempt: Arc<Mutex<i64>>,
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
            world_en: Arc::default(),
            cycle_attempt: Arc::default(),
            orders: Arc::default(),
            price_generation: Arc::default(),
        }
    }
    async fn refresh_cycle_fallback(
        &self,
        events: &mpsc::Sender<Event>,
        url: &str,
    ) -> Option<Snapshot<world_cycles::CycleSnapshot>> {
        let Ok(mut attempt) = self.cycle_attempt.try_lock() else {
            return None;
        };
        let current = now();
        let cached = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            self.db
                .cached::<world_cycles::CycleSnapshot>(world_cycles::CACHE_KEY),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .flatten();
        let usable = cached.as_ref().is_some_and(|s| {
            !s.stale(current, 600)
                && s.data.fresh(current)
                && s.data.world_events.as_ref().is_some_and(|events| {
                    world_data_current(
                        events,
                        events["_nexus_de_fetched_at"]
                            .as_i64()
                            .unwrap_or(s.fetched_at),
                        current,
                    )
                })
                && s.data.cycles.len() == world_cycles::KEYS.len()
                && s.data.cycles.values().all(|c| c.expires_at > current)
                && s.data
                    .prime_rotation
                    .as_ref()
                    .is_some_and(|r| r.current(current))
        });
        if let Some(snapshot) = &cached {
            let _ = events.send(Event::Live(LiveEvent::WorldCycles {
                snapshot: Some(snapshot.clone()),
                error: None,
            }));
        }
        if usable || current.saturating_sub(*attempt) < 60 {
            return cached;
        }
        *attempt = current;
        match world_cycles::fetch(&self.http, url).await {
            Ok(mut data) => {
                if data.prime_rotation.is_none() {
                    data.prime_rotation =
                        cached.as_ref().and_then(|s| s.data.prime_rotation.clone());
                }
                if data.world_events.is_none() {
                    data.world_events = cached.as_ref().and_then(|s| {
                        s.data.world_events.clone().map(|mut v| {
                            if v["_nexus_de_fetched_at"].as_i64().is_none() {
                                v["_nexus_de_fetched_at"] = s.fetched_at.into();
                            }
                            v
                        })
                    });
                }
                let missing = data.cycles.len() != world_cycles::KEYS.len();
                let fetched_at = now();
                if let Some(world) = &mut data.world_events
                    && world["_nexus_de_fetched_at"].as_i64().is_none()
                {
                    world["_nexus_de_fetched_at"] = fetched_at.into();
                }
                let snapshot = Snapshot { fetched_at, data };
                let _ = events.send(Event::Live(LiveEvent::WorldCycles {
                    snapshot: Some(snapshot.clone()),
                    error: missing.then(|| "DE did not supply all required cycle anchors".into()),
                }));
                let _ = tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    self.db.cache(world_cycles::CACHE_KEY, &snapshot),
                )
                .await;
                Some(snapshot)
            }
            Err(error) => {
                eprintln!("DE cycle fallback failed: {error:#}");
                let _ = events.send(Event::Live(LiveEvent::WorldCycles {
                    snapshot: cached.clone(),
                    error: Some(format!("{error:#}")),
                }));
                cached
            }
        }
    }
    async fn fetch_world_or_cycles(
        &self,
        urls: &[&str],
        cycle_url: &str,
        events: &mpsc::Sender<Event>,
    ) -> Result<Snapshot<Value>> {
        let primary = fetch_world_from(&self.http, urls)
            .await
            .map(|data| Snapshot {
                fetched_at: now(),
                data,
            });
        if primary.as_ref().is_ok_and(|s| world_current(s, now())) {
            return primary;
        }
        let direct = self
            .refresh_cycle_fallback(events, cycle_url)
            .await
            .and_then(official_events);
        match (primary, direct) {
            (Ok(primary), Some(direct)) if fresher_official_events(&primary, &direct, now()) => {
                Ok(direct)
            }
            // No better observation exists. A stale primary stays explicitly stale;
            // the caller retains any newer saved primary observation.
            (Ok(primary), _) => Ok(primary),
            (Err(_), Some(direct)) => Ok(direct),
            (Err(error), None) => Err(error),
        }
    }
    /// Attach local translated names to a presentation-only world snapshot. Raw cached/API
    /// values and stable identifiers remain intact for image lookups and future language changes.
    async fn localized_world(
        &self,
        mut snapshot: Snapshot<Value>,
        language: &str,
    ) -> Snapshot<Value> {
        if snapshot.data["_nexus_source"] == "Digital Extremes" {
            self.hydrate_official_world(&mut snapshot.data).await;
            if language == "ru"
                && let Some(news) = snapshot.data["news"].as_array_mut()
            {
                for row in news {
                    if row["messageRu"].is_string() {
                        row["message"] = row["messageRu"].clone();
                    }
                }
            }
        }
        if language != "ru" {
            return snapshot;
        }
        let mut nodes = std::collections::BTreeSet::new();
        let mut rewards = std::collections::BTreeMap::new();
        let mut unkeyed = std::collections::BTreeSet::new();
        for section in [
            "fissures",
            "invasions",
            "sortie",
            "archonHunt",
            "arbitration",
            "alerts",
        ] {
            collect_world_labels(
                &snapshot.data[section],
                &mut nodes,
                &mut rewards,
                &mut unkeyed,
            );
        }
        let mut localized_nodes = std::collections::BTreeMap::new();
        for node in nodes {
            if let Some(name) = self.world_node_ru(&node).await {
                localized_nodes.insert(node, name);
            }
        }
        let mut localized_rewards = std::collections::BTreeMap::new();
        for (id, name) in rewards {
            if let Some(localized) = self.world_reward_ru(&id, &name).await {
                localized_rewards.insert(id, localized);
            }
        }
        let mut localized_unkeyed = std::collections::BTreeMap::new();
        for name in unkeyed {
            if let Some(localized) = self.world_named_reward_ru(&name).await {
                localized_unkeyed.insert(name, localized);
            }
        }
        snapshot.data["_nexus_ru_nodes"] = serde_json::json!(localized_nodes);
        snapshot.data["_nexus_ru_rewards"] = serde_json::json!(localized_rewards);
        snapshot.data["_nexus_ru_named_rewards"] = serde_json::json!(localized_unkeyed);
        snapshot
    }

    /// Only stable DE game IDs are enriched. Avoid substring matches and keep
    /// unknown source codes visible instead of implying a different item.
    async fn hydrate_official_world(&self, data: &mut Value) {
        use std::collections::{BTreeMap, BTreeSet};
        fn keys(v: &Value, nodes: &mut BTreeSet<String>, items: &mut BTreeSet<String>) {
            match v {
                Value::Array(rows) => {
                    for row in rows {
                        keys(row, nodes, items);
                    }
                }
                Value::Object(o) => {
                    if let Some(id) = v["nodeKey"].as_str() {
                        nodes.insert(id.to_owned());
                    }
                    if let Some(id) = v["uniqueName"].as_str() {
                        items.insert(id.to_owned());
                    }
                    for row in o.values() {
                        keys(row, nodes, items);
                    }
                }
                _ => {}
            }
        }
        fn hydrate(
            v: &mut Value,
            nodes: &BTreeMap<String, String>,
            items: &BTreeMap<String, String>,
        ) {
            if let Some(name) = v["nodeKey"].as_str().and_then(|id| nodes.get(id)) {
                if v.get("node").is_some() {
                    v["node"] = name.clone().into();
                }
                if v.get("location").is_some() {
                    v["location"] = name.clone().into();
                }
            }
            if let Some(name) = v["uniqueName"].as_str().and_then(|id| items.get(id))
                && v.get("type").is_some()
            {
                v["type"] = name.clone().into();
            }
            match v {
                Value::Array(rows) => {
                    for row in rows {
                        hydrate(row, nodes, items);
                    }
                }
                Value::Object(o) => {
                    for row in o.values_mut() {
                        hydrate(row, nodes, items);
                    }
                }
                _ => {}
            }
        }
        let mut node_ids = BTreeSet::new();
        let mut item_ids = BTreeSet::new();
        keys(data, &mut node_ids, &mut item_ids);
        let mut nodes = BTreeMap::new();
        let mut items = BTreeMap::new();
        for id in node_ids.into_iter().take(256) {
            if let Ok(item) = self.db.item(&id).await
                && item.category == "Node"
                && !item.name.trim().is_empty()
            {
                let name = item.data["systemName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map_or(item.name.clone(), |s| format!("{} ({s})", item.name));
                nodes.insert(id, name);
            }
        }
        for id in item_ids.into_iter().take(128) {
            if let Ok(Some(item)) = self.db.market_by_game_ref(&id).await
                && let Some(name) = item.i18n["en"]["name"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
            {
                items.insert(id, name.to_owned());
                continue;
            }
            if let Ok(item) = self.db.item(&id).await
                && !item.name.trim().is_empty()
            {
                let mut name = item.name.clone();
                if item.category == "Components"
                    && let Some(parents) = item.data["parentUniqueNames"].as_array()
                    && parents.len() == 1
                    && let Some(parent) = parents[0].as_str()
                    && let Ok(parent) = self.db.item(parent).await
                    && !parent.name.trim().is_empty()
                {
                    name = format!("{} {}", parent.name, name);
                }
                items.insert(id, name);
            }
        }
        hydrate(data, &nodes, &items);
    }
    async fn world_node_ru(&self, source: &str) -> Option<String> {
        let (name, system) = source
            .strip_suffix(')')
            .and_then(|s| s.rsplit_once(" ("))
            .map_or((source, None), |(name, system)| (name, Some(system)));
        let node = if name.starts_with("SolNode") || name.starts_with("TauNode") {
            self.db
                .item(name)
                .await
                .ok()
                .filter(|item| item.category == "Node")?
        } else {
            let matches: Vec<_> = self
                .db
                .search(name, "Node", 0)
                .await
                .ok()?
                .into_iter()
                .filter(|item| {
                    (item.name.eq_ignore_ascii_case(name)
                        || item.name_ru.eq_ignore_ascii_case(name))
                        && system.is_none_or(|system| {
                            item.data["systemName"]
                                .as_str()
                                .is_some_and(|s| s.eq_ignore_ascii_case(system))
                                || item.data["_ru"]["systemName"]
                                    .as_str()
                                    .is_some_and(|s| s.eq_ignore_ascii_case(system))
                        })
                })
                .collect();
            if matches.len() != 1 {
                return None;
            }
            matches.into_iter().next()?
        };
        let name = (!node.name_ru.trim().is_empty()).then_some(node.name_ru.as_str())?;
        let system_ru = node.data["_ru"]["systemName"]
            .as_str()
            .filter(|s| !s.trim().is_empty());
        match system_ru {
            Some(system) => Some(format!("{name} ({system})")),
            None if system.is_none() => Some(name.to_owned()),
            None => None,
        }
    }

    async fn world_reward_ru(&self, id: &str, source: &str) -> Option<String> {
        // Market's gameRef identifies full component names; a catalog item alone may say
        // only "Stock" or "Blueprint", which would lose the weapon name.
        if let Ok(Some(market)) = self.db.market_by_game_ref(id).await
            && let Some(name) = localized_market_name(&market)
        {
            return Some(name);
        }
        if let Ok(item) = self.db.item(id).await {
            let localized = item.name_ru.trim();
            if !localized.is_empty() {
                // A verified, exact game ID is authoritative even when the API uses an
                // internal alias (e.g. Forma Umbra or Tau Fornax Resource Chips). Only
                // generic component names need the full Market/parent-name safeguard.
                if item.category != "Components" || item.name.eq_ignore_ascii_case(source) {
                    return Some(localized.to_owned());
                }
                // Compose from a verified unique weapon parent only when the source includes
                // that parent's exact English name and the exact localized component name.
                if let Some(parents) = item.data["parentUniqueNames"].as_array() {
                    let mut matches = Vec::new();
                    for parent in parents.iter().filter_map(Value::as_str) {
                        if let Ok(parent) = self.db.item(parent).await {
                            let expected = format!("{} {}", parent.name, item.name);
                            if expected.eq_ignore_ascii_case(source)
                                && !parent.name_ru.trim().is_empty()
                            {
                                matches.push(format!("{}: {}", parent.name_ru, localized));
                            }
                        }
                    }
                    matches.sort();
                    matches.dedup();
                    if matches.len() == 1 {
                        return matches.pop();
                    }
                }
            }
        }
        self.world_named_reward_ru(source).await
    }

    async fn world_named_reward_ru(&self, source: &str) -> Option<String> {
        // For payloads without a gameRef, require a unique exact English-name match.
        let mut names: Vec<_> = self
            .db
            .market_search(source, 0)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|item| {
                item.i18n["en"]["name"]
                    .as_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(source))
            })
            .filter_map(localized_market_name)
            .collect();
        names.sort();
        names.dedup();
        if names.len() == 1 {
            return names.pop();
        }
        let mut names: Vec<_> = self
            .db
            .search(source, "", 0)
            .await
            .ok()?
            .into_iter()
            .filter(|item| {
                item.name.eq_ignore_ascii_case(source) && !item.name_ru.trim().is_empty()
            })
            .map(|item| item.name_ru)
            .collect();
        names.sort();
        names.dedup();
        if names.len() == 1 { names.pop() } else { None }
    }

    pub async fn handle(&self, command: LiveCommand, events: mpsc::Sender<Event>) {
        if let LiveCommand::PlannerPrices {
            generation,
            requests,
            platform,
            crossplay,
        } = command
        {
            self.planner_prices(generation, requests, platform, crossplay, events)
                .await;
            return;
        }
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
            LiveCommand::RewardPrices { .. } | LiveCommand::PlannerPrices { .. } => unreachable!(),
            LiveCommand::Manifest { .. } => ("manifest", None),
            LiveCommand::World { language, .. } => ("world", Some(u64::from(*language == "en"))),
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
                LiveCommand::RewardPrices { .. } | LiveCommand::PlannerPrices { .. } => {
                    unreachable!()
                }
                LiveCommand::Manifest { force } => {
                    let Ok(_guard) = self.manifest.try_lock() else {
                        return Ok(());
                    };
                    let old = self.db.cached::<Value>("market-manifest").await?;
                    let refresh = force || old.as_ref().is_none_or(|s| s.stale(now(), 86400));
                    if let Some(old) = &old {
                        emit(LiveEvent::Manifest {
                            i64_time: old.fetched_at,
                            cached: true,
                            refreshing: refresh,
                        });
                    }
                    if refresh {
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
                        emit(LiveEvent::Manifest {
                            i64_time: time,
                            cached: false,
                            refreshing: false,
                        });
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
                    let refresh = force || old.as_ref().is_none_or(|s| s.stale(now(), 60));
                    if let Some(old) = &old {
                        emit(LiveEvent::Orders {
                            generation,
                            snapshot: old.clone(),
                            cached: true,
                            refreshing: refresh,
                        });
                    }
                    if refresh {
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
                            cached: false,
                            refreshing: false,
                        });
                    }
                }
                LiveCommand::World { force, language } => {
                    let language = if language == "en" { "en" } else { "ru" };
                    let key = world_cache_key(language);
                    let lock = if language == "en" {
                        &self.world_en
                    } else {
                        &self.world
                    };
                    let Ok(_guard) = lock.try_lock() else {
                        return Ok(());
                    };
                    // SQLite may be busy during a first-run catalog import. A cache
                    // read/write or translation failure must not discard live API data.
                    let old = tokio::time::timeout(
                        std::time::Duration::from_secs(2),
                        self.db.cached::<Value>(key),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .filter(|s| {
                        s.data["timestamp"].as_str().and_then(timestamp).is_some()
                            && s.data["fissures"].is_array()
                    });
                    let old = match old {
                        Some(old) => Some(old),
                        None => tokio::time::timeout(
                            std::time::Duration::from_secs(2),
                            self.db.cached::<Value>("world:pc:default"),
                        )
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .flatten()
                        .filter(|s| {
                            s.data["_nexus_default_locale"].as_bool() == Some(true)
                                && s.data["timestamp"].as_str().and_then(timestamp).is_some()
                                && s.data["fissures"].is_array()
                        }),
                    };
                    let refresh = force || old.as_ref().is_none_or(|s| s.stale(now(), 60));
                    if let Some(old) = &old {
                        emit(LiveEvent::World {
                            language,
                            snapshot: old.clone(),
                            cached: true,
                            refreshing: refresh,
                        });
                    }
                    if refresh {
                        let url = format!("https://api.warframestat.us/pc?language={language}");
                        let snapshot = self
                            .fetch_world_or_cycles(
                                &[&url, "https://api.warframestat.us/pc"],
                                world_cycles::URL,
                                &events,
                            )
                            .await?;
                        let is_de = snapshot.data["_nexus_source"] == "Digital Extremes";
                        let current = now();
                        // Never let an older observation or an invalid future server clock replace
                        // a newer saved primary. Transfer time must not conceal source regression.
                        if let Some(old) = old.filter(|old| {
                            world_server_time(old, current) > world_server_time(&snapshot, current)
                        }) {
                            let localized = tokio::time::timeout(
                                std::time::Duration::from_secs(5),
                                self.localized_world(old.clone(), language),
                            )
                            .await
                            .unwrap_or(old);
                            emit(LiveEvent::World {
                                language,
                                snapshot: localized,
                                cached: true,
                                refreshing: false,
                            });
                            return Ok(());
                        }
                        if is_de {
                            // Official partial fallback has its own cache; never overwrite the
                            // primary provider snapshot or pretend it includes all event fields.
                            let localized = tokio::time::timeout(
                                std::time::Duration::from_secs(8),
                                self.localized_world(snapshot.clone(), language),
                            )
                            .await
                            .unwrap_or(snapshot);
                            let cached =
                                localized.stale(now(), 180) || !world_current(&localized, now());
                            emit(LiveEvent::World {
                                language,
                                snapshot: localized,
                                cached,
                                refreshing: false,
                            });
                            return Ok(());
                        }
                        // Render the actual source before optional database work. The snapshot
                        // can be an upstream stale response even when HTTP returned 200.
                        let cached = !world_current(&snapshot, now());
                        emit(LiveEvent::World {
                            language,
                            snapshot: snapshot.clone(),
                            cached,
                            refreshing: true,
                        });
                        let cache_key =
                            if snapshot.data["_nexus_default_locale"].as_bool() == Some(true) {
                                "world:pc:default"
                            } else {
                                key
                            };
                        let needs_cycles = world_cycles::needs_fallback(
                            &snapshot.data,
                            snapshot.fetched_at,
                            now(),
                        );
                        let (cache_result, localized, _) = tokio::join!(
                            tokio::time::timeout(
                                std::time::Duration::from_secs(5),
                                self.db.cache(cache_key, &snapshot)
                            ),
                            tokio::time::timeout(
                                std::time::Duration::from_secs(5),
                                self.localized_world(snapshot.clone(), language)
                            ),
                            async {
                                if needs_cycles {
                                    self.refresh_cycle_fallback(&events, world_cycles::URL)
                                        .await;
                                }
                            },
                        );
                        if !matches!(cache_result, Ok(Ok(()))) {
                            eprintln!("Worldstate cache could not be saved: {cache_result:?}");
                        }
                        emit(LiveEvent::World {
                            language,
                            snapshot: localized.unwrap_or(snapshot),
                            cached,
                            refreshing: false,
                        });
                    } else if let Some(mut old) = old {
                        if (!world_current(&old, now())
                            || world_cycles::needs_fallback(&old.data, old.fetched_at, now()))
                            && let Some(direct) = self
                                .refresh_cycle_fallback(&events, world_cycles::URL)
                                .await
                                .and_then(official_events)
                            && fresher_official_events(&old, &direct, now())
                        {
                            old = direct;
                        }
                        let localized = tokio::time::timeout(
                            std::time::Duration::from_secs(5),
                            self.localized_world(old.clone(), language),
                        )
                        .await
                        .unwrap_or(old);
                        emit(LiveEvent::World {
                            language,
                            snapshot: localized,
                            cached: true,
                            refreshing: false,
                        });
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
            let status = http_error_status(&e);
            emit(LiveEvent::Error {
                operation: op,
                generation,
                message: format!("{e:#}"),
                status,
            });
        }
    }
}
/// Preserve the existing Russian cache while keeping English snapshots separate.
pub(crate) fn world_cache_key(language: &str) -> &'static str {
    if language == "en" {
        "world:pc:en"
    } else {
        "world:pc"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn client_error_keeps_http_status_through_context() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 4096];
            assert!(socket.read(&mut request).unwrap() > 0);
            socket
                .write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        });
        let error = Http::new()
            .unwrap()
            .get(&format!("http://{address}/pc?language=ru"))
            .await
            .unwrap_err()
            .context("Worldstate refresh");
        server.join().unwrap();
        assert_eq!(http_error_status(&error), Some(400));
        assert_eq!(
            http_error_status(&anyhow::anyhow!("invalid world schema")),
            None
        );
    }
    #[test]
    fn direct_event_clock_is_independent_of_cycle_refresh() {
        let current = now();
        let snapshot = Snapshot {
            fetched_at: current,
            data: world_cycles::CycleSnapshot {
                source_at: current,
                cycles: Default::default(),
                prime_rotation: None,
                world_events: Some(serde_json::json!({
                    "timestamp": nexus_domain::live::iso_timestamp(current-900).unwrap(),
                    "_nexus_source": "Digital Extremes",
                    "_nexus_de_fetched_at": current-850,
                    "fissures": []
                })),
            },
        };
        let direct = official_events(snapshot).unwrap();
        assert_eq!(direct.fetched_at, current - 850);
        assert!(!world_current(&direct, current));
        let stale_primary = Snapshot {
            fetched_at: current,
            data: serde_json::json!({
                "timestamp": nexus_domain::live::iso_timestamp(current-1200).unwrap(), "fissures": []
            }),
        };
        assert!(!fresher_official_events(&stale_primary, &direct, current));
        let fresh_primary = Snapshot {
            fetched_at: current,
            data: serde_json::json!({
                "timestamp": nexus_domain::live::iso_timestamp(current-50).unwrap(), "fissures": []
            }),
        };
        assert!(world_current(&fresh_primary, current));
        let future_primary = Snapshot {
            fetched_at: current,
            data: serde_json::json!({
                "timestamp": nexus_domain::live::iso_timestamp(current+300).unwrap(), "fissures": []
            }),
        };
        assert!(world_server_time(&future_primary, current).is_none());
    }

    #[tokio::test]
    async fn stale_http_200_prefers_fresh_direct_events_without_polluting_locale_cache() {
        use std::io::{Read, Write};
        let folder = std::env::temp_dir().join(format!(
            "nexus-world-freshness-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&folder).unwrap();
        let db = Database::open(&folder.join("test.sqlite3")).await.unwrap();
        let service = Service::new(db.clone(), Http::new().unwrap());
        let current = now();
        let original = Snapshot {
            fetched_at: current - 700,
            data: serde_json::json!({
                "timestamp": nexus_domain::live::iso_timestamp(current-700).unwrap(), "fissures": [{"id":"saved-primary"}]
            }),
        };
        db.cache(world_cache_key("ru"), &original).await.unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            // Exactly one valid fresh primary, then a stale HTTP 200 and a fresher official snapshot.
            for body in [
                serde_json::json!({"timestamp":nexus_domain::live::iso_timestamp(current-30).unwrap(),"fissures": [{"id":"healthy"}]}),
                serde_json::json!({"timestamp":nexus_domain::live::iso_timestamp(current-1200).unwrap(),"fissures": [{"id":"stale"}]}),
                serde_json::json!({"Time":current,"BuildLabel":"test","SyndicateMissions":[],"ActiveMissions":[],"VoidStorms":[]}),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                let mut request = [0; 4096];
                assert!(socket.read(&mut request).unwrap() > 0);
                let body = body.to_string();
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let (sender, receiver) = mpsc::channel();
        let healthy = service
            .fetch_world_or_cycles(&[&url], &url, &sender)
            .await
            .unwrap();
        assert_eq!(healthy.data["fissures"][0]["id"], "healthy");
        assert!(receiver.try_recv().is_err());
        let selected = service
            .fetch_world_or_cycles(&[&url], &url, &sender)
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(selected.data["_nexus_source"], "Digital Extremes");
        assert_eq!(
            selected.data["_nexus_de_fetched_at"].as_i64(),
            Some(selected.fetched_at)
        );
        assert!(world_current(&selected, now()));
        assert_eq!(selected.data["fissures"], serde_json::json!([]));
        let retained = db
            .cached::<Value>(world_cache_key("ru"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(retained.fetched_at, original.fetched_at);
        assert_eq!(retained.data, original.data);
        assert!(
            db.cached::<world_cycles::CycleSnapshot>(world_cycles::CACHE_KEY)
                .await
                .unwrap()
                .is_some()
        );
        assert!(matches!(
            receiver.try_recv().unwrap(),
            Event::Live(LiveEvent::WorldCycles {
                snapshot: Some(_),
                ..
            })
        ));
        // If neither new endpoint can respond, the separately cached direct source stays
        // available with its original event-fetch time, rather than a new observation.
        let cached = service
            .fetch_world_or_cycles(&[&url], &url, &sender)
            .await
            .unwrap();
        assert_eq!(cached.fetched_at, selected.fetched_at);
        assert_eq!(cached.data, selected.data);
        drop(service);
        drop(db);
        let _ = std::fs::remove_file(folder.join("test.sqlite3"));
        let _ = std::fs::remove_file(folder.join("test.sqlite3-wal"));
        let _ = std::fs::remove_file(folder.join("test.sqlite3-shm"));
        let _ = std::fs::remove_dir(&folder);
    }

    #[tokio::test]
    async fn malformed_world_falls_back_to_real_valid_response_and_failure_is_not_data() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for body in [
                "<html>bad gateway</html>",
                r#"{"timestamp":"2026-12-23T06:00:00Z","fissures":[{"id":"provided-by-server"}]}"#,
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                let mut request = [0; 4096];
                assert!(socket.read(&mut request).unwrap() > 0);
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let http = Http::new().unwrap();
        let url = format!("http://{address}/pc");
        let localized = format!("{url}?language=ru");
        let data = fetch_world_from(&http, &[&localized, &url]).await.unwrap();
        server.join().unwrap();
        assert_eq!(data["fissures"][0]["id"], "provided-by-server");
        assert_eq!(data["_nexus_default_locale"], true);
        assert!(fetch_world_from(&http, &[&url]).await.is_err());
    }
    #[tokio::test]
    async fn primary_failure_emits_only_independent_cycles_and_keeps_caches_separate() {
        use std::io::{Read, Write};
        let folder = std::env::temp_dir().join(format!(
            "nexus-cycle-fallback-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&folder).unwrap();
        let db = Database::open(&folder.join("test.sqlite3")).await.unwrap();
        let service = Service::new(db.clone(), Http::new().unwrap());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            // First endpoint is unavailable; second returns actual-shaped cycle-only source.
            for (status, body) in [
                ("503 Unavailable", "{}".into()),
                (
                    "200 OK",
                    serde_json::json!({"Time":now(),"BuildLabel":"test","SyndicateMissions":[]})
                        .to_string(),
                ),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                let mut request = [0; 4096];
                assert!(socket.read(&mut request).unwrap() > 0);
                write!(
                    socket,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let (sender, receiver) = mpsc::channel();
        assert!(
            service
                .fetch_world_or_cycles(&[&url], &url, &sender)
                .await
                .is_err()
        );
        server.join().unwrap();
        let event = receiver.try_recv().unwrap();
        assert!(matches!(
            event,
            Event::Live(LiveEvent::WorldCycles {
                snapshot: Some(_),
                error: Some(_)
            })
        ));
        assert!(receiver.try_recv().is_err());
        assert!(
            db.cached::<Value>(world_cache_key("ru"))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            db.cached::<world_cycles::CycleSnapshot>(world_cycles::CACHE_KEY)
                .await
                .unwrap()
                .is_some()
        );
        // Temporary database is isolated; close pool before removing test files.
        drop(service);
        drop(db);
        let _ = std::fs::remove_file(folder.join("test.sqlite3"));
        let _ = std::fs::remove_file(folder.join("test.sqlite3-wal"));
        let _ = std::fs::remove_file(folder.join("test.sqlite3-shm"));
        let _ = std::fs::remove_dir(&folder);
    }
    #[tokio::test]
    async fn fresh_market_cache_is_not_reported_as_a_network_response() {
        let folder = std::env::temp_dir().join(format!(
            "nexus-market-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&folder).unwrap();
        let db = Database::open(&folder.join("test.sqlite3")).await.unwrap();
        let service = Service::new(db.clone(), Http::new().unwrap());
        let item: MarketItem =
            serde_json::from_value(serde_json::json!({"id":"market-test","slug":"test"})).unwrap();
        let fetched_at = now();
        db.cache(
            "orders:market-test:pc:false",
            &Snapshot {
                fetched_at,
                data: Vec::<Order>::new(),
            },
        )
        .await
        .unwrap();
        let (sender, receiver) = mpsc::channel();
        service
            .handle(
                LiveCommand::Orders {
                    generation: 1,
                    item: Box::new(item),
                    platform: "pc".into(),
                    crossplay: false,
                    force: false,
                },
                sender,
            )
            .await;
        let event = receiver.try_recv().unwrap();
        assert!(
            matches!(event, Event::Live(LiveEvent::Orders { generation: 1, snapshot, cached: true, refreshing: false }) if snapshot.fetched_at == fetched_at && snapshot.data.is_empty())
        );
        assert!(receiver.try_recv().is_err());
        drop(service);
        drop(db);
        let _ = std::fs::remove_file(folder.join("test.sqlite3"));
        let _ = std::fs::remove_file(folder.join("test.sqlite3-wal"));
        let _ = std::fs::remove_file(folder.join("test.sqlite3-shm"));
        let _ = std::fs::remove_dir(&folder);
    }
    #[test]
    fn world_languages_keep_separate_cache_keys() {
        assert_eq!(world_cache_key("ru"), "world:pc");
        assert_eq!(world_cache_key("en"), "world:pc:en");
        assert_ne!(world_cache_key("en"), world_cache_key("ru"));
        assert_eq!(world_cache_key("unknown"), "world:pc");
    }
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
