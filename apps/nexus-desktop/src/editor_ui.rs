mod build_comparison_ui;
use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{Context, Div, Pixels, Point, Render, Window, div, prelude::*, px, rgb};
use nexus_data_sync::{
    Command,
    editor::{EditorCommand, EditorEvent},
};
use nexus_domain::{
    builds,
    catalog::CatalogItem,
    editor::{self, Draft},
};
use nexus_glass::THEMES;
use serde_json::{Value, json};
#[derive(Default)]
pub struct EditorState {
    pub items: Vec<CatalogItem>,
    pub item_generation: u64,
    pub item_error: Option<String>,
    pub item_loading: bool,
    pub item_scroll: gpui::ScrollHandle,
    pub item_category: String,
    pub focus_filter: Option<&'static str>,
    pub delete_confirm: Option<String>,
    pub deleting: Option<String>,
    pub library_offset: Point<Pixels>,
    pub requested_images: std::collections::BTreeSet<String>,
    pub pending_open: Option<(String, Option<Value>, Option<Draft>)>,
    pub active: bool,
    pub library: bool,
    pub draft: Option<Draft>,
    pub mods: Vec<CatalogItem>,
    pub arcanes: Vec<CatalogItem>,
    pub arcane_query: String,
    pub helminth_query: String,
    pub boost_panel: u8,
    pub shard_slot: usize,
    pub shard_color: usize,
    pub arcane_target: (bool, usize),
    pub riven_form: Option<crate::editor_boosts_ui::RivenForm>,
    pub saved: Vec<Draft>,
    pub saved_loaded: bool,
    pub(crate) compare_selection: nexus_domain::editor_comparison::Selection,
    pub(crate) compare_open: bool,
    pub(crate) compare_differences: bool,
    pub(crate) compare_scroll: gpui::ScrollHandle,
    pub(crate) compare_error: Option<nexus_domain::editor_comparison::AddError>,
    pub saved_tags: std::collections::BTreeMap<String, std::collections::BTreeSet<&'static str>>,
    pub index: usize,
    pub generation: u64,
    pub epoch: u64,
    pub loading: bool,
    pub saving: bool,
    pub dirty: bool,
    pub selected: Option<String>,
    pub query: String,
    pub error: Option<String>,
    pub notice: String,
    pub pending: Option<Draft>,
    pub source: Option<Value>,
    pub undo: Vec<Value>,
    pub redo: Vec<Value>,
}
#[derive(Clone)]
pub struct DragMod {
    pub source: Option<String>,
    pub placed: Value,
    pub draft_id: String,
    pub index: usize,
    pub epoch: u64,
    pub name: String,
    pub position: Point<Pixels>,
}
impl Render for DragMod {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.position.x).pt(self.position.y).child(
            div()
                .w(px(180.))
                .p_3()
                .bg(rgb(0x243444))
                .border_1()
                .border_color(rgb(0xe7cd85))
                .text_color(rgb(0xe7cd85))
                .child(tr(self.name.clone())),
        )
    }
}
fn purpose_label(key: &str) -> &'static str {
    let (ru, en) = match key {
        "damage" => ("Урон", "Damage"),
        "defense" => ("Выживаемость", "Survivability"),
        "energy" => ("Энергия", "Energy"),
        "strength" => ("Сила", "Strength"),
        "duration" => ("Длительность", "Duration"),
        "range" => ("Радиус", "Range"),
        "balanced" => ("Несколько направлений", "Multi-focus"),
        _ => ("Без выраженного уклона", "No pronounced focus"),
    };
    crate::i18n::choose(ru, en)
}
fn config_tags(d: &Draft) -> std::collections::BTreeSet<&'static str> {
    d.configs
        .iter()
        .flat_map(|c| editor::focus_tags(&d.item, c))
        .collect()
}
fn delta_color(name: &str, delta: f64, muted: u32) -> u32 {
    if !delta.is_finite() || delta.abs() < 0.0001 {
        return muted;
    }
    let lower_better = matches!(name, "Перезарядка" | "Бонус отдачи");
    if (delta > 0.) != lower_better {
        0x8bc49a
    } else {
        0xee8877
    }
}
impl Nexus {
    fn editor_send(&mut self, c: EditorCommand, cx: &mut Context<Self>) {
        if self.core.commands.send(Command::Editor(c)).is_err() {
            self.editor.error = Some("Сервис редактора недоступен".into());
            self.editor.loading = false;
            self.editor.saving = false;
            self.editor.deleting = None;
        }
        cx.notify();
    }
    pub(crate) fn editor_search_items(&mut self, query: String, cx: &mut Context<Self>) {
        self.editor.library_offset = Point::default();
        if self.section == 8 && !self.editor.active {
            self.section_scroll[8].set_offset(Point::default());
        }
        // Invalidate any previous query, including results arriving after clearing search.
        self.editor.item_generation += 1;
        self.editor.items.clear();
        self.editor.item_error = None;
        self.editor.item_scroll.set_offset(Point::default());
        let active = !query.trim().is_empty() || !self.editor.item_category.is_empty();
        self.editor.item_loading = active;
        if active
            && self
                .core
                .commands
                .send(Command::Editor(EditorCommand::Items {
                    generation: self.editor.item_generation,
                    category: self.editor.item_category.clone(),
                    query,
                }))
                .is_err()
        {
            self.editor.item_error = Some("Сервис редактора недоступен".into());
            self.editor.item_loading = false;
        }
        cx.notify();
    }
    pub(crate) fn editor_library(&mut self, cx: &mut Context<Self>) {
        if self.section != 8 || self.editor.active {
            self.remember_navigation();
        }
        self.leave_full();
        if self.section != 8 {
            self.section = 8;
            self.transition += 1;
        }
        self.section_scroll[8].set_offset(self.editor.library_offset);
        self.editor.error = None;
        if self.editor.dirty {
            self.editor_save(cx);
        }
        self.editor.active = false;
        self.editor.library = true;
        self.load_saved_builds(cx);
    }
    /// Request the recency-ordered local collection without navigating or changing an open draft.
    pub(crate) fn load_saved_builds(&mut self, cx: &mut Context<Self>) {
        self.editor_send(
            EditorCommand::List {
                generation: self.editor.generation,
            },
            cx,
        );
    }
    pub(crate) fn editor_open(
        &mut self,
        id: String,
        copy: Option<Value>,
        pending: Option<Draft>,
        cx: &mut Context<Self>,
    ) {
        if self.editor.deleting.is_some() {
            return;
        }
        if self.editor.dirty || self.editor.saving {
            self.editor.pending_open = Some((id, copy, pending));
            self.editor_save(cx);
            return;
        }
        if self.navigation.editor_replay {
            self.navigation.editor_replay = false;
        } else {
            self.remember_navigation();
        }
        if self.section == 8 && !self.editor.active {
            self.editor.library_offset = self.section_scroll[8].offset();
        }
        self.leave_full();
        self.section = 8;
        self.transition += 1;
        self.editor.active = true;
        self.editor.library = false;
        self.editor.loading = true;
        self.editor.error = None;
        self.editor.generation += 1;
        self.editor.riven_form = None;
        self.editor.boost_panel = 0;
        self.editor.arcane_target = (false, 0);
        self.editor.arcane_query.clear();
        self.editor_arcane_query
            .update(cx, |i, cx| i.set_text(String::new(), cx));
        self.editor.requested_images.clear();
        self.editor.source = copy;
        self.editor.pending = pending;
        self.editor.selected = Some("normal-0".into());
        self.editor.undo.clear();
        self.editor.redo.clear();
        self.editor.query.clear();
        self.editor_mod_query
            .update(cx, |i, cx| i.set_text(String::new(), cx));
        self.section_scroll[8].set_offset(gpui::point(px(0.), px(0.)));
        self.editor_send(
            EditorCommand::Open {
                generation: self.editor.generation,
                item_id: id,
            },
            cx,
        );
    }
    pub(crate) fn editor_from_community(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = &self.builds.detail {
            self.editor_open(
                d.data.summary.item_id.clone(),
                Some(d.data.config.clone()),
                None,
                cx,
            );
        }
    }
    pub(crate) fn editor_event(&mut self, e: EditorEvent, cx: &mut Context<Self>) {
        match e {
            EditorEvent::Items { generation, items }
                if generation == self.editor.item_generation =>
            {
                self.editor.items = items;
                self.editor.item_loading = false;
            }
            EditorEvent::Error {
                generation,
                operation: "items",
                message,
            } if generation == self.editor.item_generation => {
                self.editor.item_error = Some(message);
                self.editor.item_loading = false;
            }
            EditorEvent::Open {
                generation,
                item,
                mods,
            } if generation == self.editor.generation => {
                let mut draft = if let Some(d) = self.editor.pending.take() {
                    d
                } else {
                    let configs = if let Some(source) = self.editor.source.take() {
                        source["variants"]
                            .as_array()
                            .filter(|a| !a.is_empty())
                            .map(|vs| vs.iter().map(|v| editor::imported(&item, v)).collect())
                            .unwrap_or_else(|| vec![editor::imported(&item, &source)])
                    } else {
                        vec![editor::new_config(&item)]
                    };
                    let serial = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos();
                    Draft {
                        id: format!("local-{}-{serial}", std::process::id()),
                        revision: 0,
                        title: format!(
                            "{} · мой билд",
                            if crate::i18n::is_english() || item.name_ru.is_empty() {
                                &item.name
                            } else {
                                &item.name_ru
                            }
                        ),
                        category: editor::category(&item).into(),
                        item: *item.clone(),
                        configs,
                        rules: editor::RULES.into(),
                    }
                };
                if draft.configs.is_empty() {
                    draft.configs.push(editor::new_config(&item));
                }
                self.editor.index = 0;
                self.editor.loading = false;
                self.editor.dirty = draft.revision == 0;
                self.editor.epoch += 1;
                self.editor_title
                    .update(cx, |i, cx| i.set_text(draft.title.clone(), cx));
                self.builds.hovered_mod = None;
                self.builds.pinned_mod = None;
                for m in &mods {
                    self.builds.assets.entry(m.id.clone()).or_insert_with(|| {
                        crate::builds_ui::BuildAsset {
                            name: if crate::i18n::is_english() || m.name_ru.is_empty() {
                                m.name.clone()
                            } else {
                                m.name_ru.clone()
                            },
                            path: None,
                            data: Value::Null,
                        }
                    });
                }
                self.editor.arcanes = mods
                    .iter()
                    .filter(|m| m.category == "Arcanes")
                    .cloned()
                    .collect();
                self.editor.mods = mods.into_iter().filter(|m| m.category == "Mods").collect();
                // Public snapshots sometimes omit an arcane's equipment type.
                // Hydrate only exact catalog IDs, retaining the author's rank.
                if draft.revision == 0 {
                    for c in &mut draft.configs {
                        for p in c["arcanes"].as_array_mut().into_iter().flatten() {
                            if let Some(a) =
                                self.editor.arcanes.iter().find(|a| {
                                    Some(a.id.as_str()) == p["arcane"]["uniqueName"].as_str()
                                })
                            {
                                p["arcane"] = a.data.clone();
                            }
                        }
                    }
                }
                self.editor.draft = Some(draft);
                self.editor.notice = "Локальная копия · изменения не публикуются".into();
            }
            EditorEvent::Image {
                generation,
                id,
                path,
            } if generation == self.editor.generation => {
                if let Some(asset) = self.builds.assets.get_mut(&id) {
                    asset.path = Some(path);
                }
            }
            EditorEvent::List { builds, .. } => {
                self.editor.saved_loaded = true;
                self.editor.saved_tags = builds
                    .iter()
                    .map(|d| (d.id.clone(), config_tags(d)))
                    .collect();
                self.editor.saved = builds;
                self.editor
                    .compare_selection
                    .retain_saved(&self.editor.saved);
            }
            EditorEvent::Deleted { id, .. } => {
                self.editor.deleting = None;
                self.editor.delete_confirm = None;
                self.editor.saved.retain(|d| d.id != id);
                self.editor
                    .compare_selection
                    .retain_saved(&self.editor.saved);
                self.editor.saved_tags.remove(&id);
                if self.editor.draft.as_ref().is_some_and(|d| d.id == id) {
                    self.editor.draft = None;
                    self.editor.dirty = false;
                    self.editor.active = false;
                    self.editor.library = true;
                    self.editor.pending_open = None;
                    self.editor.undo.clear();
                    self.editor.redo.clear();
                    self.editor.selected = None;
                }
                self.editor.notice =
                    crate::i18n::choose("Конфигурация удалена", "Configuration deleted").into();
                self.editor.error = None;
            }
            EditorEvent::Saved { epoch, draft, .. } => {
                self.editor.saving = false;
                self.editor.saved.retain(|d| d.id != draft.id);
                self.editor
                    .saved_tags
                    .insert(draft.id.clone(), config_tags(&draft));
                self.editor.saved.insert(0, *draft.clone());
                self.editor
                    .compare_selection
                    .retain_saved(&self.editor.saved);
                if let Some((_, _, Some(pending))) = self.editor.pending_open.as_mut()
                    && pending.id == draft.id
                {
                    *pending = *draft.clone();
                }
                if let Some(current) = self.editor.draft.as_mut().filter(|d| d.id == draft.id) {
                    current.revision = draft.revision;
                    if self.editor.epoch == epoch {
                        self.editor.dirty = false;
                        self.editor.notice = "Сохранено в SQLite".into();
                    }
                }
                if self.editor.pending_open.is_some() {
                    if self.editor.dirty {
                        self.editor_save(cx);
                    } else if let Some((id, copy, pending)) = self.editor.pending_open.take() {
                        self.editor_open(id, copy, pending, cx);
                    }
                }
            }
            EditorEvent::Error {
                generation,
                operation,
                message,
            } if generation == self.editor.generation
                || operation == "save"
                || operation == "delete" =>
            {
                self.editor.error = Some(message);
                if operation == "delete" {
                    self.editor.deleting = None;
                    self.editor.delete_confirm = None;
                }
                self.editor.pending_open = None;
                self.editor.loading = false;
                self.editor.saving = false;
            }
            _ => {}
        }
        self.editor_images(cx);
        cx.notify();
    }
    fn editor_images(&mut self, cx: &mut Context<Self>) {
        let ids = self
            .editor
            .draft
            .as_ref()
            .map(|d| {
                d.configs
                    .iter()
                    .flat_map(|c| c["slots"].as_object().into_iter().flat_map(|o| o.values()))
                    .filter_map(|p| {
                        let m = &p["mod"];
                        Some((
                            m["uniqueName"].as_str()?.to_owned(),
                            m["imageName"].as_str()?.to_owned(),
                        ))
                    })
                    .collect::<std::collections::BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        for (id, name) in ids {
            if self.builds.assets.get(&id).is_none_or(|a| a.path.is_none())
                && self.editor.requested_images.insert(id.clone())
            {
                self.editor_send(
                    EditorCommand::Image {
                        generation: self.editor.generation,
                        id,
                        name,
                    },
                    cx,
                );
            }
        }
    }
    fn editor_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.editor.saving
            || self.editor.loading
            || self.editor.deleting.is_some()
            || self.editor.delete_confirm.as_deref() != Some(id)
        {
            return;
        }
        let Some(draft) = self.editor.saved.iter().find(|d| d.id == id) else {
            return;
        };
        let revision = draft.revision;
        if revision == 0 {
            return;
        }
        self.editor.deleting = Some(id.to_owned());
        self.editor_send(
            EditorCommand::Delete {
                generation: self.editor.generation,
                id: id.to_owned(),
                revision,
            },
            cx,
        );
    }
    pub(crate) fn editor_save(&mut self, cx: &mut Context<Self>) {
        if self.editor.saving || self.editor.deleting.is_some() {
            return;
        }
        if let Some(draft) = self.editor.draft.clone() {
            if let Err(e) = editor::validate(&draft) {
                self.editor.pending_open = None;
                self.editor.error = Some(e);
                cx.notify();
                return;
            }
            self.editor.saving = true;
            self.editor_send(
                EditorCommand::Save {
                    generation: self.editor.generation,
                    epoch: self.editor.epoch,
                    draft: Box::new(draft),
                },
                cx,
            );
        }
    }
    pub(crate) fn editor_change(
        &mut self,
        change: impl FnOnce(&CatalogItem, &mut Value) -> Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.editor.draft.as_mut() else {
            return;
        };
        let Some(c) = d.configs.get_mut(self.editor.index) else {
            return;
        };
        let previous = c.clone();
        match change(&d.item, c)
            .and_then(|_| nexus_domain::editor_upgrades::validate_shard_edit(&d.item, &previous, c))
        {
            Ok(()) => {
                d.rules = editor::RULES.into();
                self.editor.undo.push(previous);
                if self.editor.undo.len() > 100 {
                    self.editor.undo.remove(0);
                }
                self.editor.redo.clear();
                self.editor.epoch += 1;
                self.editor.dirty = true;
                self.editor.error = None;
            }
            Err(e) => {
                *c = previous;
                self.editor.error = Some(e);
            }
        }
        self.editor_images(cx);
        cx.notify();
    }
    pub(crate) fn editor_drag(&self, source: Option<String>, placed: Value) -> Option<DragMod> {
        let d = self.editor.draft.as_ref()?;
        Some(DragMod {
            name: placed["mod"]["name"].as_str().unwrap_or("Мод").into(),
            placed,
            source,
            draft_id: d.id.clone(),
            index: self.editor.index,
            epoch: self.editor.epoch,
            position: Point::default(),
        })
    }
    pub(crate) fn editor_drop(&mut self, drag: &DragMod, target: String, cx: &mut Context<Self>) {
        if self
            .editor
            .draft
            .as_ref()
            .is_none_or(|d| d.id != drag.draft_id)
            || self.editor.index != drag.index
            || self.editor.epoch != drag.epoch
        {
            self.editor.error = Some("Конфигурация изменилась во время переноса".into());
            cx.notify();
            return;
        }
        self.editor_change(
            |item, c| {
                editor::place(
                    item,
                    c,
                    drag.source.as_deref(),
                    &target,
                    drag.placed.clone(),
                )
            },
            cx,
        );
        self.editor.selected = Some(target);
    }
    fn editor_history(&mut self, redo: bool, cx: &mut Context<Self>) {
        let next = if redo {
            self.editor.redo.pop()
        } else {
            self.editor.undo.pop()
        };
        if let Some(next) = next
            && let Some(d) = &mut self.editor.draft
        {
            let current = std::mem::replace(&mut d.configs[self.editor.index], next);
            if redo {
                self.editor.undo.push(current);
            } else {
                self.editor.redo.push(current);
            }
            self.editor.epoch += 1;
            self.editor.dirty = true;
            self.editor.error = None;
        }
        cx.notify();
    }
    pub(crate) fn editor_library_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(crate::design_ui::heading(
                        t,
                        "Конструктор билдов",
                        "Снаряжение, конфигурации и итоговые характеристики",
                    ))
                    .child(
                        button(t, false)
                            .id("editor-community-back")
                            .child(tr("Билды сообщества →"))
                            .on_click(cx.listener(|this, _, _, cx| this.navigate(7, cx))),
                    ),
            )
            .child(
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .child(tr(self.editor_item_query.clone())),
            )
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr(
                "Найди снаряжение для нового билда или открой сохранённую конфигурацию",
            )));
        if let Some(e) = &self.editor.error {
            root = root.child(tr(e.clone()));
        }
        let picker_active = !self.editor_item_query.read(cx).text().trim().is_empty()
            || !self.editor.item_category.is_empty();
        let categories = [
            ("", "Все", "All"),
            ("Warframes", "Варфреймы", "Warframes"),
            ("Primary", "Основное", "Primary"),
            ("Secondary", "Вторичное", "Secondary"),
            ("Melee", "Ближний бой", "Melee"),
            ("Sentinels", "Стражи", "Sentinels"),
            ("Pets", "Питомцы", "Pets"),
            ("Archwing", "Арчвинг", "Archwing"),
            ("Arch-Gun", "Арч-пушки", "Archguns"),
            ("Arch-Melee", "Арч-ближний бой", "Archmelee"),
            ("SentinelWeapons", "Оружие стражей", "Companion weapons"),
        ];
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(
                    categories
                        .into_iter()
                        .enumerate()
                        .map(|(i, (cat, ru, en))| {
                            crate::design_ui::tab(t, self.editor.item_category == cat)
                                .id(("editor-equipment-category", i))
                                .text_xs()
                                .child(crate::i18n::choose(ru, en))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.editor.item_category = cat.into();
                                    let query = this.editor_item_query.read(cx).text().to_owned();
                                    this.editor_search_items(query, cx);
                                }))
                        }),
                ),
        );
        if picker_active {
            let body = if self.editor.item_loading {
                div()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(crate::i18n::choose(
                        "Ищем снаряжение…",
                        "Searching equipment…",
                    ))
            } else if let Some(error) = &self.editor.item_error {
                div()
                    .text_sm()
                    .text_color(rgb(0xee8877))
                    .child(tr(error.clone()))
            } else if self.editor.items.is_empty() {
                div()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(crate::i18n::choose(
                        "Снаряжение не найдено",
                        "No equipment matches",
                    ))
            } else {
                let mut equipment = div().flex().flex_col().gap_2().min_w_0();
                for (i, item) in self.editor.items.iter().enumerate() {
                    if editor::category(item) == "unsupported" {
                        continue;
                    }
                    let id = item.id.clone();
                    equipment = equipment.child(
                        button(t, false)
                            .id(("new-editor-item", i))
                            .active(|style| style.opacity(0.72))
                            .flex()
                            .items_center()
                            .gap_3()
                            .w_full()
                            .child(tr(self.item_image(&item.id, 56.)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(tr(crate::core_ui::name(item).to_owned()))
                                    .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                        crate::core_ui::category_name(&item.category).to_owned(),
                                    ))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.accent))
                                    .child(crate::i18n::choose("Создать →", "Create →")),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.editor_open(id.clone(), None, None, cx)
                            })),
                    );
                }
                // Cap the result area; it scrolls independently without burying saved configs.
                let visible_height = (self.editor.items.len() as f32 * 80. - 8.)
                    .min(if self.compact { 200. } else { 280. });
                div().child(
                    div()
                        .id("editor-equipment-results-scroll")
                        .h(px(visible_height))
                        .w_full()
                        .min_w_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.editor.item_scroll)
                        .child(equipment),
                )
            };
            root = root.child(crate::design_ui::panel(t).child(body));
        }
        root = root.child(
            div()
                .mt_4()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().text_size(px(18.)).child(tr("Мои конфигурации")))
                .when(!self.editor.saved.is_empty(), |el| {
                    el.child(
                        button(t, self.editor.compare_open)
                            .id("saved-build-compare")
                            .tab_index(0)
                            .child(if self.editor.compare_open {
                                crate::i18n::choose("Закрыть сравнение", "Close comparison")
                            } else {
                                crate::i18n::choose("Сравнить билды", "Compare builds")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.editor.compare_open = !this.editor.compare_open;
                                this.editor.compare_error = None;
                                cx.notify();
                            })),
                    )
                }),
        );
        if self.editor.compare_open && !self.editor.saved.is_empty() {
            root = root.child(self.build_compare_panel(cx));
        }
        if self.editor.saved.is_empty() {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(tr("Сохранённых конфигураций пока нет")),
            );
        }
        let mut filters = div().flex().flex_wrap().gap_1().child(
            crate::design_ui::tab(t, self.editor.focus_filter.is_none())
                .id("editor-focus-all")
                .text_xs()
                .child(crate::i18n::choose("Все", "All"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.editor.focus_filter = None;
                    cx.notify();
                })),
        );
        for key in [
            "damage", "defense", "energy", "strength", "duration", "range", "balanced",
        ] {
            filters = filters.child(
                crate::design_ui::tab(t, self.editor.focus_filter == Some(key))
                    .id(format!("editor-focus-{key}"))
                    .text_xs()
                    .child(purpose_label(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.focus_filter = Some(key);
                        cx.notify();
                    })),
            );
        }
        root = root.child(filters);
        let mut shown = 0;
        for (i, d) in self.editor.saved.iter().enumerate() {
            let tags = self
                .editor
                .saved_tags
                .get(&d.id)
                .cloned()
                .unwrap_or_default();
            if self
                .editor
                .focus_filter
                .is_some_and(|key| !tags.contains(key))
            {
                continue;
            }
            shown += 1;
            let draft = d.clone();
            let edit_draft = d.clone();
            let delete_id = d.id.clone();
            let action_group = format!("saved-build-actions-{}", d.id);
            let edit_label = format!("{} «{}»", crate::i18n::choose("Изменить", "Edit"), d.title);
            let delete_label =
                format!("{} «{}»", crate::i18n::choose("Удалить", "Delete"), d.title);
            let confirm_id = d.id.clone();
            let deleting = self.editor.deleting.as_deref() == Some(d.id.as_str());
            let confirm = self.editor.delete_confirm.as_deref() == Some(d.id.as_str());
            let mut card = crate::design_ui::panel(t)
                .group(action_group.clone())
                .tab_group()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            // The identity remains clickable, but the explicit edit/delete controls
                            // are siblings so their events cannot trigger the card's open handler.
                            div()
                                .id(format!("saved-editor-{}", d.id))
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_3()
                                .cursor_pointer()
                                .rounded(px(8.))
                                .child(tr(self.item_image(&d.item.id, 56.)))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .gap_1()
                                        .child(d.title.clone())
                                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                            format!(
                                                "{} · {} конфиг.",
                                                crate::core_ui::name(&d.item),
                                                d.configs.len()
                                            ),
                                        ))),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.editor_open(
                                        draft.item.id.clone(),
                                        None,
                                        Some(draft.clone()),
                                        cx,
                                    )
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .items_center()
                                .flex_shrink_0()
                                .child(
                                    button(t, false)
                                        .id(format!("editor-edit-{}", d.id))
                                        .tab_index(0)
                                        .aria_label(edit_label)
                                        .min_h(px(28.))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .opacity(if confirm || deleting { 1. } else { 0. })
                                        .group_hover(action_group.clone(), |st| st.opacity(1.))
                                        .focus(|st| st.opacity(1.))
                                        .focus_visible(move |st| {
                                            st.opacity(1.).border_color(rgb(t.accent))
                                        })
                                        .child(crate::i18n::choose("Изменить", "Edit"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.editor_open(
                                                edit_draft.item.id.clone(),
                                                None,
                                                Some(edit_draft.clone()),
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    button(t, false)
                                        .id(format!("editor-delete-ask-{}", d.id))
                                        .tab_index(0)
                                        .aria_label(delete_label)
                                        .min_h(px(28.))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .text_color(rgb(0xee8877))
                                        .opacity(if confirm || deleting { 1. } else { 0. })
                                        .group_hover(action_group, |st| st.opacity(1.))
                                        .focus(|st| st.opacity(1.))
                                        .focus_visible(move |st| {
                                            st.opacity(1.).border_color(rgb(t.accent))
                                        })
                                        .child(crate::i18n::choose("Удалить", "Delete"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if !this.editor.saving && this.editor.deleting.is_none()
                                            {
                                                this.editor.delete_confirm =
                                                    Some(delete_id.clone());
                                                cx.notify();
                                            }
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .children(tags.iter().map(|tag| {
                            div()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(gpui::rgba(t.border))
                                .px_2()
                                .py_1()
                                .text_xs()
                                .text_color(rgb(t.accent))
                                .child(purpose_label(tag))
                        })),
                );
            if self.editor.compare_open && !confirm && !deleting {
                card = card.child(self.build_compare_choices(d, cx));
            }
            if confirm {
                card = card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().text_sm().child(format!(
                            "{} «{}»?",
                            crate::i18n::choose("Удалить конфигурацию", "Delete configuration"),
                            d.title
                        )))
                        .child(
                            button(t, false)
                                .id(("editor-delete-confirm", i))
                                .tab_index(0)
                                .aria_label(format!(
                                    "{} «{}»",
                                    crate::i18n::choose("Подтвердить удаление", "Confirm deletion"),
                                    d.title
                                ))
                                .focus_visible(move |st| st.border_color(rgb(t.accent)))
                                .text_xs()
                                .text_color(rgb(0xee8877))
                                .child(crate::i18n::choose("Да, удалить", "Yes, delete"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.editor_delete(&confirm_id, cx)
                                })),
                        )
                        .child(
                            button(t, false)
                                .id(("editor-delete-cancel", i))
                                .tab_index(0)
                                .aria_label(crate::i18n::choose(
                                    "Отменить удаление",
                                    "Cancel deletion",
                                ))
                                .focus_visible(move |st| st.border_color(rgb(t.accent)))
                                .text_xs()
                                .child(crate::i18n::choose("Отмена", "Cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    if this.editor.deleting.is_none() {
                                        this.editor.delete_confirm = None;
                                        cx.notify();
                                    }
                                })),
                        ),
                );
            }
            if deleting {
                card = card.child(
                    div()
                        .text_xs()
                        .child(crate::i18n::choose("Удаляем…", "Deleting…")),
                );
            }
            root = root.child(card);
        }
        if shown == 0 && !self.editor.saved.is_empty() {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(crate::i18n::choose(
                        "Нет конфигураций с выбранным направлением",
                        "No configurations match the selected focus",
                    )),
            );
        }
        if let Some(d) = &self.editor.draft {
            let draft = d.clone();
            root = root.child(
                button(t, true)
                    .id("resume-editor")
                    .child(tr("Продолжить текущий черновик →"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.editor.deleting.is_some() {
                            return;
                        }
                        this.editor.active = true;
                        this.editor.library = false;
                        this.editor.draft = Some(draft.clone());
                        cx.notify();
                    })),
            );
        }
        root
    }
    pub(crate) fn editor_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let mut root = crate::design_ui::page(t).p_4().gap_3().child(
            div()
                .flex()
                .gap_2()
                .child(
                    button(t, false)
                        .id("editor-back")
                        .text_xs()
                        .child(tr("← Мои билды"))
                        .on_click(cx.listener(|this, _, _, cx| this.editor_library(cx))),
                )
                .child(
                    crate::design_ui::primary(t)
                        .id("editor-save")
                        .text_xs()
                        .child(tr(if self.editor.saving {
                            "Сохранение…"
                        } else {
                            "Сохранить"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.editor_save(cx))),
                )
                .child(
                    button(t, false)
                        .id("editor-undo")
                        .text_xs()
                        .child(tr("↶ Отменить"))
                        .on_click(cx.listener(|this, _, _, cx| this.editor_history(false, cx))),
                )
                .child(
                    button(t, false)
                        .id("editor-redo")
                        .text_xs()
                        .child(tr("↷ Повторить"))
                        .on_click(cx.listener(|this, _, _, cx| this.editor_history(true, cx))),
                ),
        );
        if self.editor.loading {
            return root.child(tr("Загрузка снаряжения и локального каталога модов…"));
        }
        let Some(d) = &self.editor.draft else {
            return root.child(tr("Выбери снаряжение в «Моих билдах»"));
        };
        let Some(c) = d.configs.get(self.editor.index) else {
            return root;
        };
        let cap = editor::capacity(&d.item, c);
        let stats = editor::stats(&d.item, c);
        let mut unmodded = editor::new_config(&d.item);
        unmodded["attack"] = c["attack"].clone();
        let base_stats = editor::stats(&d.item, &unmodded);
        root = root.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(self.item_image(&d.item.id, 64.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(20.))
                                .line_height(px(28.))
                                .child(tr(crate::core_ui::name(&d.item).to_owned())),
                        )
                        .child(
                            div()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(gpui::rgba(t.border))
                                .child(tr(self.editor_title.clone())),
                        )
                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
                            "{} · {}",
                            if self.editor.dirty {
                                "Есть изменения"
                            } else {
                                "Сохранено"
                            },
                            self.editor.notice
                        )))),
                ),
        );
        if let Some(e) = &self.editor.error {
            root = root.child(
                div()
                    .text_color(rgb(0xee8877))
                    .text_sm()
                    .child(tr(e.clone())),
            );
        }
        let mut tabs = div().flex().flex_wrap().gap_2();
        for (i, v) in d.configs.iter().enumerate() {
            tabs = tabs.child(
                crate::design_ui::tab(t, self.editor.index == i)
                    .id(("editor-config", i))
                    .text_xs()
                    .child(tr(v["label"].as_str().unwrap_or("Конфигурация").to_owned()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.index = i;
                        this.editor.selected = Some("normal-0".into());
                        this.editor.undo.clear();
                        this.editor.redo.clear();
                        this.editor.epoch += 1;
                        cx.notify();
                    })),
            );
        }
        tabs = tabs.child(
            button(t, false)
                .id("editor-copy-config")
                .text_xs()
                .child(tr("+ Копия конфигурации"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(d) = &mut this.editor.draft
                        && d.configs.len() < 12
                    {
                        let mut c = d.configs[this.editor.index].clone();
                        c["label"] = format!("Конфигурация {}", d.configs.len() + 1).into();
                        d.configs.push(c);
                        this.editor.index = d.configs.len() - 1;
                        this.editor.undo.clear();
                        this.editor.redo.clear();
                        this.editor.epoch += 1;
                        this.editor.dirty = true;
                    }
                    cx.notify();
                })),
        );
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(tabs)
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(if cap.used <= cap.available {
                            t.accent
                        } else {
                            0xee8877
                        }))
                        .child(tr(format!(
                            "Вместимость: {} / {} · свободно {}",
                            cap.used,
                            cap.available,
                            cap.available - cap.used
                        ))),
                ),
        );
        let mut settings = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(if cap.used <= cap.available {
                        t.accent
                    } else {
                        0xee8877
                    }))
                    .child(tr(format!(
                        "Вместимость: {} / {} · свободно {}",
                        cap.used,
                        cap.available,
                        cap.available - cap.used
                    ))),
            )
            .child(div().text_xs().child(tr(format!(
                "Минимум Форм: {} обычн. · {} Умбра · {} универс.",
                cap.forma, cap.umbra, cap.universal
            ))));
        for (key, label) in [
            ("reactor", "Реактор / катализатор"),
            ("exilusUnlocked", "Эксилус"),
        ] {
            let key = key.to_owned();
            settings = settings.child(
                button(t, c[&key].as_bool() == Some(true))
                    .id(format!("editor-{key}"))
                    .text_xs()
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                c[&key] = (!c[&key].as_bool().unwrap_or(false)).into();
                                Ok(())
                            },
                            cx,
                        )
                    })),
            );
        }

        let mut rank = div().flex().flex_wrap().gap_2().items_center().text_xs();
        for (key, label, max) in [
            (
                "equipmentRank",
                "Ранг снаряжения",
                editor::max_rank(&d.item, c) as u64,
            ),
            ("masteryRank", "MR для вместимости", 40),
            ("historicalForma", "Уже применено Форм", 20),
        ] {
            rank = rank.child(tr(format!("{label}: {}", c[key].as_u64().unwrap_or(0))));
            for delta in [-1, 1] {
                let k = key.to_owned();
                rank = rank.child(
                    button(t, false)
                        .id(format!("editor-{key}-{delta}"))
                        .text_xs()
                        .child(tr(if delta < 0 { "−" } else { "+" }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    let v = c[&k].as_u64().unwrap_or(0) as i64;
                                    c[&k] = (v + delta).clamp(0, max as i64).into();
                                    Ok(())
                                },
                                cx,
                            )
                        })),
                );
            }
        }
        let equipment_controls = div().flex().flex_col().gap_4().child(settings).child(rank);
        let mut left = div().flex_1().min_w_0().flex().flex_col().gap_2();
        for (r, row) in builds::mod_rows(&d.category, c).iter().enumerate() {
            let special = row
                .first()
                .is_some_and(|k| k == "exilus" || k == "stance" || k.starts_with("aura-"));
            let mut line = div().flex().gap_2().justify_center();
            for slot in row {
                let cost = cap.costs.get(slot).copied().unwrap_or(0);
                let p = c["formaPolarities"][slot].as_str().unwrap_or("");
                let tile = self.mod_tile(slot, &c["slots"][slot], Some(p), special, r > 0, cx);
                let cell = div().flex_1().min_w_0().child(tr(tile)).child(
                    div()
                        .text_size(px(10.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(crate::polarity_ui::icon(Some(p), t.muted, 12.))
                        .child(tr(format!(
                            "{} {cost}",
                            if cost < 0 {
                                "бонус"
                            } else {
                                "расход"
                            }
                        ))),
                );
                line = line.child(tr(if special {
                    div().w(px(170.)).child(tr(cell))
                } else {
                    div().flex_1().min_w_0().child(tr(cell))
                }));
            }
            left = left.child(tr(line));
        }
        let selected = self.editor.selected.as_deref().unwrap_or("normal-0");
        let p = &c["slots"][selected];
        let mut controls = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .text_xs()
            .child(tr(format!(
                "Выбран: {selected} · ранг {}",
                p["rank"].as_u64().unwrap_or(0)
            )));
        for delta in [-1i64, 1] {
            let slot = selected.to_owned();
            controls = controls.child(
                button(t, false)
                    .id(format!("editor-mod-rank-{delta}"))
                    .text_xs()
                    .child(tr(if delta < 0 {
                        "Ранг −"
                    } else {
                        "Ранг +"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                let p = &mut c["slots"][&slot];
                                if p["mod"].is_object() {
                                    let n = p["rank"].as_u64().unwrap_or(0) as i64;
                                    let max = p["mod"]["fusionLimit"].as_u64().unwrap_or(0).min(20)
                                        as i64;
                                    p["rank"] = (n + delta).clamp(0, max).into();
                                }
                                Ok(())
                            },
                            cx,
                        )
                    })),
            );
        }
        let slot = selected.to_owned();
        controls = controls.child(
            button(t, false)
                .id("editor-remove-mod")
                .text_xs()
                .child(tr("Снять мод"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.editor_change(
                        |_, c| {
                            c["slots"][&slot] = json!({});
                            Ok(())
                        },
                        cx,
                    )
                })),
        );
        let slot = selected.to_owned();
        controls = controls.child(
            button(t, false)
                .id("editor-slot-polarity")
                .text_xs()
                .flex()
                .items_center()
                .gap_1()
                .child(tr("Полярность:"))
                .child(crate::polarity_ui::labeled(
                    c["formaPolarities"][selected].as_str(),
                    t.foreground,
                    16.,
                ))
                .child("↻")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.editor_change(
                        |_, c| {
                            let current = c["formaPolarities"][&slot].as_str().unwrap_or("");
                            let choices = editor::polarities(&slot);
                            let i = choices.iter().position(|p| *p == current).unwrap_or(0);
                            c["formaPolarities"][&slot] = choices[(i + 1) % choices.len()].into();
                            Ok(())
                        },
                        cx,
                    )
                })),
        );
        if selected.starts_with("normal-")
            && matches!(
                d.category.as_str(),
                "primary" | "secondary" | "melee" | "archgun" | "companion-weapons"
            )
        {
            controls = controls.child(
                button(t, false)
                    .id("editor-riven-edit")
                    .text_xs()
                    .child(tr("Riven: создать / изменить"))
                    .on_click(cx.listener(|this, _, _, cx| this.editor_riven_begin(cx))),
            );
        }
        left = left.child(controls).child(self.editor_riven_view(cx));
        let mut palette=div().when(!self.compact, |el| el.w(px(230.))).when(self.compact, |el| el.w_full()).flex_shrink_0().flex().flex_col().gap_2().child(tr(self.editor_mod_query.clone())).child(div().text_xs().text_color(rgb(t.muted)).child(tr("Перетащи мод в слот или нажми, чтобы установить в выбранный слот. Между слотами моды меняются местами.")));
        let q = nexus_domain::catalog::normalize(&self.editor.query);
        let found: Vec<_> = self
            .editor
            .mods
            .iter()
            .filter(|m| editor::compatible(&d.item, &m.data, selected).is_ok())
            .filter(|m| {
                q.is_empty()
                    || nexus_domain::catalog::normalize(&format!("{} {}", m.name, m.name_ru))
                        .contains(&q)
            })
            .collect();
        palette = palette.child(
            div()
                .text_xs()
                .child(tr(format!("Подходящих модов: {}", found.len()))),
        );
        let mut list = div()
            .id("editor-palette")
            .max_h(px(320.))
            .overflow_y_scroll()
            .grid()
            .grid_cols(2)
            .gap_2();
        for (i, m) in found.iter().take(48).enumerate() {
            let placed =
                json!({"mod":m.data,"rank":m.data["fusionLimit"].as_u64().unwrap_or(0).min(20)});
            let Some(drag) = self.editor_drag(None, placed) else {
                continue;
            };
            let click = drag.clone();
            let slot = selected.to_owned();
            list = list.child(
                button(t, false)
                    .id(("editor-palette-mod", i))
                    .text_xs()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(self.item_image(&m.id, 32.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().line_clamp(2).child(tr(
                                if crate::i18n::is_english() || m.name_ru.is_empty() {
                                    m.name.clone()
                                } else {
                                    m.name_ru.clone()
                                },
                            )))
                            .child(crate::polarity_ui::icon(
                                m.data["polarity"].as_str(),
                                t.muted,
                                14.,
                            )),
                    )
                    .tooltip({
                        let name = crate::polarity_ui::name(m.data["polarity"].as_str());
                        move |_, cx| cx.new(|_| crate::shell_ui::NavTooltip(name)).into()
                    })
                    .on_drag(drag, |drag: &DragMod, pos, _, cx| {
                        cx.new(|_| {
                            let mut d = drag.clone();
                            d.position = pos;
                            d
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_drop(&click, slot.clone(), cx)
                    })),
            );
        }
        palette = palette
            .child(list)
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
            "Показано до 48 совпадений; уточни поиск. Ауры/стойки доступны при выборе их слота.",
        )));
        let mut workspace = div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_lg()
                    .line_height(gpui::px(24.))
                    .child(tr("Моды · выбранная конфигурация")),
            )
            .child(tr(left));
        if nexus_domain::builds::incarnon::tree(&d.item.id).is_some()
            || nexus_domain::builds::incarnon::enabled(c)
        {
            workspace = workspace.child(self.incarnon_panel(
                &d.item.id,
                crate::core_ui::name(&d.item),
                c,
                true,
                cx,
            ));
        }
        workspace = workspace.child(tr(palette.w_full()));
        for e in &cap.errors {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xee8877))
                    .child(tr(e.clone())),
            );
        }
        let mut results = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .border_t_1()
            .border_color(rgb(t.accent))
            .child(div().text_lg().line_height(gpui::px(24.)).child(tr(
                if stats.warnings.is_empty() {
                    "Характеристики"
                } else {
                    "Неполный расчёт эффектов"
                },
            )));
        results = results.child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .gap_1()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(crate::i18n::choose("Без модификаций", "Unmodded"))
                .child(crate::i18n::choose("С билдом / Δ", "With build / Δ")),
        );
        let purpose = editor::focus_tags(&d.item, c);
        let mut purpose_row = div().flex().flex_wrap().gap_1().items_center().child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(if c["nexusFocusOverride"].is_array() {
                    crate::i18n::choose("Метки вручную", "Manual focus")
                } else {
                    crate::i18n::choose("Метки по характеристикам", "Focus by stats")
                }),
        );
        for key in editor::FOCUS_TAGS {
            let selected = purpose.contains(&key);
            purpose_row = purpose_row.child(
                button(t, selected)
                    .id(format!("editor-purpose-{key}"))
                    .text_xs()
                    .child(purpose_label(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |item, c| {
                                let mut tags = editor::focus_tags(item, c);
                                if tags.contains(&key) {
                                    tags.retain(|tag| *tag != key);
                                } else {
                                    tags.push(key);
                                }
                                c["nexusFocusOverride"] = json!(tags);
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
        }
        purpose_row = purpose_row.child(
            button(t, false)
                .id("editor-purpose-auto")
                .text_xs()
                .child(crate::i18n::choose("Авто", "Auto"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.editor_change(
                        |_, c| {
                            c["nexusFocusOverride"] = Value::Null;
                            Ok(())
                        },
                        cx,
                    );
                })),
        );
        results = results.child(purpose_row);
        for (name, n, unit) in &stats.values {
            let baseline = base_stats
                .values
                .iter()
                .find(|(k, _, u)| k == name && u == unit)
                .map(|(_, v, _)| *v);
            let delta = baseline.map(|v| n - v);
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .py_1()
                .border_b_1()
                .border_color(gpui::rgba(t.border))
                .text_sm()
                .child(tr(crate::helminth_ui::effect_label(name)))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div().text_xs().text_color(rgb(t.muted)).child(
                                baseline
                                    .map(|v| format!("{v:.2}{unit}"))
                                    .unwrap_or_else(|| "—".into()),
                            ),
                        )
                        .child(div().text_sm().child(format!("{n:.2}{unit}"))),
                );
            if let Some(delta) = delta {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(rgb(delta_color(name, delta, t.muted)))
                        .child(format!(
                            "{delta:+.2}{}",
                            if unit == "%" {
                                crate::i18n::choose(" п.п.", " pp")
                            } else {
                                unit.as_str()
                            }
                        )),
                );
            }
            results = results.child(row);
        }
        if let Some(a) = d.item.data["attacks"].as_array().filter(|a| !a.is_empty()) {
            let mut attacks = div().flex().flex_wrap().gap_2();
            for (i, v) in a.iter().enumerate() {
                attacks = attacks.child(
                    button(t, c["attack"].as_u64().unwrap_or(0) == i as u64)
                        .id(("editor-attack", i))
                        .text_xs()
                        .child(tr(v["name"].as_str().unwrap_or("Режим").to_owned()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    c["attack"] = i.into();
                                    Ok(())
                                },
                                cx,
                            )
                        })),
                );
            }
            results = results.child(tr(attacks));
        }
        for (element, n) in &stats.damage {
            results = results.child(div().text_xs().child(tr(format!("{element}: {n:.2}"))));
        }
        results=results.child(div().text_xs().text_color(rgb(t.muted)).child(tr("Статы на базовом ранге каталога; ранг снаряжения выше меняет вместимость. Burst DPS: непрерывная стрельба, средний крит, без брони, сопротивлений, урона статусов и перезарядки. Условия/стаки заданы вручную; это активное состояние, не средний DPS за бой. Не оценка реального боя.")));
        results = results.child(div().text_sm().child(tr("Учтённые усиления")));
        for applied in &stats.applied {
            results = results.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(applied.clone())),
            );
        }
        for warning in &stats.warnings {
            results = results.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(tr(format!("Не учтено: {warning}"))),
            );
        }
        results = results.child(div().text_xs().text_color(rgb(t.muted)).child(tr(format!(
            "Правила: {} · текущие {}",
            d.rules,
            editor::RULES
        ))));
        let inspector_tabs = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .border_b_1()
            .border_color(gpui::rgba(t.border))
            .children(
                ["Статы", "Снаряжение", "Усиления"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        crate::design_ui::tab(t, self.editor_inspector_tab == index)
                            .id(("editor-inspector-tab", index))
                            .text_xs()
                            .px_2()
                            .child(tr(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.editor_inspector_tab = index;
                                cx.notify();
                            }))
                    }),
            );
        let inspector_body = match self.editor_inspector_tab {
            1 => equipment_controls,
            2 => self.editor_boosts_view(c, cx),
            _ => results,
        };
        let inspector = crate::design_ui::panel(t)
            .gap_3()
            .when(!self.compact, |el| el.w(px(288.)).flex_shrink_0())
            .when(self.compact, |el| el.w_full())
            .child(inspector_tabs)
            .child(inspector_body);
        root.child(
            div()
                .flex()
                .gap_4()
                .items_start()
                .when(self.compact, |el| el.flex_col())
                .child(workspace)
                .child(inspector),
        )
    }
}
