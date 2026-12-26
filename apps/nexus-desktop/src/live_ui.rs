use crate::Nexus;
use crate::design_ui::{button, panel};
use crate::i18n::child as tr;
use gpui::{Context, Div, div, prelude::*, px, rgb};
use nexus_data_sync::{
    Command,
    live::{LiveCommand, LiveEvent, now, world_cycles},
};
use nexus_domain::{
    catalog::CatalogItem,
    live::{MarketItem, Order, OrderFilter, Snapshot, is_active, timestamp},
};
use nexus_glass::THEMES;
use serde_json::Value;

pub struct LiveState {
    pub market_query: String,
    pub market_offset: usize,
    pub market_list_scroll: gpui::ScrollHandle,
    pub market_order_scroll: gpui::ScrollHandle,
    pub market_generation: u64,
    pub market_items: Vec<MarketItem>,
    pub market_item: Option<MarketItem>,
    pub orders: Option<Snapshot<Vec<Order>>>,
    pub order_generation: u64,
    pub manifest_time: Option<i64>,
    pub manifest_cached: bool,
    pub orders_cached: bool,
    pub orders_error: Option<String>,
    pub market_search_error: Option<String>,
    pub market_searching: bool,
    pub market_error: Option<String>,
    pub market_loading: bool,
    pub orders_loading: bool,
    pub platform: usize,
    pub market_platform_open: bool,
    pub crossplay: bool,
    pub status: usize,
    pub side: usize,
    pub filter_values: [String; 4],
    pub world: Option<Snapshot<Value>>,
    pub world_language: Option<&'static str>,
    pub world_error: Option<String>,
    pub world_cached: bool,
    pub world_cycles: Option<Snapshot<world_cycles::CycleSnapshot>>,
    pub world_cycles_error: Option<String>,
    pub world_loading: bool,
    pub world_attempt: i64,
    pub world_request_language: Option<&'static str>,
    pub clock: i64,
    /// Last observed count, independent of the lifetime of a finished job.
    pub foundry_ready_count: usize,
    pub relic_query: String,
    pub relic_offset: usize,
    pub relic_generation: u64,
    pub relic_items: Vec<CatalogItem>,
    pub relic_slots: Vec<crate::relic_ui::RelicSlot>,
    pub active_slot: usize,
    pub relic_sources_open: bool,
    pub relic_map_requested: Option<String>,
    pub relic_generation_detail: u64,
    pub relic_error: Option<String>,
    pub relic_loading: bool,
    pub reward_id: String,
    pub runs: usize,
    pub price_context: Option<(usize, bool, nexus_domain::relic::PriceMethod)>,
    pub price_generation: u64,
    pub price_loading: bool,
    pub price_method: nexus_domain::relic::PriceMethod,
    pub reward_quotes: std::collections::HashMap<String, nexus_domain::relic::RewardQuote>,
    pub market_pending: Option<gpui::Task<()>>,
    pub relic_pending: Option<gpui::Task<()>>,
}
impl Default for LiveState {
    fn default() -> Self {
        Self {
            market_query: String::new(),
            market_offset: 0,
            market_list_scroll: gpui::ScrollHandle::new(),
            market_order_scroll: gpui::ScrollHandle::new(),
            market_generation: 0,
            market_items: vec![],
            market_item: None,
            orders: None,
            order_generation: 0,
            manifest_time: None,
            manifest_cached: false,
            orders_cached: false,
            orders_error: None,
            market_search_error: None,
            market_searching: false,
            market_error: None,
            market_loading: false,
            orders_loading: false,
            platform: 0,
            market_platform_open: false,
            crossplay: false,
            status: 1,
            side: 0,
            filter_values: Default::default(),
            world: None,
            world_language: None,
            world_error: None,
            world_cached: false,
            world_cycles: None,
            world_cycles_error: None,
            world_loading: false,
            world_attempt: 0,
            world_request_language: None,
            clock: now(),
            foundry_ready_count: 0,
            relic_query: String::new(),
            relic_offset: 0,
            relic_generation: 0,
            relic_items: vec![],
            relic_slots: vec![
                crate::relic_ui::RelicSlot::default();
                crate::relic_ui::MAX_RELIC_GROUPS
            ],
            active_slot: 0,
            relic_sources_open: false,
            relic_map_requested: None,
            relic_generation_detail: 0,
            relic_error: None,
            relic_loading: false,
            reward_id: String::new(),
            runs: 1,
            price_context: None,
            price_generation: 0,
            price_loading: false,
            price_method: Default::default(),
            reward_quotes: Default::default(),
            market_pending: None,
            relic_pending: None,
        }
    }
}
pub const PLATFORMS: [&str; 5] = ["pc", "ps4", "xbox", "switch", "mobile"];
pub fn age(time: i64) -> String {
    let seconds = now().saturating_sub(time).max(0);
    if seconds < 60 {
        format!("{seconds} {}", crate::i18n::choose("с назад", "s ago"))
    } else if seconds < 3600 {
        format!(
            "{} {}",
            seconds / 60,
            crate::i18n::choose("мин назад", "min ago")
        )
    } else if seconds < 86_400 {
        format!(
            "{} {}",
            seconds / 3600,
            crate::i18n::choose("ч назад", "h ago")
        )
    } else {
        format!(
            "{} {}",
            seconds / 86_400,
            crate::i18n::choose("дн. назад", "d ago")
        )
    }
}
pub fn left(entry: &Value) -> String {
    entry["expiry"]
        .as_str()
        .and_then(timestamp)
        .map(countdown)
        .unwrap_or_else(|| "Время не указано".into())
}
pub fn countdown(end: i64) -> String {
    let s = end.saturating_sub(now()).max(0);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
const WORLD_REFRESH_SECONDS: i64 = 10 * 60;
const WORLD_REQUEST_TIMEOUT_SECONDS: i64 = 55;
const WORLD_CYCLE_RETRY_SECONDS: i64 = 60;
const WORLD_CYCLES: [&str; 6] = [
    "earthCycle",
    "cetusCycle",
    "vallisCycle",
    "cambionCycle",
    "zarimanCycle",
    "duviriCycle",
];

/// Poll at ten-minute intervals, or at a known cycle boundary. A short retry is permitted
/// during the rollover window when the upstream snapshot has not caught up yet.
fn world_refresh_due(snapshot: Option<&Snapshot<Value>>, attempted_at: i64, current: i64) -> bool {
    if attempted_at <= 0 || current.saturating_sub(attempted_at) >= WORLD_REFRESH_SECONDS {
        return true;
    }
    snapshot.is_some_and(|snapshot| {
        WORLD_CYCLES.iter().any(|key| {
            snapshot.data[*key]["expiry"]
                .as_str()
                .and_then(timestamp)
                .is_some_and(|expiry| {
                    expiry <= current
                        && (expiry > attempted_at
                            || (current.saturating_sub(expiry) <= 5 * 60
                                && current.saturating_sub(attempted_at)
                                    >= WORLD_CYCLE_RETRY_SECONDS))
                })
        })
    })
}

fn fallback_boundary_due(
    snapshot: Option<&Snapshot<world_cycles::CycleSnapshot>>,
    attempted_at: i64,
    current: i64,
) -> bool {
    snapshot.is_some_and(|s| {
        s.data.cycles.values().any(|cycle| {
            let expiry = cycle.expires_at;
            expiry <= current
                && (expiry > attempted_at
                    || (current.saturating_sub(expiry) <= 300
                        && current.saturating_sub(attempted_at) >= 60))
        })
    })
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("—")
}

fn world_has_russian(value: &str) -> bool {
    value
        .chars()
        .any(|c| ('\u{0400}'..='\u{04ff}').contains(&c))
}

fn world_original(value: &str) -> String {
    if value.is_empty() || value == "—" || world_has_russian(value) {
        value.to_owned()
    } else {
        format!("{value} (ориг.)")
    }
}

/// Russian mission/faction names matched against WFCD's ru/missionTypes.json and
/// ru/factionsData.json; invasion descriptions use the matching game strings in
/// ru/languages.json (menu/*invasion*). DE's Russian patch notes 37, 40 and 45
/// establish newer mission and named Archon labels.
/// https://github.com/WFCD/warframe-worldstate-data/tree/master/data/ru
/// https://www.warframe.com/ru/patch-notes/pc/40-0-0
pub(crate) fn world_ru_word(value: &str) -> Option<&'static str> {
    match value.to_ascii_lowercase().replace('_', " ").as_str() {
        "corpus" => Some("Корпус"),
        "grineer" => Some("Гринир"),
        "infested" | "infestation" => Some("Заражённые"),
        "corrupted" => Some("Порабощённые"),
        "orokin" => Some("Орокин"),
        "sentient" => Some("Владеющие Разумом"),
        "narmer" => Some("Нармер"),
        "tenno" => Some("Тэнно"),
        "corpus siege" => Some("Осада Корпуса"),
        "grineer offensive" => Some("Наступление Гринир"),
        "phorid manifestation" => Some("Возрождение Форида"),
        "infested outbreak" => Some("Вспышка заражения"),
        "infestation subsiding" => Some("Заражение утихает"),
        "arena" | "rathuum" => Some("Ратуум"),
        "assault" => Some("Штурм"),
        "assassination" => Some("Убийство"),
        "capture" => Some("Захват"),
        "defense" => Some("Оборона"),
        "mobile defense" => Some("Мобильная оборона"),
        "disruption" => Some("Сбой"),
        "defection" => Some("Перебежчики"),
        "excavation" => Some("Раскопки"),
        "extermination" | "exterminate" => Some("Зачистка"),
        "hive" => Some("Улей"),
        "spy" => Some("Шпионаж"),
        "free roam" => Some("Свободное перемещение"),
        "conclave" => Some("Конклав"),
        "rescue" => Some("Спасение"),
        "hijack" => Some("Угон"),
        "sabotage" => Some("Диверсия"),
        "dark sector" => Some("Тёмный сектор"),
        "survival" => Some("Выживание"),
        "interception" => Some("Перехват"),
        "void cascade" => Some("Каскад Бездны"),
        "void flood" => Some("Потоп Бездны"),
        "void armageddon" => Some("Армагеддон Бездны"),
        "mirror defense" => Some("Зеркальная оборона"),
        "alchemy" => Some("Алхимия"),
        "convoy defense" => Some("Конвой"),
        "gift from the lotus" | "gifts from the lotus" => Some("Подарок от Лотос"),
        "archon amar" => Some("Архонт Амар"),
        "archon boreal" => Some("Архонт Бореаль"),
        "archon nira" => Some("Архонт Нира"),
        "phorid" => Some("Форид"),
        "lith" => Some("Лит"),
        "meso" => Some("Мезо"),
        "neo" => Some("Нео"),
        "axi" => Some("Акси"),
        "requiem" => Some("Реквием"),
        "omnia" => Some("Омниа"),
        "unknown" => Some("Неизвестно"),
        _ => None,
    }
}

fn world_ru_dictionary() -> &'static Value {
    // Offline, pinned WFCD translation data. Provenance and license are embedded in JSON.
    static DICTIONARY: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DICTIONARY.get_or_init(|| {
        serde_json::from_str(include_str!("../locales/world.ru.json")).unwrap_or(Value::Null)
    })
}

pub(crate) fn world_source(data: &Value) -> &'static str {
    if data["_nexus_source"] == "Digital Extremes" {
        "Digital Extremes"
    } else {
        "WarframeStat.us"
    }
}
pub(crate) fn world_word(value: &str) -> String {
    if crate::i18n::is_english() {
        value.to_owned()
    } else {
        world_ru_word(value)
            .map(str::to_owned)
            .or_else(|| {
                world_ru_dictionary()["sortie"][value]
                    .as_str()
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| world_original(value))
    }
}

/// A marked Russian transcription of proper names whose verified game localization
/// intentionally remains Latin. It never changes the underlying node or item identifiers.
fn world_transcribe_word(name: &str) -> Option<String> {
    let explicit = match name {
        "Olympus" => "Олимп",
        "Naeglar" => "Наэглар",
        "Amalthea" => "Амальтея",
        "Cervantes" => "Сервантес",
        "Augustus" => "Августус",
        "Tharsis" => "Фарсида",
        "War" => "Вар",
        "Cinxia" => "Цинксия",
        "Oceanum" => "Океанум",
        "Psamathe" => "Псамата",
        "Tethys" => "Тефия",
        "Mithra" => "Митра",
        "Cambire" => "Камбир",
        "Circulus" => "Циркулус",
        "Everest" => "Эверест",
        "Pago" => "Паго",
        "Nabuk" => "Набук",
        "Laomedeia" => "Лаомедея",
        "Yuvarium" => "Ювариум",
        "Persto" => "Персто",
        "Coral" => "Корал",
        "Basalt" => "Базальт",
        "Kronia" => "Крония",
        _ => "",
    };
    if !explicit.is_empty() {
        return Some(explicit.to_owned());
    }
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == '-' || c == '\'')
    {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let mut input = lower.as_str();
    let mut out = String::new();
    let groups = [
        ("shch", "щ"),
        ("sch", "ш"),
        ("tch", "ч"),
        ("ch", "ч"),
        ("sh", "ш"),
        ("th", "т"),
        ("ph", "ф"),
        ("kh", "х"),
        ("zh", "ж"),
        ("ts", "ц"),
        ("qu", "кв"),
        ("ae", "э"),
        ("oe", "ё"),
        ("ee", "и"),
        ("oo", "у"),
    ];
    while !input.is_empty() {
        if let Some((from, to)) = groups.iter().find(|(from, _)| input.starts_with(*from)) {
            out.push_str(to);
            input = &input[from.len()..];
        } else {
            let c = input.as_bytes()[0] as char;
            out.push_str(match c {
                'a' => "а",
                'b' => "б",
                'c' => "к",
                'd' => "д",
                'e' => "е",
                'f' => "ф",
                'g' => "г",
                'h' => "х",
                'i' => "и",
                'j' => "дж",
                'k' => "к",
                'l' => "л",
                'm' => "м",
                'n' => "н",
                'o' => "о",
                'p' => "п",
                'q' => "к",
                'r' => "р",
                's' => "с",
                't' => "т",
                'u' => "у",
                'v' => "в",
                'w' => "в",
                'x' => "кс",
                'y' => "и",
                'z' => "з",
                '-' => "-",
                '\'' => "’",
                _ => return None,
            });
            input = &input[1..];
        }
    }
    let mut chars = out.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().collect::<String>() + chars.as_str())
}

fn world_transcribe_node(name: &str) -> (String, bool) {
    let mut changed = false;
    let translated = name
        .split_whitespace()
        .map(|word| {
            if let Some(value) = world_transcribe_word(word) {
                changed = true;
                value
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    (translated, changed)
}

pub(crate) fn world_nightwave_text(task: &Value, title: bool) -> String {
    let field = if title { "title" } else { "desc" };
    let source = string(task, field);
    if crate::i18n::is_english() || world_has_russian(source) {
        return source.to_owned();
    }
    let key = task["id"]
        .as_str()
        .unwrap_or("")
        .trim_start_matches(|c: char| c.is_ascii_digit());
    let dictionary = &world_ru_dictionary()["nightwave"][key];
    let (en_key, ru_key) = if title {
        ("en_title", "ru_title")
    } else {
        ("en_desc", "ru_desc")
    };
    if dictionary[en_key]
        .as_str()
        .is_some_and(|text| text.eq_ignore_ascii_case(source))
        && let Some(text) = dictionary[ru_key].as_str()
    {
        return text.to_owned();
    }
    if title {
        // For permanent weekly variants, preserve the original Roman number.
        for (en, ru) in [
            ("Mission Complete ", "Миссия выполнена"),
            ("Eximus Eliminator ", "Устранитель эксимусов"),
            ("Not a Warning Shot ", "Не предупредительный выстрел"),
        ] {
            if let Some(suffix) = source
                .strip_prefix(en)
                .filter(|s| !s.is_empty() && s.chars().all(|c| "IVXLCDM".contains(c)))
            {
                return format!("{ru} {suffix} (перевод Nexus)");
            }
        }
        if source == "Season Weekly Bow Offense" {
            return "Испытание с луком (перевод Nexus)".into();
        }
    } else {
        if task["id"] == "seasonweeklybowoffense"
            && source.eq_ignore_ascii_case("Kill 150 enemies with a Primary Bow.")
        {
            return "Убейте 150 врагов из основного оружия (лука). (перевод Nexus)".into();
        }
        if source.starts_with("[PH]") {
            return format!(
                "Описание ещё не опубликовано источником; уточните цель и количество в игре. (ориг.: {source})"
            );
        }
        let lower = source.to_ascii_lowercase();
        for (prefix, suffix, russian) in [
            ("complete any ", " missions", "Завершите любые миссии"),
            ("kill ", " enemies", "Убейте врагов"),
            ("kill ", " eximus", "Убейте эксимусов"),
            ("pick up ", " mods", "Подберите моды"),
            ("complete ", " sorties", "Завершите вылазки"),
        ] {
            if let Some(amount) = lower
                .strip_prefix(prefix)
                .and_then(|s| s.strip_suffix(suffix))
            {
                let digits = amount.replace(",", "");
                if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
                    return format!("{russian}: {digits} (перевод Nexus)");
                }
            }
        }
    }
    world_original(source)
}

// Planet names verified against the catalogue's systemName/_ru.systemName pairs
// and WFCD ru/solNodes.json. Many localized Warframe nodes intentionally retain
// their Latin name (e.g. Cinxia), which is kept when verified by the catalog.
pub(crate) fn world_ru_planet(value: &str) -> Option<&'static str> {
    match value {
        "Ceres" => Some("Церера"),
        "Deimos" => Some("Деймос"),
        "Duviri" => Some("Дувири"),
        "Earth" => Some("Земля"),
        "Eris" => Some("Эрида"),
        "Eris Mortem" => Some("Эрида Мортем"),
        "Europa" => Some("Европа"),
        "Fornax" => Some("Форнакс"),
        "Höllvania" => Some("Хёльвания"),
        "Jupiter" => Some("Юпитер"),
        "Kuva Fortress" => Some("Крепость Кувы"),
        "Lua" => Some("Луа"),
        "Mars" => Some("Марс"),
        "Mercury" => Some("Меркурий"),
        "Neptune" => Some("Нептун"),
        "Perita" => Some("Перита"),
        "Phobos" => Some("Фобос"),
        "Pluto" => Some("Плутон"),
        "Saturn" => Some("Сатурн"),
        "Sedna" => Some("Седна"),
        "Uranus" => Some("Уран"),
        "Venus" => Some("Венера"),
        "Void" => Some("Бездна"),
        "Zariman" => Some("Зариман"),
        _ => None,
    }
}

pub(crate) fn world_node(data: &Value, source: &str) -> String {
    if crate::i18n::is_english() {
        return source.to_owned();
    }
    let localized = data["_nexus_ru_nodes"][source]
        .as_str()
        .or_else(|| world_ru_dictionary()["nodes"][source].as_str())
        .unwrap_or(source);
    if let Some((name, planet)) = localized
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
    {
        let planet = world_ru_planet(planet).unwrap_or(planet);
        let relay = name
            .strip_suffix(" Relay")
            .map(|relay| format!("Реле {relay}"));
        let (name, marked) = world_transcribe_node(relay.as_deref().unwrap_or(name));
        return format!("{}{} ({planet})", if marked { "≈ " } else { "" }, name);
    }
    if localized.starts_with("SolNode") || localized.starts_with("TauNode") {
        return world_original(localized);
    }
    let (translated, marked) = world_transcribe_node(localized);
    if marked {
        format!("≈ {translated}")
    } else {
        world_original(localized)
    }
}

/// Fissures and invasions track exact in-game node spelling for star-chart lookup. Preserve
/// official/local catalogue names, including Latin spelling, and localize only the
/// system when no verified full localized node label is available.
fn world_game_node_ru(data: &Value, source: &str) -> String {
    let localized = data["_nexus_ru_nodes"][source]
        .as_str()
        .or_else(|| world_ru_dictionary()["nodes"][source].as_str())
        .unwrap_or(source);
    if let Some((name, planet)) = localized
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
    {
        let planet = world_ru_planet(planet).unwrap_or(planet);
        return format!("{name} ({planet})");
    }
    if localized.starts_with("SolNode") || localized.starts_with("TauNode") {
        return world_original(localized);
    }
    localized.to_owned()
}

pub(crate) fn world_game_node(data: &Value, source: &str) -> String {
    if crate::i18n::is_english() {
        source.to_owned()
    } else {
        world_game_node_ru(data, source)
    }
}

fn world_reward_name(data: &Value, reward: &Value) -> String {
    let source = string(reward, "type");
    if crate::i18n::is_english() {
        return source.to_owned();
    }
    reward["uniqueName"]
        .as_str()
        .and_then(|id| data["_nexus_ru_rewards"][id].as_str())
        .or_else(|| data["_nexus_ru_named_rewards"][source].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| world_original(source))
}

fn world_named_reward(data: &Value, source: &str) -> String {
    if crate::i18n::is_english() {
        return source.to_owned();
    }
    data["_nexus_ru_named_rewards"][source]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| world_original(source))
}
/// Only screens showing a second-by-second countdown need an idle repaint each
/// second. Snapshot ages may tick every five seconds; content events still
/// invalidate immediately through poll_core. Full item details do not inherit
/// their previous section's countdown cadence.
fn live_clock_redraw(section: usize, detail: bool, current: i64) -> bool {
    if detail {
        return current % 5 == 0;
    }
    match section {
        0 | 3 | crate::FOUNDRY_SECTION => true,
        2 | 4 | 7 | crate::STAR_CHART_SECTION => current % 5 == 0,
        _ => false,
    }
}

impl Nexus {
    pub fn live_send(&mut self, command: LiveCommand) {
        if self.core.commands.send(Command::Live(command)).is_err() {
            crate::diagnostics::note("Live data service stopped");
        }
    }
    pub fn live_tick(&mut self, cx: &mut Context<Self>) {
        let current = now();
        if current == self.live.clock {
            return;
        }
        self.live.clock = current;
        if self.startup.finished {
            // A startup cancellation or a lost response must not leave the UI loading forever.
            if self.live.world_request_language.is_some()
                && current.saturating_sub(self.live.world_attempt) >= WORLD_REQUEST_TIMEOUT_SECONDS
            {
                self.live.world_request_language = None;
                self.live.world_loading = false;
                self.live.world_error =
                    Some("Источник не ответил вовремя. Повторим автоматически.".into());
                cx.notify();
            }
            if self.live.world_request_language.is_none()
                && !self.live.world_loading
                && (world_refresh_due(
                    self.live.world.as_ref().filter(|s| {
                        !world_cycles::needs_fallback(&s.data, s.fetched_at, current)
                            || self
                                .live
                                .world_cycles
                                .as_ref()
                                .is_none_or(|c| !c.data.fresh(current))
                    }),
                    self.live.world_attempt,
                    current,
                ) || fallback_boundary_due(
                    self.live.world_cycles.as_ref().filter(|_| {
                        self.live.world.as_ref().is_none_or(|s| {
                            world_cycles::needs_fallback(&s.data, s.fetched_at, current)
                        })
                    }),
                    self.live.world_attempt,
                    current,
                ) || (self.live.world.is_none()
                    && self
                        .live
                        .world_cycles
                        .as_ref()
                        .is_none_or(|c| !c.data.fresh(current))
                    && current.saturating_sub(self.live.world_attempt) >= 60)
                    || (self.live.world.is_some()
                        && self.live.world_language != Some(crate::i18n::choose("ru", "en"))
                        && current.saturating_sub(self.live.world_attempt)
                            >= WORLD_CYCLE_RETRY_SECONDS))
            {
                // A forced request also bypasses the worker's short cache TTL at cycle rollover.
                self.refresh_world(true, cx);
            }
        }
        // Counts change at a craft boundary, not on every second during the entire
        // lifetime of an unclaimed item. Preserve immediate badge updates without
        // invalidating a heavy library/editor page forever.
        let count = self.foundry_ready();
        let badge_changed = std::mem::replace(&mut self.live.foundry_ready_count, count) != count;
        if badge_changed
            || live_clock_redraw(
                self.section,
                self.core.full_page || self.comparison.open,
                current,
            )
        {
            cx.notify();
        }
    }
    pub fn live_event(&mut self, event: LiveEvent, cx: &mut Context<Self>) {
        match event {
            LiveEvent::PlannerPrice { generation, quote }
                if generation == self.profile.planner_quote_generation =>
            {
                self.profile.planner_quotes.insert(quote.id.clone(), quote);
            }
            LiveEvent::PlannerPricesDone { generation }
                if generation == self.profile.planner_quote_generation =>
            {
                self.profile.planner_quote_pending = false;
            }
            LiveEvent::Manifest {
                i64_time,
                cached,
                refreshing,
            } => {
                self.live.manifest_time = Some(i64_time);
                self.live.manifest_cached = cached;
                self.live.market_loading = refreshing;
                if !refreshing {
                    self.live.market_error = None;
                }
                if self.startup.finished {
                    self.market_search_now(cx);
                }
                if self
                    .live
                    .relic_slots
                    .iter()
                    .any(|slot| slot.item().is_some())
                {
                    self.refresh_reward_prices(false, cx);
                }
                if self.core.selected.is_some() {
                    self.link_selected();
                }
            }
            LiveEvent::MarketResults { generation, items }
                if generation == self.live.market_generation =>
            {
                self.live.market_items = items;
                self.live.market_pending = None;
                self.remember_market_page(generation);
                self.live.market_search_error = None;
                self.live.market_searching = false;
            }
            LiveEvent::Orders {
                generation,
                snapshot,
                cached,
                refreshing,
            } if self.market_order_matches(generation) => {
                self.live.orders_loading = refreshing;
                self.live.orders_cached = cached;
                if !refreshing {
                    self.live.orders_error = None;
                }
                self.live.orders = Some(snapshot);
                self.remember_market_orders(generation);
            }
            LiveEvent::Link { generation, item } if generation == self.core.detail_generation => {
                self.core.market_link = item;
                self.core.market_link_checked = true;
                self.core.market_link_failed = false;
            }
            LiveEvent::WorldCycles { snapshot, error } => {
                if let Some(snapshot) = snapshot {
                    self.live.world_cycles = Some(snapshot);
                }
                if let Some(message) = &error {
                    crate::diagnostics::note(&format!("DE cycle fallback failed: {message}"));
                }
                self.live.world_cycles_error = error;
            }
            LiveEvent::World {
                language,
                snapshot,
                cached,
                refreshing,
            } if language == crate::i18n::choose("ru", "en") => {
                self.live.world_loading = refreshing;
                self.live.world_cached = cached;
                if refreshing {
                    self.live.world_request_language = Some(language);
                    self.live.world_attempt = self.live.world_attempt.max(now());
                } else {
                    self.live.world_request_language = None;
                    self.live.world_error = None;
                    self.live.world_attempt = self.live.world_attempt.max(snapshot.fetched_at);
                }
                self.live.world_language = Some(language);
                self.live.world = Some(snapshot);
            }
            LiveEvent::RelicResults { generation, items }
                if generation == self.live.relic_generation =>
            {
                self.live.relic_items = items;
                self.live.relic_pending = None;
                self.live.relic_error = None;
                self.live.relic_loading = false;
                self.remember_relic_page(generation);
            }
            LiveEvent::RelicFamily { generation, items } => {
                self.relic_family_loaded(generation, items, cx);
            }
            LiveEvent::RewardPrice { generation, quote }
                if generation == self.live.price_generation =>
            {
                self.live.reward_quotes.insert(quote.id.clone(), quote);
            }
            LiveEvent::RewardPricesDone { generation }
                if generation == self.live.price_generation =>
            {
                self.live.price_loading = false;
            }
            LiveEvent::Error {
                operation,
                generation,
                message,
                status,
            } => match operation {
                "world" if generation == Some(u64::from(crate::i18n::is_english())) => {
                    self.live.world_loading = false;
                    self.live.world_request_language = None;
                    self.live.world_attempt = now();
                    crate::diagnostics::note(&format!("Worldstate update failed: {message}"));
                    self.live.world_error = Some(match status {
                        Some(code) => format!(
                            "Источник мира временно недоступен (HTTP {code}). Повторим автоматически."
                        ),
                        None => {
                            "Не удалось обновить состояние мира. Повторим автоматически.".into()
                        }
                    });
                }
                "relic-search" if generation == Some(self.live.relic_generation) => {
                    self.live.relic_loading = false;
                    self.live.relic_error = Some(message);
                }
                "relic-family" => {
                    if let Some(slot) = self
                        .live
                        .relic_slots
                        .iter_mut()
                        .find(|s| Some(s.generation) == generation)
                    {
                        slot.loading = false;
                        slot.error = Some(message);
                    }
                }
                "link" if generation == Some(self.core.detail_generation) => {
                    self.core.market_link_checked = false;
                    self.core.market_link_failed = true;
                }
                "orders"
                    if generation
                        .is_some_and(|generation| self.market_order_matches(generation)) =>
                {
                    self.live.orders_loading = false;
                    self.live.orders_error = Some(message);
                }
                "market-search" if generation == Some(self.live.market_generation) => {
                    self.live.market_search_error = Some(message);
                    self.live.market_items.clear();
                    self.live.market_searching = false;
                }
                "manifest" => {
                    self.live.market_loading = false;
                    self.live.market_error = Some(message);
                }
                _ => {}
            },
            _ => {}
        }
        cx.notify();
    }
    pub fn market_search_now(&mut self, cx: &mut Context<Self>) {
        self.live.market_generation += 1;
        self.live.market_pending = None;
        self.begin_market_page();
        self.live.market_search_error = None;
        self.live.market_searching = true;
        self.live.market_items.clear();
        if self
            .core
            .commands
            .send(Command::Live(LiveCommand::MarketSearch {
                generation: self.live.market_generation,
                query: self.live.market_query.clone(),
                offset: self.live.market_offset,
            }))
            .is_err()
        {
            self.live.market_search_error = Some("Служба данных остановлена".into());
            self.live.market_items.clear();
            self.live.market_searching = false;
        }
        cx.notify();
    }
    pub fn market_query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.live.market_query = query;
        self.live.market_offset = 0;
        self.live.market_list_scroll.set_offset(Default::default());
        self.live.market_searching = true;
        self.live.market_search_error = None;
        self.live.market_items.clear();
        self.live.market_generation += 1;
        let generation = self.live.market_generation;
        self.live.market_pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.live.market_generation == generation {
                    this.market_search_now(cx);
                }
            });
        }));
        cx.notify();
    }
    pub fn refresh_manifest(&mut self, force: bool, cx: &mut Context<Self>) {
        self.live.market_loading = true;
        self.live.market_error = None;
        if self
            .core
            .commands
            .send(Command::Live(LiveCommand::Manifest { force }))
            .is_err()
        {
            self.live.market_loading = false;
            self.live.market_error = Some("Служба данных остановлена".into());
        }
        cx.notify();
    }
    pub fn refresh_world(&mut self, force: bool, cx: &mut Context<Self>) {
        let language = crate::i18n::choose("ru", "en");
        let current = now();
        // Keep one request in flight for the active language, including manual refresh clicks.
        if self.live.world_request_language == Some(language) {
            return;
        }
        // Navigating back to a recently updated world should not issue a redundant request.
        // If a known cycle has ended, bypass the worker's TTL even when navigation requested it.
        let force =
            force || world_refresh_due(self.live.world.as_ref(), self.live.world_attempt, current);
        if !force && self.live.world.is_some() && self.live.world_language == Some(language) {
            return;
        }
        self.live.world_loading = true;
        self.live.world_error = None;
        self.live.world_attempt = current;
        self.live.world_request_language = Some(language);
        if self
            .core
            .commands
            .send(Command::Live(LiveCommand::World { force, language }))
            .is_err()
        {
            self.live.world_request_language = None;
            self.live.world_loading = false;
            self.live.world_error =
                Some("Служба данных остановлена. Повторим автоматически.".into());
        }
        cx.notify();
    }
    pub fn link_selected(&mut self) {
        if let Some(item) = &self.core.selected {
            self.core.market_link_checked = false;
            self.core.market_link_failed = self
                .core
                .commands
                .send(Command::Live(LiveCommand::Link {
                    generation: self.core.detail_generation,
                    id: item.id.clone(),
                }))
                .is_err();
        }
    }
    pub(crate) fn set_market_filter_value(
        &mut self,
        index: usize,
        value: String,
        cx: &mut Context<Self>,
    ) {
        // TextInput::set_text does not emit Changed. Update both copies so quick
        // choices, reset and the numeric edit field always filter the same data.
        self.live.filter_values[index] = value.clone();
        self.market_filters[index].update(cx, |field, cx| field.set_text(value, cx));
        self.live.market_order_scroll.set_offset(Default::default());
        cx.notify();
    }
    pub(crate) fn market_select(&mut self, item: MarketItem, cx: &mut Context<Self>) {
        let changed_item = self
            .live
            .market_item
            .as_ref()
            .is_none_or(|old| old.id != item.id);
        // Rank is item-specific: an arbitrary selection from a rank-10 mod
        // must never hide all orders for a prime part or a rank-5 arcane.
        if changed_item || item.rank_filter(&self.live.filter_values[3]).is_err() {
            self.set_market_filter_value(3, String::new(), cx);
        }
        self.live.market_item = Some(item);
        self.live.market_order_scroll.set_offset(Default::default());
        self.live.orders = None;
        self.refresh_orders(false, cx);
    }
    pub fn market_open(&mut self, item: MarketItem, cx: &mut Context<Self>) {
        if self.section == 4
            && !self.core.full_page
            && !self.comparison.open
            && self
                .live
                .market_item
                .as_ref()
                .is_none_or(|old| old.id != item.id)
        {
            self.remember_navigation();
        }
        self.navigate(4, cx);
        self.market_select(item, cx);
    }
    pub fn refresh_orders(&mut self, force: bool, cx: &mut Context<Self>) {
        if let Some(item) = self.live.market_item.clone() {
            self.live.order_generation += 1;
            self.begin_market_orders();
            self.live.orders_loading = true;
            self.live.orders_error = None;
            if self
                .core
                .commands
                .send(Command::Live(LiveCommand::Orders {
                    generation: self.live.order_generation,
                    item: Box::new(item),
                    platform: PLATFORMS[self.live.platform].into(),
                    crossplay: self.live.crossplay,
                    force,
                }))
                .is_err()
            {
                self.live.orders_loading = false;
                self.live.orders_error = Some("Служба данных остановлена".into());
            }
        }
        cx.notify();
    }
    pub(crate) fn order_filter(&self) -> Result<OrderFilter, String> {
        let mut values = [None; 3];
        for (i, s) in self.live.filter_values.iter().take(3).enumerate() {
            if !s.trim().is_empty() {
                values[i] = Some(s.trim().parse::<u64>().map_err(|_| {
                    crate::i18n::choose(
                        "В фильтрах нужны целые неотрицательные числа",
                        "Filters require non-negative integers",
                    )
                    .to_owned()
                })?);
            }
        }
        if matches!((values[0],values[1]),(Some(a),Some(b)) if a>b) {
            return Err(crate::i18n::choose(
                "Минимальная цена больше максимальной",
                "Minimum price exceeds maximum price",
            )
            .into());
        }
        let rank = if let Some(item) = &self.live.market_item {
            use nexus_domain::live::RankFilterError;
            item.rank_filter(&self.live.filter_values[3])
                .map_err(|err| {
                    use crate::i18n::choose;
                    match err {
                        RankFilterError::InvalidNumber => choose(
                            "Ранг — целое неотрицательное число",
                            "Rank must be a non-negative integer",
                        )
                        .to_owned(),
                        RankFilterError::NotRanked => choose(
                            "У этого предмета нет рангов в каталоге Market",
                            "This item has no ranks in the Market catalogue",
                        )
                        .to_owned(),
                        RankFilterError::AboveMaximum(max) => {
                            format!("{} 0–{max}", choose("Допустимый ранг:", "Valid rank:"))
                        }
                    }
                })?
        } else {
            None
        };
        Ok(OrderFilter {
            status: ["", "online", "ingame"][self.live.status].into(),
            side: ["", "sell", "buy"][self.live.side].into(),
            min_price: values[0],
            max_price: values[1],
            min_quantity: values[2].unwrap_or(1),
            rank,
        })
    }
    fn world_cycle_panel(&self, primary: Option<&Snapshot<Value>>) -> Div {
        let t = THEMES[self.theme];
        let current = now();
        let fallback = self.live.world_cycles.as_ref();
        let mut grid = div()
            .grid()
            .grid_cols(if self.compact { 3 } else { 2 })
            .gap_2();
        for (key, label) in [
            ("earthCycle", "Земля"),
            ("cetusCycle", "Цетус"),
            ("vallisCycle", "Долина Сфер"),
            ("cambionCycle", "Камбион"),
            ("zarimanCycle", "Зариман"),
            ("duviriCycle", "Дувири"),
        ] {
            let normal = primary
                .filter(|s| world_cycles::usable_primary(&s.data, key, s.fetched_at, current));
            let alternate = fallback
                .filter(|s| s.data.fresh(current))
                .and_then(|s| s.data.cycles.get(key))
                .filter(|c| c.expires_at > current);
            let selected = normal
                .and_then(|data| {
                    Some((
                        data.data[key]["state"].as_str()?,
                        data.data[key]["expiry"].as_str().and_then(timestamp)?,
                        false,
                    ))
                })
                .or_else(|| alternate.map(|cycle| (cycle.state.as_str(), cycle.expires_at, true)));
            let (state, time, source) = match selected {
                Some((state, expiry, true)) => (
                    state,
                    countdown(expiry),
                    crate::i18n::choose("Расчёт · DE", "Calculated · DE"),
                ),
                Some((state, expiry, false)) => (state, countdown(expiry), "WarframeStat.us"),
                None => (
                    "Ожидаем снимок",
                    "—".into(),
                    crate::i18n::choose("Нет актуального источника", "No current source"),
                ),
            };
            let label_state = match state {
                "day" => "День",
                "night" => "Ночь",
                "warm" => "Тепло",
                "cold" => "Холод",
                "fass" => "Фасс",
                "vome" => "Воум",
                "grineer" => "Гринир",
                "corpus" => "Корпус",
                "joy" => "Радость",
                "anger" => "Гнев",
                "envy" => "Зависть",
                "sorrow" => "Печаль",
                "fear" => "Страх",
                other => other,
            };
            grid = grid.child(
                panel(t)
                    .w_full()
                    .min_w_0()
                    .p_2()
                    .gap_1()
                    .child(div().text_sm().child(tr(label)))
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .text_xs()
                            .child(tr(label_state.to_owned())),
                    )
                    .child(div().text_lg().line_height(px(24.)).child(time))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(source)),
            );
        }
        let mut result = div().flex().flex_col().gap_2().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .child(div().text_lg().child(tr("Циклы локаций")))
                .child(
                    button(t, false)
                        .id("external-game-timer")
                        .text_xs()
                        .child("GameTimerPro ↗")
                        .on_click(|_, _, cx| {
                            cx.open_url("https://www.gametimerpro.com/warframe-timers/")
                        }),
                ),
        );
        let using_fallback =
            primary.is_none_or(|d| world_cycles::needs_fallback(&d.data, d.fetched_at, current));
        if using_fallback {
            if let Some(snapshot) = fallback {
                result = result.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(crate::i18n::choose(
                            "Снимок Digital Extremes ·",
                            "Digital Extremes snapshot ·",
                        ))
                        .child(tr(age(snapshot.data.source_at))),
                );
            }
            if self.live.world_cycles_error.is_some() {
                result = result.child(div().text_sm().text_color(rgb(t.accent)).child(
                    crate::i18n::choose(
                        "Резервный источник циклов доступен не полностью. Повторим при обновлении.",
                        "The backup cycle source is not fully available. Will retry on refresh.",
                    ),
                ));
            }
        }
        result.child(grid)
    }
    pub fn world_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let now = now();
        let mut root = crate::design_ui::page(t).w_full().gap_3().child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_2xl()
                        .line_height(gpui::px(32.))
                        .child(tr("Мир · PC")),
                )
                .child(
                    button(t, false)
                        .id("world-refresh")
                        .child(tr(if self.live.world_loading {
                            "Обновление…"
                        } else {
                            "Обновить мир"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_world(true, cx))),
                ),
        );
        if let Some(e) = &self.live.world_error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(e.clone()))
                    .child(div().child(tr(if self.live.world.is_some() {
                        "Показан последний полученный снимок."
                    } else {
                        "Сохранённого снимка пока нет."
                    }))),
            );
        }
        let Some(snapshot) = &self.live.world else {
            return root.child(self.world_cycle_panel(None)).child(tr(
                if self.live.world_loading {
                    "Загрузка Worldstate… Сохранённого снимка пока нет."
                } else {
                    "Данные мира пока недоступны. Нажмите «Обновить мир», чтобы попробовать снова."
                },
            ));
        };
        let data = &snapshot.data;
        if self
            .live
            .world_language
            .is_some_and(|lang| lang != crate::i18n::choose("ru", "en"))
        {
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose(
                "Последний снимок получен на другом языке. Названия обновятся, когда источник ответит.",
                "The last snapshot is in another language. Names will update when the source responds.",
            )));
        }
        if data["_nexus_default_locale"].as_bool() == Some(true) {
            root = root.child(div().text_sm().text_color(rgb(t.muted)).child(crate::i18n::choose(
                "Источник вернул данные без выбора языка. Часть названий может быть на языке оригинала.",
                "The source returned its default language. Some names may be in the original language.",
            )));
        }
        let server = data["timestamp"].as_str().and_then(timestamp);
        let stale = snapshot.stale(now, WORLD_REFRESH_SECONDS + 60)
            || server.is_none_or(|s| {
                snapshot.fetched_at.saturating_sub(s) > 180
                    || now.saturating_sub(s) > WORLD_REFRESH_SECONDS + 60
                    || s > now.saturating_add(60)
                    || s > snapshot.fetched_at.saturating_add(60)
                    || snapshot.fetched_at > now.saturating_add(60)
            });
        let source_status = if stale {
            crate::i18n::choose(
                "Снимок устарел · доступность не подтверждена",
                "Expired snapshot · availability unconfirmed",
            )
        } else if self.live.world_error.is_some() {
            crate::i18n::choose(
                "Последний снимок · обновление не удалось",
                "Last snapshot · refresh failed",
            )
        } else if self.live.world_cached {
            crate::i18n::choose("Сохранённый снимок", "Cached snapshot")
        } else {
            crate::i18n::choose("Полученный снимок", "Fetched snapshot")
        };
        let fetching = if self.live.world_loading {
            crate::i18n::choose(" · обновляем", " · refreshing")
        } else {
            ""
        };
        // `age` uses Russian templates translated by child(); split status and timestamps
        // to retain localization without losing source identity.
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .text_sm()
                .text_color(rgb(if stale || self.live.world_error.is_some() {
                    t.accent
                } else {
                    t.muted
                }))
                .child(format!(
                    "{source_status}{fetching} · {}",
                    world_source(data)
                ))
                .child(
                    div()
                        .text_color(rgb(t.muted))
                        .child(crate::i18n::choose("Получено:", "Fetched:")),
                )
                .child(tr(age(snapshot.fetched_at)))
                .child(
                    div()
                        .text_color(rgb(t.muted))
                        .child(crate::i18n::choose("Сервер:", "Server:")),
                )
                .child(tr(server.map(age).unwrap_or_else(|| "—".into()))),
        );
        if data["_nexus_partial"] == true {
            root = root.child(div().text_sm().text_color(rgb(t.muted)).child(crate::i18n::choose(
                "Официальный резервный снимок. Некоторые активности и значения могут отсутствовать; показываем только подтверждённые поля.",
                "Official backup snapshot. Some activities and values may be unavailable; only verified fields are shown.",
            )));
        }
        let tabs = div()
            .id("world-tablist")
            .role(gpui::Role::TabList)
            .flex()
            .flex_wrap()
            .gap_1()
            .border_b_1()
            .border_color(gpui::rgba(t.border))
            .children(
                ["Обзор", "Разломы", "Вторжения", "Ночная волна", "Новости"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        crate::design_ui::accessible_tab(
                            t,
                            self.world_tab == index,
                            ("world-tab", index),
                            crate::i18n::text(label),
                        )
                        .child(tr(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.world_tab = index;
                            this.section_scroll[3].set_offset(gpui::point(px(0.), px(0.)));
                            cx.notify();
                        }))
                    }),
            );
        root = root.child(tabs);
        let mut overview = div().flex().flex_col().gap_4();
        let mut rifts = div().flex().flex_col().gap_3();
        let mut invasions_view = div().flex().flex_col().gap_3();
        let mut nightwave_view = div().flex().flex_col().gap_3();
        let mut news_view = div().flex().flex_col().gap_3();
        let cycles = if self.world_tab == 0 {
            self.world_cycle_panel(Some(snapshot))
        } else {
            div()
        };
        let mut overview_links = div().grid().grid_cols(3).gap_2();
        for (count, label, index) in [
            (
                data["fissures"]
                    .as_array()
                    .map(|v| v.iter().filter(|v| is_active(v, now)).count()),
                "Разломы",
                1,
            ),
            (
                data["invasions"].as_array().map(|v| {
                    v.iter()
                        .filter(|v| v["completed"].as_bool() == Some(false))
                        .count()
                }),
                "Вторжения",
                2,
            ),
            (
                data["nightwave"]["activeChallenges"]
                    .as_array()
                    .map(|v| v.iter().filter(|v| is_active(v, now)).count()),
                "Ночная волна",
                3,
            ),
        ] {
            overview_links = overview_links.child(
                crate::design_ui::accessible_button(
                    t,
                    false,
                    ("world-overview-link", index),
                    crate::i18n::text(label),
                )
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .when(self.compact, |el| el.flex_col().items_center().p_2())
                .child(div().min_w_0().text_xs().child(tr(label)))
                .child(
                    div()
                        .text_color(rgb(t.accent))
                        .child(count.map_or("—".to_owned(), |v| v.to_string())),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.world_tab = index;
                    this.section_scroll[3].set_offset(gpui::point(px(0.), px(0.)));
                    cx.notify();
                })),
            );
        }
        overview = overview.child(div().text_lg().child(tr("Особые активности и торговец")));
        if self.world_tab == 1 {
            rifts = rifts
                .child(
                    div().flex().flex_wrap().gap_1().children(
                        [
                            "Все эпохи",
                            "Lith",
                            "Meso",
                            "Neo",
                            "Axi",
                            "Requiem",
                            "Omnia",
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, label)| {
                            crate::design_ui::accessible_button(
                                t,
                                self.world_tier == i,
                                ("world-tier", i),
                                if i == 0 {
                                    crate::i18n::text("Все эпохи")
                                } else {
                                    world_word(label)
                                },
                            )
                            .text_xs()
                            .child(if i == 0 {
                                tr("Все эпохи")
                            } else {
                                tr(world_word(label))
                            })
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.world_tier = i;
                                    cx.notify();
                                },
                            ))
                        }),
                    ),
                )
                .child(
                    div().flex().flex_wrap().gap_1().children(
                        ["Все режимы", "Обычные", "Стальной путь", "Штормы"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| {
                                crate::design_ui::accessible_button(
                                    t,
                                    self.world_mode == i,
                                    ("world-mode", i),
                                    crate::i18n::text(label),
                                )
                                .text_xs()
                                .child(tr(label))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.world_mode = i;
                                        cx.notify();
                                    },
                                ))
                            }),
                    ),
                );
            let mut fissures: Vec<_> = data["fissures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| is_active(f, now))
                .collect();
            let tier = ["", "Lith", "Meso", "Neo", "Axi", "Requiem", "Omnia"][self.world_tier];
            fissures.retain(|f| {
                (tier.is_empty() || string(f, "tier") == tier)
                    && match self.world_mode {
                        1 => {
                            f["isHard"].as_bool() != Some(true)
                                && f["isStorm"].as_bool() != Some(true)
                        }
                        2 => f["isHard"].as_bool() == Some(true),
                        3 => f["isStorm"].as_bool() == Some(true),
                        _ => true,
                    }
            });
            fissures.sort_by_key(|f| f["expiry"].as_str().and_then(timestamp).unwrap_or(i64::MAX));
            if fissures.is_empty() && data["fissures"].is_array() {
                rifts = rifts.child(crate::i18n::choose(
                    "В снимке нет разломов по выбранным фильтрам",
                    "No fissures in the snapshot match these filters",
                ));
            }
            for fissure in fissures {
                let tier = string(fissure, "tier").to_owned();
                let query = tier.clone();
                rifts = rifts.child(
                    panel(t)
                        .p_3()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                .child(tr(format!(
                                    "{} · {} · {}{}{}",
                                    world_word(&tier),
                                    world_game_node(data, string(fissure, "node")),
                                    world_word(string(fissure, "missionType")),
                                    if fissure["isHard"].as_bool() == Some(true) {
                                        " · Стальной путь"
                                    } else {
                                        ""
                                    },
                                    if fissure["isStorm"].as_bool() == Some(true) {
                                        " · Шторм"
                                    } else {
                                        ""
                                    }
                                )))
                                .child(
                                    button(t, false)
                                        .id(gpui::SharedString::from(format!(
                                            "fissure-{}",
                                            string(fissure, "id")
                                        )))
                                        .text_xs()
                                        .child(tr("Подобрать реликвии →"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_relic_query(query.clone(), cx);
                                            this.navigate(2, cx);
                                        })),
                                ),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                            "До окончания {}{}",
                            left(fissure),
                            if stale {
                                " · доступность требует обновления"
                            } else {
                                ""
                            }
                        )))),
                );
            }
        }
        if self.world_tab == 0 {
            for (key, label) in [
                ("sortie", "Вылазка"),
                ("archonHunt", "Архонтская охота"),
                ("arbitration", "Арбитраж"),
            ] {
                let event = &data[key];
                if is_active(event, now) {
                    let mut card = panel(t)
                        .p_3()
                        .gap_2()
                        .child(div().text_lg().line_height(gpui::px(24.)).child(tr(label)))
                        .child(tr(format!(
                            "{} · до окончания {}",
                            if let Some(boss) = event["boss"].as_str() {
                                world_word(boss)
                            } else {
                                world_game_node(data, string(event, "node"))
                            },
                            left(event)
                        )));
                    for mission in event["variants"]
                        .as_array()
                        .or_else(|| event["missions"].as_array())
                        .into_iter()
                        .flatten()
                    {
                        card = card.child(div().text_sm().child(tr(format!(
                            "{} · {}",
                            world_game_node(data, string(mission, "node")),
                            world_word(mission["missionType"]
                                .as_str()
                                .or_else(|| mission["type"].as_str())
                                .unwrap_or("—"))
                        ))));
                        if let Some(modifier) =
                            mission["modifier"].as_str().filter(|s| !s.is_empty())
                        {
                            card = card.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(world_word(modifier)),
                            );
                        }
                    }
                    overview = overview.child(card);
                }
            }
            for (index, alert) in data["alerts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| is_active(e, now))
                .take(12)
                .enumerate()
            {
                let mission = &alert["mission"];
                let mut card = panel(t)
                    .p_3()
                    .gap_2()
                    .child(div().text_lg().line_height(gpui::px(24.)).child(tr(format!(
                        "{} · {}",
                        world_word(string(mission, "description")),
                        world_game_node(data, string(mission, "node"))
                    ))))
                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                        "{} · до окончания {}",
                        world_word(string(mission, "type")),
                        left(alert)
                    ))));
                for (reward_index, reward) in mission["reward"]["countedItems"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(6)
                    .enumerate()
                {
                    let id = string(reward, "uniqueName").to_owned();
                    card = card.child(
                        button(t, false)
                            .id(gpui::SharedString::from(format!(
                                "alert-{index}-{reward_index}"
                            )))
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(tr(self.item_image(&id, 56.)))
                            .child(div().flex_1().min_w_0().child(tr(format!(
                                "{} ×{}",
                                world_reward_name(data, reward),
                                reward["count"].as_u64().unwrap_or(1)
                            ))))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx)
                            })),
                    );
                }
                if let Some(credits) = mission["reward"]["credits"].as_u64().filter(|n| *n > 0) {
                    card = card.child(div().text_sm().text_color(rgb(t.muted)).child(format!(
                        "{credits} {}",
                        crate::i18n::choose("кредитов", "credits")
                    )));
                }
                for name in mission["reward"]["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .take(6)
                {
                    if !mission["reward"]["countedItems"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|r| r["type"].as_str() == Some(name)))
                    {
                        card = card.child(div().text_sm().child(world_named_reward(data, name)));
                    }
                }
                overview = overview.child(card);
            }
            if data["_nexus_partial"] == true && data.get("arbitration").is_none() {
                overview = overview.child(
                    panel(t)
                        .p_3()
                        .gap_1()
                        .child(div().text_sm().child(tr("Арбитраж")))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(
                            crate::i18n::choose(
                                "Точная миссия не указана в резервном снимке",
                                "Exact mission not provided by the fallback snapshot",
                            ),
                        )),
                );
            }
            let trader = &data["voidTrader"];
            if trader.is_object() {
                let arrival = trader["activation"].as_str().and_then(timestamp);
                overview = overview.child(
                    panel(t)
                        .p_3()
                        .child(
                            div()
                                .text_lg()
                                .line_height(gpui::px(24.))
                                .child(tr("Баро Ки’Тиир")),
                        )
                        .child(tr(format!(
                            "{} · {}",
                            world_node(data, string(trader, "location")),
                            if is_active(trader, now) {
                                format!("до отлёта {}", left(trader))
                            } else if let Some(arrival) = arrival.filter(|a| *a > now) {
                                format!("до прибытия {}", countdown(arrival))
                            } else {
                                "Расписание требует обновления".into()
                            }
                        ))),
                );
            }
        }
        if self.world_tab == 2
            && let Some(invasions) = data["invasions"].as_array()
        {
            invasions_view = invasions_view.child(
                div()
                    .text_xl()
                    .line_height(gpui::px(28.))
                    .child(tr("Вторжения")),
            );
            for entry in invasions
                .iter()
                .filter(|e| e["completed"].as_bool() != Some(true))
            {
                let progress = entry["completion"]
                    .as_f64()
                    .filter(|v| v.is_finite() && (0.0..=100.0).contains(v));
                let mut card = panel(t).w_full().p_3().gap_2().child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_lg()
                                .line_height(px(24.))
                                .child(tr(world_game_node(data, string(entry, "node")))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.muted))
                                .child(tr(world_word(string(entry, "desc")))),
                        ),
                );
                if let Some(progress) = progress {
                    let progress = progress.clamp(0., 100.);
                    card = card
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_xs().text_color(rgb(t.muted)).child(
                                    crate::i18n::choose("Ход по снимку", "Snapshot progress"),
                                ))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(rgb(t.accent))
                                        .child(format!("{progress:.1}%")),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(6.))
                                .rounded_md()
                                .bg(gpui::rgba(t.border))
                                .child(
                                    div()
                                        .w(gpui::relative((progress / 100.) as f32))
                                        .h_full()
                                        .bg(rgb(t.accent))
                                        .rounded_md(),
                                ),
                        );
                } else {
                    card = card.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(crate::i18n::choose("Ход не указан", "Progress unavailable")),
                    );
                }
                if stale {
                    card = card.child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(tr("Снимок устарел — доступность не подтверждена")),
                    );
                }
                if entry["completed"].as_bool().is_none() {
                    card = card.child(div().text_xs().text_color(rgb(t.muted)).child(
                        crate::i18n::choose(
                            "Статус вторжения не указан",
                            "Invasion status unspecified",
                        ),
                    ));
                }
                let sides = div().grid().grid_cols(2).gap_2().children(
                    [
                        ("attacker", crate::i18n::choose("Атакующие", "Attackers")),
                        ("defender", crate::i18n::choose("Защитники", "Defenders")),
                    ]
                    .into_iter()
                    .map(|(side, role)| {
                        let faction = &entry[side];
                        let reward = &faction["reward"];
                        let mut names = reward["countedItems"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| {
                                v["type"].as_str()?;
                                let name = world_reward_name(data, v);
                                Some(match v["count"].as_u64() {
                                    Some(count) => format!("{name} ×{count}"),
                                    None => name,
                                })
                            })
                            .collect::<Vec<_>>();
                        for item in reward["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                        {
                            // Avoid adding an unlocalized duplicate of a counted reward.
                            let counted = reward["countedItems"].as_array().is_some_and(|items| {
                                items
                                    .iter()
                                    .any(|reward| reward["type"].as_str() == Some(item))
                            });
                            if counted {
                                continue;
                            }
                            let localized = world_named_reward(data, item);
                            if !names.iter().any(|known| {
                                known == &localized || known.starts_with(&format!("{localized} ×"))
                            }) {
                                names.push(localized);
                            }
                        }
                        if let Some(credits) = reward["credits"].as_u64().filter(|n| *n > 0) {
                            names.push(format!(
                                "{credits} {}",
                                crate::i18n::choose("кредитов", "credits")
                            ));
                        }
                        let key = crate::media_ui::world_reward_key(reward);
                        let mut details = div().flex_1().min_w_0().flex().flex_col().gap_1().child(
                            div()
                                .text_sm()
                                .child(tr(world_word(string(faction, "faction")))),
                        );
                        if names.is_empty() {
                            details =
                                details.child(div().text_xs().text_color(rgb(t.muted)).child(
                                    crate::i18n::choose(
                                        "Награды не указаны",
                                        "Rewards not specified",
                                    ),
                                ));
                        } else {
                            details = details.children(names.into_iter().map(|name| {
                                div().text_sm().text_color(rgb(t.muted)).child(tr(name))
                            }));
                        }
                        panel(t)
                            .p_2()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_xs().text_color(rgb(t.muted)).child(role))
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap_2()
                                    .when(!key.is_empty(), |row| {
                                        row.child(tr(self
                                            .item_image(key, if self.compact { 32. } else { 48. })))
                                    })
                                    .child(details),
                            )
                    }),
                );
                invasions_view = invasions_view.child(card.child(sides));
            }
        }
        let nightwave = &data["nightwave"];
        if self.world_tab == 3 && is_active(nightwave, now) {
            nightwave_view = nightwave_view.child(
                div()
                    .text_xl()
                    .line_height(gpui::px(28.))
                    .child(tr("Ночная волна")),
            );
            for task in nightwave["activeChallenges"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| is_active(e, now))
            {
                nightwave_view = nightwave_view.child(
                    panel(t)
                        .p_3()
                        .gap_1()
                        .child(tr(world_nightwave_text(task, true)))
                        .child(div().text_sm().child(tr(world_nightwave_text(task, false))))
                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                                "{} {} · {}",
                                task["reputation"]
                                    .as_u64()
                                    .map(|n| n.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                crate::i18n::choose("репутации Ночной волны", "standing"),
                                left(task)
                            )))),
                );
            }
        }
        if self.world_tab == 4
            && let Some(news) = data["news"].as_array()
        {
            news_view = news_view.child(
                div()
                    .text_xl()
                    .line_height(gpui::px(28.))
                    .child(tr("Новости Warframe")),
            );
            let mut rows = official_news_rows(news).peekable();
            if rows.peek().is_none() && !news.is_empty() {
                news_view = news_view.child(panel(t).child(crate::i18n::choose(
                    "В снимке нет новостей со ссылками на официальные ресурсы",
                    "No news with official links in the snapshot",
                )));
            }
            for (index, (n, url)) in rows.enumerate() {
                let url = url.to_owned();
                let english = crate::i18n::is_english();
                let (title, original) = world_news_title(n, english);
                let mut meta = Vec::new();
                if let Some(date) = n["date"].as_str().and_then(timestamp) {
                    meta.push(age(date));
                }
                if original {
                    meta.push(crate::i18n::choose("Оригинал (EN)", "Original title").to_owned());
                }
                meta.push(if url.starts_with("https://forums.warframe.com/") {
                    "forums.warframe.com".to_owned()
                } else {
                    "warframe.com".to_owned()
                });
                let image = n["imageLink"].as_str().filter(|url| {
                    url.starts_with("https://www.warframe.com/")
                        || url.starts_with("https://www-static.warframe.com/")
                        || url.starts_with("https://cdn.playwarframe.com/")
                });
                news_view = news_view.child(
                    button(t, false)
                        .id(("world-news", index))
                        .role(gpui::Role::Button)
                        .aria_label(title.clone())
                        .flex()
                        .items_center()
                        .gap_3()
                        .when_some(image, |row, image| row.child(self.item_image(image, 64.)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(div().child(title))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(t.muted))
                                        .child(meta.join(" · ")),
                                ),
                        )
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                );
            }
        }

        if self.world_tab == 1 && data["fissures"].as_array().is_none() {
            rifts = rifts.child(panel(t).child(crate::i18n::choose(
                "Данные разломов в снимке отсутствуют",
                "Fissure data missing from snapshot",
            )));
        }
        if self.world_tab == 2
            && data["invasions"]
                .as_array()
                .is_none_or(|v| !v.iter().any(|e| e["completed"].as_bool() != Some(true)))
        {
            invasions_view =
                invasions_view.child(panel(t).child(if data["invasions"].is_array() {
                    crate::i18n::choose(
                        "В снимке нет активных вторжений",
                        "No active invasions in snapshot",
                    )
                } else {
                    crate::i18n::choose(
                        "Данные вторжений в снимке отсутствуют",
                        "Invasion data missing from snapshot",
                    )
                }));
        }
        if self.world_tab == 3
            && (!is_active(nightwave, now)
                || nightwave["activeChallenges"]
                    .as_array()
                    .is_none_or(|v| !v.iter().any(|e| is_active(e, now))))
        {
            nightwave_view =
                nightwave_view.child(panel(t).child(if nightwave["activeChallenges"].is_array() {
                    crate::i18n::choose(
                        "В снимке нет действующих заданий Ночной волны",
                        "No active Nightwave challenges in snapshot",
                    )
                } else {
                    crate::i18n::choose(
                        "Данные заданий Ночной волны в снимке отсутствуют",
                        "Nightwave challenge data missing from snapshot",
                    )
                }));
        }
        if self.world_tab == 4 && data["news"].as_array().is_none_or(|v| v.is_empty()) {
            news_view = news_view.child(panel(t).child(if data["news"].is_array() {
                crate::i18n::choose("Новостей в снимке пока нет", "No news in snapshot")
            } else {
                crate::i18n::choose(
                    "Данные новостей в снимке отсутствуют",
                    "News data missing from snapshot",
                )
            }));
        }
        let content = match self.world_tab {
            1 => rifts,
            2 => invasions_view,
            3 => nightwave_view,
            4 => news_view,
            _ if self.compact => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(cycles)
                .child(overview),
            _ => div()
                .flex()
                .gap_4()
                .items_start()
                .child(div().flex_1().min_w_0().child(overview))
                .child(div().w(px(320.)).flex_shrink_0().child(cycles)),
        };
        root.when(self.world_tab == 0, |el| el.child(overview_links))
            .when(!crate::i18n::is_english() && self.world_tab == 0, |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child("≈ — русская запись названия узла; в игре оно может быть латиницей"),
                )
            })
            .child(content)
            .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{}: {} · {}",
                crate::i18n::choose("Источник", "Source"),
                world_source(data),
                crate::i18n::choose(
                    "истёкшие события скрыты · автообновление раз в 10 минут",
                    "expired events hidden · refresh every 10 minutes"
                )
            )))
    }
}

// Preserve the official title. Do not invent a translation when the source
// only provides English, and avoid exposing internal localization paths.
fn world_news_title(row: &Value, english: bool) -> (String, bool) {
    fn visible(value: &Value) -> Option<&str> {
        value
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with("/Lotus/Language/"))
    }
    if !english && let Some(title) = visible(&row["messageRu"]) {
        return (title.to_owned(), false);
    }
    if let Some(title) = visible(&row["message"]) {
        let russian = title
            .chars()
            .any(|c| ('\u{0400}'..='\u{052f}').contains(&c));
        return (title.to_owned(), !english && !russian);
    }
    (
        if english {
            "Official news"
        } else {
            "Официальная новость"
        }
        .to_owned(),
        false,
    )
}

fn official_news_rows(news: &[Value]) -> impl Iterator<Item = (&Value, &str)> {
    news.iter()
        .filter_map(|row| {
            let url = row["link"].as_str()?;
            (url.starts_with("https://www.warframe.com/")
                || url.starts_with("https://forums.warframe.com/"))
            .then_some((row, url))
        })
        .take(5)
}

#[cfg(test)]
mod world_refresh_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn news_title_preserves_verified_translation_and_marks_original() {
        let data = json!({"message":"Community Streams Return in January", "messageRu":"Трансляции вернутся в январе"});
        assert_eq!(
            world_news_title(&data, false),
            ("Трансляции вернутся в январе".into(), false)
        );
        assert_eq!(
            world_news_title(&data, true),
            ("Community Streams Return in January".into(), false)
        );
        assert_eq!(
            world_news_title(&json!({"message":"Tau Twitch Drop Campaign"}), false),
            ("Tau Twitch Drop Campaign".into(), true)
        );
        assert_eq!(
            world_news_title(&json!({"message":"Новости Warframe"}), false),
            ("Новости Warframe".into(), false)
        );
        assert_eq!(
            world_news_title(&json!({"message":"/Lotus/Language/Placeholder"}), false),
            ("Официальная новость".into(), false)
        );
    }
    #[test]
    fn official_news_are_filtered_before_limit() {
        let mut entries = vec![json!({"link":"https://unverified.invalid/news"}); 6];
        entries
            .extend((0..7).map(|i| json!({"link":format!("https://www.warframe.com/news/{i}")})));
        let rows: Vec<_> = official_news_rows(&entries).collect();
        assert_eq!(rows.len(), 5);
        assert!(rows[0].1.ends_with("/0"));
        assert!(rows[4].1.ends_with("/4"));
    }
    #[test]
    fn verified_world_names_and_unknowns() {
        assert_eq!(world_ru_word("Corpus Siege"), Some("Осада Корпуса"));
        assert_eq!(world_ru_word("Grineer"), Some("Гринир"));
        assert_eq!(world_ru_word("Void Cascade"), Some("Каскад Бездны"));
        assert_eq!(world_ru_word("Sabotage"), Some("Диверсия"));
        assert_eq!(world_ru_word("Defense"), Some("Оборона"));
        assert_eq!(world_ru_word("Archon Amar"), Some("Архонт Амар"));
        assert_eq!(world_ru_planet("Mars"), Some("Марс"));
        assert_eq!(world_ru_word("unknown modulated mission"), None);
        assert_eq!(
            world_original("unknown modulated mission"),
            "unknown modulated mission (ориг.)"
        );
    }

    #[test]
    fn fissure_node_keeps_in_game_latin_spelling() {
        let data = json!({"_nexus_ru_nodes":{"Olympus (Mars)":"Olympus (Марс)"}});
        assert_eq!(
            world_game_node_ru(&data, "Olympus (Mars)"),
            "Olympus (Марс)"
        );
        assert_eq!(
            world_game_node_ru(&json!({}), "Cinxia (Ceres)"),
            "Cinxia (Церера)"
        );
        assert_eq!(
            world_game_node_ru(&json!({}), "Unmapped (Saturn)"),
            "Unmapped (Сатурн)"
        );
    }

    #[test]
    fn refresh_every_ten_minutes_without_an_expiring_cycle() {
        let now = 1_767_225_600;
        let snapshot = Snapshot {
            fetched_at: now,
            data: json!({}),
        };
        assert!(!world_refresh_due(Some(&snapshot), now, now + 599));
        assert!(world_refresh_due(Some(&snapshot), now, now + 600));
        assert!(world_refresh_due(None, 0, now));
        assert!(!world_refresh_due(None, now, now + 60));
    }

    #[test]
    fn refresh_when_cycle_ends_without_ticking_every_second() {
        let expires = timestamp("2026-01-01T00:00:00Z").unwrap();
        let snapshot = Snapshot {
            fetched_at: expires - 20,
            data: json!({"cetusCycle":{"expiry":"2026-01-01T00:00:00Z"}}),
        };
        assert!(!world_refresh_due(
            Some(&snapshot),
            expires - 20,
            expires - 1
        ));
        assert!(world_refresh_due(Some(&snapshot), expires - 20, expires));
        assert!(!world_refresh_due(Some(&snapshot), expires, expires + 1));
        assert!(world_refresh_due(Some(&snapshot), expires, expires + 60));
        assert!(!world_refresh_due(
            Some(&snapshot),
            expires + 280,
            expires + 330
        ));
    }
}

#[cfg(test)]
#[test]
fn idle_redraw_is_limited_to_visible_clock_surfaces() {
    for active in [0, 3, crate::FOUNDRY_SECTION] {
        assert!(live_clock_redraw(active, false, 1));
        assert!(!live_clock_redraw(active, true, 1));
    }
    for timed in [2, 4, 7, crate::STAR_CHART_SECTION] {
        assert!(!live_clock_redraw(timed, false, 1));
        assert!(live_clock_redraw(timed, false, 5));
    }
    for static_section in [1, 5, 6, 8, 9, 10] {
        assert!(!live_clock_redraw(static_section, false, 1));
        assert!(!live_clock_redraw(static_section, false, 5));
    }
}
