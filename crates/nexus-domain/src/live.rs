use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot<T> {
    pub fetched_at: i64,
    pub data: T,
}
impl<T> Snapshot<T> {
    pub fn stale(&self, now: i64, ttl: i64) -> bool {
        now.saturating_sub(self.fetched_at) >= ttl || self.fetched_at > now + 60
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MarketItem {
    pub id: String,
    pub slug: String,
    #[serde(rename = "gameRef", default)]
    pub game_ref: String,
    #[serde(default)]
    pub i18n: Value,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}
/// Rank limits come from the item manifest, not from whichever orders
/// happen to be visible in the selected snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RankFilterError {
    InvalidNumber,
    NotRanked,
    AboveMaximum(u64),
}
/// A listing is external evidence of a listing, not a game trade permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListingScope {
    Set,
    Exact,
    Linked,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficialTradeRule {
    RefinedPlainsGem,
    ArchwingWeaponPart,
    LandingCraftBlueprint,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeEvidence {
    Official(OfficialTradeRule),
    SetListing,
    CatalogAllows,
    CatalogDisallows,
    Conflict,
    ListingOnly,
    Unknown,
}

/// DE Trading FAQ: https://support.warframe.com/hc/en-us/articles/37999066923533
/// Refined Plains gems: DE Hotfix 24.3.2 mentions their trading tax, and
/// Update 30.9.0 explicitly identifies these six refined gems. Do not extend
/// this to uncut gemstones or ores.
fn official_trade_rule(item: &crate::catalog::CatalogItem) -> Option<OfficialTradeRule> {
    let refined_plains_gem = item.category == "Resources"
        && item.data["type"] == "Gem"
        && item
            .id
            .strip_prefix("/Lotus/Types/Items/Gems/Eidolon/")
            .is_some_and(|id| {
                matches!(
                    id,
                    "CommonGemACutAItem"
                        | "CommonGemBCutAItem"
                        | "UncommonGemACutAItem"
                        | "RareGemACutAItem"
                        | "EidolonGemACutAItem"
                        | "EidolonGemBCutAItem"
                )
            });
    if refined_plains_gem {
        return Some(OfficialTradeRule::RefinedPlainsGem);
    }
    // DE confirms Archwing weapon *parts*, not assembled weapons. Require
    // both the part's own identity and a verified weapon parent from the catalogue.
    if item.category == "Components"
        && item
            .id
            .starts_with("/Lotus/Types/Recipes/Weapons/WeaponParts/")
        && item.data["parentUniqueNames"]
            .as_array()
            .is_some_and(|parents| {
                parents.iter().any(|parent| {
                    parent.as_str().is_some_and(|id| {
                        id.starts_with("/Lotus/Weapons/") && id.contains("/Archwing/")
                    })
                })
            })
    {
        return Some(OfficialTradeRule::ArchwingWeaponPart);
    }
    if item.category == "Components"
        && item
            .id
            .starts_with("/Lotus/Types/Recipes/LandingCraftRecipes/")
        && item.id.ends_with("Blueprint")
    {
        return Some(OfficialTradeRule::LandingCraftBlueprint);
    }
    None
}

pub fn trade_evidence(
    item: &crate::catalog::CatalogItem,
    market: Option<&MarketItem>,
) -> TradeEvidence {
    if market.is_some_and(MarketItem::is_set_listing) {
        return TradeEvidence::SetListing;
    }
    if let Some(rule) = official_trade_rule(item) {
        return TradeEvidence::Official(rule);
    }
    match (item.data["tradable"].as_bool(), market.is_some()) {
        (Some(true), _) => TradeEvidence::CatalogAllows,
        (Some(false), true) => TradeEvidence::Conflict,
        (Some(false), false) => TradeEvidence::CatalogDisallows,
        (None, true) => TradeEvidence::ListingOnly,
        (None, false) => TradeEvidence::Unknown,
    }
}
impl MarketItem {
    pub fn is_set_listing(&self) -> bool {
        self.extra
            .get("tags")
            .and_then(Value::as_array)
            .is_some_and(|tags| tags.iter().any(|tag| tag.as_str() == Some("set")))
            || (self.slug.ends_with("_set") && self.english().ends_with(" Set"))
    }

    pub fn listing_scope(&self, item_id: &str) -> ListingScope {
        if self.is_set_listing() {
            ListingScope::Set
        } else if !self.game_ref.is_empty() && self.game_ref == item_id {
            ListingScope::Exact
        } else {
            ListingScope::Linked
        }
    }

    pub fn max_rank(&self) -> Option<u64> {
        self.extra
            .get("maxRank")
            .and_then(Value::as_u64)
            .filter(|&rank| rank > 0)
    }
    pub fn rank_filter(&self, text: &str) -> Result<Option<u64>, RankFilterError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let max = self.max_rank().ok_or(RankFilterError::NotRanked)?;
        let rank: u64 = text.parse().map_err(|_| RankFilterError::InvalidNumber)?;
        if rank > max {
            return Err(RankFilterError::AboveMaximum(max));
        }
        Ok(Some(rank))
    }

    pub fn image_url(&self) -> Option<String> {
        let path = ["ru", "en"].iter().find_map(|lang| {
            self.i18n[*lang]["thumb"]
                .as_str()
                .or_else(|| self.i18n[*lang]["icon"].as_str())
        })?;
        if path.starts_with("https://") {
            Some(path.into())
        } else if path.starts_with("items/") && !path.contains("..") {
            Some(format!("https://warframe.market/static/assets/{path}"))
        } else {
            None
        }
    }

    pub fn name(&self) -> &str {
        self.i18n["ru"]["name"]
            .as_str()
            .or_else(|| self.i18n["en"]["name"].as_str())
            .unwrap_or(&self.slug)
    }
    pub fn english(&self) -> &str {
        self.i18n["en"]["name"].as_str().unwrap_or(&self.slug)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trader {
    pub ingame_name: String,
    pub status: String,
    pub platform: String,
    #[serde(default)]
    pub crossplay: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub id: String,
    #[serde(rename = "type")]
    pub side: String,
    pub platinum: u64,
    pub quantity: u64,
    #[serde(default)]
    pub per_trade: Option<u64>,
    #[serde(default)]
    pub rank: Option<u64>,
    #[serde(default)]
    pub subtype: Option<String>,
    #[serde(default)]
    pub charges: Option<u64>,
    #[serde(default)]
    pub amber_stars: Option<u64>,
    #[serde(default)]
    pub cyan_stars: Option<u64>,
    pub visible: bool,
    pub user: Trader,
}
#[derive(Clone, Debug, Default)]
pub struct OrderFilter {
    pub status: String,
    pub side: String,
    pub min_price: Option<u64>,
    pub max_price: Option<u64>,
    pub min_quantity: u64,
    pub rank: Option<u64>,
}
impl OrderFilter {
    pub fn matches(&self, o: &Order) -> bool {
        o.visible
            && matches!(o.side.as_str(), "sell" | "buy")
            && o.quantity >= self.min_quantity
            && (self.side.is_empty() || self.side == o.side)
            && match self.status.as_str() {
                "online" => matches!(o.user.status.as_str(), "online" | "ingame"),
                "ingame" => o.user.status == "ingame",
                _ => true,
            }
            && self.min_price.is_none_or(|p| o.platinum >= p)
            && self.max_price.is_none_or(|p| o.platinum <= p)
            && self.rank.is_none_or(|r| o.rank == Some(r))
    }
}
#[derive(Debug, Default, PartialEq)]
pub struct PriceSummary {
    pub count: usize,
    pub min_sell: Option<u64>,
    pub max_sell: Option<u64>,
    pub min_buy: Option<u64>,
    pub max_buy: Option<u64>,
    pub sell_count: usize,
    pub buy_count: usize,
    /// Distinct seller accounts reported online or in game in this snapshot.
    pub online_seller_count: usize,
    pub sell_buckets: Vec<PriceBucket>,
    pub median_sell: Option<f64>,
    pub mean_sell: Option<f64>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct PriceBucket {
    pub from: u64,
    pub to: u64,
    pub count: usize,
}

/// Up to five inclusive price ranges. u128 prevents overflow at extreme prices;
/// there are no synthetic counts or smoothed values. Input prices are sorted.
fn sell_buckets(sorted: &[u64]) -> Vec<PriceBucket> {
    let (Some(&min), Some(&max)) = (sorted.first(), sorted.last()) else {
        return Vec::new();
    };
    let span = u128::from(max) - u128::from(min) + 1;
    let width = span.div_ceil(5);
    let bins = span.div_ceil(width) as usize;
    let mut result: Vec<_> = (0..bins)
        .map(|i| {
            let start = u128::from(min) + i as u128 * width;
            PriceBucket {
                from: start as u64,
                to: (start + width - 1).min(u128::from(max)) as u64,
                count: 0,
            }
        })
        .collect();
    for &price in sorted {
        result[((u128::from(price) - u128::from(min)) / width) as usize].count += 1;
    }
    result
}

pub fn summarize(orders: &[&Order]) -> PriceSummary {
    let mut sells: Vec<_> = orders
        .iter()
        .filter(|o| o.side == "sell")
        .map(|o| o.platinum)
        .collect();
    sells.sort_unstable();
    let n = sells.len();
    let buyers: Vec<_> = orders.iter().filter(|o| o.side == "buy").collect();
    let online_sellers: std::collections::HashSet<_> = orders
        .iter()
        .filter(|o| o.side == "sell" && matches!(o.user.status.as_str(), "online" | "ingame"))
        .map(|o| {
            (
                o.user.ingame_name.to_lowercase(),
                o.user.platform.to_lowercase(),
            )
        })
        .collect();
    PriceSummary {
        count: orders.len(),
        min_sell: sells.first().copied(),
        max_sell: sells.last().copied(),
        min_buy: buyers.iter().map(|o| o.platinum).min(),
        max_buy: buyers.iter().map(|o| o.platinum).max(),
        sell_count: n,
        buy_count: buyers.len(),
        online_seller_count: online_sellers.len(),
        sell_buckets: sell_buckets(&sells),
        median_sell: if n == 0 {
            None
        } else {
            Some((sells[(n - 1) / 2] as f64 + sells[n / 2] as f64) / 2.)
        },
        mean_sell: if n == 0 {
            None
        } else {
            Some(sells.iter().map(|p| *p as f64).sum::<f64>() / n as f64)
        },
    }
}
/// Copy only: caller decides whether to paste/send. Variant attributes remain explicit.
pub fn whisper(item: &MarketItem, order: &Order) -> String {
    let action = if order.side == "sell" { "buy" } else { "sell" };
    let mut attributes = Vec::new();
    if let Some(rank) = order.rank {
        attributes.push(format!("rank {rank}"));
    }
    if let Some(subtype) = &order.subtype {
        attributes.push(subtype.clone());
    }
    if let Some(charges) = order.charges {
        attributes.push(format!("charges {charges}"));
    }
    if let Some(stars) = order.amber_stars {
        attributes.push(format!("amber stars {stars}"));
    }
    if let Some(stars) = order.cyan_stars {
        attributes.push(format!("cyan stars {stars}"));
    }
    let variant = if attributes.is_empty() {
        String::new()
    } else {
        format!(" ({})", attributes.join(", "))
    };
    format!(
        "/w {} Hi! I want to {action}: {}{variant} for {} platinum (warframe.market); quantity {}.",
        order.user.ingame_name,
        item.english(),
        order.platinum,
        order.per_trade.unwrap_or(1)
    )
}

pub fn iso_timestamp(seconds: i64) -> Option<String> {
    time::OffsetDateTime::from_unix_timestamp(seconds)
        .ok()?
        .format(&time::format_description::well_known::Rfc3339)
        .ok()
}
pub fn timestamp(s: &str) -> Option<i64> {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(|t| t.unix_timestamp())
}
pub fn is_active(entry: &Value, now: i64) -> bool {
    entry["expiry"]
        .as_str()
        .and_then(timestamp)
        .is_some_and(|t| t > now)
        && entry["activation"]
            .as_str()
            .and_then(timestamp)
            .is_none_or(|t| t <= now)
        && !entry["expired"].as_bool().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn market_listings_never_override_tradeability_without_independent_rule() {
        use super::{ListingScope, MarketItem, OfficialTradeRule, TradeEvidence, trade_evidence};
        use crate::catalog::CatalogItem;
        use serde_json::json;
        let item = |id: &str, category: &str, data: serde_json::Value| CatalogItem {
            id: id.into(),
            name: id.into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        };
        let listing = |id: &str, slug: &str, tags: &[&str]| {
            serde_json::from_value::<MarketItem>(
            json!({"id":"market","slug":slug,"gameRef":id,"i18n":{"en":{"name":slug}},"tags":tags})).unwrap()
        };
        let gem = item(
            "/Lotus/Types/Items/Gems/Eidolon/RareGemACutAItem",
            "Resources",
            json!({"type":"Gem","tradable":false}),
        );
        assert_eq!(
            trade_evidence(&gem, None),
            TradeEvidence::Official(OfficialTradeRule::RefinedPlainsGem)
        );
        let raw = item(
            "/Lotus/Types/Items/Gems/Eidolon/RareGemAItem",
            "Resources",
            json!({"type":"Gem","tradable":false}),
        );
        assert_eq!(trade_evidence(&raw, None), TradeEvidence::CatalogDisallows);
        let head = item(
            "/Lotus/Types/Recipes/Weapons/WeaponParts/ThrowingHammerHead",
            "Components",
            json!({"tradable":false}),
        );
        let head_listing = listing(&head.id, "wolf_sledge_head", &["component", "weapon"]);
        assert_eq!(head_listing.listing_scope(&head.id), ListingScope::Exact);
        assert_eq!(
            trade_evidence(&head, Some(&head_listing)),
            TradeEvidence::Conflict
        );
        let kaszas = item(
            "/Lotus/Weapons/Tenno/Archwing/Melee/ArchScythe/ArchScythe",
            "Arch-Melee",
            json!({"tradable":false}),
        );
        let set = listing(&kaszas.id, "kaszas_set", &["set", "weapon"]);
        assert_eq!(set.listing_scope(&kaszas.id), ListingScope::Set);
        assert_eq!(
            trade_evidence(&kaszas, Some(&set)),
            TradeEvidence::SetListing
        );
        let blade = item(
            "/Lotus/Types/Recipes/Weapons/WeaponParts/ArchScytheBlade",
            "Components",
            json!({"tradable":false,"parentUniqueNames":[kaszas.id]}),
        );
        assert_eq!(
            trade_evidence(&blade, None),
            TradeEvidence::Official(OfficialTradeRule::ArchwingWeaponPart)
        );
        let nightwave = item(
            "/Lotus/Types/Recipes/LandingCraftRecipes/NightwaveShip/NoraShipEnginesBlueprint",
            "Components",
            json!({}),
        );
        assert_eq!(
            trade_evidence(&nightwave, None),
            TradeEvidence::Official(OfficialTradeRule::LandingCraftBlueprint)
        );
        let ship = item(
            "/Lotus/Types/Items/Ships/NoraShip",
            "Misc",
            json!({"tradable":false}),
        );
        assert_eq!(
            trade_evidence(&ship, Some(&listing(&ship.id, "nightwave_set", &["set"]))),
            TradeEvidence::SetListing
        );
        let unknown = item("/Unknown", "Components", json!({}));
        assert_eq!(
            trade_evidence(&unknown, Some(&head_listing)),
            TradeEvidence::ListingOnly
        );
        assert_eq!(
            head_listing.listing_scope(&unknown.id),
            ListingScope::Linked
        );
    }

    use super::*;
    #[test]
    fn market_filters_and_summary_are_variant_aware() {
        let mut order:Order=serde_json::from_value(serde_json::json!({"id":"a","type":"sell","platinum":10,"quantity":3,"rank":0,"visible":true,"user":{"ingameName":"Trader","status":"ingame","platform":"pc"}})).unwrap();
        let f = OrderFilter {
            status: "online".into(),
            rank: Some(0),
            ..Default::default()
        };
        assert!(f.matches(&order));
        order.rank = Some(10);
        assert!(!f.matches(&order));
        let mut other = order.clone();
        other.platinum = 20;
        assert_eq!(summarize(&[&order, &other]).median_sell, Some(15.));
        assert_eq!(summarize(&[]).min_sell, None);
    }
    #[test]
    fn market_rank_filter_uses_manifest_limit_not_observed_maximum() {
        let item: MarketItem = serde_json::from_value(serde_json::json!({
            "id": "test", "slug": "test_mod", "maxRank": 10
        }))
        .unwrap();
        assert_eq!(item.max_rank(), Some(10));
        assert_eq!(item.rank_filter(" "), Ok(None));
        assert_eq!(item.rank_filter("0"), Ok(Some(0)));
        assert_eq!(item.rank_filter("10"), Ok(Some(10)));
        assert_eq!(item.rank_filter("-1"), Err(RankFilterError::InvalidNumber));
        assert_eq!(
            item.rank_filter("11"),
            Err(RankFilterError::AboveMaximum(10))
        );
        let mut order: Order = serde_json::from_value(serde_json::json!({
            "id": "a", "type": "sell", "platinum": 10, "quantity": 3,
            "rank": 5, "visible": true,
            "user": {"ingameName": "Trader", "status": "online", "platform": "pc"}
        }))
        .unwrap();
        let maximum = OrderFilter {
            rank: item.max_rank(),
            ..Default::default()
        };
        // Rank 5 is not "max rank", even when it is the highest rank in the order list.
        assert!(!maximum.matches(&order));
        order.rank = Some(10);
        assert!(maximum.matches(&order));
        // A non-ranked order must not silently match rank zero.
        order.rank = None;
        assert!(
            !OrderFilter {
                rank: item.rank_filter("0").unwrap(),
                ..Default::default()
            }
            .matches(&order)
        );

        for value in [serde_json::Value::Null, 0.into(), (-1).into(), "10".into()] {
            let mut item = item.clone();
            item.extra.insert("maxRank".into(), value);
            assert_eq!(item.max_rank(), None);
            assert_eq!(item.rank_filter(""), Ok(None));
            assert_eq!(item.rank_filter("0"), Err(RankFilterError::NotRanked));
        }
    }

    #[test]
    fn market_distribution_accounts_and_ranges_are_exact() {
        let base: Order = serde_json::from_value(serde_json::json!({"id":"a","type":"sell","platinum":10,"quantity":3,"rank":0,"visible":true,"user":{"ingameName":"Trader","status":"ingame","platform":"pc"}})).unwrap();
        let mut duplicate_seller = base.clone();
        duplicate_seller.platinum = 20;
        let mut offline_seller = base.clone();
        offline_seller.platinum = 30;
        offline_seller.user.status = "offline".into();
        offline_seller.user.ingame_name = "AnotherTrader".into();
        let mut buyer = base.clone();
        buyer.side = "buy".into();
        buyer.platinum = 8;
        let summary = summarize(&[&base, &duplicate_seller, &offline_seller, &buyer]);
        assert_eq!(
            (
                summary.sell_count,
                summary.buy_count,
                summary.online_seller_count
            ),
            (3, 1, 1)
        );
        assert_eq!(
            (
                summary.min_sell,
                summary.max_sell,
                summary.min_buy,
                summary.max_buy
            ),
            (Some(10), Some(30), Some(8), Some(8))
        );
        assert_eq!(
            summary.sell_buckets.iter().map(|b| b.count).sum::<usize>(),
            3
        );
        assert_eq!(summary.sell_buckets.first().unwrap().from, 10);
        assert_eq!(summary.sell_buckets.last().unwrap().to, 30);
        assert!(summarize(&[&buyer]).sell_buckets.is_empty());
        assert_eq!(
            sell_buckets(&[42, 42]),
            vec![PriceBucket {
                from: 42,
                to: 42,
                count: 2
            }]
        );
        assert_eq!(
            sell_buckets(&[0, u64::MAX])
                .iter()
                .map(|b| b.count)
                .sum::<usize>(),
            2
        );
    }
    #[test]
    fn expired_and_future_events_are_not_active() {
        let e = serde_json::json!({"activation":"2026-01-01T10:00:00Z","expiry":"2026-01-01T11:00:00Z"});
        let now = timestamp("2026-01-01T10:30:00Z").unwrap();
        assert!(is_active(&e, now));
        assert!(!is_active(&e, now + 3600));
        assert!(!is_active(&e, now - 3600));
        let s = Snapshot {
            fetched_at: now,
            data: (),
        };
        assert!(!s.stale(now + 59, 60));
        assert!(s.stale(now + 60, 60));
    }
}
