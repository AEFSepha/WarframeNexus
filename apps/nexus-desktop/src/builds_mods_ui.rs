use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{
    Animation, AnimationExt, Context, Div, ObjectFit, deferred, div, img, prelude::*, px, relative,
    rgb, rgba, svg,
};
use nexus_domain::builds;
use nexus_glass::THEMES;
use serde_json::Value;
use std::time::Duration;

// Original vector frames, drawn in code from the visual structure of the upgrade
// screen. Reference screenshots are not bundled as application artwork.
const FRAME: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 340" preserveAspectRatio="none"><g fill="none" stroke="white"><path stroke-width="2" d="M17 3H78L85 7H135L142 3H203L217 17V306L207 316H153L145 324H123L118 337H102L97 324H75L67 316H13L3 306V17Z"/><path opacity=".55" d="M19 8H74L83 12H137L146 8H201L212 19V302L203 311H151L143 319H77L69 311H17L8 302V19Z"/><path stroke-width="3" d="M4 48V19L18 5H48M172 5H202L216 19V48M4 267V303L15 314H61M159 314H205L216 303V267"/><path d="M13 18L25 14L20 30L12 36M207 18L195 14L200 30L208 36M9 273L17 282L14 301L33 307M211 273L203 282L206 301L187 307M85 324L93 329H99M135 324L127 329H121M101 328L110 323L119 328L110 334Z"/></g></svg>"#;
const SLOT_FRAME: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 110" preserveAspectRatio="none"><g fill="none" stroke="white"><path stroke-width="2" d="M15 3H77L83 6H137L143 3H205L217 15V91L204 103H152L146 107H74L68 103H16L3 91V15Z"/><path opacity=".45" d="M18 7H73L82 10H138L147 7H201L212 18V87L201 98H150L144 102H76L70 98H20L8 87V18Z"/><path stroke-width="3" d="M4 32V16L17 4H45M175 4H204L216 16V32M4 73V90L16 102H58M162 102H204L216 90V73"/><path d="M12 17L25 11L19 28M208 17L195 11L201 28M82 104L94 108M138 104L126 108"/></g></svg>"#;
fn label(slot: &str) -> String {
    match slot {
        "exilus" => "ЭКСИЛУС".into(),
        "stance" => "СТОЙКА".into(),
        _ if slot.starts_with("aura-") => "АУРА".into(),
        _ => slot
            .strip_prefix("normal-")
            .and_then(|n| n.parse::<u32>().ok())
            .map(|n| format!("СЛОТ {}", n + 1))
            .unwrap_or_else(|| "МИСТИФИКАТОР".into()),
    }
}
fn rarity(m: &Value) -> u32 {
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
/// Use the actual WFCD rank translation only when it describes the same rank stats.
/// Public builds may retain snapshots from an older patch; do not silently replace their values.
fn localized_effects(
    source: &Value,
    catalog: &Value,
    rank: usize,
    english: bool,
) -> (Vec<String>, bool) {
    let source_lines = rank_stats(source, rank);
    let known_lines = rank_stats(catalog, rank);
    let original = if source_lines.is_empty() {
        known_lines
    } else {
        source_lines
    };
    if english || original.is_empty() {
        return (original, false);
    }
    for candidate in [source, catalog] {
        let candidate_lines = rank_stats(candidate, rank);
        let translated = rank_stats(&candidate["_ru"], rank);
        if !candidate_lines.is_empty()
            && candidate_lines == original
            && translated.len() == original.len()
            && translated.iter().all(|line| !line.trim().is_empty())
        {
            return (translated, false);
        }
    }
    (original, true)
}
fn rank_marks(m: &Value, rank: u64) -> Div {
    let mut dots = div().flex().justify_center().gap(px(3.)).h(px(6.));
    for i in 0..m["fusionLimit"].as_u64().unwrap_or(rank).min(20) {
        dots = dots.child(div().w(px(5.)).h(px(3.)).bg(rgba(if i < rank {
            0x9de6faff
        } else {
            0x62768465
        })));
    }
    dots
}
impl Nexus {
    fn mod_catalog<'a>(&'a self, m: &'a Value) -> &'a Value {
        let Some(id) = m["uniqueName"].as_str() else {
            return m;
        };
        self.builds
            .assets
            .get(id)
            .map(|a| &a.data)
            .or_else(|| {
                self.editor
                    .mods
                    .iter()
                    .chain(self.editor.arcanes.iter())
                    .find(|a| a.id == id)
                    .map(|a| &a.data)
            })
            .unwrap_or(m)
    }
    fn mod_name(&self, m: &Value) -> String {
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
    fn mod_art(&self, m: &Value) -> Option<std::path::PathBuf> {
        let id = m["uniqueName"].as_str()?;
        self.builds
            .assets
            .get(id)
            .and_then(|a| a.path.clone())
            .or_else(|| self.core.thumbnails.get(id).cloned())
    }
    fn build_hover(&mut self, slot: String, entered: bool, cx: &mut Context<Self>) {
        self.builds.hover_epoch = self.builds.hover_epoch.wrapping_add(1);
        if entered {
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
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let t = THEMES[self.theme];
        let m = &placed[kind];
        let color = rarity(m);
        let rank = placed["rank"].as_u64().unwrap_or(0);
        let key = slot.to_owned();
        let click = key.clone();
        let mut card =
            div()
                .id(format!("portrait-{slot}"))
                .relative()
                .w(px(248.))
                .h(px(392.))
                .px_3()
                .pt_3()
                .pb_6()
                .gap_1()
                .flex()
                .flex_col()
                .bg(rgba(0x10171ffb))
                .text_color(rgb(0xeee9dc))
                .shadow_xl()
                .occlude()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.builds.pinned_mod = if this.builds.pinned_mod.as_deref() == Some(&click) {
                        None
                    } else {
                        Some(click.clone())
                    };
                    cx.notify();
                }))
                .on_hover(cx.listener(move |this, entered, _, cx| {
                    this.build_hover(key.clone(), *entered, cx)
                }))
                .child(tr(svg()
                    .data(FRAME)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .text_color(rgb(color))));
        let drain = m["baseDrain"].as_i64().map(|n| n.unsigned_abs() + rank);
        let polarity = m["polarity"]
            .as_str()
            .or_else(|| self.mod_catalog(m)["polarity"].as_str());
        card = card.child(
            div()
                .flex()
                .justify_between()
                .px_1()
                .text_size(px(11.))
                .text_color(rgb(color))
                .child(tr(if self.builds.pinned_mod.as_deref() == Some(slot) {
                    "ЗАКРЕПЛЕНО".into()
                } else {
                    label(slot)
                }))
                .when(kind == "mod", |row| {
                    row.items_center().child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(crate::polarity_ui::name(polarity))
                            .child(tr(drain
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "—".into())))
                            .child(crate::polarity_ui::icon(polarity, color, 18.)),
                    )
                }),
        );
        if let Some(path) = self.mod_art(m) {
            card = card.child(
                img(path)
                    .w_full()
                    .h(px(124.))
                    .flex_shrink_0()
                    .object_fit(ObjectFit::Cover),
            );
        } else {
            card = card.child(
                div()
                    .h(px(124.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_3xl()
                    .text_color(rgb(color))
                    .child(tr("◇")),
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
        let mut stats = div()
            .id(format!("portrait-effects-{slot}"))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .text_center()
            .text_size(px(12.))
            .line_height(px(16.));
        let (lines, untranslated) = localized_effects(
            m,
            self.mod_catalog(m),
            rank as usize,
            crate::i18n::is_english(),
        );
        if lines.is_empty() {
            stats = stats.child(tr("Эффекты ранга не переданы источником"));
        }
        if untranslated {
            stats = stats.child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(0xb9c5cb))
                    .child("Перевод недоступен · эффект из источника"),
            );
        }
        for line in lines {
            stats = stats.child(div().child(tr(line)));
        }
        card = card
            .child(stats)
            .child(
                div()
                    .text_center()
                    .text_size(px(10.))
                    .flex_shrink_0()
                    .text_color(rgb(0xb9c5cb))
                    .child(tr(format!(
                        "{} · РАНГ {rank}/{}",
                        m["compatName"].as_str().unwrap_or("МОД"),
                        m["fusionLimit"]
                            .as_u64()
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".into())
                    ))),
            )
            .child(tr(rank_marks(m, rank)));
        if let Some(id) = m["uniqueName"]
            .as_str()
            .filter(|id| id.starts_with("/Lotus/") && id.len() <= 1024)
        {
            let id = id.to_owned();
            card = card.child(
                button(t, false)
                    .id(format!("acquire-{slot}"))
                    .mt_1()
                    .w_full()
                    .flex_shrink_0()
                    .text_center()
                    .text_size(px(11.))
                    .child(if kind == "arcane" {
                        crate::i18n::choose(
                            "Где добыть мистификатор →",
                            "Where to get this arcane →",
                        )
                    } else {
                        crate::i18n::choose("Где добыть мод →", "Where to get this mod →")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_full_item(id.clone(), cx)
                    })),
            );
        }
        card
    }
    pub(crate) fn mod_tile(
        &self,
        slot: &str,
        placed: &Value,
        slot_polarity: Option<&str>,
        small: bool,
        bottom: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let m = &placed["mod"];
        let filled = m.is_object();
        let color = if filled { rarity(m) } else { 0x66767d };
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
        let rank = placed["rank"].as_u64().unwrap_or(0);
        let mut tile = div()
            .id(format!("mod-slot-{slot}"))
            .relative()
            .h(px(if small { 84. } else { 106. }))
            .flex()
            .flex_col()
            .justify_end()
            .px_3()
            .pb_2()
            .bg(rgba(if active { 0x34434cf0 } else { 0x151d23d9 }))
            .text_color(rgb(color))
            .on_hover(cx.listener(move |this, entered, _, cx| {
                this.build_hover(enter.clone(), *entered, cx);
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.editor.active {
                    this.editor.selected = Some(key.clone());
                    cx.notify();
                    return;
                }
                this.builds.pinned_mod = if this.builds.pinned_mod.as_deref() == Some(&key) {
                    None
                } else {
                    Some(key.clone())
                };
                cx.notify();
            }));
        if let Some(path) = self.mod_art(m).filter(|_| filled) {
            tile = tile.child(
                img(path)
                    .absolute()
                    .top(px(7.))
                    .left(px(8.))
                    .w(relative(0.9))
                    .h(px(if small { 50. } else { 70. }))
                    .object_fit(ObjectFit::Cover)
                    .opacity(0.4),
            );
        }
        tile = tile.child(tr(svg()
            .data(SLOT_FRAME)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .text_color(rgb(color))));
        let drain = m["baseDrain"].as_i64().map(|n| n.unsigned_abs() + rank);
        let polarity = if filled {
            m["polarity"]
                .as_str()
                .or_else(|| self.mod_catalog(m)["polarity"].as_str())
        } else {
            slot_polarity
        };
        if filled || polarity.is_some_and(|p| !p.is_empty()) {
            tile = tile.child(
                div()
                    .absolute()
                    .top(px(8.))
                    .right(px(10.))
                    .px_1()
                    .bg(rgba(0x0b121ce8))
                    .text_size(px(11.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(filled, |row| {
                        row.child(tr(drain
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "—".into())))
                    })
                    .child(crate::polarity_ui::icon(polarity, color, 16.)),
            );
        }
        tile = tile.child(
            div()
                .relative()
                .text_center()
                .h(px(32.))
                .overflow_hidden()
                .text_size(px(12.))
                .line_height(px(15.))
                .child(tr(if filled {
                    self.mod_name(m)
                } else {
                    label(slot)
                })),
        );
        tile = tile.child(tr(rank_marks(m, rank)));
        if self.editor.active {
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
        let portrait_active = if self.editor.active {
            self.builds.hovered_mod.as_deref() == Some(slot)
        } else {
            active
        };
        if portrait_active && filled {
            let portrait = div()
                .absolute()
                .left_0()
                .top(px(if bottom { 106. } else { 0. }))
                .child(tr(gpui::anchored()
                    .anchor(if bottom {
                        gpui::Anchor::BottomLeft
                    } else {
                        gpui::Anchor::TopLeft
                    })
                    .snap_to_window_with_margin(px(12.))
                    .child(
                        self.mod_portrait(slot, placed, "mod", cx).with_animation(
                            format!("reveal-{slot}-{}", self.builds.variant),
                            Animation::new(Duration::from_millis(if self.performance {
                                1
                            } else {
                                160
                            }))
                            .with_easing(gpui::ease_out_quint()),
                            |d, p| d.opacity(p),
                        ),
                    )));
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
            if let Some(asset) = self.builds.assets.get(&b.item_id) {
                if let Some(path) = &asset.path {
                    equipment = equipment.child(
                        img(path.clone())
                            .w_full()
                            .h(px(115.))
                            .object_fit(ObjectFit::Contain),
                    );
                }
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
                let active = self
                    .builds
                    .hovered_mod
                    .as_deref()
                    .or(self.builds.pinned_mod.as_deref())
                    == Some(&slot);
                let mut arcane = div()
                    .id(format!("build-{slot}"))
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
                if let Some(path) = self.mod_art(m) {
                    arcane = arcane.child(
                        img(path)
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
                    .child(tr(rank_marks(m, a["rank"].as_u64().unwrap_or(0))));
                if active {
                    arcane = arcane.child(tr(deferred(
                        div().absolute().right_0().top_0().child(tr(gpui::anchored()
                            .anchor(gpui::Anchor::TopRight)
                            .snap_to_window_with_margin(px(12.))
                            .child(self.mod_portrait(&slot, a, "arcane", cx)))),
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
        let effect = nexus_domain::editor_upgrades::EFFECTS
            .iter()
            .find(|(c, id, _)| *c == color && shard["effect"] == *id)
            .map(|(_, _, title)| crate::i18n::label(title))
            .or_else(|| shard["stat"].as_str())
            .unwrap_or(crate::i18n::choose("Бонус не указан", "Bonus unavailable"));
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
            .child(div().text_xs().text_center().child(tr(effect.to_owned())));
        if tau {
            card = card.child(
                div()
                    .text_xs()
                    .text_center()
                    .text_color(rgb(t.accent))
                    .child(crate::i18n::choose("Тау-кованый ×1,5", "Tauforged ×1.5")),
            );
        }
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
        let source = serde_json::json!({"levelStats":[{"stats":["+10% Damage"]}]});
        let catalog = serde_json::json!({"levelStats":[{"stats":["+10% Damage"]}],"_ru":{"levelStats":[{"stats":["+10% урона"]}]}});
        assert_eq!(
            localized_effects(&source, &catalog, 0, false),
            (vec!["+10% урона".to_owned()], false)
        );
        let stale = serde_json::json!({"levelStats":[{"stats":["+12% Damage"]}]});
        assert_eq!(
            localized_effects(&stale, &catalog, 0, false),
            (vec!["+12% Damage".to_owned()], true)
        );
        assert_eq!(
            localized_effects(&source, &catalog, 0, true),
            (vec!["+10% Damage".to_owned()], false)
        );
    }
}
