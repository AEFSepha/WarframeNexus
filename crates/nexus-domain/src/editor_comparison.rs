//! Read-only comparison of saved configurations using the same stat engine as the editor.
use crate::editor::{self, Draft, Stats};
use serde_json::Value;

pub const LIMIT: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub id: String,
    pub revision: u64,
    pub index: usize,
}

impl Key {
    pub fn from_draft(draft: &Draft, index: usize) -> Self {
        Self {
            id: draft.id.clone(),
            revision: draft.revision,
            index,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub key: Key,
    pub title: String,
    pub label: String,
    pub item: crate::catalog::CatalogItem,
    pub attack: u64,
    pub rules: String,
    pub base: Stats,
    pub result: Stats,
    pub capacity: editor::Capacity,
    scenario: Value,
    conditions: Value,
    active_helminth: Value,
    shard_progress: Vec<Value>,
}

impl Snapshot {
    fn from_saved(draft: &Draft, index: usize) -> Result<Self, AddError> {
        if draft.revision == 0 {
            return Err(AddError::NotSaved);
        }
        if editor::category(&draft.item) == "unsupported" {
            return Err(AddError::Unsupported);
        }
        let c = draft
            .configs
            .get(index)
            .filter(|c| c.is_object())
            .ok_or(AddError::NotSaved)?;
        let attack = c["attack"].as_u64().unwrap_or(0);
        if let Some(attacks) = draft.item.data["attacks"].as_array()
            && !attacks.is_empty()
            && usize::try_from(attack).map_or(true, |index| index >= attacks.len())
        {
            return Err(AddError::Unsupported);
        }
        let mut bare = editor::new_config(&draft.item);
        bare["attack"] = attack.into();
        bare["equipmentRank"] = c["equipmentRank"].clone();
        let h = &c[crate::editor_upgrades::helminth_key(&draft.item)];
        let active_helminth = if h["active"] == true {
            h.clone()
        } else {
            Value::Null
        };
        let shard_progress = if crate::editor_upgrades::supports_shards(&draft.item) {
            c["shards"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| {
                    matches!(s["effect"].as_str(), Some("heat_crit" | "blast_health"))
                        && s["progress"].as_f64().is_some_and(|p| p > 0.)
                })
                .map(|s| serde_json::json!({"effect": s["effect"], "progress": s["progress"]}))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Self {
            key: Key::from_draft(draft, index),
            title: draft.title.clone(),
            label: c["label"]
                .as_str()
                .filter(|label| !label.is_empty())
                .unwrap_or("—")
                .to_owned(),
            item: draft.item.clone(),
            attack,
            rules: draft.rules.clone(),
            base: editor::stats(&draft.item, &bare),
            result: editor::stats(&draft.item, c),
            capacity: editor::capacity(&draft.item, c),
            scenario: c["scenario"].clone(),
            conditions: c["conditions"].clone(),
            active_helminth,
            shard_progress,
        })
    }

    /// Comparable conditional settings, not necessarily comparable performance in game.
    /// Differences in active effects and stacks are expected, but must be visible to the user.
    pub fn same_conditions(&self, other: &Self) -> bool {
        self.scenario == other.scenario
            && self.conditions == other.conditions
            && self.active_helminth == other.active_helminth
            && self.shard_progress == other.shard_progress
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddError {
    Full,
    NotSaved,
    Unsupported,
    DifferentItem,
    DifferentAttack,
    DifferentSource,
}

#[derive(Default)]
pub struct Selection(Vec<Snapshot>);

impl Selection {
    pub fn items(&self) -> &[Snapshot] {
        &self.0
    }
    pub fn contains(&self, key: &Key) -> bool {
        self.0.iter().any(|s| &s.key == key)
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn remove(&mut self, key: &Key) {
        self.0.retain(|s| &s.key != key);
    }
    pub fn baseline(&mut self, key: &Key) {
        if let Some(i) = self.0.iter().position(|s| &s.key == key) {
            let item = self.0.remove(i);
            self.0.insert(0, item);
        }
    }
    /// Changes to a saved revision or deletion remove its snapshots rather than silently
    /// showing stale data for a different configuration occupying the same index.
    pub fn retain_saved(&mut self, drafts: &[Draft]) {
        self.0.retain(|s| {
            drafts.iter().any(|d| {
                d.id == s.key.id && d.revision == s.key.revision && s.key.index < d.configs.len()
            })
        });
    }
    pub fn toggle(&mut self, draft: &Draft, index: usize) -> Result<(), AddError> {
        let key = Key::from_draft(draft, index);
        if self.contains(&key) {
            self.remove(&key);
            return Ok(());
        }
        if self.0.len() >= LIMIT {
            return Err(AddError::Full);
        }
        let candidate = Snapshot::from_saved(draft, index)?;
        if let Some(first) = self.0.first() {
            if first.item.id != candidate.item.id || first.item.category != candidate.item.category
            {
                return Err(AddError::DifferentItem);
            }
            if first.attack != candidate.attack {
                return Err(AddError::DifferentAttack);
            }
            if first.item.data != candidate.item.data {
                return Err(AddError::DifferentSource);
            }
        }
        self.0.push(candidate);
        Ok(())
    }
}

/// Stable numeric keys for supported core stats; all other effects are exposed via
/// the editor's applied/unsupported diagnostics rather than ranking unlike effects.
pub const METRICS: &[(&str, &str, &str)] = &[
    ("Здоровье", "Health", ""),
    ("Щиты", "Shields", ""),
    ("Броня", "Armor", ""),
    ("Энергия", "Energy", ""),
    ("Скорость", "Sprint speed", ""),
    ("Сила", "Ability strength", "%"),
    ("Длительность", "Ability duration", "%"),
    ("Радиус", "Ability range", "%"),
    ("Эффективность", "Ability efficiency", "%"),
    ("Регенерация здоровья", "Health regeneration", "/с"),
    ("Урон / снаряд", "Damage per projectile", ""),
    ("Критический шанс", "Critical chance", "%"),
    ("Крит. множитель", "Critical multiplier", "×"),
    ("Шанс статуса", "Status chance", "%"),
    ("Темп атак", "Attack rate", "/с"),
    ("Мультивыстрел · множитель", "Multishot multiplier", "×"),
    ("Магазин", "Magazine", ""),
    ("Перезарядка", "Reload time", "с"),
    ("Условный burst DPS", "Conditional burst DPS", ""),
    ("Бонус приближения", "Zoom bonus", "%"),
    ("Бонус отдачи", "Recoil bonus", "%"),
    ("Бонус длительности статуса", "Status duration bonus", "%"),
    ("Бонус скорости снаряда", "Projectile speed bonus", "%"),
    ("Бонус скорости паркура", "Parkour speed bonus", "%"),
    ("Бонус урона статусов", "Status damage bonus", "%"),
];

#[derive(Debug)]
pub struct Row {
    pub label: &'static str,
    pub english: &'static str,
    pub unit: &'static str,
    pub baseline: Option<f64>,
    pub values: Vec<Option<f64>>,
}

fn find(stats: &Stats, label: &str, unit: &str) -> Option<f64> {
    // The existing engine warns if a damage table is missing; its arithmetic zero
    // must not be presented as a verified zero-damage weapon or DPS result.
    if matches!(label, "Урон / снаряд" | "Условный burst DPS")
        && stats
            .warnings
            .iter()
            .any(|w| w == "Нет таблицы урона выбранного режима")
    {
        return None;
    }
    let mut found = stats
        .values
        .iter()
        .filter(|(k, _, u)| k == label && u == unit);
    let (_, n, _) = found.next()?;
    // No ambiguous duplicate values, infinities or invented zeros for missing data.
    (n.is_finite() && found.next().is_none()).then_some(*n)
}

pub fn rows(items: &[Snapshot], differences_only: bool) -> Vec<Row> {
    let Some(first) = items.first() else {
        return Vec::new();
    };
    METRICS
        .iter()
        .filter_map(|&(label, english, unit)| {
            let baseline = find(&first.base, label, unit);
            let values = items
                .iter()
                .map(|s| find(&s.result, label, unit))
                .collect::<Vec<_>>();
            if baseline.is_none() && values.iter().all(Option::is_none) {
                return None;
            }
            let unequal = values.windows(2).any(|w| match (w[0], w[1]) {
                (Some(a), Some(b)) => (a - b).abs() >= 0.0001,
                (None, None) => false,
                _ => true,
            });
            if differences_only && !unequal {
                return None;
            }
            Some(Row {
                label,
                english,
                unit,
                baseline,
                values,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn draft(id: &str, item_id: &str, category: &str, data: Value) -> Draft {
        let item = crate::catalog::CatalogItem {
            id: item_id.into(),
            name: "Fixture".into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        };
        let config = editor::new_config(&item);
        Draft {
            id: id.into(),
            revision: 1,
            title: "Saved fixture".into(),
            item,
            category: category.into(),
            configs: vec![config.clone(), config],
            rules: editor::RULES.into(),
        }
    }

    #[test]
    fn real_modded_values_and_bare_stats_are_read_only() {
        let mut d = draft("a", "same", "Warframes", json!({"health":370,"power":150}));
        d.configs[1]["slots"]["normal-0"] = json!({"rank":0,"mod":{"uniqueName":"Vitality","name":"Vitality","compatName":"WARFRAME","type":"Warframe Mod","polarity":"vazarin","baseDrain":1,"fusionLimit":0,"levelStats":[{"stats":["+100% Health"]}]}});
        let before = d.configs.clone();
        let mut selection = Selection::default();
        selection.toggle(&d, 0).unwrap();
        selection.toggle(&d, 1).unwrap();
        let rows = rows(selection.items(), true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "Здоровье");
        assert_eq!(rows[0].baseline, Some(370.));
        assert_eq!(rows[0].values, vec![Some(370.), Some(740.)]);
        assert_eq!(d.configs, before);
        selection.baseline(&Key::from_draft(&d, 1));
        assert_eq!(selection.items()[0].key.index, 1);
        d.revision += 1;
        selection.retain_saved(&[d]);
        assert!(selection.items().is_empty());
    }

    #[test]
    fn rejects_different_equipment_attack_sources_and_unsaved() {
        let mut a = draft(
            "a",
            "gun",
            "Primary",
            json!({"attacks":[{"damage":{"impact":10}},{"damage":{"impact":20}}]}),
        );
        a.configs[1]["attack"] = 1.into();
        let mut selection = Selection::default();
        selection.toggle(&a, 0).unwrap();
        assert_eq!(selection.toggle(&a, 1), Err(AddError::DifferentAttack));
        let other = draft("b", "other", "Primary", json!({}));
        assert_eq!(selection.toggle(&other, 0), Err(AddError::DifferentItem));
        let mut changed = a.clone();
        changed.id = "c".into();
        changed.item.data["attack"] = 12.into();
        assert_eq!(
            selection.toggle(&changed, 0),
            Err(AddError::DifferentSource)
        );
        changed.revision = 0;
        assert_eq!(selection.toggle(&changed, 0), Err(AddError::NotSaved));
    }

    #[test]
    fn manually_activated_upgrades_are_distinct_contexts() {
        let mut d = draft("a", "frame", "Warframes", json!({"health":370}));
        d.configs[0]["helminth"] = crate::editor_upgrades::helminth("roar");
        d.configs[1]["helminth"] = d.configs[0]["helminth"].clone();
        d.configs[1]["helminth"]["active"] = true.into();
        let mut s = Selection::default();
        s.toggle(&d, 0).unwrap();
        s.toggle(&d, 1).unwrap();
        assert!(!s.items()[0].same_conditions(&s.items()[1]));
        s.clear();
        d.configs[0]["helminth"] = d.configs[1]["helminth"].clone();
        d.configs[0]["shards"] = json!([crate::editor_upgrades::shard("topaz", "blast_health")]);
        d.configs[1]["shards"] = d.configs[0]["shards"].clone();
        d.configs[1]["shards"][0]["progress"] = 50.into();
        s.toggle(&d, 0).unwrap();
        s.toggle(&d, 1).unwrap();
        assert!(!s.items()[0].same_conditions(&s.items()[1]));
    }

    #[test]
    fn missing_damage_is_not_a_verified_zero_and_conditions_are_distinct() {
        let mut d = draft(
            "a",
            "gun",
            "Primary",
            json!({"criticalChance":0.2,"criticalMultiplier":2,"fireRate":5}),
        );
        d.configs[1]["scenario"]["aiming"] = true.into();
        let mut s = Selection::default();
        s.toggle(&d, 0).unwrap();
        s.toggle(&d, 1).unwrap();
        assert!(!s.items()[0].same_conditions(&s.items()[1]));
        assert!(
            !rows(s.items(), false)
                .iter()
                .any(|r| matches!(r.label, "Урон / снаряд" | "Условный burst DPS"))
        );
        assert!(
            s.items()[0]
                .result
                .warnings
                .iter()
                .any(|w| w.contains("Нет таблицы урона"))
        );
    }
}
