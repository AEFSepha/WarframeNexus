//! Local, read-only Cephalon answers. No HTTP, model or profile mutations.
use anyhow::Result;
use nexus_database::Database;
use nexus_domain::{
    catalog::{CatalogItem, normalize},
    live::Order,
    profile::ProfileView,
    relic::{self, PriceMethod},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub enum Query {
    Search(String),
    Target(String),
    Relics,
}

pub struct Target {
    pub item: CatalogItem,
    pub view: ProfileView,
    pub goal: i64,
    pub market: Option<nexus_domain::live::MarketItem>,
    pub price: Option<(f64, i64)>,
}
pub struct Relic {
    pub item: CatalogItem,
    pub owned: u64,
    pub goal_chance: f64,
    pub platinum: Option<f64>,
    pub ducats: Option<f64>,
    pub quote_at: Option<i64>,
}
pub struct SearchChoice {
    pub item: CatalogItem,
    pub parent_names: Vec<(String, String)>,
}
impl SearchChoice {
    pub fn label(&self, english: bool) -> String {
        let item = if english || self.item.name_ru.is_empty() {
            &self.item.name
        } else {
            &self.item.name_ru
        };
        let parents = self
            .parent_names
            .iter()
            .map(|(en, ru)| {
                if english || ru.is_empty() {
                    en.as_str()
                } else {
                    ru.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join(" / ");
        if parents.is_empty() {
            item.clone()
        } else {
            format!("{parents} · {item}")
        }
    }
}

pub enum Answer {
    Choices(Vec<SearchChoice>),
    Target(Box<Target>),
    Relics {
        rows: Vec<Relic>,
        considered: usize,
        total: usize,
        incomplete: usize,
    },
}

async fn price(
    db: &Database,
    market: &nexus_domain::live::MarketItem,
    platform: &str,
    crossplay: bool,
) -> Result<Option<(f64, i64)>> {
    let Some(s) = db
        .cached::<Vec<Order>>(&format!("orders:{}:{platform}:{crossplay}", market.id))
        .await?
    else {
        return Ok(None);
    };
    Ok(relic::reward_price(&s.data, PriceMethod::MedianSell)
        .0
        .map(|p| (p, s.fetched_at)))
}

pub async fn answer(
    db: &Database,
    query: Query,
    platform: usize,
    crossplay: bool,
) -> Result<Answer> {
    let platform = ["pc", "ps4", "xbox", "switch", "mobile"]
        .get(platform)
        .copied()
        .unwrap_or("pc");
    match query {
        Query::Search(text) => {
            let normalized = normalize(&text);
            if normalized.is_empty() {
                return Ok(Answer::Choices(vec![]));
            }
            let mut items = db.search(&text, "", 0).await?;
            let mut alternatives = vec![normalized.clone()];
            // Common accusative ending in questions, e.g. Нову Прайм → Нова Прайм.
            // Alternatives are never selected automatically.
            if let Some((first, rest)) = normalized.split_once(' ')
                && let Some(stem) = first.strip_suffix('у')
            {
                let alternative = format!("{stem}а {rest}");
                alternatives.push(alternative.clone());
                for candidate in db.search(&alternative, "", 0).await? {
                    if !items.iter().any(|i| i.id == candidate.id) {
                        items.push(candidate);
                    }
                }
            }
            items.sort_by_key(|i| {
                (
                    !([&i.name, &i.name_ru]
                        .iter()
                        .any(|n| alternatives.contains(&normalize(n)))),
                    i.name.len(),
                    i.name.clone(),
                )
            });
            items.truncate(8);
            let mut choices = Vec::with_capacity(items.len());
            for item in items {
                let mut parent_names = Vec::new();
                if item.category == "Components" {
                    for id in item.data["parentUniqueNames"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str())
                        .take(3)
                    {
                        if let Ok(parent) = db.item(id).await {
                            parent_names.push((parent.name, parent.name_ru));
                        }
                    }
                }
                choices.push(SearchChoice { item, parent_names });
            }
            Ok(Answer::Choices(choices))
        }
        Query::Target(id) => {
            let item = db.item(&id).await?;
            let (view, goal) = db.target_view(&id).await?;
            let market = db.market_for_item(&id).await?;
            let price = if let Some(market) = &market {
                price(db, market, platform, crossplay).await?
            } else {
                None
            };
            Ok(Answer::Target(Box::new(Target {
                item,
                view,
                goal,
                market,
                price,
            })))
        }
        Query::Relics => {
            let view = db.profile_view().await?;
            let ids: BTreeSet<_> = view
                .profile
                .identities
                .iter()
                .filter(|i| i.category == "Relics")
                .map(|i| i.id.as_str())
                .collect();
            let mut owned = BTreeMap::<String, u64>::new();
            for entry in &view.profile.inventory {
                if ids.contains(entry.item_id.as_str())
                    && !entry.locked
                    && entry.build_status != "building"
                    && entry.quantity > 0
                {
                    let quantity = owned.entry(entry.item_id.clone()).or_default();
                    *quantity = quantity.saturating_add(entry.quantity);
                }
            }
            let total = owned.len();
            let mut rows = vec![];
            let mut incomplete = 0;
            let considered = total.min(64);
            for (id, count) in owned.into_iter().take(64) {
                let Ok(item) = db.item(&id).await else {
                    incomplete += 1;
                    continue;
                };
                if item.category != "Relics" {
                    incomplete += 1;
                    continue;
                }
                let Ok(rewards) = relic::rewards(&item) else {
                    incomplete += 1;
                    continue;
                };
                let mut goal_chance = 0.;
                let mut platinum = Some(0.);
                let mut ducats = Some(0.);
                let mut quote_at: Option<i64> = None;
                for r in &rewards {
                    if view.plan.missing.get(&r.id).is_some_and(|q| *q > 0) {
                        goal_chance += r.chance;
                    }
                    if r.id == "/Lotus/Types/Recipes/Components/FormaBlueprint" {
                        // Explicit known non-tradable reward, zero trade/ducat value.
                        continue;
                    }
                    let market = if let Some(id) = &r.market_id {
                        db.market_by_id(id).await?
                    } else {
                        db.market_for_item(&r.id).await?
                    };
                    let p = if let Some(m) = &market {
                        price(db, m, platform, crossplay).await?
                    } else {
                        None
                    };
                    let d = market
                        .as_ref()
                        .and_then(|m| m.extra.get("ducats"))
                        .and_then(|v| v.as_f64());
                    platinum = platinum.zip(p).map(|(sum, (p, at))| {
                        quote_at = Some(quote_at.map_or(at, |old| old.min(at)));
                        sum + r.chance * p
                    });
                    ducats = ducats.zip(d).map(|(sum, d)| sum + r.chance * d);
                }
                rows.push(Relic {
                    item,
                    owned: count,
                    goal_chance: goal_chance.min(1.),
                    platinum,
                    ducats,
                    quote_at,
                });
            }
            rows.sort_by(|a, b| {
                b.goal_chance
                    .total_cmp(&a.goal_chance)
                    .then_with(|| match (a.platinum, b.platinum) {
                        (Some(a), Some(b)) => b.total_cmp(&a),
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (Some(_), None) => std::cmp::Ordering::Less,
                        _ => std::cmp::Ordering::Equal,
                    })
                    .then_with(|| a.item.name.cmp(&b.item.name))
            });
            Ok(Answer::Relics {
                rows,
                considered,
                total,
                incomplete,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_database::profile::ProfileChange;
    use nexus_domain::profile::Owned;
    use serde_json::json;
    fn item(
        id: &str,
        name: &str,
        ru: &str,
        category: &str,
        data: serde_json::Value,
    ) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: name.into(),
            name_ru: ru.into(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        }
    }
    #[tokio::test]
    async fn local_answers_preserve_inventory_and_goals() -> Result<()> {
        let folder = std::env::temp_dir().join(format!(
            "nexus-cephalon-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&folder)?;
        let db = Database::open(&folder.join("test.sqlite3")).await?;
        let target = item(
            "frame",
            "Nova Prime",
            "Нова Прайм",
            "Warframes",
            json!({"components":[{"uniqueName":"part","itemCount":2}]}),
        );
        let part = item(
            "part",
            "Test Part",
            "Деталь",
            "Components",
            json!({"parentUniqueNames":["frame"]}),
        );
        let relic = item(
            "relic",
            "Lith T1 Intact",
            "",
            "Relics",
            json!({"rewards":[{"item":{"uniqueName":"part","name":"Test Part"},"chance":25.0},{"item":{"uniqueName":"/Lotus/Types/Recipes/Components/FormaBlueprint","name":"Forma Blueprint"},"chance":75.0}]}),
        );
        db.replace_catalog(&[target, part, relic], 1).await?;
        let mut identity = db.profile_identity("part").await?;
        identity.name = "Test Part".into();
        db.change_profile(
            0,
            ProfileChange::Save {
                owned: Owned {
                    item_id: "part".into(),
                    quantity: 1,
                    build_status: "none".into(),
                    ..Default::default()
                },
                identity,
            },
        )
        .await?;
        let before = db.profile().await?;
        let Answer::Target(answer) = answer(&db, Query::Target("frame".into()), 0, false).await?
        else {
            panic!("target")
        };
        assert_eq!(answer.view.plan.missing.get("part"), Some(&1));
        assert_eq!(
            answer
                .view
                .profile
                .identities
                .iter()
                .find(|i| i.id == "part")
                .unwrap()
                .name,
            "Деталь"
        );
        assert_eq!(
            db.profile()
                .await?
                .identities
                .iter()
                .find(|i| i.id == "part")
                .unwrap()
                .name,
            "Test Part"
        );
        assert_eq!(db.profile().await?.revision, before.revision);
        assert!(db.profile().await?.goals.is_empty());
        let Answer::Choices(items) =
            super::answer(&db, Query::Search("Нову Прайм".into()), 0, false).await?
        else {
            panic!("search")
        };
        assert_eq!(items.first().map(|i| i.item.id.as_str()), Some("frame"));
        let Answer::Choices(parts) =
            super::answer(&db, Query::Search("Test Part".into()), 0, false).await?
        else {
            panic!("parts")
        };
        let part = parts.iter().find(|i| i.item.id == "part").unwrap();
        assert_eq!(part.label(false), "Нова Прайм · Деталь");
        assert_eq!(part.label(true), "Nova Prime · Test Part");
        let identity = db.profile_identity("frame").await?;
        db.change_profile(before.revision, ProfileChange::AddGoal { identity })
            .await?;
        let revision = db.profile().await?.revision;
        let identity = db.profile_identity("relic").await?;
        db.change_profile(
            revision,
            ProfileChange::Save {
                owned: Owned {
                    item_id: "relic".into(),
                    quantity: 3,
                    build_status: "none".into(),
                    ..Default::default()
                },
                identity,
            },
        )
        .await?;
        let before = db.profile().await?;
        let Answer::Relics {
            rows,
            total,
            incomplete,
            ..
        } = super::answer(&db, Query::Relics, 0, false).await?
        else {
            panic!("relics")
        };
        assert_eq!((total, incomplete, rows.len()), (1, 0, 1));
        assert_eq!(rows[0].owned, 3);
        assert!((rows[0].goal_chance - 0.25).abs() < 0.0001);
        assert!(rows[0].platinum.is_none());
        assert_eq!(db.profile().await?.revision, before.revision);
        assert_eq!(db.profile().await?.inventory, before.inventory);
        drop(db);
        Ok(())
    }
}
