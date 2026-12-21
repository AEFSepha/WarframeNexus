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
    pub max_buy: Option<u64>,
    pub median_sell: Option<f64>,
    pub mean_sell: Option<f64>,
}
pub fn summarize(orders: &[&Order]) -> PriceSummary {
    let mut sells: Vec<_> = orders
        .iter()
        .filter(|o| o.side == "sell")
        .map(|o| o.platinum)
        .collect();
    sells.sort_unstable();
    let n = sells.len();
    PriceSummary {
        count: orders.len(),
        min_sell: sells.first().copied(),
        max_buy: orders
            .iter()
            .filter(|o| o.side == "buy")
            .map(|o| o.platinum)
            .max(),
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
