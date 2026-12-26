use crate::{Refinement, catalog::CatalogItem};

/// Internal command query for an exact reward target, not user-facing text.
pub const EXACT_REWARD_QUERY_PREFIX: &str = "relic-reward-id:";
#[derive(Clone, Debug)]
pub struct Reward {
    pub id: String,
    pub name: String,
    pub name_ru: Option<String>,
    /// Presentation-only catalogue image alias; never use for collection or chance calculations.
    pub art_id: Option<String>,
    pub chance: f64,
    pub rarity: String,
    pub market_id: Option<String>,
}
impl Reward {
    pub fn display_name(&self, english: bool) -> String {
        if english {
            self.name.clone()
        } else {
            self.name_ru
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{} (ориг.)", self.name))
        }
    }
    pub fn image_id(&self) -> &str {
        self.art_id.as_deref().unwrap_or(&self.id)
    }
}
pub fn family_name(name: &str) -> Option<&str> {
    Refinement::ALL
        .iter()
        .find_map(|q| name.strip_suffix(&format!(" {}", q.label())))
}
pub fn rewards(item: &CatalogItem) -> Result<Vec<Reward>, &'static str> {
    let rows = item.data["rewards"]
        .as_array()
        .ok_or("У реликвии нет таблицы наград")?;
    if rows.is_empty() {
        return Err("Пустая таблица наград");
    }
    let mut rewards = Vec::new();
    for r in rows {
        let id = r["item"]["uniqueName"]
            .as_str()
            .ok_or("Нет идентификатора награды")?;
        let chance = r["chance"]
            .as_f64()
            .filter(|p| p.is_finite() && (0.0..=100.0).contains(p))
            .ok_or("Неверная вероятность награды")?
            / 100.;
        rewards.push(Reward {
            id: id.into(),
            market_id: r["item"]["warframeMarket"]["id"]
                .as_str()
                .map(str::to_owned),
            name: r["item"]["name"].as_str().unwrap_or(id).into(),
            name_ru: r["item"]["_nameRu"].as_str().map(str::to_owned),
            art_id: r["item"]["_artId"].as_str().map(str::to_owned),
            chance,
            rarity: r["rarity"].as_str().unwrap_or_default().into(),
        });
    }
    if (rewards.iter().map(|r| r.chance).sum::<f64>() - 1.).abs() > 0.002 {
        return Err("Сумма шансов источника не равна 100%");
    }
    Ok(rewards)
}

/// Prices are per unit, from visible online/ingame orders of the unranked reward.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PriceMethod {
    #[default]
    MedianSell,
    BestBuy,
}
impl PriceMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::MedianSell => "Медиана продаж",
            Self::BestBuy => "Лучшая покупка",
        }
    }
}
#[derive(Clone, Debug)]
pub struct RewardQuote {
    pub id: String,
    pub slug: Option<String>,
    pub platinum: Option<f64>,
    pub ducats: Option<f64>,
    pub count: usize,
    pub fetched_at: Option<i64>,
    pub note: String,
    pub error: Option<String>,
}
pub fn reward_price(orders: &[crate::live::Order], method: PriceMethod) -> (Option<f64>, usize) {
    let mut prices: Vec<_> = orders
        .iter()
        .filter(|o| {
            o.visible
                && o.quantity > 0
                && matches!(o.user.status.as_str(), "online" | "ingame")
                && o.side
                    == if method == PriceMethod::MedianSell {
                        "sell"
                    } else {
                        "buy"
                    }
                && o.rank.is_none_or(|r| r == 0)
                && o.charges.is_none()
                && o.subtype.is_none()
                && o.amber_stars.is_none()
                && o.cyan_stars.is_none()
                && o.per_trade.is_none_or(|q| q > 0 && o.quantity >= q)
        })
        .map(|o| o.platinum as f64 / o.per_trade.unwrap_or(1) as f64)
        .collect();
    prices.sort_by(f64::total_cmp);
    let n = prices.len();
    let value = if n == 0 {
        None
    } else if method == PriceMethod::BestBuy {
        prices.last().copied()
    } else {
        Some((prices[(n - 1) / 2] + prices[n / 2]) / 2.)
    };
    (value, n)
}
/// A bound, never a fabricated complete EV, when a reward's price is unknown.
#[derive(Debug, PartialEq)]
pub struct ExpectedValue {
    pub lower_bound: f64,
    pub complete: bool,
    pub unknown_probability: f64,
}
/// E[max(X1,..,Xn)] using independent reward rolls, not the sum of player EVs.
/// Rounded source probabilities are normalized within the accepted 0.2% tolerance.
pub fn best_reward_ev(players: &[Vec<(f64, Option<f64>)>]) -> Result<ExpectedValue, &'static str> {
    if players.is_empty() || players.len() > 4 {
        return Err("Нужны от 1 до 4 игроков");
    }
    let mut distributions = Vec::new();
    let mut known_probability = 1.;
    for player in players {
        let sum: f64 = player.iter().map(|(p, _)| p).sum();
        if player.is_empty()
            || !sum.is_finite()
            || (sum - 1.).abs() > 0.002
            || player.iter().any(|(p, v)| {
                !p.is_finite() || *p < 0. || *p > 1. || v.is_some_and(|v| !v.is_finite() || v < 0.)
            })
        {
            return Err("Некорректная таблица вероятностей или цен");
        }
        known_probability *= player
            .iter()
            .filter(|(_, v)| v.is_some())
            .map(|(p, _)| p / sum)
            .sum::<f64>();
        distributions.push(
            player
                .iter()
                .map(|(p, v)| (p / sum, v.unwrap_or(0.)))
                .collect::<Vec<_>>(),
        );
    }
    fn walk(rows: &[Vec<(f64, f64)>], probability: f64, best: f64) -> f64 {
        match rows.split_first() {
            None => probability * best,
            Some((row, rest)) => row
                .iter()
                .map(|(p, v)| walk(rest, probability * p, best.max(*v)))
                .sum(),
        }
    }
    Ok(ExpectedValue {
        lower_bound: walk(&distributions, 1., 0.),
        complete: players
            .iter()
            .flatten()
            .all(|(p, v)| *p == 0. || v.is_some()),
        unknown_probability: (1. - known_probability).clamp(0., 1.),
    })
}

/// A reward distribution for one opening of a selected relic.
pub type RewardDistribution = Vec<(f64, Option<f64>)>;

/// Expected sum when each chosen relic is opened independently, exactly once.
/// Missing prices yield a lower bound and probability of at least one unpriced reward.
pub fn independent_opening_ev(rows: &[RewardDistribution]) -> Result<ExpectedValue, &'static str> {
    if rows.is_empty() {
        return Err("Select at least one relic");
    }
    let mut lower_bound = 0.;
    let mut complete = true;
    let mut priced_probability = 1.;
    for row in rows {
        let single = best_reward_ev(std::slice::from_ref(row))?;
        lower_bound += single.lower_bound;
        complete &= single.complete;
        priced_probability *= 1. - single.unknown_probability;
    }
    if !lower_bound.is_finite() {
        return Err("Expected value is outside supported range");
    }
    Ok(ExpectedValue {
        lower_bound,
        complete,
        unknown_probability: (1. - priced_probability).clamp(0., 1.),
    })
}

/// Probability of at least one matching item across one opening of each relic.
pub fn independent_target_chance(rows: &[f64]) -> Result<f64, &'static str> {
    if rows.is_empty() {
        return Err("Select at least one relic");
    }
    crate::at_least_one(rows).map_err(|_| "Invalid relic probability")
}

/// Exact catalog identities only. A blueprint never stands in for its crafted item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollectionUse {
    pub owned: u64,
    pub protected: u64,
    pub building: u64,
    pub reserved: u64,
    pub needed: u64,
}
pub fn collection_use(
    profile: &crate::profile::Profile,
    plan: &crate::profile::Plan,
    id: &str,
) -> CollectionUse {
    let mut result = CollectionUse {
        reserved: plan.reserved.get(id).copied().unwrap_or(0),
        ..Default::default()
    };
    for owned in profile.inventory.iter().filter(|o| o.item_id == id) {
        if owned.build_status == "building" {
            result.building = result.building.saturating_add(owned.quantity);
        } else {
            result.owned = result.owned.saturating_add(owned.quantity);
        }
        if owned.locked {
            result.protected = result.protected.saturating_add(owned.quantity);
        }
    }
    let mut reusable = 0;
    for need in plan
        .goals
        .iter()
        .flat_map(|g| &g.needs)
        .filter(|n| n.id == id)
    {
        if need.reused {
            reusable = reusable.max(need.missing);
        } else {
            result.needed = result.needed.saturating_add(need.missing);
        }
    }
    result.needed = result.needed.saturating_add(reusable);
    result
}
/// Compare a newly obtained duplicate, never an instruction to liquidate reserved stock.
pub fn sale_duplicate(
    usefulness: &CollectionUse,
    platinum: Option<f64>,
    plan_complete: bool,
) -> Option<f64> {
    platinum.filter(|p| {
        plan_complete
            && p.is_finite()
            && *p > 0.
            && usefulness.owned > 0
            && usefulness.needed == 0
            && usefulness.protected == 0
            && usefulness.building == 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_chance_wins_over_rarity_label() {
        let item = CatalogItem {
            id: "relic".into(),
            name: "Lith A1 Intact".into(),
            name_ru: String::new(),
            category: "Relics".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"rewards":[{"item":{"uniqueName":"common","name":"Common"},"rarity":"Uncommon","chance":98},{"item":{"uniqueName":"rare","name":"Rare"},"chance":2}]}),
        };
        assert_eq!(family_name(&item.name), Some("Lith A1"));
        let r = rewards(&item).unwrap();
        assert_eq!(r[0].chance, 0.98);
        assert_eq!(r[1].chance, 0.02);
        assert!((crate::at_least_one(&[r[1].chance; 4]).unwrap() - 0.07763184).abs() < 1e-10);
    }
}

#[cfg(test)]
mod ev_tests {
    use super::*;
    #[test]
    fn comparison_totals_each_selected_relic_once_not_a_squad_maximum() {
        let a = vec![(0.5, Some(0.)), (0.5, Some(10.))];
        let b = vec![(0.75, Some(2.)), (0.25, Some(20.))];
        let result = independent_opening_ev(&[a, b]).unwrap();
        assert_eq!(result.lower_bound, 11.5);
        assert!(result.complete);
        let incomplete = independent_opening_ev(&[
            vec![(0.5, Some(10.)), (0.5, None)],
            vec![(0.5, Some(2.)), (0.5, None)],
        ])
        .unwrap();
        assert_eq!(incomplete.lower_bound, 6.);
        assert_eq!(incomplete.unknown_probability, 0.75);
        assert!(!incomplete.complete);
        assert!((independent_target_chance(&[0.1, 0.2]).unwrap() - 0.28).abs() < 1e-12);
        assert!((independent_target_chance(&[0.1]).unwrap() - 0.1).abs() < 1e-12);
        assert!(independent_target_chance(&[]).is_err());
        assert!(independent_target_chance(&[1.2]).is_err());
        assert!(independent_opening_ev(&[]).is_err());
    }
    #[test]
    fn mixed_squad_selects_maximum_and_handles_missing_prices() {
        let a = vec![(0.5, Some(0.)), (0.5, Some(10.))];
        let b = vec![(0.75, Some(2.)), (0.25, Some(20.))];
        assert_eq!(
            best_reward_ev(std::slice::from_ref(&a))
                .unwrap()
                .lower_bound,
            5.
        );
        assert_eq!(
            best_reward_ev(&[a.clone(), a.clone()]).unwrap().lower_bound,
            7.5
        );
        assert_eq!(best_reward_ev(&[a, b]).unwrap().lower_bound, 9.5);
        let incomplete = best_reward_ev(&[vec![(0.5, Some(10.)), (0.5, None)]]).unwrap();
        assert_eq!(incomplete.lower_bound, 5.);
        assert_eq!(incomplete.unknown_probability, 0.5);
        assert!(!incomplete.complete);
        assert!(best_reward_ev(&[vec![(0.3, Some(5.))]]).is_err());
        assert!(best_reward_ev(&[vec![(1., Some(f64::NAN))]]).is_err());
        assert!(
            (best_reward_ev(&[vec![(0.9999, Some(10.))]])
                .unwrap()
                .lower_bound
                - 10.)
                .abs()
                < 1e-10
        );
    }
    #[test]
    fn reward_quotes_filter_variants_and_normalize_bulk() {
        let base = serde_json::json!({"id":"a","type":"sell","platinum":30,"quantity":6,"perTrade":6,"visible":true,"user":{"ingameName":"a","status":"ingame","platform":"pc"}});
        let a: crate::live::Order = serde_json::from_value(base).unwrap();
        let mut b = a.clone();
        b.platinum = 60;
        let mut ranked = a.clone();
        ranked.rank = Some(10);
        ranked.platinum = 999;
        let mut offline = a.clone();
        offline.user.status = "offline".into();
        assert_eq!(
            reward_price(&[a.clone(), b, ranked, offline], PriceMethod::MedianSell),
            (Some(7.5), 2)
        );
        let mut buy = a;
        buy.side = "buy".into();
        assert_eq!(reward_price(&[buy], PriceMethod::BestBuy), (Some(5.), 1));
        assert_eq!(reward_price(&[], PriceMethod::MedianSell), (None, 0));
    }
}

#[cfg(test)]
mod collection_tests {
    use super::*;
    use crate::profile::*;
    #[test]
    fn collection_distinguishes_blueprints_locks_building_and_goal_reservations() {
        let profile = Profile {
            identities: ["frame", "part", "blueprint"]
                .map(|id| Identity {
                    id: id.into(),
                    name: id.into(),
                    category: String::new(),
                })
                .to_vec(),
            inventory: vec![
                Owned {
                    item_id: "part".into(),
                    quantity: 1,
                    build_status: "none".into(),
                    ..Default::default()
                },
                Owned {
                    item_id: "part".into(),
                    rank: 1,
                    quantity: 2,
                    locked: true,
                    build_status: "none".into(),
                    ..Default::default()
                },
                Owned {
                    item_id: "blueprint".into(),
                    quantity: 1,
                    build_status: "building".into(),
                    ..Default::default()
                },
            ],
            goals: [1, 2]
                .map(|id| Goal {
                    id,
                    item_id: "frame".into(),
                    quantity: 1,
                    priority: id,
                    active: true,
                    completed: false,
                })
                .to_vec(),
            ..Default::default()
        };
        let recipes = std::collections::BTreeMap::from([(
            "frame".into(),
            Recipe {
                known: true,
                output: 1,
                ingredients: vec![Ingredient {
                    id: "part".into(),
                    quantity: 1,
                    consumed: true,
                }],
                ..Default::default()
            },
        )]);
        let plan = plan(&profile, &recipes).unwrap();
        let part = collection_use(&profile, &plan, "part");
        assert_eq!(
            (part.owned, part.protected, part.reserved, part.needed),
            (3, 2, 1, 1)
        );
        assert_eq!(sale_duplicate(&part, Some(99.), true), None);
        let blueprint = collection_use(&profile, &plan, "blueprint");
        assert_eq!((blueprint.owned, blueprint.building), (0, 1));
        assert_eq!(collection_use(&profile, &plan, "other").owned, 0);
        assert_eq!(
            sale_duplicate(
                &CollectionUse {
                    owned: 1,
                    ..Default::default()
                },
                Some(12.),
                true
            ),
            Some(12.)
        );
        assert_eq!(
            sale_duplicate(
                &CollectionUse {
                    owned: 1,
                    ..Default::default()
                },
                Some(99.),
                false
            ),
            None
        );
        for price in [None, Some(f64::NAN), Some(-2.), Some(0.)] {
            assert_eq!(
                sale_duplicate(
                    &CollectionUse {
                        owned: 1,
                        ..Default::default()
                    },
                    price,
                    true
                ),
                None
            );
        }
    }
    #[test]
    fn reusable_needs_are_not_counted_twice_and_completed_goals_are_excluded() {
        let profile = Profile {
            identities: ["frame", "blueprint"]
                .map(|id| Identity {
                    id: id.into(),
                    name: id.into(),
                    category: String::new(),
                })
                .to_vec(),
            goals: [1, 2, 3]
                .map(|id| Goal {
                    id,
                    item_id: "frame".into(),
                    quantity: 1,
                    priority: id,
                    active: true,
                    completed: id == 3,
                })
                .to_vec(),
            ..Default::default()
        };
        let recipes = std::collections::BTreeMap::from([(
            "frame".into(),
            Recipe {
                known: true,
                output: 1,
                ingredients: vec![Ingredient {
                    id: "blueprint".into(),
                    quantity: 1,
                    consumed: false,
                }],
                ..Default::default()
            },
        )]);
        let plan = plan(&profile, &recipes).unwrap();
        assert_eq!(collection_use(&profile, &plan, "frame").needed, 2);
        assert_eq!(collection_use(&profile, &plan, "blueprint").needed, 1);
    }
}
