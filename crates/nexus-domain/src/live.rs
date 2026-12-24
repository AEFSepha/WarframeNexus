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
impl MarketItem {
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
