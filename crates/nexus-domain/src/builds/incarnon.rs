//! Incarnon evolution presentation and exact saved-choice validation.
//! Reference data: Arsenyx, MIT, commit 521b47ba01157102c7cb876eb0f5956fb265dc45.
//! The map is keyed by exact public catalogue uniqueName. The static resolver
//! applies supported unambiguous rank-independent attack-mode effects; other
//! mechanics are reported explicitly and not assumed active.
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
            // Exact uniqueName already selected the item; the exported catalog
            // spells seven MK1 variants as Mk1 while the reference uses MK1.
            // Case-only comparison is safe here; no fuzzy cross-variant lookup.
            .or_else(|| {
                self.variants
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(equipment_name))
                    .map(|(_, description)| description)
            })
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

/// Base additions are applied before percentage mods. Relative effects share the
/// corresponding ordinary mod pool; absolute replacement values are separate.
/// Alternate-form damage and capacity require separate verified interpretation.
#[derive(Default, Debug)]
pub struct IncarnonEffects {
    pub base_damage: f64,
    pub base: BTreeMap<String, f64>,
    pub relative: BTreeMap<String, f64>,
    pub absolute: BTreeMap<String, f64>,
    /// A gated base critical multiplier addition, based on the final critical chance.
    pub threshold_critical_damage: Option<(f64, f64)>,
    pub mechanics: Vec<String>,
    /// Expected additional multiplier on non-critical hits only (not per-hit damage).
    pub noncritical_expected_bonus: f64,
    pub applied: Vec<String>,
    pub warnings: Vec<String>,
}

/// The descriptions are from the pinned Arsenyx export above, not translated
/// text or names guessed from a different weapon. Only parse complete clauses in
/// this closed grammar. In particular never take a number out of an "On",
/// "With", stack, or alternate attack clause and assume it is permanent.
fn static_clause(clause: &str, name: &str, out: &mut IncarnonEffects) -> bool {
    let mut clause = clause.trim().trim_end_matches('.');
    let qualifier = format!(" ({name})");
    let stripped = clause
        .replace(&qualifier, "")
        .replace(&qualifier.replace("Mk1-", "MK1-"), "");
    clause = stripped.trim();
    for suffix in [
        " (permanent)",
        " (does not affect Incarnon Form)",
        " (untransformed only)",
    ] {
        clause = clause.strip_suffix(suffix).unwrap_or(clause);
    }
    let replacement = [
        ("Increase Base Ammo Capacity to ", "Ammo Maximum", false),
        ("Increase Ammo Capacity to ", "Ammo Maximum", false),
        (
            "Base Heavy Attack Efficiency set to ",
            "Heavy Attack Efficiency",
            true,
        ),
        (
            "Heavy Attack Efficiency set at ",
            "Heavy Attack Efficiency",
            true,
        ),
    ];
    for (prefix, key, percent) in replacement {
        if let Some(tail) = clause.strip_prefix(prefix) {
            let tail = if percent {
                tail.strip_suffix('%').unwrap_or("")
            } else {
                tail
            };
            if let Ok(n) = tail.parse::<f64>()
                && n.is_finite()
                && n >= 0.
            {
                out.absolute
                    .insert(key.into(), if percent { n / 100. } else { n });
                return true;
            }
        }
    }
    let Some((number, field)) = clause.split_once(' ') else {
        return false;
    };
    if !(number.starts_with('+') || number.starts_with('-')) {
        return false;
    }
    let (number, unit) = if let Some(n) = number.strip_suffix('%') {
        (n, "%")
    } else if let Some(n) = number.strip_suffix('x') {
        (n, "x")
    } else if let Some(n) = number.strip_suffix('s') {
        (n, "s")
    } else {
        (number, "")
    };
    let Ok(value) = number.parse::<f64>() else {
        return false;
    };
    if !value.is_finite() {
        return false;
    }
    if unit.is_empty() && matches!(field, "Base Damage" | "Base Damage per pellet") {
        out.base_damage += value;
        return true;
    }
    let stat = match (unit, field) {
        ("%", "Base Critical Chance") => Some(("Critical Chance", true, value / 100.)),
        ("%", "Base Status Chance" | "Base Status Chance per projectile") => {
            Some(("Status Chance", true, value / 100.))
        }
        ("x", "Base Critical Damage Multiplier" | "Critical Damage Multiplier") => {
            Some(("Critical Damage", true, value))
        }
        ("", "Base Magazine Capacity" | "Magazine Capacity") => {
            Some(("Magazine Capacity", true, value))
        }
        ("", "Base Ammo Maximum" | "Base Ammo Capacity") => Some(("Ammo Maximum", true, value)),
        ("", "Range" | "Punch Through" | "Initial Combo" | "Base Multishot" | "Multishot") => {
            Some((
                if field == "Base Multishot" {
                    "Multishot"
                } else {
                    field
                },
                true,
                value,
            ))
        }
        ("s", "Combo Duration") => Some(("Combo Duration", true, value)),
        (
            "%",
            "Fire Rate"
            | "Attack Speed"
            | "Reload Speed"
            | "Projectile Speed"
            | "Accuracy"
            | "Weapon Recoil"
            | "Recoil"
            | "Status Duration"
            | "Headshot Damage"
            | "Magazine Capacity"
            | "Multishot"
            | "Slam Radius"
            | "Heavy Attack Wind Up Speed"
            | "Heavy Attack Efficiency"
            | "Finisher Damage"
            | "Sprint Speed"
            | "Movement Speed"
            | "Parkour Velocity"
            | "Zoom"
            | "Slide",
        ) => Some((
            if field == "Recoil" {
                "Weapon Recoil"
            } else {
                field
            },
            false,
            value / 100.,
        )),
        _ => None,
    };
    if let Some((key, base, n)) = stat {
        *if base {
            out.base.entry(key.into()).or_default()
        } else {
            out.relative.entry(key.into()).or_default()
        } += n;
        true
    } else {
        false
    }
}

/// Resolve chosen perks by exact equipment ID and tier. Every selected perk is
/// either represented in the result or accompanied by a clear coverage warning.
/// Base damage is per projectile, consistent with the normal attack catalogue.
/// The caller distributes it proportionally over innate damage types before
/// modded damage and elemental effects. Alternate-form crit/status bonuses are
/// applied when the base effect is shared, with explicit transformed values
/// from the reference descriptions taking precedence.
pub fn resolve(item: &crate::catalog::CatalogItem, config: &Value) -> IncarnonEffects {
    let mut out = IncarnonEffects::default();
    if !enabled(config) {
        return out;
    }
    let Some(tree) = tree(&item.id) else {
        out.warnings
            .push("Инкарнон: нет проверенного дерева эволюций для этого ID".into());
        return out;
    };
    let attack = config["attack"].as_u64().unwrap_or(0) as usize;
    let transformed = attack != 0
        && item.data["attacks"][attack]["name"]
            .as_str()
            .is_some_and(|name| {
                matches!(name, "Incarnon Form" | "Incarnon Form AoE")
                    || (tree.equipment_name == "Laetum" && name == "Auto Radial Attack")
            });
    if attack != 0 && !transformed {
        out.warnings.push(
            "Инкарнон: бонусы выбранных эволюций для этой дополнительной атаки пока не рассчитаны"
                .into(),
        );
        return out;
    }
    for tier in tree.evolution.tiers.iter().skip(1) {
        let perk = match choice(config, tier.tier) {
            Choice::Missing => continue,
            Choice::Named(name) => tier.perks.iter().find(|p| p.name == name),
            Choice::Unsupported => None,
        };
        let Some(perk) = perk else {
            out.warnings
                .push(format!("Инкарнон {}: неизвестная эволюция", tier.tier));
            continue;
        };
        let description = perk.description_for(tree.equipment_name);
        // DE U31.6 confirms Laetum's chance/value; 35.5.8 confirms the same
        // named perks for Phenmor and Felarx. Require those exact weapon IDs,
        // tier and pinned reference description (not a substring guess).
        // https://www.warframe.com/en/patch-notes/pc/31-6-0
        // https://www.warframe.com/en/patch-notes/pc/35-5-8
        // 50% probability × +2000% damage = +10 expected multiplier, only on
        // non-critical hits; the editor exposes this separately from hit damage.
        if matches!(
            (tree.equipment_name, perk.name.as_str()),
            ("Laetum" | "Phenmor", "Devouring Attrition") | ("Felarx", "Devastating Attrition")
        ) && tier.tier == 5
            && description == "50% chance to deal +2000% Damage on non-critical hits."
        {
            out.noncritical_expected_bonus += 10.;
            out.applied.push(format!(
                "Инкарнон {}: {} (ожидаемый урон при некритических попаданиях)",
                tier.tier, perk.name
            ));
            continue;
        }
        // DE U34.0 fixed Braton Prelude of Might erroneously triggering at
        // >=50% Critical Chance. The exact variant-specific base additions and
        // Furis 40% threshold come from the pinned descriptions. Evaluate the
        // condition against modded chance later in editor::stats, never against
        // the unmodded chance or force it permanently on.
        // https://www.warframe.com/en/patch-notes/pc/34-0-0
        if perk.name == "Prelude of Might"
            && tier.tier == 4
            && matches!(
                tree.equipment_name,
                "Braton" | "Braton Prime" | "Braton Vandal" | "Mk1-Braton" | "Furis" | "Mk1-Furis"
            )
        {
            let description = description.trim_end_matches('.');
            let qualifier = format!(" ({})", tree.equipment_name.replace("Mk1-", "MK1-"));
            let description = description.strip_suffix(&qualifier).unwrap_or(description);
            if let Some((threshold, bonus)) = description
                .strip_prefix("With Critical Chance below ")
                .and_then(|line| line.split_once("%: +"))
                && let (Ok(threshold), Some(bonus)) = (
                    threshold.parse::<f64>(),
                    bonus.strip_suffix("x Base Critical Damage Multiplier"),
                )
                && let Ok(bonus) = bonus.parse::<f64>()
                && matches!(threshold, 40. | 50.)
                && bonus.is_finite()
                && bonus > 0.
            {
                out.threshold_critical_damage = Some((threshold / 100., bonus));
                continue;
            }
        }
        let mut partial = IncarnonEffects::default();
        let previous_mechanics = out.mechanics.len();
        let mut applied = false;
        let mut incomplete = false;
        // Sentence boundaries preserve decimal numbers. Once a condition begins
        // in a sentence, commas/and may connect further conditional clauses.
        for sentence in description.split(". ") {
            let sentence = sentence.trim().trim_end_matches('.');
            // DE 33.6 confirms Furis Haven Foray's Overshield damage gate;
            // the same exact gate in other pinned descriptions is handled via
            // the editor's existing overshields scenario, not permanent.
            // https://www.warframe.com/en/patch-notes/pc/33-6-0
            let gated = sentence
                .strip_prefix("With Overshields: ")
                .filter(|clause| {
                    clause.ends_with(" additional Base Damage")
                        || clause.ends_with("% Heavy Attack Efficiency")
                });
            let normalized;
            let sentence = if let Some(clause) = gated {
                normalized = clause.replace(" additional Base Damage", " Base Damage");
                if config["scenario"]["overshields"] == true {
                    out.mechanics.push(format!(
                        "Инкарнон · {}: условие сверхщитов включено",
                        perk.name
                    ));
                    normalized.as_str()
                } else {
                    out.mechanics.push(format!(
                        "Инкарнон · {}: бонус сверхщитов неактивен",
                        perk.name
                    ));
                    continue;
                }
            } else {
                sentence
            };
            if !sentence.starts_with(['+', '-'])
                && !sentence.starts_with("Increase ")
                && !sentence.starts_with("Base Heavy Attack Efficiency")
                && !sentence.starts_with("Heavy Attack Efficiency set")
            {
                incomplete = true;
                continue;
            }
            // Aiming is already an explicit scenario switch in the shared build
            // editor. Its suffix scopes the entire clause, not other perks.
            let sentence = if let Some(aimed) = sentence.strip_suffix(" while aiming") {
                if config["scenario"]["aiming"] == true {
                    aimed
                } else {
                    out.mechanics.push(format!(
                        "Инкарнон · {}: бонус прицеливания неактивен",
                        perk.name
                    ));
                    continue;
                }
            } else {
                sentence
            };
            // Avoid losing qualifiers that scope the entire sentence.
            if sentence.contains(" on ")
                || sentence.contains(" while ")
                || sentence.contains(" based on ")
                || sentence.contains(" if ")
                || sentence.contains(" when ")
                || sentence.contains(" per enemy ")
                || sentence.contains(" per Melee ")
                || sentence.contains(" on targets ")
                || sentence.contains(" during ")
                || sentence.contains("stacking")
                || sentence.contains(" per Status ")
                || sentence.contains(" from Capacity")
            {
                // A first fully delimited unconditional clause remains valid.
                incomplete = true;
                continue;
            }
            let parts = sentence
                .replace(" and ", ", ")
                .replace("; ", ", ")
                .replace(" / ", ", ");
            // Some shotguns/variants explicitly publish an alternate chance per
            // projectile. Resolve the appropriate value, never add both values.
            let mut last_base_chance: Option<&str> = None;
            for part in parts.split(", ") {
                if let Some(prefix) = part
                    .strip_suffix(" for Incarnon Form")
                    .or_else(|| part.strip_suffix(" in Incarnon Form"))
                {
                    if part.contains("doubles") {
                        if transformed {
                            if let Some(key) = last_base_chance {
                                if let Some(v) = partial.base.get_mut(key) {
                                    *v *= 2.;
                                }
                            } else if let Some(v) = partial.base.get_mut("Critical Damage") {
                                *v *= 2.;
                            }
                        }
                    } else if transformed {
                        let expanded =
                            if let Some(key) = last_base_chance.filter(|_| !prefix.contains(' ')) {
                                format!("{prefix} Base {key}")
                            } else {
                                prefix.to_owned()
                            };
                        let mut explicit = IncarnonEffects::default();
                        if static_clause(&expanded, tree.equipment_name, &mut explicit) {
                            partial.base.extend(explicit.base);
                        } else {
                            incomplete = true;
                        }
                    }
                    continue;
                }
                if transformed
                    && (part.contains("untransformed only")
                        || part.contains("does not affect Incarnon Form"))
                {
                    continue;
                }
                if part.contains("Base Status Chance") {
                    last_base_chance = Some("Status Chance");
                } else if part.contains("Base Critical Chance") {
                    last_base_chance = Some("Critical Chance");
                }
                if static_clause(part, tree.equipment_name, &mut partial) {
                    applied = true;
                } else {
                    incomplete = true;
                    break;
                }
            }
        }
        if transformed {
            // Explicit shared chance/multiplier and straightforward fire/reload/
            // movement effects apply to the selected transformed mode. Do not
            // assume base damage, ammo or magazine bonuses apply to charge/AoE.
            if partial.base_damage != 0. || !partial.absolute.is_empty() {
                incomplete = true;
            }
            partial.base_damage = 0.;
            partial.absolute.clear();
            partial.base.retain(|key, _| {
                let keep = matches!(
                    key.as_str(),
                    "Critical Chance" | "Critical Damage" | "Status Chance"
                );
                incomplete |= !keep;
                keep
            });
            partial.relative.retain(|key, _| {
                let keep = matches!(
                    key.as_str(),
                    "Fire Rate"
                        | "Attack Speed"
                        | "Projectile Speed"
                        | "Accuracy"
                        | "Weapon Recoil"
                        | "Status Duration"
                        | "Headshot Damage"
                );
                incomplete |= !keep;
                keep
            });
            applied = !partial.base.is_empty() || !partial.relative.is_empty();
        }
        out.base_damage += partial.base_damage;
        out.absolute.extend(partial.absolute);
        for (k, v) in partial.base {
            *out.base.entry(k).or_default() += v;
        }
        for (k, v) in partial.relative {
            *out.relative.entry(k).or_default() += v;
        }
        if applied {
            out.applied
                .push(format!("Инкарнон {}: {}", tier.tier, perk.name));
        }
        if incomplete || (!applied && out.mechanics.len() == previous_mechanics) {
            out.warnings.push(format!(
                "Инкарнон {} · {}: условный или специальный эффект не рассчитан полностью",
                tier.tier, perk.name
            ));
        }
    }
    out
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
    fn selected_static_bonuses_and_conditional_warnings() {
        let item = |id: &str| crate::catalog::CatalogItem {
            id: id.into(),
            name: String::new(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({}),
        };
        let config = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Final Fusillade","Extended Volley","Survivor's Edge"]});
        let e = resolve(&item(TORID), &config);
        assert_eq!(e.base_damage, 51.);
        assert_eq!(e.base["Magazine Capacity"], 9.);
        assert_eq!(e.base["Critical Chance"], 0.15);
        assert_eq!(e.base["Status Chance"], 0.15);
        assert!(!e.warnings.is_empty());
        let disabled = json!({"incarnonEnabled":false,"incarnonPerks":config["incarnonPerks"]});
        assert_eq!(resolve(&item(TORID), &disabled).base_damage, 0.);
        assert_eq!(resolve(&item("Unknown"), &config).base_damage, 0.);
        let mut alternate = config.clone();
        alternate["attack"] = 1.into();
        let mut transformed_item = item(TORID);
        transformed_item.data =
            json!({"attacks":[{"name":"Grenade Impact"},{"name":"Incarnon Form"}]});
        let transformed = resolve(&transformed_item, &alternate);
        assert_eq!(transformed.base["Critical Chance"], 0.15);
        assert_eq!(transformed.base["Status Chance"], 0.15);
        assert_eq!(transformed.base_damage, 0.);
        assert!(!transformed.warnings.is_empty());
        assert_eq!(resolve(&item(TORID), &alternate).base_damage, 0.);
        let config = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Rapid Wrath",null,"Caput Mortuum","Devouring Attrition"]});
        let e = resolve(&item(LAETUM), &config);
        assert_eq!(e.relative["Fire Rate"], 0.2);
        assert_eq!(e.relative["Headshot Damage"], 0.5);
        assert_eq!(e.noncritical_expected_bonus, 10.);
    }
    #[test]
    fn exact_variant_and_melee_and_unauthorized_choices() {
        let id = |name| {
            catalog()
                .items
                .iter()
                .find(|(_, i)| i.name == name)
                .unwrap()
                .0
                .clone()
        };
        let mut item = crate::catalog::CatalogItem {
            id: id("Braton Prime"),
            name: String::new(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({}),
        };
        let c = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Daring Reverie","Mercenary Chamber","Critical Parallel"]});
        let real_build = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Daring Reverie","Void's Guidance","Survivor's Edge"]});
        let actual = resolve(&item, &real_build);
        assert_eq!(actual.base_damage, 4.);
        assert_eq!(actual.base["Critical Chance"], 0.10);
        assert_eq!(actual.base["Status Chance"], 0.14);
        assert_eq!(actual.relative["Weapon Recoil"], -0.60);
        let e = resolve(&item, &c);
        assert_eq!(e.base_damage, 4.);
        assert_eq!(e.base["Critical Chance"], 0.18);
        assert_eq!(e.base["Critical Damage"], 0.2);
        assert_eq!(e.absolute["Ammo Maximum"], 1125.);
        item.id = id("Ceramic Dagger");
        let c = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Gun and Blade","Orokin Reach","Absolute Valor"]});
        let e = resolve(&item, &c);
        assert_eq!(e.base_damage, 100.);
        assert_eq!(e.base["Range"], 1.);
        assert_eq!(e.base["Critical Chance"], 0.3);
        assert!(!e.base.contains_key("Initial Combo"));
        let c = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Absolute Valor"]});
        assert!(!resolve(&item, &c).warnings.is_empty());
    }

    #[test]
    fn transformed_shotgun_status_uses_explicit_bonus_not_both_values() {
        let id = catalog()
            .items
            .iter()
            .find(|(_, item)| item.name == "Strun")
            .unwrap()
            .0
            .clone();
        let item = crate::catalog::CatalogItem {
            id,
            name: "Strun".into(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"attacks":[{"name":"Normal Attack"},{"name":"Incarnon Form"}]}),
        };
        let mut c =
            json!({"incarnonEnabled":true,"incarnonPerks":[null,null,null,"Elemental Balance"]});
        assert_eq!(resolve(&item, &c).base["Status Chance"], 0.11);
        c["attack"] = 1.into();
        assert_eq!(resolve(&item, &c).base["Status Chance"], 1.32);
        c["incarnonPerks"][3] = "Brutal Edge".into();
        let e = resolve(&item, &c);
        assert_eq!(e.base["Critical Chance"], 0.04);
        assert_eq!(e.base["Status Chance"], 0.48);
    }

    #[test]
    fn official_attrition_families_threshold_and_overshield_gate() {
        let item = |name: &str| crate::catalog::CatalogItem {
            id: catalog()
                .items
                .iter()
                .find(|(_, i)| i.name == name)
                .unwrap()
                .0
                .clone(),
            name: name.into(),
            name_ru: String::new(),
            category: "Primary".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({}),
        };
        for (name, perk) in [
            ("Laetum", "Devouring Attrition"),
            ("Phenmor", "Devouring Attrition"),
            ("Felarx", "Devastating Attrition"),
        ] {
            let c = json!({"incarnonEnabled":true,"incarnonPerks":[null,null,null,null,perk]});
            assert_eq!(resolve(&item(name), &c).noncritical_expected_bonus, 10.);
        }
        for (name, threshold, mult) in [
            ("Braton", 0.5, 3.4),
            ("Braton Prime", 0.5, 3.0),
            ("Mk1-Braton", 0.5, 3.3),
            ("Furis", 0.4, 3.0),
        ] {
            let c =
                json!({"incarnonEnabled":true,"incarnonPerks":[null,null,null,"Prelude of Might"]});
            assert_eq!(
                resolve(&item(name), &c).threshold_critical_damage,
                Some((threshold, mult))
            );
        }
        let mut c = json!({"incarnonEnabled":true,"incarnonPerks":[null,"Haven Foray"]});
        assert_eq!(resolve(&item("Furis"), &c).base_damage, 28.);
        c["scenario"]["overshields"] = true.into();
        assert_eq!(resolve(&item("Furis"), &c).base_damage, 58.);
        assert_eq!(resolve(&item("Mk1-Furis"), &c).base_damage, 64.);
        let c = json!({"incarnonEnabled":true,"incarnonPerks":[null,null,"Overhand"]});
        assert_eq!(
            resolve(&item("Bo"), &c).absolute["Heavy Attack Efficiency"],
            0.2
        );
    }

    #[test]
    fn every_variant_perk_has_a_calculated_effect_or_explicit_limitation() {
        let mut calculated = 0;
        let mut limited = 0;
        let mut fully_calculated = 0;
        for id in catalog().items.keys() {
            let item = crate::catalog::CatalogItem {
                id: id.clone(),
                name: String::new(),
                name_ru: String::new(),
                category: "Primary".into(),
                description: String::new(),
                description_ru: String::new(),
                data: json!({}),
            };
            let tree = tree(id).unwrap();
            for tier in tree.evolution.tiers.iter().skip(1) {
                for perk in &tier.perks {
                    let mut config = json!({"incarnonEnabled":true});
                    set_choice(id, &mut config, tier.tier, Some(&perk.name)).unwrap();
                    let effects = resolve(&item, &config);
                    assert!(
                        !effects.applied.is_empty()
                            || !effects.warnings.is_empty()
                            || !effects.mechanics.is_empty()
                            || effects.threshold_critical_damage.is_some(),
                        "{}: {}",
                        id,
                        perk.name
                    );
                    calculated += usize::from(!effects.applied.is_empty());
                    limited += usize::from(!effects.warnings.is_empty());
                    fully_calculated +=
                        usize::from(!effects.applied.is_empty() && effects.warnings.is_empty());
                }
            }
        }
        eprintln!(
            "Incarnon variant-perk pairs: effects {calculated}, fully parsed {fully_calculated}, limitations {limited}"
        );
        assert!(calculated > 400);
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
