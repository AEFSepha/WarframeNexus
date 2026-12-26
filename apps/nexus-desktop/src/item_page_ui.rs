// Layout polish informed by unslop, Damir Sokolovsky (@heydamir), CC BY 4.0.
// https://github.com/heydamir/unslop
use crate::library_ui::{library_control, qualified_item_name};
use crate::{
    Nexus,
    core_ui::{category_name, clean},
    i18n::{child as tr, choose},
};
use gpui::{Context, Div, div, img, prelude::*, px, rgb, rgba};
use nexus_domain::catalog::{self, CatalogItem};
use nexus_glass::THEMES;

/// Game source text can contain unresolved numeric-template tokens. Never
/// substitute a made-up percentage, duration, damage value, or rank. This is
/// display-only: imported source strings and catalogue IDs remain untouched.
pub(crate) fn display_game_text(text: &str) -> String {
    display_game_text_for(text, crate::i18n::is_english())
}

fn display_game_text_for(text: &str, english: bool) -> String {
    let cleaned = clean(text);
    let unknown = if english {
        "[not stated]"
    } else {
        "[не указано]"
    };
    let mut result = String::new();
    let mut rest = cleaned.as_str();
    while let Some(open) = rest.find('|') {
        result.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('|') {
            let token = &after[..close];
            if token.len() >= 3
                && token.as_bytes()[0].is_ascii_uppercase()
                && token
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
            {
                result.push_str(unknown);
                // A percent unit cannot imply a numeric probability when the
                // source value is absent. Other prose remains verbatim.
                rest = after[close + 1..]
                    .strip_prefix('%')
                    .unwrap_or(&after[close + 1..]);
                continue;
            }
        }
        // Literal/lowercase/unclosed delimiter: preserve it rather than
        // accidentally removing surrounding translated prose.
        result.push('|');
        rest = after;
    }
    result.push_str(rest);
    result
}

/// Keep actual source units distinct: catalogue base chances are fractions,
/// attack-mode chances are already percentages. Unknowns never become zero.
fn formatted_number(value: &serde_json::Value) -> Option<String> {
    let n = value.as_f64().filter(|n| n.is_finite())?;
    if n != 0. && n.abs() < 0.000_001 {
        return Some(format!("{n:.2e}"));
    }
    let text = if n != 0. && n.abs() < 0.001 {
        format!("{n:.6}")
    } else {
        format!("{n:.3}")
    };
    Some(text.trim_end_matches('0').trim_end_matches('.').to_owned())
}
fn chance_percent(value: &serde_json::Value, scale: f64) -> Option<String> {
    let n = value.as_f64()? * scale;
    (n.is_finite() && (0.0..=100.0).contains(&n)).then(|| {
        if n > 0. && n < 0.01 {
            format!(
                "{}%",
                formatted_number(&serde_json::json!(n)).unwrap_or_default()
            )
        } else {
            format!("{n:.2}%")
        }
    })
}
// Combat critical/status percentages may exceed 100% in Warframe; only
// probabilities for a mutually exclusive reward roll are bounded above.
fn combat_percent(value: &serde_json::Value, scale: f64) -> Option<String> {
    let n = value.as_f64()? * scale;
    (n.is_finite() && n >= 0.).then(|| format!("{n:.2}%"))
}
fn missing_value() -> &'static str {
    choose("Не указано", "Not stated")
}

fn enum_ru(value: &str) -> &str {
    match value {
        "Warframe" => "Варфрейм",
        "Necramech" => "Некрамех",
        "Chassis" => "Каркас",
        "Neuroptics" => "Нейрооптика",
        "Systems" => "Система",
        "Blueprint" => "Чертёж",
        "Common" => "Обычный",
        "Uncommon" => "Необычный",
        "Rare" => "Редкий",
        "Legendary" => "Легендарный",
        "Rifle" => "Винтовка",
        "Shotgun" => "Дробовик",
        "Bow" => "Лук",
        "Sniper" => "Снайперская винтовка",
        "Launcher" => "Пусковая установка",
        "Pistol" => "Пистолет",
        "Dual Pistols" => "Парные пистолеты",
        "Throwing" => "Метательное оружие",
        "Melee" => "Ближний бой",
        "Relic" => "Реликвия",
        "Resource" => "Ресурс",
        "Misc" => "Прочее",
        "Zaw Component" => "Деталь Зо",
        "Kitgun Component" => "Деталь Китгана",
        "Pet Parts" | "Pet Resource" => "Деталь компаньона",
        "K-Drive Component" => "Деталь К-Драйва",
        "Nightwave Challenge" => "Испытание Ночной волны",
        "Focus Way" => "Путь Фокуса",
        "Gem" => "Самоцвет",
        "Plant" => "Растение",
        "Fish" => "Рыба",
        "Gear" => "Снаряжение",
        "Sentinel" => "Страж",
        "Pets" => "Питомцы",
        "Archwing" => "Арчвинг",
        "Arch-Gun" => "Арчпушка",
        "Arch-Melee" => "Арчближний бой",
        "Companion Weapon" => "Оружие компаньона",
        "Exalted Weapon" => "Возвышенное оружие",
        "Warframe Mod" => "Мод варфрейма",
        "Primary Mod" => "Мод основного оружия",
        "Secondary Mod" => "Мод вторичного оружия",
        "Shotgun Mod" => "Мод дробовика",
        "Melee Mod" => "Мод ближнего боя",
        "Stance Mod" => "Мод стойки",
        "Companion Mod" => "Мод компаньона",
        "Warframe Arcane" => "Мистификатор варфрейма",
        "Primary Arcane" => "Мистификатор основного оружия",
        "Secondary Arcane" => "Мистификатор вторичного оружия",
        "Melee Arcane" => "Мистификатор ближнего боя",
        "Operator Arcane" => "Мистификатор Оператора",
        "Arcane" => "Мистификатор",
        "Node" => "Узел",
        "Key" => "Ключ",
        "Normal Attack" => "Обычная атака",
        "Explosion" => "Взрыв",
        "Incarnon Form" => "Форма Инкарнона",
        "Projectile" => "Снаряд",
        "AoE" => "По области",
        "Hit-Scan" => "Мгновенное попадание",
        "Slam Attack" => "Атака в падении",
        "Heavy Attack" => "Тяжёлая атака",
        "Heavy Slam Attack" => "Тяжёлая атака в падении",
        "Auto" => "Автоматический",
        "Semi" => "Полуавтоматический",
        "Burst" => "Очередь",
        "Charge" => "Заряд",
        // The catalogue supplies two exact noise enums. These are display
        // translations only; do not infer a numeric noise radius.
        "Alarming" => "Громкий",
        "Silent" => "Бесшумный",
        _ => value,
    }
}
pub(crate) fn enum_label(value: &str) -> &str {
    if crate::i18n::is_english() {
        value
    } else {
        enum_ru(value)
    }
}

// Preserve original technical labels if the source has no verified Russian equivalent.
fn enum_display(value: &str) -> String {
    let label = enum_label(value);
    if !crate::i18n::is_english()
        && label == value
        && value.chars().any(|c| c.is_ascii_alphabetic())
    {
        format!("{value} (ориг.)")
    } else {
        label.to_owned()
    }
}
pub(crate) fn damage_label(key: &str) -> &str {
    match key {
        "total" => choose("Суммарный урон", "Total damage"),
        "impact" => choose("Удар", "Impact"),
        "puncture" => choose("Пронзание", "Puncture"),
        "slash" => choose("Разрез", "Slash"),
        "heat" => choose("Огонь", "Heat"),
        "cold" => choose("Холод", "Cold"),
        "electricity" => choose("Электричество", "Electricity"),
        "toxin" => choose("Токсин", "Toxin"),
        "blast" => choose("Взрыв", "Blast"),
        "radiation" => choose("Радиация", "Radiation"),
        "gas" => choose("Газ", "Gas"),
        "magnetic" => choose("Магнит", "Magnetic"),
        "viral" => choose("Вирус", "Viral"),
        "corrosive" => choose("Коррозия", "Corrosive"),
        "void" => choose("Бездна", "Void"),
        "tau" => choose("Тау", "Tau"),
        "true" => choose("Истинный", "True"),
        _ => key,
    }
}
fn damage_rows(data: &serde_json::Value) -> Vec<(String, String)> {
    let order = [
        "total",
        "impact",
        "puncture",
        "slash",
        "heat",
        "cold",
        "electricity",
        "toxin",
        "blast",
        "radiation",
        "gas",
        "magnetic",
        "viral",
        "corrosive",
        "void",
        "tau",
        "true",
    ];
    let Some(map) = data.as_object() else {
        return vec![];
    };
    let mut keys: Vec<_> = map.keys().collect();
    keys.sort_by_key(|key| {
        order
            .iter()
            .position(|k| *k == key.as_str())
            .unwrap_or(order.len())
    });
    keys.into_iter()
        .filter_map(|key| {
            let v = &map[key];
            (v.as_f64()? > 0.).then(|| {
                (
                    damage_label(key).to_owned(),
                    formatted_number(v).unwrap_or_default(),
                )
            })
        })
        .collect()
}
fn attack_rows(attack: &serde_json::Value) -> Vec<(String, String)> {
    let mut result = Vec::new();
    for (key, label) in [
        ("speed", choose("Скорость", "Speed")),
        ("crit_chance", choose("Критический шанс", "Critical chance")),
        (
            "crit_mult",
            choose("Критический множитель", "Critical multiplier"),
        ),
        ("status_chance", choose("Шанс статуса", "Status chance")),
        ("charge_time", choose("Время заряда, с", "Charge time, s")),
        ("shot_speed", choose("Скорость снаряда", "Projectile speed")),
    ] {
        if let Some(value) = attack.get(key).and_then(|v| {
            if matches!(key, "crit_chance" | "status_chance") {
                combat_percent(v, 1.)
            } else {
                formatted_number(v)
            }
        }) {
            result.push((label.into(), value));
        }
    }
    result.extend(damage_rows(&attack["damage"]));
    result
}
fn information_row(
    t: nexus_glass::Theme,
    label: impl Into<String>,
    value: impl Into<String>,
) -> Div {
    div()
        .flex()
        .gap_3()
        .py_2()
        .items_start()
        .justify_between()
        .border_b_1()
        .border_color(rgba((t.foreground << 8) | 0x0c))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .text_color(rgb(t.muted))
                .child(label.into()),
        )
        .child(
            div()
                .min_w_0()
                .max_w(gpui::relative(0.58))
                .text_sm()
                .text_right()
                .child(value.into()),
        )
}

/// Render the data-defined type enum and durations; never translate arbitrary
/// source strings as item identities or coerce missing values into zero.
pub(crate) fn item_stat_value(key: &str, value: &serde_json::Value) -> String {
    if matches!(key, "criticalChance" | "procChance" | "followThrough") && value.is_number() {
        return combat_percent(value, 100.).unwrap_or_else(|| missing_value().into());
    }
    if key == "buildTime"
        && let Some(seconds) = value.as_u64()
    {
        return crate::i18n::duration_seconds(seconds);
    }
    if matches!(key, "type" | "rarity" | "trigger" | "noise")
        && let Some(raw) = value.as_str()
    {
        return enum_display(raw);
    }
    if value.is_number() {
        return formatted_number(value).unwrap_or_else(|| missing_value().into());
    }
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| missing_value().into())
}

pub(crate) fn recipe_component_label(id: &str, fallback: &str) -> String {
    if !crate::i18n::is_english()
        && crate::i18n::item_labels(id).is_some_and(|(ru, en)| ru.is_empty() && en == "Blueprint")
    {
        return "Чертёж".into();
    }
    crate::i18n::item_label(id, fallback)
}

fn section(t: nexus_glass::Theme, title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(12.))
        .bg(rgba((t.background << 8) | 0x48))
        .border_1()
        .border_color(rgba(t.border))
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(t.foreground))
                .child(tr(title)),
        )
}

/// Stable tab identifiers are shared by navigation history and external links.
pub(crate) fn item_has_recipe(item: &CatalogItem) -> bool {
    item.data["components"].as_array().is_some_and(|rows| {
        rows.iter()
            .any(|row| row["uniqueName"].as_str().is_some_and(|id| !id.is_empty()))
    })
}

pub(crate) fn item_has_builds(item: &CatalogItem) -> bool {
    catalog::supports_build_editor(item) && nexus_domain::editor::category(item) != "unsupported"
}

pub(crate) fn item_has_acquisition(item: &CatalogItem) -> bool {
    catalog::is_inventory_record(item)
}

fn item_kind_label(item: &CatalogItem) -> String {
    if catalog::is_generic_relic(item) {
        return choose("Реликвии · общая запись", "Relics · generic record").into();
    }
    if catalog::is_modular_ingredient(item) && item.category == "Pets" {
        return choose("Деталь компаньона", "Companion component").into();
    }
    if catalog::is_modular_ingredient(item) {
        return item.data["type"]
            .as_str()
            .map(enum_display)
            .unwrap_or_else(|| choose("Компонент", "Component").into());
    }
    if item.data["productCategory"] == "OperatorAmps" {
        return choose("Усилитель Оператора", "Operator Amp").into();
    }
    if item.data["type"] == "Necramech" {
        return choose("Некрамех", "Necramech").into();
    }
    category_name(&item.category).to_owned()
}

fn meaningful_item_stat(item: &CatalogItem, key: &str, value: &serde_json::Value) -> bool {
    // Modular parts carry placeholder zero weapon fields in Public Export.
    // Show their type, recipe and acquisition instead of fictional combat stats.
    if catalog::is_modular_ingredient(item)
        && !matches!(
            key,
            "type"
                | "rarity"
                | "masteryReq"
                | "buildPrice"
                | "buildTime"
                | "buildQuantity"
                | "ducats"
                | "standing"
                | "releaseDate"
                | "bpStanding"
        )
    {
        return false;
    }
    if catalog::is_modular_ingredient(item) && key == "masteryReq" {
        return false;
    }
    if item.id == "/Lotus/Powersuits/PowersuitAbilities/Helminth"
        && matches!(
            key,
            "health" | "shield" | "armor" | "power" | "sprintSpeed" | "stamina" | "masteryReq"
        )
    {
        return false;
    }
    // Warframe/companion export stamina is a legacy field, not a current
    // combat resource. Necramechs and Archwing retain their explicit data.
    if key == "stamina" && item.category != "Archwing" && item.data["type"] != "Necramech" {
        return false;
    }
    value.is_number() || value.as_str().is_some_and(|s| !s.trim().is_empty())
}

pub(crate) fn item_tabs(item: &CatalogItem) -> Vec<usize> {
    let mut tabs = vec![0];
    if item_has_acquisition(item) {
        tabs.push(1);
    }
    if item_has_recipe(item) {
        tabs.push(2);
    }
    if item_has_builds(item) {
        tabs.push(3);
    }
    // Provenance is part of the overview, not an empty standalone section.
    tabs
}

pub(crate) fn effective_item_tab(item: &CatalogItem, requested: usize) -> usize {
    if item_tabs(item).contains(&requested) {
        requested
    } else {
        0
    }
}

fn item_hero_height(compact: bool) -> f32 {
    if compact { 112. } else { 144. }
}

impl Nexus {
    /// One fixed shell for every state, including the first DB request and
    /// acquisition refresh. The thumbnail, title and tabs never move on arrival.
    pub(crate) fn item_page_hero(&self, item: Option<&CatalogItem>) -> Div {
        let t = THEMES[self.theme];
        let image_size = if self.compact { 64. } else { 112. };
        let height = item_hero_height(self.compact);
        let mut visual = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(image_size))
            .flex_shrink_0()
            .rounded(px(8.))
            .bg(rgba((t.foreground << 8) | 0x06));
        if let Some(path) = item.and_then(|item| self.image_path(&item.id, true)) {
            visual = visual.child(
                img(path)
                    .image_cache(&self.art_cache)
                    .size_full()
                    .object_fit(gpui::ObjectFit::Contain),
            );
        } else {
            visual = visual.child(crate::shell_ui::lucide_icon("library-big", t.muted, 24.));
        }
        let title = item
            .map(qualified_item_name)
            .unwrap_or_else(|| choose("Загрузка предмета…", "Loading item…").into());
        let category = item
            .map(item_kind_label)
            .unwrap_or_else(|| choose("Карточка предмета", "Item details").into());
        let facts = item
            .map(|item| {
                let mut labels = Vec::new();
                if meaningful_item_stat(item, "masteryReq", &item.data["masteryReq"])
                    && let Some(rank) = item.data["masteryReq"].as_u64()
                {
                    labels.push(format!("{} {rank}", choose("Ранг мастерства", "Mastery")));
                }
                if catalog::is_inventory_record(item) {
                    let owned = self
                        .profile
                        .view
                        .as_ref()
                        .map(|view| {
                            view.profile
                                .inventory
                                .iter()
                                .filter(|o| o.item_id == item.id)
                                .fold(0u64, |total, o| total.saturating_add(o.quantity))
                        })
                        .unwrap_or(0);
                    if owned > 0 {
                        labels.push(format!(
                            "{} {owned}",
                            choose("В коллекции", "In collection")
                        ));
                    }
                }
                if catalog::is_inventory_record(item) {
                    let market = self
                        .core
                        .selected
                        .as_ref()
                        .filter(|selected| selected.id == item.id)
                        .and(self.core.market_link.as_ref());
                    use nexus_domain::live::TradeEvidence;
                    let evidence = nexus_domain::live::trade_evidence(item, market);
                    let label = match evidence {
                        TradeEvidence::Official(_) => Some(choose(
                            "Обмен подтверждён правилами DE",
                            "Trade confirmed by DE rules",
                        )),
                        TradeEvidence::SetListing => Some(choose(
                            "Market: комплект, не готовый предмет",
                            "Market: set, not finished item",
                        )),
                        TradeEvidence::CatalogAllows => Some(choose(
                            "Обмен: по данным каталога",
                            "Trade: according to catalog",
                        )),
                        TradeEvidence::CatalogDisallows => Some(choose(
                            "Не передаётся по данным каталога",
                            "Not tradable per catalog",
                        )),
                        TradeEvidence::Conflict => Some(choose(
                            "Обмен: данные расходятся, уточните в игре",
                            "Trade: sources disagree; check in game",
                        )),
                        TradeEvidence::ListingOnly => Some(choose(
                            "Обмен: не подтверждён, есть предложение Market",
                            "Trade unverified; Market listing exists",
                        )),
                        TradeEvidence::Unknown => None,
                    };
                    if let Some(label) = label {
                        labels.push(label.into());
                    }
                }
                labels.join(" · ")
            })
            .unwrap_or_default();
        div()
            .flex()
            .items_center()
            .gap_3()
            .h(px(height))
            .flex_shrink_0()
            .overflow_hidden()
            .px_3()
            .py_2()
            .rounded(px(12.))
            .border_1()
            .border_color(rgba(t.border))
            .bg(rgba(t.surface))
            .child(visual)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .line_clamp(1)
                            .text_color(rgb(t.muted))
                            .child(tr(category)),
                    )
                    .child(
                        div()
                            .text_size(px(if self.compact { 22. } else { 30. }))
                            .line_height(px(if self.compact { 25. } else { 34. }))
                            .line_clamp(2)
                            .text_color(rgb(t.foreground))
                            .child(title),
                    )
                    .child(
                        div()
                            .h(px(18.))
                            .text_xs()
                            .line_clamp(1)
                            .text_color(rgb(t.muted))
                            .child(facts),
                    ),
            )
    }

    pub(crate) fn item_page_tabs(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let labels = [
            choose("Обзор", "Overview"),
            choose("Где добыть", "Where to get"),
            choose("Рецепт", "Recipe"),
            choose("Билды", "Builds"),
        ];
        let tabs = self
            .core
            .selected
            .as_ref()
            .map(item_tabs)
            .unwrap_or_default();
        let selected = self
            .core
            .selected
            .as_ref()
            .map(|item| effective_item_tab(item, self.core.detail_tab))
            .unwrap_or(0);
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .min_h(px(crate::design_ui::CONTROL_HEIGHT))
            .border_b_1()
            .border_color(rgba(t.border))
            .children(tabs.into_iter().map(|tab| {
                let label = labels[tab];
                library_control(t, selected == tab)
                    .id(("item-tab", tab))
                    .aria_label(label)
                    .rounded_none()
                    .border_0()
                    .border_b_2()
                    .bg(rgba(0))
                    .border_color(rgba(if selected == tab {
                        (t.accent << 8) | 0xff
                    } else {
                        0
                    }))
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.core.detail_tab != tab {
                            this.core.acquisition_page = None;
                        }
                        this.core.detail_tab = tab;
                        this.core.full_scroll.set_offset(Default::default());
                        if tab == 3
                            && let Some(id) = this
                                .core
                                .selected
                                .as_ref()
                                .filter(|item| item_has_builds(item))
                                .map(|item| item.id.clone())
                        {
                            let page = this.item_build_page(&id);
                            this.ensure_item_builds(id, page, cx);
                        }
                        cx.notify();
                    }))
            }))
    }

    /// The catalogue resolves only exact source IDs. Show all resolved
    /// usage links by page, and report unknown identities without guessing.
    pub(crate) fn item_related_parents(&self, item: &CatalogItem, cx: &mut Context<Self>) -> Div {
        use crate::design_ui::button;
        let t = THEMES[self.theme];
        let declared: std::collections::BTreeSet<_> = item.data["parentUniqueNames"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| value.as_str())
            .filter(|id| !id.is_empty())
            .collect();
        let parents = item.data["_displayParents"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let ability_parents = item.data["_abilityEquipmentParents"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut content = div().flex().flex_col().gap_3();
        if item.id == "/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeStockBlueprint"
            && item.data["_catalogAliasOf"]
                == "/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeBarrelBlueprint"
        {
            let id =
                "/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeBarrelBlueprint".to_owned();
            content=content.child(section(t,choose("Историческая запись","Historical catalogue record"))
                .child(div().text_sm().text_color(rgb(t.muted)).child(choose("Обе записи официального экспорта указывают на один ствол и одинаковый рецепт. В таблице добычи подтверждён только чертёж ствола; старый ID сохранён для прежних записей.","Both official recipe records specify the same barrel and ingredients. The published drop table confirms the barrel blueprint; the historical ID is retained for existing records.")))
                .child(library_control(t,false).id("sagek-canonical-blueprint").child(choose("Открыть чертёж ствола →","Open barrel blueprint →")).on_click(cx.listener(move |this,_,_,cx|this.open_full_item(id.clone(),cx)))));
        }
        if let Some(result) = item.data["_recipeResultId"].as_str() {
            let id = result.to_owned();
            let label = crate::i18n::item_label(&id, &id);
            let mut relation = section(t, choose("Чертёж", "Blueprint"))
                .child(div().text_sm().text_color(rgb(t.muted)).child(choose("Это чертёж, не готовый компонент. После изготовления результат учитывается отдельно.", "This is a blueprint, not a crafted component. The crafted result is tracked separately.")))
                .child(library_control(t,false).id("official-recipe-result").child(format!("{} →",label)).on_click(cx.listener(move |this,_,_,cx|this.open_full_item(id.clone(),cx))));
            if let Some(r) = item.data["_officialRecipe"].as_object() {
                if let Some(time) = r.get("buildTime").and_then(serde_json::Value::as_u64) {
                    relation = relation.child(div().text_sm().child(format!(
                        "{}: {}",
                        choose("Время изготовления", "Craft duration"),
                        crate::i18n::duration_seconds(time)
                    )));
                }
                if let Some(price) = r.get("buildPrice").and_then(serde_json::Value::as_u64) {
                    relation = relation.child(
                        div()
                            .text_sm()
                            .child(format!("{}: {price}", choose("Кредиты", "Credits"))),
                    );
                }
                if let Some(n) = r.get("num").and_then(serde_json::Value::as_u64) {
                    relation = relation.child(div().text_sm().child(format!(
                        "{}: {n}",
                        choose("Предметов за изготовление", "Output per craft")
                    )));
                }
                if let Some(ingredients) =
                    r.get("ingredients").and_then(serde_json::Value::as_array)
                {
                    for (n, ingredient) in ingredients.iter().enumerate() {
                        if let Some(id) = ingredient["ItemType"].as_str() {
                            let id = id.to_owned();
                            let label = crate::i18n::item_label(&id, &id);
                            let count = ingredient["ItemCount"].as_u64().unwrap_or_default();
                            if crate::i18n::item_labels(&id).is_some() {
                                relation = relation.child(
                                    library_control(t, false)
                                        .id(("official-recipe-ingredient", n))
                                        .child(format!("{label} × {count} →"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_full_item(id.clone(), cx)
                                        })),
                                );
                            } else {
                                relation = relation.child(
                                    div().text_sm().text_color(rgb(t.muted)).child(format!(
                                        "{label} × {count} · {}",
                                        choose(
                                            "Нет в локальном каталоге",
                                            "Not in local catalogue"
                                        )
                                    )),
                                );
                            }
                        }
                    }
                }
            }
            content = content.child(relation);
        }
        if let Some(ids) = item.data["_officialRecipeIds"]
            .as_array()
            .filter(|ids| !ids.is_empty())
        {
            let mut link = section(t, choose("Чертежи изготовления", "Crafting blueprints"));
            if ids.len() > 1 {
                link=link.child(div().text_sm().text_color(rgb(t.muted)).child(choose("Официальный экспорт содержит несколько вариантов рецепта. Не объединяем их в один выдуманный рецепт.","The official export lists multiple recipe variants. They are not combined into a fictional single recipe.")));
            }
            for (index, id) in ids.iter().filter_map(serde_json::Value::as_str).enumerate() {
                let id = id.to_owned();
                let label = crate::i18n::item_label(&id, &id);
                link = link.child(
                    library_control(t, false)
                        .id(("official-recipe-bp", index))
                        .child(format!("{} →", label))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                        ),
                );
            }
            content = content.child(link);
        }
        if let Some(n) = item.data["_officialResourcePrimeSellingPrice"].as_u64() {
            content = content.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{}: {n} · {}",
                choose(
                    "Продажная стоимость ресурса в ExportResources",
                    "Resource selling price listed in ExportResources"
                ),
                choose(
                    "Возможность обмена на дукаты в игре не подтверждена.",
                    "Actual in-game ducat redemption is unverified."
                )
            )));
        }
        if let Some(url) = item.data["_officialRecipeSource"].as_str().filter(|url| *url=="https://content.warframe.com/PublicExport/Manifest/ExportRecipes_en.json!00_pMwi+8-0wKYeOrAXqp72qw") {
            let url = url.to_owned();
            content=content.child(div().text_xs().text_color(rgb(t.muted)).child(choose("Рецепт: официальный экспорт Digital Extremes, снимок 26.12.2026 (не онлайн-статус добычи).","Recipe: official Digital Extremes export, snapshot 2026-12-26 (not live drop availability)."))).child(library_control(t,false).id("official-recipe-source").child("Digital Extremes PublicExport ↗").on_click(cx.listener(move |_,_,_,cx|cx.open_url(&url))));
        }
        if !declared.is_empty() || !parents.is_empty() {
            let size = 20;
            let pages = parents.len().div_ceil(size).max(1);
            let page = self
                .core
                .item_parent_page
                .as_ref()
                .filter(|(id, _)| id == &item.id)
                .map_or(0, |(_, page)| (*page).min(pages - 1));
            let start = page * size;
            let end = (start + size).min(parents.len());
            let mut list = section(t, choose("Используется в изготовлении", "Used in crafting"));
            if parents.is_empty() {
                list = list.child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                    "Связи указаны в исходном каталоге, но карточки родителей отсутствуют в локальной базе.",
                    "The source declares relationships, but no parent cards exist in the local catalogue.",
                )));
            } else {
                list = list.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}–{} / {}",
                    start + 1,
                    end,
                    parents.len()
                )));
                for (index, parent) in parents[start..end].iter().enumerate() {
                    if let Some(id) = parent["id"].as_str() {
                        let id = id.to_owned();
                        let fallback = if crate::i18n::is_english() {
                            None
                        } else {
                            parent["name_ru"].as_str().filter(|name| !name.is_empty())
                        }
                        .or_else(|| parent["name"].as_str())
                        .unwrap_or(&id);
                        list = list.child(
                            library_control(t, false)
                                .id(("item-related-parent", start + index))
                                .child(format!("{} →", crate::i18n::item_label(&id, fallback)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_full_item(id.clone(), cx)
                                })),
                        );
                    }
                }
                if pages > 1 {
                    let mut pager = div().flex().flex_wrap().gap_2().items_center();
                    for (next_page, enabled, direction) in [
                        (page.saturating_sub(1), page > 0, "prev"),
                        ((page + 1).min(pages - 1), page + 1 < pages, "next"),
                    ] {
                        let id = item.id.clone();
                        let mut action = button(t, false)
                            .id(format!("parent-page-{direction}"))
                            .text_xs()
                            .child(if direction == "prev" {
                                choose("← Предыдущие", "← Previous")
                            } else {
                                choose("Следующие →", "Next →")
                            })
                            .opacity(if enabled { 1.0 } else { 0.42 })
                            .tab_stop(enabled);
                        if enabled {
                            action = action.on_click(cx.listener(move |this, _, _, cx| {
                                this.core.item_parent_page = Some((id.clone(), next_page));
                                cx.notify();
                            }));
                        }
                        pager = pager.child(action);
                    }
                    list = list.child(pager.child(div().text_xs().child(format!(
                        "{} / {}",
                        page + 1,
                        pages
                    ))));
                }
            }
            if declared.len() > parents.len() {
                list = list.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} {} / {}",
                    choose(
                        "Связи не найдены в локальном каталоге:",
                        "Relationships not resolved locally:"
                    ),
                    declared.len() - parents.len(),
                    declared.len()
                )));
            }
            content = content.child(list);
        }
        if !ability_parents.is_empty() {
            let mut list = section(t, choose("Связанное снаряжение", "Related equipment")).child(
                div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "Точные связи с Варфреймом или Некрамехом по каталогу.",
                    "Exact Warframe or Necramech relationships from the catalogue.",
                )),
            );
            for (index, parent) in ability_parents.iter().enumerate() {
                if let Some(id) = parent["id"].as_str() {
                    let id = id.to_owned();
                    let fallback = if crate::i18n::is_english() {
                        None
                    } else {
                        parent["name_ru"].as_str().filter(|n| !n.is_empty())
                    }
                    .or_else(|| parent["name"].as_str())
                    .unwrap_or(&id);
                    list = list.child(
                        library_control(t, false)
                            .id(("ability-equipment-parent", index))
                            .child(format!("{} →", crate::i18n::item_label(&id, fallback)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx)
                            })),
                    );
                }
            }
            content = content.child(list);
        }
        content
    }

    pub(crate) fn item_rank_details(&self, item: &CatalogItem) -> Div {
        let t = THEMES[self.theme];
        let Some(ranks) = item.data["levelStats"].as_array().filter(|v| !v.is_empty()) else {
            if matches!(item.category.as_str(), "Mods" | "Arcanes")
                && item.data["type"] != "Focus Way"
            {
                return section(t, choose("Эффекты по рангам", "Rank effects"))
                    .child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                        "В каталоге нет числовой таблицы эффектов. Nexus не рассчитывает неподтверждённые значения.",
                        "The catalogue has no numeric rank-effect table. Nexus does not invent unconfirmed values.",
                    )));
            }
            return div();
        };
        let localized = (!crate::i18n::is_english())
            .then(|| item.data["_ru"]["levelStats"].as_array())
            .flatten()
            .filter(|ru| ru.len() == ranks.len());
        section(t, choose("Эффекты по рангам", "Rank effects"))
            .gap_0()
            .children(ranks.iter().enumerate().map(|(rank, source)| {
                let translated = localized
                    .and_then(|ru| ru[rank]["stats"].as_array())
                    .filter(|v| {
                        v.iter()
                            .any(|s| s.as_str().is_some_and(|s| !s.trim().is_empty()))
                    });
                let effects = translated.or_else(|| source["stats"].as_array());
                let mut effect_lines: Vec<String> = Vec::new();
                for effect in effects
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    let text = display_game_text(effect).replace("\\n", "\n");
                    if !effect_lines.contains(&text) {
                        effect_lines.push(text);
                    }
                }
                div()
                    .flex()
                    .gap_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgba((t.foreground << 8) | 0x0c))
                    .child(
                        div()
                            .w(px(52.))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(rgb(t.accent))
                            .child(format!("{} {rank}", choose("Ранг", "Rank"))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .when(
                                !crate::i18n::is_english()
                                    && translated.is_none()
                                    && !effect_lines.is_empty(),
                                |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .child("EN (ориг.)"),
                                    )
                                },
                            )
                            .children(if effect_lines.is_empty() {
                                vec![missing_value().into()]
                            } else {
                                effect_lines
                            }),
                    )
            }))
    }

    pub(crate) fn item_relic_details(&self, item: &CatalogItem, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        if catalog::is_generic_relic(item) {
            return section(t, choose("Общая запись реликвий", "Generic relic record"))
                .child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                    "Это запись категории, а не отдельная реликвия. Для наград и шансов выбери конкретную серию и степень улучшения.",
                    "This is a category record, not an individual relic. Choose an exact series and refinement to see rewards and chances.",
                )))
                .child(library_control(t,false).id("generic-relic-open").child(choose("Перейти к реликвиям →","Open relics →"))
                    .on_click(cx.listener(|this,_,_,cx|this.navigate(2,cx))));
        }
        let mut panel = section(t, choose("Награды реликвии", "Relic rewards"));
        let Some(rows) = item.data["rewards"].as_array().filter(|r| !r.is_empty()) else {
            return panel.child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                "Таблица наград отсутствует.",
                "No reward table is available.",
            )));
        };
        if nexus_domain::relic::rewards(item).is_err() {
            panel=panel.child(div().text_xs().text_color(rgb(t.accent)).child(choose("Таблица неполная или содержит неподтверждённые шансы. Неизвестные значения не рассчитываются.","Table incomplete or contains unconfirmed chances. Unknown values are not calculated.")));
        }
        for (index, reward) in rows.iter().enumerate() {
            let id = reward["item"]["uniqueName"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned);
            let name = reward["item"]["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| choose("Награда не указана", "Unnamed reward"));
            let label = if crate::i18n::is_english() {
                name.to_owned()
            } else {
                reward["item"]["_nameRu"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{name} · EN (ориг.)"))
            };
            let chance =
                chance_percent(&reward["chance"], 1.).unwrap_or_else(|| missing_value().into());
            let rarity = reward["rarity"]
                .as_str()
                .map(enum_label)
                .unwrap_or_else(|| missing_value());
            let row = div()
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .py_2()
                .border_b_1()
                .border_color(rgba(t.border))
                .child(
                    div().flex_1().min_w_0().text_sm().child(label).child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(rarity.to_owned()),
                    ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(rgb(t.accent))
                        .text_sm()
                        .child(chance),
                );
            if let Some(id) = id.filter(|id| crate::i18n::item_labels(id).is_some()) {
                panel = panel.child(
                    div()
                        .id(("relic-detail-reward", index))
                        .role(gpui::Role::Button)
                        .tab_index(0)
                        .aria_label(choose("Открыть награду", "Open reward"))
                        .cursor_pointer()
                        .hover(move |e| e.bg(rgba((t.foreground << 8) | 0x08)))
                        .child(row)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_full_item(id.clone(), cx)),
                        ),
                );
            } else {
                panel = panel.child(row);
            }
        }
        panel
    }

    pub(crate) fn item_combat_details(&self, item: &CatalogItem) -> Div {
        if catalog::is_modular_ingredient(item) {
            return div();
        }
        let t = THEMES[self.theme];
        let mut content = div().flex().flex_col().gap_3();
        let base = damage_rows(&item.data["damage"]);
        if !base.is_empty() {
            content = content.child(
                section(
                    t,
                    choose("Каталожная таблица урона", "Catalogue damage table"),
                )
                .gap_0()
                .children(
                    base.into_iter()
                        .map(|(label, value)| information_row(t, label, value)),
                ),
            );
        }
        if let Some(modes) = item.data["attacks"].as_array().filter(|v| !v.is_empty()) {
            let cards: Vec<_> = modes
                .iter()
                .filter_map(|mode| {
                    let rows = attack_rows(mode);
                    if rows.is_empty() {
                        return None;
                    }
                    let title = mode["name"]
                        .as_str()
                        .filter(|v| !v.trim().is_empty())
                        .map(enum_display)
                        .unwrap_or_else(|| choose("Режим атаки", "Attack mode").to_owned());
                    let damage_count = damage_rows(&mode["damage"]).len();
                    let (metrics, damage) = rows.split_at(rows.len().saturating_sub(damage_count));
                    let mode_type = mode["shot_type"].as_str().map(enum_display);
                    let mut row = div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .py_3()
                        .border_t_1()
                        .border_color(rgba(t.border))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .text_color(rgb(t.foreground))
                                        .child(title),
                                )
                                .when_some(mode_type, |el, kind| {
                                    el.child(div().text_xs().text_color(rgb(t.muted)).child(kind))
                                }),
                        );
                    if !damage.is_empty() {
                        // Show exactly the source's damage channels for this
                        // mode. Never sum explosion, projectile or alternate modes.
                        row = row.child(div().flex().flex_wrap().gap_3().children(
                            damage.iter().map(|(label, value)| {
                                div()
                                    .flex()
                                    .gap_1()
                                    .items_center()
                                    .text_sm()
                                    .child(div().text_color(rgb(t.muted)).child(label.clone()))
                                    .child(div().text_color(rgb(t.accent)).child(value.clone()))
                            }),
                        ));
                    }
                    Some(
                        row.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_3()
                                .children(metrics.iter().map(|(label, value)| {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w(px(104.))
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(t.muted))
                                                .child(label.clone()),
                                        )
                                        .child(div().text_sm().child(value.clone()))
                                })),
                        ),
                    )
                })
                .collect();
            if !cards.is_empty() {
                content = content.child(section(t, choose("Атаки и режимы", "Attacks and modes"))
                    .gap_2()
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                        "Значения каждого режима приведены отдельно; базовый урон каталога не означает суммарный урон всех попаданий.",
                        "Each mode is listed separately; catalogue base damage is not the sum of all hits.",
                    )))
                    .children(cards));
            }
        }
        if let Some(polarities) = item.data["polarities"].as_array().filter(|v| !v.is_empty()) {
            content = content.child(
                section(
                    t,
                    choose("Предустановленные полярности", "Installed polarities"),
                )
                .child(
                    div().flex().flex_wrap().gap_3().children(
                        polarities
                            .iter()
                            .filter_map(|p| p.as_str())
                            .map(|p| crate::polarity_ui::labeled(Some(p), t.foreground, 18.)),
                    ),
                ),
            );
        }
        content
    }

    pub(crate) fn item_overview(&self, item: &CatalogItem, narrow: bool) -> Div {
        let t = THEMES[self.theme];
        let mut stats = section(t, "Характеристики")
            .flex_1()
            .min_w_0()
            .gap_0()
            .when(narrow, |el| el.w_full());
        let mut count = 0;
        for (key, label) in [
            ("type", "Тип"),
            ("rarity", "Редкость"),
            (
                "baseDrain",
                choose("Базовая стоимость мода", "Base mod drain"),
            ),
            ("fusionLimit", "Максимальный ранг"),
            ("polarity", "Полярность"),
            ("masteryReq", "Ранг мастерства"),
            ("health", "Здоровье"),
            ("shield", "Щиты"),
            ("armor", "Броня"),
            ("power", "Энергия"),
            ("sprintSpeed", "Скорость бега"),
            ("stamina", choose("Выносливость", "Stamina")),
            (
                "totalDamage",
                choose("Базовый урон (каталог)", "Catalogue base damage"),
            ),
            ("accuracy", choose("Точность", "Accuracy")),
            ("noise", choose("Шум", "Noise")),
            ("blockingAngle", choose("Угол блока", "Blocking angle")),
            ("slamAttack", choose("Атака в прыжке", "Slam attack")),
            (
                "slamRadialDamage",
                choose("Урон по области", "Slam radial damage"),
            ),
            ("slamRadius", choose("Радиус атаки", "Slam radius")),
            ("slideAttack", choose("Атака в скольжении", "Slide attack")),
            (
                "heavyAttackDamage",
                choose("Урон тяжёлой атаки", "Heavy attack damage"),
            ),
            (
                "heavySlamAttack",
                choose("Тяжёлая атака в прыжке", "Heavy slam attack"),
            ),
            ("criticalChance", "Критический шанс"),
            ("criticalMultiplier", "Критический множитель"),
            ("procChance", "Шанс статуса"),
            (
                "fireRate",
                if item.category == "Melee" || item.category == "Arch-Melee" {
                    choose("Скорость атаки", "Attack speed")
                } else {
                    "Скорострельность"
                },
            ),
            ("multishot", choose("Мультивыстрел", "Multishot")),
            ("trigger", choose("Режим стрельбы", "Trigger")),
            ("range", choose("Дальность", "Range")),
            (
                "comboDuration",
                choose("Длительность комбо, с", "Combo duration, s"),
            ),
            ("followThrough", choose("Сквозной урон", "Follow through")),
            (
                "minEnemyLevel",
                choose("Минимальный уровень врагов", "Minimum enemy level"),
            ),
            (
                "maxEnemyLevel",
                choose("Максимальный уровень врагов", "Maximum enemy level"),
            ),
            ("compatName", choose("Совместимость", "Compatibility")),
            ("magazineSize", "Магазин"),
            ("reloadTime", "Перезарядка, с"),
            ("buildPrice", "Изготовление, кредиты"),
            ("buildTime", "Время изготовления"),
            ("ducats", "Дукаты"),
            (
                "buildQuantity",
                choose("Количество за изготовление", "Crafting output"),
            ),
            ("standing", choose("Репутация", "Standing")),
            (
                "bpStanding",
                choose("Цена чертежа, репутация", "Blueprint cost, standing"),
            ),
            ("systemName", choose("Система", "System")),
            ("releaseDate", choose("Дата выхода", "Release date")),
        ] {
            if let Some(value) = item
                .data
                .get(key)
                .filter(|v| meaningful_item_stat(item, key, v))
            {
                let value = if key == "type" && catalog::is_modular_ingredient(item) {
                    item_kind_label(item)
                } else {
                    item_stat_value(key, value)
                };
                stats = stats.child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .gap_4()
                        .py_2()
                        .border_b_1()
                        .border_color(rgba((t.foreground << 8) | 0x0c))
                        .text_sm()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(rgb(t.muted))
                                .child(tr(label)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_color(rgb(t.foreground))
                                .when(key == "polarity", |row| {
                                    row.child(crate::polarity_ui::labeled(
                                        Some(&value),
                                        t.foreground,
                                        18.,
                                    ))
                                })
                                .when(key != "polarity", |row| row.child(tr(value))),
                        ),
                );
                count += 1;
            }
        }
        if item.category == "Node"
            && let Some(node) = nexus_domain::star_chart::chart_nodes(std::slice::from_ref(item))
                .into_iter()
                .next()
        {
            for (label, ru, en) in [
                (
                    choose("Тип задания", "Mission type"),
                    node.mission_ru.as_deref(),
                    node.mission_en.as_deref(),
                ),
                (
                    choose("Фракция", "Faction"),
                    node.faction_ru.as_deref(),
                    node.faction_en.as_deref(),
                ),
            ] {
                let value = if crate::i18n::is_english() {
                    en.map(str::to_owned)
                } else {
                    ru.map(str::to_owned).or_else(|| en.map(enum_display))
                };
                if let Some(value) = value {
                    stats = stats.child(information_row(t, label, value));
                    count += 1;
                }
            }
        }
        if catalog::is_modular_ingredient(item) {
            stats=stats.child(div().text_xs().py_2().text_color(rgb(t.muted)).child(choose(
                "Свойства собранного снаряжения зависят от выбранных деталей; базовые значения оружия не применяются к отдельному компоненту.",
                "Assembled equipment stats depend on the selected parts; weapon base stats do not apply to a standalone component.",
            )));
            count += 1;
        }
        let description = if crate::i18n::is_english() || item.description_ru.trim().is_empty() {
            &item.description
        } else {
            &item.description_ru
        };
        let mut has_narrative = false;
        let mut narrative = div()
            .flex()
            .flex_col()
            .gap_4()
            .flex_1()
            .min_w_0()
            .when(narrow, |el| el.w_full());
        if catalog::is_attached_equipment(item) {
            has_narrative = true;
            narrative=narrative.child(section(t,choose("Встроенное снаряжение","Attached equipment"))
                .child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                    "Эта запись относится к способностям или встроенному снаряжению другого персонажа, а не к отдельному предмету добычи.",
                    "This record describes abilities or attached equipment of another character, not a separate obtainable item.",
                ))));
        }
        if !description.trim().is_empty() {
            has_narrative = true;
            narrative = narrative.child(
                section(t, choose("Описание", "Description"))
                    .when(
                        !crate::i18n::is_english() && item.description_ru.is_empty(),
                        |el| el.child(div().text_xs().text_color(rgb(t.muted)).child("EN (ориг.)")),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(24.))
                            .child(display_game_text(description)),
                    ),
            );
        }
        let localized = if crate::i18n::is_english() {
            &item.data
        } else {
            &item.data["_ru"]
        };
        if let Some(passive) = localized["passiveDescription"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                item.data["passiveDescription"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
            })
        {
            has_narrative = true;
            narrative = narrative.child(
                section(t, choose("Пассивная способность", "Passive ability"))
                    .when(
                        !crate::i18n::is_english()
                            && localized["passiveDescription"]
                                .as_str()
                                .is_none_or(|s| s.trim().is_empty()),
                        |el| el.child(div().text_xs().text_color(rgb(t.muted)).child("EN (ориг.)")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .line_height(px(22.))
                            .child(display_game_text(passive)),
                    ),
            );
        }
        if let Some(abilities) = item.data["abilities"].as_array().filter(|a| !a.is_empty()) {
            has_narrative = true;
            let mut list = section(t, choose("Способности", "Abilities"));
            for ability in abilities {
                let translation = if crate::i18n::is_english() {
                    None
                } else {
                    item.data["_ru"]["abilities"].as_array().and_then(|list| {
                        let exact = ability["uniqueName"].as_str().filter(|id| !id.is_empty())?;
                        list.iter()
                            .find(|ru| ru["abilityUniqueName"].as_str() == Some(exact))
                    })
                };
                let title = translation
                    .and_then(|ru| ru["abilityName"].as_str())
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| ability["name"].as_str().filter(|s| !s.trim().is_empty()))
                    .unwrap_or_else(|| choose("Способность", "Ability"));
                let description = translation
                    .and_then(|ru| ru["description"].as_str())
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        ability["description"]
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                    })
                    .unwrap_or_else(|| {
                        choose(
                            "Описание способности не указано в источнике",
                            "No ability description in the source",
                        )
                    });
                list = list.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .py_3()
                        .border_t_1()
                        .border_color(rgba(t.border))
                        .child(div().text_size(px(16.)).child(title.to_owned()))
                        .when(
                            !crate::i18n::is_english()
                                && translation
                                    .and_then(|ru| ru["description"].as_str())
                                    .is_none_or(|s| s.trim().is_empty()),
                            |el| {
                                el.child(
                                    div().text_xs().text_color(rgb(t.muted)).child("EN (ориг.)"),
                                )
                            },
                        )
                        .child(
                            div()
                                .text_sm()
                                .line_height(px(22.))
                                .text_color(rgb(t.muted))
                                .child(display_game_text(description)),
                        ),
                );
            }
            narrative = narrative.child(list);
        }
        div()
            .flex()
            .gap_4()
            .when(narrow, |el| el.flex_col())
            .items_start()
            .when(count > 0, |el| el.child(stats))
            .when(has_narrative, |el| el.child(narrative))
            .when(
                count == 0
                    && !has_narrative
                    && item.data["_displayParents"]
                        .as_array()
                        .is_none_or(|v| v.is_empty())
                    && item.data["levelStats"]
                        .as_array()
                        .is_none_or(|v| v.is_empty())
                    && item.data["rewards"].as_array().is_none_or(|v| v.is_empty())
                    && item.data["damage"].as_object().is_none_or(|v| v.is_empty())
                    && item.data["attacks"].as_array().is_none_or(|v| v.is_empty()),
                |el| {
                    el.child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                        "В доступном каталоге нет описания или характеристик этой записи.",
                        "No description or attributes are available for this catalogue record.",
                    )))
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(category: &str, data: serde_json::Value) -> CatalogItem {
        CatalogItem {
            id: "/Lotus/Test".into(),
            name: "Test".into(),
            name_ru: String::new(),
            category: category.into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        }
    }

    #[test]
    fn modular_and_generic_records_have_no_misleading_empty_tabs_or_zero_weapon_stats() {
        use serde_json::json;
        let zaw = sample(
            "Melee",
            json!({"type":"Zaw Component","totalDamage":0,"components":[{"uniqueName":"/Lotus/Recipe"}]}),
        );
        assert_eq!(item_tabs(&zaw), vec![0, 1, 2]);
        assert!(!meaningful_item_stat(
            &zaw,
            "totalDamage",
            &zaw.data["totalDamage"]
        ));
        let placeholder = sample("Relics", json!({"excludeFromCodex":true,"rewards":[]}));
        assert_eq!(item_tabs(&placeholder), vec![0]);
        let exalted = sample("Misc", json!({"type":"Exalted Weapon","totalDamage":200}));
        assert_eq!(item_tabs(&exalted), vec![0]);
        assert!(meaningful_item_stat(
            &exalted,
            "totalDamage",
            &exalted.data["totalDamage"]
        ));
        assert_ne!(formatted_number(&json!(0.00001)).as_deref(), Some("0"));
    }

    #[test]
    fn detail_tabs_match_item_kind_and_preserve_external_route_numbers() {
        use serde_json::json;
        let weapon = sample(
            "Primary",
            json!({"components":[{"uniqueName":"/Lotus/Recipe"}]}),
        );
        assert_eq!(item_tabs(&weapon), vec![0, 1, 2, 3]);
        let mod_item = sample("Mods", json!({"levelStats":[{"stats":["+10% Damage"]}]}));
        assert_eq!(item_tabs(&mod_item), vec![0, 1]);
        assert_eq!(effective_item_tab(&mod_item, 3), 0);
        assert_eq!(effective_item_tab(&weapon, 4), 0);
        let component = sample("Components", json!({"parentUniqueNames":["/Lotus/Parent"]}));
        assert_eq!(item_tabs(&component), vec![0, 1]);
        let relic = sample("Relics", json!({"rewards":[]}));
        assert_eq!(item_tabs(&relic), vec![0, 1]);
        let node = sample("Node", json!({"type":"Node", "masteryReq":1}));
        assert_eq!(item_tabs(&node), vec![0]);
        let quest = sample("Quests", json!({"type":"Key"}));
        assert_eq!(item_tabs(&quest), vec![0]);
        let challenge = sample("Misc", json!({"type":"Nightwave Challenge"}));
        assert_eq!(item_tabs(&challenge), vec![0]);
        let missing = sample("Resources", json!({"components":[{}]}));
        assert_eq!(item_tabs(&missing), vec![0, 1]);
    }

    #[test]
    fn base_projectile_and_explosion_keep_distinct_source_values() {
        let projectile = serde_json::json!({"name":"Normal Attack","damage":{"viral":2}});
        let explosion = serde_json::json!({"name":"Explosion","damage":{"viral":46}});
        let one = attack_rows(&projectile);
        let two = attack_rows(&explosion);
        assert!(one.iter().any(|(_, v)| v == "2"));
        assert!(two.iter().any(|(_, v)| v == "46"));
        assert!(!one.iter().chain(two.iter()).any(|(_, v)| v == "48"));
    }

    #[test]
    fn attack_values_have_source_units_and_missing_values_are_not_zero() {
        let attack = serde_json::json!({"crit_chance":25,"status_chance":80,"crit_mult":2.4,"damage":{"slash":12.5,"impact":0,"total":12.5},"charge_time":null});
        let rows = attack_rows(&attack);
        assert!(rows.iter().any(|(_, v)| v == "25.00%"));
        assert!(rows.iter().any(|(_, v)| v == "80.00%"));
        assert!(rows.iter().any(|(_, v)| v == "2.4"));
        assert!(!rows.iter().any(|(_, v)| v == "0"));
        assert_eq!(
            chance_percent(&serde_json::json!(0.25), 100.),
            Some("25.00%".into())
        );
        assert_eq!(chance_percent(&serde_json::Value::Null, 1.), None);
        assert_eq!(chance_percent(&serde_json::json!(101), 1.), None);
        assert_eq!(
            combat_percent(&serde_json::json!(125), 1.),
            Some("125.00%".into())
        );
        assert_eq!(
            chance_percent(&serde_json::json!(0), 1.),
            Some("0.00%".into())
        );
        assert_eq!(
            formatted_number(&serde_json::json!(1200.0)),
            Some("1200".into())
        );
    }
    #[test]
    fn known_noise_enums_have_russian_labels_without_reinterpreting_source() {
        assert_eq!(enum_ru("Alarming"), "Громкий");
        assert_eq!(enum_ru("Silent"), "Бесшумный");
        assert_eq!(enum_ru("Unknown noise"), "Unknown noise");
        let raw = serde_json::json!("Alarming");
        assert_eq!(
            item_stat_value("noise", &raw),
            if crate::i18n::is_english() {
                "Alarming"
            } else {
                "Громкий"
            }
        );
        assert_eq!(raw.as_str(), Some("Alarming"));
    }
    #[test]
    fn craft_duration_uses_units_and_missing_remains_missing() {
        let value = item_stat_value("buildTime", &serde_json::json!(259200));
        assert!(value.starts_with("3 "));
        assert!(!value.contains("259200"));
        assert_eq!(
            item_stat_value("criticalChance", &serde_json::json!(0.25)),
            "25.00%"
        );
        assert_eq!(item_hero_height(true), 112.);
        assert_eq!(item_hero_height(false), 144.);
    }
    #[test]
    fn unresolved_game_template_never_fabricates_numeric_value() {
        assert_eq!(
            display_game_text_for("Enemies have |CHANCE|% to drop health orbs.", true),
            "Enemies have [not stated] to drop health orbs."
        );
        assert_eq!(
            display_game_text_for("Длительность |DURATION| и шанс |CHANCE|%.", false),
            "Длительность [не указано] и шанс [не указано]."
        );
        assert_eq!(
            display_game_text_for("|RANK_2| |RANGE|", true),
            "[not stated] [not stated]"
        );
        assert_eq!(
            display_game_text_for("Damage 50% | original | test", true),
            "Damage 50% | original | test"
        );
        assert_eq!(
            display_game_text_for("Literal |unclosed", true),
            "Literal |unclosed"
        );
    }
}
