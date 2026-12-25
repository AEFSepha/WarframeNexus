use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Owned {
    pub item_id: String,
    pub rank: u32,
    pub quantity: u64,
    pub mastered: bool,
    pub locked: bool,
    pub blueprint: bool,
    pub build_status: String,
    pub notes: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Goal {
    pub id: i64,
    pub item_id: String,
    pub quantity: u64,
    pub priority: i64,
    pub active: bool,
    pub completed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub category: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub version: u32,
    pub revision: i64,
    pub inventory: Vec<Owned>,
    pub goals: Vec<Goal>,
    pub identities: Vec<Identity>,
    pub expand_resources: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mastery: Option<crate::mastery::MasteryData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foundry: Option<Vec<crate::foundry::Job>>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            inventory: vec![],
            goals: vec![],
            identities: vec![],
            expand_resources: false,
            mastery: None,
            foundry: None,
        }
    }
}
pub fn validate(profile: &Profile) -> Result<(), &'static str> {
    if profile.version != 1
        || profile.inventory.len() > 100_000
        || profile.goals.len() > 1000
        || profile.identities.len() > 100_000
    {
        return Err("Неподдерживаемая версия или слишком большой профиль");
    }
    let mut ids = BTreeSet::new();
    for i in &profile.identities {
        if i.id.is_empty() || i.id.len() > 1024 || i.name.len() > 4096 || !ids.insert(i.id.as_str())
        {
            return Err("Неверные идентичности профиля");
        }
    }
    if let Some(m) = &profile.mastery {
        if m.passed_rank > 60 || m.extra_xp > 10_000_000 || m.records.len() > 100_000 {
            return Err("Неверные настройки мастерства");
        }
        let mut records = BTreeSet::new();
        for r in &m.records {
            if !ids.contains(r.item_id.as_str()) || r.rank > 40 || !records.insert(&r.item_id) {
                return Err("Неверная запись мастерства");
            }
        }
    }
    if let Some(jobs) = &profile.foundry {
        if jobs.len() > 5000 {
            return Err("Слишком большая история кузницы");
        }
        let mut seen = BTreeSet::new();
        let mut running = BTreeSet::new();
        for j in jobs {
            j.validate()?;
            if !ids.contains(j.item_id.as_str())
                || !seen.insert(&j.id)
                || (j.state == "running" && !running.insert(&j.item_id))
            {
                return Err("Повторные или неизвестные записи кузницы");
            }
        }
    }
    let mut entries = BTreeSet::new();
    for i in &profile.inventory {
        if !ids.contains(i.item_id.as_str())
            || i.rank > 1000
            || i.quantity > 1_000_000_000_000
            || i.notes.len() > 16000
            || !["none", "building", "ready"].contains(&i.build_status.as_str())
            || !entries.insert((&i.item_id, i.rank))
        {
            return Err("Неверная запись коллекции");
        }
    }
    let mut goals = BTreeSet::new();
    for g in &profile.goals {
        if !ids.contains(g.item_id.as_str())
            || g.quantity == 0
            || g.quantity > 1_000_000
            || g.id <= 0
            || !goals.insert(g.id)
        {
            return Err("Неверная цель");
        }
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub struct Ingredient {
    pub id: String,
    pub quantity: u64,
    pub consumed: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Recipe {
    pub name: String,
    pub ingredients: Vec<Ingredient>,
    pub output: u64,
    pub seconds: u64,
    pub resource: bool,
    pub known: bool,
}
#[derive(Clone, Debug)]
pub struct Need {
    pub id: String,
    pub requested: u64,
    pub reserved: u64,
    pub projected: u64,
    pub missing: u64,
    pub depth: usize,
    pub leaf: bool,
    pub reused: bool,
}
#[derive(Clone, Debug)]
pub struct GoalPlan {
    pub goal: Goal,
    pub needs: Vec<Need>,
    pub issues: Vec<String>,
    pub craft_seconds: u64,
}
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub goals: Vec<GoalPlan>,
    pub reserved: BTreeMap<String, u64>,
    pub missing: BTreeMap<String, u64>,
    pub free: BTreeMap<String, u64>,
}
/// Priority allocation is a non-destructive projection. It never consumes real inventory.
pub fn plan(profile: &Profile, recipes: &BTreeMap<String, Recipe>) -> Result<Plan, &'static str> {
    validate(profile)?;
    let mut free: BTreeMap<String, u64> = BTreeMap::new();
    let mut ranked: BTreeMap<String, u64> = BTreeMap::new();
    for i in &profile.inventory {
        // Ranked, locked or unfinished objects cannot silently become crafting ingredients.
        if !i.locked && i.build_status != "building" {
            let pool = if i.rank == 0 { &mut free } else { &mut ranked };
            let q = pool.entry(i.item_id.clone()).or_default();
            *q = q.checked_add(i.quantity).ok_or("Переполнение количества")?;
        }
    }
    let mut result = Plan::default();
    let mut goals: Vec<_> = profile
        .goals
        .iter()
        .filter(|g| g.active && !g.completed)
        .cloned()
        .collect();
    goals.sort_by_key(|g| (g.priority, g.id));
    struct Walker<'a> {
        recipes: &'a BTreeMap<String, Recipe>,
        free: &'a mut BTreeMap<String, u64>,
        reserved: &'a mut BTreeMap<String, u64>,
        missing: &'a mut BTreeMap<String, u64>,
        expand_resources: bool,
        surplus: &'a mut BTreeMap<String, u64>,
        ranked: &'a mut BTreeMap<String, u64>,
        reusable: &'a mut BTreeMap<String, u64>,
    }
    impl Walker<'_> {
        fn visit(
            &mut self,
            id: &str,
            want: u64,
            consumed: bool,
            depth: usize,
            path: &mut Vec<String>,
            goal: &mut GoalPlan,
        ) -> Result<(), &'static str> {
            if goal.needs.len() > 5000 || depth > 64 {
                return Err("Слишком глубокий рецепт");
            }
            let ranked = self.ranked.entry(id.into()).or_default();
            let ranked_used = if depth == 0 { want.min(*ranked) } else { 0 };
            if depth == 0 {
                *ranked -= ranked_used;
            }
            let available = self.free.entry(id.into()).or_default();
            let unranked_used = (want - ranked_used).min(*available);
            let used = unranked_used + ranked_used;
            if consumed {
                *available -= unranked_used;
                *self.reserved.entry(id.into()).or_default() += used;
            } else {
                let r = self.reusable.entry(id.into()).or_default();
                *r = (*r).max(used);
            }
            let spare = self.surplus.entry(id.into()).or_default();
            let projected = (want - used).min(*spare);
            if consumed {
                *spare -= projected;
            }
            let missing = want - used - projected;
            let recipe = self.recipes.get(id);
            let expand = missing > 0
                && recipe.is_some_and(|r| {
                    !r.ingredients.is_empty() && (!r.resource || self.expand_resources)
                });
            let cycle = path.iter().any(|v| v == id);
            goal.needs.push(Need {
                id: id.into(),
                requested: want,
                reserved: used,
                projected,
                missing,
                depth,
                leaf: !expand || cycle,
                reused: !consumed,
            });
            if missing == 0 {
                return Ok(());
            }
            if cycle {
                goal.issues
                    .push(format!("Цикл рецепта: {} → {id}", path.join(" → ")));
            }
            if !expand || cycle {
                let m = self.missing.entry(id.into()).or_default();
                *m = if consumed {
                    m.checked_add(missing).ok_or("Переполнение требований")?
                } else {
                    (*m).max(missing)
                };
                if recipe.is_none_or(|r| !r.known) {
                    goal.issues.push(format!(
                        "Нет данных для {id}; требование оставлено конечным"
                    ));
                }
                return Ok(());
            }
            let r = recipe.unwrap();
            let output = r.output.max(1);
            let batches = missing.div_ceil(output);
            goal.craft_seconds = goal
                .craft_seconds
                .checked_add(
                    r.seconds
                        .checked_mul(batches)
                        .ok_or("Переполнение времени")?,
                )
                .ok_or("Переполнение времени")?;
            path.push(id.into());
            for i in &r.ingredients {
                let count = if i.consumed {
                    i.quantity
                        .checked_mul(batches)
                        .ok_or("Переполнение рецепта")?
                } else {
                    i.quantity
                };
                self.visit(&i.id, count, i.consumed, depth + 1, path, goal)?;
            }
            path.pop();
            let extra = batches.checked_mul(output).ok_or("Переполнение партии")? - missing;
            let spare = self.surplus.entry(id.into()).or_default();
            let extra = extra + if consumed { 0 } else { missing };
            *spare = spare.checked_add(extra).ok_or("Переполнение партии")?;
            Ok(())
        }
    }
    let mut surplus = BTreeMap::new();
    let mut reusable = BTreeMap::new();
    for goal in goals {
        let mut planned = GoalPlan {
            goal,
            needs: vec![],
            issues: vec![],
            craft_seconds: 0,
        };
        let mut walker = Walker {
            recipes,
            free: &mut free,
            reserved: &mut result.reserved,
            missing: &mut result.missing,
            expand_resources: profile.expand_resources,
            surplus: &mut surplus,
            ranked: &mut ranked,
            reusable: &mut reusable,
        };
        let id = planned.goal.item_id.clone();
        let qty = planned.goal.quantity;
        let before = (
            walker.free.clone(),
            walker.reserved.clone(),
            walker.missing.clone(),
            walker.surplus.clone(),
            walker.ranked.clone(),
            walker.reusable.clone(),
        );
        if let Err(e) = walker.visit(&id, qty, true, 0, &mut vec![], &mut planned) {
            *walker.free = before.0;
            *walker.reserved = before.1;
            *walker.missing = before.2;
            *walker.surplus = before.3;
            *walker.ranked = before.4;
            *walker.reusable = before.5;
            planned.needs.clear();
            planned.issues.push(format!("Расчёт цели недоступен: {e}"));
            planned.craft_seconds = 0;
        }
        result.goals.push(planned);
    }
    for (id, q) in ranked {
        let f = free.entry(id).or_default();
        *f = f.checked_add(q).ok_or("Переполнение запаса")?;
    }
    for (id, held) in reusable {
        let allocated = result.reserved.entry(id.clone()).or_default();
        let additional = held.saturating_sub(*allocated);
        *allocated = (*allocated).max(held);
        let left = free.entry(id).or_default();
        *left = left.saturating_sub(additional);
    }
    result.free = free;
    Ok(result)
}

#[derive(Clone, Debug)]
pub struct ProfileView {
    pub farm: crate::farm::Data,
    pub planner_resource_guidance: BTreeMap<String, crate::acquisition::ResourceGuidance>,
    pub planner_source_times: BTreeMap<String, (i64, bool)>,
    pub planner_sources: BTreeMap<String, Vec<crate::acquisition::Source>>,
    pub profile: Profile,
    pub plan: Plan,
    pub recipes: BTreeMap<String, Recipe>,
    pub mastery: crate::mastery::MasteryReport,
    pub foundry_needs: BTreeMap<String, (String, u64)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn recipe(children: &[(&str, u64)]) -> Recipe {
        Recipe {
            known: true,
            output: 1,
            ingredients: children
                .iter()
                .map(|(id, n)| Ingredient {
                    id: (*id).into(),
                    quantity: *n,
                    consumed: true,
                })
                .collect(),
            ..Default::default()
        }
    }
    fn profile() -> Profile {
        Profile {
            identities: ["a", "b", "part", "ore"]
                .into_iter()
                .map(|s| Identity {
                    id: s.into(),
                    name: s.into(),
                    category: String::new(),
                })
                .collect(),
            inventory: vec![
                Owned {
                    item_id: "part".into(),
                    quantity: 1,
                    build_status: "none".into(),
                    ..Default::default()
                },
                Owned {
                    item_id: "ore".into(),
                    quantity: 7,
                    build_status: "none".into(),
                    ..Default::default()
                },
            ],
            goals: vec![
                Goal {
                    id: 1,
                    item_id: "a".into(),
                    quantity: 1,
                    priority: 0,
                    active: true,
                    completed: false,
                },
                Goal {
                    id: 2,
                    item_id: "b".into(),
                    quantity: 1,
                    priority: 1,
                    active: true,
                    completed: false,
                },
            ],
            ..Default::default()
        }
    }
    #[test]
    fn shared_resources_built_parts_and_priority() {
        let mut p = profile();
        let recipes = BTreeMap::from([
            ("a".into(), recipe(&[("part", 1), ("ore", 3)])),
            ("b".into(), recipe(&[("part", 1)])),
            ("part".into(), recipe(&[("ore", 10)])),
            ("ore".into(), recipe(&[])),
        ]);
        let plan = plan(&p, &recipes).unwrap();
        assert_eq!(plan.reserved["part"], 1);
        assert_eq!(plan.reserved["ore"], 7);
        assert_eq!(plan.missing["ore"], 6);
        assert_eq!(
            plan.goals[0].needs.iter().filter(|n| n.id == "ore").count(),
            1
        );
        p.goals[1].priority = -1;
        let reversed = super::plan(&p, &recipes).unwrap();
        assert_eq!(reversed.goals[0].goal.id, 2);
        assert_eq!(p.inventory[1].quantity, 7);
    }
    #[test]
    fn batch_surplus_reusable_reservations_and_ranked_finished_goals() {
        let mut p = profile();
        p.inventory.clear();
        p.goals[0].quantity = 5;
        p.goals[1].item_id = "a".into();
        p.goals[1].quantity = 1;
        let mut a = recipe(&[("ore", 3)]);
        a.output = 2;
        let r = plan(&p, &BTreeMap::from([("a".into(), a)])).unwrap();
        assert_eq!(r.missing["ore"], 9);
        assert_eq!(r.goals[1].needs[0].projected, 1);
        p = profile();
        p.inventory.truncate(1);
        let reusable = Recipe {
            ingredients: vec![Ingredient {
                id: "part".into(),
                quantity: 1,
                consumed: false,
            }],
            ..recipe(&[])
        };
        let r = plan(
            &p,
            &BTreeMap::from([("a".into(), reusable.clone()), ("b".into(), reusable)]),
        )
        .unwrap();
        assert_eq!(r.reserved["part"], 1);
        assert_eq!(r.free["part"], 0);
        p.inventory.push(Owned {
            item_id: "a".into(),
            rank: 30,
            quantity: 1,
            build_status: "none".into(),
            ..Default::default()
        });
        let r = plan(&p, &BTreeMap::new()).unwrap();
        assert_eq!(r.goals[0].needs[0].reserved, 1);
        assert_eq!(r.goals[0].needs[0].missing, 0);
    }
    #[test]
    fn resource_recipes_are_optional_for_goals_and_ingredients() {
        let mut p = profile();
        p.inventory.clear();
        p.goals.truncate(1);
        let mut resource = recipe(&[("ore", 2)]);
        resource.resource = true;
        let recipes = BTreeMap::from([
            ("a".into(), recipe(&[("resource", 1)])),
            ("resource".into(), resource),
        ]);
        let direct = plan(&p, &recipes).unwrap();
        assert_eq!(direct.missing["resource"], 1);
        assert!(!direct.missing.contains_key("ore"));
        p.expand_resources = true;
        assert_eq!(plan(&p, &recipes).unwrap().missing["ore"], 2);
        p.expand_resources = false;
        p.goals[0].item_id = "resource".into();
        p.identities.push(Identity {
            id: "resource".into(),
            name: "Resource".into(),
            category: "Misc".into(),
        });
        assert_eq!(plan(&p, &recipes).unwrap().missing["resource"], 1);
        p.expand_resources = true;
        assert_eq!(plan(&p, &recipes).unwrap().missing["ore"], 2);
    }
    #[test]
    fn locks_ranks_cycles_batch_yields_and_reusable_blueprints() {
        let mut p = profile();
        p.inventory[0].locked = true;
        p.inventory[1].rank = 5;
        let recipes = BTreeMap::from([
            ("a".into(), recipe(&[("part", 1)])),
            ("b".into(), recipe(&[("part", 1)])),
            ("part".into(), recipe(&[("a", 1)])),
        ]);
        let r = plan(&p, &recipes).unwrap();
        assert!(r.goals.iter().any(|g| !g.issues.is_empty()));
        assert_eq!(r.reserved["part"], 0);
        p = profile();
        p.goals.truncate(1);
        p.goals[0].quantity = 5;
        p.inventory.clear();
        let mut a = recipe(&[("ore", 3)]);
        a.output = 2;
        a.ingredients.push(Ingredient {
            id: "part".into(),
            quantity: 1,
            consumed: false,
        });
        let r = plan(&p, &BTreeMap::from([("a".into(), a)])).unwrap();
        assert_eq!(r.missing["ore"], 9);
        assert_eq!(r.missing["part"], 1);
    }
}
