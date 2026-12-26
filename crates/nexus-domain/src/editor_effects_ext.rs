//! Named export rules for effects which cannot be read as a single signed stat.
//! Values come from the selected catalog rank; trigger probabilities are not stats.
use crate::editor_effects::{Conditional, Mode, lines};
use serde_json::Value;

pub(crate) fn supports(name: &str, arcane: bool) -> bool {
    if arcane {
        matches!(
            name,
            "Arcane Tanker"
                | "Arcane Ultimatum"
                | "Arcane Blade Charger"
                | "Arcane Primary Charger"
                | "Arcane Rise"
                | "Arcane Tempo"
                | "Arcane Momentum"
                | "Arcane Concentration"
                | "Arcane Ice Storm"
                | "Arcane Power Ramp"
                | "Arcane Reaper"
                | "Arcane Grace"
                | "Arcane Victory"
                | "Arcane Agility"
                | "Arcane Consequence"
                | "Arcane Phantasm"
                | "Arcane Battery"
                | "Arcane Crepuscular"
                | "Fractalized Reset"
                | "Primary Blight"
                | "Conjunction Voltage"
                | "Shotgun Vendetta"
                | "Cascadia Overcharge"
        )
    } else {
        matches!(
            name,
            "Growing Power"
                | "Energy Conversion"
                | "Health Conversion"
                | "Galvanized Steel"
                | "Galvanized Elementalist"
                | "Motus Setup"
                | "Proton Jet"
                | "Galvanized Acceleration"
                | "Adaptation"
                | "Evasive Recovery"
        )
    }
}

// Anchors are selected per named rule. We never interpret the first number in
// arbitrary prose (which could be a proc chance, duration, distance or cap).
fn before(text: &str, anchor: &str) -> Option<f64> {
    text.split_once(anchor)?
        .0
        .split_whitespace()
        .last()?
        .trim_end_matches(['%', 'x'])
        .replace(',', "")
        .parse()
        .ok()
}
fn after(text: &str, anchor: &str) -> Option<f64> {
    let tail = text.split_once(anchor)?.1.trim_start();
    let end = tail
        .find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '+' | '-'))
        .unwrap_or(tail.len());
    tail[..end].replace(',', "").parse().ok()
}

pub(crate) fn gate(name: &str) -> Option<&'static str> {
    match name {
        "Cascadia Overcharge" => Some("overshields"),
        "Arcane Crepuscular" => Some("invisible"),
        "Proton Jet" => Some("wallLatch"),
        _ => None,
    }
}

pub(crate) fn conditions(
    m: &Value,
    rank: usize,
    prefix: &str,
    arcane: bool,
) -> Option<Vec<Conditional>> {
    let name = m["name"].as_str().unwrap_or("");
    if !supports(name, arcane) {
        return None;
    }
    let text = lines(m, rank).join("\n");
    let mut rows = vec![];
    let mut add = |stat: &str, value: Option<f64>, max, trigger: &str, mode| {
        if let Some(value) = value.filter(|n| n.is_finite() && max > 0) {
            rows.push(Conditional {
                // Multiple bonuses of one proc share a single stack control.
                key: format!("{prefix}:active"),
                source: name.into(),
                trigger: trigger.into(),
                stat: stat.into(),
                value: if mode == Mode::Percent {
                    value / 100.
                } else {
                    value
                },
                max,
                aiming: false,
                shield: false,
                mode,
            });
        }
    };
    use Mode::{Flat, Percent};
    match name {
        "Adaptation" => {
            // Damage-type-specific resistance, not a global DR multiplier.
            let value = before(&text, "Resistance to that Damage Type");
            let cap = after(&text, "Stacks up to ");
            if let (Some(value), Some(cap)) = (value, cap)
                && value > 0.
                && cap > 0.
                && cap <= 100.
            {
                let hits = (cap / value).ceil().clamp(1., 100.) as u32;
                add(
                    "Adaptation Resistance",
                    Some(value),
                    hits,
                    "Получение урона одного типа",
                    Percent,
                );
            }
        }
        "Galvanized Acceleration" => {
            if let Some((_, active)) = text.split_once("On Kill:") {
                let cap = after(active, "Stacks up to ")
                    .filter(|n| *n >= 1. && *n <= 8.)
                    .unwrap_or(0.) as u32;
                add(
                    "Projectile Speed",
                    before(active, "Projectile Speed"),
                    cap,
                    "Убийство",
                    Percent,
                );
                add(
                    "Beam Range",
                    before(active, "Beam Range"),
                    cap,
                    "Убийство",
                    Percent,
                );
            }
        }
        "Arcane Tanker" | "Arcane Ultimatum" => add(
            "Armor",
            before(&text, "Armor"),
            1,
            if name == "Arcane Tanker" {
                "Archgun экипирован"
            } else {
                "Убийство добиванием"
            },
            Flat,
        ),
        "Arcane Blade Charger" => add(
            "Melee Damage",
            before(&text, "Melee Damage"),
            1,
            "Убийство основным оружием",
            Percent,
        ),
        "Arcane Primary Charger" => add(
            "Damage",
            before(&text, "Primary Weapon Damage"),
            1,
            "Убийство в ближнем бою",
            Percent,
        ),
        "Arcane Rise" => add(
            "Damage",
            before(&text, "Damage"),
            1,
            "Перезарядка · активное усиление",
            Percent,
        ),
        "Arcane Tempo" => add(
            "Fire Rate",
            before(&text, "Fire Rate"),
            1,
            "Критическое попадание · дробовик",
            Percent,
        ),
        "Arcane Momentum" => add(
            "Reload Speed",
            before(&text, "Reload Speed"),
            1,
            "Критическое попадание · снайперская винтовка",
            Percent,
        ),
        "Arcane Concentration" => add(
            "Ability Duration",
            before(&text, "Ability Duration"),
            1,
            "Применение способности",
            Percent,
        ),
        "Arcane Ice Storm" => {
            let cap = after(&text, "Stacks up to ")
                .filter(|n| *n >= 1. && *n <= 256. && n.fract() == 0.)
                .unwrap_or(0.) as u32;
            add(
                "Ability Strength",
                before(&text, "Ability Strength"),
                cap,
                "Заморозка врага",
                Percent,
            );
            add(
                "Ability Duration",
                before(&text, "Ability Duration"),
                cap,
                "Заморозка врага",
                Percent,
            );
        }
        "Arcane Power Ramp" => add(
            "Ability Strength",
            before(&text, "Ability Strength"),
            4,
            "Последовательность разных способностей · следующий каст",
            Percent,
        ),
        "Arcane Reaper" => {
            add(
                "Health Regen",
                before(&text, "Health Regen/s"),
                1,
                "Убийство в ближнем бою",
                Flat,
            );
            add(
                "Armor",
                before(&text, "Armor"),
                1,
                "Убийство в ближнем бою",
                Flat,
            );
        }
        "Arcane Grace" | "Arcane Victory" => add(
            "Health Regeneration",
            before(&text, "Health Regeneration/s"),
            1,
            "Активная регенерация",
            Percent,
        ),
        "Arcane Agility" | "Arcane Consequence" => add(
            "Parkour Velocity",
            before(&text, "Parkour Velocity"),
            1,
            if name == "Arcane Agility" {
                "Получение урона"
            } else {
                "Попадание в голову"
            },
            Percent,
        ),
        "Arcane Phantasm" => add(
            "Sprint Speed",
            before(&text, "Speed"),
            1,
            "Блокирование",
            Percent,
        ),
        "Arcane Crepuscular" => {
            add(
                "Ability Strength",
                before(&text, "Ability Strength"),
                1,
                "Невидимость",
                Percent,
            );
            add(
                "Critical Damage",
                before(&text, "Final Critical Damage"),
                1,
                "Невидимость · после модов",
                Flat,
            );
        }
        "Fractalized Reset" => add(
            "Reload Speed",
            before(&text, "Reload Speed"),
            1,
            "Применение способности",
            Percent,
        ),
        "Primary Blight" => {
            add(
                "Critical Damage",
                before(&text, "Critical Damage"),
                40,
                "Статус Токсин",
                Percent,
            );
            add(
                "Multishot",
                before(&text, "Multishot"),
                40,
                "Статус Токсин",
                Percent,
            );
        }
        "Conjunction Voltage" => {
            add(
                "Reload Speed",
                before(&text, "Reload Speed"),
                40,
                "Статус Электричество",
                Percent,
            );
            add(
                "Multishot",
                before(&text, "Multishot"),
                40,
                "Статус Электричество",
                Percent,
            );
        }
        "Shotgun Vendetta" => {
            add(
                "Multishot",
                before(&text, "Multishot"),
                1,
                "Убийство дробовиком в пределах 5 м",
                Percent,
            );
            add(
                "Reload Speed",
                before(&text, "Reload Speed"),
                1,
                "Убийство дробовиком в пределах 5 м",
                Percent,
            );
        }
        "Cascadia Overcharge" => add(
            "Critical Chance",
            before(&text, "Critical Chance"),
            1,
            "Активные сверхщиты",
            Percent,
        ),
        "Growing Power" => add(
            "Ability Strength",
            after(&text, "Ability Strength by "),
            1,
            "Статус от оружия · аура",
            Percent,
        ),
        "Energy Conversion" => add(
            "Ability Strength",
            before(&text, "more Ability Strength"),
            1,
            "Сфера энергии · следующий каст",
            Percent,
        ),
        // DE U45; export lists the exact amount of armor and health regeneration
        // at every rank. Activation is an explicit manual post-parkour scenario.
        "Evasive Recovery" => {
            add(
                "Armor",
                before(&text, "Armor"),
                1,
                "После паркура · 5 с",
                Flat,
            );
            add(
                "Health Regen",
                before(&text, "Health Regen"),
                1,
                "После паркура · 5 с",
                Flat,
            );
        }
        "Health Conversion" => add(
            "Armor",
            before(&text, "Armor"),
            3,
            "Сфера здоровья · оставшиеся стаки",
            Flat,
        ),
        "Galvanized Steel" => add(
            "Critical Damage",
            before(&text, "Critical Damage"),
            4,
            "Убийство в ближнем бою",
            Percent,
        ),
        "Galvanized Elementalist" => add(
            "Status Chance",
            before(&text, "Status Chance"),
            4,
            "Убийство в ближнем бою",
            Percent,
        ),
        "Motus Setup" => {
            let n = before(&text, "Critical and Status Chance");
            add(
                "Critical Chance",
                n,
                1,
                "После приземления из двойного/пулевого прыжка",
                Percent,
            );
            add(
                "Status Chance",
                n,
                1,
                "После приземления из двойного/пулевого прыжка",
                Percent,
            );
        }
        "Proton Jet" => {
            let n = before(&text, "Status Chance and Critical Chance");
            add("Status Chance", n, 1, "Зацеп за стену", Percent);
            add("Critical Chance", n, 1, "Зацеп за стену", Percent);
        }
        // A dependent, always-on effect evaluated after percentage and flat armor.
        "Arcane Battery" => (),
        _ => unreachable!(),
    }
    Some(rows)
}

pub(crate) fn battery(m: &Value, rank: usize, armor: f64) -> Option<f64> {
    let text = lines(m, rank).join("\n");
    let per = before(&text, "maximum Energy per Armor point")?;
    let cap = after(&text, "up to ")?;
    (per.is_finite() && cap.is_finite() && per >= 0. && cap >= 0.)
        .then_some((armor.max(0.) * per).min(cap))
}
