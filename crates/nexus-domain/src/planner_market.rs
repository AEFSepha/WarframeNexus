//! Purchase estimates from actual public, online, unranked, single-unit sell orders.
//! No order is placed and an incomplete estimate must never be shown as a total.
use crate::live::{MarketItem, Order};
use std::collections::BTreeSet;

pub const PAGE_SIZE: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PurchaseEstimate {
    pub requested: u64,
    pub covered: u64,
    pub platinum: u128,
}

/// Estimates the cost of filling the requested quantity, not merely multiplying the
/// cheapest listed price by demand. Variant/bundle orders are deliberately excluded.
pub fn estimate(orders: &[Order], quantity: u64) -> PurchaseEstimate {
    let mut eligible: Vec<_> = orders
        .iter()
        .filter(|o| {
            o.side == "sell"
                && o.visible
                && o.quantity > 0
                && o.platinum > 0
                && matches!(o.user.status.as_str(), "online" | "ingame")
                && o.per_trade.unwrap_or(1) == 1
                && o.rank.unwrap_or(0) == 0
                && o.subtype.is_none()
                && o.charges.is_none()
                && o.amber_stars.is_none()
                && o.cyan_stars.is_none()
        })
        .collect();
    eligible.sort_by_key(|o| o.platinum);
    let mut taken = BTreeSet::new();
    let mut result = PurchaseEstimate {
        requested: quantity,
        ..Default::default()
    };
    for order in eligible {
        if result.covered == quantity {
            break;
        }
        if !taken.insert(order.id.as_str()) {
            continue;
        }
        let count = order.quantity.min(quantity - result.covered);
        result.covered += count;
        result.platinum += u128::from(count) * u128::from(order.platinum);
    }
    result
}

#[derive(Clone, Debug)]
pub struct PlannerQuote {
    pub id: String,
    pub market: Option<MarketItem>,
    pub estimate: PurchaseEstimate,
    pub fetched_at: Option<i64>,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn order(id: &str, price: u64, quantity: u64, status: &str) -> Order {
        serde_json::from_value(serde_json::json!({"id": id,"type":"sell","platinum":price,"quantity":quantity,"visible":true,"user":{"ingameName":"Test","status":status,"platform":"pc"}})).unwrap()
    }
    #[test]
    fn fills_across_offers_without_multiplying_cheapest_beyond_quantity() {
        let orders = [
            order("a", 3, 2, "online"),
            order("b", 8, 3, "ingame"),
            order("c", 1, 100, "offline"),
            order("a", 3, 2, "online"),
        ];
        assert_eq!(
            estimate(&orders, 3),
            PurchaseEstimate {
                requested: 3,
                covered: 3,
                platinum: 14
            }
        );
        assert_eq!(
            estimate(&orders, 8),
            PurchaseEstimate {
                requested: 8,
                covered: 5,
                platinum: 30
            }
        );
    }
    #[test]
    fn does_not_include_buy_ranked_bundled_or_unknown_variant_orders() {
        let a = order("a", 5, 1, "online");
        let mut b = order("b", 1, 10, "online");
        b.rank = Some(5);
        let mut c = order("c", 1, 10, "online");
        c.side = "buy".into();
        let mut d = order("d", 1, 10, "ingame");
        d.per_trade = Some(3);
        let mut e = order("e", 1, 10, "ingame");
        e.subtype = Some("variant".into());
        let mut f = order("f", 1, 10, "ingame");
        f.visible = false;
        assert_eq!(
            estimate(&[a, b, c, d, e, f], 2),
            PurchaseEstimate {
                requested: 2,
                covered: 1,
                platinum: 5
            }
        );
    }
}
