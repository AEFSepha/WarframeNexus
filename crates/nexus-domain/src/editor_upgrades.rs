//! Versioned, explicit Archon shard and subsumed-ability rules.
use crate::{
    catalog::CatalogItem,
    editor,
    editor_effects::{Mode, Resolution},
};
use serde_json::{Value, json};

pub const COLORS: &[(&str, &str)] = &[
    ("crimson", "Багровый"),
    ("azure", "Лазурный"),
    ("amber", "Янтарный"),
    ("violet", "Фиолетовый"),
    ("topaz", "Топазовый"),
    ("emerald", "Изумрудный"),
];
pub const EFFECTS: &[(&str, &str, &str)] = &[
    ("crimson", "strength", "Сила +10%"),
    ("crimson", "duration", "Длительность +10%"),
    ("crimson", "melee_crit", "Крит. урон ближнего боя +25%"),
    ("crimson", "primary_status", "Статус основного оружия +25%"),
    (
        "crimson",
        "secondary_crit",
        "Крит. шанс вторичного оружия +25%",
    ),
    ("azure", "health", "Здоровье +150"),
    ("azure", "shield", "Щиты +150"),
    ("azure", "armor", "Броня +150"),
    ("azure", "energy", "Энергия +50"),
    ("azure", "regen", "Регенерация здоровья +5/с"),
    ("amber", "casting", "Скорость каста +25%"),
    ("amber", "parkour", "Паркур +15%"),
    ("amber", "spawn", "Энергия при появлении +30% максимума"),
    ("amber", "health_orb", "Эффективность сфер здоровья +100%"),
    ("amber", "energy_orb", "Эффективность сфер энергии +50%"),
    (
        "violet",
        "electric_ability",
        "Урон способностей по цели с Электричеством +10%",
    ),
    (
        "violet",
        "electric_weapon",
        "Электричество основного оружия +30%, +10% за подходящий осколок",
    ),
    (
        "violet",
        "energy_crit",
        "Крит. урон ближнего боя +25%; ×2 при энергии >500",
    ),
    (
        "violet",
        "equilibrium",
        "Сферы: 20% здоровья в энергию и энергии в здоровье",
    ),
    (
        "topaz",
        "blast_health",
        "Здоровье за убийства Взрывом, предел +300",
    ),
    (
        "topaz",
        "blast_shield",
        "Восстановление щитов за убийство Взрывом +5",
    ),
    (
        "topaz",
        "heat_crit",
        "Крит. шанс вторичного оружия за убийства с Огнём, предел +50%",
    ),
    (
        "topaz",
        "radiation_ability",
        "Урон способностей по цели с Радиацией +10%",
    ),
    ("emerald", "toxin_damage", "Урон статуса Токсин +30%"),
    ("emerald", "toxin_heal", "Лечение за тик статуса Токсин +2"),
    (
        "emerald",
        "corrosive_ability",
        "Урон способностей по цели с Коррозией +10%",
    ),
    ("emerald", "corrosive_cap", "Максимум стаков Коррозии +2"),
];
pub const ABILITIES: &[(&str, &str)] = &[
    ("roar", "Roar · Рёв"),
    ("eclipse", "Eclipse · Затмение"),
    ("nourish", "Nourish · Поглощение"),
    ("empower", "Empower · Усиление"),
    (
        "infested_mobility",
        "Infested Mobility · Заражённая мобильность",
    ),
    ("warcry", "Warcry · Боевой клич"),
    ("defy", "Defy · Непокорность"),
    ("elemental_ward", "Elemental Ward · Элементальный страж"),
    ("pillage", "Pillage · Грабёж"),
    ("xatas_whisper", "Xata’s Whisper · Шёпот Ксата"),
    ("shooting_gallery", "Shooting Gallery · Тир"),
    ("wrathful_advance", "Wrathful Advance · Гневное наступление"),
    ("parasitic_armor", "Parasitic Armor · Паразитная броня"),
    ("molt", "Molt · Линька"),
    ("fire_walker", "Fire Walker · Огненный шаг"),
    (
        "energized_munitions",
        "Energized Munitions · Энергетические боеприпасы",
    ),
    ("gloom", "Gloom · Мрак"),
    ("null_star", "Null Star · Звезда пустоты"),
    ("terrify", "Terrify · Устрашение"),
    ("tharros_strike", "Tharros Strike · Удар Тарроса"),
    ("fire_blast", "Fire Blast · Огненный взрыв"),
    ("breach_surge", "Breach Surge · Всплеск пробоя"),
    ("dispensary", "Dispensary · Диспенсарий"),
    ("condemn", "Condemn · Осуждение"),
    ("spellbind", "Spellbind · Оковы чар"),
    ("blood_altar", "Blood Altar · Кровавый алтарь"),
    ("well_of_life", "Well of Life · Источник жизни"),
    ("rest_rage", "Rest & Rage · Покой и ярость"),
    ("ophanim_eyes", "Ophanim Eyes · Глаза офаним"),
    ("lycaths_hunt", "Lycath’s Hunt · Охота Ликата"),
    ("evade", "Evade · Уклонение"),
    ("fractured_blast", "Fractured Blast · Расколотый взрыв"),
    ("sentient_wrath", "Sentient Wrath · Гнев Владеющих Разумом"),
    ("wyrd_scythes", "Wyrd Scythes · Коса Вирд"),
    (
        "hideous_resistance",
        "Hideous Resistance · Чудовищная устойчивость",
    ),
    (
        "voracious_metastasis",
        "Voracious Metastasis · Ненасытные метастазы",
    ),
    ("marked_for_death", "Marked for Death · Метка смерти"),
    ("rebuild_shields", "Rebuild Shields · Восстановление щитов"),
    ("perspicacity", "Perspicacity · Проницательность"),
    ("masters_summons", "Master’s Summons · Призыв хозяина"),
    (
        "expedite_suffering",
        "Expedite Suffering · Ускоренное страдание",
    ),
    ("sickening_pulse", "Sickening Pulse · Поражающий импульс"),
    ("golden_instinct", "Golden Instinct · Золотой инстинкт"),
];
pub fn supported(item: &CatalogItem) -> bool {
    matches!(
        editor::category(item),
        "warframes" | "primary" | "secondary" | "melee"
    )
}
/// Archon shards are installed on Warframes, never on a standalone weapon or other equipment.
pub fn supports_shards(item: &CatalogItem) -> bool {
    editor::category(item) == "warframes"
}
/// Retain old/imported payloads for lossless save/open, but do not permit edits to
/// these inert legacy fields. New shard selections are permitted on Warframes only.
pub fn validate_shard_edit(
    item: &CatalogItem,
    previous: &Value,
    next: &Value,
) -> Result<(), String> {
    if previous["externalShards"] != next["externalShards"]
        || (!supports_shards(item) && previous["shards"] != next["shards"])
    {
        return Err("Осколки Архонта устанавливаются только на варфреймы".into());
    }
    Ok(())
}
pub fn helminth_key(item: &CatalogItem) -> &'static str {
    if editor::category(item) == "warframes" {
        "helminth"
    } else {
        "externalHelminth"
    }
}
pub fn shard(color: &str, effect: &str) -> Value {
    json!({"nexusShard":true,"color":color,"effect":effect,"tauforged":false,"progress":0})
}
pub fn helminth(ability: &str) -> Value {
    json!({"nexusHelminth":true,"ability":ability,"slot":0,"active":false,"strength":100,"duration":100,"mode":"default","armor":0,"range":100,"efficiency":100,"enemies":0,"particles":0})
}
fn canonical(v: &Value) -> bool {
    v["nexusShard"] == true
}
fn valid_shard(v: &Value) -> bool {
    EFFECTS
        .iter()
        .any(|(color, id, _)| v["color"] == *color && v["effect"] == *id)
        && v["tauforged"].is_boolean()
        && v["progress"]
            .as_f64()
            .is_some_and(|n| (0. ..=100.).contains(&n))
}
/// Read an explicitly identified community shard without changing the saved payload.
/// No fuzzy matching: colour, quality and the effect must all be known.
pub fn normalized_shard(v: &Value) -> Option<Value> {
    if canonical(v) {
        return valid_shard(v).then(|| v.clone());
    }
    let color = match v["color"].as_str()?.to_ascii_lowercase().as_str() {
        "crimson" | "red" => "crimson",
        "azure" | "blue" => "azure",
        "amber" | "yellow" => "amber",
        "violet" | "purple" => "violet",
        "topaz" | "orange" => "topaz",
        "emerald" | "green" => "emerald",
        _ => return None,
    };
    let tau = v["tauforged"].as_bool()?;
    let raw = v["effect"].as_str().or_else(|| v["stat"].as_str())?;
    let effect = match (color, raw) {
        ("crimson", "Ability Strength") => "strength",
        ("crimson", "Ability Duration") => "duration",
        ("crimson", "Melee Critical Damage") => "melee_crit",
        ("crimson", "Primary Status Chance") => "primary_status",
        ("crimson", "Secondary Critical Chance") => "secondary_crit",
        ("azure", "Health") => "health",
        ("azure", "Shield Capacity" | "Shields") => "shield",
        ("azure", "Armor") => "armor",
        ("azure", "Energy Max" | "Energy") => "energy",
        ("azure", "Health Regeneration") => "regen",
        ("amber", "Casting Speed") => "casting",
        ("amber", "Parkour Velocity") => "parkour",
        ("amber", "Energy on Spawn") => "spawn",
        ("amber", "Health Orb Effectiveness") => "health_orb",
        ("amber", "Energy Orb Effectiveness") => "energy_orb",
        // Exact labels observed in community detail snapshots.
        ("violet", "Orb Conversion") => "equilibrium",
        ("violet", "Melee Critical Damage (Energy)") => "energy_crit",
        _ => {
            EFFECTS
                .iter()
                .find(|(c, id, _)| *c == color && *id == raw)?
                .1
        }
    };
    let mut result = shard(color, effect);
    result["tauforged"] = tau.into();
    result["progress"] = v["progress"]
        .as_f64()
        .filter(|n| (0. ..=100.).contains(n))
        .unwrap_or(0.)
        .into();
    Some(result)
}

/// The official violet critical bonus is 37% (74% above 500 energy), not 37.5%.
/// See https://www.warframe.com/en/patch-notes/pc/35-0-9.
fn violet_crit(tau: bool) -> f64 {
    if tau { 37. } else { 25. }
}

/// Actual per-shard magnitude, with the conditions/caps intact instead of a
/// base magnitude followed by a misleading generic Tau multiplier.
pub fn shard_bonus_label(v: &Value, english: bool) -> Option<String> {
    let v = normalized_shard(v)?;
    let tau = v["tauforged"] == true;
    let t = if tau { 1.5 } else { 1. };
    let n = |base: f64| (base * t).to_string();
    let lang = |ru: &str, en: &str| {
        if english {
            en.to_string()
        } else {
            ru.to_string()
        }
    };
    let (ru, en, magnitude, unit) = match v["effect"].as_str()? {
        "strength" => ("Сила", "Ability strength", n(10.), "%"),
        "duration" => ("Длительность", "Ability duration", n(10.), "%"),
        "melee_crit" => (
            "Крит. урон ближнего боя",
            "Melee critical damage",
            n(25.),
            "%",
        ),
        "primary_status" => (
            "Статус основного оружия",
            "Primary status chance",
            n(25.),
            "%",
        ),
        "secondary_crit" => (
            "Крит. шанс вторичного оружия",
            "Secondary critical chance",
            n(25.),
            "%",
        ),
        "health" => ("Здоровье", "Health", n(150.), ""),
        "shield" => ("Щиты", "Shields", n(150.), ""),
        "armor" => ("Броня", "Armor", n(150.), ""),
        "energy" => ("Энергия", "Energy", n(50.), ""),
        "regen" => (
            "Регенерация здоровья",
            "Health regeneration",
            n(5.),
            if english { "/s" } else { "/с" },
        ),
        "casting" => ("Скорость каста", "Casting speed", n(25.), "%"),
        "parkour" => ("Паркур", "Parkour velocity", n(15.), "%"),
        "spawn" => ("Энергия при появлении", "Energy on spawn", n(30.), "%"),
        "health_orb" => (
            "Эффективность сфер здоровья",
            "Health orb effectiveness",
            n(100.),
            "%",
        ),
        "energy_orb" => (
            "Эффективность сфер энергии",
            "Energy orb effectiveness",
            n(50.),
            "%",
        ),
        "electric_ability" => (
            "Урон способностей по цели с Электричеством",
            "Ability damage vs Electricity status",
            n(10.),
            "%",
        ),
        "electric_weapon" => {
            return Some(format!(
                "{} +{}%, +{}% {}",
                lang("Электричество основного оружия", "Primary Electricity"),
                n(30.),
                n(10.),
                lang(
                    "за багровый, лазурный или фиолетовый осколок",
                    "per Crimson, Azure or Violet shard"
                )
            ));
        }
        "energy_crit" => {
            return Some(format!(
                "{} +{}% / +{}% {}",
                lang("Крит. урон ближнего боя", "Melee critical damage"),
                violet_crit(tau),
                violet_crit(tau) * 2.,
                lang("при энергии >500", "if max energy >500")
            ));
        }
        "equilibrium" => ("Преобразование сфер", "Orb conversion", n(20.), "%"),
        "blast_health" => (
            "Здоровье за убийства Взрывом, предел",
            "Health from Blast kills, cap",
            n(300.),
            "",
        ),
        "blast_shield" => (
            "Щиты за убийство Взрывом",
            "Shields per Blast kill",
            n(5.),
            "",
        ),
        "heat_crit" => (
            "Крит. шанс вторичного оружия за убийства с Жаром, предел",
            "Secondary critical chance from Heat kills, cap",
            n(50.),
            "%",
        ),
        "radiation_ability" => (
            "Урон способностей по цели с Радиацией",
            "Ability damage vs Radiation status",
            n(10.),
            "%",
        ),
        "toxin_damage" => ("Урон тиков Токсина", "Toxin status damage", n(30.), "%"),
        "toxin_heal" => (
            "Лечение за тик Токсина",
            "Healing per Toxin tick",
            n(2.),
            "",
        ),
        "corrosive_ability" => (
            "Урон способностей по цели с Коррозией",
            "Ability damage vs Corrosive status",
            n(10.),
            "%",
        ),
        "corrosive_cap" => (
            "Максимум стаков Коррозии",
            "Max Corrosive stacks",
            n(2.),
            "",
        ),
        _ => return None,
    };
    Some(format!("{} +{magnitude}{unit}", lang(ru, en)))
}

fn valid_helminth(item: &CatalogItem, v: &Value) -> bool {
    let ability = v["ability"].as_str().unwrap_or("");
    let name = item.name.trim_end_matches(" Prime");
    let mode = v["mode"].as_str().unwrap_or("default");
    let mode_ok = match ability {
        "eclipse" => matches!(mode, "default" | "solar" | "lunar"),
        "elemental_ward" => matches!(mode, "default" | "heat" | "cold" | "electricity"),
        "rest_rage" => matches!(mode, "default" | "rest" | "rage"),
        _ => mode == "default",
    };
    mode_ok
        && (ability != "defy"
            || v["armor"]
                .as_f64()
                .is_some_and(|n| (0. ..=750.).contains(&n)))
        && ABILITIES.iter().any(|(id, _)| *id == ability)
        && v["active"].is_boolean()
        && v["slot"].as_u64().is_some_and(|n| n < 4)
        && ["strength", "duration"]
            .iter()
            .all(|k| v[*k].as_f64().is_some_and(|n| (0. ..=10000.).contains(&n)))
        && ["range", "efficiency"].iter().all(|key| {
            v[*key].is_null()
                || v[*key]
                    .as_f64()
                    .is_some_and(|n| (0. ..=10000.).contains(&n))
        })
        && [("enemies", 10.), ("particles", 1000.)]
            .iter()
            .all(|(key, max)| {
                v[*key].is_null()
                    || v[*key]
                        .as_f64()
                        .is_some_and(|n| (0. ..=*max).contains(&n) && n.fract() == 0.)
            })
        && !(editor::category(item) == "warframes"
            && crate::editor_helminth::source(ability).is_some_and(|source| {
                source == name || (source == "Excalibur" && name == "Excalibur Umbra")
            }))
        && !(editor::category(item) == "warframes"
            && ability == "parasitic_armor"
            && item.data["shield"].as_f64().unwrap_or(0.) <= 0.)
        && !(editor::category(item) == "warframes"
            && matches!(ability, "roar" | "eclipse")
            && match name {
                "Rhino" | "Mirage" | "Chroma" => v["slot"] != 2,
                "Octavia" => v["slot"] != 3,
                "Xaku" => v["slot"] != 0,
                _ => false,
            })
}
pub fn validate(item: &CatalogItem, c: &Value) -> Result<(), String> {
    // Legacy standalone equipment and external-shard payloads are intentionally
    // retained verbatim; validation must not make old builds impossible to edit/save.
    // They never contribute to calculations and cannot be changed in the editor.
    if supports_shards(item) {
        let v = &c["shards"];
        if let Some(rows) = v.as_array() {
            if rows.len() > 5 && rows.iter().any(canonical) {
                return Err("Можно установить только пять осколков Архонта".into());
            }
            for shard in rows.iter().filter(|v| canonical(v)) {
                if !valid_shard(shard) {
                    return Err("Некорректный осколок Архонта или область его действия".into());
                }
            }
        } else if v.is_object() && v["nexusShard"] == true {
            return Err("Осколки должны быть массивом слотов".into());
        }
    }
    for key in ["helminth", "externalHelminth"] {
        let v = &c[key];
        if v["nexusHelminth"] == true
            && (!supported(item) || key != helminth_key(item) || !valid_helminth(item, v))
        {
            return Err(
                "Недопустимая способность Гельминта, слот замены или параметры усиления".into(),
            );
        }
    }
    Ok(())
}
#[derive(Default)]
pub struct Upgrades {
    pub effects: Resolution,
    pub values: Vec<(String, f64, String)>,
}
impl Upgrades {
    pub(crate) fn add(&mut self, stat: &str, n: f64, flat: bool) {
        self.effects.effects.push((
            stat.into(),
            n,
            if flat { Mode::Flat } else { Mode::Percent },
        ));
    }
    pub(crate) fn value(&mut self, label: &str, n: f64, unit: &str) {
        if let Some(row) = self.values.iter_mut().find(|(key, _, _)| key == label) {
            row.1 += n;
        } else {
            self.values.push((label.into(), n, unit.into()));
        }
    }
}
pub fn shards(item: &CatalogItem, c: &Value, energy: f64, late: bool) -> Upgrades {
    let mut r = Upgrades::default();
    if !supports_shards(item) {
        return r;
    }
    if let Err(e) = validate(item, c) {
        r.effects.warnings.push(e);
        return r;
    }
    let rows = c["shards"].as_array().cloned().unwrap_or_default();
    let normal: Vec<_> = rows.iter().take(5).map(normalized_shard).collect();
    if !late && rows.len() > 5 {
        r.effects
            .warnings
            .push("Сверх пяти слотов осколки не учитываются".into());
    }
    let eligible = normal
        .iter()
        .flatten()
        .filter(|v| {
            canonical(v) && matches!(v["color"].as_str(), Some("crimson" | "azure" | "violet"))
        })
        .count() as f64;
    let mut ability = 0.;
    let mut cap = 0.;
    for (i, _raw) in rows
        .iter()
        .take(5)
        .enumerate()
        .filter(|(_, v)| !v.is_null())
    {
        let Some(v) = normal[i].as_ref() else {
            if !late {
                r.effects.warnings.push(format!(
                    "Осколок {}: импортированный эффект не распознан; выбери его вручную",
                    i + 1
                ));
            }
            continue;
        };
        let id = v["effect"].as_str().unwrap_or("");
        if (id == "energy_crit") != late {
            continue;
        }
        let t = if v["tauforged"] == true { 1.5 } else { 1. };
        let progress = v["progress"].as_f64().unwrap_or(0.) / 100.;
        let target = |key: &str| c["scenario"][key] == true;
        // These are bonuses supplied by this Warframe to its equipped weapons.
        // Display them on the Warframe; an independent weapon build is not linked
        // to an equipped Warframe and must not apply them directly.
        let mut weapon = |n: f64, label: &str| {
            r.value(label, n * 100., "%");
        };
        match id {
            "strength" => r.add("Ability Strength", 0.1 * t, false),
            "duration" => r.add("Ability Duration", 0.1 * t, false),
            "health" => r.add("Health", 150. * t, true),
            "shield" => r.add("Shield Capacity", 150. * t, true),
            "armor" => r.add("Armor", 150. * t, true),
            "energy" => r.add("Energy Max", 50. * t, true),
            "regen" => r.add("Health Regen", 5. * t, true),
            "melee_crit" => weapon(0.25 * t, "Осколки · крит. урон ближнего боя"),
            "primary_status" => weapon(0.25 * t, "Осколки · статус основного оружия"),
            "secondary_crit" => weapon(0.25 * t, "Осколки · крит. шанс вторичного оружия"),
            "electric_weapon" => weapon(
                (0.3 + 0.1 * eligible) * t,
                "Осколки · Электричество основного оружия",
            ),
            "energy_crit" => weapon(
                violet_crit(v["tauforged"] == true) / 100. * if energy > 500. { 2. } else { 1. },
                "Осколки · крит. урон ближнего боя",
            ),
            "heat_crit" => weapon(0.5 * t * progress, "Осколки · крит. шанс вторичного оружия"),
            "blast_health" => r.add("Health", 300. * t * progress, true),
            "casting" => {
                r.add("Casting Speed", 0.25 * t, false);
                r.value("Осколки · скорость каста", 25. * t, "%");
            }
            "parkour" => r.add("Parkour Velocity", 0.15 * t, false),
            "spawn" => r.value("Осколки · энергия при появлении", 30. * t, "% макс."),
            "health_orb" => r.value("Осколки · эффективность сфер здоровья", 100. * t, "%"),
            "energy_orb" => r.value("Осколки · эффективность сфер энергии", 50. * t, "%"),
            "equilibrium" => {
                r.value("Сфера здоровья → энергия", 20. * t, "%");
                r.value("Сфера энергии → здоровье", 20. * t, "%");
            }
            "blast_shield" => r.value(
                "Восстановление щитов за убийство Взрывом",
                5. * t,
                "/событие",
            ),
            "toxin_heal" => r.value("Лечение за тик Токсина", 2. * t, "/тик"),
            "toxin_damage" => r.value("Осколки · урон тиков Токсина", 30. * t, "%"),
            "corrosive_cap" => cap += 2. * t,
            "electric_ability" if target("targetElectricity") => ability += 0.1 * t,
            "radiation_ability" if target("targetRadiation") => ability += 0.1 * t,
            "corrosive_ability" if target("targetCorrosive") => ability += 0.1 * t,
            _ => {}
        }
        let condition = match id {
            "electric_ability" | "radiation_ability" | "corrosive_ability" => {
                let active = match id {
                    "electric_ability" => target("targetElectricity"),
                    "radiation_ability" => target("targetRadiation"),
                    _ => target("targetCorrosive"),
                };
                if active {
                    " · условие включено".into()
                } else {
                    " · условие не включено".into()
                }
            }
            "blast_health" | "heat_crit" => format!(" · накоплено {}% предела", progress * 100.),
            "energy_crit" => format!(
                " · сейчас +{}%",
                violet_crit(v["tauforged"] == true) * if energy > 500. { 2. } else { 1. }
            ),
            _ => String::new(),
        };
        r.effects.applied.push(format!(
            "Осколок {} · {}{}{condition}",
            i + 1,
            shard_bonus_label(v, false).unwrap_or_else(|| id.into()),
            if t > 1. {
                " · Тау-кованый"
            } else {
                ""
            }
        ));
    }
    if ability != 0. {
        r.value("Осколки · урон способностей по цели", ability * 100., "%");
    }
    if cap != 0. {
        r.value("Предел стаков Коррозии", 10. + cap, "");
    }
    if !late
        && normal.iter().flatten().any(|v| {
            canonical(v)
                && matches!(
                    v["effect"].as_str(),
                    Some(
                        "toxin_damage"
                            | "electric_ability"
                            | "radiation_ability"
                            | "corrosive_ability"
                            | "blast_shield"
                            | "equilibrium"
                            | "toxin_heal"
                            | "corrosive_cap"
                    )
                )
        })
    {
        r.effects.warnings.push("События, тики статусов, урон способностей и броня цели не симулируются: соответствующие бонусы осколков показаны отдельно от burst DPS".into());
    }
    r
}
pub fn resolve_helminth(
    item: &CatalogItem,
    c: &Value,
    scaling: crate::editor_helminth::Scaling,
) -> Upgrades {
    let crate::editor_helminth::Scaling {
        strength, duration, ..
    } = scaling;
    let mut r = Upgrades::default();
    if let Err(e) = validate(item, c) {
        r.effects.warnings.push(e);
        return r;
    }
    if editor::category(item) != "warframes"
        && c["helminth"].as_object().is_some_and(|o| !o.is_empty())
    {
        r.effects.warnings.push("Импортированный Гельминт варфрейма сохранён; для расчёта оружия выбери внешнее усиление вручную".into());
    }
    let v = &c[helminth_key(item)];
    if v.is_null() || v.as_object().is_some_and(|o| o.is_empty()) {
        return r;
    }
    if v["nexusHelminth"] != true {
        r.effects
            .warnings
            .push("Гельминт: импортированная способность не распознана; выбери её вручную".into());
        return r;
    }
    if v["active"] != true {
        return r;
    }
    let frame = editor::category(item) == "warframes";
    let s = if frame {
        strength
    } else {
        v["strength"].as_f64().unwrap_or(100.) / 100.
    }
    .max(0.);
    let d = if frame {
        duration
    } else {
        v["duration"].as_f64().unwrap_or(100.) / 100.
    }
    .max(0.);
    let id = v["ability"].as_str().unwrap_or("");
    let mut seconds = None;
    match id {
        "nourish" => {
            if !frame {
                r.add("Viral", 0.45 * s, false);
            }
            r.value("Nourish · дополнительный Вирусный урон", 45. * s, "%");
            r.value("Nourish · множитель получения энергии", 1. + 0.6 * s, "×");
            r.effects.warnings.push("Nourish: взрыв при попадании и получение энергии событиями не симулируются; лечение оригинальной способности Grendel не переносится".into());
            seconds = Some(25.);
        }
        "roar" | "eclipse" => {
            if id == "eclipse" && v["mode"] == "lunar" {
                r.value(
                    "Eclipse · снижение входящего урона",
                    (75. * s).clamp(0., 75.),
                    "%",
                );
                r.effects.warnings.push("Тёмная Eclipse: снижение урона показано отдельно; эффективное здоровье не симулируется".into());
            } else {
                if !frame {
                    r.effects
                        .effects
                        .push(("Final Damage".into(), 0.3 * s, Mode::FinalDamage));
                }
                r.value("Гельминт · множитель урона оружия", 1. + 0.3 * s, "×");
                if id == "roar" {
                    r.value("Roar · множитель урона способностей", 1. + 0.3 * s, "×");
                }
                r.effects.warnings.push("Гельминт: рассчитан прямой урон оружия; тики статусов, двойное применение Roar и урон конкретных способностей не симулируются".into());
            }
            seconds = Some(if id == "roar" { 30. } else { 25. });
        }
        "empower" => {
            if frame {
                r.add("Ability Strength", 0.5, false);
            }
            r.value("Empower · сила следующего применения", 50., "п.п.");
            r.effects.warnings.push("Empower: +50 п.п. только для следующего применения способности; бонус не масштабируется силой и не усиливает оружие напрямую".into());
        }
        "infested_mobility" => {
            if frame {
                r.add("Sprint Speed", 0.6 * s, false);
                r.add("Parkour Velocity", 0.3 * s, false);
            }
            r.value("Infested Mobility · спринт", 60. * s, "%");
            r.value("Infested Mobility · паркур", 30. * s, "%");
            seconds = Some(8.);
        }
        "warcry" => {
            if frame {
                r.add("Armor", 0.5 * s, false);
            } else if editor::category(item) == "melee" {
                r.add("Attack Speed", 0.3 * s, false);
            }
            r.value("Warcry · броня от базовой", 50. * s, "%");
            r.value("Warcry · скорость ближнего боя", 30. * s, "%");
            seconds = Some(20.);
        }
        "defy" => {
            let armor = v["armor"].as_f64().unwrap_or(0.);
            if frame {
                r.add("Armor", armor, true);
            }
            r.value("Defy · накопленная броня", armor, "");
            seconds = Some(25.);
            r.effects.warnings.push("Defy: фактически накопленная броня задаётся вручную (0–750); поглощение/ответный урон и неуязвимость не симулируются. Сила не умножает уже накопленную броню повторно".into());
        }
        "elemental_ward" => {
            let (stat, n, label) = match v["mode"].as_str().unwrap_or("default") {
                "cold" => ("Armor", 1.45, "Elemental Ward · броня от базовой"),
                "electricity" => ("Shield Capacity", 0.3, "Elemental Ward · щиты от базовых"),
                _ => ("Health", 0.55, "Elemental Ward · здоровье от базового"),
            };
            if frame {
                r.add(stat, n * s, false);
            }
            r.value(label, n * s * 100., "%");
            seconds = Some(25.);
            r.effects.warnings.push("Elemental Ward: рассчитана прибавка от базового параметра; ответный урон и аура не симулируются".into());
        }
        "pillage" => {
            r.value(
                "Pillage · снятие брони/щитов за применение",
                (25. * s).clamp(0., 100.),
                "%",
            );
            r.effects.warnings.push("Pillage: процент снятия показан за одно применение; броня врага, возврат щитов, сверхщиты и повторные импульсы не добавлены к DPS/максимуму щитов".into());
        }
        _ => crate::editor_helminth::resolve(&mut r, item, v, scaling),
    }
    if let Some(seconds) = seconds {
        r.value("Гельминт · длительность усиления", seconds * d, "с");
    }
    r.effects
        .applied
        .push(format!("Гельминт · {id} · сила {:.1}%", s * 100.));
    r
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
    fn stat(i: &CatalogItem, c: &Value, label: &str) -> f64 {
        editor::stats(i, c)
            .values
            .into_iter()
            .find(|(k, _, _)| k == label)
            .unwrap_or_else(|| panic!("missing {label}"))
            .1
    }
    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.000001, "{a} != {b}");
    }
    fn equip(c: &mut Value, slot: &str, name: &str) {
        let m = item(name).data;
        let rank = m["fusionLimit"].as_u64().unwrap();
        c["slots"][slot] = json!({"mod":m,"rank":rank});
    }
    fn set(i: &CatalogItem, c: &mut Value, rows: Vec<Value>) {
        assert!(supports_shards(i));
        c["shards"] = rows.into();
    }
    fn tau(mut v: Value) -> Value {
        v["tauforged"] = true.into();
        v
    }
    fn active(i: &CatalogItem, c: &mut Value, id: &str) {
        let mut h = helminth(id);
        h["active"] = true.into();
        c[helminth_key(i)] = h;
    }
    #[test]
    fn azure_flats_follow_percent_mods_and_feed_battery() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Steel Fiber");
        equip(&mut c, "normal-1", "Vitality");
        set(
            &i,
            &mut c,
            vec![
                tau(shard("azure", "armor")),
                shard("azure", "health"),
                tau(shard("azure", "energy")),
            ],
        );
        crate::editor_effects::equip_arcane(&i, &mut c, 0, item("Arcane Battery").data, false)
            .unwrap();
        close(stat(&i, &c, "Броня"), 705.);
        close(stat(&i, &c, "Здоровье"), 890.);
        close(stat(&i, &c, "Энергия"), 436.5);
    }
    #[test]
    fn five_tau_crimson_strength_stack_and_drive_helminth() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(&i, &mut c, vec![tau(shard("crimson", "strength")); 5]);
        active(&i, &mut c, "roar");
        close(stat(&i, &c, "Сила"), 175.);
        close(stat(&i, &c, "Гельминт · множитель урона оружия"), 1.525);
        set(&i, &mut c, vec![tau(shard("crimson", "duration")); 5]);
        close(stat(&i, &c, "Гельминт · длительность усиления"), 52.5);
    }
    #[test]
    fn violet_equipped_weapon_bonus_is_reported_on_its_warframe_only() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(
            &i,
            &mut c,
            vec![
                tau(shard("violet", "electric_weapon")),
                shard("azure", "health"),
                shard("crimson", "duration"),
                shard("amber", "casting"),
                shard("emerald", "toxin_heal"),
            ],
        );
        close(
            stat(&i, &c, "Осколки · Электричество основного оружия"),
            90.,
        );
        let gun = item("Braton");
        let mut weapon = editor::new_config(&gun);
        let baseline = editor::stats(&gun, &weapon);
        weapon["externalShards"] = c["shards"].clone();
        let stats = editor::stats(&gun, &weapon);
        assert_eq!(stats.damage, baseline.damage);
        assert_eq!(stats.values, baseline.values);
        assert_eq!(stats.applied, baseline.applied);
    }
    #[test]
    fn violet_strict_energy_threshold_and_fractional_tau_crit() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(
            &i,
            &mut c,
            vec![tau(shard("violet", "energy_crit")), shard("azure", "armor")],
        );
        close(stat(&i, &c, "Осколки · крит. урон ближнего боя"), 37.);
        crate::editor_effects::equip_arcane(&i, &mut c, 0, item("Arcane Battery").data, false)
            .unwrap();
        crate::editor_effects::equip_arcane(&i, &mut c, 1, item("Arcane Tanker").data, false)
            .unwrap();
        for f in crate::editor_effects::all_conditions(&c)
            .into_iter()
            .filter(|f| f.source == "Arcane Tanker")
        {
            c["conditions"][f.key]["stacks"] = 1.into();
        }
        close(stat(&i, &c, "Энергия"), 627.);
        close(stat(&i, &c, "Осколки · крит. урон ближнего боя"), 74.);
    }
    #[test]
    fn topaz_progress_is_explicit_and_never_uses_event_healing_as_max_stats() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        let mut health = tau(shard("topaz", "blast_health"));
        health["progress"] = 50.into();
        set(
            &i,
            &mut c,
            vec![
                health,
                shard("topaz", "blast_shield"),
                tau(shard("emerald", "toxin_heal")),
                shard("violet", "equilibrium"),
            ],
        );
        close(stat(&i, &c, "Здоровье"), 595.);
        close(stat(&i, &c, "Щиты"), 370.);
        close(stat(&i, &c, "Энергия"), 150.);
        close(stat(&i, &c, "Лечение за тик Токсина"), 3.);
        let mut c = editor::new_config(&i);
        let mut crit = tau(shard("topaz", "heat_crit"));
        crit["progress"] = 100.into();
        set(&i, &mut c, vec![crit]);
        close(stat(&i, &c, "Осколки · крит. шанс вторичного оружия"), 75.);
    }
    #[test]
    fn target_gates_and_corrosive_cap_are_warframe_readouts() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(
            &i,
            &mut c,
            vec![
                shard("violet", "electric_ability"),
                tau(shard("topaz", "radiation_ability")),
                tau(shard("emerald", "corrosive_cap")),
                shard("emerald", "toxin_damage"),
            ],
        );
        assert!(
            !editor::stats(&i, &c)
                .values
                .iter()
                .any(|(k, _, _)| k == "Осколки · урон способностей по цели")
        );
        c["scenario"]["targetElectricity"] = true.into();
        c["scenario"]["targetRadiation"] = true.into();
        close(stat(&i, &c, "Осколки · урон способностей по цели"), 25.);
        close(stat(&i, &c, "Предел стаков Коррозии"), 13.);
    }
    #[test]
    fn legacy_equipment_shards_are_inert_preserved_and_cannot_be_added_or_edited() {
        for name in ["Braton", "Lato", "Skana"] {
            let item = item(name);
            let mut legacy = editor::new_config(&item);
            let original = legacy.clone();
            assert!(!supports_shards(&item));
            legacy["externalShards"] = json!([
                tau(shard("crimson", "secondary_crit")),
                shard("violet", "electric_weapon")
            ]);
            legacy["shards"] =
                json!([{"color":"legacy","stat":"unknown"}, shard("azure", "health")]);
            assert!(validate_shard_edit(&item, &original, &legacy).is_err());
            assert!(validate(&item, &legacy).is_ok());
            let mut updated = legacy.clone();
            updated["label"] = "Updated config".into();
            assert!(validate_shard_edit(&item, &legacy, &updated).is_ok());
            assert!(validate(&item, &updated).is_ok());
            let baseline = editor::stats(&item, &original);
            let actual = editor::stats(&item, &updated);
            assert_eq!(actual.values, baseline.values);
            assert_eq!(actual.damage, baseline.damage);
            assert_eq!(actual.applied, baseline.applied);
            assert!(shards(&item, &legacy, 1000., true).values.is_empty());
            updated["externalShards"][0]["tauforged"] = false.into();
            assert!(validate_shard_edit(&item, &legacy, &updated).is_err());
        }
        let frame = item("Excalibur");
        let current = editor::new_config(&frame);
        let mut next = current.clone();
        next["shards"] = json!([shard("azure", "health")]);
        assert!(validate_shard_edit(&frame, &current, &next).is_ok());
        assert!(validate(&frame, &next).is_ok());
    }
    #[test]
    fn roar_and_eclipse_multiply_modded_direct_damage_and_dps() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Serration");
        let base = stat(&i, &c, "Урон / снаряд");
        let dps = stat(&i, &c, "Условный burst DPS");
        for id in ["roar", "eclipse"] {
            active(&i, &mut c, id);
            c["externalHelminth"]["strength"] = 200.into();
            close(stat(&i, &c, "Урон / снаряд"), base * 1.6);
            close(stat(&i, &c, "Условный burst DPS"), dps * 1.6);
        }
        c["externalHelminth"]["active"] = false.into();
        close(stat(&i, &c, "Урон / снаряд"), base);
    }
    #[test]
    fn nourish_adds_combined_viral_and_uses_subsumed_energy_multiplier() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        active(&i, &mut c, "nourish");
        c["externalHelminth"]["strength"] = 200.into();
        c["slots"]["normal-0"] = json!({"rank":0,"mod":{"name":"Heat fixture","compatName":"Rifle","fusionLimit":0,"levelStats":[{"stats":["+90% Heat"]}]}});
        let s = editor::stats(&i, &c);
        close(s.damage["viral"], 21.6);
        close(s.damage["heat"], 21.6);
        close(stat(&i, &c, "Nourish · множитель получения энергии"), 2.2);
        close(stat(&i, &c, "Урон / снаряд"), 67.2);
    }
    #[test]
    fn source_shards_are_resolved_without_changing_original_and_only_for_frames() {
        let mut i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["shards"] = json!([
            {"stat":"Orb Conversion","color":"violet","tauforged":true},
            {"stat":"Melee Critical Damage (Energy)","color":"violet","tauforged":true},
            {"stat":"Armor","color":"azure","tauforged":true},
            {"stat":"Ability Strength","color":"crimson","tauforged":false},
            {"stat":"Ability Strength","color":"azure","tauforged":true}
        ]);
        let raw = c.clone();
        close(stat(&i, &c, "Броня"), 465.);
        close(stat(&i, &c, "Сила"), 110.);
        close(stat(&i, &c, "Сфера здоровья → энергия"), 30.);
        close(stat(&i, &c, "Осколки · крит. урон ближнего боя"), 37.);
        assert_eq!(c, raw);
        assert!(normalized_shard(&c["shards"][4]).is_none());
        assert!(normalized_shard(&json!({"stat":"Armor","color":"blue"})).is_none());
        assert_eq!(
            shard_bonus_label(&c["shards"][2], false).as_deref(),
            Some("Броня +225")
        );
        assert!(
            shard_bonus_label(&c["shards"][1], true)
                .unwrap()
                .contains("+74%")
        );
        for name in ["Nova", "Rhino Prime"] {
            i.name = name.into();
            close(stat(&i, &c, "Сила"), 110.);
        }
        let gun = item("Braton");
        assert!(shards(&gun, &c, 1000., true).values.is_empty());
    }

    #[test]
    fn unknown_imports_survive_and_warn_without_silent_bonuses() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        c["shards"] = json!([{"color":"red","stat":"+999999 damage"}]);
        c["helminth"] = json!({"0":{"name":"unknown","source":"author"}});
        validate(&i, &c).unwrap();
        let s = editor::stats(&i, &c);
        assert!(
            s.warnings
                .iter()
                .any(|w| w.contains("Осколок 1") && w.contains("не распознан"))
        );
        assert!(
            s.warnings
                .iter()
                .any(|w| w.contains("Гельминт") && w.contains("не распознана"))
        );
        close(stat(&i, &c, "Сила"), 100.);
    }
    #[test]
    fn invalid_slots_scopes_ranks_and_original_abilities_are_rejected() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(&i, &mut c, vec![shard("azure", "armor"); 6]);
        assert!(validate(&i, &c).is_err());
        set(&i, &mut c, vec![shard("azure", "strength")]);
        assert!(validate(&i, &c).is_err());
        set(&i, &mut c, vec![shard("azure", "armor")]);
        c["shards"][0]["tauforged"] = json!("yes");
        assert!(validate(&i, &c).is_err());
        c["shards"] = json!([]);
        active(&i, &mut c, "roar");
        c["helminth"]["slot"] = 4.into();
        assert!(validate(&i, &c).is_err());
        let mut rhino = i.clone();
        rhino.name = "Rhino Prime".into();
        c["helminth"]["slot"] = 2.into();
        assert!(validate(&rhino, &c).is_err());
        active(&i, &mut c, "eclipse");
        assert!(validate(&rhino, &c).is_err());
        c["helminth"]["slot"] = 2.into();
        validate(&rhino, &c).unwrap();
        let gun = item("Braton");
        assert!(validate(&gun, &c).is_err());
    }
    #[test]
    fn every_registered_shard_is_selectable_and_tau_readouts_stack() {
        let i = item("Excalibur");
        for (color, id, _) in EFFECTS {
            let mut c = editor::new_config(&i);
            set(&i, &mut c, vec![shard(color, id)]);
            validate(&i, &c).unwrap();
            assert!(!editor::stats(&i, &c).applied.is_empty(), "{id}");
        }
        let mut c = editor::new_config(&i);
        set(
            &i,
            &mut c,
            vec![shard("amber", "casting"), tau(shard("amber", "casting"))],
        );
        close(stat(&i, &c, "Осколки · скорость каста"), 62.5);
    }
    #[test]
    fn warcry_armor_feeds_battery_and_melee_speed_only_buffs_melee() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Steel Fiber");
        set(
            &i,
            &mut c,
            vec![
                tau(shard("crimson", "strength")),
                tau(shard("azure", "armor")),
            ],
        );
        active(&i, &mut c, "warcry");
        crate::editor_effects::equip_arcane(&i, &mut c, 0, item("Arcane Battery").data, false)
            .unwrap();
        close(stat(&i, &c, "Броня"), 240. * 2.575 + 225.);
        close(stat(&i, &c, "Энергия"), 150. + (240. * 2.575 + 225.) * 0.3);
        close(stat(&i, &c, "Гельминт · длительность усиления"), 20.);
        let gun = item("Braton");
        let mut c = editor::new_config(&gun);
        active(&gun, &mut c, "warcry");
        c["externalHelminth"]["strength"] = 200.into();
        close(stat(&gun, &c, "Темп атак"), 8.75);
        let melee = item("Skana");
        let mut c = editor::new_config(&melee);
        let base = stat(&melee, &c, "Темп атак");
        active(&melee, &mut c, "warcry");
        c["externalHelminth"]["strength"] = 200.into();
        close(stat(&melee, &c, "Темп атак"), base * 1.6);
    }
    #[test]
    fn ward_modes_use_updated_base_percentages_and_do_not_multiply_shard_flats() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        equip(&mut c, "normal-0", "Vitality");
        set(
            &i,
            &mut c,
            vec![shard("azure", "health"), tau(shard("azure", "armor"))],
        );
        active(&i, &mut c, "elemental_ward");
        close(stat(&i, &c, "Здоровье"), 370. * 2.55 + 150.);
        c["helminth"]["mode"] = "cold".into();
        close(stat(&i, &c, "Здоровье"), 890.);
        close(stat(&i, &c, "Броня"), 240. * 2.45 + 225.);
        c["helminth"]["mode"] = "electricity".into();
        close(stat(&i, &c, "Щиты"), 481.);
        c["helminth"]["mode"] = "toxin".into();
        assert!(validate(&i, &c).is_err());
    }
    #[test]
    fn defy_uses_actual_armor_once_caps_and_feeds_battery() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(&i, &mut c, vec![tau(shard("crimson", "strength")); 5]);
        active(&i, &mut c, "defy");
        c["helminth"]["armor"] = 750.into();
        crate::editor_effects::equip_arcane(&i, &mut c, 0, item("Arcane Battery").data, false)
            .unwrap();
        close(stat(&i, &c, "Броня"), 990.);
        close(stat(&i, &c, "Энергия"), 447.);
        c["helminth"]["armor"] = 751.into();
        assert!(validate(&i, &c).is_err());
    }
    #[test]
    fn empower_is_constant_next_cast_strength_and_mobility_uses_strength_duration() {
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        set(&i, &mut c, vec![tau(shard("crimson", "strength")); 5]);
        active(&i, &mut c, "empower");
        close(stat(&i, &c, "Сила"), 225.);
        active(&i, &mut c, "infested_mobility");
        close(stat(&i, &c, "Скорость"), 2.05);
        close(stat(&i, &c, "Бонус скорости паркура"), 52.5);
        let gun = item("Braton");
        let mut c = editor::new_config(&gun);
        active(&gun, &mut c, "empower");
        close(stat(&gun, &c, "Урон / снаряд"), 24.);
    }
    #[test]
    fn lunar_eclipse_and_pillage_are_capped_readouts_and_never_raise_weapon_dps() {
        let i = item("Braton");
        let mut c = editor::new_config(&i);
        active(&i, &mut c, "eclipse");
        c["externalHelminth"]["mode"] = "lunar".into();
        c["externalHelminth"]["strength"] = 300.into();
        close(stat(&i, &c, "Eclipse · снижение входящего урона"), 75.);
        close(stat(&i, &c, "Урон / снаряд"), 24.);
        active(&i, &mut c, "pillage");
        c["externalHelminth"]["strength"] = 500.into();
        close(
            stat(&i, &c, "Pillage · снятие брони/щитов за применение"),
            100.,
        );
        close(stat(&i, &c, "Урон / снаряд"), 24.);
    }
    #[test]
    fn expanded_sources_cannot_subsume_their_original_ability_and_old_configs_still_load() {
        let mut i = item("Excalibur");
        for (name, id) in [
            ("Valkyr Prime", "warcry"),
            ("Wukong", "defy"),
            ("Chroma Prime", "elemental_ward"),
            ("Hildryn", "pillage"),
        ] {
            i.name = name.into();
            let mut c = editor::new_config(&i);
            active(&i, &mut c, id);
            assert!(validate(&i, &c).is_err());
        }
        let i = item("Excalibur");
        let mut c = editor::new_config(&i);
        active(&i, &mut c, "roar");
        c["helminth"].as_object_mut().unwrap().remove("mode");
        c["helminth"].as_object_mut().unwrap().remove("armor");
        validate(&i, &c).unwrap();
        close(stat(&i, &c, "Гельминт · множитель урона оружия"), 1.3);
    }
}
