//! Explicit scenario effects. No uptime averaging and no arbitrary percent extraction.
use crate::{catalog::CatalogItem, editor, editor_effects_ext as ext};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const RIVEN_STATS: &[&str] = &[
    "Damage",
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
    "Zoom",
    "Weapon Recoil",
    "Status Duration",
    "Projectile Speed",
    "Ammo Maximum",
    "Blast",
    "Radiation",
    "Gas",
    "Viral",
    "Corrosive",
    "Magnetic",
    "Status Damage",
    "Weak Point Damage",
    "Weak Point Critical Chance",
    "Ammo Efficiency",
    "Heavy Attack Damage",
    "Slam Damage",
    "Heavy Attack Wind Up Speed",
];
pub fn is_riven(m: &Value) -> bool {
    m["isRiven"].as_bool() == Some(true)
        || m["type"].as_str().is_some_and(|s| s.contains("Riven"))
        || m["nexusRiven"].is_object()
}
pub fn riven(
    item: &CatalogItem,
    stats: Vec<(String, f64)>,
    polarity: &str,
) -> Result<Value, String> {
    if !matches!(
        editor::category(item),
        "primary" | "secondary" | "melee" | "archgun" | "companion-weapons"
    ) {
        return Err("Riven доступен для оружия".into());
    }
    let levels=(0..=8).map(|rank|json!({"stats":stats.iter().map(|(key,n)|format!("{:+.2}% {key}",n*(rank as f64+1.)/9.)).collect::<Vec<_>>()})).collect::<Vec<_>>();
    let p = json!({"rank":8,"mod":{"uniqueName":format!("nexus:riven:{}",item.id),"name":format!("{} · Riven",item.name),"type":"Unveiled Riven Mod","compatName":item.name,"rarity":"Rare","polarity":polarity,"baseDrain":10,"fusionLimit":8,"isRiven":true,"levelStats":levels,"nexusRiven":{"weaponId":item.id,"stats":stats.into_iter().map(|(stat,value)|json!({"stat":stat,"value":value})).collect::<Vec<_>>()}}});
    validate_riven(item, &p)?;
    Ok(p)
}
/// Normalize only an authored, max-ranked community roll explicitly checked by its
/// source; generic catalogue templates and unknown lower-rank conventions stay inert.
/// U44.1 allows combined elemental traits. Authored current values are never rescaled.
pub fn imported_riven(item: &CatalogItem, placed: &Value) -> Option<Value> {
    let m = &placed["mod"];
    if m["uniqueName"] != "/riven"
        || !is_riven(m)
        || m["nexusRiven"].is_object()
        || m["fusionLimit"] != 8
        || placed["rank"] != 8
        || m["rivenStats"]["checkedAgainstRanges"] != true
        || !matches!(m["baseDrain"].as_i64(), Some(10 | 18))
    {
        return None;
    }
    let mut traits = Vec::new();
    for (group, positive) in [("positives", true), ("negatives", false)] {
        for row in m["rivenStats"][group].as_array()? {
            let raw = row["stat"].as_str()?;
            let key = match raw {
                "Impact Damage" => "Impact",
                "Puncture Damage" => "Puncture",
                "Slash Damage" => "Slash",
                "Heat Damage" => "Heat",
                "Cold Damage" => "Cold",
                "Electric Damage" | "Electricity Damage" => "Electricity",
                "Toxin Damage" => "Toxin",
                "Blast Damage" => "Blast",
                "Radiation Damage" => "Radiation",
                "Gas Damage" => "Gas",
                "Viral Damage" => "Viral",
                "Corrosive Damage" => "Corrosive",
                "Magnetic Damage" => "Magnetic",
                "Weakpoint Damage" => "Weak Point Damage",
                "Weakpoint Critical Chance" => "Weak Point Critical Chance",
                "Heavy Attack Windup Speed" => "Heavy Attack Wind Up Speed",
                raw => raw,
            };
            let value = row["value"].as_f64()?;
            if !RIVEN_STATS.contains(&key) || (value > 0.) != positive || value == 0. {
                return None;
            }
            traits.push((key.to_owned(), value));
        }
    }
    let mut exact = riven(item, traits, m["polarity"].as_str()?).ok()?;
    // Preserve the author payload including original reported drain as provenance.
    exact["mod"]["nexusRivenSource"] = m.clone();
    Some(exact)
}
pub fn validate_riven(item: &CatalogItem, p: &Value) -> Result<(), String> {
    let m = &p["mod"];
    let r = &m["nexusRiven"];
    if !r.is_object() {
        return Err("Не заданы фактические параметры Riven".into());
    }
    let rows = r["stats"].as_array().ok_or("Нет параметров Riven")?;
    let positive = rows
        .iter()
        .filter(|v| v["value"].as_f64().is_some_and(|n| n > 0.))
        .count();
    let negative = rows
        .iter()
        .filter(|v| v["value"].as_f64().is_some_and(|n| n < 0.))
        .count();
    let mut keys = BTreeSet::new();
    if r["weaponId"].as_str() != Some(item.id.as_str())
        || !(2..=3).contains(&positive)
        || negative > 1
        || rows.len() != positive + negative
        || p["rank"].as_u64().is_none_or(|n| n > 8)
        || m["baseDrain"] != 10
        || m["fusionLimit"] != 8
        || !["madurai", "vazarin", "naramon"].contains(&m["polarity"].as_str().unwrap_or(""))
    {
        return Err("Riven: нужны 2–3 бонуса, до одного штрафа, ранг 0–8 и точное оружие".into());
    }
    for row in rows {
        let stat = row["stat"].as_str().ok_or("Неизвестный параметр Riven")?;
        let v = row["value"].as_f64().ok_or("Некорректное число Riven")?;
        if !RIVEN_STATS.contains(&stat) || !keys.insert(stat) || !v.is_finite() || v.abs() > 10000.
        {
            return Err("Riven: повтор параметра или некорректное значение".into());
        }
        if (stat == "Multishot" && editor::category(item) == "melee")
            || (stat == "Attack Speed" && editor::category(item) != "melee")
            || (stat == "Fire Rate" && editor::category(item) == "melee")
        {
            return Err("Параметр Riven не соответствует классу оружия".into());
        }
    }
    Ok(())
}
pub fn arcane_slots(item: &CatalogItem) -> usize {
    match editor::category(item) {
        "warframes" => 2,
        "primary" | "secondary" | "melee" => 1,
        _ => 0,
    }
}
pub fn arcane_compatible(item: &CatalogItem, a: &Value, external: bool) -> bool {
    let typ = a["type"].as_str().unwrap_or("");
    if external {
        return matches!(
            editor::category(item),
            "primary" | "secondary" | "melee" | "archgun" | "companion-weapons"
        ) && typ == "Warframe Arcane";
    }
    match editor::category(item) {
        "warframes" => typ == "Warframe Arcane",
        "primary" => {
            typ == "Primary Arcane"
                || typ == "Shotgun Arcane" && item.data["type"] == "Shotgun"
                || typ == "Bow Arcane" && item.data["type"] == "Bow"
        }
        "secondary" => typ == "Secondary Arcane",
        "melee" => typ == "Melee Arcane",
        _ => false,
    }
}
pub fn equip_arcane(
    item: &CatalogItem,
    c: &mut Value,
    slot: usize,
    a: Value,
    external: bool,
) -> Result<(), String> {
    let max = if external { 2 } else { arcane_slots(item) };
    if slot >= max || !arcane_compatible(item, &a, external) {
        return Err("Мистификатор не подходит этому слоту".into());
    }
    let key = if external {
        "externalArcanes"
    } else {
        "arcanes"
    };
    let mut rows = c[key].as_array().cloned().unwrap_or_default();
    if rows
        .iter()
        .enumerate()
        .any(|(i, p)| i != slot && p["arcane"]["uniqueName"] == a["uniqueName"])
    {
        return Err("Этот мистификатор уже установлен".into());
    }
    rows.resize_with(max, || json!({}));
    let rank = a["levelStats"]
        .as_array()
        .map(|a| a.len().saturating_sub(1))
        .unwrap_or(0);
    rows[slot] = json!({"arcane":a,"rank":rank});
    c[key] = rows.into();
    Ok(())
}
#[derive(Clone, Debug)]
pub struct Conditional {
    pub key: String,
    pub source: String,
    pub trigger: String,
    pub stat: String,
    pub value: f64,
    pub max: u32,
    pub aiming: bool,
    pub shield: bool,
    pub mode: Mode,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    FinalDamage,
    ExtraHit,
    MovementSpeed,
    Percent,
    Flat,
    FinalCrit,
    Combo,
    StatusTypes,
    GunCo,
}
#[derive(Default)]
pub struct Resolution {
    pub effects: Vec<(String, f64, Mode)>,
    pub applied: Vec<String>,
    pub warnings: Vec<String>,
}
pub fn condition_gate(c: &Value, fx: &Conditional) -> bool {
    (!fx.aiming || c["scenario"]["aiming"] == true)
        && (!fx.shield || c["scenario"]["shields"] == true)
        && ext::gate(&fx.source).is_none_or(|gate| c["scenario"][gate] == true)
}
pub fn lines(m: &Value, rank: usize) -> Vec<String> {
    m["levelStats"][rank]["stats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| {
            let text = s.replace("\\n", "\n");
            let mut rest = text.as_str();
            let mut clean = String::new();
            while let Some(start) = rest.find("<DT_") {
                clean.push_str(&rest[..start]);
                let Some(end) = rest[start..].find('>') else {
                    clean.push_str(&rest[start..]);
                    return clean;
                };
                rest = &rest[start + end + 1..];
            }
            clean.push_str(rest);
            clean
        })
        .collect()
}
fn signed(s: &str) -> Option<(f64, &str)> {
    let i = s.find(['+', '-'])?;
    let s = &s[i..];
    let end = s
        .find(|c: char| !c.is_ascii_digit() && !matches!(c, '+' | '-' | '.'))
        .unwrap_or(s.len());
    Some((s[..end].parse::<f64>().ok()?, s[end..].trim()))
}
fn stack_cap(s: &str) -> u32 {
    s.split("Stacks up to ")
        .nth(1)
        .and_then(|s| s.split_once('x'))
        .and_then(|(n, _)| n.parse().ok())
        .unwrap_or(1)
}
// Names are canonical game-export names, not user labels. Unsupported text stays visible.
fn supported(name: &str, arcane: bool) -> bool {
    if ext::supports(name, arcane) {
        return true;
    }
    if arcane {
        matches!(
            name,
            "Primary Merciless"
                | "Secondary Merciless"
                | "Primary Deadhead"
                | "Secondary Deadhead"
                | "Primary Dexterity"
                | "Secondary Dexterity"
                | "Molt Augmented"
                | "Molt Efficiency"
                | "Molt Vigor"
                | "Arcane Guardian"
                | "Arcane Blessing"
                | "Arcane Avenger"
                | "Arcane Fury"
                | "Arcane Strike"
                | "Arcane Rage"
                | "Arcane Velocity"
                | "Arcane Acceleration"
                | "Arcane Awakening"
                | "Arcane Precision"
                | "Arcane Arachne"
                | "Cascadia Flare"
                | "Primary Frostbite"
                | "Melee Exposure"
        )
    } else {
        matches!(
            name,
            "Galvanized Chamber"
                | "Galvanized Diffusion"
                | "Galvanized Hell"
                | "Galvanized Aptitude"
                | "Galvanized Savvy"
                | "Galvanized Shot"
                | "Galvanized Scope"
                | "Galvanized Crosshairs"
                | "Argon Scope"
                | "Hydraulic Crosshairs"
                | "Bladed Rounds"
                | "Laser Sight"
                | "Shrapnel Shot"
                | "Berserker Fury"
                | "Blood Rush"
                | "Weeping Wounds"
                | "Condition Overload"
        )
    }
}
pub fn conditions(m: &Value, rank: usize, prefix: &str, arcane: bool) -> Vec<Conditional> {
    if let Some(rows) = ext::conditions(m, rank, prefix, arcane) {
        return rows;
    }
    let name = m["name"].as_str().unwrap_or("");
    if !supported(name, arcane) {
        return vec![];
    }
    let mut rows = Vec::new();
    let mut trigger = String::new();
    for line in lines(m, rank).join("\n").lines() {
        if line.starts_with("On ") || line.starts_with("While ") {
            trigger = line.split(':').next().unwrap_or(line).into();
        }
        let body = line
            .split_once(':')
            .map(|(_, s)| s)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(line)
            .trim();
        if arcane
            && !body.contains("for ")
            && !body.contains("Stacks")
            && !matches!(name, "Molt Vigor" | "Melee Exposure")
        {
            continue;
        }
        let manual = if name == "Melee Exposure" && body.starts_with("Gain ") {
            format!("+{}", body.trim_start_matches("Gain "))
        } else if name == "Molt Vigor" && body.starts_with(|c: char| c.is_ascii_digit()) {
            format!("+{body}")
        } else {
            body.to_owned()
        };
        let Some((n, tail)) = signed(&manual) else {
            continue;
        };
        let percent = tail.starts_with('%');
        let tail = tail.trim_start_matches('%').trim();
        let stat = RIVEN_STATS
            .iter()
            .chain(
                [
                    "Melee Damage",
                    "Ability Strength",
                    "Ability Duration",
                    "Armor",
                    "Max Health",
                    "Corrosive",
                ]
                .iter(),
            )
            .find(|key| tail.starts_with(**key))
            .copied();
        let Some(stat) = stat else {
            continue;
        };
        if trigger.is_empty()
            && !matches!(name, "Blood Rush" | "Weeping Wounds" | "Condition Overload")
        {
            continue;
        }
        let mode = match name {
            "Arcane Avenger" => Mode::FinalCrit,
            "Arcane Guardian" | "Arcane Blessing" => Mode::Flat,
            "Blood Rush" | "Weeping Wounds" => Mode::Combo,
            "Condition Overload" => Mode::StatusTypes,
            "Galvanized Aptitude" | "Galvanized Savvy" | "Galvanized Shot" => Mode::GunCo,
            _ => Mode::Percent,
        };
        let max = match name {
            "Blood Rush" | "Weeping Wounds" => 11,
            "Condition Overload" => 16,
            "Cascadia Flare" => 40,
            "Melee Exposure" => 4,
            _ => stack_cap(line),
        };
        // Direct Damage is deliberately handled below; it is not generic Damage.
        rows.push(Conditional {
            key: format!("{prefix}:{}", rows.len()),
            source: name.into(),
            trigger: if trigger.is_empty() {
                "Состояние цели / комбо".into()
            } else {
                trigger.clone()
            },
            stat: if stat == "Max Health" {
                "Health".into()
            } else {
                stat.into()
            },
            value: if percent { n / 100. } else { n },
            max,
            aiming: line.contains("when Aiming"),
            shield: false,
            mode,
        });
    }
    if matches!(
        name,
        "Galvanized Aptitude" | "Galvanized Savvy" | "Galvanized Shot"
    ) {
        let all = lines(m, rank).join("\n");
        if let Some(line) = all
            .lines()
            .find(|l| l.contains("Direct Damage per Status Type"))
            && let Some((n, _)) = signed(line)
        {
            rows.push(Conditional {
                key: format!("{prefix}:gun-co"),
                source: name.into(),
                trigger: "On Kill · прямое попадание".into(),
                stat: "Damage".into(),
                value: n / 100.,
                max: stack_cap(line),
                aiming: false,
                shield: false,
                mode: Mode::GunCo,
            });
        }
    }
    if name == "Molt Efficiency"
        && let Some(line) = lines(m, rank).first()
        && let Some(t) = line.split("Gain ").nth(1)
        && let Some((n, _)) = t.split_once('%')
        && let Ok(n) = n.parse::<f64>()
    {
        rows.push(Conditional {
            key: format!("{prefix}:shield"),
            source: name.into(),
            trigger: "Секунды с активными щитами".into(),
            stat: "Ability Duration".into(),
            value: n / 100.,
            max: 6,
            aiming: false,
            shield: true,
            mode: Mode::Percent,
        });
    }
    // Frostbite has two bonuses in one export sentence.
    if name == "Primary Frostbite" {
        let all = lines(m, rank).join("\n");
        if let Some(t) = all.split("and +").nth(1)
            && let Some((n, _)) = t.split_once('%')
            && let Ok(n) = n.parse::<f64>()
        {
            let key = rows
                .first()
                .map(|r| r.key.clone())
                .unwrap_or_else(|| format!("{prefix}:0"));
            rows.push(Conditional {
                key,
                source: name.into(),
                trigger: "On Cold Status Effect".into(),
                stat: "Multishot".into(),
                value: n / 100.,
                max: 40,
                aiming: false,
                shield: false,
                mode: Mode::Percent,
            });
        }
    }
    rows
}
pub fn all_conditions(c: &Value) -> Vec<Conditional> {
    let mut out = Vec::new();
    for (slot, p) in c["slots"].as_object().into_iter().flatten() {
        out.extend(conditions(
            &p["mod"],
            p["rank"].as_u64().unwrap_or(0) as usize,
            &format!(
                "mod:{slot}:{}",
                p["mod"]["uniqueName"].as_str().unwrap_or("unknown")
            ),
            false,
        ));
    }
    for key in ["arcanes", "externalArcanes"] {
        for (i, p) in c[key].as_array().into_iter().flatten().enumerate() {
            out.extend(conditions(
                &p["arcane"],
                p["rank"].as_u64().unwrap_or(0) as usize,
                &format!(
                    "{key}:{i}:{}",
                    p["arcane"]["uniqueName"].as_str().unwrap_or("unknown")
                ),
                true,
            ));
        }
    }
    out
}
fn scoped(item: &CatalogItem, name: &str, stat: &str) -> bool {
    let cat = editor::category(item);
    match name {
        "Arcane Fury" | "Arcane Strike" | "Arcane Blade Charger" => cat == "melee",
        "Arcane Primary Charger" | "Arcane Rise" => cat == "primary",
        "Arcane Tempo" => cat == "primary" && item.data["type"] == "Shotgun",
        "Arcane Momentum" => cat == "primary" && item.data["type"] == "Sniper",
        "Arcane Crepuscular" => {
            if stat == "Ability Strength" {
                cat == "warframes"
            } else {
                matches!(
                    cat,
                    "primary" | "secondary" | "melee" | "archgun" | "companion-weapons"
                )
            }
        }
        "Arcane Rage" | "Arcane Acceleration" => {
            cat == "primary" && (name != "Arcane Acceleration" || item.data["type"] != "Shotgun")
        }
        "Arcane Velocity" | "Arcane Awakening" | "Arcane Precision" => cat == "secondary",
        "Arcane Arachne" => matches!(cat, "primary" | "secondary"),
        "Arcane Guardian"
        | "Arcane Blessing"
        | "Molt Augmented"
        | "Molt Vigor"
        | "Molt Efficiency"
        | "Arcane Tanker"
        | "Arcane Ultimatum"
        | "Arcane Concentration"
        | "Arcane Ice Storm"
        | "Arcane Power Ramp"
        | "Arcane Reaper"
        | "Arcane Grace"
        | "Arcane Victory"
        | "Arcane Agility"
        | "Arcane Consequence"
        | "Arcane Phantasm" => cat == "warframes",
        "Arcane Avenger" => cat != "warframes",
        _ => true,
    }
}
pub fn resolve(item: &CatalogItem, c: &Value) -> Resolution {
    let mut out = Resolution::default();
    for fx in all_conditions(c) {
        if let Some(slot) = fx
            .key
            .strip_prefix("mod:")
            .and_then(|s| s.split(':').next())
            && editor::compatible(item, &c["slots"][slot]["mod"], slot).is_err()
        {
            continue;
        }
        if fx.key.starts_with("arcanes:") || fx.key.starts_with("externalArcanes:") {
            let mut parts = fx.key.split(':');
            let group = parts.next().unwrap_or("");
            let index = parts
                .next()
                .and_then(|i| i.parse::<usize>().ok())
                .unwrap_or(usize::MAX);
            let p = &c[group][index];
            if !arcane_compatible(item, &p["arcane"], group == "externalArcanes")
                || p["rank"].as_u64().unwrap_or(u64::MAX)
                    >= p["arcane"]["levelStats"]
                        .as_array()
                        .map(Vec::len)
                        .unwrap_or(0) as u64
            {
                continue;
            }
        }
        let requested = c["conditions"][&fx.key]["stacks"]
            .as_u64()
            .unwrap_or(0)
            .min(fx.max as u64) as u32;
        let stacks = match fx.mode {
            Mode::Combo => c["scenario"]["combo"].as_u64().unwrap_or(1).clamp(1, 12) as u32 - 1,
            Mode::StatusTypes => c["scenario"]["statusTypes"].as_u64().unwrap_or(0).min(16) as u32,
            _ => requested,
        };
        if stacks == 0 {
            continue;
        }
        if !condition_gate(c, &fx) {
            continue;
        }
        if !scoped(item, &fx.source, &fx.stat) {
            if fx.source == "Arcane Crepuscular" {
                continue;
            }
            out.warnings.push(format!(
                "{}: эффект не относится к параметрам этого снаряжения",
                fx.source
            ));
            continue;
        }
        let attack = c["attack"].as_u64().unwrap_or(0) as usize;
        if fx.mode == Mode::StatusTypes && item.data["attacks"][attack]["shot_type"] == "AoE" {
            continue;
        }
        let mut factor = stacks as f64;
        if fx.mode == Mode::GunCo {
            let attack = c["attack"].as_u64().unwrap_or(0) as usize;
            if item.data["attacks"][attack]["shot_type"] == "AoE" {
                continue;
            }
            if !matches!(
                c["scenario"]["gunCoMode"].as_str(),
                Some("additive" | "multiplicative")
            ) {
                out.warnings.push(format!(
                    "{}: выбери модель GunCO для этого оружия",
                    fx.source
                ));
                continue;
            }
            factor *= c["scenario"]["statusTypes"].as_u64().unwrap_or(0).min(16) as f64;
        }
        let mode = match fx.mode {
            Mode::Combo | Mode::StatusTypes => Mode::Percent,
            Mode::GunCo if c["scenario"]["gunCoMode"] == "additive" => Mode::Percent,
            m => m,
        };
        let n = if fx.stat == "Adaptation Resistance" {
            (fx.value * factor).min(0.9)
        } else {
            fx.value * factor
        };
        out.effects.push((fx.stat.clone(), n, mode));
        out.applied.push(format!(
            "{} · {} · {} × {} = {:+.2}{}",
            fx.source,
            fx.trigger,
            stacks,
            fx.stat,
            n * if mode == Mode::Flat { 1. } else { 100. },
            if mode == Mode::Flat { "" } else { "%" }
        ));
    }
    for key in ["arcanes", "externalArcanes"] {
        for p in c[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["arcane"].is_object())
        {
            let a = &p["arcane"];
            let rank = p["rank"].as_u64().unwrap_or(0) as usize;
            let name = a["name"].as_str().unwrap_or("Мистификатор");
            if !arcane_compatible(item, a, key == "externalArcanes")
                || rank >= a["levelStats"].as_array().map(Vec::len).unwrap_or(0)
            {
                out.warnings
                    .push(format!("{name}: несовместимый мистификатор или ранг"));
                continue;
            }
            if !supported(name, true) {
                out.warnings.push(format!(
                    "{name}: механизм пока не поддержан — {}",
                    lines(a, rank).join(" · ")
                ));
                continue;
            }
            if name == "Arcane Battery" && editor::category(item) != "warframes" {
                out.warnings
                    .push("Arcane Battery: меняет энергию варфрейма, а не параметры оружия".into());
            }
            if ext::supports(name, true)
                && name != "Arcane Battery"
                && conditions(a, rank, "probe", true).is_empty()
            {
                out.warnings
                    .push(format!("{name}: данные выбранного ранга не распознаны"));
            }
            // Only additional export entries represent always-on bonuses. The first
            // entry can repeat them, so never flatten/double-count the description.
            for line in lines(a, rank).iter().skip(1) {
                if let Some((stat, n)) = super::editor::effect(line) {
                    out.effects.push((stat.into(), n, Mode::Percent));
                    out.applied.push(format!("{name}: {line} · постоянно"));
                } else if !line.contains("Arcane Revive") {
                    out.warnings
                        .push(format!("{name}: дополнительный эффект не включён — {line}"));
                }
            }
        }
    }
    out
}
pub fn covered_mod(m: &Value) -> bool {
    supported(m["name"].as_str().unwrap_or(""), false)
}
pub(crate) fn unparsed_mod(m: &Value, rank: usize) -> bool {
    ext::supports(m["name"].as_str().unwrap_or(""), false)
        && conditions(m, rank, "probe", false).is_empty()
}
/// Effects depending on already modified frame attributes, never on a base stat.
pub(crate) fn derived(item: &CatalogItem, c: &Value, armor: f64) -> Resolution {
    let mut out = Resolution::default();
    if editor::category(item) != "warframes" {
        return out;
    }
    for p in c["arcanes"].as_array().into_iter().flatten() {
        let a = &p["arcane"];
        if a["name"] != "Arcane Battery" {
            continue;
        }
        let rank = p["rank"].as_u64().unwrap_or(u64::MAX) as usize;
        if !arcane_compatible(item, a, false)
            || rank >= a["levelStats"].as_array().map(Vec::len).unwrap_or(0)
        {
            continue;
        }
        if let Some(n) = ext::battery(a, rank, armor) {
            out.effects.push(("Energy Max".into(), n, Mode::Flat));
            out.applied.push(format!(
                "Arcane Battery · броня {armor:.2} → +{n:.2} энергии · постоянно"
            ));
        } else {
            out.warnings
                .push("Arcane Battery: данные выбранного ранга не распознаны".into());
        }
    }
    out
}
pub fn validate(item: &CatalogItem, c: &Value) -> Result<(), String> {
    let mut rivens = 0;
    for p in c["slots"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter(|p| is_riven(&p["mod"]))
    {
        rivens += 1;
        if p["mod"]["nexusRiven"].is_object() {
            validate_riven(item, p)?;
        }
    }
    if rivens > 1 {
        return Err("Разрешён только один Riven".into());
    }
    for key in ["arcanes", "externalArcanes"] {
        let Some(rows) = c[key].as_array() else {
            continue;
        };
        let max = if key == "arcanes" {
            arcane_slots(item)
        } else {
            2
        };
        if rows.len() > max {
            return Err("Слишком много слотов мистификаторов".into());
        }
        let mut ids = BTreeSet::new();
        for p in rows.iter().filter(|p| p["arcane"].is_object()) {
            let a = &p["arcane"];
            if !arcane_compatible(item, a, key == "externalArcanes")
                || p["rank"].as_u64().is_none_or(|r| {
                    r >= a["levelStats"].as_array().map(Vec::len).unwrap_or(0) as u64
                })
                || !ids.insert(a["uniqueName"].as_str().unwrap_or(""))
            {
                return Err("Неверный ранг, дубликат или совместимость мистификатора".into());
            }
        }
    }
    if c["conditions"].as_object().is_some_and(|o| o.len() > 128) {
        return Err("Слишком много условий".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(name: &str) -> CatalogItem {
        serde_json::from_str::<Vec<CatalogItem>>(include_str!(
            "../tests/fixtures/editor-effects.json"
        ))
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
    }
    fn equip(c: &mut Value, slot: &str, name: &str) {
        let m = item(name).data;
        let rank = m["fusionLimit"].as_u64().unwrap_or(0);
        c["slots"][slot] = json!({"mod":m,"rank":rank});
    }
    fn arc(i: &CatalogItem, c: &mut Value, slot: usize, name: &str, external: bool) {
        equip_arcane(i, c, slot, item(name).data, external).unwrap();
    }
    fn activate(c: &mut Value, source: &str, stacks: u64) {
        let keys = all_conditions(c)
            .into_iter()
            .filter(|f| f.source == source)
            .map(|f| f.key)
            .collect::<Vec<_>>();
        assert!(!keys.is_empty(), "missing condition {source}");
        for k in keys {
            c["conditions"][k]["stacks"] = stacks.into();
        }
    }
    fn stat(i: &CatalogItem, c: &Value, label: &str) -> f64 {
        editor::stats(i, c)
            .values
            .into_iter()
            .find(|(k, _, _)| k == label)
            .unwrap()
            .1
    }
    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.00001, "{a} != {b}");
    }
    #[test]
    fn unveiled_riven_rank_scaling_capacity_weapon_binding_and_one_per_weapon() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        let mut r = riven(
            &i,
            vec![
                ("Damage".into(), 150.),
                ("Critical Chance".into(), 100.),
                ("Zoom".into(), -30.),
            ],
            "madurai",
        )
        .unwrap();
        editor::place(&i, &mut c, None, "normal-0", r.clone()).unwrap();
        assert_eq!(editor::capacity(&i, &c).used, 18);
        close(stat(&i, &c, "Урон / снаряд"), 60.);
        close(stat(&i, &c, "Критический шанс"), 24.);
        assert!(editor::place(&i, &mut c, None, "normal-1", r.clone()).is_err());
        let mut wrong = i.clone();
        wrong.id.push_str("Prime");
        assert!(validate_riven(&wrong, &r).is_err());
        r["rank"] = 0.into();
        c["slots"]["normal-0"] = r;
        close(stat(&i, &c, "Урон / снаряд"), 28.);
        assert_eq!(editor::capacity(&i, &c).used, 10);
        assert!(
            riven(
                &i,
                vec![("Damage".into(), 100.), ("Damage".into(), 50.)],
                "madurai"
            )
            .is_err()
        );
        assert!(
            riven(
                &i,
                vec![("Damage".into(), f64::NAN), ("Critical Chance".into(), 50.)],
                "madurai"
            )
            .is_err()
        );
    }
    #[test]
    fn merciless_stacks_rank_and_passive_reload_are_not_double_counted() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Primary Merciless", false);
        close(stat(&i, &c, "Урон / снаряд"), 24.);
        close(stat(&i, &c, "Перезарядка"), 2. / 1.3);
        activate(&mut c, "Primary Merciless", 999);
        close(stat(&i, &c, "Урон / снаряд"), 110.4);
        close(stat(&i, &c, "Перезарядка"), 2. / 1.3);
        c["arcanes"][0]["rank"] = 0.into();
        close(stat(&i, &c, "Урон / снаряд"), 38.4);
        close(stat(&i, &c, "Перезарядка"), 2.);
        activate(&mut c, "Primary Merciless", 0);
        close(stat(&i, &c, "Урон / снаряд"), 24.);
    }
    #[test]
    fn avenger_is_added_after_percent_crit_and_increases_expected_dps() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        c["slots"]["normal-0"] = riven(
            &i,
            vec![("Damage".into(), 100.), ("Critical Chance".into(), 100.)],
            "madurai",
        )
        .unwrap();
        arc(&i, &mut c, 0, "Arcane Avenger", true);
        activate(&mut c, "Arcane Avenger", 1);
        close(stat(&i, &c, "Критический шанс"), 69.);
        close(
            stat(&i, &c, "Условный burst DPS"),
            48. * (1. + 0.69 * 0.6) * 8.75,
        );
        assert!(equip_arcane(&i, &mut c, 0, item("Arcane Avenger").data, false).is_err());
    }
    #[test]
    fn guardian_and_blessing_flat_bonuses_follow_percent_mods() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        equip(&mut c, "normal-0", "Steel Fiber");
        equip(&mut c, "normal-1", "Vitality");
        arc(&i, &mut c, 0, "Arcane Guardian", false);
        arc(&i, &mut c, 1, "Arcane Blessing", false);
        activate(&mut c, "Arcane Guardian", 1);
        activate(&mut c, "Arcane Blessing", 50);
        close(stat(&i, &c, "Броня"), 1380.);
        close(stat(&i, &c, "Здоровье"), 1740.);
        assert!(equip_arcane(&i, &mut c, 1, item("Arcane Guardian").data, false).is_err());
    }
    #[test]
    fn molt_effects_use_selected_stacks_and_require_shields() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        arc(&i, &mut c, 0, "Molt Augmented", false);
        arc(&i, &mut c, 1, "Molt Efficiency", false);
        activate(&mut c, "Molt Augmented", 250);
        activate(&mut c, "Molt Efficiency", 6);
        close(stat(&i, &c, "Сила"), 160.);
        close(stat(&i, &c, "Длительность"), 100.);
        c["scenario"]["shields"] = true.into();
        close(stat(&i, &c, "Длительность"), 136.);
        c["arcanes"][0]["rank"] = 0.into();
        close(stat(&i, &c, "Сила"), 110.);
    }
    #[test]
    fn galvanized_baseline_and_conditional_multishot_and_aiming_are_separate() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Galvanized Chamber");
        equip(&mut c, "normal-1", "Galvanized Scope");
        close(stat(&i, &c, "Мультивыстрел · множитель"), 1.8);
        activate(&mut c, "Galvanized Chamber", 5);
        close(stat(&i, &c, "Мультивыстрел · множитель"), 3.3);
        activate(&mut c, "Galvanized Scope", 99);
        close(stat(&i, &c, "Критический шанс"), 12.);
        c["scenario"]["aiming"] = true.into();
        close(stat(&i, &c, "Критический шанс"), 50.4);
        c["conditions"] = json!({});
        close(stat(&i, &c, "Мультивыстрел · множитель"), 1.8);
    }
    #[test]
    fn melee_combo_and_status_types_drive_three_independent_effects() {
        let i = item("Skana");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Blood Rush");
        equip(&mut c, "normal-1", "Weeping Wounds");
        equip(&mut c, "normal-2", "Condition Overload");
        close(stat(&i, &c, "Критический шанс"), 5.);
        close(stat(&i, &c, "Урон / снаряд"), 120.);
        c["scenario"] = json!({"combo":12,"statusTypes":3});
        close(stat(&i, &c, "Критический шанс"), 27.);
        close(stat(&i, &c, "Шанс статуса"), 86.4);
        close(stat(&i, &c, "Урон / снаряд"), 408.);
    }
    #[test]
    fn gunco_requires_explicit_model_and_never_affects_aoe() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Serration");
        equip(&mut c, "normal-1", "Galvanized Aptitude");
        activate(&mut c, "Galvanized Aptitude", 2);
        c["scenario"]["statusTypes"] = 3.into();
        close(stat(&i, &c, "Урон / снаряд"), 63.6);
        assert!(
            editor::stats(&i, &c)
                .warnings
                .iter()
                .any(|w| w.contains("GunCO"))
        );
        c["scenario"]["gunCoMode"] = "additive".into();
        close(stat(&i, &c, "Урон / снаряд"), 121.2);
        c["scenario"]["gunCoMode"] = "multiplicative".into();
        close(stat(&i, &c, "Урон / снаряд"), 216.24);
        c["attack"] = 2.into();
        close(stat(&i, &c, "Урон / снаряд"), 132.5);
    }
    #[test]
    fn frostbite_shared_stack_changes_both_bonuses_and_exposure_adds_combined_element() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Primary Frostbite", false);
        activate(&mut c, "Primary Frostbite", 40);
        close(stat(&i, &c, "Крит. множитель"), 3.52);
        close(stat(&i, &c, "Мультивыстрел · множитель"), 1.9);
        let i = item("Skana");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Melee Exposure", false);
        activate(&mut c, "Melee Exposure", 4);
        close(editor::stats(&i, &c).damage["corrosive"], 288.);
    }
    #[test]
    fn unsupported_arcanes_stay_visible_and_do_not_create_fake_stats() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        arc(&i, &mut c, 0, "Arcane Energize", false);
        assert!(
            editor::stats(&i, &c)
                .warnings
                .iter()
                .any(|w| w.contains("Arcane Energize"))
        );
        close(stat(&i, &c, "Энергия"), 100.);
        c["arcanes"][0] = json!({"arcane":item("Primary Merciless").data,"rank":5});
        activate(&mut c, "Primary Merciless", 12);
        assert!(validate(&i, &c).is_err());
        assert!(resolve(&i, &c).effects.is_empty());
    }
    #[test]
    fn condition_state_follows_drag_and_never_leaks_into_replacement() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Galvanized Chamber");
        activate(&mut c, "Galvanized Chamber", 5);
        let p = c["slots"]["normal-0"].clone();
        editor::place(&i, &mut c, Some("normal-0"), "normal-1", p).unwrap();
        close(stat(&i, &c, "Мультивыстрел · множитель"), 3.3);
        let m = item("Galvanized Scope").data;
        let rank = m["fusionLimit"].as_u64().unwrap();
        editor::place(&i, &mut c, None, "normal-1", json!({"mod":m,"rank":rank})).unwrap();
        c["scenario"]["aiming"] = true.into();
        close(stat(&i, &c, "Критический шанс"), 12.);
        let m = item("Galvanized Chamber").data;
        editor::place(&i, &mut c, None, "normal-1", json!({"mod":m,"rank":10})).unwrap();
        close(stat(&i, &c, "Мультивыстрел · множитель"), 1.8);
        arc(&i, &mut c, 0, "Primary Merciless", false);
        activate(&mut c, "Primary Merciless", 12);
        arc(&i, &mut c, 0, "Primary Frostbite", false);
        close(stat(&i, &c, "Крит. множитель"), 1.6);
    }
    #[test]
    fn negative_riven_crit_damage_affects_the_same_multiplier_in_stats_and_dps() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        c["slots"]["normal-0"] = riven(
            &i,
            vec![
                ("Damage".into(), 100.),
                ("Critical Chance".into(), 100.),
                ("Critical Damage".into(), -80.),
            ],
            "madurai",
        )
        .unwrap();
        close(stat(&i, &c, "Крит. множитель"), 0.32);
        close(
            stat(&i, &c, "Условный burst DPS"),
            48. * (0.76 + 0.24 * 0.32) * 8.75,
        );
    }
    #[test]
    fn new_catalog_rules_recognize_every_real_rank_without_reading_proc_chance() {
        let items: Vec<CatalogItem> =
            serde_json::from_str(include_str!("../tests/fixtures/editor-effects.json")).unwrap();
        let mut sources = 0;
        for i in items {
            let arcane = i.category == "Arcanes";
            if !ext::supports(&i.name, arcane) || i.name == "Arcane Battery" {
                continue;
            }
            sources += 1;
            for rank in 0..i.data["levelStats"].as_array().unwrap().len() {
                assert!(!lines(&i.data, rank).join(" ").contains("<DT_"));
                let effects = conditions(&i.data, rank, "test", arcane);
                assert!(!effects.is_empty(), "{} rank {rank}", i.name);
                let expected = if [
                    "Arcane Ice Storm",
                    "Arcane Reaper",
                    "Arcane Crepuscular",
                    "Primary Blight",
                    "Conjunction Voltage",
                    "Shotgun Vendetta",
                    "Motus Setup",
                    "Proton Jet",
                ]
                .contains(&i.name.as_str())
                {
                    2
                } else {
                    1
                };
                assert_eq!(effects.len(), expected, "{} rank {rank}", i.name);
                assert!(
                    effects
                        .iter()
                        .all(|f| f.value.is_finite() && f.value > 0. && f.max > 0)
                );
                assert!(effects.iter().all(|f| f.key == effects[0].key));
            }
        }
        assert_eq!(sources, 29);
        let m = item("Arcane Tempo").data;
        close(conditions(&m, 5, "test", true)[0].value, 0.9); // Not the 15% proc chance.
    }
    #[test]
    fn blight_and_voltage_apply_both_bonuses_with_one_counter() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Primary Blight", false);
        close(stat(&i, &c, "Крит. множитель"), 1.6);
        activate(&mut c, "Primary Blight", 1000);
        close(stat(&i, &c, "Крит. множитель"), 3.904);
        close(stat(&i, &c, "Мультивыстрел · множитель"), 1.72);
        c["arcanes"][0]["rank"] = 0.into();
        close(stat(&i, &c, "Крит. множитель"), 1.984);
        close(stat(&i, &c, "Мультивыстрел · множитель"), 1.12);
        let i = item("Lato");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Conjunction Voltage", false);
        activate(&mut c, "Conjunction Voltage", 40);
        close(stat(&i, &c, "Мультивыстрел · множитель"), 2.2);
        close(
            stat(&i, &c, "Перезарядка"),
            i.data["reloadTime"].as_f64().unwrap() / 1.6,
        );
    }
    #[test]
    fn ice_storm_uses_rank_specific_stack_cap_and_power_ramp_is_separate() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        arc(&i, &mut c, 0, "Arcane Ice Storm", false);
        arc(&i, &mut c, 1, "Arcane Power Ramp", false);
        activate(&mut c, "Arcane Ice Storm", 999);
        activate(&mut c, "Arcane Power Ramp", 4);
        close(stat(&i, &c, "Сила"), 176.);
        close(stat(&i, &c, "Длительность"), 140.);
        c["arcanes"][0]["rank"] = 0.into();
        close(stat(&i, &c, "Сила"), 156.);
        close(stat(&i, &c, "Длительность"), 120.);
        activate(&mut c, "Arcane Power Ramp", 0);
        close(stat(&i, &c, "Сила"), 120.);
    }
    #[test]
    fn battery_reads_modified_armor_including_flat_stacks_and_honors_cap_and_rank() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        equip(&mut c, "normal-0", "Steel Fiber");
        equip(&mut c, "normal-1", "Health Conversion");
        arc(&i, &mut c, 0, "Arcane Battery", false);
        arc(&i, &mut c, 1, "Arcane Guardian", false);
        close(stat(&i, &c, "Энергия"), 244.); // 100 + 480 * .3
        activate(&mut c, "Health Conversion", 3);
        activate(&mut c, "Arcane Guardian", 1);
        close(stat(&i, &c, "Броня"), 2730.);
        close(stat(&i, &c, "Энергия"), 919.);
        c["arcanes"][0]["rank"] = 0.into();
        close(stat(&i, &c, "Энергия"), 236.5);
        c["arcanes"][0]["rank"] = 5.into();
        arc(&i, &mut c, 1, "Arcane Tanker", false);
        activate(&mut c, "Arcane Tanker", 1);
        close(stat(&i, &c, "Броня"), 3030.);
        close(stat(&i, &c, "Энергия"), 1009.);
        let mut armored = i.clone();
        armored.data["armor"] = 10000.into();
        close(stat(&armored, &c, "Энергия"), 1100.);
        c["conditions"] = json!({});
        close(stat(&i, &c, "Энергия"), 244.);
    }
    #[test]
    fn crepuscular_requires_invisibility_and_adds_final_crit_after_mods_in_stats_and_dps() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        c["slots"]["normal-0"] = riven(
            &i,
            vec![("Critical Damage".into(), 100.), ("Damage".into(), 100.)],
            "madurai",
        )
        .unwrap();
        arc(&i, &mut c, 0, "Arcane Crepuscular", true);
        arc(&i, &mut c, 1, "Arcane Avenger", true);
        activate(&mut c, "Arcane Crepuscular", 1);
        activate(&mut c, "Arcane Avenger", 1);
        close(stat(&i, &c, "Крит. множитель"), 3.2);
        c["scenario"]["invisible"] = true.into();
        close(stat(&i, &c, "Крит. множитель"), 6.2);
        close(
            stat(&i, &c, "Условный burst DPS"),
            48. * (1. + 0.57 * 5.2) * 8.75,
        );
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        arc(&i, &mut c, 0, "Arcane Crepuscular", false);
        activate(&mut c, "Arcane Crepuscular", 1);
        c["scenario"]["invisible"] = true.into();
        close(stat(&i, &c, "Сила"), 130.);
    }
    #[test]
    fn overcharge_and_proton_do_not_apply_without_their_required_state() {
        let i = item("Lato");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Cascadia Overcharge", false);
        activate(&mut c, "Cascadia Overcharge", 1);
        c["scenario"]["shields"] = true.into();
        close(stat(&i, &c, "Критический шанс"), 10.);
        c["scenario"]["overshields"] = true.into();
        close(stat(&i, &c, "Критический шанс"), 40.);
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Proton Jet");
        activate(&mut c, "Proton Jet", 1);
        close(stat(&i, &c, "Критический шанс"), 12.);
        c["scenario"]["wallLatch"] = true.into();
        close(stat(&i, &c, "Критический шанс"), 26.4);
        close(stat(&i, &c, "Шанс статуса"), 13.2);
    }
    #[test]
    fn new_galvanized_melee_mods_keep_baseline_separate_from_kill_stacks() {
        let i = item("Skana");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Galvanized Steel");
        equip(&mut c, "normal-1", "Galvanized Elementalist");
        close(stat(&i, &c, "Критический шанс"), 10.5);
        close(stat(&i, &c, "Крит. множитель"), 1.5);
        activate(&mut c, "Galvanized Steel", 999);
        activate(&mut c, "Galvanized Elementalist", 999);
        close(stat(&i, &c, "Крит. множитель"), 3.3);
        close(stat(&i, &c, "Шанс статуса"), 35.2);
        close(stat(&i, &c, "Бонус урона статусов"), 80.);
        assert!(
            editor::stats(&i, &c)
                .mechanics
                .iter()
                .any(|w| w.contains("тяжёлом ударе"))
        );
        c["conditions"] = json!({});
        close(stat(&i, &c, "Крит. множитель"), 1.5);
    }
    #[test]
    fn conversion_mods_and_growing_power_only_buff_the_selected_cast() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        equip(&mut c, "aura-0", "Growing Power");
        equip(&mut c, "normal-0", "Energy Conversion");
        close(stat(&i, &c, "Сила"), 100.);
        activate(&mut c, "Growing Power", 1);
        activate(&mut c, "Energy Conversion", 1);
        close(stat(&i, &c, "Сила"), 175.);
        activate(&mut c, "Energy Conversion", 0);
        close(stat(&i, &c, "Сила"), 125.);
    }
    #[test]
    fn reaper_and_grace_regeneration_use_flat_and_modified_max_health_units() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["equipmentRank"] = 0.into();
        equip(&mut c, "normal-0", "Vitality");
        arc(&i, &mut c, 0, "Arcane Reaper", false);
        arc(&i, &mut c, 1, "Arcane Grace", false);
        activate(&mut c, "Arcane Reaper", 1);
        activate(&mut c, "Arcane Grace", 1);
        close(stat(&i, &c, "Броня"), 900.);
        close(stat(&i, &c, "Регенерация здоровья"), 56.4); // 24 + 540 * .06
        arc(&i, &mut c, 1, "Arcane Blessing", false);
        activate(&mut c, "Arcane Blessing", 50);
        close(stat(&i, &c, "Регенерация здоровья"), 24.);
    }
    #[test]
    fn shotgun_and_sniper_arcanes_are_scoped_and_multi_stats_do_not_double_count() {
        let i = item("Strun");
        let mut c = editor::new_config(&i);
        let base = stat(&i, &c, "Мультивыстрел · множитель");
        arc(&i, &mut c, 0, "Shotgun Vendetta", false);
        arc(&i, &mut c, 0, "Arcane Tempo", true);
        activate(&mut c, "Shotgun Vendetta", 1);
        activate(&mut c, "Arcane Tempo", 1);
        close(stat(&i, &c, "Мультивыстрел · множитель"), base * 2.8);
        close(
            stat(&i, &c, "Перезарядка"),
            i.data["reloadTime"].as_f64().unwrap() / 1.75,
        );
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        assert!(equip_arcane(&i, &mut c, 0, item("Shotgun Vendetta").data, false).is_err());
        arc(&i, &mut c, 0, "Arcane Tempo", true);
        activate(&mut c, "Arcane Tempo", 1);
        close(stat(&i, &c, "Темп атак"), 8.75);
        let i = item("Vectis");
        let mut c = editor::new_config(&i);
        arc(&i, &mut c, 0, "Arcane Momentum", true);
        activate(&mut c, "Arcane Momentum", 1);
        close(
            stat(&i, &c, "Перезарядка"),
            i.data["reloadTime"].as_f64().unwrap() / 2.5,
        );
    }
    #[test]
    fn changed_export_descriptions_warn_instead_of_guessing_a_percentage() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        let mut a = item("Primary Blight").data;
        a["levelStats"][5]["stats"] = json!(["On Hit: 99% chance for an unknown effect for 17s"]);
        equip_arcane(&i, &mut c, 0, a, false).unwrap();
        assert!(all_conditions(&c).is_empty());
        let s = editor::stats(&i, &c);
        assert!(
            s.warnings
                .iter()
                .any(|w| w.contains("Primary Blight") && w.contains("не распознаны"))
        );
        close(stat(&i, &c, "Крит. множитель"), 1.6);
        equip(&mut c, "normal-0", "Proton Jet");
        let rank = c["slots"]["normal-0"]["rank"].as_u64().unwrap() as usize;
        c["slots"]["normal-0"]["mod"]["levelStats"][rank]["stats"] = json!(["Unknown 80% effect"]);
        assert!(
            editor::stats(&i, &c)
                .warnings
                .iter()
                .any(|w| w.contains("Proton Jet") && w.contains("не распознаны"))
        );
    }
}
