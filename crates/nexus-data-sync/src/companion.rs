//! Local, read-only Cephalon answers. No HTTP, model or profile mutations.
use anyhow::Result;
use nexus_database::Database;
use nexus_domain::{
    catalog::{CatalogItem, normalize},
    companion as rules,
    live::Order,
    profile::ProfileView,
    relic::{self, PriceMethod},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub enum Query {
    Search(String),
    Target(String),
    Goal(i64),
    Relics,
    RelicSearch(String),
    RelicTarget(String),
}

pub struct Target {
    pub item: CatalogItem,
    pub view: ProfileView,
    pub goal: i64,
    pub hypothetical: bool,
    pub market: Option<nexus_domain::live::MarketItem>,
    pub price: Option<(f64, i64)>,
}
pub struct Relic {
    pub item: CatalogItem,
    pub owned: u64,
    pub priority_chance: f64,
    pub goal_chance: f64,
    pub blueprint_chance: f64,
    pub platinum: Option<f64>,
    pub ducats: Option<f64>,
    pub quote_at: Option<i64>,
}
pub struct TargetRelic {
    pub item: CatalogItem,
    pub owned: u64,
    pub chance: f64,
    pub rewards: Vec<(relic::Reward, bool)>,
}
pub struct TargetRelics {
    pub item: CatalogItem,
    pub rows: Vec<TargetRelic>,
    pub checked: usize,
    pub incomplete: usize,
    pub truncated: bool,
    pub revision: i64,
}
type Candidate = (CatalogItem, u8, Vec<(String, String)>);
type CachedValuation = (Option<(f64, i64)>, Option<f64>);
pub struct SearchChoice {
    pub item: CatalogItem,
    pub parent_names: Vec<(String, String)>,
    pub exact: bool,
}
impl SearchChoice {
    pub fn label(&self, english: bool) -> String {
        if let Some(label) = nexus_domain::catalog::official_recipe_label(&self.item, english) {
            return label.to_owned();
        }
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
    RelicChoices(Vec<SearchChoice>),
    Target(Box<Target>),
    TargetRelics(Box<TargetRelics>),
    Relics {
        rows: Vec<Relic>,
        considered: usize,
        total: usize,
        incomplete: usize,
        revision: i64,
        priority_goal: Option<(i64, String, String)>,
        excluded: usize,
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

/// Query variants are suggestions, never an automatic fuzzy selection.
fn terms(query: &str) -> Vec<String> {
    let normalized = normalize(query);
    let mut out = vec![normalized.clone()];
    let (first, rest) = normalized.split_once(' ').unwrap_or((&normalized, ""));
    for suffix in ['у', 'ы', 'и', 'ю', 'а', 'я'] {
        if let Some(stem) = first.strip_suffix(suffix).filter(|s| s.chars().count() > 2) {
            let endings: &[&str] = if matches!(suffix, 'а' | 'я') {
                &[""]
            } else if suffix == 'ю' {
                &["я"]
            } else {
                &["а", "я"]
            };
            for ending in endings {
                let alt = format!("{stem}{ending} {rest}").trim().to_owned();
                if !out.contains(&alt) {
                    out.push(alt);
                }
            }
        }
    }
    if let Some(base) = normalized
        .strip_suffix(" relic")
        .or_else(|| normalized.strip_suffix(" реликвия"))
    {
        let base = base.trim().to_owned();
        if !base.is_empty() && !out.contains(&base) {
            out.push(base);
        }
    }
    out
}
fn part_role(s: &str) -> Option<&'static str> {
    match normalize(s).as_str() {
        "blueprint" | "чертеж" | "чертёж" => Some("blueprint"),
        "chassis" | "каркас" | "каркаса" => Some("chassis"),
        "neuroptics" | "нейрооптика" | "нейрооптики" => Some("neuroptics"),
        "systems" | "system" | "система" | "системы" => Some("systems"),
        "barrel" | "ствол" | "ствола" => Some("barrel"),
        "receiver" | "приемник" | "приемника" | "ствольная коробка" => {
            Some("receiver")
        }
        "stock" | "приклад" | "приклада" => Some("stock"),
        "blade" | "лезвие" | "лезвия" => Some("blade"),
        "handle" | "рукоять" | "рукоятка" | "рукояти" => Some("handle"),
        "link" | "связь" | "соединитель" => Some("link"),
        _ => None,
    }
}
fn exact_name(item: &CatalogItem, terms: &[String]) -> bool {
    [&item.name, &item.name_ru]
        .iter()
        .any(|name| !name.is_empty() && terms.contains(&normalize(name)))
}
async fn search_choices(db: &Database, text: &str) -> Result<Vec<SearchChoice>> {
    if text.chars().count() > 256 {
        return Ok(vec![]);
    }
    let alternatives = terms(text);
    if alternatives[0].is_empty() {
        return Ok(vec![]);
    }
    let mut candidates = BTreeMap::<String, Candidate>::new();
    if text.starts_with("/Lotus/") {
        if let Ok(item) = db.item(text).await {
            candidates.insert(item.id.clone(), (item, 0, vec![]));
        } else {
            return Ok(vec![]);
        }
    } else {
        for term in &alternatives {
            for item in db.search(term, "", 0).await? {
                let rank = if exact_name(&item, &alternatives) {
                    1
                } else {
                    2
                };
                let entry = candidates
                    .entry(item.id.clone())
                    .or_insert((item, rank, vec![]));
                entry.1 = entry.1.min(rank);
            }
        }
    }
    // Generic component labels (e.g. "Blueprint") are not indexed under every
    // parent. Resolve the exact parent's catalogue recipe instead, in either word
    // order, and require a canonical role or exact localized component name.
    let words: Vec<_> = alternatives[0].split_whitespace().collect();
    let mut splits = BTreeSet::new();
    for cut in 1..words.len().min(12) {
        let left = words[..cut].join(" ");
        let right = words[cut..].join(" ");
        if part_role(&left).is_some() {
            splits.insert((right.clone(), left.clone()));
        }
        if part_role(&right).is_some() {
            splits.insert((left, right));
        }
    }
    for (parent_text, part_text) in splits.into_iter().take(6) {
        let parent_terms = terms(&parent_text);
        let role = part_role(&part_text);
        let mut parents = BTreeMap::new();
        for term in &parent_terms {
            for parent in db.search(term, "", 0).await? {
                if exact_name(&parent, &parent_terms) {
                    parents.entry(parent.id.clone()).or_insert(parent);
                }
            }
        }
        for parent in parents.into_values().take(16) {
            for id in parent.data["components"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["uniqueName"].as_str())
                .take(32)
            {
                let Ok(part) = db.item(id).await else {
                    continue;
                };
                let role_match = [&part.name, &part.name_ru]
                    .iter()
                    .any(|n| part_role(n).is_some_and(|r| Some(r) == role));
                if !role_match
                    && ![&part.name, &part.name_ru]
                        .iter()
                        .any(|n| normalize(n) == part_text)
                {
                    continue;
                }
                let entry = candidates
                    .entry(part.id.clone())
                    .or_insert((part, 0, vec![]));
                entry.1 = 0;
                let parent_label = (parent.name.clone(), parent.name_ru.clone());
                if !entry.2.contains(&parent_label) {
                    entry.2.push(parent_label);
                }
            }
        }
    }
    let mut out: Vec<_> = candidates.into_values().collect();
    out.sort_by(|(a, ar, _), (b, br, _)| {
        ar.cmp(br)
            .then_with(|| a.name.len().cmp(&b.name.len()))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut choices = Vec::new();
    for (item, rank, mut parents) in out.into_iter().take(12) {
        if item.category == "Components" {
            for id in item.data["parentUniqueNames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .take(4)
            {
                if let Ok(parent) = db.item(id).await {
                    let label = (parent.name, parent.name_ru);
                    if !parents.contains(&label) {
                        parents.push(label);
                    }
                }
            }
        }
        choices.push(SearchChoice {
            item,
            parent_names: parents,
            exact: rank <= 1,
        });
    }
    Ok(choices)
}

/// Blueprint can be a route to crafting the requested component, not an
/// interchangeable identity. Require exact expected recipe ID, exact reward
/// label, and the same relic source in the component's published drop rows.
fn blueprint_route(
    reward: &relic::Reward,
    opened: &CatalogItem,
    needed: &BTreeMap<&str, &CatalogItem>,
) -> Option<String> {
    // A verified official recipe establishes the exact precursor independently
    // of source spelling and preserves the crafted component identity.
    if let Some((id, _)) = needed
        .iter()
        .find(|(_, item)| item.data["_recipeBlueprintId"].as_str() == Some(reward.id.as_str()))
    {
        return Some((*id).to_owned());
    }
    let prefix = reward.id.strip_suffix("Blueprint")?;
    let component = format!("{prefix}Component");
    let item = needed.get(component.as_str())?;
    if item.category != "Components" {
        return None;
    }
    let base = relic::family_name(&opened.name)?;
    let family = |id: &str| {
        ["Bronze", "Silver", "Gold", "Platinum"]
            .iter()
            .find_map(|q| id.strip_suffix(q))
            .unwrap_or(id)
            .to_owned()
    };
    let expected = family(&opened.id);
    let (label, intact) = nexus_domain::acquisition::relic_aliases(&opened.name)?;
    item.data["drops"]
        .as_array()?
        .iter()
        .any(|d| {
            if d["type"].as_str() != Some(reward.name.as_str()) {
                return false;
            }
            if let Some(id) = d["uniqueName"].as_str().filter(|s| !s.is_empty()) {
                return family(id) == expected;
            }
            d["location"].as_str().is_some_and(|s| {
                s == label
                    || s == intact
                    || s.strip_prefix(base).is_some_and(|tail| {
                        matches!(
                            tail,
                            " Relic"
                                | " Relic (Exceptional)"
                                | " Relic (Flawless)"
                                | " Relic (Radiant)"
                        )
                    })
            })
        })
        .then_some(component)
}

async fn target(
    db: &Database,
    item: CatalogItem,
    view: ProfileView,
    goal: i64,
    hypothetical: bool,
    platform: &str,
    crossplay: bool,
) -> Result<Answer> {
    let market = db.market_for_item(&item.id).await.ok().flatten();
    let quote = if let Some(market) = &market {
        price(db, market, platform, crossplay).await.ok().flatten()
    } else {
        None
    };
    Ok(Answer::Target(Box::new(Target {
        item,
        view,
        goal,
        hypothetical,
        market,
        price: quote,
    })))
}

pub fn compare_relics(a: &Relic, b: &Relic, now: i64) -> std::cmp::Ordering {
    fn fresh_profit(row: &Relic, now: i64) -> Option<f64> {
        row.platinum.filter(|_| {
            row.quote_at
                .is_some_and(|at| rules::fresh(at, now, rules::MARKET_TTL))
        })
    }
    fn compare(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
        match (a, b) {
            (Some(a), Some(b)) => b.total_cmp(&a),
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            _ => std::cmp::Ordering::Equal,
        }
    }
    b.priority_chance
        .total_cmp(&a.priority_chance)
        .then_with(|| b.goal_chance.total_cmp(&a.goal_chance))
        .then_with(|| compare(fresh_profit(a, now), fresh_profit(b, now)))
        .then_with(|| compare(a.ducats, b.ducats))
        .then_with(|| a.item.name.cmp(&b.item.name))
        .then_with(|| a.item.id.cmp(&b.item.id))
}
fn target_reward_row(
    item: CatalogItem,
    count: u64,
    needed: &BTreeMap<&str, &CatalogItem>,
) -> Result<Option<TargetRelic>, &'static str> {
    let rewards = relic::rewards(&item)?;
    let sum: f64 = rewards.iter().map(|r| r.chance).sum();
    let matches = rewards
        .into_iter()
        .filter_map(|reward| {
            if needed.contains_key(reward.id.as_str()) {
                Some((reward, false))
            } else if blueprint_route(&reward, &item, needed).is_some() {
                Some((reward, true))
            } else {
                None
            }
        })
        .filter(|(reward, _)| reward.chance > 0.)
        .collect::<Vec<_>>();
    if matches.is_empty() {
        return Ok(None);
    }
    let chance = matches.iter().map(|(r, _)| r.chance / sum).sum();
    Ok(Some(TargetRelic {
        item,
        owned: count,
        chance,
        rewards: matches,
    }))
}

async fn target_relics(db: &Database, id: &str) -> Result<Answer> {
    let item = db.item(id).await?;
    let profile = db.profile_view().await?;
    let mut owned = BTreeMap::<String, u64>::new();
    let relic_ids: BTreeSet<_> = profile
        .profile
        .identities
        .iter()
        .filter(|i| i.category == "Relics")
        .map(|i| i.id.as_str())
        .collect();
    for entry in &profile.profile.inventory {
        if relic_ids.contains(entry.item_id.as_str())
            && !entry.locked
            && entry.build_status != "building"
            && entry.quantity > 0
        {
            let n = owned.entry(entry.item_id.clone()).or_default();
            *n = n.saturating_add(entry.quantity);
        }
    }
    owned.retain(|id, count| {
        *count = count.saturating_sub(profile.plan.reserved.get(id).copied().unwrap_or(0));
        *count > 0
    });

    // The requested exact item and its target-specific recipe components.
    // Generic recipe resources such as Forma and cells do not make a normal
    // Warframe a relic target. Do not equate Prime and non-Prime by name.
    let mut relevant = BTreeMap::from([(item.id.clone(), item.clone())]);
    let mut front = vec![item.clone()];
    for _ in 0..4 {
        let ids = front
            .iter()
            .flat_map(|parent| {
                parent.data["components"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c["uniqueName"].as_str())
            })
            .filter(|id| !relevant.contains_key(*id))
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        if ids.is_empty() {
            break;
        }
        let components = db
            .companion_items(&ids.into_iter().take(5000).collect::<Vec<_>>())
            .await?;
        front.clear();
        for part in components {
            if part.category != "Components" {
                continue;
            }
            let parents = part.data["parentUniqueNames"].as_array();
            // The recipe relation is exact; skip shared intermediates which
            // also belong to unrelated equipment.
            let exclusive = parents.is_none_or(|parents| {
                parents
                    .iter()
                    .all(|p| p.as_str().is_some_and(|id| relevant.contains_key(id)))
            });
            if !exclusive {
                continue;
            }
            if relevant.insert(part.id.clone(), part.clone()).is_none() {
                front.push(part);
            }
        }
    }
    let needed: BTreeMap<_, _> = relevant.values().map(|i| (i.id.as_str(), i)).collect();

    // Read the catalogue once in deterministic pages. Unlike the generic
    // personal-goal question, include known relics outside the collection.
    const CATALOG_BOUND: usize = 5000;
    let mut checked = 0;
    let mut incomplete = 0;
    let mut truncated = false;
    let mut seen = BTreeSet::<String>::new();
    let mut rows = Vec::new();
    loop {
        let batch = db.search("", "Relics", checked).await?;
        if batch.is_empty() {
            break;
        }
        let len = batch.len();
        for relic in batch {
            if checked >= CATALOG_BOUND {
                truncated = true;
                break;
            }
            checked += 1;
            seen.insert(relic.id.clone());
            let count = owned.get(&relic.id).copied().unwrap_or(0);
            match target_reward_row(relic, count, &needed) {
                Ok(Some(row)) => rows.push(row),
                Ok(None) => {}
                Err(_) => incomplete += 1,
            }
        }
        if truncated || len < 49 {
            break;
        }
    }
    // Include already owned archived relics omitted from active catalogue.
    let archived = owned
        .keys()
        .filter(|id| !seen.contains(*id))
        .take(CATALOG_BOUND)
        .cloned()
        .collect::<Vec<_>>();
    if !archived.is_empty() {
        let items = db.companion_items(&archived).await?;
        incomplete += archived.len().saturating_sub(items.len());
        checked += archived.len();
        for relic in items {
            let count = owned.get(&relic.id).copied().unwrap_or(0);
            match target_reward_row(relic, count, &needed) {
                Ok(Some(row)) => rows.push(row),
                Ok(None) => {}
                Err(_) => incomplete += 1,
            }
        }
    }
    rows.sort_by(|a, b| {
        (b.owned > 0)
            .cmp(&(a.owned > 0))
            .then_with(|| b.chance.total_cmp(&a.chance))
            .then_with(|| a.item.name.cmp(&b.item.name))
            .then_with(|| a.item.id.cmp(&b.item.id))
    });
    Ok(Answer::TargetRelics(Box::new(TargetRelics {
        item,
        rows,
        checked,
        incomplete,
        truncated,
        revision: profile.profile.revision,
    })))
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
        Query::Search(text) => Ok(Answer::Choices(search_choices(db, &text).await?)),
        Query::RelicSearch(text) => {
            let choices = search_choices(db, &text).await?;
            let mut exact = choices.iter().filter(|c| c.exact);
            if let Some(first) = exact.next()
                && exact.next().is_none()
            {
                target_relics(db, &first.item.id).await
            } else {
                Ok(Answer::RelicChoices(choices))
            }
        }
        Query::RelicTarget(id) => target_relics(db, &id).await,
        Query::Target(id) => {
            let item = db.item(&id).await?;
            let (view, goal, hypothetical) = db.target_view(&id).await?;
            target(db, item, view, goal, hypothetical, platform, crossplay).await
        }
        Query::Goal(goal) => {
            let (item, view) = db.companion_goal_view(goal).await?;
            target(db, item, view, goal, false, platform, crossplay).await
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
            // A relic allocated to any active planner goal is not free to open.
            let before = owned.len();
            owned.retain(|id, count| {
                *count = count.saturating_sub(view.plan.reserved.get(id).copied().unwrap_or(0));
                *count > 0
            });
            let excluded = before - owned.len();
            let total = owned.len();
            let (priority, all, priority_id) = rules::goal_needs(&view.plan);
            let priority_goal = priority_id
                .and_then(|id| view.plan.goals.iter().find(|g| g.goal.id == id))
                .map(|g| {
                    let name = view
                        .profile
                        .identities
                        .iter()
                        .find(|i| i.id == g.goal.item_id)
                        .map(|i| i.name.clone())
                        .unwrap_or_else(|| g.goal.item_id.clone());
                    (g.goal.id, g.goal.item_id.clone(), name)
                });
            let needed_items = db
                .companion_items(
                    &all.iter()
                        .take(5000)
                        .map(|id| (*id).to_owned())
                        .collect::<Vec<_>>(),
                )
                .await?;
            let needed: BTreeMap<_, _> = needed_items.iter().map(|i| (i.id.as_str(), i)).collect();
            let ids = owned.keys().take(5000).cloned().collect::<Vec<_>>();
            let considered = ids.len();
            let items = db.companion_items(&ids).await?;
            let mut rows = Vec::new();
            let mut incomplete = considered.saturating_sub(items.len());
            // Every distinct reward is looked up once, not once per relic/quality.
            // No arbitrary first 64 rows: consider the whole real catalogue bound.
            let mut quotes = BTreeMap::<(String, Option<String>), CachedValuation>::new();
            for item in items {
                let count = owned.get(&item.id).copied().unwrap_or(0);
                if item.category != "Relics" || count == 0 {
                    incomplete += 1;
                    continue;
                }
                let Ok(rewards) = relic::rewards(&item) else {
                    incomplete += 1;
                    continue;
                };
                let sum: f64 = rewards.iter().map(|r| r.chance).sum();
                let mut goal_chance = 0.;
                let mut priority_chance = 0.;
                let mut blueprint_chance = 0.;
                let mut platinum = Some(0.);
                let mut ducats = Some(0.);
                let mut quote_at: Option<i64> = None;
                for r in &rewards {
                    let p = r.chance / sum;
                    let route = if all.contains(r.id.as_str()) {
                        Some((r.id.clone(), false))
                    } else {
                        blueprint_route(r, &item, &needed).map(|id| (id, true))
                    };
                    if let Some((id, blueprint)) = route {
                        goal_chance += p;
                        if priority.contains(id.as_str()) {
                            priority_chance += p;
                        }
                        if blueprint {
                            blueprint_chance += p;
                        }
                    }
                    if r.id == "/Lotus/Types/Recipes/Components/FormaBlueprint" {
                        continue;
                    }
                    let key = (r.id.clone(), r.market_id.clone());
                    if let std::collections::btree_map::Entry::Vacant(slot) =
                        quotes.entry(key.clone())
                    {
                        let market = if let Some(id) = &r.market_id {
                            db.market_by_id(id).await.ok().flatten()
                        } else {
                            db.market_for_item(&r.id).await.ok().flatten()
                        };
                        let quote = if let Some(m) = &market {
                            price(db, m, platform, crossplay).await.ok().flatten()
                        } else {
                            None
                        };
                        let d = market
                            .as_ref()
                            .and_then(|m| m.extra.get("ducats"))
                            .and_then(|v| v.as_f64())
                            .filter(|v| v.is_finite() && *v >= 0.);
                        slot.insert((quote, d));
                    }
                    let (quote, d) = quotes[&key];
                    platinum = platinum.zip(quote).map(|(value, (q, at))| {
                        quote_at = Some(quote_at.map_or(at, |old| old.min(at)));
                        value + p * q
                    });
                    ducats = ducats.zip(d).map(|(value, q)| value + p * q);
                }
                rows.push(Relic {
                    item,
                    owned: count,
                    priority_chance: priority_chance.min(1.),
                    goal_chance: goal_chance.min(1.),
                    blueprint_chance: blueprint_chance.min(1.),
                    platinum,
                    ducats,
                    quote_at,
                });
            }
            let now = crate::live::now();
            rows.sort_by(|a, b| compare_relics(a, b, now));
            Ok(Answer::Relics {
                rows,
                considered,
                total,
                incomplete,
                revision: view.profile.revision,
                priority_goal,
                excluded,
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
    #[test]
    fn matching_blueprint_is_route_not_component_identity() {
        let id = "/Lotus/Types/Recipes/WarframeRecipes/TestPrimeHelmetComponent";
        let relic_id = "/Lotus/Types/Game/Projections/T1VoidProjectionTestBronze";
        let opened = item(relic_id, "Lith T1 Intact", "", "Relics", json!({}));
        let bp = "/Lotus/Types/Recipes/WarframeRecipes/TestPrimeHelmetBlueprint";
        let reward = relic::Reward {
            id: bp.into(),
            name: "Test Prime Neuroptics Blueprint".into(),
            name_ru: None,
            art_id: None,
            chance: 0.25,
            rarity: "Rare".into(),
            market_id: None,
        };
        let mut needed = item(
            id,
            "Neuroptics",
            "Нейрооптика",
            "Components",
            json!({"drops":[{"uniqueName":relic_id,"location":"Lith T1 Relic","type":"Test Prime Neuroptics Blueprint"}]}),
        );
        assert_eq!(
            blueprint_route(&reward, &opened, &BTreeMap::from([(id, &needed)])),
            Some(id.into())
        );
        needed.data["drops"][0]["uniqueName"] =
            "/Lotus/Types/Game/Projections/T1VoidProjectionOtherBronze".into();
        assert!(blueprint_route(&reward, &opened, &BTreeMap::from([(id, &needed)])).is_none());
        needed.data["drops"][0]["uniqueName"] = "".into();
        assert!(blueprint_route(&reward, &opened, &BTreeMap::from([(id, &needed)])).is_some());
    }
    #[test]
    fn relic_ranking_prioritizes_goal_then_only_fresh_price() {
        let now = 1000;
        let row = |id: &str, goal: f64, price: f64, at: i64, ducats: f64| Relic {
            item: item(id, id, "", "Relics", json!({})),
            owned: 1,
            priority_chance: goal,
            goal_chance: goal,
            blueprint_chance: 0.,
            platinum: Some(price),
            ducats: Some(ducats),
            quote_at: Some(at),
        };
        let stale = row("old", 0.2, 100., now - 100, 10.);
        let fresh = row("fresh", 0.2, 5., now - 1, 15.);
        assert_eq!(
            compare_relics(&fresh, &stale, now),
            std::cmp::Ordering::Less
        );
        let priority = row("priority", 0.3, 1., now - 100, 1.);
        assert_eq!(
            compare_relics(&priority, &fresh, now),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_relics(&fresh, &stale, now + 100),
            std::cmp::Ordering::Less
        );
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
            json!({"components":[{"uniqueName":"part","itemCount":2},{"uniqueName":"blueprint","itemCount":1}]}),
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
        let blueprint = item(
            "blueprint",
            "Blueprint",
            "Чертёж",
            "Components",
            json!({"parentUniqueNames":["frame"]}),
        );
        let equinox = item(
            "equinox",
            "Equinox",
            "Эквинокс",
            "Warframes",
            json!({"components":[{"uniqueName":"forma","itemCount":1},{"uniqueName":"day","itemCount":1}]}),
        );
        let forma = item("forma", "Forma", "Форма", "Misc", json!({}));
        let day = item(
            "day",
            "Day Aspect",
            "Дневной аспект",
            "Components",
            json!({"parentUniqueNames":["equinox"]}),
        );
        let eq_prime = item(
            "eq-prime",
            "Equinox Prime",
            "Эквинокс Прайм",
            "Warframes",
            json!({"components":[{"uniqueName":"eq-part","itemCount":1}]}),
        );
        let eq_part = item(
            "eq-part",
            "Blueprint",
            "Чертёж",
            "Components",
            json!({"parentUniqueNames":["eq-prime"]}),
        );
        let eq_relic = item(
            "eq-relic",
            "Neo E1 Radiant",
            "",
            "Relics",
            json!({"rewards":[
                {"item":{"uniqueName":"eq-part","name":"Equinox Prime Blueprint"},"chance":10.0},
                {"item":{"uniqueName":"forma","name":"Forma"},"chance":90.0}
            ]}),
        );
        db.replace_catalog(
            &[
                target, part, relic, blueprint, equinox, forma, day, eq_prime, eq_part, eq_relic,
            ],
            1,
        )
        .await?;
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
        assert!(answer.hypothetical);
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
        for q in [
            "чертёж Нова Прайм",
            "Nova Prime Blueprint",
            "Новы Прайм чертёж",
        ] {
            let Answer::Choices(found) =
                super::answer(&db, Query::Search(q.into()), 0, false).await?
            else {
                panic!("qualified search")
            };
            assert_eq!(
                found.first().map(|r| (r.item.id.as_str(), r.exact)),
                Some(("blueprint", true)),
                "{q}"
            );
        }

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
        // A named target must never be replaced by the existing Nova goal,
        // even when that goal has an owned relic. Ordinary Equinox consumes
        // Forma but its own components are not Void relic rewards.
        for q in ["Эквинокса", "Equinox"] {
            let Answer::TargetRelics(result) =
                super::answer(&db, Query::RelicSearch(q.into()), 0, false).await?
            else {
                panic!("ordinary Equinox")
            };
            assert_eq!(result.item.id, "equinox");
            assert!(result.rows.is_empty(), "{q}");
        }
        for q in ["Эквинокса Прайм", "Equinox Prime"] {
            let Answer::TargetRelics(result) =
                super::answer(&db, Query::RelicSearch(q.into()), 0, false).await?
            else {
                panic!("prime Equinox")
            };
            assert_eq!(result.item.id, "eq-prime");
            assert_eq!(result.rows.len(), 1);
            assert_eq!(result.rows[0].item.id, "eq-relic");
            assert_eq!(result.rows[0].owned, 0);
            assert!((result.rows[0].chance - 0.1).abs() < 0.0001);
        }
        for q in ["Новы Прайм", "Nova Prime"] {
            let Answer::TargetRelics(result) =
                super::answer(&db, Query::RelicSearch(q.into()), 0, false).await?
            else {
                panic!("Nova")
            };
            assert_eq!(result.item.id, "frame");
            assert_eq!(result.rows.len(), 1);
            assert_eq!(result.rows[0].item.id, "relic");
            assert_eq!(result.rows[0].owned, 3);
        }
        let Answer::RelicChoices(unknown) = super::answer(
            &db,
            Query::RelicSearch("неизвестный предмет xyz".into()),
            0,
            false,
        )
        .await?
        else {
            panic!("unknown query must clarify")
        };
        assert!(unknown.iter().all(|c| !c.exact));
        let Answer::TargetRelics(explicit) =
            super::answer(&db, Query::RelicTarget("eq-prime".into()), 0, false).await?
        else {
            panic!("selected target")
        };
        assert_eq!(explicit.item.id, "eq-prime");
        assert_eq!(db.profile().await?.revision, before.revision);
        assert_eq!(db.profile().await?.inventory, before.inventory);
        assert_eq!(rows[0].owned, 3);
        assert!((rows[0].goal_chance - 0.25).abs() < 0.0001);
        assert!((rows[0].priority_chance - 0.25).abs() < 0.0001);
        assert!(rows[0].platinum.is_none());
        assert_eq!(db.profile().await?.revision, before.revision);
        assert_eq!(db.profile().await?.inventory, before.inventory);
        let first = before.goals[0].id;
        let identity = db.profile_identity("frame").await?;
        db.change_profile(before.revision, ProfileChange::AddGoal { identity })
            .await?;
        let profile = db.profile().await?;
        let mut second = profile
            .goals
            .iter()
            .find(|g| g.id != first)
            .unwrap()
            .clone();
        second.priority = -10;
        second.quantity = 2;
        db.change_profile(profile.revision, ProfileChange::UpdateGoal(second.clone()))
            .await?;
        let before = db.profile().await?;
        let Answer::Target(answer) =
            super::answer(&db, Query::Target("frame".into()), 0, false).await?
        else {
            panic!("target")
        };
        assert!(!answer.hypothetical);
        assert_eq!(answer.goal, second.id);
        let Answer::Target(answer) = super::answer(&db, Query::Goal(first), 0, false).await? else {
            panic!("existing goal")
        };
        assert_eq!(answer.goal, first);
        assert!(!answer.hypothetical);
        let identity = db.profile_identity("relic").await?;
        db.change_profile(before.revision, ProfileChange::AddGoal { identity })
            .await?;
        let before = db.profile().await?;
        let Answer::Relics { rows, revision, .. } =
            super::answer(&db, Query::Relics, 0, false).await?
        else {
            panic!("reserved relic")
        };
        assert_eq!(rows[0].owned, 2);
        assert_eq!(revision, before.revision);
        assert_eq!(db.profile().await?.inventory, before.inventory);
        drop(db);
        Ok(())
    }
}
