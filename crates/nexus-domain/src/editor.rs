//! Versioned, UI-independent build editing and explicit static-stat rules.
use crate::{builds, catalog::CatalogItem, editor_effects as fx};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
pub const RULES: &str = "nexus-scenario-2026-12-20-v6";
pub const POLARITIES: [&str; 9] = [
    "", "madurai", "vazarin", "naramon", "zenurik", "unairu", "penjaga", "umbra", "any",
];
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub revision: u64,
    pub title: String,
    pub item: CatalogItem,
    pub category: String,
    pub configs: Vec<Value>,
    pub rules: String,
}
#[derive(Clone, Debug, Default)]
pub struct Capacity {
    pub available: i64,
    pub used: i64,
    pub costs: BTreeMap<String, i64>,
    pub forma: u32,
    pub umbra: u32,
    pub universal: u32,
    pub errors: Vec<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub values: Vec<(String, f64, String)>,
    pub damage: BTreeMap<String, f64>,
    pub warnings: Vec<String>,
    pub applied: Vec<String>,
}
pub fn category(item: &CatalogItem) -> &'static str {
    match item.category.as_str() {
        "Warframes" => "warframes",
        "Primary" => "primary",
        "Secondary" => "secondary",
        "Melee" => "melee",
        "Sentinels" | "Pets" => "companions",
        "Archwing" => "archwing",
        "Arch-Gun" => "archgun",
        "Arch-Melee" => "archmelee",
        "SentinelWeapons" => "companion-weapons",
        _ => "unsupported",
    }
}
pub fn new_config(item: &CatalogItem) -> Value {
    let cat = category(item);
    let mut c = json!({"label":"Конфигурация A","slots":{},"formaPolarities":{},"reactor":true,"exilusUnlocked":true,"equipmentRank":30,"masteryRank":0,"historicalForma":0,"attack":0});
    if item.name == "Jade" {
        c["slots"]["aura-1"] = json!({});
    }
    for key in builds::mod_rows(cat, &c).into_iter().flatten() {
        c["slots"][&key] = json!({});
        c["formaPolarities"][&key] = base_polarity(item, &key).into();
    }
    c
}
pub fn base_polarity<'a>(item: &'a CatalogItem, slot: &str) -> &'a str {
    if slot.starts_with("aura-") {
        return item.data["aura"].as_str().unwrap_or("");
    }
    if slot == "stance" {
        return item.data["stancePolarity"].as_str().unwrap_or("");
    }
    if slot == "exilus" {
        return item.data["exilusPolarity"].as_str().unwrap_or("");
    }
    slot.strip_prefix("normal-")
        .and_then(|s| s.parse::<usize>().ok())
        .and_then(|i| item.data["polarities"].get(i))
        .and_then(Value::as_str)
        .unwrap_or("")
}
pub fn imported(item: &CatalogItem, input: &Value) -> Value {
    let mut c = new_config(item);
    if let Some(o) = input.as_object() {
        for (k, v) in o {
            c[k] = v.clone();
        }
    }
    // Missing slot polarities retain catalog defaults; the source can supply
    // only the polarities changed with Forma.
    let old = c["formaPolarities"].clone();
    for slot in builds::mod_rows(category(item), &c).into_iter().flatten() {
        if c["slots"].get(&slot).is_none() {
            c["slots"][&slot] = json!({});
        }
        c["formaPolarities"][&slot] = old[&slot]
            .as_str()
            .unwrap_or(base_polarity(item, &slot))
            .into();
    }
    c
}
pub fn compatible(item: &CatalogItem, m: &Value, slot: &str) -> Result<(), String> {
    if fx::is_riven(m) {
        if m["nexusRiven"]["weaponId"].as_str() != Some(item.id.as_str())
            || !slot.starts_with("normal-")
        {
            return Err("Riven: задай параметры для точного оружия и выбери основной слот".into());
        }
        return fx::validate_riven(item, &json!({"mod":m,"rank":8}));
    }
    let compat = m["compatName"].as_str().unwrap_or("");
    let typ = m["type"].as_str().unwrap_or("");
    let aura = compat == "AURA";
    let stance = typ.contains("Stance");
    if slot.starts_with("aura-") != aura {
        return Err("Аура устанавливается только в слот ауры".into());
    }
    if (slot == "stance") != stance {
        return Err("Стойка устанавливается только в слот стойки".into());
    }
    if slot == "exilus" && m["isExilus"].as_bool() != Some(true) {
        return Err("В эксилус нужен мод Эксилус".into());
    }
    let cat = category(item);
    let equipment_type = item.data["type"].as_str().unwrap_or("");
    let name = item.name.strip_suffix(" Prime").unwrap_or(&item.name);
    let compatible = if aura {
        cat == "warframes"
    } else if stance {
        cat == "melee" && compat.eq_ignore_ascii_case(melee_class(item))
    } else {
        match compat {
            "WARFRAME" => cat == "warframes",
            "Rifle" | "PRIMARY" => {
                matches!(cat, "primary" | "companion-weapons") && equipment_type != "Shotgun"
            }
            "Shotgun" => {
                matches!(cat, "primary" | "companion-weapons") && equipment_type == "Shotgun"
            }
            "Pistol" | "SECONDARY" => cat == "secondary",
            "Melee" => cat == "melee",
            "COMPANION" => cat == "companions",
            "ROBOTIC" => item.category == "Sentinels" || matches!(equipment_type, "Moa" | "Hound"),
            "BEAST" => item.category == "Pets" && !matches!(equipment_type, "Moa" | "Hound"),
            "Archwing" => cat == "archwing",
            "Archgun" => cat == "archgun",
            "Archmelee" => cat == "archmelee",
            "ANY" => cat == "companion-weapons" && typ == "Companion Weapon Riven Mod",
            _ => {
                !compat.is_empty()
                    && (compat.eq_ignore_ascii_case(equipment_type)
                        || compat.eq_ignore_ascii_case(name)
                        || compat.eq_ignore_ascii_case(&item.name))
            }
        }
    };
    if compatible {
        Ok(())
    } else {
        Err(format!("Несовместимый мод: {compat} / {}", item.name))
    }
}
/// WFCD omits the stance class on many melee entries. Only known export
/// families are mapped; unknown families are not accepted speculatively.
pub fn melee_class(item: &CatalogItem) -> &str {
    if let Some(class) = item.data["weaponClass"].as_str() {
        return class;
    }
    for (path, class) in [
        ("/LongSword/", "Swords"),
        ("/Staff/", "Staves"),
        ("/KatanaAndWakizashi/", "Nikanas"),
        ("/GreatSword/", "Heavy Blades"),
        ("/Dagger/", "Daggers"),
        ("/DualDaggers/", "Dual Daggers"),
        ("/Scythe/", "Scythes"),
        ("/Tonfa/", "Tonfas"),
        ("/Gunblade/", "Gunblades"),
    ] {
        if item.id.contains(path) {
            return class;
        }
    }
    item.data["type"].as_str().unwrap_or("")
}
pub fn family(m: &Value) -> String {
    if fx::is_riven(m) {
        return "riven".into();
    }
    let name = m["name"].as_str().unwrap_or("");
    match name {
        "Steel Fiber" | "Umbral Fiber" => return "steel-fiber".into(),
        "True Steel" | "Sacrificial Steel" => return "true-steel".into(),
        "Pressure Point" | "Primed Pressure Point" | "Sacrificial Pressure" => {
            return "pressure-point".into();
        }
        "Point Strike" | "Critical Delay" => return "rifle-critical-chance".into(),
        "Pistol Gambit" | "Primed Pistol Gambit" | "Creeping Bullseye" => {
            return "pistol-critical-chance".into();
        }
        "Blunderbuss" | "Critical Deceleration" => return "shotgun-critical-chance".into(),
        _ => {}
    }
    for p in [
        "Primed ",
        "Galvanized ",
        "Archon ",
        "Umbral ",
        "Sacrificial ",
        "Amalgam ",
        "Flawed ",
    ] {
        if let Some(n) = name.strip_prefix(p) {
            return n.to_lowercase();
        }
    }
    name.to_lowercase()
}
pub fn raw_drain(placed: &Value) -> Option<i64> {
    let m = &placed["mod"];
    let base = m["baseDrain"]
        .as_i64()
        .filter(|n| (-100..=100).contains(n))?;
    let rank = placed["rank"].as_u64()?.min(20) as i64;
    Some(base.abs() + rank)
}
pub fn polarities(slot: &str) -> &'static [&'static str] {
    if slot.starts_with("aura-") || slot == "stance" {
        &POLARITIES
    } else {
        &POLARITIES[..8]
    }
}
pub fn slot_cost(drain: i64, mod_polarity: &str, slot_polarity: &str, bonus: bool) -> i64 {
    let matched = !mod_polarity.is_empty()
        && (mod_polarity == slot_polarity || slot_polarity == "any" && mod_polarity != "umbra");
    if bonus {
        if matched {
            drain * 2
        } else if slot_polarity.is_empty() {
            drain
        } else {
            drain * 4 / 5
        }
    } else if matched {
        (drain + 1) / 2
    } else if slot_polarity.is_empty() || mod_polarity.is_empty() {
        drain
    } else {
        (drain * 5 + 3) / 4
    }
}
pub fn capacity(item: &CatalogItem, c: &Value) -> Capacity {
    let mut result = Capacity::default();
    let mut families = BTreeSet::new();
    let mut old = BTreeMap::<String, u32>::new();
    let mut new = BTreeMap::<String, u32>::new();
    let keys = builds::mod_rows(category(item), c)
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    for slot in &keys {
        let base = base_polarity(item, slot);
        let target = c["formaPolarities"][slot].as_str().unwrap_or(base);
        if !polarities(slot).contains(&target) {
            result
                .errors
                .push(format!("Неизвестная полярность: {slot}"));
        }
        if slot.starts_with("normal-") {
            *old.entry(base.into()).or_default() += 1;
            *new.entry(target.into()).or_default() += 1;
        } else if base != target {
            count_forma(target, &mut result);
        }
        let placed = &c["slots"][slot];
        let m = &placed["mod"];
        if !m.is_object() {
            continue;
        }
        let name = m["name"].as_str().unwrap_or("Мод");
        if let Err(e) = compatible(item, m, slot) {
            result.errors.push(format!("{name}: {e}"));
        }
        if !families.insert(family(m)) {
            result
                .errors
                .push(format!("Несовместимые дубликаты: {name}"));
        }
        let rank = placed["rank"].as_u64().unwrap_or(u64::MAX);
        if rank > m["fusionLimit"].as_u64().unwrap_or(0) {
            result.errors.push(format!("Неверный ранг: {name}"));
        }
        if slot == "exilus" && c["exilusUnlocked"].as_bool() != Some(true) {
            result.errors.push("Эксилус заблокирован".into());
        }
        let Some(drain) = raw_drain(placed) else {
            result.errors.push(format!("Неизвестна стоимость: {name}"));
            continue;
        };
        let bonus = slot.starts_with("aura-") || slot == "stance";
        let cost = slot_cost(drain, m["polarity"].as_str().unwrap_or(""), target, bonus);
        result
            .costs
            .insert(slot.clone(), if bonus { -cost } else { cost });
        if bonus {
            result.available += cost;
        } else {
            result.used += cost;
        }
    }
    // Normal slot polarities can be rearranged: count minimum changes by
    // multiset instead of charging a Forma merely for swapping two slots.
    let mut leftover = Vec::new();
    for (p, n) in &new {
        for _ in 0..n.saturating_sub(*old.get(p).unwrap_or(&0)) {
            leftover.push(p.clone());
        }
    }
    for p in leftover {
        count_forma(&p, &mut result);
    }
    let rearranged = keys.iter().filter(|s| s.starts_with("normal-")).any(|s| {
        c["formaPolarities"][s]
            .as_str()
            .unwrap_or(base_polarity(item, s))
            != base_polarity(item, s)
    });
    if rearranged
        && result.forma + result.umbra + result.universal == 0
        && c["historicalForma"].as_u64().unwrap_or(0) == 0
    {
        // In game polarity rearrangement unlocks only after the first Forma.
        result.forma = 1;
    }
    let max_rank = max_rank(item, c);
    let rank = c["equipmentRank"]
        .as_u64()
        .unwrap_or(30)
        .min(max_rank as u64) as i64;
    let mastery = c["masteryRank"].as_u64().unwrap_or(0).min(max_rank as u64) as i64;
    result.available += rank.max(mastery)
        * if c["reactor"].as_bool() == Some(true) {
            2
        } else {
            1
        };
    if result.used > result.available {
        result.errors.push(format!(
            "Перерасход вместимости: {}",
            result.used - result.available
        ));
    }
    result
}
/// Maximum rank available from the item's completed Forma history.
pub fn max_rank(item: &CatalogItem, c: &Value) -> u32 {
    let forms = c["historicalForma"].as_u64().unwrap_or(0).min(100) as u32;
    if item.name.starts_with("Kuva ")
        || item.name.starts_with("Tenet ")
        || item.name == "Paracesis"
        || item.data["type"].as_str() == Some("Necramech")
    {
        30 + (2 * forms).min(10)
    } else {
        30
    }
}
fn count_forma(p: &str, c: &mut Capacity) {
    match p {
        "umbra" => c.umbra += 1,
        "any" => c.universal += 1,
        _ => c.forma += 1,
    }
}
/// Swap is atomic: failed compatibility never destroys either mod.
pub fn place(
    item: &CatalogItem,
    c: &mut Value,
    source: Option<&str>,
    target: &str,
    placed: Value,
) -> Result<(), String> {
    if c["slots"].get(target).is_none() {
        return Err("Неизвестный слот".into());
    }
    compatible(item, &placed["mod"], target)?;
    if target == "exilus" && c["exilusUnlocked"].as_bool() != Some(true) {
        return Err("Сначала открой Эксилус".into());
    }
    let previous = c["slots"][target].clone();
    if let Some(s) = source {
        if s == target {
            return Ok(());
        }
        if c["slots"].get(s).is_none() {
            return Err("Исходный слот отсутствует".into());
        }
        if previous["mod"].is_object() {
            compatible(item, &previous["mod"], s)?;
        }
    }
    let f = family(&placed["mod"]);
    for (key, p) in c["slots"].as_object().ok_or("Нет слотов")? {
        if key != target
            && Some(key.as_str()) != source
            && p["mod"].is_object()
            && family(&p["mod"]) == f
        {
            return Err("Этот мод или его вариант уже установлен".into());
        }
    }
    // Move the entire condition state with the dragged mod. A fresh
    // installation discards the old target's state before replacing it.
    if let Some(states) = c["conditions"].as_object().cloned() {
        let target_prefix = format!("mod:{target}:");
        let source_prefix = source.map(|s| format!("mod:{s}:"));
        let mut next = serde_json::Map::new();
        for (key, value) in states {
            if let Some(s) = source_prefix
                .as_ref()
                .and_then(|prefix| key.strip_prefix(prefix))
            {
                next.insert(format!("{target_prefix}{s}"), value);
            } else if let Some(s) = key.strip_prefix(&target_prefix) {
                if let Some(prefix) = &source_prefix {
                    next.insert(format!("{prefix}{s}"), value);
                }
            } else {
                next.insert(key, value);
            }
        }
        c["conditions"] = next.into();
    }
    c["slots"][target] = placed;
    if let Some(s) = source {
        c["slots"][s] = previous;
    }
    Ok(())
}
pub fn validate(d: &Draft) -> Result<(), String> {
    if d.id.is_empty()
        || d.id.len() > 128
        || d.title.trim().is_empty()
        || d.title.chars().count() > 160
        || d.configs.is_empty()
        || d.configs.len() > 12
        || d.revision >= i64::MAX as u64
    {
        return Err("Некорректный билд".into());
    }
    for c in &d.configs {
        if let Some(tags) = c.get("nexusFocusOverride")
            && !tags.is_null()
            && tags.as_array().is_none_or(|tags| {
                tags.len() > FOCUS_TAGS.len()
                    || tags
                        .iter()
                        .any(|tag| tag.as_str().is_none_or(|key| !FOCUS_TAGS.contains(&key)))
            })
        {
            return Err("Некорректные метки билда".into());
        }
        fx::validate(&d.item, c)?;
        crate::editor_upgrades::validate(&d.item, c)?;
        let slots = c["slots"].as_object().ok_or("Нет слотов")?;
        if slots.len() > 48 || c["label"].as_str().unwrap_or("").chars().count() > 160 {
            return Err("Некорректная конфигурация".into());
        }
        for p in slots.values().filter(|p| p["mod"].is_object()) {
            if p["rank"].as_u64().is_none_or(|r| r > 20)
                || p["mod"]["baseDrain"]
                    .as_i64()
                    .is_none_or(|v| !(-100..=100).contains(&v))
            {
                return Err("Некорректный мод".into());
            }
        }
    }
    Ok(())
}
fn text(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
/// Exact unconditional stat expressions only; never extract a percent from a
/// conditional sentence and silently add it as a permanent bonus.
pub(crate) fn effect(s: &str) -> Option<(&str, f64)> {
    let s = s.trim();
    if !s.starts_with(['+', '-']) {
        return None;
    }
    let (n, key) = s.split_once('%')?;
    let value = n.parse::<f64>().ok()?;
    let key = key.trim();
    let allowed = [
        "Health",
        "Shield Capacity",
        "Armor",
        "Energy Max",
        "Ability Strength",
        "Ability Duration",
        "Ability Range",
        "Ability Efficiency",
        "Sprint Speed",
        "Damage",
        "Melee Damage",
        "Multishot",
        "Critical Chance",
        "Critical Damage",
        "Status Chance",
        "Fire Rate",
        "Attack Speed",
        "Reload Speed",
        "Magazine Capacity",
        "Impact",
        "Puncture",
        "Slash",
        "Heat",
        "Cold",
        "Electricity",
        "Toxin",
        "Status Damage",
        "Weapon Recoil",
        "Parkour Velocity",
    ];
    (value.is_finite() && allowed.contains(&key)).then_some((key, value / 100.))
}
/// Relative improvements from the actual stat engine, not guesses about play style.
/// Conditional combat effects are represented only when the configured scenario applies.
pub const FOCUS_TAGS: [&str; 7] = [
    "damage", "defense", "energy", "strength", "duration", "range", "balanced",
];
pub fn focus_tags(item: &CatalogItem, c: &Value) -> Vec<&'static str> {
    if let Some(tags) = c["nexusFocusOverride"].as_array() {
        return FOCUS_TAGS
            .into_iter()
            .filter(|key| tags.iter().any(|tag| tag.as_str() == Some(*key)))
            .collect();
    }
    let mut baseline_config = new_config(item);
    baseline_config["attack"] = c["attack"].clone();
    let baseline = stats(item, &baseline_config);
    let current = stats(item, c);
    let mut tags = BTreeSet::new();
    for (name, value, unit) in &current.values {
        let Some((_, base, _)) = baseline
            .values
            .iter()
            .find(|(k, _, u)| k == name && u == unit)
        else {
            continue;
        };
        if !value.is_finite() || !base.is_finite() || *base <= 0. || (*value - *base) / *base < 0.15
        {
            continue;
        }
        let tag = match name.as_str() {
            "Урон / снаряд"
            | "Критический шанс"
            | "Крит. множитель"
            | "Шанс статуса"
            | "Темп атак"
            | "Мультивыстрел · множитель"
            | "Условный burst DPS" => "damage",
            "Здоровье" | "Щиты" | "Броня" => "defense",
            "Энергия" | "Эффективность" => "energy",
            "Сила" => "strength",
            "Длительность" => "duration",
            "Радиус" => "range",
            _ => continue,
        };
        tags.insert(tag);
    }
    if tags.len() >= 3 {
        tags.insert("balanced");
    }
    tags.into_iter().collect()
}
pub fn stats(item: &CatalogItem, c: &Value) -> Stats {
    let mut result = Stats::default();
    if crate::builds::incarnon::enabled(c) {
        result
            .warnings
            .push("Эволюции Инкарнона не участвуют в расчёте характеристик".into());
    }
    let mut bonuses = BTreeMap::<String, f64>::new();
    let mut order = Vec::<String>::new();
    let mut set_counts = BTreeMap::<String, usize>::new();
    for p in c["slots"].as_object().into_iter().flat_map(|o| o.values()) {
        if let Some(set) = p["mod"]["modSet"].as_str() {
            *set_counts.entry(set.into()).or_default() += 1;
        }
    }
    let keys = builds::mod_rows(category(item), c).into_iter().flatten();
    for slot in keys {
        let p = &c["slots"][&slot];
        let m = &p["mod"];
        if !m.is_object() {
            continue;
        }
        let name = m["name"].as_str().unwrap_or("Мод");
        let rank = p["rank"].as_u64().unwrap_or(0) as usize;
        if fx::unparsed_mod(m, rank) {
            result
                .warnings
                .push(format!("{name}: данные выбранного ранга не распознаны"));
        }
        let lines = if fx::is_riven(m) && m["nexusRiven"].is_object() {
            if let Err(e) = fx::validate_riven(item, p) {
                result.warnings.push(e);
                continue;
            }
            m["nexusRiven"]["stats"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| {
                    Some(format!(
                        "{:+.8}% {}",
                        row["value"].as_f64()? * (rank as f64 + 1.) / 9.,
                        row["stat"].as_str()?
                    ))
                })
                .collect::<Vec<_>>()
        } else {
            text(&m["levelStats"][rank]["stats"])
        };
        if lines.is_empty() {
            result
                .warnings
                .push(format!("{name}: эффекты/комплект не рассчитаны"));
            continue;
        }
        let set = m["modSet"].as_str().unwrap_or("");
        let count = *set_counts.get(set).unwrap_or(&1);
        let known_set = set.contains("UmbraSetMod") || set.contains("Sacrifice");
        let set_multiplier = if known_set && count >= 2 {
            1. + m["modSetValues"][count - 2].as_f64().unwrap_or(0.)
        } else {
            1.
        };
        if !set.is_empty() && !known_set {
            result
                .warnings
                .push(format!("{name}: бонус комплекта не включён"));
        }
        for original in lines {
            let line = if let Some(prefix) = original.strip_suffix(" (x2 for Heavy Attacks)") {
                result.warnings.push(format!(
                    "{name}: показан обычный удар; удвоение шанса крита тяжёлой атаки не включено"
                ));
                prefix.to_owned()
            } else if let Some(prefix) = original.strip_suffix(" (x2 for Bows)") {
                prefix.to_owned()
            } else {
                original.clone()
            };

            if let Some((key, value)) = effect(&line) {
                *bonuses.entry(key.into()).or_default() += value
                    * set_multiplier
                    * if original.ends_with(" (x2 for Bows)")
                        && item.data["type"].as_str() == Some("Bow")
                    {
                        2.
                    } else {
                        1.
                    };
                if ["Heat", "Cold", "Electricity", "Toxin"].contains(&key)
                    && !order.iter().any(|k| k.eq_ignore_ascii_case(key))
                {
                    order.push(key.to_lowercase());
                }
            } else if fx::is_riven(m) {
                if let Some((n, key)) = line.split_once('%')
                    && let Ok(n) = n.parse::<f64>()
                {
                    *bonuses.entry(key.trim().into()).or_default() += n / 100.;
                }
            } else if !fx::covered_mod(m) {
                result.warnings.push(format!("{name}: {line}"));
            }
        }
    }
    let mut ability_scenario = c.clone();
    let h = &c[crate::editor_upgrades::helminth_key(item)];
    if h["active"] == true && crate::editor_upgrades::validate(item, c).is_ok() {
        if h["ability"] == "evade" {
            ability_scenario["scenario"]["invisible"] = true.into();
        }
        if h["ability"] == "parasitic_armor" {
            ability_scenario["scenario"]["shields"] = false.into();
        }
    }
    let mut scenario = fx::resolve(item, &ability_scenario);
    let upgrades = crate::editor_upgrades::shards(item, c, 0., false);
    scenario.effects.extend(upgrades.effects.effects);
    scenario.applied.extend(upgrades.effects.applied);
    scenario.warnings.extend(upgrades.effects.warnings);
    result.values.extend(upgrades.values);
    let mut flats = BTreeMap::<String, f64>::new();
    let mut final_crit = 0.;
    let mut gun_co = 0.;
    let mut final_damage = 1.;
    let mut extra_hit = 0.;
    let mut movement_speed = 1.;
    for (stat, n, mode) in scenario.effects {
        match mode {
            fx::Mode::Flat => *flats.entry(stat).or_default() += n,
            fx::Mode::GunCo => gun_co += n,
            fx::Mode::FinalDamage => final_damage *= 1. + n,
            fx::Mode::FinalCrit => final_crit += n,
            fx::Mode::ExtraHit => extra_hit += n,
            fx::Mode::MovementSpeed => movement_speed *= 1. + n,
            _ => *bonuses.entry(stat).or_default() += n,
        }
    }
    result.applied = scenario.applied;
    result.warnings.extend(scenario.warnings);
    let helminth = crate::editor_upgrades::resolve_helminth(
        item,
        c,
        crate::editor_helminth::Scaling {
            strength: 1. + bonuses.get("Ability Strength").copied().unwrap_or(0.),
            duration: 1. + bonuses.get("Ability Duration").copied().unwrap_or(0.),
            range: 1. + bonuses.get("Ability Range").copied().unwrap_or(0.),
            efficiency: 1. + bonuses.get("Ability Efficiency").copied().unwrap_or(0.),
            shields: (item.data["shield"].as_f64().unwrap_or(0.)
                * (1. + bonuses.get("Shield Capacity").copied().unwrap_or(0.))
                + flats.get("Shield Capacity").copied().unwrap_or(0.))
            .max(0.),
        },
    );
    for upgrade in [helminth] {
        for (stat, n, mode) in upgrade.effects.effects {
            match mode {
                fx::Mode::FinalDamage => final_damage *= 1. + n,
                fx::Mode::FinalCrit => final_crit += n,
                fx::Mode::ExtraHit => extra_hit += n,
                fx::Mode::MovementSpeed => movement_speed *= 1. + n,
                fx::Mode::Flat => *flats.entry(stat).or_default() += n,
                _ => *bonuses.entry(stat).or_default() += n,
            }
        }
        result.applied.extend(upgrade.effects.applied);
        result.warnings.extend(upgrade.effects.warnings);
        for (label, n, unit) in upgrade.values {
            if let Some(row) = result.values.iter_mut().find(|(k, _, _)| *k == label) {
                row.1 += n;
            } else {
                result.values.push((label, n, unit));
            }
        }
    }
    let armor = (item.data["armor"].as_f64().unwrap_or(0.)
        * (1. + bonuses.get("Armor").copied().unwrap_or(0.))
        + flats.get("Armor").copied().unwrap_or(0.))
    .max(0.);
    let derived = fx::derived(item, c, armor);
    for (stat, n, _) in derived.effects {
        *flats.entry(stat).or_default() += n;
    }
    result.applied.extend(derived.applied);
    result.warnings.extend(derived.warnings);
    let energy = if category(item) == "warframes" {
        item.data["power"].as_f64().unwrap_or(0.)
            * (1. + bonuses.get("Energy Max").copied().unwrap_or(0.))
            + flats.get("Energy Max").copied().unwrap_or(0.)
    } else {
        0.
    };
    let late = crate::editor_upgrades::shards(item, c, energy, true);
    for upgrade in [late] {
        for (stat, n, mode) in upgrade.effects.effects {
            match mode {
                fx::Mode::FinalDamage => final_damage *= 1. + n,
                fx::Mode::FinalCrit => final_crit += n,
                fx::Mode::ExtraHit => extra_hit += n,
                fx::Mode::MovementSpeed => movement_speed *= 1. + n,
                fx::Mode::Flat => *flats.entry(stat).or_default() += n,
                _ => *bonuses.entry(stat).or_default() += n,
            }
        }
        result.applied.extend(upgrade.effects.applied);
        result.warnings.extend(upgrade.effects.warnings);
        for (label, n, unit) in upgrade.values {
            if let Some(row) = result.values.iter_mut().find(|(k, _, _)| *k == label) {
                row.1 += n;
            } else {
                result.values.push((label, n, unit));
            }
        }
    }
    if bonuses.get("Electricity").is_some_and(|n| *n > 0.)
        && !order.iter().any(|k| k == "electricity")
    {
        order.push("electricity".into());
    }
    let b = |k: &str| *bonuses.get(k).unwrap_or(&0.);
    let frame = matches!(category(item), "warframes" | "companions" | "archwing");
    if frame {
        for (key, bonus, label, unit) in [
            ("health", "Health", "Здоровье", ""),
            ("shield", "Shield Capacity", "Щиты", ""),
            ("armor", "Armor", "Броня", ""),
            ("power", "Energy Max", "Энергия", ""),
            ("sprint", "Sprint Speed", "Скорость", ""),
        ] {
            if let Some(base) = item.data[key].as_f64() {
                result.values.push((
                    label.into(),
                    if bonus == "Shield Capacity"
                        && c["helminth"]["ability"] == "parasitic_armor"
                        && c["helminth"]["active"] == true
                        && crate::editor_upgrades::validate(item, c).is_ok()
                    {
                        0.
                    } else {
                        (base * (1. + b(bonus)) + flats.get(bonus).copied().unwrap_or(0.)).max(0.)
                            * if bonus == "Sprint Speed" {
                                movement_speed
                            } else {
                                1.
                            }
                    },
                    unit.into(),
                ));
            }
        }
        if category(item) == "warframes" {
            let health = (item.data["health"].as_f64().unwrap_or(0.) * (1. + b("Health"))
                + flats.get("Health").copied().unwrap_or(0.))
            .max(0.);
            let regen = health * b("Health Regeneration")
                + flats.get("Health Regen").copied().unwrap_or(0.);
            if regen > 0. {
                result
                    .values
                    .push(("Регенерация здоровья".into(), regen, "/с".into()));
            }
            for (key, label) in [
                ("Ability Strength", "Сила"),
                ("Ability Duration", "Длительность"),
                ("Ability Range", "Радиус"),
                ("Ability Efficiency", "Эффективность"),
            ] {
                let mut n = (100. * (1. + b(key))).max(0.);
                if key == "Ability Efficiency" {
                    n = n.clamp(25., 175.);
                }
                result.values.push((label.into(), n, "%".into()));
            }
        }
    } else {
        let attack = c["attack"].as_u64().unwrap_or(0) as usize;
        let a = &item.data["attacks"][attack];
        let damage = a["damage"]
            .as_object()
            .or_else(|| item.data["damage"].as_object());
        let mut raw = BTreeMap::<String, f64>::new();
        if let Some(d) = damage {
            for (k, v) in d {
                if k != "total"
                    && let Some(n) = v.as_f64().filter(|n| *n > 0.)
                {
                    raw.insert(k.clone(), n);
                }
            }
        }
        let total: f64 = raw.values().sum();
        let multiplier = (1.
            + b("Damage")
            + if category(item) == "melee" {
                b("Melee Damage")
            } else {
                0.
            })
        .max(0.)
            * (1. + gun_co).max(0.)
            * final_damage.max(0.);
        if gun_co != 0. {
            result.warnings.push("GunCO: выбрана пользователем мультипликативная модель; проверь механику конкретного оружия".into());
        }
        for (element, key) in [
            ("heat", "Heat"),
            ("cold", "Cold"),
            ("electricity", "Electricity"),
            ("toxin", "Toxin"),
        ] {
            let n = total * b(key);
            if n != 0. {
                *raw.entry(element.into()).or_default() += n;
            }
            if raw.get(element).is_some_and(|n| *n > 0.) && !order.iter().any(|k| k == element) {
                order.push(element.into());
            }
        }
        for (element, key) in [("corrosive", "Corrosive"), ("viral", "Viral")] {
            let n = total * b(key);
            if n != 0. {
                *raw.entry(element.into()).or_default() += n;
            }
        }
        // Scan installed mods left-to-right, then append innate basic elements.
        for pair in order.chunks(2) {
            if pair.len() == 2 {
                let a = pair[0].as_str();
                let z = pair[1].as_str();
                let kind = if [a, z].contains(&"heat") && [a, z].contains(&"cold") {
                    "blast"
                } else if [a, z].contains(&"heat") && [a, z].contains(&"electricity") {
                    "radiation"
                } else if [a, z].contains(&"heat") && [a, z].contains(&"toxin") {
                    "gas"
                } else if [a, z].contains(&"cold") && [a, z].contains(&"electricity") {
                    "magnetic"
                } else if [a, z].contains(&"cold") && [a, z].contains(&"toxin") {
                    "viral"
                } else {
                    "corrosive"
                };
                let n = raw.remove(a).unwrap_or(0.) + raw.remove(z).unwrap_or(0.);
                *raw.entry(kind.into()).or_default() += n;
            }
        }
        for (k, n) in &raw {
            let physical = match k.as_str() {
                "impact" => b("Impact"),
                "puncture" => b("Puncture"),
                "slash" => b("Slash"),
                _ => 0.,
            };
            result
                .damage
                .insert(k.clone(), (n * multiplier * (1. + physical)).max(0.));
        }
        if extra_hit > 0. {
            let n = result.damage.values().sum::<f64>() * extra_hit;
            *result.damage.entry("void".into()).or_default() += n;
            result.values.push((
                "Xata · отдельное попадание Бездной / снаряд".into(),
                n,
                "".into(),
            ));
        }
        let base_crit = a["crit_chance"]
            .as_f64()
            .map(|n| n / 100.)
            .or_else(|| item.data["criticalChance"].as_f64());
        let base_mult = a["crit_mult"]
            .as_f64()
            .or_else(|| item.data["criticalMultiplier"].as_f64());
        let status = a["status_chance"]
            .as_f64()
            .map(|n| n / 100.)
            .or_else(|| item.data["procChance"].as_f64());
        let speed = a["speed"]
            .as_f64()
            .or_else(|| item.data["fireRate"].as_f64());
        let pellets = if attack == 0 {
            item.data["multishot"].as_f64().unwrap_or(1.).max(1.)
        } else {
            1.
        };
        if attack > 0 {
            result.warnings.push("Альтернативный режим: эволюции Инкарнона и число снарядов не добавлены автоматически".into());
        }
        let hit: f64 = result.damage.values().sum();
        result.values.push(("Урон / снаряд".into(), hit, "".into()));
        for (value, bonus, label, scale, unit) in [
            (base_crit, "Critical Chance", "Критический шанс", 100., "%"),
            (base_mult, "Critical Damage", "Крит. множитель", 1., "×"),
            (status, "Status Chance", "Шанс статуса", 100., "%"),
            (
                speed,
                if category(item) == "melee" {
                    "Attack Speed"
                } else {
                    "Fire Rate"
                },
                "Темп атак",
                1.,
                "/с",
            ),
        ] {
            if let Some(base) = value {
                result.values.push((
                    label.into(),
                    (base * (1. + b(bonus))
                        + if bonus == "Critical Chance" {
                            final_crit
                        } else if bonus == "Critical Damage" {
                            flats.get("Critical Damage").copied().unwrap_or(0.)
                        } else {
                            0.
                        })
                    .max(0.)
                        * scale,
                    unit.into(),
                ));
            }
        }
        result.values.push((
            "Мультивыстрел · множитель".into(),
            pellets * (1. + b("Multishot")).max(0.),
            "×".into(),
        ));
        if let Some(n) = item.data["magazineSize"].as_f64() {
            result.values.push((
                "Магазин".into(),
                (n * (1. + b("Magazine Capacity"))).round().max(1.),
                "".into(),
            ));
        }
        if let Some(n) = item.data["reloadTime"].as_f64() {
            result.values.push((
                "Перезарядка".into(),
                n / (1. + b("Reload Speed")).max(0.05),
                "с".into(),
            ));
        }
        if let (Some(crit), Some(mult), Some(speed)) = (base_crit, base_mult, speed) {
            let crit = (crit * (1. + b("Critical Chance")) + final_crit).max(0.);
            let mult = (mult * (1. + b("Critical Damage"))
                + flats.get("Critical Damage").copied().unwrap_or(0.))
            .max(0.);
            let tier = crit.floor();
            let fraction = crit - tier;
            let expected_crit = (1. - fraction) * (1. + tier * (mult - 1.)).max(0.)
                + fraction * (1. + (tier + 1.) * (mult - 1.)).max(0.);
            let rate = (speed
                * (1.
                    + b(if category(item) == "melee" {
                        "Attack Speed"
                    } else {
                        "Fire Rate"
                    })))
            .max(0.);
            result.values.push((
                "Условный burst DPS".into(),
                hit * pellets * expected_crit * (1. + b("Multishot")).max(0.) * rate,
                "".into(),
            ));
        }
        if raw.is_empty() {
            result
                .warnings
                .push("Нет таблицы урона выбранного режима".into());
        }
    }
    for (key, label) in [
        ("Zoom", "Бонус приближения"),
        ("Weapon Recoil", "Бонус отдачи"),
        ("Status Duration", "Бонус длительности статуса"),
        ("Projectile Speed", "Бонус скорости снаряда"),
        ("Parkour Velocity", "Бонус скорости паркура"),
        ("Status Damage", "Бонус урона статусов"),
    ] {
        if b(key) != 0. {
            result
                .values
                .push((label.into(), b(key) * 100., "%".into()));
        }
    }
    if b("Status Damage") != 0. {
        result.warnings.push(
            "Бонус урона статусов показан отдельно; тики статусов не включены в burst DPS".into(),
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(cat: &str, data: Value) -> CatalogItem {
        CatalogItem {
            id: "/Lotus/Weapons/Tenno/Melee/LongSword/Test".into(),
            name: "Test".into(),
            name_ru: String::new(),
            category: cat.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        }
    }
    fn placed(name: &str, compat: &str, base: i64, rank: u32, lines: Value) -> Value {
        json!({"rank":rank,"mod":{"uniqueName":name,"name":name,"compatName":compat,"type":"Warframe Mod","polarity":"madurai","baseDrain":base,"fusionLimit":rank,"levelStats":(0..=rank).map(|_|json!({"stats":lines})).collect::<Vec<_>>()}})
    }
    fn value(s: &Stats, label: &str) -> f64 {
        s.values.iter().find(|(k, _, _)| k == label).unwrap().1
    }
    #[test]
    fn polarity_rounding_and_aura_bonus() {
        assert_eq!(slot_cost(11, "madurai", "madurai", false), 6);
        assert_eq!(slot_cost(11, "madurai", "vazarin", false), 14);
        assert_eq!(slot_cost(7, "madurai", "madurai", true), 14);
        assert_eq!(slot_cost(7, "madurai", "vazarin", true), 5);
        assert_eq!(slot_cost(16, "umbra", "any", false), 20);
        assert!(!polarities("normal-0").contains(&"any"));
        assert!(polarities("aura-0").contains(&"any"));
        let i = item("Warframes", json!({"aura":"madurai"}));
        let mut c = new_config(&i);
        c["slots"]["aura-0"] = placed("Aura", "AURA", -2, 5, json!(["+60% Damage"]));
        assert_eq!(capacity(&i, &c).available, 74);
        c["reactor"] = false.into();
        assert_eq!(capacity(&i, &c).available, 44);
        c["equipmentRank"] = 0.into();
        c["masteryRank"] = 12.into();
        assert_eq!(capacity(&i, &c).available, 26);
    }
    #[test]
    fn forma_minimum_rearrangement_and_rank40_history() {
        let mut i = item(
            "Primary",
            json!({"polarities":["madurai","vazarin"],"type":"Rifle"}),
        );
        let mut c = new_config(&i);
        c["formaPolarities"]["normal-0"] = "vazarin".into();
        c["formaPolarities"]["normal-1"] = "madurai".into();
        assert_eq!(capacity(&i, &c).forma, 1);
        c["historicalForma"] = 1.into();
        assert_eq!(capacity(&i, &c).forma, 0);
        c["formaPolarities"]["normal-2"] = "umbra".into();
        c["formaPolarities"]["exilus"] = "naramon".into();
        let r = capacity(&i, &c);
        assert_eq!((r.forma, r.umbra), (1, 1));
        i.name = "Kuva Test".into();
        c["equipmentRank"] = 40.into();
        assert_eq!(capacity(&i, &c).available, 64);
        c["historicalForma"] = 5.into();
        assert_eq!(capacity(&i, &c).available, 80);
    }
    #[test]
    fn swaps_are_atomic_and_variant_duplicates_rejected() {
        let i = item("Warframes", json!({}));
        let mut c = new_config(&i);
        let v = placed("Vitality", "WARFRAME", 2, 10, json!(["+100% Health"]));
        place(&i, &mut c, None, "normal-0", v.clone()).unwrap();
        let before = c.clone();
        assert!(place(&i, &mut c, Some("normal-0"), "exilus", v.clone()).is_err());
        assert_eq!(c, before);
        let mut primed = v.clone();
        primed["mod"]["name"] = "Umbral Vitality".into();
        assert!(place(&i, &mut c, None, "normal-1", primed).is_err());
        assert_eq!(c, before);
        let flow = placed("Flow", "WARFRAME", 2, 5, json!(["+100% Energy Max"]));
        place(&i, &mut c, None, "normal-1", flow.clone()).unwrap();
        place(&i, &mut c, Some("normal-0"), "normal-1", v.clone()).unwrap();
        assert_eq!(c["slots"]["normal-0"], flow);
        assert_eq!(c["slots"]["normal-1"], v);
        assert!(
            compatible(
                &i,
                &json!({"compatName":"ANY","type":"Tektolyst Artifact Mod"}),
                "normal-0"
            )
            .is_err()
        );
    }
    #[test]
    fn frame_stats_sets_and_conditional_effects() {
        let i = item("Warframes", json!({"health":370,"power":150}));
        let mut c = new_config(&i);
        let mut v = placed(
            "Umbral Vitality",
            "WARFRAME",
            6,
            10,
            json!(["+100% Health"]),
        );
        v["mod"]["modSet"] = "UmbraSetMod".into();
        v["mod"]["modSetValues"] = json!([0.3, 0.8]);
        c["slots"]["normal-0"] = v;
        let mut p = placed(
            "Umbral Intensify",
            "WARFRAME",
            6,
            10,
            json!(["+44% Ability Strength"]),
        );
        p["mod"]["modSet"] = "UmbraSetMod".into();
        p["mod"]["modSetValues"] = json!([0.25, 0.75]);
        c["slots"]["normal-1"] = p;
        c["slots"]["normal-2"] = placed(
            "Conditional",
            "WARFRAME",
            1,
            0,
            json!(["On Kill:\\n+100% Ability Strength for 20s."]),
        );
        let s = stats(&i, &c);
        assert!((value(&s, "Здоровье") - 851.).abs() < 1e-6);
        assert!((value(&s, "Сила") - 155.).abs() < 1e-6);
        assert_eq!(s.warnings.len(), 1);
    }
    #[test]
    fn weapon_elements_follow_slots_and_damage_dps_use_real_percent_units() {
        let i = item(
            "Primary",
            json!({"type":"Rifle","damage":{"impact":10},"criticalChance":0.2,"criticalMultiplier":2,"fireRate":5,"multishot":2}),
        );
        let mut c = new_config(&i);
        for (slot, name, line) in [
            (0, "Heat", "+90% Heat"),
            (1, "Cold", "+90% Cold"),
            (2, "Toxin", "+90% Toxin"),
            (3, "Damage", "+100% Damage"),
        ] {
            c["slots"][format!("normal-{slot}")] = placed(name, "Rifle", 1, 0, json!([line]));
        }
        let s = stats(&i, &c);
        assert_eq!(s.damage["blast"], 36.);
        assert_eq!(s.damage["toxin"], 18.);
        assert!((value(&s, "Условный burst DPS") - 888.).abs() < 1e-6);
        let a = c["slots"]["normal-0"].clone();
        c["slots"]["normal-0"] = c["slots"]["normal-2"].clone();
        c["slots"]["normal-2"] = a;
        let s = stats(&i, &c);
        assert_eq!(s.damage["viral"], 36.);
        assert_eq!(s.damage["heat"], 18.);
    }
    #[test]
    fn purpose_uses_actual_improvement_and_allows_overrides() {
        let i = item("Warframes", json!({"health":370,"power":150}));
        let mut c = new_config(&i);
        assert!(focus_tags(&i, &c).is_empty());
        c["slots"]["normal-0"] = placed("Vitality", "WARFRAME", 6, 10, json!(["+100% Health"]));
        c["slots"]["normal-1"] = placed("Flow", "WARFRAME", 6, 10, json!(["+100% Energy Max"]));
        assert_eq!(focus_tags(&i, &c), vec!["defense", "energy"]);
        c["nexusFocusOverride"] = json!(["range", "damage"]);
        assert_eq!(focus_tags(&i, &c), vec!["damage", "range"]);
        c["nexusFocusOverride"] = Value::Null;
        assert_eq!(focus_tags(&i, &c), vec!["defense", "energy"]);
    }
    #[test]
    fn melee_stance_uses_export_class_and_polarity() {
        let i = item("Melee", json!({"type":"Melee","stancePolarity":"madurai"}));
        let mut c = new_config(&i);
        let mut p = placed("Stance", "Swords", -2, 3, json!([]));
        p["mod"]["type"] = "Stance Mod".into();
        place(&i, &mut c, None, "stance", p).unwrap();
        assert_eq!(capacity(&i, &c).available, 70);
    }
}
