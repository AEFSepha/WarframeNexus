//! Ability metadata from WFCD/warframe-items (Warframes.json and i18n/ru.json).
//! Art is fetched via the existing catalog cache; no game images are bundled.
use nexus_domain::catalog::normalize;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Deserialize)]
struct Ability {
    game_id: String,
    name: String,
    ru: String,
    source: String,
    source_ru: String,
    image: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    alias_ru: String,
}

fn index() -> &'static HashMap<String, &'static Ability> {
    static ABILITIES: OnceLock<Vec<Ability>> = OnceLock::new();
    static INDEX: OnceLock<HashMap<String, &'static Ability>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let entries = ABILITIES.get_or_init(|| {
            serde_json::from_str(include_str!("../locales/helminth-catalog.json"))
                .expect("valid ability catalog")
        });
        let mut result = HashMap::new();
        for entry in entries
            .iter()
            .filter(|a| a.id.is_empty())
            .chain(entries.iter().filter(|a| !a.id.is_empty()))
        {
            for key in [
                &entry.game_id,
                &entry.name,
                &entry.ru,
                &entry.id,
                &entry.alias_ru,
            ] {
                if !key.is_empty() {
                    result.insert(normalize(key), entry);
                }
            }
        }
        result
    })
}
fn lookup(label: &str) -> Option<&'static Ability> {
    index().get(&normalize(label)).copied()
}

pub(crate) fn community_key(ability: &Value) -> &str {
    ability["uniqueName"]
        .as_str()
        .filter(|id| lookup(id).is_some())
        .or_else(|| ability["name"].as_str())
        .unwrap_or("—")
}
pub(crate) fn image(label: &str) -> Option<&'static str> {
    lookup(label).map(|a| a.image.as_str())
}
pub(crate) fn title(label: &str) -> String {
    lookup(label)
        .map(|a| crate::i18n::choose(&a.ru, &a.name))
        .unwrap_or(label)
        .to_owned()
}
pub(crate) fn source(label: &str, fallback: &str) -> String {
    lookup(label)
        .map(|a| crate::i18n::choose(&a.source_ru, &a.source))
        .unwrap_or(fallback)
        .to_owned()
}
pub(crate) fn matches_query(id: &str, old_label: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let text = lookup(id)
        .map(|a| {
            format!(
                "{id} {old_label} {} {} {} {}",
                a.name, a.ru, a.source, a.source_ru
            )
        })
        .unwrap_or_else(|| old_label.to_owned());
    normalize(&text).contains(query)
}

/// Concise, independent summaries of subsumed effects. Exact numbers in the
/// editor or community source are kept separate from these descriptions.
pub(crate) fn overview(label: &str) -> Option<&'static str> {
    let a = lookup(label)?;
    let (ru, en) = match a.id.as_str() {
        "roar" => (
            "Временно увеличивает наносимый урон варфрейма и ближайших союзников.",
            "Temporarily increases damage dealt by the frame and nearby allies.",
        ),
        "eclipse" => (
            "Выберите усиление урона оружия или снижение получаемого урона.",
            "Choose weapon damage or incoming damage reduction.",
        ),
        "nourish" => (
            "Добавляет вирусный урон оружию, усиливает получаемую энергию и вызывает вирусный импульс при получении повреждений.",
            "Adds Viral damage to weapons, amplifies energy gains and triggers a Viral pulse when damaged.",
        ),
        "empower" => (
            "Повышает силу только следующей применённой способности.",
            "Increases the strength of the next ability cast only.",
        ),
        "infested_mobility" => (
            "Увеличивает скорость бега и паркура.",
            "Increases sprint and parkour speed.",
        ),
        "warcry" => (
            "Усиливает броню и скорость атак ближнего боя, замедляет врагов.",
            "Boosts armor and melee attack speed and slows enemies.",
        ),
        "defy" => (
            "Кратковременно поглощает получаемый урон и превращает его в ответную атаку и бонус брони.",
            "Briefly absorbs incoming damage and converts it into a counterattack and armor.",
        ),
        "elemental_ward" => (
            "Даёт защитное или атакующее усиление в зависимости от выбранного элемента.",
            "Grants a defensive or offensive buff depending on the chosen element.",
        ),
        "pillage" => (
            "Снимает щиты и броню противников, восстанавливает щиты и очищает статусы.",
            "Strips enemy shields and armor, restores shields and cleanses statuses.",
        ),
        "xatas_whisper" => (
            "Добавляет к атакам оружия отдельное попадание уроном Бездны.",
            "Adds a separate Void damage hit to weapon attacks.",
        ),
        "shooting_gallery" => (
            "Усиливает урон оружия и мешает противникам стрелять.",
            "Boosts weapon damage and disrupts enemy gunfire.",
        ),
        "wrathful_advance" => (
            "Телепортация и временное увеличение критического шанса ближнего боя.",
            "Teleport and temporarily increase melee critical chance.",
        ),
        "parasitic_armor" => (
            "Временно превращает максимальные щиты в броню.",
            "Temporarily converts maximum shields into armor.",
        ),
        "molt" => (
            "Оставляет отвлекающую оболочку, очищает статусы и ускоряет движение.",
            "Leaves a decoy, cleanses statuses and boosts movement speed.",
        ),
        "fire_walker" => (
            "Ускоряет движение и оставляет огненную дорожку, очищающую статусы союзников.",
            "Boosts movement and leaves a trail of fire that cleanses ally statuses.",
        ),
        "energized_munitions" => (
            "Временно уменьшает расход боеприпасов.",
            "Temporarily reduces ammunition consumption.",
        ),
        "gloom" => (
            "Аура замедляет врагов и позволяет союзникам восстанавливать здоровье нанесённым уроном.",
            "A slowing aura lets allies recover health by dealing damage.",
        ),
        "null_star" => (
            "Создаёт орбитальные частицы, которые снижают получаемый урон и поражают врагов.",
            "Creates orbiting particles that reduce incoming damage and strike enemies.",
        ),
        "terrify" => (
            "Пугает противников и снимает часть их брони.",
            "Frightens enemies and strips a portion of their armor.",
        ),
        "tharros_strike" => (
            "Удар щитом снимает защиту противников и восстанавливает здоровье за поражённые цели.",
            "A shield strike strips enemy defenses and heals per target hit.",
        ),
        "fire_blast" => (
            "Огненная волна наносит урон, отталкивает врагов и снижает броню.",
            "A wave of fire damages, pushes back and strips armor from enemies.",
        ),
        "breach_surge" => (
            "Ослепляет противников; попадания могут вызвать наносящие урон искры.",
            "Blinds enemies; hits can trigger damaging sparks.",
        ),
        "dispensary" => (
            "Создаёт устройство, выдающее сферы здоровья, энергии и боеприпасы.",
            "Deploys a device supplying health, energy and ammunition pickups.",
        ),
        "condemn" => (
            "Связывает врагов и восстанавливает щиты за поражённые цели.",
            "Binds enemies and restores shields for targets hit.",
        ),
        "spellbind" => (
            "Поднимает и обезоруживает врагов; даёт союзникам иммунитет к статусам.",
            "Lifts and disarms enemies and grants allies status immunity.",
        ),
        "blood_altar" => (
            "Пригвождает врага и лечит варфреймов поблизости.",
            "Impales an enemy and heals nearby Warframes.",
        ),
        "well_of_life" => (
            "Создаёт зону восстановления здоровья вокруг выбранного противника.",
            "Creates a healing area around a selected enemy.",
        ),
        "rest_rage" => (
            "Покой усыпляет врагов, ярость ускоряет их и повышает получаемый ими урон.",
            "Rest puts enemies to sleep; Rage speeds them up and increases damage they take.",
        ),
        "ophanim_eyes" => (
            "В поле зрения замедляет врагов и постепенно снимает их щиты и броню.",
            "Slows enemies in view and gradually strips their shields and armor.",
        ),
        "lycaths_hunt" => (
            "Убийства ближним боем и попадания в голову могут давать сферы здоровья и энергии соответственно.",
            "Melee and headshot kills can yield health and energy orbs respectively.",
        ),
        "evade" => (
            "Даёт невидимость; убийства в уязвимые места восстанавливают здоровье и продлевают действие.",
            "Grants invisibility; weak-point kills heal and extend its duration.",
        ),
        "fractured_blast" => (
            "Взрыв кристаллов поражает врагов, повышая шанс сферы здоровья или энергии при убийстве.",
            "A crystal blast marks enemies for increased health or energy orb drops on death.",
        ),
        "sentient_wrath" => (
            "Ударная волна поднимает врагов и делает их уязвимее к урону.",
            "A shockwave lifts enemies and increases their damage vulnerability.",
        ),
        "wyrd_scythes" => (
            "Летящие серпы наносят вирусный урон и замедляют противников.",
            "Flying scythes deal Viral damage and slow enemies.",
        ),
        "hideous_resistance" => (
            "Блокирует ограниченное число эффектов статусов.",
            "Blocks a limited number of status effects.",
        ),
        "voracious_metastasis" => (
            "Тратит энергию на постепенное лечение и восстановление энергии союзников.",
            "Consumes energy to heal over time and grant energy to allies.",
        ),
        "marked_for_death" => (
            "Отмечает и оглушает врага; часть следующего попадания распространяется на окружающих.",
            "Marks and stuns an enemy; part of the next hit spreads to nearby enemies.",
        ),
        "rebuild_shields" => (
            "Мгновенно восстанавливает щиты до максимума.",
            "Instantly restores shields to maximum.",
        ),
        "perspicacity" => (
            "Автоматически выполняет следующий допустимый взлом.",
            "Automatically completes the next eligible hack.",
        ),
        "masters_summons" => (
            "Лечит компаньона и перемещает его к варфрейму.",
            "Heals the companion and calls it to the frame.",
        ),
        "expedite_suffering" => (
            "Объединяет оставшийся периодический урон разреза и токсина в один удар.",
            "Combines remaining Slash and Toxin damage over time into one hit.",
        ),
        "sickening_pulse" => (
            "Усиливает уже наложенные на врагов статусы.",
            "Amplifies existing enemy status effects.",
        ),
        "golden_instinct" => (
            "Посылает искру для поиска редких предметов и секретов на миссии.",
            "Sends a spark to locate rare loot and secrets on a mission.",
        ),
        _ => return extra_overview(&a.name),
    };
    Some(crate::i18n::choose(ru, en))
}

// Additional abilities may appear in public builds even where no numerical
// simulation exists. These are descriptive only; source values remain intact.
fn extra_overview(name: &str) -> Option<&'static str> {
    let (ru, en) = match normalize(name).as_str() {
        "shuriken" => (
            "Бросает сюрикэны, наносящие урон разрезом.",
            "Throws shuriken that deal Slash damage.",
        ),
        "petrify" => (
            "Превращает противников в камень, обездвиживая их.",
            "Petrifies and immobilizes enemies.",
        ),
        "silence" => (
            "Подавляет звук и некоторые способности врагов, кратко оглушая их.",
            "Suppresses sound and certain enemy abilities, briefly stunning foes.",
        ),
        "lull" => (
            "Усыпляет противников в зоне действия.",
            "Puts enemies within the area to sleep.",
        ),
        "radial blind" => (
            "Ослепляет противников вокруг варфрейма.",
            "Blinds enemies around the Warframe.",
        ),
        "ice wave" => (
            "Волна ледяных кристаллов поражает врагов холодом.",
            "A wave of ice crystals deals Cold damage.",
        ),
        "spectrorage" => (
            "Создаёт зеркала-приманки, отвлекающие врагов.",
            "Creates mirror decoys that distract enemies.",
        ),
        "thermal sunder" => (
            "Создаёт область холода или огня; эффекты могут взаимодействовать при повторном применении.",
            "Creates a Cold or Heat zone; effects can interact across casts.",
        ),
        "coil horizon" => (
            "Сфера стягивает врагов и поражает электричеством.",
            "A sphere pulls enemies together and deals Electricity damage.",
        ),
        "desiccation" => (
            "Песчаный поток ослепляет врагов и позволяет восстанавливать здоровье.",
            "A sand blast blinds enemies and enables health recovery.",
        ),
        "quiver" => (
            "Стрела создаёт область невидимости или отвлекает противников звуком.",
            "An arrow creates a cloak area or distracts enemies with sound.",
        ),
        "ensnare" => (
            "Связывает цель и стягивает к ней ближайших противников.",
            "Binds a target and draws nearby enemies toward it.",
        ),
        "vial rush" => (
            "Рывок оставляет за собой охлаждающие области.",
            "Dashes forward, leaving chilling zones behind.",
        ),
        "banish" => (
            "Перемещает цели между обычным пространством и разломом.",
            "Moves targets between normal space and the Rift.",
        ),
        "decoy" => (
            "Создаёт приманку, отвлекающую огонь врагов.",
            "Creates a decoy to draw enemy fire.",
        ),
        "pull" => (
            "Притягивает противников к варфрейму.",
            "Pulls enemies toward the Warframe.",
        ),
        "larva" => (
            "Создаёт заражённый сгусток, который стягивает врагов.",
            "Creates an Infested mass that pulls enemies together.",
        ),
        "mind control" => (
            "Подчиняет противника, заставляя его атаковать других врагов.",
            "Controls an enemy and turns it against other enemies.",
        ),
        "smite" => (
            "Луч и отлетающие снаряды поражают цель и ближайших врагов.",
            "A blast and spreading projectiles strike the target and nearby enemies.",
        ),
        "resonator" => (
            "Катящийся резонатор приманивает врагов и отвлекает их.",
            "A rolling Resonator attracts and distracts enemies.",
        ),
        "reave" => (
            "Рывок сквозь врагов поглощает часть их здоровья и щитов.",
            "Dashes through enemies, draining some health and shields.",
        ),
        "sleight of hand" => (
            "Создаёт ловушки из объектов окружения и приманку.",
            "Turns nearby objects into traps and creates a decoy.",
        ),
        "tesla nervos" => (
            "Роллеры цепляются к врагам и поражают их электричеством.",
            "Rollers attach to enemies and shock them.",
        ),
        "shock" => (
            "Разряд электричества поражает цель и перескакивает на соседних врагов.",
            "An electrical discharge chains between enemies.",
        ),
        "airburst" => (
            "Воздушный взрыв притягивает или отталкивает противников.",
            "An air blast pulls or pushes enemies.",
        ),
        "aquablades" => (
            "Создаёт вращающиеся водяные лезвия, ранящие ближайших врагов.",
            "Creates spinning water blades that cut nearby foes.",
        ),
        "tempest barrage" => (
            "Обрушивает серию водяных ударов на выбранную область.",
            "Bombards a targeted area with water blasts.",
        ),
        "dark verse" => (
            "Поражает врагов впереди уроном разрезом.",
            "Strikes enemies in front with Slash damage.",
        ),
        "containment wall" => (
            "Стены сдавливают врагов и делают их уязвимее к урону.",
            "Walls crush enemies and increase their damage vulnerability.",
        ),
        "omamori" => (
            "Амулеты дают шанс превратить получаемый удар в лечение.",
            "Charms can turn incoming hits into healing.",
        ),
        "kumihimo" => (
            "Нити накладывают случайные элементальные статусы на пересекающих их врагов.",
            "Threads inflict random elemental statuses on enemies crossing them.",
        ),
        "webbed embrace" => (
            "Паутина удерживает противников и повышает их уязвимость к урону.",
            "A web restrains enemies and increases damage vulnerability.",
        ),
        "overdrive" => (
            "Волна огня поражает врагов и увеличивает их уязвимость к критическим ударам.",
            "A wave of Heat damages enemies and increases critical vulnerability.",
        ),
        "infernalis" => (
            "Создаёт вокруг варфрейма огненную ауру.",
            "Creates an aura of flames around the Warframe.",
        ),
        "brightbonnet" => (
            "Гриб периодически восстанавливает энергию и усиливает способности.",
            "A mushroom periodically restores energy and buffs ability strength.",
        ),
        "forced perspective" => (
            "Перемещает варфрейма к выбранной точке и поражает ближайших врагов чернилами.",
            "Moves the Warframe to a selected location and splashes nearby enemies with ink.",
        ),
        "deadman s hand" => (
            "Залп карт наносит электрический урон ближайшим врагам.",
            "A volley of cards deals Electricity damage to nearby enemies.",
        ),
        "neote" => (
            "Выпад ледяной рапирой поражает противников впереди.",
            "An icy rapier lunge hits enemies in front.",
        ),
        _ => return None,
    };
    Some(crate::i18n::choose(ru, en))
}

/// Localize ability prefixes in calculated stat labels without modifying the
/// underlying stat key, saved configuration or comparison baseline.
pub(crate) fn effect_label(value: &str) -> String {
    if crate::i18n::is_english() {
        return value.to_owned();
    }
    let Some((prefix, suffix)) = value.split_once(" · ") else {
        return value.to_owned();
    };
    lookup(prefix)
        .map(|a| format!("{} · {suffix}", a.ru))
        .unwrap_or_else(|| value.to_owned())
}

/// Community labels contain trusted source values but are localized at display
/// time. Replace common stat vocabulary before interpolating source values.
pub(crate) fn community_stat_label(label: &str) -> String {
    if crate::i18n::is_english() {
        return label.to_owned();
    }
    let mut line = label.to_owned();
    // Longest phrases first; word boundaries prevent replacing part of a name.
    const TERMS: &[(&str, &str)] = &[
        ("Damage Reduction", "Снижение урона"),
        ("Damage Vulnerability", "Уязвимость к урону"),
        ("Energy Cost", "Расход энергии"),
        ("Energy Drain", "Расход энергии"),
        ("Ability Strength", "Сила способностей"),
        ("Ability Duration", "Длительность способностей"),
        ("Ability Range", "Радиус способностей"),
        ("Ability Efficiency", "Эффективность способностей"),
        ("Critical Chance", "Шанс крит. удара"),
        ("Critical Multiplier", "Множитель крит. урона"),
        ("Status Chance", "Шанс статуса"),
        ("Attack Speed", "Скорость атаки"),
        ("Movement Speed", "Скорость передвижения"),
        ("Parkour Velocity", "Скорость паркура"),
        ("Weapon Damage", "Урон оружия"),
        ("Melee Damage", "Урон ближнего боя"),
        ("Armor Reduction", "Снижение брони"),
        ("Shield Reduction", "Снижение щитов"),
        ("Armor Strip", "Снятие брони"),
        ("Shield Strip", "Снятие щитов"),
        ("Health Orb", "Сфера здоровья"),
        ("Energy Orb", "Сфера энергии"),
        ("Damage Bonus", "Бонус урона"),
        ("Bonus Damage", "Дополнительный урон"),
        ("Viral Damage", "Вирусный урон"),
        ("Void Damage", "Урон Бездны"),
        ("Heat Damage", "Огненный урон"),
        ("Cold Damage", "Урон холодом"),
        ("Toxin Damage", "Токсичный урон"),
        ("Electricity Damage", "Электрический урон"),
        ("Status Immunity", "Иммунитет к статусам"),
        ("Ammo Efficiency", "Экономия боеприпасов"),
        ("Life Steal", "Вампиризм"),
        ("Lifesteal", "Вампиризм"),
        ("Duration", "Длительность"),
        ("Radius", "Радиус"),
        ("Range", "Радиус"),
        ("Strength", "Сила"),
        ("Efficiency", "Эффективность"),
        ("Damage", "Урон"),
        ("Armor", "Броня"),
        ("Shields", "Щиты"),
        ("Shield", "Щит"),
        ("Energy", "Энергия"),
        ("Healing", "Лечение"),
        ("Health", "Здоровье"),
        ("Chance", "Шанс"),
        ("Cooldown", "Время восстановления"),
        ("Slow", "Замедление"),
        ("Speed", "Скорость"),
        ("Enemies", "Враги"),
        ("Targets", "Цели"),
        ("Particles", "Частицы"),
        ("Multiplier", "Множитель"),
        ("Bonus", "Бонус"),
        ("Maximum", "Максимум"),
        ("Minimum", "Минимум"),
        ("Cost", "Стоимость"),
        ("per second", "в секунду"),
        ("per enemy", "за врага"),
        ("per target", "за цель"),
        ("seconds", "с"),
    ];
    for (from, to) in TERMS {
        let lower = line.to_ascii_lowercase();
        let matches: Vec<_> = lower
            .match_indices(&from.to_ascii_lowercase())
            .filter_map(|(i, m)| {
                let end = i + m.len();
                let word = |c: char| c.is_alphanumeric() || c == '_';
                (!lower[..i].chars().next_back().is_some_and(word)
                    && !lower[end..].chars().next().is_some_and(word))
                .then_some((i, end))
            })
            .collect();
        for (start, end) in matches.into_iter().rev() {
            line.replace_range(start..end, to);
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_supported_ability_has_game_icon_and_localized_name() {
        for (id, label) in nexus_domain::editor_upgrades::ABILITIES {
            let a = lookup(id).expect(id);
            assert_ne!(a.name, a.ru, "{id}");
            assert!(a.image.ends_with(".png"), "{id}");
            assert!(overview(id).is_some(), "{id}");
            assert!(matches_query(id, label, &normalize(&a.ru)));
            assert!(matches_query(id, label, &normalize(&a.source_ru)));
            assert_eq!(image(&a.game_id), image(id));
        }
        assert_eq!(image("Nourish"), Some("GrendelConsume.png"));
        assert_eq!(image("Потенцирование"), Some("HelminthStrengthAbility.png"));
        assert_eq!(image("thermal sunder"), Some("RunnerEnergyTransfer.png"));
        assert!(image("Unknown ability").is_none());
    }
    #[test]
    fn community_game_id_and_display_values_keep_source_identity() {
        let value = serde_json::json!({"uniqueName":"/Lotus/Powersuits/Devourer/Abilities/DevourerConsumeAbility", "name":"Nourish", "imageName":"untrusted.png"});
        assert_eq!(image(community_key(&value)), Some("GrendelConsume.png"));
        assert_eq!(
            image("Master's Summons"),
            Some("HelminthCompanionAbility.png")
        );
        assert_eq!(lookup("Шепот Ксеты").unwrap().id, "xatas_whisper");
        assert_eq!(lookup("Шёпот Ксата").unwrap().id, "xatas_whisper");
        // Legacy translated alias «Поглощение» points to Nourish, while
        // the exact game ID still resolves Nyx's distinct Absorb icon.
        assert_eq!(image("Поглощение"), Some("GrendelConsume.png"));
        assert_eq!(
            image("/Lotus/Powersuits/Jade/Abilities/SelfBulletAttractorAbility"),
            Some("NyxAbsorb.png")
        );
    }
}
