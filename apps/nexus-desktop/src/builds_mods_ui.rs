use crate::Nexus;
use crate::design_ui::{accessible_button, button};
use crate::i18n::child as tr;
use gpui::{Context, Div, ObjectFit, deferred, div, img, prelude::*, px, relative, rgb, rgba, svg};
use nexus_domain::builds;
use nexus_glass::THEMES;
use serde_json::Value;
use std::time::Duration;

// Original vector frames, drawn in code from the visual structure of the upgrade
// screen. Reference screenshots are not bundled as application artwork.
const FRAME: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 340" preserveAspectRatio="none"><g fill="none" stroke="white"><path stroke-width="2" d="M17 3H78L85 7H135L142 3H203L217 17V306L207 316H153L145 324H123L118 337H102L97 324H75L67 316H13L3 306V17Z"/><path opacity=".55" d="M19 8H74L83 12H137L146 8H201L212 19V302L203 311H151L143 319H77L69 311H17L8 302V19Z"/><path stroke-width="3" d="M4 48V19L18 5H48M172 5H202L216 19V48M4 267V303L15 314H61M159 314H205L216 303V267"/><path d="M13 18L25 14L20 30L12 36M207 18L195 14L200 30L208 36M9 273L17 282L14 301L33 307M211 273L203 282L206 301L187 307M85 324L93 329H99M135 324L127 329H121M101 328L110 323L119 328L110 334Z"/></g></svg>"#;
const SLOT_FRAME: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 110" preserveAspectRatio="none"><g fill="none" stroke="white"><path stroke-width="2" d="M15 3H77L83 6H137L143 3H205L217 15V91L204 103H152L146 107H74L68 103H16L3 91V15Z"/><path opacity=".45" d="M18 7H73L82 10H138L147 7H201L212 18V87L201 98H150L144 102H76L70 98H20L8 87V18Z"/><path stroke-width="3" d="M4 32V16L17 4H45M175 4H204L216 16V32M4 73V90L16 102H58M162 102H204L216 90V73"/><path d="M12 17L25 11L19 28M208 17L195 11L201 28M82 104L94 108M138 104L126 108"/></g></svg>"#;
// References: https://forums.warframe.com/topic/1388638-pc-update-355-dante-unbound/
// https://www.warframe.com/en/news/rukovodstvo-po-modam — original geometry,
// not a copied game texture. The real game art remains the focal point.
const DRAIN_BADGE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 24" preserveAspectRatio="none"><path fill="none" stroke="white" stroke-width="1.5" d="M2 12 13 1.5H62.5V22.5H13Z"/></svg>"#;
const DRAIN_FILL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 24" preserveAspectRatio="none"><path fill="white" d="M2 12 13 1.5H62.5V22.5H13Z"/></svg>"#;
pub(crate) fn slot_label(slot: &str) -> String {
    match slot {
        "exilus" => crate::i18n::choose("Эксилус", "Exilus").into(),
        "stance" => crate::i18n::choose("Стойка", "Stance").into(),
        _ if slot.starts_with("aura-") => crate::i18n::choose("Аура", "Aura").into(),
        _ => slot
            .strip_prefix("normal-")
            .and_then(|n| n.parse::<u32>().ok())
            .map(|n| format!("{} {}", crate::i18n::choose("Слот", "Slot"), n + 1))
            .unwrap_or_else(|| crate::i18n::choose("Мистификатор", "Arcane").into()),
    }
}
pub(crate) fn rarity(m: &Value) -> u32 {
    if nexus_domain::editor_effects::is_riven(m) {
        return 0xb99aef;
    }
    match m["rarity"].as_str().unwrap_or("") {
        "Common" => 0xc49d7d,
        "Uncommon" => 0xb5c9d3,
        "Rare" => 0xe7cd85,
        "Legendary" => 0xe6e1d7,
        _ => 0xa6bec7,
    }
}
fn rarity_label(m: &Value) -> &'static str {
    if nexus_domain::editor_effects::is_riven(m) {
        return crate::i18n::choose("Разлом", "Riven");
    }
    match m["rarity"].as_str() {
        Some("Common") => crate::i18n::choose("Обычный", "Common"),
        Some("Uncommon") => crate::i18n::choose("Необычный", "Uncommon"),
        Some("Rare") => crate::i18n::choose("Редкий", "Rare"),
        Some("Legendary") => crate::i18n::choose("Легендарный", "Legendary"),
        _ => crate::i18n::choose("Редкость не указана", "Rarity not stated"),
    }
}

fn known_polarity(value: &str) -> bool {
    matches!(
        value,
        "" | "madurai"
            | "vazarin"
            | "naramon"
            | "zenurik"
            | "unairu"
            | "penjaga"
            | "umbra"
            | "any"
            | "aura"
            | "universal"
            | "koneksi"
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct DrainBadge {
    value: Option<i64>,
    base: Option<i64>,
    effective_known: bool,
    estimated: bool,
    bonus: bool,
    tone: u32,
}
fn mod_drain_badge(
    placed: &Value,
    slot: &str,
    slot_polarity: Option<&str>,
    neutral: u32,
) -> DrainBadge {
    let base = nexus_domain::editor::raw_drain(placed);
    let bonus = slot == "stance" || slot.starts_with("aura-");
    // Match the capacity calculation even when a legacy import contains
    // an unrecognized polarity. Such a number is an estimate, never a
    // verified effective cost. Without any slot polarity (a public build or
    // the floating drag card), the badge shows only the explicitly named base.
    let mod_polarity = placed["mod"]["polarity"].as_str();
    let effective_known = base.is_some()
        && mod_polarity.is_some_and(known_polarity)
        && slot_polarity.is_some_and(|p| nexus_domain::editor::polarities(slot).contains(&p));
    let actual = base.zip(slot_polarity).map(|(base, slot_p)| {
        nexus_domain::editor::slot_cost(base, mod_polarity.unwrap_or(""), slot_p, bonus)
    });
    let estimated = actual.is_some() && !effective_known;
    let tone = if effective_known && let (Some(base), Some(actual)) = (base, actual) {
        if actual == base {
            neutral
        } else if (bonus && actual > base) || (!bonus && actual < base) {
            0x9bd871
        } else {
            0xe58c83
        }
    } else {
        neutral
    };
    DrainBadge {
        value: actual.or(base),
        base,
        effective_known,
        estimated,
        bonus,
        tone,
    }
}
fn drain_value(badge: DrainBadge) -> String {
    badge
        .value
        .map(|n| {
            let amount = if badge.bonus {
                format!("+{n}")
            } else {
                n.to_string()
            };
            if badge.estimated {
                format!("≈{amount}")
            } else if !badge.effective_known {
                format!("{} {amount}", crate::i18n::choose("База", "Base"))
            } else {
                amount
            }
        })
        .unwrap_or_else(|| "—".into())
}
pub(crate) fn editor_slot_polarity<'a>(
    item: &'a nexus_domain::catalog::CatalogItem,
    config: &'a Value,
    slot: &str,
) -> &'a str {
    config["formaPolarities"][slot]
        .as_str()
        .unwrap_or_else(|| nexus_domain::editor::base_polarity(item, slot))
}
pub(crate) fn editor_slot_drain_label(
    placed: &Value,
    slot: &str,
    polarity: &str,
    cost: Option<i64>,
) -> String {
    if !placed["mod"].is_object() {
        return String::new();
    }
    let badge = mod_drain_badge(placed, slot, Some(polarity), 0xaaaaaa);
    let label = if badge.bonus {
        crate::i18n::choose("Бонус", "Bonus")
    } else {
        crate::i18n::choose("Расход", "Cost")
    };
    // The pinned view and tile use the same domain cost; the summary also
    // reads the exact capacity map rather than inventing zero for missing data.
    match cost {
        Some(cost) => format!(
            "{label} {}{}{}",
            if badge.estimated { "≈" } else { "" },
            if badge.bonus { "+" } else { "" },
            cost.abs()
        ),
        None => format!("{label} —"),
    }
}
fn drain_badge(badge: DrainBadge, polarity: Option<&str>, filled: bool) -> Div {
    div()
        .relative()
        .flex_shrink_0()
        .w(px(if !filled {
            36.
        } else if badge.value.is_some() && !badge.effective_known && !badge.estimated {
            84.
        } else {
            62.
        }))
        .h(px(23.))
        .child(
            svg()
                .data(DRAIN_FILL)
                .absolute()
                .size_full()
                .text_color(rgb(0x10171f)),
        )
        .child(
            svg()
                .data(DRAIN_BADGE)
                .absolute()
                .size_full()
                .text_color(rgb(badge.tone)),
        )
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_end()
                .pr_1()
                .gap_1()
                .text_size(px(
                    if badge.value.is_some() && !badge.effective_known && !badge.estimated {
                        10.
                    } else {
                        12.
                    },
                ))
                .text_color(rgb(badge.tone))
                .when(filled, |row| row.child(drain_value(badge)))
                .child(crate::polarity_ui::icon(polarity, badge.tone, 16.)),
        )
}

fn rank_stats(data: &Value, rank: usize) -> Vec<String> {
    data["levelStats"]
        .get(rank)
        .and_then(|v| v["stats"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(16)
        .map(|line| {
            super::builds_ui::clean(line)
                .replace("\\r\\n", "\n")
                .replace("\\n", "\n")
                .replace("\r\n", "\n")
        })
        .collect()
}
// A catalogue can translate only the same game identity. A missing identity
// does not authorize borrowing another item's rank rows, even if names match.
fn same_mod_identity(source: &Value, catalog: &Value) -> bool {
    std::ptr::eq(source, catalog)
        || source["uniqueName"]
            .as_str()
            .is_some_and(|id| !id.is_empty() && catalog["uniqueName"].as_str() == Some(id))
}

/// The exact source values of a custom Riven are never replaced with generic
/// catalogue stats. Raw public rolls at their verified maximum rank are shown
/// as authored, with no interpolation or trait-name guessing.
fn riven_rank_lines(source: &Value, rank: usize) -> Vec<String> {
    let rows = rank_stats(source, rank);
    if !rows.is_empty()
        || rank != 8
        || source["fusionLimit"] != 8
        || source["rivenStats"]["checkedAgainstRanges"] != true
    {
        return rows;
    }
    ["positives", "negatives"]
        .into_iter()
        .flat_map(|group| source["rivenStats"][group].as_array().into_iter().flatten())
        .filter_map(|row| {
            let value = row["value"].as_f64().filter(|n| n.is_finite())?;
            Some(format!("{value:+}% {}", row["stat"].as_str()?))
        })
        .take(4)
        .collect()
}

/// Check numeric tokens too: the localized export can lag a balance patch.
/// Compare numeric values irrespective of decimal separator, never fabricate a
/// translation for an unreported formula. Conservative fallback is intentional.
fn numbers_in_effect(line: &str) -> Vec<f64> {
    let mut numbers = line
        .split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '+' | '-'))
        .filter_map(|part| {
            part.trim_end_matches(['.', ','])
                .replace(',', ".")
                .parse::<f64>()
                .ok()
        })
        .collect::<Vec<_>>();
    // Russian sentence order may place duration before radius; the rank and
    // item identity already match, so compare the numerical multiset.
    numbers.sort_by(f64::total_cmp);
    numbers
}

/// Use the actual WFCD rank translation only when it describes the same rank stats.
/// Public builds may retain snapshots from an older patch; do not silently replace their values.
fn localized_effects(
    source: &Value,
    catalog: &Value,
    rank: usize,
    english: bool,
) -> (Vec<String>, bool) {
    if nexus_domain::editor_effects::is_riven(source) {
        let rows = riven_rank_lines(source, rank);
        let untranslated = !english && !rows.is_empty();
        return (rows, untranslated);
    }
    let source_lines = rank_stats(source, rank);
    let known_lines = if same_mod_identity(source, catalog) {
        rank_stats(catalog, rank)
    } else {
        vec![]
    };
    let original = if source_lines.is_empty() {
        known_lines
    } else {
        source_lines
    };
    if english || original.is_empty() {
        return (original, false);
    }
    for candidate in [source, catalog] {
        if !same_mod_identity(source, candidate) {
            continue;
        }
        let candidate_lines = rank_stats(candidate, rank);
        let translated = rank_stats(&candidate["_ru"], rank);
        if !candidate_lines.is_empty()
            && candidate_lines == original
            && translated.len() == original.len()
            && translated.iter().zip(&original).all(|(line, original)| {
                !line.trim().is_empty()
                    && numbers_in_effect(line) == numbers_in_effect(original)
                    && line
                        .chars()
                        .any(|c| ('А'..='я').contains(&c) || matches!(c, 'ё' | 'Ё'))
            })
        {
            return (translated, false);
        }
    }
    (original, true)
}
pub(crate) fn palette_effects(m: &Value) -> Vec<String> {
    let Some(rank) = m["fusionLimit"].as_u64().filter(|n| *n <= 20) else {
        return vec![crate::i18n::choose("Ранг не указан", "Rank not stated").into()];
    };
    let (effects, untranslated) = localized_effects(m, m, rank as usize, crate::i18n::is_english());
    let mut result = vec![format!(
        "{} · {}",
        rarity_label(m),
        rank_label(Some(rank), Some(rank))
    )];
    if effects.is_empty() {
        result.push(
            crate::i18n::choose("Эффекты ранга не указаны", "Rank effects not reported").into(),
        );
    } else {
        if untranslated {
            result.push(
                crate::i18n::choose(
                    "Оригинал · перевод не подтверждён",
                    "Original · translation unverified",
                )
                .into(),
            );
        }
        let count = effects.len();
        result.extend(
            effects
                .iter()
                .take(3)
                .map(|s| crate::item_page_ui::display_game_text(s)),
        );
        if count > 3 {
            result.push(
                crate::i18n::choose(
                    "Остальные эффекты — в установленном моде",
                    "More effects on the installed mod",
                )
                .into(),
            );
        }
    }
    result
}

fn rank_marks(m: &Value, rank: Option<u64>) -> Div {
    let mut dots = div()
        .flex()
        .justify_center()
        .items_center()
        .gap(px(2.))
        .h(px(6.))
        .w_full()
        .max_w(px(112.));
    let Some(limit) = m["fusionLimit"].as_u64().filter(|n| *n <= 20) else {
        return div().w_full().flex().justify_center().child(dots);
    };
    for i in 0..limit {
        dots = dots.child(
            div()
                .flex_1()
                .max_w(px(7.))
                .h(px(4.))
                .rounded(px(1.))
                .border_1()
                .border_color(rgba(if rank.is_some_and(|rank| i < rank) {
                    0xbceeffff
                } else {
                    0x72838a8c
                }))
                .bg(rgba(if rank.is_some_and(|rank| i < rank) {
                    0x8ddbf7ff
                } else {
                    0x1b262fbb
                })),
        );
    }
    div().w_full().flex().justify_center().child(dots)
}
fn rank_label(rank: Option<u64>, limit: Option<u64>) -> String {
    format!(
        "{} {}/{}",
        crate::i18n::choose("Ранг", "Rank"),
        rank.map(|n| n.to_string()).unwrap_or_else(|| "—".into()),
        limit.map(|n| n.to_string()).unwrap_or_else(|| "—".into())
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ModPreview {
    Hidden,
    Hover,
    Pinned,
}
fn mod_preview_mode(
    slot: &str,
    hover: Option<&str>,
    pinned: Option<&str>,
    dragging: bool,
) -> ModPreview {
    if dragging {
        ModPreview::Hidden
    } else if let Some(pinned) = pinned {
        if pinned == slot {
            ModPreview::Pinned
        } else {
            ModPreview::Hidden
        }
    } else if hover == Some(slot) {
        ModPreview::Hover
    } else {
        ModPreview::Hidden
    }
}
fn preview_opens_left(slot: &str) -> bool {
    slot.strip_prefix("normal-")
        .and_then(|n| n.parse::<usize>().ok())
        .is_none_or(|n| n % 4 >= 2)
}
fn same_mod_drag(a: &crate::editor_ui::DragMod, b: &crate::editor_ui::DragMod) -> bool {
    a.draft_id == b.draft_id
        && a.index == b.index
        && a.epoch == b.epoch
        && a.source == b.source
        && a.placed["mod"]["uniqueName"] == b.placed["mod"]["uniqueName"]
        && a.placed["rank"] == b.placed["rank"]
}
fn source_click_allowed(mode: ModPreview, count: usize) -> bool {
    mode == ModPreview::Pinned && count == 1
}
pub(crate) fn drag_card_visual(
    name: &str,
    data: &Value,
    art: Option<std::path::PathBuf>,
    art_cache: &gpui::Entity<crate::media_ui::ArtworkCache>,
) -> Div {
    let m = &data["mod"];
    let rank = data["rank"].as_u64();
    let color = rarity(m);
    let badge = mod_drain_badge(data, "normal-0", None, color);
    div()
        .relative()
        .flex()
        .flex_col()
        .w(px(138.))
        .aspect_ratio(0.65)
        .px_2()
        .py_2()
        .bg(rgb(0x10171f))
        .text_color(rgb(color))
        .gap_1()
        .child(
            svg()
                .data(FRAME)
                .absolute()
                .size_full()
                .text_color(rgb(color)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .child(drain_badge(badge, m["polarity"].as_str(), true)),
        )
        .child(
            div()
                .h(px(100.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when_some(art, |el, path| {
                    el.child(
                        img(path)
                            .image_cache(art_cache)
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                }),
        )
        .child(
            div()
                .text_center()
                .text_xs()
                .line_clamp(2)
                .child(name.to_owned()),
        )
        .child(rank_marks(m, rank))
        .child(
            div()
                .text_center()
                .text_size(px(10.))
                .child(rank_label(rank, m["fusionLimit"].as_u64())),
        )
}
impl Nexus {
    fn mod_catalog<'a>(&'a self, m: &'a Value) -> &'a Value {
        let Some(id) = m["uniqueName"].as_str() else {
            return m;
        };
        self.builds
            .assets
            .get(id)
            .filter(|a| {
                a.data["uniqueName"].as_str() == Some(id) && a.data["_ru"]["levelStats"].is_array()
            })
            .map(|a| &a.data)
            .or_else(|| {
                self.editor
                    .mods
                    .iter()
                    .chain(self.editor.arcanes.iter())
                    .find(|a| a.id == id)
                    .map(|a| &a.data)
            })
            .or_else(|| {
                self.builds
                    .assets
                    .get(id)
                    .filter(|a| a.data["uniqueName"].as_str() == Some(id))
                    .map(|a| &a.data)
            })
            .unwrap_or(m)
    }
    pub(crate) fn mod_name(&self, m: &Value) -> String {
        let catalog = self.mod_catalog(m);
        if !crate::i18n::is_english() {
            if let Some(name) = catalog["_ru"]["name"].as_str().filter(|v| !v.is_empty()) {
                return name.to_owned();
            }
            if let Some(name) = m["_ru"]["name"].as_str().filter(|v| !v.is_empty()) {
                return name.to_owned();
            }
            if let Some(name) = m["uniqueName"]
                .as_str()
                .and_then(|id| self.builds.assets.get(id))
                .map(|a| &a.name)
            {
                return name.clone();
            }
        }
        m["name"]
            .as_str()
            .or_else(|| catalog["name"].as_str())
            .unwrap_or(crate::i18n::choose("Неизвестный мод", "Unknown mod"))
            .to_owned()
    }
    fn mod_art(&self, m: &Value, detail: bool) -> Option<std::path::PathBuf> {
        let id = m["uniqueName"].as_str()?;
        self.image_path(id, detail).or_else(|| {
            self.builds
                .assets
                .get(id)
                .and_then(|asset| asset.path.clone())
        })
    }
    pub(crate) fn clear_mod_preview(&mut self) {
        self.builds.hover_epoch = self.builds.hover_epoch.wrapping_add(1);
        self.builds.hovered_mod = None;
        self.builds.pinned_mod = None;
    }
    fn build_hover(&mut self, slot: String, entered: bool, cx: &mut Context<Self>) {
        self.builds.hover_epoch = self.builds.hover_epoch.wrapping_add(1);
        if entered {
            if cx.has_active_drag() || self.builds.pinned_mod.is_some() {
                return;
            }
            self.builds.hovered_mod = Some(slot);
            cx.notify();
        } else {
            // Bridge the installed slot and its deferred portrait hitbox without
            // clearing/recreating the card in the same mouse movement.
            let epoch = self.builds.hover_epoch;
            let generation = self.builds.detail_generation;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.builds.hover_epoch == epoch
                        && this.builds.detail_generation == generation
                        && this.builds.hovered_mod.as_deref() == Some(&slot)
                    {
                        this.builds.hovered_mod = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
    fn mod_portrait(
        &self,
        slot: &str,
        placed: &Value,
        kind: &str,
        slot_polarity: Option<&str>,
        mode: ModPreview,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let t = THEMES[self.theme];
        let m = &placed[kind];
        let color = rarity(m);
        let rank = placed["rank"].as_u64();
        let key = slot.to_owned();
        let click = key.clone();
        let select = key.clone();
        let mut card = div()
            .id(format!("portrait-{slot}"))
            .relative()
            .w(px(if self.compact { 228. } else { 252. }))
            .h(px(if self.compact { 350. } else { 388. }))
            .px_4()
            .pt(px(20.))
            .pb(px(32.))
            .gap_1()
            .flex()
            .flex_col()
            .bg(rgba(0x10171ffb))
            .text_color(rgb(0xeee9dc))
            .shadow_xl()
            .when(mode == ModPreview::Pinned, |el| {
                el.occlude()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if this.editor.active
                            && this.editor.selected.as_deref() != Some(select.as_str())
                        {
                            this.editor.selected = Some(select.clone());
                            this.editor.reset_mod_page();
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(move |this, entered, _, cx| {
                        this.build_hover(key.clone(), *entered, cx)
                    }))
            })
            .child(tr(svg()
                .data(FRAME)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .text_color(rgb(color))));
        if mode == ModPreview::Pinned && self.editor.active && kind == "mod" {
            let target = slot.to_owned();
            card = card.on_drop(cx.listener(
                move |this, drag: &crate::editor_ui::DragMod, _, cx| {
                    this.editor_drop(drag, target.clone(), cx)
                },
            ));
        }
        let badge = mod_drain_badge(placed, slot, slot_polarity, color);
        let polarity = m["polarity"]
            .as_str()
            .or_else(|| self.mod_catalog(m)["polarity"].as_str());
        let pinned = mode == ModPreview::Pinned;
        card = card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .flex_shrink_0()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(color))
                        .line_clamp(1)
                        .child(rarity_label(m)),
                )
                .when(kind == "mod", |row| {
                    row.child(drain_badge(badge, polarity, true))
                }),
        );
        if let Some(path) = self.mod_art(m, true) {
            card = card.child(
                img(path)
                    .image_cache(&self.art_cache)
                    .w_full()
                    .h(px(if self.compact { 102. } else { 126. }))
                    .flex_shrink_0()
                    .object_fit(ObjectFit::Contain),
            );
        } else {
            card = card.child(
                div()
                    .h(px(if self.compact { 102. } else { 126. }))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(rgb(color))
                    .child(crate::i18n::choose("Нет изображения", "No artwork")),
            );
        }
        card = card.child(
            div()
                .min_h(px(38.))
                .flex_shrink_0()
                .line_clamp(2)
                .text_center()
                .text_size(px(16.))
                .line_height(px(19.))
                .text_color(rgb(color))
                .child(tr(self.mod_name(m))),
        );
        card = card.when(kind == "mod", |el| {
            el.child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_1()
                    .flex_shrink_0()
                    .text_size(px(10.))
                    .text_color(rgb(0xb9c5cb))
                    .child(crate::polarity_ui::labeled(polarity, 0xb9c5cb, 14.))
                    .when(
                        badge.base.is_some() && !badge.effective_known && !badge.estimated,
                        |row| {
                            row.child(crate::i18n::choose(
                                "· расход не подтверждён",
                                "· effective cost unconfirmed",
                            ))
                        },
                    )
                    .when(badge.estimated, |row| {
                        row.child(crate::i18n::choose(
                            "· полярность неизвестна, расчёт условный",
                            "· unknown polarity, estimated cost",
                        ))
                    })
                    .when(
                        badge.base.is_some() && (badge.base != badge.value || badge.estimated),
                        |row| {
                            row.child(format!(
                                "· {} {} → {}",
                                crate::i18n::choose("База", "Base"),
                                badge.base.unwrap_or_default(),
                                drain_value(badge)
                            ))
                        },
                    ),
            )
        });
        let mut stats = div()
            .id(format!("portrait-effects-{slot}"))
            .flex_1()
            .min_h_0()
            .when(pinned, |el| el.overflow_y_scroll())
            .when(!pinned, |el| el.overflow_hidden())
            .text_center()
            .text_size(px(12.))
            .line_height(px(16.));
        let rank_index = rank
            .and_then(|v| usize::try_from(v).ok())
            .filter(|v| *v <= 20);
        let catalog = self.mod_catalog(m);
        let (lines, untranslated) = rank_index
            .map(|rank| localized_effects(m, catalog, rank, crate::i18n::is_english()))
            .unwrap_or_default();
        let catalog_only = rank_index.is_some_and(|rank| {
            !nexus_domain::editor_effects::is_riven(m)
                && same_mod_identity(m, catalog)
                && rank_stats(m, rank).is_empty()
                && !rank_stats(catalog, rank).is_empty()
        });
        if catalog_only {
            stats = stats.child(div().text_size(px(10.)).text_color(rgb(0xb9c5cb)).child(
                crate::i18n::choose("Эффекты из каталога", "Catalog effects"),
            ));
        }
        if lines.is_empty() {
            stats = stats.child(crate::i18n::choose(
                "Эффекты выбранного ранга не переданы источником",
                "Effects for this rank are not reported",
            ));
        }
        if untranslated {
            stats = stats.child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(0xb9c5cb))
                    .child("Оригинал · перевод не подтверждён"),
            );
        }
        for line in lines {
            stats = stats.child(
                div()
                    .py_1()
                    .child(tr(crate::item_page_ui::display_game_text(&line))),
            );
        }
        card = card
            .child(stats)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .text_size(px(11.))
                    .flex_shrink_0()
                    .text_color(rgb(0xb9c5cb))
                    .child(rank_label(rank, m["fusionLimit"].as_u64())),
            )
            .child(rank_marks(m, rank));
        if !pinned {
            return card.child(
                div()
                    .flex_shrink_0()
                    .text_center()
                    .text_size(px(11.))
                    .text_color(rgb(0xb9c5cb))
                    .child(crate::i18n::choose(
                        "Нажмите на слот, чтобы закрепить и открыть действия",
                        "Click the slot to pin and unlock actions",
                    )),
            );
        }
        let pin_label = crate::i18n::choose("Закрыть", "Close");
        let mut footer = div().flex().gap_1().items_center().flex_shrink_0().child(
            accessible_button(t, pinned, format!("pin-{slot}"), pin_label)
                .text_size(px(11.))
                .px_1()
                .py_1()
                .min_h(px(28.))
                .child(pin_label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.builds.pinned_mod =
                        if this.builds.pinned_mod.as_deref() == Some(click.as_str()) {
                            None
                        } else {
                            Some(click.clone())
                        };
                    cx.notify();
                })),
        );
        if let Some(id) = m["uniqueName"]
            .as_str()
            .filter(|id| id.starts_with("/Lotus/") && id.len() <= 1024)
        {
            let id = id.to_owned();
            let acquire_slot = slot.to_owned();
            let label = if kind == "arcane" {
                crate::i18n::choose("Где добыть мистификатор", "Where to get this arcane")
            } else {
                crate::i18n::choose("Где добыть мод", "Where to get this mod")
            };
            let visible = if kind == "arcane" {
                crate::i18n::choose("Где добыть", "Where to get")
            } else {
                crate::i18n::choose("Где добыть мод", "Where to get mod")
            };
            footer = footer.child(
                accessible_button(t, false, format!("acquire-{slot}"), label)
                    .text_size(px(11.))
                    .min_h(px(28.))
                    .flex_1()
                    .min_w_0()
                    .px_1()
                    .py_1()
                    .text_center()
                    .child(visible)
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                        cx.stop_propagation();
                        let current = mod_preview_mode(
                            &acquire_slot,
                            this.builds.hovered_mod.as_deref(),
                            this.builds.pinned_mod.as_deref(),
                            cx.has_active_drag(),
                        );
                        if !source_click_allowed(current, event.click_count()) {
                            return;
                        }
                        this.clear_mod_preview();
                        this.open_full_item(id.clone(), cx);
                        this.core.detail_tab = 1;
                        cx.notify();
                    })),
            );
        }
        card = card.child(footer);
        card
    }
    pub(crate) fn palette_mod_art(
        &self,
        id: &str,
        data: &Value,
        rank: Option<u64>,
        visible: Option<usize>,
    ) -> Div {
        div()
            .relative()
            .w(px(46.))
            .h(px(66.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .child(
                svg()
                    .data(FRAME)
                    .absolute()
                    .size_full()
                    .text_color(rgb(rarity(data))),
            )
            .child(self.item_image_if_visible(id, 40., visible))
            .child(div().px_1().w_full().child(rank_marks(data, rank)))
    }
    pub(crate) fn mod_tile(
        &self,
        slot: &str,
        placed: &Value,
        slot_polarity: Option<&str>,
        small: bool,
        _bottom: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let m = &placed["mod"];
        let filled = m.is_object();
        let color = if filled { rarity(m) } else { 0x66767d };
        let badge = mod_drain_badge(placed, slot, slot_polarity, color);
        let mode = mod_preview_mode(
            slot,
            self.builds.hovered_mod.as_deref(),
            self.builds.pinned_mod.as_deref(),
            cx.has_active_drag(),
        );
        let dragging = cx.has_active_drag();
        let drag_preview = self.editor.mod_drag.as_ref().filter(|drag| {
            dragging
                && self.editor.active
                && drag.index == self.editor.index
                && drag.epoch == self.editor.epoch
        });
        let drag_feedback = drag_preview.and_then(|drag| {
            let draft = self
                .editor
                .draft
                .as_ref()
                .filter(|d| d.id == drag.draft_id)?;
            let mut simulated = draft.configs.get(self.editor.index)?.clone();
            let valid = nexus_domain::editor::place(
                &draft.item,
                &mut simulated,
                drag.source.as_deref(),
                slot,
                drag.placed.clone(),
            )
            .is_ok();
            Some((
                valid,
                mod_drain_badge(&drag.placed, slot, slot_polarity, color),
                drag.placed["mod"]["polarity"].as_str(),
            ))
        });
        let active = if self.editor.active {
            self.editor.selected.as_deref() == Some(slot)
        } else {
            self.builds
                .hovered_mod
                .as_deref()
                .or(self.builds.pinned_mod.as_deref())
                == Some(slot)
        };
        let key = slot.to_owned();
        let enter = key.clone();
        let rank = placed["rank"].as_u64();
        let mut tile = div()
            .id(format!("mod-slot-{slot}"))
            .tab_index(0)
            .aria_label(format!(
                "{}: {}",
                slot_label(slot),
                if filled {
                    self.mod_name(m)
                } else {
                    crate::i18n::choose("Пусто", "Empty").to_owned()
                }
            ))
            .focus_visible(move |st| st.border_1().border_color(rgb(color)))
            .relative()
            .aspect_ratio(1.95)
            .min_h(px(if self.compact { 68. } else { 78. }))
            .max_h(px(if small { 88. } else { 108. }))
            .flex()
            .flex_col()
            .justify_end()
            .px_2()
            .pb_2()
            .bg(rgba(if active {
                0x34434cf0
            } else if filled {
                0x151d23d9
            } else {
                0x202c3440
            }))
            .text_color(rgb(color))
            .when_some(drag_feedback, |el, (valid, badge, _)| {
                let tone = if valid { badge.tone } else { 0xe58c83 };
                el.bg(rgba((tone << 8) | 0x32))
                    .border_1()
                    .border_color(rgb(tone))
            })
            .on_hover(cx.listener(move |this, entered, _, cx| {
                this.build_hover(enter.clone(), *entered, cx);
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.editor.active {
                    if this.editor.selected.as_deref() != Some(key.as_str()) {
                        this.editor.reset_mod_page();
                    }
                    this.editor.selected = Some(key.clone());
                }
                let already_pinned = this.builds.pinned_mod.as_deref() == Some(key.as_str());
                this.clear_mod_preview();
                if filled && !already_pinned {
                    this.builds.pinned_mod = Some(key.clone());
                }
                cx.notify();
            }));
        if let Some(path) = self.mod_art(m, false).filter(|_| filled) {
            tile = tile.child(
                img(path)
                    .image_cache(&self.art_cache)
                    .absolute()
                    .top(px(7.))
                    .left(px(8.))
                    .w(relative(0.9))
                    .h(relative(0.72))
                    .object_fit(ObjectFit::Cover)
                    .opacity(0.92),
            );
        }
        tile = tile.child(tr(svg()
            .data(SLOT_FRAME)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .text_color(rgb(color))));
        let polarity = if filled {
            m["polarity"]
                .as_str()
                .or_else(|| self.mod_catalog(m)["polarity"].as_str())
        } else {
            slot_polarity
        };
        if let Some((valid, candidate, candidate_polarity)) = drag_feedback
            && self.editor.drag_hover_slot.as_deref() == Some(slot)
        {
            tile = tile.child(div().absolute().top(px(7.)).right(px(7.)).child(if valid {
                drain_badge(candidate, candidate_polarity, true)
            } else {
                div()
                    .bg(rgb(0x10171f))
                    .text_color(rgb(0xe58c83))
                    .text_xs()
                    .px_1()
                    .child(crate::i18n::choose("Не подходит", "Not compatible"))
            }));
        } else if filled || polarity.is_some_and(|p| !p.is_empty()) {
            tile = tile.child(
                div()
                    .absolute()
                    .top(px(7.))
                    .right(px(7.))
                    .child(drain_badge(badge, polarity, filled)),
            );
        }
        tile = tile.child(
            div()
                .relative()
                .text_center()
                .h(px(29.))
                .line_clamp(2)
                .overflow_hidden()
                .bg(rgba(0x151d23ed))
                .text_size(px(12.))
                .line_height(px(15.))
                .child(tr(if filled {
                    self.mod_name(m)
                } else {
                    slot_label(slot)
                })),
        );
        tile = tile.child(rank_marks(m, rank));
        if self.editor.active {
            let hover_slot = slot.to_owned();
            tile = tile.on_drag_move(cx.listener(
                move |this, event: &gpui::DragMoveEvent<crate::editor_ui::DragMod>, _, cx| {
                    let drag = event.drag(cx);
                    let changed_drag = this
                        .editor
                        .mod_drag
                        .as_ref()
                        .is_none_or(|old| !same_mod_drag(old, drag));
                    if changed_drag {
                        this.editor.mod_drag = Some(drag.clone());
                        this.editor.drag_hover_slot = None;
                        this.clear_mod_preview();
                    }
                    let over = event.bounds.contains(&event.event.position);
                    let changed_slot = if over {
                        if this.editor.drag_hover_slot.as_deref() != Some(hover_slot.as_str()) {
                            this.editor.drag_hover_slot = Some(hover_slot.clone());
                            true
                        } else {
                            false
                        }
                    } else if this.editor.drag_hover_slot.as_deref() == Some(hover_slot.as_str()) {
                        this.editor.drag_hover_slot = None;
                        true
                    } else {
                        false
                    };
                    if changed_drag || changed_slot {
                        cx.notify();
                    }
                },
            ));
            let target = slot.to_owned();
            tile = tile.on_drop(cx.listener(
                move |this, drag: &crate::editor_ui::DragMod, _, cx| {
                    this.editor_drop(drag, target.clone(), cx)
                },
            ));
            if filled && let Some(drag) = self.editor_drag(Some(slot.to_owned()), placed.clone()) {
                tile = tile.on_drag(drag, |drag: &crate::editor_ui::DragMod, pos, _, cx| {
                    cx.new(|_| {
                        let mut d = drag.clone();
                        d.position = pos;
                        d
                    })
                });
            }
        }
        if mode != ModPreview::Hidden && filled {
            // Neighboring preview. Passive hover has no action hitboxes even
            // if a small window forces overlap; only explicit click opens them.
            let opens_left = preview_opens_left(slot);
            let portrait = div()
                .absolute()
                .top_0()
                .when(opens_left, |el| el.left_0())
                .when(!opens_left, |el| el.left(relative(1.0)))
                .child(tr(gpui::anchored()
                    .anchor(if opens_left {
                        gpui::Anchor::TopRight
                    } else {
                        gpui::Anchor::TopLeft
                    })
                    .snap_to_window_with_margin(px(12.))
                    .child(self.mod_portrait(
                        slot,
                        placed,
                        "mod",
                        slot_polarity,
                        mode,
                        cx,
                    ))));
            tile = tile.child(tr(deferred(portrait).with_priority(3)));
        }
        tile.when(filled, |d| d.cursor_pointer())
    }
    pub(crate) fn build_mod_board(
        &self,
        category: &str,
        config: &Value,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let rows = builds::mod_rows(category, config);
        let mut grid = div().flex_1().min_w_0().flex().flex_col().gap_4().pt_1();
        for (r, row) in rows.iter().enumerate() {
            let special = row
                .first()
                .is_some_and(|s| s.starts_with("aura-") || s == "exilus" || s == "stance");
            let mut line = div().flex().gap_3().justify_center();
            for slot in row {
                let tile = self.mod_tile(
                    slot,
                    &config["slots"][slot],
                    config["formaPolarities"][slot].as_str(),
                    special,
                    r + 1 == rows.len(),
                    cx,
                );
                line = line.child(tr(if special {
                    div().w(relative(0.245)).child(tr(tile))
                } else {
                    div().flex_1().min_w_0().child(tr(tile))
                }));
            }
            grid = grid.child(tr(line));
        }
        let mut equipment = div()
            .w(px(158.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .pr_3()
            .border_r_1()
            .border_color(rgba(0x939d9d35))
            .text_color(rgb(0xd8dedc));
        if let Some(d) = &self.builds.detail {
            let b = &d.data.summary;
            equipment = equipment.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0xe7cd85))
                    .child(tr(b.item_name.to_uppercase())),
            );
            equipment = equipment.child(self.item_image(&b.item_id, 116.));
            if let Some(asset) = self.builds.assets.get(&b.item_id) {
                equipment = equipment.child(
                    div()
                        .text_size(px(10.))
                        .text_color(rgb(0x9ba8ac))
                        .child(tr("БАЗОВЫЕ ПАРАМЕТРЫ")),
                );
                for (key, name) in [
                    ("armor", "Броня"),
                    ("health", "Здоровье"),
                    ("shield", "Щиты"),
                    ("power", "Энергия"),
                    ("sprint", "Скорость"),
                    ("fireRate", "Скорострельность"),
                    ("magazineSize", "Магазин"),
                    ("reloadTime", "Перезарядка"),
                ] {
                    if let Some(v) = asset.data[key].as_f64() {
                        equipment = equipment.child(
                            div()
                                .flex()
                                .justify_between()
                                .text_size(px(11.))
                                .child(tr(name))
                                .child(tr(format!("{v:.2}")
                                    .trim_end_matches('0')
                                    .trim_end_matches('.')
                                    .to_owned())),
                        );
                    }
                }
            }
            equipment = equipment.child(div().mt_2().border_t_1().border_color(rgba(0x939d9d35)).pt_2().text_size(px(11.)).child(tr(format!("ФОРМЫ   {}",b.forma)))).child(div().text_size(px(10.)).text_color(rgb(0x9ba8ac)).child(tr("Параметры из каталога, без модов. На карточке — стоимость мода до поляризации слота.")));
        }
        let mut side = div().w(px(113.)).flex_shrink_0().flex().flex_col().gap_3();
        if let Some(arcanes) = config["arcanes"].as_array() {
            for (i, a) in arcanes.iter().enumerate().take(16) {
                let m = &a["arcane"];
                if !m.is_object() {
                    continue;
                }
                let slot = format!("arcane-{i}");
                let enter = slot.clone();
                let click = slot.clone();
                let mode = mod_preview_mode(
                    &slot,
                    self.builds.hovered_mod.as_deref(),
                    self.builds.pinned_mod.as_deref(),
                    cx.has_active_drag(),
                );
                let mut arcane = div()
                    .id(format!("build-{slot}"))
                    .tab_index(0)
                    .aria_label(self.mod_name(m))
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .p_2()
                    .border_1()
                    .border_color(rgba(0xa6bec766))
                    .cursor_pointer()
                    .text_color(rgb(0xd5e1e4))
                    .on_hover(
                        cx.listener(move |this, h, _, cx| this.build_hover(enter.clone(), *h, cx)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.builds.pinned_mod =
                            if this.builds.pinned_mod.as_deref() == Some(&click) {
                                None
                            } else {
                                Some(click.clone())
                            };
                        cx.notify();
                    }));
                if let Some(path) = self.mod_art(m, false) {
                    arcane = arcane.child(
                        img(path)
                            .image_cache(&self.art_cache)
                            .w(px(57.))
                            .h(px(57.))
                            .object_fit(ObjectFit::Contain),
                    );
                }
                arcane = arcane
                    .child(
                        div()
                            .text_center()
                            .text_size(px(10.))
                            .child(tr(self.mod_name(m))),
                    )
                    .child(tr(rank_marks(m, a["rank"].as_u64())));
                if mode != ModPreview::Hidden {
                    arcane = arcane.child(tr(deferred(
                        div().absolute().left_0().top_0().child(tr(gpui::anchored()
                            .anchor(gpui::Anchor::TopRight)
                            .snap_to_window_with_margin(px(12.))
                            .child(self.mod_portrait(&slot, a, "arcane", None, mode, cx)))),
                    )
                    .with_priority(3)));
                }
                side = side.child(tr(arcane));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(rgba(0x101920dd))
            .border_t_1()
            .border_b_1()
            .border_color(rgba(0xa6bec755))
            .child(div().text_size(px(11.)).text_color(rgb(0xcbbf9d)).child(tr(
                "УЛУЧШЕНИЯ     /     НАВЕДИ НА МОД ДЛЯ ПРОСМОТРА · КЛИК — ЗАКРЕПИТЬ",
            )))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_4()
                    .when(self.compact, |el| el.flex_col())
                    .child(tr(equipment.when(self.compact, |el| el.w_full())))
                    .child(tr(grid.when(self.compact, |el| el.w_full())))
                    .child(tr(
                        side.when(self.compact, |el| el.w_full().flex_row().flex_wrap())
                    )),
            )
            .child(div().text_size(px(10.)).text_color(rgb(t.muted)).child(tr(
                "Состав автора · добыча доступна в раскрытой карточке мода",
            )))
    }
}

// Source artwork IDs are taken from the local WFCD catalogue, not fabricated.
pub(crate) fn shard_icon_id(color: &str, tau: bool) -> Option<String> {
    let kind = match color.to_ascii_lowercase().as_str() {
        "crimson" | "red" => "Amar",
        "azure" | "blue" => "Boreal",
        "amber" | "yellow" => "Nira",
        "violet" | "purple" => "Violet",
        "topaz" | "orange" => "Orange",
        "emerald" | "green" => "Green",
        _ => return None,
    };
    Some(format!(
        "/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystal{kind}{}",
        if tau { "Mythic" } else { "" }
    ))
}
pub(crate) fn shard_color(color: &str) -> u32 {
    match color.to_ascii_lowercase().as_str() {
        "crimson" | "red" => 0xda6671,
        "azure" | "blue" => 0x62b5db,
        "amber" | "yellow" => 0xe7bd66,
        "violet" | "purple" => 0xb58ad6,
        "topaz" | "orange" => 0xe89c63,
        "emerald" | "green" => 0x6bbd93,
        _ => 0x86939d,
    }
}
fn shard_title(color: &str) -> &str {
    let (ru, en) = match color.to_ascii_lowercase().as_str() {
        "crimson" | "red" => ("Багровый", "Crimson"),
        "azure" | "blue" => ("Лазурный", "Azure"),
        "amber" | "yellow" => ("Янтарный", "Amber"),
        "violet" | "purple" => ("Фиолетовый", "Violet"),
        "topaz" | "orange" => ("Топазовый", "Topaz"),
        "emerald" | "green" => ("Изумрудный", "Emerald"),
        _ => return color,
    };
    crate::i18n::choose(ru, en)
}
pub(crate) fn ability_title(label: &str) -> String {
    crate::helminth_ui::title(label)
}
pub(crate) fn ability_image(label: &str) -> Option<&'static str> {
    crate::helminth_ui::image(label)
}
impl Nexus {
    pub(crate) fn shard_visual(&self, shard: &Value, i: usize, size: f32) -> Div {
        let t = THEMES[self.theme];
        let color = shard["color"].as_str().unwrap_or("");
        let tau = shard["tauforged"].as_bool().unwrap_or(false);
        let effect =
            nexus_domain::editor_upgrades::shard_bonus_label(shard, crate::i18n::is_english())
                .or_else(|| shard["stat"].as_str().map(str::to_owned))
                .unwrap_or_else(|| {
                    crate::i18n::choose("Бонус не указан", "Bonus unavailable").into()
                });
        let mut card = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .min_w_0()
            .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} {}",
                crate::i18n::choose("Слот", "Slot"),
                i + 1
            )));
        if shard.is_null() || color.is_empty() {
            return card
                .child(
                    div()
                        .size(px(size))
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(rgba((t.foreground << 8) | 0x22))
                        .rounded(px(8.))
                        .text_color(rgb(t.muted))
                        .child("◇"),
                )
                .child(crate::i18n::choose("Пусто", "Empty"));
        }
        let visual = if let Some(id) = shard_icon_id(color, tau) {
            self.item_image(&id, size)
        } else {
            div()
                .size(px(size))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(shard_color(color)))
                .child("◇")
        };
        card = card
            .child(visual)
            .child(
                div()
                    .text_color(rgb(shard_color(color)))
                    .text_center()
                    .child(shard_title(color).to_owned()),
            )
            .child(div().text_xs().text_center().child(tr(effect)));
        card = card.child(
            div()
                .text_xs()
                .text_center()
                .text_color(rgb(if tau { t.accent } else { t.muted }))
                .child(match shard["tauforged"].as_bool() {
                    Some(true) => crate::i18n::choose("Тау-кованый", "Tauforged"),
                    Some(false) => crate::i18n::choose("Обычный", "Normal"),
                    None => crate::i18n::choose("Тип не указан", "Quality not specified"),
                }),
        );
        card
    }
    pub(crate) fn ability_icon(&self, label: &str, size: f32) -> Div {
        if let Some(filename) = ability_image(label) {
            self.item_image(&format!("ability:{filename}"), size)
        } else {
            let t = THEMES[self.theme];
            div()
                .size(px(size))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .bg(rgba(t.surface))
                .text_color(rgb(t.muted))
                .child("◇")
        }
    }
    pub(crate) fn shard_source_button(
        &self,
        color: &str,
        tau: bool,
        identity: String,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(id) = shard_icon_id(color, tau) else {
            return div();
        };
        let t = THEMES[self.theme];
        div().child(
            button(t, false)
                .id(identity)
                .text_xs()
                .text_center()
                .px_1()
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_full_item(id.clone(), cx);
                    this.core.detail_tab = 1;
                    cx.notify();
                })),
        )
    }

    pub(crate) fn community_shards(&self, shards: &[Value], cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut row = div().flex().flex_wrap().gap_2();
        for (i, s) in shards.iter().enumerate().take(16) {
            let color = s["color"].as_str().unwrap_or("");
            let tau = s["tauforged"].as_bool().unwrap_or(false);
            row = row.child(
                crate::design_ui::panel(t)
                    .w(px(140.))
                    .p_2()
                    .gap_2()
                    .border_color(rgba((shard_color(color) << 8) | 0x66))
                    .child(self.shard_visual(s, i, 68.))
                    .child(self.shard_source_button(
                        color,
                        tau,
                        format!("community-shard-source-{i}"),
                        crate::i18n::choose("Где добыть →", "Where to get →"),
                        cx,
                    ))
                    .id(format!("community-shard-card-{i}"))
                    .when_some(shard_icon_id(color, tau), |card, id| {
                        card.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_full_item(id.clone(), cx);
                                this.core.detail_tab = 1;
                                cx.notify();
                            }))
                    }),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .child(crate::i18n::choose("Осколки Архонта", "Archon Shards")),
            )
            .child(row)
    }
    pub(crate) fn community_helminth(&self, abilities: &serde_json::Map<String, Value>) -> Div {
        let t = THEMES[self.theme];
        let mut row = div().flex().flex_col().gap_2();
        for (slot, a) in abilities.iter().take(8) {
            let name = crate::helminth_ui::community_key(a);
            let mut info = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(format!("{} {slot}", crate::i18n::choose("Слот", "Slot"))),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(rgb(t.accent))
                        .child(ability_title(name)),
                )
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{}: {}",
                    crate::i18n::choose("Источник", "Source"),
                    crate::helminth_ui::source(name, a["source"].as_str().unwrap_or("—"))
                )));
            let desc = a["description"].as_str().filter(|s| !s.is_empty());
            if !crate::i18n::is_english() {
                if let Some(summary) = crate::helminth_ui::overview(name) {
                    info = info.child(div().text_xs().child(summary));
                } else if let Some(desc) = desc {
                    info = info.child(div().text_xs().child(format!(
                        "Описание источника (EN): {}",
                        super::builds_ui::clean(desc)
                    )));
                }
            } else if let Some(desc) = desc {
                info = info.child(div().text_xs().child(super::builds_ui::clean(desc)));
            }
            for stat in a["stats"].as_array().into_iter().flatten().take(12) {
                if let Some(label) = stat["label"].as_str() {
                    let mut line =
                        crate::helminth_ui::community_stat_label(&super::builds_ui::clean(label));
                    for (i, v) in stat["values"].as_array().into_iter().flatten().enumerate() {
                        line = line.replace(
                            &format!("|val{}|", i + 1),
                            &v.as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.to_string()),
                        );
                    }
                    info = info.child(div().text_xs().child(line));
                }
            }
            row = row.child(
                crate::design_ui::panel(t)
                    .p_3()
                    .flex_row()
                    .items_start()
                    .gap_3()
                    .child(self.ability_icon(name, 64.))
                    .child(info),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .child(crate::i18n::choose("Гельминт", "Helminth")),
            )
            .child(row)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_catalog_art_resolves_game_asset() {
        assert_eq!(
            ability_image("Xata's Whisper"),
            Some("BrokenFrameVoidRot.png")
        );
        assert_eq!(
            shard_icon_id("crimson", true).as_deref(),
            Some("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalAmarMythic")
        );
        assert_eq!(ability_image("Unknown ability"), None);
    }
    #[test]
    fn exact_rank_translation_never_replaces_stale_source_values() {
        let id = "/Lotus/Upgrades/Mods/Warframe/AvatarHealthMaxMod";
        let source = serde_json::json!({"uniqueName":id,"levelStats":[{"stats":["+9% Health"]},{"stats":["+18% Health"]},{"stats":["+27% Health"]},{"stats":["+36% Health"]},{"stats":["+45% Health"]}]});
        let mut catalog = source.clone();
        catalog["_ru"]["levelStats"] = serde_json::json!([{"stats":["+9% к здоровью"]},{"stats":["+18% к здоровью"]},{"stats":["+27% к здоровью"]},{"stats":["+36% к здоровью"]},{"stats":["+45% к здоровью"]}]);
        assert_eq!(
            localized_effects(&source, &catalog, 4, false),
            (vec!["+45% к здоровью".to_owned()], false)
        );
        assert_eq!(
            localized_effects(&source, &catalog, 4, true),
            (vec!["+45% Health".to_owned()], false)
        );
        let mut stale = source.clone();
        stale["levelStats"][4]["stats"][0] = "+48% Health".into();
        assert_eq!(
            localized_effects(&stale, &catalog, 4, false),
            (vec!["+48% Health".to_owned()], true)
        );
        let mut mismatched = catalog.clone();
        mismatched["_ru"]["levelStats"][4]["stats"][0] = "+55% к здоровью".into();
        assert_eq!(
            localized_effects(&source, &mismatched, 4, false),
            (vec!["+45% Health".to_owned()], true)
        );
        let mut other = catalog.clone();
        other["uniqueName"] = "/other".into();
        assert_eq!(
            localized_effects(&source, &other, 4, false),
            (vec!["+45% Health".to_owned()], true)
        );
        assert_eq!(
            localized_effects(&source, &catalog, 9, false),
            (vec![], false)
        );
    }
    #[test]
    fn localized_effect_can_reorder_duration_and_radius_but_not_change_values() {
        assert_eq!(
            numbers_in_effect("Blind enemies within 8m for 4s"),
            numbers_in_effect("Ослепляет врагов на 4 с в радиусе 8 м")
        );
        assert_ne!(
            numbers_in_effect("Blind enemies within 8m for 4s"),
            numbers_in_effect("Ослепляет врагов на 4 с в радиусе 10 м")
        );
    }
    #[test]
    fn authored_riven_effects_are_not_generic_catalog_translations() {
        let source = serde_json::json!({"uniqueName":"/riven","type":"Riven","fusionLimit":8,"rivenStats":{"checkedAgainstRanges":true,"positives":[{"stat":"Fire Rate","value":80.6},{"stat":"Blast Damage","value":101.5}],"negatives":[{"stat":"Weapon Recoil","value":-88.8}]}});
        let catalog = serde_json::json!({"uniqueName":"/riven","levelStats":[{"stats":["Generic rolled stats"]}],"_ru":{"levelStats":[{"stats":["Случайные свойства"]}]}});
        let expected = vec![
            "+80.6% Fire Rate".to_owned(),
            "+101.5% Blast Damage".to_owned(),
            "-88.8% Weapon Recoil".to_owned(),
        ];
        assert_eq!(
            localized_effects(&source, &catalog, 8, false),
            (expected.clone(), true)
        );
        assert_eq!(
            localized_effects(&source, &catalog, 8, true),
            (expected, false)
        );
        assert_eq!(
            localized_effects(&source, &catalog, 0, false),
            (vec![], false)
        );
    }
    #[test]
    fn game_drain_badge_distinguishes_discount_penalty_bonus_and_unknown() {
        let placed = serde_json::json!({"mod":{"baseDrain":6,"polarity":"madurai"},"rank":6});
        let matching = mod_drain_badge(&placed, "normal-0", Some("madurai"), 0xaaaaaa);
        assert_eq!(matching.value, Some(6));
        assert_eq!(matching.base, Some(12));
        assert_eq!(matching.tone, 0x9bd871);
        let mismatch = mod_drain_badge(&placed, "normal-0", Some("vazarin"), 0xaaaaaa);
        assert_eq!(mismatch.value, Some(15));
        assert_eq!(mismatch.tone, 0xe58c83);
        let bonus = mod_drain_badge(&placed, "aura-0", Some("madurai"), 0xaaaaaa);
        assert_eq!(drain_value(bonus), "+24");
        assert_eq!(bonus.tone, 0x9bd871);
        let unknown = mod_drain_badge(&placed, "normal-0", None, 0xaaaaaa);
        assert_eq!(unknown.value, Some(12));
        assert_eq!(unknown.tone, 0xaaaaaa);
        let missing = serde_json::json!({"mod":{"baseDrain":6,"polarity":"madurai"}});
        assert_eq!(
            drain_value(mod_drain_badge(
                &missing,
                "normal-0",
                Some("madurai"),
                0xaaaaaa
            )),
            "—"
        );
    }
    #[test]
    fn hovering_never_enables_source_and_pinning_has_priority() {
        let hover = mod_preview_mode("normal-0", Some("normal-0"), None, false);
        assert_eq!(hover, ModPreview::Hover);
        assert!(!source_click_allowed(hover, 1));
        let pinned = mod_preview_mode("normal-0", Some("normal-1"), Some("normal-0"), false);
        assert_eq!(pinned, ModPreview::Pinned);
        assert!(source_click_allowed(pinned, 1));
        assert!(!source_click_allowed(pinned, 2));
        assert_eq!(
            mod_preview_mode("normal-1", Some("normal-1"), Some("normal-0"), false),
            ModPreview::Hidden
        );
        assert_eq!(
            mod_preview_mode("normal-0", Some("normal-0"), Some("normal-0"), true),
            ModPreview::Hidden
        );
        for slot in ["normal-0", "normal-1", "normal-4", "normal-5"] {
            assert!(!preview_opens_left(slot));
        }
        for slot in [
            "normal-2", "normal-3", "normal-6", "normal-7", "aura-0", "exilus", "arcane-0",
        ] {
            assert!(preview_opens_left(slot));
        }
    }
    #[test]
    fn legacy_fixture_uses_catalog_polarity_and_matches_capacity() {
        let item = nexus_domain::catalog::CatalogItem {
            id: "/Lotus/Powersuits/Excalibur/Excalibur".into(),
            name: "Excalibur".into(),
            name_ru: "Эксалибур".into(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: serde_json::json!({"polarities":["vazarin","madurai"]}),
        };
        let placed = serde_json::json!({"mod":{"uniqueName":"/Lotus/Upgrades/Mods/Warframe/AvatarHealthMaxMod","name":"Vitality",
            "polarity":"vazarin","baseDrain":2,"fusionLimit":10,"compatName":"WARFRAME"},"rank":4});
        let mut cfg = nexus_domain::editor::new_config(&item);
        cfg["formaPolarities"] = serde_json::json!({"normal-0":"madurai"});
        cfg["slots"]["normal-1"] = placed.clone();
        let fallback = editor_slot_polarity(&item, &cfg, "normal-1");
        assert_eq!(fallback, "madurai");
        let cost = nexus_domain::editor::capacity(&item, &cfg).costs["normal-1"];
        let badge = mod_drain_badge(&placed, "normal-1", Some(fallback), 0xaaaaaa);
        assert_eq!(cost, 8);
        assert_eq!(badge.value, Some(cost));
        assert!(badge.effective_known);
        assert_eq!(drain_value(badge), "8");
        cfg["formaPolarities"]["normal-1"] = "unrecognized-export".into();
        let unknown = editor_slot_polarity(&item, &cfg, "normal-1");
        let estimated = nexus_domain::editor::capacity(&item, &cfg).costs["normal-1"];
        let badge = mod_drain_badge(&placed, "normal-1", Some(unknown), 0xaaaaaa);
        assert_eq!(badge.value, Some(estimated));
        assert!(badge.estimated);
        assert!(!badge.effective_known);
        assert_eq!(drain_value(badge), "≈8");
        assert!(
            editor_slot_drain_label(&placed, "normal-1", unknown, Some(estimated)).contains("≈8")
        );
        let base = mod_drain_badge(&placed, "normal-1", None, 0xaaaaaa);
        assert_eq!(base.value, Some(6));
        assert!(!base.estimated);
        assert!(!base.effective_known);
        assert!(drain_value(base).contains("6") && drain_value(base) != "6");
    }
}
