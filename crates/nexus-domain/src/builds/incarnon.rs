//! Incarnon evolution presentation and exact saved-choice validation.
//! Reference data: Arsenyx, MIT, commit 521b47ba01157102c7cb876eb0f5956fb265dc45.
//! The map is keyed by exact public catalogue uniqueName; descriptions are not
//! applied to damage calculations and may differ from future game patches.
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
struct Catalog {
    items: BTreeMap<String, Item>,
    evolutions: BTreeMap<String, Evolution>,
}
#[derive(Deserialize)]
struct Item {
    base: String,
    name: String,
}
#[derive(Deserialize)]
pub struct Evolution {
    pub source: String,
    pub tiers: Vec<Tier>,
}
#[derive(Deserialize)]
pub struct Tier {
    pub tier: u8,
    pub perks: Vec<Perk>,
}
#[derive(Deserialize)]
pub struct Perk {
    pub name: String,
    pub description: String,
    #[serde(default)]
    variants: BTreeMap<String, String>,
}
impl Perk {
    pub fn description_for(&self, equipment_name: &str) -> &str {
        self.variants
            .get(equipment_name)
            .unwrap_or(&self.description)
    }
}

pub struct Tree {
    pub equipment_name: &'static str,
    pub evolution: &'static Evolution,
}
impl Tree {
    pub fn tier(&self, tier: u8) -> Option<&'static Tier> {
        self.evolution.tiers.iter().find(|t| t.tier == tier)
    }
}
fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("incarnon_catalog.json"))
            .expect("checked bundled Incarnon data")
    })
}
pub fn tree(item_id: &str) -> Option<Tree> {
    let c = catalog();
    let item = c.items.get(item_id)?;
    Some(Tree {
        equipment_name: &item.name,
        evolution: c.evolutions.get(&item.base)?,
    })
}
pub fn enabled(config: &Value) -> bool {
    config["incarnonEnabled"] == true
}
/// Keep holes: an Arsenyx array index is tier-1, not a compact list of perks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice<'a> {
    Missing,
    Named(&'a str),
    Unsupported,
}
pub fn choice(config: &Value, tier: u8) -> Choice<'_> {
    let Some(index) = tier.checked_sub(1) else {
        return Choice::Unsupported;
    };
    match config.get("incarnonPerks") {
        None | Some(Value::Null) => Choice::Missing,
        Some(Value::Array(values)) => match values.get(index as usize) {
            None | Some(Value::Null) => Choice::Missing,
            Some(Value::String(name)) if !name.trim().is_empty() => Choice::Named(name),
            _ => Choice::Unsupported,
        },
        Some(_) => Choice::Unsupported,
    }
}
/// Change one exact supported local choice only. Fixed transformation tier has
/// no choice; unknown or malformed imported payloads are never silently rewritten.
pub fn set_choice(
    item_id: &str,
    config: &mut Value,
    tier: u8,
    name: Option<&str>,
) -> Result<(), String> {
    let tree = tree(item_id).ok_or("Incarnon equipment not in reference catalogue")?;
    let row = tree
        .tier(tier)
        .filter(|r| r.perks.len() > 1)
        .ok_or("Incarnon tier has no supported choice")?;
    if !enabled(config) || !config.is_object() {
        return Err("Incarnon is not enabled for this configuration".into());
    }
    if name.is_some_and(|name| !row.perks.iter().any(|p| p.name == name)) {
        return Err("Unknown Incarnon choice for this tier".into());
    }
    let mut values = match config.get("incarnonPerks") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(values)) => values.clone(),
        Some(_) => return Err("Imported Incarnon choices have an unsupported format".into()),
    };
    let index = (tier - 1) as usize;
    if values.len() <= index {
        values.resize(index + 1, Value::Null);
    }
    values[index] = name.map_or(Value::Null, |v| Value::String(v.to_owned()));
    config["incarnonPerks"] = Value::Array(values);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const TORID: &str = "/Lotus/Weapons/ClanTech/Bio/BioWeapon";
    const LAETUM: &str = "/Lotus/Weapons/Tenno/Zariman/Pistols/HeavyPistol/ZarimanHeavyPistol";
    #[test]
    fn actual_four_and_five_tier_trees_match_author_indices() {
        let t = tree(TORID).unwrap();
        let l = tree(LAETUM).unwrap();
        assert_eq!(t.evolution.tiers.len(), 4);
        assert_eq!(l.evolution.tiers.len(), 5);
        let config = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Final Fusillade","Swift Deliverance","Survivor's Edge"]});
        assert_eq!(choice(&config, 1), Choice::Missing);
        assert_eq!(choice(&config, 2), Choice::Named("Final Fusillade"));
        assert_eq!(choice(&config, 4), Choice::Named("Survivor's Edge"));
        assert!(
            t.tier(2)
                .unwrap()
                .perks
                .iter()
                .any(|p| p.name == "Final Fusillade")
        );
        assert!(t.tier(5).is_none());
        assert!(tree("Torid").is_none());
    }
    #[test]
    fn choosing_exact_perk_preserves_other_indices_and_blocks_bad_changes() {
        let mut c = json!({"incarnonEnabled":true, "incarnonPerks":[null,"Final Fusillade",null,"Survivor's Edge"],"other":1});
        set_choice(TORID, &mut c, 3, Some("Swift Deliverance")).unwrap();
        assert_eq!(choice(&c, 3), Choice::Named("Swift Deliverance"));
        assert_eq!(choice(&c, 4), Choice::Named("Survivor's Edge"));
        assert_eq!(c["other"], 1);
        let unchanged = c.clone();
        assert!(set_choice(TORID, &mut c, 2, Some("Swift Deliverance")).is_err());
        assert!(set_choice(TORID, &mut c, 1, Some("Incarnon Form")).is_err());
        assert_eq!(unchanged, c);
        set_choice(TORID, &mut c, 2, None).unwrap();
        assert_eq!(choice(&c, 2), Choice::Missing);
        c["incarnonPerks"] = true.into();
        assert!(set_choice(TORID, &mut c, 2, None).is_err());
        assert_eq!(choice(&c, 2), Choice::Unsupported);
    }
    #[test]
    fn visual_choices_do_not_change_editor_math() {
        let item = crate::catalog::CatalogItem {
            id: TORID.into(),
            name: "Torid".into(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"damage":{"toxin":10},"criticalChance":0.2,"criticalMultiplier":2,"fireRate":5}),
        };
        let mut c = crate::editor::new_config(&item);
        let before = crate::editor::stats(&item, &c);
        c["incarnonEnabled"] = true.into();
        set_choice(TORID, &mut c, 2, Some("Final Fusillade")).unwrap();
        let after = crate::editor::stats(&item, &c);
        assert_eq!(before.values, after.values);
        assert_eq!(before.damage, after.damage);
        assert!(
            after
                .warnings
                .iter()
                .any(|w| w == "Эволюции Инкарнона не участвуют в расчёте характеристик")
        );
    }

    #[test]
    fn all_exact_catalogue_ids_and_tier_orders_are_valid() {
        let catalogue = catalog();
        assert_eq!(catalogue.evolutions.len(), 53);
        assert_eq!(catalogue.items.len(), 97);
        for (id, item) in &catalogue.items {
            assert!(id.starts_with("/Lotus/"));
            assert_ne!(item.name, "Dex Furis");
            let t = tree(id).unwrap();
            assert!((4..=5).contains(&t.evolution.tiers.len()));
            assert_eq!(t.tier(1).unwrap().perks.len(), 1);
            for (index, tier) in t.evolution.tiers.iter().enumerate() {
                assert_eq!(tier.tier as usize, index + 1);
                assert!(!tier.perks.is_empty());
                assert!(
                    tier.perks
                        .iter()
                        .all(|p| !p.name.is_empty()
                            && !p.description_for(t.equipment_name).is_empty())
                );
            }
        }
    }
}
