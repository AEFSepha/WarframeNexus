//! Rank-three subsumed rules. Event/target effects are separate from weapon DPS.
use crate::{catalog::CatalogItem, editor, editor_effects::Mode, editor_upgrades::Upgrades};
use serde_json::Value;

#[derive(Clone, Copy)]
pub struct Scaling {
    pub strength: f64,
    pub duration: f64,
    pub range: f64,
    pub efficiency: f64,
    pub shields: f64,
}
pub fn source(id: &str) -> Option<&'static str> {
    Some(match id {
        "roar" => "Rhino",
        "eclipse" => "Mirage",
        "nourish" => "Grendel",
        "warcry" => "Valkyr",
        "defy" => "Wukong",
        "elemental_ward" => "Chroma",
        "pillage" => "Hildryn",
        "xatas_whisper" => "Xaku",
        "shooting_gallery" => "Mesa",
        "wrathful_advance" => "Kullervo",
        "molt" => "Saryn",
        "fire_walker" => "Nezha",
        "gloom" => "Sevagoth",
        "null_star" => "Nova",
        "terrify" => "Nekros",
        "tharros_strike" => "Styanax",
        "fire_blast" => "Ember",
        "breach_surge" => "Wisp",
        "dispensary" => "Protea",
        "condemn" => "Harrow",
        "spellbind" => "Titania",
        "blood_altar" => "Garuda",
        "well_of_life" => "Trinity",
        "rest_rage" => "Equinox",
        "ophanim_eyes" => "Jade",
        "lycaths_hunt" => "Voruna",
        "evade" => "Cyte-09",
        "fractured_blast" => "Citrine",
        "sentient_wrath" => "Caliban",
        "wyrd_scythes" => "Dagath",
        _ => return None,
    })
}
pub fn note(id: &str) -> &'static str {
    match id {
        "parasitic_armor" => {
            "Конвертирует максимум щитов после модов и осколков в плоскую броню. Пока активно, щиты равны нулю; броня входит в Arcane Battery."
        }
        "xatas_whisper" => {
            "Отдельное попадание Бездной от прямого урона оружия. Особые взаимодействия с головой, фракциями, статусами и конкретным оружием не симулируются."
        }
        "wrathful_advance" => {
            "Перенесённая версия: +100 п.п. критического шанса × сила, после модов, только ближнему оружию. Тяжёлая атака телепорта отдельно не симулируется."
        }
        "shooting_gallery" => {
            "+25% × сила к базовому урону оружия, складывается с модами базового урона, включая ближний бой."
        }
        "gloom" => {
            "Выбери фактическое число врагов в ауре. Лечение требует нанесения урона; замедление и вампиризм показаны отдельно, без изменения максимального здоровья."
        }
        "null_star" => {
            "Укажи оставшиеся частицы. Максимум зависит от длительности, защита перенесённой версии ограничена 75%. Потеря частиц во времени не симулируется."
        }
        "rest_rage" => {
            "Выбор режима заменяет зависимость от цвета энергии. Уязвимость и ускорение относятся к поражённой цели, а не ко всем атакам билда."
        }
        "evade" => {
            "Активный сценарий невидимости включает соответствующие условия мистификаторов. Продления, убийства и откат во времени не симулируются."
        }
        "dispensary" => {
            "Перенесённая версия действует 12,5 с × длительность. Шанс дополнительной сферы не превращается автоматически в постоянную регенерацию."
        }
        "voracious_metastasis" => {
            "Общее лечение масштабируется силой, время — длительностью. Энергия союзникам равна стоимости применения; не даёт энергию самому источнику."
        }
        "expedite_suffering" => {
            "Суммирует оставшийся урон существующих Разреза и Токсина. Без списка тиков и их оставшегося времени нельзя определить итоговый взрыв; DPS оружия не меняется."
        }
        "sickening_pulse" => {
            "Действует на уже наложенные статусы. Для Разреза, Огня и Токсина создаёт новый эффект от существующего урона; собственные копии исключены. Постоянный множитель DPS не добавляется."
        }
        "marked_for_death" => {
            "Распространение зависит от следующего попадания и оставшегося здоровья/щитов отмеченной цели. Это отдельное событие, а не множитель каждой атаки."
        }
        "rebuild_shields" => {
            "Восстанавливает текущие щиты до максимума; максимум щитов не увеличивается. Сверхщиты не добавляются."
        }
        "perspicacity" => {
            "Следующий допустимый взлом проходит автоматически; боевые параметры не меняются."
        }
        "masters_summons" => {
            "Лечение и перемещение компаньона не изменяют характеристики варфрейма или оружия. Состояние компаньона требует отдельной модели."
        }
        "golden_instinct" => {
            "Поиск сокровищ не изменяет боевые характеристики. Результат зависит от объектов на миссии."
        }
        "lycaths_hunt" => {
            "Сферы появляются при соответствующих убийствах. Модель не предполагает заданное число убийств в секунду и не добавляет автоматическую регенерацию."
        }
        _ => {
            "Показаны параметры активной способности. Контроль, события, сопротивления/сверхзащита цели и аугменты не превращаются в постоянный бонус урона оружия."
        }
    }
}
pub(crate) fn resolve(r: &mut Upgrades, item: &CatalogItem, v: &Value, base: Scaling) {
    let frame = editor::category(item) == "warframes";
    let scale = |key: &str, n: f64| {
        if frame {
            n.max(0.)
        } else {
            v[key].as_f64().unwrap_or(100.).max(0.) / 100.
        }
    };
    let s = scale("strength", base.strength);
    let d = scale("duration", base.duration);
    let range = scale("range", base.range);
    let efficiency = scale("efficiency", base.efficiency);
    let id = v["ability"].as_str().unwrap_or("");
    let mut time = None;
    let mut radius = None;
    match id {
        "xatas_whisper" => {
            if !frame {
                r.effects
                    .effects
                    .push(("Void Extra Hit".into(), 0.26 * s, Mode::ExtraHit));
            }
            r.value(
                "Xata · дополнительное попадание от прямого урона",
                26. * s,
                "%",
            );
            time = Some(35.);
        }
        "shooting_gallery" => {
            if matches!(editor::category(item), "primary" | "secondary" | "melee") {
                r.add("Damage", 0.25 * s, false);
            }
            r.value("Shooting Gallery · базовый урон оружия", 25. * s, "%");
            time = Some(30.);
            radius = Some(16.);
        }
        "wrathful_advance" => {
            if editor::category(item) == "melee" {
                r.effects
                    .effects
                    .push(("Critical Chance".into(), s, Mode::FinalCrit));
            }
            r.value(
                "Wrathful Advance · критический шанс ближнего боя",
                100. * s,
                "п.п.",
            );
            time = Some(10.);
            radius = Some(12.5);
        }
        "parasitic_armor" => {
            if frame {
                r.add("Armor", base.shields * s, true);
                r.value("Parasitic Armor · броня из щитов", base.shields * s, "");
            }
            r.value("Parasitic Armor · конвертация щитов", 100. * s, "%");
            time = Some(25.);
        }
        "molt" | "fire_walker" => {
            let bonus = if id == "molt" { 0.5 * s } else { 0.25 };
            if frame {
                r.effects
                    .effects
                    .push(("Movement Speed".into(), bonus, Mode::MovementSpeed));
            }
            r.value(
                "Гельминт · множитель скорости передвижения",
                1. + bonus,
                "×",
            );
            time = Some(if id == "molt" { 5. } else { 30. });
        }
        "energized_munitions" => {
            if !frame && editor::category(item) != "melee" {
                r.value("Эффективность боеприпасов", 75., "%");
            }
            time = Some(5.);
            r.effects.warnings.push("Боеприпасы: 75% экономии не изменяют урон выстрела или burst DPS; перезарядки и sustained DPS не симулируются".into());
        }
        "gloom" => {
            r.value("Gloom · замедление", (35. * s).min(95.), "%");
            r.value("Gloom · вампиризм", 5. * s, "%");
            let enemies = v["enemies"].as_f64().unwrap_or(0.);
            let drain = 0.75 * ((2. - efficiency).max(0.) / d.max(0.01)).max(0.25) * enemies;
            r.value(
                "Gloom · расход энергии при выбранном числе врагов",
                drain,
                "/с",
            );
            radius = Some(16.);
        }
        "null_star" => {
            let max = (12. * d).floor();
            let particles = v["particles"].as_f64().unwrap_or(0.).min(max);
            r.value("Null Star · максимум частиц", max, "");
            r.value("Null Star · оставшиеся частицы", particles, "");
            r.value(
                "Null Star · снижение входящего урона",
                (5. * particles).min(75.),
                "%",
            );
        }
        "terrify" | "tharros_strike" | "fire_blast" | "ophanim_eyes" => {
            let (base, cap, label, reach) = match id {
                "terrify" => (60., 100., "Terrify · снятие брони за применение", 15.),
                "tharros_strike" => (
                    50.,
                    100.,
                    "Tharros Strike · снятие брони/щитов за применение",
                    9.,
                ),
                "fire_blast" => (75., 75., "Fire Blast · снятие брони за применение", 25.),
                _ => (
                    10.,
                    100.,
                    "Ophanim Eyes · снятие брони/щитов в секунду",
                    20.,
                ),
            };
            r.value(label, (base * s).min(cap), "%");
            radius = Some(reach);
            if id == "terrify" {
                time = Some(25.);
                r.value("Terrify · максимум целей", (20. * s).floor(), "");
            }
            if id == "tharros_strike" {
                r.value("Tharros Strike · лечение за цель", 100. * s, "");
            }
            if id == "ophanim_eyes" {
                time = Some(30.);
            }
            r.effects.warnings.push("Снятие защиты показано отдельно: без конкретного противника нельзя пересчитать полученный им урон. Устойчивость цели и повторные применения не симулируются".into());
        }
        "breach_surge" => {
            r.value("Breach Surge · множитель урона искры", 2. * s, "×");
            r.value("Breach Surge · шанс искры при попадании", 10., "%");
            time = Some(16.);
            radius = Some(18.);
        }
        "dispensary" => {
            r.value(
                "Dispensary · шанс дополнительного предмета",
                (25. * s).min(100.),
                "%",
            );
            time = Some(12.5);
        }
        "condemn" => {
            r.value("Condemn · щиты за новую поражённую цель", 150. * s, "");
            time = Some(6.);
            radius = Some(20.);
        }
        "spellbind" => {
            time = Some(16.);
            radius = Some(5.);
            r.value("Spellbind · иммунитет к статусам", 100., "%");
        }
        "blood_altar" => {
            r.value(
                "Blood Altar · восстановление недостающего здоровья",
                25. * s,
                "%/с",
            );
            time = Some(20.);
            radius = Some(8.);
        }
        "well_of_life" => {
            if frame {
                r.add("Health Regen", 100. * s, true);
            }
            r.value("Well of Life · лечение в ауре", 100. * s, "/с");
            time = Some(20.);
            radius = Some(20.);
        }
        "rest_rage" => {
            if v["mode"] == "rage" {
                r.value("Rage · уязвимость поражённой цели", 50. * s, "%");
                r.value("Rage · ускорение поражённой цели", 20. * s, "%");
            } else {
                r.value(
                    "Rest · порог пробуждения от здоровья на момент применения",
                    50.,
                    "%",
                );
            }
            time = Some(22.);
            radius = Some(5.);
        }
        "lycaths_hunt" => {
            r.value(
                "Lycath · шанс сферы здоровья за убийство ближним боем",
                50.,
                "%",
            );
            r.value("Lycath · шанс сферы энергии за убийство в голову", 50., "%");
            time = Some(20.);
        }
        "evade" => {
            r.value("Evade · лечение за убийство в слабое место", 100. * s, "");
            r.value("Evade · продление за убийство в слабое место", 2. * d, "с");
            r.value("Evade · предел длительности", 30. * d, "с");
            time = Some(10.);
        }
        "fractured_blast" => {
            r.value(
                "Fractured Blast · шанс сферы здоровья",
                (25. * s).min(100.),
                "%",
            );
            r.value(
                "Fractured Blast · шанс сферы энергии",
                (10. * s).min(100.),
                "%",
            );
        }
        "sentient_wrath" => {
            r.value("Sentient Wrath · уязвимость поражённой цели", 35. * s, "%");
            time = Some(10.);
            radius = Some(22.);
        }
        "wyrd_scythes" => {
            r.value("Wyrd Scythes · замедление", (35. * s).min(95.), "%");
            time = Some(5.);
        }
        "hideous_resistance" => {
            r.value(
                "Hideous Resistance · блокировок статуса",
                (10. * s).floor(),
                "",
            );
        }
        "voracious_metastasis" => {
            let seconds = (10. * d).max(0.01);
            if frame {
                r.add("Health Regen", 500. * s / seconds, true);
            }
            r.value("Voracious Metastasis · всего лечения", 500. * s, "");
            r.value(
                "Voracious Metastasis · энергия каждому союзнику",
                50. * (2. - efficiency).clamp(0.25, 1.75),
                "",
            );
            time = Some(10.);
        }
        "marked_for_death" => {
            r.value(
                "Marked for Death · доля распространения",
                (75. * s).min(150.),
                "%",
            );
            radius = Some(10.);
        }
        "rebuild_shields" => {
            r.value("Rebuild Shields · восстановление до максимума", 100., "%");
        }
        "perspicacity" => {
            r.value(
                "Perspicacity · успех следующего допустимого взлома",
                100.,
                "%",
            );
        }
        "masters_summons" | "expedite_suffering" | "sickening_pulse" | "golden_instinct" => {}
        _ => return,
    }
    if let Some(time) = time {
        r.value("Гельминт · длительность эффекта", time * d, "с");
    }
    if let Some(radius) = radius {
        r.value("Гельминт · радиус / дальность", radius * range, "м");
    }
    r.effects.warnings.push(note(id).into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{editor_effects as fx, editor_upgrades as upgrades};
    use serde_json::json;
    fn item(name: &str) -> CatalogItem {
        serde_json::from_str::<Vec<CatalogItem>>(include_str!(
            "../tests/fixtures/editor-effects.json"
        ))
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
    }
    fn active(i: &CatalogItem, id: &str) -> Value {
        let mut c = editor::new_config(i);
        c[upgrades::helminth_key(i)] = upgrades::helminth(id);
        c[upgrades::helminth_key(i)]["active"] = true.into();
        c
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
        assert!((a - b).abs() < 0.00001, "{a} != {b}");
    }
    #[test]
    fn xata_creates_a_separate_void_hit_after_damage_mods_without_combining_elements() {
        let i = item("Braton");
        let mut c = active(&i, "xatas_whisper");
        c["slots"]["normal-0"] = fx::riven(
            &i,
            vec![("Damage".into(), 100.), ("Critical Chance".into(), 10.)],
            "madurai",
        )
        .unwrap();
        let s = editor::stats(&i, &c);
        close(s.damage["void"], 12.48);
        close(stat(&i, &c, "Урон / снаряд"), 60.48);
        let mut baseline = c.clone();
        baseline["externalHelminth"]["active"] = false.into();
        close(
            stat(&i, &c, "Условный burst DPS") / stat(&i, &baseline, "Условный burst DPS"),
            1.26,
        );
    }
    #[test]
    fn shooting_gallery_is_additive_base_damage_for_guns_and_melee() {
        for name in ["Braton", "Skana"] {
            let i = item(name);
            let mut c = active(&i, "shooting_gallery");
            c["slots"]["normal-0"] = fx::riven(
                &i,
                vec![("Damage".into(), 100.), ("Critical Chance".into(), 10.)],
                "madurai",
            )
            .unwrap();
            let mut off = c.clone();
            off["externalHelminth"]["active"] = false.into();
            close(
                stat(&i, &c, "Урон / снаряд") / stat(&i, &off, "Урон / снаряд"),
                1.125,
            );
        }
    }
    #[test]
    fn wrathful_advance_adds_final_melee_crit_and_leaves_guns_unchanged() {
        let i = item("Skana");
        let mut c = active(&i, "wrathful_advance");
        c["externalHelminth"]["strength"] = 200.into();
        let baseline = stat(&i, &editor::new_config(&i), "Критический шанс");
        close(stat(&i, &c, "Критический шанс"), baseline + 200.);
        let gun = item("Braton");
        let c = active(&gun, "wrathful_advance");
        close(
            stat(&gun, &c, "Критический шанс"),
            stat(&gun, &editor::new_config(&gun), "Критический шанс"),
        );
    }
    #[test]
    fn parasitic_armor_uses_modded_shields_zeroes_shields_and_feeds_battery() {
        let i = item("Excalibur");
        let mut c = active(&i, "parasitic_armor");
        let mut shield = upgrades::shard("azure", "shield");
        shield["tauforged"] = true.into();
        let mut strength = upgrades::shard("crimson", "strength");
        strength["tauforged"] = true.into();
        c["shards"] = json!([shield, strength]);
        fx::equip_arcane(&i, &mut c, 0, item("Arcane Battery").data, false).unwrap();
        close(stat(&i, &c, "Щиты"), 0.);
        close(stat(&i, &c, "Броня"), 809.25);
        close(stat(&i, &c, "Энергия"), 342.775);
        c["helminth"]["active"] = false.into();
        close(stat(&i, &c, "Щиты"), 495.);
        close(stat(&i, &c, "Броня"), 240.);
    }
    #[test]
    fn movement_speed_multiplies_modded_sprint_and_fire_walker_is_strength_independent() {
        let i = item("Excalibur");
        let mut c = active(&i, "fire_walker");
        c["shards"] = json!([upgrades::shard("crimson", "strength")]);
        close(stat(&i, &c, "Скорость"), 1.25);
        c["helminth"] = upgrades::helminth("molt");
        c["helminth"]["active"] = true.into();
        close(stat(&i, &c, "Скорость"), 1.55);
    }
    #[test]
    fn gloom_and_null_star_caps_and_actual_state_are_respected() {
        let i = item("Braton");
        let mut c = active(&i, "gloom");
        let h = &mut c["externalHelminth"];
        h["strength"] = 500.into();
        h["duration"] = 200.into();
        h["efficiency"] = 175.into();
        h["enemies"] = 10.into();
        close(stat(&i, &c, "Gloom · замедление"), 95.);
        close(
            stat(&i, &c, "Gloom · расход энергии при выбранном числе врагов"),
            1.875,
        );
        c["externalHelminth"] = upgrades::helminth("null_star");
        c["externalHelminth"]["active"] = true.into();
        c["externalHelminth"]["particles"] = 100.into();
        close(stat(&i, &c, "Null Star · максимум частиц"), 12.);
        close(stat(&i, &c, "Null Star · снижение входящего урона"), 60.);
        c["externalHelminth"]["duration"] = 200.into();
        close(stat(&i, &c, "Null Star · снижение входящего урона"), 75.);
        c["externalHelminth"]["particles"] = 2.into();
        close(stat(&i, &c, "Null Star · снижение входящего урона"), 10.);
    }
    #[test]
    fn armor_strip_vulnerability_and_events_do_not_fabricate_weapon_dps() {
        let i = item("Braton");
        let baseline = stat(&i, &editor::new_config(&i), "Условный burst DPS");
        for id in [
            "terrify",
            "tharros_strike",
            "fire_blast",
            "ophanim_eyes",
            "rest_rage",
            "sentient_wrath",
            "breach_surge",
            "dispensary",
            "energized_munitions",
            "expedite_suffering",
            "sickening_pulse",
            "marked_for_death",
            "lycaths_hunt",
        ] {
            let mut c = active(&i, id);
            c["externalHelminth"]["strength"] = 300.into();
            close(stat(&i, &c, "Условный burst DPS"), baseline);
            assert!(!editor::stats(&i, &c).warnings.is_empty());
        }
        let c = active(&i, "dispensary");
        close(stat(&i, &c, "Гельминт · длительность эффекта"), 12.5);
        let c = active(&i, "energized_munitions");
        close(stat(&i, &c, "Гельминт · длительность эффекта"), 5.);
        let mut c = active(&i, "fire_blast");
        c["externalHelminth"]["strength"] = 500.into();
        close(stat(&i, &c, "Fire Blast · снятие брони за применение"), 75.);
    }
    #[test]
    fn evade_drives_invisibility_conditions_without_mutating_the_saved_scenario() {
        let i = item("Braton");
        let mut c = active(&i, "evade");
        fx::equip_arcane(&i, &mut c, 0, item("Arcane Crepuscular").data, true).unwrap();
        for condition in fx::all_conditions(&c) {
            c["conditions"][condition.key]["stacks"] = 1.into();
        }
        let mut off = c.clone();
        off["externalHelminth"]["active"] = false.into();
        assert!(stat(&i, &c, "Крит. множитель") > stat(&i, &off, "Крит. множитель"));
        assert_ne!(c["scenario"]["invisible"], true);
    }
    #[test]
    fn registry_is_valid_finite_and_rejects_bad_inputs_and_original_sources() {
        let i = item("Excalibur");
        for (id, _) in upgrades::ABILITIES {
            let c = active(&i, id);
            upgrades::validate(&i, &c).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(
                editor::stats(&i, &c)
                    .values
                    .iter()
                    .all(|(_, n, _)| n.is_finite()),
                "{id}"
            );
            if let Some(source) = source(id) {
                let mut original = i.clone();
                original.name = format!("{source} Prime");
                assert!(upgrades::validate(&original, &c).is_err(), "{id}");
            }
        }
        for (key, value) in [
            ("enemies", json!(11)),
            ("particles", json!(-1)),
            ("range", json!("bad")),
            ("efficiency", json!(10001)),
        ] {
            let mut c = active(&i, "gloom");
            c["helminth"][key] = value;
            assert!(upgrades::validate(&i, &c).is_err());
        }
    }
    #[test]
    fn transient_healing_uses_strength_and_duration_without_increasing_max_health() {
        let i = item("Excalibur");
        let mut c = active(&i, "voracious_metastasis");
        c["shards"] = json!([
            upgrades::shard("crimson", "strength"),
            upgrades::shard("crimson", "duration")
        ]);
        close(stat(&i, &c, "Регенерация здоровья"), 50.);
        close(stat(&i, &c, "Здоровье"), 270.);
        close(stat(&i, &c, "Voracious Metastasis · всего лечения"), 550.);
        close(stat(&i, &c, "Гельминт · длительность эффекта"), 11.);
    }
}
