//! Versioned, UI-independent build editing and explicit static-stat rules.
use crate::{builds, catalog::CatalogItem, editor_effects as fx};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
pub const RULES: &str = "nexus-scenario-2026-12-26-v9";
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
    /// Real mechanics not expressible as a neutral scalar damage/stat row.
    pub mechanics: Vec<String>,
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
/// WFCD labels sentinel guns and melee alike as Companion Weapon; exact known
/// game identity families distinguish their mod classes.
fn companion_weapon_class(item: &CatalogItem) -> &str {
    if item.category != "SentinelWeapons" {
        return "";
    }
    let id = item.id.as_str();
    if id.ends_with("SentShotgun") {
        "Shotgun"
    } else if id.ends_with("BurstLaserPistol") {
        "Pistol"
    } else if id.ends_with("SentGlaiveWeapon")
        || id.ends_with("PrimeHeliosGlaiveWeapon")
        || id.contains("ZanukaPetMeleeWeapon")
    {
        "Melee"
    } else if [
        "CryoxionWeapon",
        "HextraWeapon",
        "SwarmerWeapon",
        "TazronWeapon",
        "ThermocorMoaWeapon",
        "DethMachineRifle",
        "Gremlin",
        "LaserRifle",
        "SentBioWeapon",
        "SentElecRailgun",
        "SentinelFreezeRayPrimeRifle",
        "SentinelFreezeRayRifle",
    ]
    .iter()
    .any(|suffix| id.ends_with(suffix))
    {
        "Rifle"
    } else {
        ""
    }
}
fn uses_melee_damage(item: &CatalogItem) -> bool {
    matches!(category(item), "melee" | "archmelee") || companion_weapon_class(item) == "Melee"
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
    if input.get("reactor").is_none()
        && let Some(enabled) = input["hasReactor"].as_bool()
    {
        c["reactor"] = enabled.into();
    }
    for placed in c["slots"]
        .as_object_mut()
        .into_iter()
        .flat_map(|slots| slots.values_mut())
    {
        if let Some(exact) = fx::imported_riven(item, placed) {
            *placed = exact;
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
/// Hydrate ordinary mod/arcane records from exact IDs; source-specific configuration,
/// ranks and editable custom Riven values are not replaced.
pub fn hydrate_catalog<'a>(c: &mut Value, lookup: impl Fn(&str) -> Option<&'a Value>) {
    fn enrich<'a>(row: &mut Value, key: &str, lookup: &impl Fn(&str) -> Option<&'a Value>) {
        let old = &row[key];
        if !old.is_object() || fx::is_riven(old) {
            return;
        }
        if let Some(id) = old["uniqueName"].as_str()
            && let Some(data) = lookup(id)
            && data["uniqueName"].as_str() == Some(id)
        {
            let mut merged = data.clone();
            // Some community records include exact weapon-variant IDs omitted by WFCD.
            if merged["compatItems"].is_null() && old["compatItems"].is_array() {
                merged["compatItems"] = old["compatItems"].clone();
            }
            row[key] = merged;
        }
    }
    for row in c
        .get_mut("slots")
        .and_then(Value::as_object_mut)
        .into_iter()
        .flat_map(|slots| slots.values_mut())
    {
        enrich(row, "mod", &lookup);
    }
    for key in ["arcanes", "externalArcanes"] {
        for row in c
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            enrich(row, "arcane", &lookup);
        }
    }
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
    // WFCD weapon utility mods use isUtility (e.g. Primed Pistol Ammo
    // Mutation); isExilus is not populated for most weapon utility records.
    // Respect an explicit isExilus value if one exists.
    let exilus = m["isExilus"].as_bool().unwrap_or(m["isUtility"] == true);
    if slot == "exilus" && !exilus {
        return Err("В эксилус нужен мод Эксилус".into());
    }
    let cat = category(item);
    let equipment_type = item.data["type"].as_str().unwrap_or("");
    let name = item.name.strip_suffix(" Prime").unwrap_or(&item.name);
    let exact_compat = m["compatItems"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(item.id.as_str())));
    let compatible = if aura {
        cat == "warframes"
    } else if stance {
        cat == "melee" && compat.eq_ignore_ascii_case(melee_class(item))
    } else if exact_compat {
        true
    } else {
        match compat {
            "WARFRAME" => cat == "warframes",
            "Rifle" | "PRIMARY" => {
                (cat == "primary" && equipment_type != "Shotgun")
                    || companion_weapon_class(item) == "Rifle"
            }
            "Shotgun" => {
                (cat == "primary" && equipment_type == "Shotgun")
                    || companion_weapon_class(item) == "Shotgun"
            }
            "Pistol" | "SECONDARY" => {
                cat == "secondary" || companion_weapon_class(item) == "Pistol"
            }
            "Melee" => cat == "melee" || companion_weapon_class(item) == "Melee",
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
    let name = m["name"].as_str().unwrap_or("").trim();
    match name {
        "Steel Fiber" | "Umbral Fiber" => return "steel-fiber".into(),
        "True Steel" | "Sacrificial Steel" | "Galvanized Steel" => return "true-steel".into(),
        "Intensify" | "Precision Intensify" => return "intensify".into(),
        "Split Chamber" | "Galvanized Chamber" => return "split-chamber".into(),
        "Rifle Aptitude" | "Galvanized Aptitude" => return "rifle-aptitude".into(),
        "Argon Scope" | "Galvanized Scope" => return "argon-scope".into(),
        "Hell's Chamber" | "Galvanized Hell" => return "hells-chamber".into(),
        "Fatal Acceleration" | "Galvanized Acceleration" => return "fatal-acceleration".into(),
        "Shotgun Savvy" | "Galvanized Savvy" => return "shotgun-savvy".into(),
        "Barrel Diffusion" | "Galvanized Diffusion" => return "barrel-diffusion".into(),
        "Sure Shot" | "Galvanized Shot" => return "sure-shot".into(),
        "Hydraulic Crosshairs" | "Galvanized Crosshairs" => return "hydraulic-crosshairs".into(),
        "Reflex Coil" | "Galvanized Reflex" => return "reflex-coil".into(),
        "Melee Elementalist" | "Galvanized Elementalist" => return "melee-elementalist".into(),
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
        "Kinbound ",
        "Amalgam ",
        "Flawed ",
    ] {
        if let Some(n) = name.strip_prefix(p) {
            return family(&json!({"name":n}));
        }
    }
    if name.is_empty() {
        m["uniqueName"].as_str().unwrap_or_default().to_owned()
    } else {
        name.to_lowercase()
    }
}
/// Exact ID or a canonical incompatible variant family.
pub fn conflicts(a: &Value, b: &Value) -> bool {
    a["uniqueName"]
        .as_str()
        .is_some_and(|id| !id.is_empty() && b["uniqueName"].as_str() == Some(id))
        || {
            let f = family(a);
            !f.is_empty() && f == family(b)
        }
}
pub fn raw_drain(placed: &Value) -> Option<i64> {
    let m = &placed["mod"];
    let base = m["baseDrain"]
        .as_i64()
        .filter(|n| (-100..=100).contains(n))?;
    let rank = placed["rank"].as_u64()?.min(20) as i64;
    Some(
        if m["uniqueName"] == "/riven" && rank == 8 && base == 18 && m["fusionLimit"] == 8 {
            18
        } else {
            base.abs() + rank
        },
    )
}
/// U38.5: Omni Forma is available for all mod slots (Umbra excluded from its match).
pub fn polarities(_slot: &str) -> &'static [&'static str] {
    &POLARITIES
}
fn canonical_polarity(value: &str) -> &str {
    match value {
        "universal" | "aura" => "any",
        value => value,
    }
}
pub fn slot_cost(drain: i64, mod_polarity: &str, slot_polarity: &str, bonus: bool) -> i64 {
    let mod_polarity = canonical_polarity(mod_polarity);
    let slot_polarity = canonical_polarity(slot_polarity);
    let matched = (!mod_polarity.is_empty() && mod_polarity == slot_polarity)
        || (slot_polarity == "any" && mod_polarity != "umbra");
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
    let mut installed = Vec::<&Value>::new();
    let mut old = BTreeMap::<String, u32>::new();
    let mut new = BTreeMap::<String, u32>::new();
    let keys = builds::mod_rows(category(item), c)
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    for slot in &keys {
        let base = base_polarity(item, slot);
        let target = canonical_polarity(c["formaPolarities"][slot].as_str().unwrap_or(base));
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
        if installed.iter().any(|other| conflicts(other, m)) {
            result
                .errors
                .push(format!("Несовместимые дубликаты: {name}"));
        }
        installed.push(m);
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
    if placed["rank"]
        .as_u64()
        .is_none_or(|rank| rank > placed["mod"]["fusionLimit"].as_u64().unwrap_or(0))
    {
        return Err("Неверный ранг мода".into());
    }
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
    for (key, p) in c["slots"].as_object().ok_or("Нет слотов")? {
        if key != target
            && Some(key.as_str()) != source
            && p["mod"].is_object()
            && (conflicts(&p["mod"], &placed["mod"])
                || (source.is_some()
                    && previous["mod"].is_object()
                    && conflicts(&p["mod"], &previous["mod"])))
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
/// Exact unconditional stat expressions only; never extract a percent from a
/// conditional sentence and silently add it as a permanent bonus.
pub(crate) fn effect(s: &str) -> Option<(&str, f64)> {
    let s = s.trim();
    if !s.starts_with(['+', '-']) {
        return None;
    }
    let (n, key) = s.split_once('%')?;
    let value = n.parse::<f64>().ok()?;
    let key = match key.trim() {
        "to Parkour Velocity" => "Parkour Velocity",
        "COMBO COUNT CHANCE" => "Combo Count Chance",
        "Melee Attack Speed" => "Attack Speed",
        "to Headshot Multiplier" => "Headshot Damage",
        "Weakpoint Damage" => "Weak Point Damage",
        "Weakpoint Critical Chance" => "Weak Point Critical Chance",
        other => other,
    };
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
        "Radiation",
        "Corrosive",
        "Magnetic",
        "Viral",
        "Blast",
        "Gas",
        "Tau Damage",
        "Accuracy",
        "Ammo Maximum",
        "Shield Recharge",
        "Shield Recharge Delay",
        "Heavy Attack Efficiency",
        "Heavy Attack Wind Up Speed",
        "Casting Speed",
        "Finisher Damage",
        "Weak Point Damage",
        "Blast Range",
        "Chance to Resist Knockdown",
        "Tau Resistance",
        "Status Duration",
        "Projectile Speed",
        "Zoom",
        "Status Damage",
        "Weapon Recoil",
        "Parkour Velocity",
        "Aim Glide/Wall Latch Duration",
        "Aim Glide Duration",
        "Mobility",
        "Slide",
        "Friction",
        "Faster Knockdown Recovery",
        "Faster Stagger Recovery",
        "Toxin Resistance",
        "Electricity Resistance",
        "Heat Resistance",
        "Cold Resistance",
        "Radiation Resistance",
        "Physical Damage Resistance",
        "Shield Resistance to Environmental Ice Hazards",
        "Combo Duration",
        "Combo Count Chance",
        "Additional Combo Count Chance",
        "Charge Rate",
        "Flight Speed",
        "Dodge Speed",
        "Revive Speed",
        "Life Steal",
        "Ammo Efficiency",
        "Weak Point Critical Chance",
        "Headshot Damage",
        "Bodyshot Damage",
        "Heavy Attack Damage",
        "Slam Damage",
        "Slam Attack Damage",
        "Blast Radius",
        "Beam Range",
        "Bleedout Reduction",
        "Status Duration on Self",
        "Maximum Energy is filled on Spawn",
        "from Health Orbs",
        "Magazine Reloaded/s when Holstered",
        "Chance to explode on Bounce (Disables Punch Through)",
        "Damage Block",
    ];
    (value.is_finite() && allowed.contains(&key)).then_some((key, value / 100.))
}
/// Match a complete numerical line from the catalogue; no substring extraction
/// from arbitrary proc text. Returns values in their native units.
fn flat_effect(line: &str) -> Option<(&'static str, f64)> {
    let (number, label) = line.trim().split_once(' ')?;
    let number = number
        .trim_end_matches(['m', 's'])
        .replace(',', "")
        .parse::<f64>()
        .ok()?;
    if !number.is_finite() {
        return None;
    }
    let key = match label.trim() {
        "Punch Through" => "Punch Through",
        "Range" | "Melee Range" => "Range",
        "Beam Range" => "Beam Range",
        "Enemy Radar" => "Enemy Radar",
        "Loot Radar" => "Loot Radar",
        "Combo Duration" => "Combo Duration",
        "Initial Combo" => "Initial Combo",
        "Health Regen/s" => "Health Regen",
        "Companion Health Regen/s" => "Companion Health Regen",
        "Health" => "Health",
        "Shield Capacity" => "Shield Capacity",
        "Armor" => "Armor",
        "Energy Max" => "Energy Max",
        "Magazine Capacity" => "Magazine Capacity",
        "Blast Radius" => "Blast Radius",
        "Bounce" => "Bounce",
        "Parry Angle" => "Parry Angle",
        "Attraction Range (In Space)" => "Attraction Range (In Space)",
        "Companion Recovery Time" => "Companion Recovery Time",
        "Health per hit" => "Health per hit",
        "Overguard Max" => "Overguard Max",
        "Final Status Chance" => "Final Status Chance",
        "Full Shield Gate immunity duration" => "Full Shield Gate",
        _ => return None,
    };
    Some((key, number))
}
fn multiplier_effect(line: &str) -> Option<(&'static str, f64)> {
    let (number, label) = line.trim().strip_prefix('x')?.split_once(' ')?;
    let n: f64 = number.parse().ok()?;
    if !n.is_finite() || n < 0. {
        return None;
    }
    let key = match label.trim() {
        "Max Shield Capacity" => "Max Shield Capacity",
        "Damage to Corpus" => "Faction Corpus",
        "Damage to Grineer" => "Faction Grineer",
        "Damage to Infested" => "Faction Infested",
        "Damage to Orokin" => "Faction Orokin",
        "Damage to Murmur" => "Faction Murmur",
        "Damage to Sentients" => "Faction Sentients",
        "Damage to Techrot" => "Faction Techrot",
        "Damage to Scaldra" => "Faction Scaldra",
        _ => return None,
    };
    Some((key, n))
}
/// Exact two-part unconditional clauses; only audited paired export forms split.
fn paired_effects(line: &str) -> Option<Vec<(&str, f64)>> {
    let (left, right) = line.split_once(" and ")?;
    if !left.ends_with("Projectile Speed") || !right.ends_with("Beam Range") {
        return None;
    }
    Some(vec![effect(left)?, effect(right)?])
}
/// Conditional exact clauses retain their real rank value; callers set scenario
/// flags explicitly rather than interpreting a proc chance as a permanent stat.
fn gated_effect(line: &str) -> Option<(&'static str, &'static str, f64)> {
    let (number, tail) = line.trim().trim_start_matches("and ").split_once('%')?;
    let n: f64 = number.parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    let (key, gate) = match tail.trim() {
        "Damage while Invisible" => ("Damage", "invisible"),
        "Damage when Aiming" => ("Damage", "aiming"),
        "Status Chance when Aiming" => ("Status Chance", "aiming"),
        "Accuracy when Aiming" => ("Accuracy", "aiming"),
        "Movement Speed when Aiming" => ("Movement Speed when Aiming", "aiming"),
        "Fire Rate when Airborne" => ("Fire Rate", "airborne"),
        "Fire Rate when Crouching" => ("Fire Rate", "crouching"),
        "Accuracy when Sliding" => ("Accuracy", "sliding"),
        "Critical Chance for Slide Attack" => ("Critical Chance", "sliding"),
        "Melee Damage on Heavy Attack" => ("Melee Damage", "heavyAttack"),
        "Damage during Bleedout" => ("Damage", "bleedout"),
        "Zoom while Aim Gliding" => ("Zoom", "aimGliding"),
        "Status Chance on Lifted enemies" => ("Status Chance", "targetLifted"),
        _ => return None,
    };
    Some((key, gate, n / 100.))
}
/// Explicit per-event/rule rows, not continuous DPS. These are useful numbers
/// even when there is no verified target or shot sequence.
fn event_percent(line: &str) -> Option<(&'static str, f64)> {
    let (number, tail) = line.trim().split_once('%')?;
    let n: f64 = number.parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    let key = match tail.trim() {
        "Ability Strength for your 4th Ability" => "Сила четвёртой способности · бонус",
        "Damage on first shot in Magazine" => "Урон первого выстрела · бонус",
        "Bonus Damage on final shot. Requires Magazine 6 or higher." => {
            "Урон последнего выстрела · магазин ≥6"
        }
        "Chance to Explode (Use with Caution)" => "Шанс взрыва снаряда",
        "Weakpoint Damage to enemies open to Mercy Kills" => {
            "Урон слабой точки · цель доступна для милосердия"
        }
        "Chance to Resist Staggers/Knockdowns when Aiming" => {
            "Сопротивление опрокидыванию при прицеливании"
        }
        "Combo Count Chance while Blocking" | "Combo Count Chance while Blocking with a Shield" => {
            "Шанс комбо при блокировании"
        }
        "Additional Combo Count Chance on Lifted enemies" => "Шанс комбо по поднятой цели",
        "Life Steal on Heavy Attack" => "Восстановление здоровья · тяжёлая атака",
        "Chance to Resist Falls" => "Шанс не упасть",
        _ => return None,
    };
    Some((key, n))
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
    baseline_config["equipmentRank"] = c["equipmentRank"].clone();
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
/// Ignore incompatible repeats in imported/legacy drafts without mutating the saved build.
fn calculation_config(item: &CatalogItem, c: &Value, warnings: &mut Vec<String>) -> Value {
    let mut effective = c.clone();
    for placed in effective["slots"]
        .as_object_mut()
        .into_iter()
        .flat_map(|slots| slots.values_mut())
    {
        if let Some(exact) = fx::imported_riven(item, placed) {
            *placed = exact;
        }
    }
    let normalized = effective.clone();
    let c = &normalized;
    let mut installed = Vec::<&Value>::new();
    for slot in builds::mod_rows(category(item), c).into_iter().flatten() {
        let p = &c["slots"][&slot];
        let m = &p["mod"];
        if !m.is_object() {
            continue;
        }
        let name = m["name"].as_str().unwrap_or("Мод");
        let error = if installed.iter().any(|other| conflicts(other, m)) {
            Some("дубликат или несовместимый вариант".to_owned())
        } else if let Err(error) = compatible(item, m, &slot) {
            Some(error)
        } else if p["rank"]
            .as_u64()
            .is_none_or(|rank| rank > m["fusionLimit"].as_u64().unwrap_or(0))
        {
            Some("неверный или неизвестный ранг".to_owned())
        } else if slot == "exilus" && c["exilusUnlocked"] != true {
            Some("Эксилус заблокирован".to_owned())
        } else {
            None
        };
        if let Some(error) = error {
            warnings.push(format!("{name}: {error}"));
            effective["slots"][&slot] = json!({});
        } else {
            installed.push(m);
        }
    }
    effective
}
pub fn stats(item: &CatalogItem, c: &Value) -> Stats {
    let mut result = Stats::default();
    let effective = calculation_config(item, c, &mut result.warnings);
    let c = &effective;
    let equipment_rank = c["equipmentRank"]
        .as_u64()
        .unwrap_or(30)
        .min(max_rank(item, c) as u64);
    let rank_stats = crate::frame_rank::ranked(item, equipment_rank);
    if category(item) == "warframes" && equipment_rank != 0 && rank_stats.is_none() {
        result.warnings.push(format!("Ранг {equipment_rank}: точные базовые параметры не подтверждены; показан ранг 0 из каталога"));
    }
    let base_stat = |key: &str| {
        rank_stats
            .and_then(|r| match key {
                "health" => Some(r.health),
                "shield" => Some(r.shield),
                "armor" => Some(r.armor),
                "power" => Some(r.power),
                _ => None,
            })
            .or_else(|| item.data[key].as_f64())
    };
    let incarnon = crate::builds::incarnon::resolve(item, c);
    result.applied.extend(incarnon.applied.iter().cloned());
    result.mechanics.extend(incarnon.mechanics.iter().cloned());
    result.warnings.extend(incarnon.warnings.iter().cloned());
    let selected_attack = c["attack"].as_u64().unwrap_or(0) as usize;
    let heavy_attack = item.data["attacks"][selected_attack]["name"]
        .as_str()
        .is_some_and(|n| n.contains("Heavy"));
    let mut bonuses = incarnon.relative.clone();
    let mut flats = BTreeMap::<String, f64>::new();
    let mut multipliers = BTreeMap::<String, f64>::new();
    let mut multishot_locked = false;
    let mut punch_locked = false;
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
            fx::lines(m, rank)
        };
        if lines.is_empty() {
            if m["type"].as_str().is_some_and(|s| s.contains("Stance")) {
                result.mechanics.push(format!(
                    "{name}: стойка меняет приёмы и комбо; вместимость учтена"
                ));
            } else {
                result
                    .warnings
                    .push(format!("{name}: нет числовых эффектов выбранного ранга"));
            }
            continue;
        }
        let set = m["modSet"].as_str().unwrap_or("");
        let count = *set_counts.get(set).unwrap_or(&1);
        let known_set = matches!(
            set.rsplit('/').next(),
            Some("UmbraSetMod" | "SacrificeSetMod" | "AllianceSetMod")
        );
        let set_multiplier = if known_set && count >= 2 {
            1. + m["modSetValues"][count - 2].as_f64().unwrap_or(0.)
        } else {
            1.
        };
        for original in lines {
            let line = if let Some(prefix) = original.strip_suffix(" (x2 for Heavy Attacks)") {
                if !heavy_attack {
                    result
                        .mechanics
                        .push(format!("{name}: шанс крита при тяжёлом ударе удваивается"));
                }
                prefix.to_owned()
            } else if let Some(prefix) = original.strip_suffix(" (x2 for Bows)") {
                prefix.to_owned()
            } else {
                original.clone()
            };

            if let Some((key, value)) = effect(&line) {
                *bonuses.entry(key.into()).or_default() += value
                    * set_multiplier
                    * if (original.ends_with(" (x2 for Bows)")
                        && item.data["type"].as_str() == Some("Bow"))
                        || (original.ends_with(" (x2 for Heavy Attacks)") && heavy_attack)
                    {
                        2.
                    } else {
                        1.
                    };
                if key == "Chance to explode on Bounce (Disables Punch Through)" {
                    punch_locked = true;
                }
                result.applied.push(format!("{name} · {}: {line}", rank));
                if ["Heat", "Cold", "Electricity", "Toxin"].contains(&key)
                    && !order.iter().any(|k| k.eq_ignore_ascii_case(key))
                {
                    order.push(key.to_lowercase());
                }
            } else if let Some((key, value)) = flat_effect(&line) {
                *flats.entry(key.into()).or_default() += value;
                result.applied.push(format!("{name}: {line}"));
            } else if let Some((key, value)) = multiplier_effect(&line) {
                if key.starts_with("Faction ") {
                    *multipliers.entry(key.into()).or_insert(1.) += (value - 1.) * set_multiplier;
                } else {
                    *multipliers.entry(key.into()).or_insert(1.) *= value;
                }
                result.applied.push(format!("{name}: {line}"));
            } else if let Some(pairs) = paired_effects(&line) {
                for (key, n) in pairs {
                    *bonuses.entry(key.into()).or_default() += n;
                }
                result.applied.push(format!("{name}: {line}"));
            } else if let Some((key, gate, n)) = gated_effect(&line) {
                if (gate == "heavyAttack" && heavy_attack)
                    || (gate != "heavyAttack" && c["scenario"][gate] == true)
                {
                    *bonuses.entry(key.into()).or_default() += n;
                    result.applied.push(format!("{name}: {line}"));
                } else {
                    result
                        .mechanics
                        .push(format!("{name}: {line} · условие выключено"));
                }
            } else if let Some(n) = line
                .strip_prefix("Squad Receives +")
                .and_then(|v| v.strip_suffix("% Status Chance"))
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|_| name == "Elemental Focus")
            {
                result.values.push((
                    "Elemental Focus · шанс статуса отряда".into(),
                    n,
                    "%".into(),
                ));
            } else if let Some(n) = line
                .strip_prefix("Squad Receives +")
                .and_then(|v| v.strip_suffix("% Overshield Capacity"))
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|_| name == "Sentient Training")
            {
                result.values.push((
                    "Sentient Training · вместимость сверхщитов отряда".into(),
                    n,
                    "%".into(),
                ));
            } else if let Some(n) = line
                .strip_prefix("Squad converts ")
                .and_then(|v| {
                    v.strip_suffix("% of Energy spent to Shields while Overshields are inactive")
                })
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|_| name == "Brief Respite")
            {
                result.values.push((
                    "Brief Respite · энергия в щиты без сверхщитов".into(),
                    n,
                    "%".into(),
                ));
                result.mechanics.push("Brief Respite: преобразование энергии при применении способностей, только без активных сверхщитов".into());
            } else if let Some((label, n)) = event_percent(&line) {
                result.values.push((label.into(), n, "%".into()));
                result
                    .mechanics
                    .push(format!("{name}: {line} · только для указанного события"));
            } else if let Some(raw) =
                line.strip_suffix("% Weak Point Critical Chance. Multishot cannot be modified.")
                && matches!(name, "Primary Acuity" | "Pistol Acuity")
                && let Ok(n) = raw.parse::<f64>()
            {
                multishot_locked = true;
                *bonuses
                    .entry("Weak Point Critical Chance".into())
                    .or_default() += n / 100.;
                result
                    .applied
                    .push(format!("{name}: мультивыстрел не изменяется"));
            } else if let Some(raw) = line.strip_suffix("% Critical Chance and Damage when Aiming")
                && name == "Critical Focus"
                && let Ok(n) = raw.parse::<f64>()
            {
                if c["scenario"]["aiming"] == true {
                    *bonuses.entry("Critical Chance".into()).or_default() += n / 100.;
                    *bonuses.entry("Critical Damage".into()).or_default() += n / 100.;
                    result.applied.push(format!("{name}: {line}"));
                } else {
                    result
                        .mechanics
                        .push(format!("{name}: {line} · прицеливание выключено"));
                }
            } else if fx::is_riven(m) {
                if let Some((n, key)) = line.split_once('%')
                    && let Ok(n) = n.parse::<f64>()
                {
                    *bonuses.entry(key.trim().into()).or_default() += n / 100.;
                }
            } else if !fx::covered_mod(m) {
                let scalar_terms = [
                    "Damage",
                    "Critical",
                    "Status Chance",
                    "Ability Strength",
                    "Ability Duration",
                    "Ability Range",
                    "Ability Efficiency",
                    "Health",
                    "Shield",
                    "Armor",
                    "Multishot",
                    "Fire Rate",
                    "Reload Speed",
                    "Attack Speed",
                ];
                if scalar_terms.iter().any(|term| line.contains(term)) {
                    result.warnings.push(format!("{name}: {line}"));
                } else {
                    result.mechanics.push(format!("{name}: {line}"));
                }
            }
        }
    }
    // Current game catalogue includes standalone set definitions; DE U41 fixed
    // non-applying set bonuses, and U38.5 scopes them to active equipment.
    // Count only this actual configuration, never unequipped external pieces.
    for (set, count) in set_counts {
        let count = count as f64;
        let (label, amount, unit) = match set.rsplit('/').next().unwrap_or("") {
            "AugurSetMod" => ("Augur · энергия в щиты", 40. * count.min(6.), "%"),
            "GladiatorSetMod" => {
                let percent = 10. * count.min(6.);
                if uses_melee_damage(item) {
                    let combo = c["scenario"]["combo"].as_u64().unwrap_or(1).clamp(1, 12) - 1;
                    *bonuses.entry("Critical Chance".into()).or_default() +=
                        percent * combo as f64 / 100.;
                }
                (
                    "Gladiator · крит. шанс за уровень комбо ближнего боя",
                    percent,
                    "%",
                )
            }
            "VigilanteSetMod" => (
                "Vigilante · шанс повышения уровня крита основного оружия",
                5. * count.min(6.),
                "%",
            ),
            "BorealSetMod" => (
                "Boreal · снижение урона в воздухе",
                20. * count.min(3.),
                "%",
            ),
            "SpiderSetMod" => (
                "Proton · снижение урона при зацепе за стену",
                [17., 33., 50.][count.clamp(1., 3.) as usize - 1],
                "%",
            ),
            "RaptorSetMod" => (
                "Motus · иммунитет к опрокидыванию в воздухе",
                [33., 67., 100.][count.clamp(1., 3.) as usize - 1],
                "%",
            ),
            "SynthSetMod" => (
                "Synth · перезарядка убранного оружия в секунду",
                5. * count.min(4.),
                "%",
            ),
            "HunterSetMod" => (
                "Hunter · урон компаньона по цели с разрезом",
                25. * count.min(6.),
                "%",
            ),
            "NiraSetMod" => (
                "Nira · бонус урона ударом по земле",
                150. * count.min(3.),
                "%",
            ),
            "AmarSetMod" => (
                "Amar · дальность телепорта при тяжёлом ударе",
                10. * count.min(3.),
                "м",
            ),
            "AshenSetMod" => (
                "Carnis · снижение точности врагов после тяжёлого убийства",
                10. * count.min(3.),
                "%",
            ),
            "HawkSetMod" => (
                "Aero · длительность сна после приземления",
                3. * count.min(3.),
                "с",
            ),
            "FemurSetMod" => (
                "Saxum · взрыв поднятой цели от её максимального здоровья",
                10. * count.min(3.),
                "%",
            ),
            "BonebladeSetMod" => (
                "Jugulus · урон пронзанием от щупалец",
                25. * count.min(3.),
                "",
            ),
            "StrainSetMod" => ("Strain · максимальное число кист", 2. * count.min(4.), ""),
            "MechaSetMod" => (
                "Mecha · радиус переноса статусов отмеченной цели",
                7.5 * count.min(4.),
                "м",
            ),
            "TekSetMod" => (
                "Tek · урон в секунду в отмеченной зоне",
                50. * count.min(4.),
                "/с",
            ),
            "UmbraSetMod" | "SacrificeSetMod" | "AllianceSetMod" => continue,
            _ => {
                result
                    .mechanics
                    .push(format!("Комплект {set}: точный бонус не подтверждён"));
                continue;
            }
        };
        result.values.push((label.into(), amount, unit.into()));
        result.mechanics.push(format!("{label}: учтены только {count} мод(а) текущего снаряжения; бонус другого оружия или варфрейма не предполагается"));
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
    result.applied.extend(scenario.applied);
    result.warnings.extend(scenario.warnings);
    let helminth = crate::editor_upgrades::resolve_helminth(
        item,
        c,
        crate::editor_helminth::Scaling {
            strength: 1. + bonuses.get("Ability Strength").copied().unwrap_or(0.),
            duration: 1. + bonuses.get("Ability Duration").copied().unwrap_or(0.),
            range: 1. + bonuses.get("Ability Range").copied().unwrap_or(0.),
            efficiency: 1. + bonuses.get("Ability Efficiency").copied().unwrap_or(0.),
            shields: (base_stat("shield").unwrap_or(0.)
                * (1. + bonuses.get("Shield Capacity").copied().unwrap_or(0.))
                + flats.get("Shield Capacity").copied().unwrap_or(0.))
            .max(0.)
                * multipliers
                    .get("Max Shield Capacity")
                    .copied()
                    .unwrap_or(1.),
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
    let armor = (base_stat("armor").unwrap_or(0.)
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
        base_stat("power").unwrap_or(0.) * (1. + bonuses.get("Energy Max").copied().unwrap_or(0.))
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
            if let Some(base) = base_stat(key) {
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
                            } else if bonus == "Shield Capacity" {
                                multipliers
                                    .get("Max Shield Capacity")
                                    .copied()
                                    .unwrap_or(1.)
                            } else {
                                1.
                            }
                    },
                    unit.into(),
                ));
            }
        }
        if matches!(category(item), "warframes" | "archwing") {
            let health = (base_stat("health").unwrap_or(0.) * (1. + b("Health"))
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
        let previous_total: f64 = raw.values().sum();
        if incarnon.base_damage != 0. && previous_total > 0. {
            let scale = (previous_total + incarnon.base_damage).max(0.) / previous_total;
            for n in raw.values_mut() {
                *n *= scale;
            }
        } else if incarnon.base_damage != 0. {
            result
                .warnings
                .push("Инкарнон: нет базового распределения урона для прибавки".into());
        }
        let total: f64 = raw.values().sum();
        let multiplier = (1.
            + b("Damage")
            + if uses_melee_damage(item) {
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
        for (element, key) in [
            ("corrosive", "Corrosive"),
            ("viral", "Viral"),
            ("radiation", "Radiation"),
            ("magnetic", "Magnetic"),
            ("blast", "Blast"),
            ("gas", "Gas"),
            ("tau", "Tau Damage"),
        ] {
            let n = total * b(key);
            if n != 0. {
                *raw.entry(element.into()).or_default() += n;
            }
        }
        if b("Tau Damage") > 0. {
            let combinations = [
                ("impact", "Impact", "Bind"),
                ("puncture", "Puncture", "Marrow"),
                ("slash", "Slash", "Rend"),
            ];
            let paired: Vec<_> = combinations
                .iter()
                .filter(|(physical, key, _)| {
                    b(key) > 0. && raw.get(*physical).is_some_and(|n| *n > 0.)
                })
                .map(|(_, _, combined)| *combined)
                .collect();
            if !paired.is_empty() {
                result.warnings.push(format!("Тау + физический мод: возможны {}. DE U45 подтверждает сочетания, но не долю объединённого урона; показано распределение до объединения", paired.join(" / ")));
                result.mechanics.push("Bind: притяжение к погибшим целям (5 м + 1 м за стак); Marrow: перенаправление урона (15% за стак, общий предел 80%); Rend: сферы здоровья/энергии (20%/5% за стак). Эти эффекты не входят в нейтральный DPS".into());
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
            .or_else(|| item.data["criticalChance"].as_f64())
            .map(|n| (n + incarnon.base.get("Critical Chance").copied().unwrap_or(0.)).max(0.));
        let conditional_mult = if let Some((threshold, amount)) = incarnon.threshold_critical_damage
        {
            if base_crit.is_some_and(|value| {
                (value * (1. + b("Critical Chance")) + final_crit).max(0.) < threshold
            }) {
                result.applied.push(format!(
                    "Инкарнон: базовый крит. множитель +{amount} при шансе ниже {}%",
                    threshold * 100.
                ));
                amount
            } else {
                result.mechanics.push(format!(
                    "Инкарнон: эффект крит. множителя активен только при шансе ниже {}%",
                    threshold * 100.
                ));
                0.
            }
        } else {
            0.
        };
        let base_mult = a["crit_mult"]
            .as_f64()
            .or_else(|| item.data["criticalMultiplier"].as_f64())
            .map(|n| {
                (n + conditional_mult + incarnon.base.get("Critical Damage").copied().unwrap_or(0.))
                    .max(0.)
            });
        let status = a["status_chance"]
            .as_f64()
            .map(|n| n / 100.)
            .or_else(|| item.data["procChance"].as_f64())
            .map(|n| (n + incarnon.base.get("Status Chance").copied().unwrap_or(0.)).max(0.));
        let speed = a["speed"]
            .as_f64()
            .or_else(|| item.data["fireRate"].as_f64());
        let pellets = if attack == 0 {
            Some(
                (item.data["multishot"].as_f64().unwrap_or(1.)
                    + incarnon.base.get("Multishot").copied().unwrap_or(0.))
                .max(1.),
            )
        } else {
            a["multishot"].as_f64().filter(|n| *n > 0.)
        };
        let multishot_bonus = if multishot_locked { 0. } else { b("Multishot") };
        if multishot_locked {
            result
                .mechanics
                .push("Acuity: базовый мультивыстрел не изменяется модами".into());
        }
        if pellets.is_none() {
            result.mechanics.push("Для этой отдельной атаки число снарядов не подтверждено; показан урон компонента без DPS всей очереди".into());
        }
        let hit: f64 = result.damage.values().sum();
        result.values.push(("Урон / снаряд".into(), hit, "".into()));
        for (value, bonus, label, scale, unit) in [
            (base_crit, "Critical Chance", "Критический шанс", 100., "%"),
            (base_mult, "Critical Damage", "Крит. множитель", 1., "×"),
            (status, "Status Chance", "Шанс статуса", 100., "%"),
            (
                speed,
                if uses_melee_damage(item) {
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
                        } else if bonus == "Status Chance" {
                            flats.get("Final Status Chance").copied().unwrap_or(0.) / 100.
                        } else {
                            0.
                        })
                    .max(0.)
                        * scale,
                    unit.into(),
                ));
            }
        }
        if let Some(pellets) = pellets {
            result.values.push((
                "Мультивыстрел · множитель".into(),
                pellets * (1. + multishot_bonus).max(0.),
                "×".into(),
            ));
        }
        if let Some(n) = item.data["magazineSize"].as_f64() {
            result.values.push((
                "Магазин".into(),
                ((n + incarnon
                    .base
                    .get("Magazine Capacity")
                    .copied()
                    .unwrap_or(0.))
                    * (1. + b("Magazine Capacity"))
                    + flats.get("Magazine Capacity").copied().unwrap_or(0.))
                .round()
                .max(1.),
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
        if let (Some(crit), Some(mult), Some(speed), Some(pellets)) =
            (base_crit, base_mult, speed, pellets)
        {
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
                    + b(if uses_melee_damage(item) {
                        "Attack Speed"
                    } else {
                        "Fire Rate"
                    })))
            .max(0.);
            result.values.push((
                "Условный burst DPS".into(),
                hit * pellets * expected_crit * (1. + multishot_bonus).max(0.) * rate,
                "".into(),
            ));
            if incarnon.noncritical_expected_bonus > 0. {
                let expected =
                    expected_crit + (1. - crit).clamp(0., 1.) * incarnon.noncritical_expected_bonus;
                result.values.push((
                    "Ожидаемый DPS · случайный эффект Инкарнона".into(),
                    hit * pellets * expected * (1. + multishot_bonus).max(0.) * rate,
                    "".into(),
                ));
                result.mechanics.push("Ожидаемый DPS Инкарнона учитывает подтверждённый шанс эффекта некритического попадания; это математическое среднее, не гарантированный урон".into());
            }
        }
        for (key, source, label, unit) in [
            ("Range", "range", "Дальность ближнего боя", "м"),
            ("Combo Duration", "comboDuration", "Длительность комбо", "с"),
            ("Ammo Maximum", "ammo", "Запас боеприпасов", ""),
            ("Punch Through", "punchThrough", "Пронзание навылет", "м"),
        ] {
            let base = incarnon
                .absolute
                .get(key)
                .copied()
                .or_else(|| item.data[source].as_f64())
                .or_else(|| {
                    if key == "Punch Through" {
                        Some(0.)
                    } else {
                        None
                    }
                });
            let flat = incarnon.base.get(key).copied().unwrap_or(0.)
                + flats.get(key).copied().unwrap_or(0.);
            if let Some(base) = base {
                if base != 0.
                    || flat != 0.
                    || b(key) != 0.
                    || (key == "Punch Through" && punch_locked)
                {
                    let n = if key == "Punch Through" && punch_locked {
                        0.
                    } else {
                        ((base + incarnon.base.get(key).copied().unwrap_or(0.)) * (1. + b(key))
                            + flats.get(key).copied().unwrap_or(0.))
                        .max(0.)
                    };
                    result.values.push((label.into(), n, unit.into()));
                }
            } else if flat != 0. {
                result
                    .values
                    .push((format!("{label} · прибавка"), flat, unit.into()));
            }
        }
        if let Some(base_efficiency) = incarnon.absolute.get("Heavy Attack Efficiency") {
            result.values.push((
                "Инкарнон · базовая эффективность тяжёлой атаки".into(),
                base_efficiency * 100.,
                "%".into(),
            ));
            result.mechanics.push("Базовая эффективность тяжёлой атаки Инкарнона указана отдельно от модов: взаимодействие с пределом и другими источниками не проверено".into());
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
        ("Accuracy", "Бонус точности"),
        ("Ammo Maximum", "Бонус запаса боеприпасов"),
        ("Shield Recharge", "Бонус регенерации щитов"),
        ("Shield Recharge Delay", "Бонус задержки регенерации щитов"),
        (
            "Heavy Attack Efficiency",
            "Бонус эффективности тяжёлых атак",
        ),
        (
            "Heavy Attack Wind Up Speed",
            "Бонус подготовки тяжёлых атак",
        ),
        ("Casting Speed", "Бонус скорости применения способностей"),
        ("Finisher Damage", "Бонус урона добиваний"),
        ("Weak Point Damage", "Бонус урона слабых точек"),
        ("Blast Range", "Бонус радиуса взрыва"),
        (
            "Chance to Resist Knockdown",
            "Бонус сопротивления опрокидыванию",
        ),
        ("Tau Resistance", "Бонус сопротивления урону Тау"),
        (
            "Adaptation Resistance",
            "Адаптация · сопротивление одному типу",
        ),
        ("Toxin Resistance", "Сопротивление токсину · бонус"),
        ("Heat Resistance", "Сопротивление огню · бонус"),
        ("Cold Resistance", "Сопротивление холоду · бонус"),
        (
            "Electricity Resistance",
            "Сопротивление электричеству · бонус",
        ),
        ("Radiation Resistance", "Сопротивление радиации · бонус"),
        (
            "Physical Damage Resistance",
            "Физическое сопротивление · бонус",
        ),
        (
            "Aim Glide/Wall Latch Duration",
            "Длительность планирования и зацепа · бонус",
        ),
        ("Aim Glide Duration", "Длительность планирования · бонус"),
        ("Mobility", "Мобильность · бонус"),
        ("Slide", "Скольжение · бонус"),
        ("Friction", "Трение · бонус"),
        (
            "Faster Knockdown Recovery",
            "Скорость восстановления после опрокидывания · бонус",
        ),
        (
            "Faster Stagger Recovery",
            "Скорость восстановления после ошеломления · бонус",
        ),
        (
            "Shield Resistance to Environmental Ice Hazards",
            "Защита щитов от холода окружения",
        ),
        ("Combo Count Chance", "Шанс дополнительного комбо · бонус"),
        (
            "Additional Combo Count Chance",
            "Дополнительный шанс комбо · бонус",
        ),
        ("Charge Rate", "Скорость заряда · бонус"),
        ("Flight Speed", "Скорость полёта · бонус"),
        ("Dodge Speed", "Скорость уклонения · бонус"),
        ("Revive Speed", "Скорость воскрешения · бонус"),
        ("Life Steal", "Вампиризм"),
        ("Ammo Efficiency", "Эффективность боеприпасов"),
        (
            "Weak Point Critical Chance",
            "Критический шанс слабой точки · бонус",
        ),
        ("Headshot Damage", "Урон в голову · бонус"),
        ("Bodyshot Damage", "Урон в корпус · бонус"),
        ("Heavy Attack Damage", "Тяжёлые атаки · бонус урона"),
        ("Slam Damage", "Урон удара о землю · бонус"),
        ("Slam Attack Damage", "Урон удара о землю · бонус"),
        ("Blast Radius", "Радиус взрыва · бонус"),
        ("Slam Radius", "Радиус удара о землю · бонус"),
        ("Beam Range", "Длина луча · бонус"),
        ("Bleedout Reduction", "Снижение времени кровотечения"),
        (
            "Status Duration on Self",
            "Длительность статуса на себе · бонус",
        ),
        (
            "Maximum Energy is filled on Spawn",
            "Энергия при появлении · доля",
        ),
        ("from Health Orbs", "Эффективность сфер здоровья"),
        (
            "Magazine Reloaded/s when Holstered",
            "Перезарядка магазина в кобуре",
        ),
        (
            "Chance to explode on Bounce (Disables Punch Through)",
            "Шанс взрыва при отскоке",
        ),
        ("Damage Block", "Блокирование урона · бонус"),
        (
            "Movement Speed when Aiming",
            "Скорость при прицеливании · бонус",
        ),
    ] {
        if b(key) != 0. {
            result
                .values
                .push((label.into(), b(key) * 100., "%".into()));
        }
    }
    for (key, label, unit) in [
        ("Enemy Radar", "Радар врагов · прибавка", "м"),
        ("Loot Radar", "Радар добычи · прибавка", "м"),
        ("Initial Combo", "Начальное комбо", ""),
        ("Beam Range", "Длина луча · прибавка", "м"),
        ("Blast Radius", "Радиус взрыва · прибавка", "м"),
        ("Bounce", "Количество отскоков · изменение", ""),
        ("Parry Angle", "Угол парирования · прибавка", "°"),
        (
            "Attraction Range (In Space)",
            "Дальность притяжения в космосе · прибавка",
            "м",
        ),
        (
            "Companion Recovery Time",
            "Время восстановления компаньона · изменение",
            "с",
        ),
        (
            "Companion Health Regen",
            "Регенерация здоровья компаньона",
            "/с",
        ),
        ("Health per hit", "Здоровье за попадание", ""),
        ("Overguard Max", "Максимальная сверхзащита · эффект", ""),
        (
            "Full Shield Gate",
            "Неуязвимость при полном сбитии щитов",
            "с",
        ),
        (
            "Heavy Attack Efficiency",
            "Эффективность тяжёлой атаки · прибавка",
            "%",
        ),
    ] {
        let amount =
            flats.get(key).copied().unwrap_or(0.) + incarnon.base.get(key).copied().unwrap_or(0.);
        if amount != 0. {
            result.values.push((label.into(), amount, unit.into()));
        }
    }
    for (key, label) in [
        ("Faction Corpus", "Урон по Корпусу · множитель"),
        ("Faction Grineer", "Урон по Гринир · множитель"),
        ("Faction Infested", "Урон по Заражённым · множитель"),
        ("Faction Orokin", "Урон по Орокин · множитель"),
        ("Faction Murmur", "Урон по Шёпоту · множитель"),
        ("Faction Sentients", "Урон по Владеющим Разумом · множитель"),
        ("Faction Techrot", "Урон по Техроту · множитель"),
        ("Faction Scaldra", "Урон по Скальдре · множитель"),
    ] {
        if let Some(n) = multipliers.get(key) {
            result.values.push((label.into(), *n, "×".into()));
        }
    }
    if multipliers.keys().any(|k| k.starts_with("Faction ")) {
        result.mechanics.push("Фракционные множители показаны отдельно: нейтральный урон не подменяется выбранной целью".into());
    }
    if let Some(row) = result
        .values
        .iter_mut()
        .find(|(label, _, _)| label == "Сила четвёртой способности · бонус")
    {
        row.0 = "Сила четвёртой способности".into();
        row.1 = (100. * (1. + b("Ability Strength")) + row.1).max(0.);
    }
    if b("Status Damage") != 0. {
        result.mechanics.push(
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
        assert!(polarities("normal-0").contains(&"any"));
        assert_eq!(slot_cost(13, "vazarin", "any", false), 7);
        assert_eq!(slot_cost(13, "vazarin", "universal", false), 7);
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
        assert!(conflicts(
            &json!({"name":"Split Chamber"}),
            &json!({"name":"Galvanized Chamber"})
        ));
        assert!(conflicts(
            &json!({"name":"Umbral Intensify"}),
            &json!({"name":"Precision Intensify"})
        ));
        assert!(!conflicts(
            &json!({"name":"Transient Fortitude"}),
            &json!({"name":"Intensify"})
        ));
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
    fn verified_kinbound_set_effects_only_count_current_equipment() {
        let secondary = item(
            "Secondary",
            json!({"type":"Pistol","damage":{"impact":100},"fireRate":2.0}),
        );
        let mut c = new_config(&secondary);
        for (slot, name, line) in [
            ("normal-0", "Kinbound Hornet Strike", "+220% Damage"),
            ("normal-1", "Kinbound Gunslinger", "+132% Fire Rate"),
        ] {
            let mut p = placed(
                name,
                "PISTOL",
                6,
                10,
                json!([line, "x1.33 Damage to Sentients"]),
            );
            p["mod"]["modSet"] = "/Lotus/Upgrades/Mods/Sets/Alliance/AllianceSetMod".into();
            p["mod"]["modSetValues"] = json!([0.25, 0.5]);
            c["slots"][slot] = p;
        }
        let stats = stats(&secondary, &c);
        assert!((stats.damage["impact"] - 375.).abs() < 1e-6);
        assert!((value(&stats, "Темп атак") - 5.3).abs() < 1e-6);
        assert!((value(&stats, "Урон по Владеющим Разумом · множитель") - 1.825).abs() < 1e-6);
    }
    #[test]
    fn verified_gladiator_combo_starts_at_zero_extra_for_one_x() {
        let melee = item(
            "Melee",
            json!({"type":"Sword","damage":{"slash":100},"criticalChance":0.2,"criticalMultiplier":2,"fireRate":1.0}),
        );
        let mut c = new_config(&melee);
        let mut p = placed(
            "Gladiator Might",
            "Melee",
            2,
            5,
            json!(["+60% Critical Damage"]),
        );
        p["mod"]["modSet"] = "/Lotus/Upgrades/Mods/Sets/Gladiator/GladiatorSetMod".into();
        c["slots"]["normal-0"] = p;
        assert!((value(&stats(&melee, &c), "Критический шанс") - 20.).abs() < 1e-6);
        c["scenario"]["combo"] = 12.into();
        assert!((value(&stats(&melee, &c), "Критический шанс") - 42.).abs() < 1e-6);
    }
    #[test]
    fn verified_evasive_recovery_is_active_only_after_manual_parkour_event() {
        let frame = item("Warframes", json!({"health":370,"armor":240,"power":150}));
        let mut c = new_config(&frame);
        c["equipmentRank"] = 0.into();
        c["slots"]["normal-0"] = placed(
            "Evasive Recovery",
            "WARFRAME",
            2,
            5,
            json!(["+450 Armor and +30 Health Regen for 5s after parkour move"]),
        );
        assert!((value(&stats(&frame, &c), "Броня") - 240.).abs() < 1e-6);
        c["conditions"]["mod:normal-0:Evasive Recovery:active"]["stacks"] = 1.into();
        let active = stats(&frame, &c);
        assert!((value(&active, "Броня") - 690.).abs() < 1e-6);
        assert!((value(&active, "Регенерация здоровья") - 30.).abs() < 1e-6);
    }
    #[test]
    fn frame_stats_sets_and_conditional_effects() {
        let i = item("Warframes", json!({"health":370,"power":150}));
        let mut c = new_config(&i);
        c["equipmentRank"] = 0.into();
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
    fn ranked_tagged_elements_and_duplicate_imports() {
        let i = item(
            "Primary",
            json!({"type":"Rifle","damage":{"impact":40,"slash":60}}),
        );
        let mut c = new_config(&i);
        let mut m = placed(
            "Hellfire",
            "Rifle",
            1,
            1,
            json!(["+30% <DT_FIRE_COLOR>Heat"]),
        );
        m["mod"]["levelStats"][0]["stats"] = json!(["+15% <DT_FIRE_COLOR>Heat"]);
        place(&i, &mut c, None, "normal-0", m.clone()).unwrap();
        assert_eq!(stats(&i, &c).damage["heat"], 30.);
        c["slots"]["normal-0"]["rank"] = 0.into();
        assert_eq!(stats(&i, &c).damage["heat"], 15.);
        let mut variant = m.clone();
        variant["mod"]["name"] = "Primed Hellfire".into();
        assert!(place(&i, &mut c, None, "normal-1", variant.clone()).is_err());
        c["slots"]["normal-1"] = variant;
        c["slots"]["normal-2"] = placed(
            "Radiation",
            "Rifle",
            1,
            0,
            json!(["+60% <DT_RADIATION_COLOR>Radiation"]),
        );
        c["slots"]["normal-3"] = placed(
            "Conditional",
            "Rifle",
            1,
            0,
            json!(["On Kill:\\n+100% <DT_FIRE_COLOR>Heat for 20s."]),
        );
        let before = c.clone();
        let result = stats(&i, &c);
        assert_eq!(result.damage["heat"], 15.);
        assert_eq!(result.damage["radiation"], 60.);
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("Primed Hellfire"))
        );
        assert_eq!(c, before);
        let mut partial = json!({"slots":{"normal-0":{"mod":{"uniqueName":"Hellfire"},"rank":0}}});
        hydrate_catalog(&mut partial, |id| (id == "Hellfire").then_some(&m["mod"]));
        assert_eq!(partial["slots"]["normal-0"]["rank"], 0);
        assert_eq!(stats(&i, &imported(&i, &partial)).damage["heat"], 15.);
    }
    #[test]
    fn exilus_uses_verified_utility_field_without_accepting_regular_mods() {
        let i = item("Secondary", json!({"type":"Pistol"}));
        let utility = json!({"name":"Primed Pistol Ammo Mutation","uniqueName":"/Lotus/Upgrades/Mods/Pistol/Expert/WeaponPistolConvertAmmoModExpert","type":"Secondary Mod","compatName":"Pistol","isUtility":true});
        assert!(compatible(&i, &utility, "exilus").is_ok());
        let ordinary = json!({"name":"Hornet Strike","type":"Secondary Mod","compatName":"Pistol"});
        assert!(compatible(&i, &ordinary, "exilus").is_err());
        let mut explicit_not_exilus = utility.clone();
        explicit_not_exilus["isExilus"] = false.into();
        assert!(compatible(&i, &explicit_not_exilus, "exilus").is_err());
    }
    #[test]
    fn imported_riven_roll_is_never_replaced_by_generic_catalogue_record() {
        let generic = json!({"uniqueName":"/Lotus/GenericRiven","name":"Riven Mod","type":"Riven"});
        let mut c = json!({"slots":{"normal-0":{"rank":8,"mod":{"uniqueName":"/Lotus/GenericRiven","type":"Riven","rivenStats":{"positives":[{"stat":"Critical Chance","value":108.8}],"negatives":[]}}}}});
        let before = c.clone();
        hydrate_catalog(&mut c, |id| {
            (id == "/Lotus/GenericRiven").then_some(&generic)
        });
        assert_eq!(c, before);
    }
    #[test]
    fn verified_frame_rank_flat_regeneration_and_shield_gate_are_consistent() {
        let mut i = item(
            "Warframes",
            json!({"health":270,"shield":270,"armor":240,"power":100}),
        );
        i.id = "/Lotus/Powersuits/Excalibur/Excalibur".into();
        i.name = "Excalibur".into();
        let mut c = new_config(&i);
        let s = stats(&i, &c);
        assert_eq!(value(&s, "Здоровье"), 370.);
        assert_eq!(value(&s, "Щиты"), 370.);
        place(
            &i,
            &mut c,
            None,
            "normal-0",
            placed(
                "Regenerating Vitality",
                "WARFRAME",
                6,
                10,
                json!(["+75% Health", "+25 Health Regen/s"]),
            ),
        )
        .unwrap();
        place(
            &i,
            &mut c,
            None,
            "normal-1",
            placed(
                "Catalyzing Shields",
                "WARFRAME",
                6,
                3,
                json!([
                    "x0.20 Max Shield Capacity",
                    "1.33s Full Shield Gate immunity duration"
                ]),
            ),
        )
        .unwrap();
        let s = stats(&i, &c);
        assert_eq!(value(&s, "Здоровье"), 647.5);
        assert_eq!(value(&s, "Щиты"), 74.);
        assert_eq!(value(&s, "Регенерация здоровья"), 25.);
        assert_eq!(value(&s, "Неуязвимость при полном сбитии щитов"), 1.33);
        c["equipmentRank"] = 0.into();
        assert_eq!(value(&stats(&i, &c), "Здоровье"), 472.5);
        c["equipmentRank"] = 12.into();
        assert!(stats(&i, &c).warnings.iter().any(|w| w.contains("Ранг 12")));
    }
    #[test]
    fn actual_author_spliced_riven_keeps_rank_roll_and_drain() {
        let i = item(
            "Secondary",
            json!({"type":"Pistol","damage":{"viral":2},"criticalChance":0.16,"criticalMultiplier":1.8,"fireRate":3.33,"multishot":4}),
        );
        let raw = json!({"rank":8,"mod":{"uniqueName":"/riven","name":"Riven Mod","type":"Riven","polarity":"naramon","baseDrain":18,"fusionLimit":8,"rivenStats":{"checkedAgainstRanges":true,"positives":[{"stat":"Fire Rate","value":80.6},{"stat":"Blast Damage","value":101.5},{"stat":"Multishot","value":145.1}],"negatives":[{"stat":"Weapon Recoil","value":-88.8}]}}});
        let c = imported(&i, &json!({"slots":{"normal-0":raw}}));
        assert_eq!(raw_drain(&raw), Some(18));
        assert_eq!(raw_drain(&c["slots"]["normal-0"]), Some(18));
        assert_eq!(
            c["slots"]["normal-0"]["mod"]["nexusRivenSource"],
            raw["mod"]
        );
        let stat = stats(&i, &c);
        assert!((stat.damage["blast"] - 2.03).abs() < 1e-8);
        assert!((value(&stat, "Мультивыстрел · множитель") - 9.804).abs() < 1e-8);
        assert!((value(&stat, "Темп атак") - 3.33 * 1.806).abs() < 1e-8);
        let mut unknown = raw.clone();
        unknown["rank"] = 7.into();
        assert!(fx::imported_riven(&i, &unknown).is_none());
    }
    #[test]
    fn flat_punch_through_and_faction_bonuses_and_acuity_are_separate_from_neutral_dps() {
        let i = item(
            "Primary",
            json!({"type":"Rifle","damage":{"impact":40,"slash":60},"criticalChance":0.2,"criticalMultiplier":2,"fireRate":5,"multishot":2,"punchThrough":0}),
        );
        let mut c = new_config(&i);
        for (slot, name, lines) in [
            (
                "normal-0",
                "Shred",
                json!(["+1.2 Punch Through", "+30% Fire Rate"]),
            ),
            ("normal-1", "Bane", json!(["x1.55 Damage to Grineer"])),
            (
                "normal-2",
                "Primary Acuity",
                json!([
                    "+350% Weak Point Damage",
                    "+350% Weak Point Critical Chance. Multishot cannot be modified."
                ]),
            ),
            ("normal-3", "Split Chamber", json!(["+90% Multishot"])),
            (
                "normal-4",
                "Spectral Serration",
                json!(["+330% Damage while Invisible"]),
            ),
        ] {
            place(&i, &mut c, None, slot, placed(name, "Rifle", 1, 0, lines)).unwrap();
        }
        let s = stats(&i, &c);
        assert_eq!(value(&s, "Пронзание навылет"), 1.2);
        assert_eq!(value(&s, "Урон по Гринир · множитель"), 1.55);
        assert_eq!(value(&s, "Мультивыстрел · множитель"), 2.);
        assert_eq!(value(&s, "Урон / снаряд"), 100.);
        assert_eq!(value(&s, "Критический шанс слабой точки · бонус"), 350.);
        c["scenario"]["invisible"] = true.into();
        assert!((value(&stats(&i, &c), "Урон / снаряд") - 430.).abs() < 1e-8);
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
    #[test]
    #[ignore = "optional audit of current locally cached public catalogue"]
    fn current_catalogue_stats_audit() {
        let path = std::env::var("NEXUS_CATALOG_AUDIT")
            .expect("set NEXUS_CATALOG_AUDIT to a public catalogue JSON export");
        let items: Vec<CatalogItem> =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let mods: Vec<_> = items
            .iter()
            .filter(|item| item.category == "Mods")
            .collect();
        let equipment: Vec<_> = items
            .iter()
            .filter(|item| category(item) != "unsupported")
            .collect();
        let mut complete = 0;
        let mut checked_ranks = 0;
        let mut direct = 0;
        let mut unparsed = 0;
        let mut tagged = 0;
        let mut duplicate_checks = 0;
        let mut unsupported = BTreeMap::<String, usize>::new();
        for m in &mods {
            let Some(max) = m.data["fusionLimit"].as_u64() else {
                continue;
            };
            if m.data["levelStats"]
                .as_array()
                .is_some_and(|r| r.len() > max as usize)
            {
                complete += 1;
            }
            for rank in 0..=max.min(20) {
                if !m.data["levelStats"][rank as usize]["stats"].is_array() {
                    continue;
                }
                checked_ranks += 1;
                let lines = fx::lines(&m.data, rank as usize);
                for (line, raw) in lines.iter().zip(
                    m.data["levelStats"][rank as usize]["stats"]
                        .as_array()
                        .unwrap(),
                ) {
                    let text = line
                        .trim_end_matches(" (x2 for Heavy Attacks)")
                        .trim_end_matches(" (x2 for Bows)");
                    if effect(text).is_some() {
                        direct += 1;
                        if raw.as_str().is_some_and(|raw| raw.contains("<DT_")) {
                            tagged += 1;
                        }
                    } else if text.starts_with(['+', '-'])
                        && text.contains('%')
                        && !text.contains('\n')
                    {
                        unparsed += 1;
                        if let Some((_, name)) = text.split_once('%') {
                            *unsupported.entry(name.trim().to_owned()).or_default() += 1;
                        }
                    }
                }
            }
            let Some(i) = equipment
                .iter()
                .find(|i| compatible(i, &m.data, "normal-0").is_ok())
            else {
                continue;
            };
            let mut c = new_config(i);
            let p = json!({"mod":m.data,"rank":max.min(20)});
            if place(i, &mut c, None, "normal-0", p.clone()).is_ok() {
                assert!(
                    place(i, &mut c, None, "normal-1", p).is_err(),
                    "duplicate {}",
                    m.name
                );
                duplicate_checks += 1;
            }
        }
        println!(
            "catalogue mods={} equipment={} complete_rank_arrays={} checked_ranks={} supported_direct_lines={} formerly_tagged_lines={} other_signed_percent_lines={} duplicate_placements_rejected={}",
            mods.len(),
            equipment.len(),
            complete,
            checked_ranks,
            direct,
            tagged,
            unparsed,
            duplicate_checks
        );
        let mut missing: Vec<_> = unsupported.into_iter().collect();
        missing.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        println!(
            "largest unsupported labels {:?}",
            &missing[..missing.len().min(12)]
        );
        for (equipment_name, mod_id_suffix, label, expected_factor) in [
            ("Excalibur", "/AvatarHealthMaxMod", "Здоровье", 2.0),
            (
                "Nova",
                "/AvatarAbilityDurationModExpert",
                "Длительность",
                1.55,
            ),
            ("Braton", "/WeaponDamageAmountMod", "Урон / снаряд", 2.65),
            ("Lex", "/WeaponDamageAmountMod", "Урон / снаряд", 3.2),
            ("Skana", "/WeaponMeleeDamageMod", "Урон / снаряд", 2.2),
            ("Odonata", "/ArchwingSuitAbilityRangeMod", "Радиус", 1.6),
            ("Dethcube", "/SentinelShieldMaxMod", "Щиты", 3.5),
            (
                "Imperator",
                "/ArchwingRifleDamageAmountMod",
                "Урон / снаряд",
                2.0,
            ),
            ("Veritux", "/ArchwingMeleeDamageMod", "Урон / снаряд", 2.1),
            ("Sweeper", "/WeaponDamageAmountMod", "Урон / снаряд", 1.9),
        ] {
            let i = equipment.iter().find(|i| i.name == equipment_name).unwrap();
            let m = mods
                .iter()
                .find(|m| {
                    m.id.ends_with(mod_id_suffix) && compatible(i, &m.data, "normal-0").is_ok()
                })
                .unwrap();
            let max = m.data["fusionLimit"].as_u64().unwrap();
            let mut c = new_config(i);
            let base = value(&stats(i, &c), label);
            place(i, &mut c, None, "normal-0", json!({"mod":m.data,"rank":0})).unwrap();
            let rank0 = value(&stats(i, &c), label);
            c["slots"]["normal-0"]["rank"] = max.into();
            let full = value(&stats(i, &c), label);
            assert!(
                full > rank0 && rank0 > base,
                "{equipment_name} {} {base} {rank0} {full}",
                m.name
            );
            assert!(
                (full / base - expected_factor).abs() < 1e-5,
                "{equipment_name} {} expected {expected_factor}, got {}",
                m.name,
                full / base
            );
            println!(
                "{equipment_name} / {}: {base:.3} -> {rank0:.3} -> {full:.3} {label}",
                m.name
            );
        }
    }
}
