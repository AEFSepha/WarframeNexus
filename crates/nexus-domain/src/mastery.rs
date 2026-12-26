//! Manual mastery ledger. Rules reviewed 2026-12-17; see docs/mastery.md.
use crate::{
    catalog::CatalogItem,
    profile::{Identity, Profile},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasteryData {
    pub passed_rank: u32,
    pub extra_xp: u64,
    pub records: Vec<MasteryRecord>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasteryRecord {
    pub item_id: String,
    pub rank: u32,
    pub gilded: bool,
}
#[derive(Clone, Debug)]
pub struct MasteryItem {
    pub identity: Identity,
    pub category: String,
    pub name_en: String,
    pub max_rank: u32,
    pub per_rank: u64,
    pub gilding: bool,
    pub required_mr: u32,
    pub recipe: bool,
    pub active: bool,
    pub prime: bool,
    pub vaulted: Option<bool>,
    pub prime_part_ids: Vec<String>,
    pub prime_mission: crate::prime_vault::MissionEvidence,
}
impl MasteryItem {
    pub fn from_catalog(item: &CatalogItem, active: bool) -> Result<Option<Self>, String> {
        if item.data["masterable"].as_bool() != Some(true) {
            return Ok(None);
        }
        let kind = item.data["type"].as_str().unwrap_or("");
        let (category, per_rank) = match (item.category.as_str(), kind) {
            (_, "Necramech") => ("Necramechs", 200),
            ("Warframes", _) => ("Warframes", 200),
            ("Pets", _) => ("Pets", 200),
            ("Sentinels", _) => ("Sentinels", 200),
            ("Archwing", _) => ("Archwing", 200),
            (_, "K-Drive Component") => ("K-Drives", 200),
            (_, "Zaw Component") => ("Zaws", 100),
            (_, "Kitgun Component") => ("Kitguns", 100),
            (c, _)
                if [
                    "Primary",
                    "Secondary",
                    "Melee",
                    "SentinelWeapons",
                    "Arch-Gun",
                    "Arch-Melee",
                ]
                .contains(&c) =>
            {
                (c, 100)
            }
            _ => return Err(format!("{}: неизвестное правило XP", item.name)),
        };
        let max_rank = if kind == "Necramech" {
            40
        } else {
            item.data["maxLevelCap"].as_u64().unwrap_or(30)
        };
        if ![30, 40].contains(&max_rank) {
            return Err(format!("{}: неизвестный предел ранга", item.name));
        }
        let gilding = ["Zaw Component", "Kitgun Component"].contains(&kind)
            || (item.category == "Pets"
                && (item.id.contains("/MoaPets/")
                    || item.id.contains("/ZanukaPets/")
                    || item.id.contains("/CreaturePets/")));
        Ok(Some(Self {
            identity: Identity {
                id: item.id.clone(),
                name: if item.name_ru.is_empty() {
                    item.name.clone()
                } else {
                    item.name_ru.clone()
                },
                category: item.category.clone(),
            },
            category: category.into(),
            name_en: item.name.clone(),
            max_rank: max_rank as u32,
            per_rank,
            gilding,
            required_mr: item.data["masteryReq"]
                .as_u64()
                .unwrap_or(0)
                .min(u32::MAX as u64) as u32,
            recipe: item.data["components"]
                .as_array()
                .is_some_and(|c| !c.is_empty()),
            active,
            prime: crate::prime_vault::is_prime_equipment(item),
            vaulted: item.data["vaulted"].as_bool(),
            prime_part_ids: item.data["components"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| row["uniqueName"].as_str())
                .filter(|id| id.starts_with("/Lotus/Types/Recipes/"))
                .map(str::to_owned)
                .collect(),
            prime_mission: Default::default(),
        }))
    }
}
#[derive(Clone, Debug)]
pub struct MasteryEntry {
    pub item: MasteryItem,
    pub rank: u32,
    pub gilded: bool,
    pub earned: u64,
    pub remaining: u64,
    pub owned: bool,
    pub manual: bool,
}
#[derive(Clone, Debug, Default)]
pub struct CategoryProgress {
    pub total: usize,
    pub mastered: usize,
    pub earned: u64,
    pub maximum: u64,
}
#[derive(Clone, Debug, Default)]
pub struct MasteryReport {
    pub entries: Vec<MasteryEntry>,
    pub categories: BTreeMap<String, CategoryProgress>,
    pub earned: u64,
    pub maximum: u64,
    pub owned_remaining: u64,
    pub prime_relic_names: BTreeMap<String, String>,
    pub warnings: Vec<String>,
}
/// Rank 31 means Legendary 1. This is a threshold calculation, not test availability.
pub fn threshold(rank: u32) -> u64 {
    let r = u64::from(rank);
    if r <= 30 {
        2500 * r * r
    } else {
        2_250_000 + (r - 30) * 147_500
    }
}
pub fn rank_name(rank: u32) -> String {
    if rank <= 30 {
        format!("MR {rank}")
    } else {
        format!("Легендарный {}", rank - 30)
    }
}
pub fn report(profile: &Profile, items: Vec<MasteryItem>) -> MasteryReport {
    let mut result = MasteryReport::default();
    let mut inventory: BTreeMap<&str, (u32, bool, bool)> = BTreeMap::new();
    for i in &profile.inventory {
        let entry = inventory.entry(&i.item_id).or_default();
        entry.0 = entry.0.max(i.rank);
        entry.1 |= i.mastered;
        entry.2 |= i.quantity > 0 && i.build_status != "building";
    }
    let overrides: BTreeMap<_, _> = profile
        .mastery
        .iter()
        .flat_map(|m| &m.records)
        .map(|r| (r.item_id.as_str(), r))
        .collect();
    let mut seen = BTreeSet::new();
    for item in items {
        if !seen.insert(item.identity.id.clone()) {
            continue;
        }
        let (highest, mastered, owned) = inventory
            .get(item.identity.id.as_str())
            .copied()
            .unwrap_or_default();
        let custom = overrides.get(item.identity.id.as_str());
        let rank = custom
            .map_or(if mastered { item.max_rank } else { highest }, |r| r.rank)
            .min(item.max_rank);
        // A full mastered flag explicitly confirms all conditions, including gilding.
        // Partial inventory ranks on modular gear alone are not proof of gilding.
        let gilded = custom.map_or(!item.gilding || mastered, |r| !item.gilding || r.gilded);
        let earned = if gilded {
            u64::from(rank) * item.per_rank
        } else {
            0
        };
        let maximum = u64::from(item.max_rank) * item.per_rank;
        let c = result.categories.entry(item.category.clone()).or_default();
        c.total += 1;
        c.mastered += usize::from(earned == maximum);
        c.earned += earned;
        c.maximum += maximum;
        result.earned += earned;
        result.maximum += maximum;
        if owned {
            result.owned_remaining += maximum - earned;
        }
        result.entries.push(MasteryEntry {
            item,
            rank,
            gilded,
            earned,
            remaining: maximum - earned,
            owned,
            manual: custom.is_some(),
        });
    }
    for id in overrides.keys().filter(|id| !seen.contains(**id)) {
        result
            .warnings
            .push(format!("Ручная запись вне поддержанного каталога: {id}"));
    }
    result.entries.sort_by(|a, b| {
        b.owned
            .cmp(&a.owned)
            .then(b.remaining.cmp(&a.remaining))
            .then(a.item.identity.name.cmp(&b.item.identity.name))
    });
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Owned;
    fn item(id: &str, category: &str, kind: &str) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: id.into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"masterable":true,"type":kind}),
        }
    }
    #[test]
    fn types_caps_and_exclusions() {
        for (c, k, maximum) in [
            ("Warframes", "Warframe", 6000),
            ("Warframes", "Necramech", 8000),
            ("Primary", "Rifle", 3000),
            ("SentinelWeapons", "Companion Weapon", 3000),
            ("Misc", "K-Drive Component", 6000),
            ("Misc", "Kitgun Component", 3000),
        ] {
            let rule = MasteryItem::from_catalog(&item("id", c, k), true)
                .unwrap()
                .unwrap();
            assert_eq!(u64::from(rule.max_rank) * rule.per_rank, maximum);
        }
        let mut weapon = item("kuva", "Primary", "Bow");
        weapon.data["maxLevelCap"] = 40.into();
        assert_eq!(
            MasteryItem::from_catalog(&weapon, true)
                .unwrap()
                .unwrap()
                .max_rank,
            40
        );
        weapon.data["masterable"] = false.into();
        assert!(MasteryItem::from_catalog(&weapon, true).unwrap().is_none());
        assert!(MasteryItem::from_catalog(&item("?", "Unknown", "?"), true).is_err());
        weapon.data["masterable"] = true.into();
        weapon.data["maxLevelCap"] = 50.into();
        assert!(MasteryItem::from_catalog(&weapon, true).is_err());
    }
    #[test]
    fn duplicate_copies_reset_and_sold_history_do_not_double_count() {
        let mut p = Profile {
            inventory: vec![
                Owned {
                    item_id: "a".into(),
                    rank: 30,
                    quantity: 0,
                    ..Default::default()
                },
                Owned {
                    item_id: "a".into(),
                    rank: 5,
                    quantity: 99,
                    ..Default::default()
                },
                Owned {
                    item_id: "b".into(),
                    rank: 0,
                    mastered: true,
                    quantity: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let a = MasteryItem::from_catalog(&item("a", "Primary", "Rifle"), true)
            .unwrap()
            .unwrap();
        let b = MasteryItem::from_catalog(&item("b", "Warframes", "Warframe"), true)
            .unwrap()
            .unwrap();
        let r = report(&p, vec![a.clone(), a, b]);
        assert_eq!(r.earned, 9000);
        assert_eq!(r.entries.len(), 2);
        p.mastery = Some(MasteryData {
            records: vec![MasteryRecord {
                item_id: "a".into(),
                rank: 0,
                gilded: false,
            }],
            ..Default::default()
        });
        let a = MasteryItem::from_catalog(&item("a", "Primary", "Rifle"), true)
            .unwrap()
            .unwrap();
        let r = report(&p, vec![a]);
        assert_eq!(r.earned, 0);
        assert_eq!(r.owned_remaining, 3000);
    }
    #[test]
    fn gilding_and_threshold_boundaries() {
        let mut p = Profile::default();
        p.inventory.push(Owned {
            item_id: "kit".into(),
            rank: 30,
            ..Default::default()
        });
        let kit = MasteryItem::from_catalog(&item("kit", "Misc", "Kitgun Component"), true)
            .unwrap()
            .unwrap();
        assert_eq!(report(&p, vec![kit.clone()]).earned, 0);
        p.mastery = Some(MasteryData {
            records: vec![MasteryRecord {
                item_id: "kit".into(),
                rank: 12,
                gilded: true,
            }],
            ..Default::default()
        });
        assert_eq!(report(&p, vec![kit.clone()]).earned, 1200);
        p.mastery = None;
        p.inventory[0].mastered = true;
        assert_eq!(report(&p, vec![kit]).earned, 3000);
        assert_eq!(
            (
                threshold(0),
                threshold(1),
                threshold(30),
                threshold(31),
                threshold(32)
            ),
            (0, 2500, 2_250_000, 2_397_500, 2_545_000)
        );
    }
}
