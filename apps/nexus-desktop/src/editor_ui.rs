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
    pub item_query: String,
    pub focus_filter: Option<&'static str>,
    pub delete_confirm: Option<String>,
    pub deleting: Option<String>,
    pub library_offset: Point<Pixels>,
    pub pending_open: Option<(String, Option<Value>, Option<Draft>)>,
    pub opening_id: Option<String>,
    pub active: bool,
    pub library: bool,
    pub draft: Option<Draft>,
    pub mods: Vec<CatalogItem>,
    pub arcanes: Vec<CatalogItem>,
    pub arcane_query: String,
    pub helminth_query: String,
    pub boost_panel: u8,
    pub inspector_focus_open: bool,
    pub inspector_notes_open: bool,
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
    pub mod_page: usize,
    pub mod_scroll: gpui::ScrollHandle,
    pub mod_drag: Option<DragMod>,
    pub drag_hover_slot: Option<String>,
    pub workspace_scroll: gpui::ScrollHandle,
    pub inspector_scroll: gpui::ScrollHandle,
    pub compact_inspector: bool,
    pub error: Option<String>,
    pub notice: String,
    pub pending: Option<Draft>,
    pub source: Option<Value>,
    pub undo: Vec<Value>,
    pub redo: Vec<Value>,
}
const MOD_PAGE_SIZE: usize = 24;
fn mod_page_range(total: usize, requested: usize) -> (usize, usize, std::ops::Range<usize>) {
    let pages = total.div_ceil(MOD_PAGE_SIZE).max(1);
    let page = requested.min(pages - 1);
    let start = page * MOD_PAGE_SIZE;
    (
        page,
        pages,
        start..start.saturating_add(MOD_PAGE_SIZE).min(total),
    )
}

fn duplicate_mod_names(items: &[&CatalogItem]) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeMap::<String, &str>::new();
    let mut duplicates = std::collections::BTreeSet::new();
    for item in items {
        for name in [&item.name, &item.name_ru] {
            let name = nexus_domain::catalog::normalize(name);
            if name.is_empty() {
                continue;
            }
            if let Some(previous) = names.insert(name.clone(), item.id.as_str())
                && previous != item.id.as_str()
            {
                duplicates.insert(name);
            }
        }
    }
    duplicates
}

fn modifier_variant(id: &str) -> String {
    let mut parts = id.rsplit('/');
    let leaf = parts.next().unwrap_or(id);
    let group = parts.next().unwrap_or("");
    format!("{group} / {leaf}")
}

struct ModIdentityTooltip {
    name: String,
    id: String,
    polarity: &'static str,
    details: Vec<String>,
}
impl Render for ModIdentityTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(288.))
            .p_2()
            .rounded_md()
            .bg(rgb(0x202832))
            .text_color(rgb(0xf0f2f4))
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().child(self.name.clone()))
            .child(div().text_xs().child(self.polarity))
            .children(
                self.details
                    .iter()
                    .map(|line| div().text_xs().line_clamp(3).child(line.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .child(crate::i18n::choose("Точный игровой ID", "Exact game ID")),
            )
            .children(
                self.id
                    .split('/')
                    .filter(|part| !part.is_empty())
                    .map(|part| div().text_size(px(11.)).child(part.to_owned())),
            )
    }
}
impl EditorState {
    pub fn reset_mod_page(&mut self) {
        self.mod_drag = None;
        self.drag_hover_slot = None;
        self.mod_page = 0;
        self.mod_scroll.set_offset(Point::default());
    }
}

#[derive(Clone)]
pub struct DragMod {
    pub source: Option<String>,
    pub placed: Value,
    pub draft_id: String,
    pub index: usize,
    pub epoch: u64,
    pub name: String,
    pub art: Option<std::path::PathBuf>,
    pub art_cache: gpui::Entity<crate::media_ui::ArtworkCache>,
    pub position: Point<Pixels>,
}
impl Render for DragMod {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.position.x).pt(self.position.y).child(
            crate::builds_mods_ui::drag_card_visual(
                &self.name,
                &self.placed,
                self.art.clone(),
                &self.art_cache,
            ),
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
    let lower_better = matches!(
        name,
        "Перезарядка" | "Бонус отдачи" | "Бонус задержки регенерации щитов"
    );
    if (delta > 0.) != lower_better {
        0x8bc49a
    } else {
        0xee8877
    }
}
/// Shared stat rows for local and community builds; damage components use the
/// same baseline → result → delta treatment instead of raw English key labels.
pub(crate) fn build_stat_row(
    t: nexus_glass::Theme,
    name: &str,
    baseline: Option<f64>,
    value: f64,
    unit: &str,
) -> Div {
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
                .child(div().text_sm().child(format!("{value:.2}{unit}"))),
        );
    if let Some(delta) = baseline.map(|v| value - v) {
        row = row.child(
            div()
                .text_xs()
                .text_color(rgb(delta_color(name, delta, t.muted)))
                .child(format!(
                    "{delta:+.2}{}",
                    if unit == "%" {
                        crate::i18n::choose(" п.п.", " pp")
                    } else {
                        unit
                    }
                )),
        );
    }
    row
}
pub(crate) fn build_damage_rows(
    t: nexus_glass::Theme,
    base: &editor::Stats,
    current: &editor::Stats,
) -> Vec<Div> {
    let mut keys = std::collections::BTreeSet::new();
    keys.extend(base.damage.keys().map(String::as_str));
    keys.extend(current.damage.keys().map(String::as_str));
    let preferred = [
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
    let mut keys = keys.into_iter().collect::<Vec<_>>();
    keys.sort_by_key(|key| {
        preferred
            .iter()
            .position(|k| k == key)
            .unwrap_or(preferred.len())
    });
    keys.into_iter()
        .map(|key| {
            build_stat_row(
                t,
                crate::item_page_ui::damage_label(key),
                (!base.damage.is_empty()).then(|| base.damage.get(key).copied().unwrap_or(0.)),
                current.damage.get(key).copied().unwrap_or(0.),
                "",
            )
        })
        .collect()
}
impl Nexus {
    fn editor_item_visual(&self, item: &CatalogItem, size: f32) -> Div {
        let no_image = item.data["imageName"]
            .as_str()
            .is_none_or(|name| name.trim().is_empty())
            && !self.core.thumbnails.contains_key(&item.id);
        self.item_image(&item.id, if no_image { size.min(28.) } else { size })
    }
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
        self.editor.item_query = query.clone();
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
        self.clear_mod_preview();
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
    fn open_saved_build_card(&mut self, draft: Draft, cx: &mut Context<Self>) {
        // Do not turn clicking inside a confirmation / pending delete into
        // navigation. An unrelated card opens normally and dismisses that confirmation.
        if !saved_build_card_can_open(
            self.editor.deleting.as_deref(),
            self.editor.delete_confirm.as_deref(),
            &draft.id,
        ) {
            return;
        }
        self.editor.delete_confirm = None;
        self.editor_open(draft.item.id.clone(), None, Some(draft), cx);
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
        self.editor.opening_id = Some(id.clone());
        self.editor.error = None;
        self.editor.generation += 1;
        self.editor.riven_form = None;
        self.editor.boost_panel = 0;
        self.editor.inspector_focus_open = false;
        self.editor.inspector_notes_open = false;
        self.editor.arcane_target = (false, 0);
        self.editor.arcane_query.clear();
        self.editor_arcane_query
            .update(cx, |i, cx| i.set_text(String::new(), cx));
        self.editor.source = copy;
        self.editor.pending = pending;
        self.bind_editor_opening();
        self.clear_mod_preview();
        self.editor.selected = Some("normal-0".into());
        self.editor.undo.clear();
        self.editor.redo.clear();
        self.editor.query.clear();
        self.editor.reset_mod_page();
        self.editor.compact_inspector = false;
        self.editor.workspace_scroll.set_offset(Point::default());
        self.editor.inspector_scroll.set_offset(Point::default());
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
                if self.editor.pending.is_none()
                    && !nexus_domain::catalog::supports_build_editor(&item)
                {
                    self.editor.loading = false;
                    self.editor.active = false;
                    self.editor.library = true;
                    self.editor.source = None;
                    self.editor.error=Some(crate::i18n::choose(
                        "Редактор не поддерживает конфигурацию этого предмета. Существующие сохранённые билды не изменены.",
                        "The editor does not support a configuration for this item. Existing saved builds are unchanged.",
                    ).into());
                    cx.notify();
                    return;
                }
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
                // Resolve exact identities from the catalogue while preserving ranks and custom Riven data.
                if draft.item.id == item.id {
                    draft.item = *item;
                }
                let catalog = self
                    .editor
                    .mods
                    .iter()
                    .chain(&self.editor.arcanes)
                    .map(|m| (m.id.as_str(), &m.data))
                    .collect::<std::collections::BTreeMap<_, _>>();
                for c in &mut draft.configs {
                    editor::hydrate_catalog(c, |id| catalog.get(id).copied());
                }
                let id = draft.id.clone();
                self.editor.draft = Some(draft);
                self.editor.opening_id = None;
                self.resolve_editor_opening(generation, &id, cx);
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
                self.forget_deleted_builder(&id);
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
        cx.notify();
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
        cx.notify();
    }
    pub(crate) fn editor_drag(&self, source: Option<String>, placed: Value) -> Option<DragMod> {
        let d = self.editor.draft.as_ref()?;
        // The visible card already requested its image through the bounded
        // artwork queue. Reuse an existing exact-ID path; never enqueue all
        // palette entries when constructing drag descriptors.
        let art = placed["mod"]["uniqueName"].as_str().and_then(|id| {
            self.core
                .small_thumbnails
                .get(id)
                .or_else(|| self.core.thumbnails.get(id))
                .cloned()
        });
        Some(DragMod {
            name: self.mod_name(&placed["mod"]),
            art,
            art_cache: self.art_cache.clone(),
            placed,
            source,
            draft_id: d.id.clone(),
            index: self.editor.index,
            epoch: self.editor.epoch,
            position: Point::default(),
        })
    }
    pub(crate) fn editor_drop(&mut self, drag: &DragMod, target: String, cx: &mut Context<Self>) {
        self.editor.mod_drag = None;
        self.editor.drag_hover_slot = None;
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
        if self.editor.selected.as_deref() != Some(target.as_str()) {
            self.editor.reset_mod_page();
        }
        self.clear_mod_preview();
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
                                .px_2()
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
                    if !nexus_domain::catalog::supports_build_editor(item)
                        || editor::category(item) == "unsupported"
                    {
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
                            .child(tr(self.editor_item_visual(item, 56.)))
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
                div().child(
                    div()
                        .id("editor-equipment-results-scroll")
                        .max_h(px(if self.compact { 200. } else { 280. }))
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
        for d in &self.editor.saved {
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
            let identity_draft = d.clone();
            let edit_draft = d.clone();
            let delete_id = d.id.clone();
            let action_group = format!("saved-build-actions-{}", d.id);
            let edit_label = format!("{} «{}»", crate::i18n::choose("Изменить", "Edit"), d.title);
            let delete_label =
                format!("{} «{}»", crate::i18n::choose("Удалить", "Delete"), d.title);
            let confirm_id = d.id.clone();
            let deleting = self.editor.deleting.as_deref() == Some(d.id.as_str());
            let confirm = self.editor.delete_confirm.as_deref() == Some(d.id.as_str());
            let open_label = format!(
                "{} «{}»",
                crate::i18n::choose("Открыть билд", "Open build"),
                d.title
            );
            let mut card = crate::design_ui::panel(t)
                .id(format!("saved-build-card-{}", d.id))
                .role(gpui::Role::Group)
                .group(action_group.clone())
                .tab_group()
                .p_3()
                .gap_1()
                .when(!confirm && !deleting, |el| {
                    el.cursor_pointer()
                        .hover(move |el| {
                            el.bg(gpui::rgba((t.foreground << 8) | 0x0c))
                                .border_color(gpui::rgba((t.accent << 8) | 0x48))
                        })
                        .active(move |el| el.bg(gpui::rgba((t.accent << 8) | 0x16)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_saved_build_card(draft.clone(), cx);
                        }))
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            // A semantic keyboard target for opening the card. The parent
                            // also handles blank space and tags; child actions stop propagation.
                            div()
                                .id(format!("saved-editor-{}", d.id))
                                .role(gpui::Role::Button)
                                .aria_label(open_label)
                                .tab_index(0)
                                .focus_visible(move |el| el.border_color(rgb(t.accent)))
                                .border_1()
                                .border_color(gpui::rgba(0))
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_3()
                                .cursor_pointer()
                                .rounded(px(8.))
                                .child(tr(self.editor_item_visual(&d.item, 48.)))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .gap_1()
                                        .child(div().line_clamp(2).child(d.title.clone()))
                                        .child(div().text_xs().text_color(rgb(t.muted)).child(tr(
                                            format!(
                                                "{} · {} конфиг.",
                                                crate::core_ui::name(&d.item),
                                                d.configs.len()
                                            ),
                                        ))),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_saved_build_card(identity_draft.clone(), cx);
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
                                        .role(gpui::Role::Button)
                                        .aria_label(edit_label)
                                        .min_h(px(28.))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .opacity(if confirm || deleting { 1. } else { 0.78 })
                                        .group_hover(action_group.clone(), |st| st.opacity(1.))
                                        .focus(|st| st.opacity(1.))
                                        .focus_visible(move |st| {
                                            st.opacity(1.).border_color(rgb(t.accent))
                                        })
                                        .child(crate::i18n::choose("Изменить", "Edit"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.open_saved_build_card(edit_draft.clone(), cx);
                                        })),
                                )
                                .child(
                                    button(t, false)
                                        .id(format!("editor-delete-ask-{}", d.id))
                                        .tab_index(0)
                                        .role(gpui::Role::Button)
                                        .aria_label(delete_label)
                                        .min_h(px(28.))
                                        .px_2()
                                        .py_1()
                                        .text_xs()
                                        .text_color(rgb(0xee8877))
                                        .opacity(if confirm || deleting { 1. } else { 0.78 })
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
                                .id(format!("editor-delete-confirm-{}", d.id))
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
                                .id(format!("editor-delete-cancel-{}", d.id))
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
        let mut root = crate::design_ui::page(t)
            .h_full()
            .min_h_0()
            .p_3()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_shrink_0()
                    .gap_2()
                    .child(
                        button(t, false)
                            .id("editor-back")
                            .tab_index(0)
                            .focus_visible(move |st| st.border_color(rgb(t.accent)))
                            .text_xs()
                            .child(tr("← Мои билды"))
                            .on_click(cx.listener(|this, _, _, cx| this.editor_library(cx))),
                    )
                    .child(
                        crate::design_ui::primary(t)
                            .id("editor-save")
                            .tab_index(0)
                            .focus_visible(move |st| st.border_color(rgb(t.accent)))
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
                            .tab_index(0)
                            .focus_visible(move |st| st.border_color(rgb(t.accent)))
                            .text_xs()
                            .child(tr("↶ Отменить"))
                            .on_click(cx.listener(|this, _, _, cx| this.editor_history(false, cx))),
                    )
                    .child(
                        button(t, false)
                            .id("editor-redo")
                            .tab_index(0)
                            .focus_visible(move |st| st.border_color(rgb(t.accent)))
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
        unmodded["equipmentRank"] = c["equipmentRank"].clone();
        let base_stats = editor::stats(&d.item, &unmodded);
        let mut workspace = div().flex().flex_col().gap_2().min_w_0().child(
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
            workspace = workspace.child(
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
                        this.clear_mod_preview();
                        this.editor.selected = Some("normal-0".into());
                        this.editor.reset_mod_page();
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
        workspace = workspace.child(tabs);
        let mut quick = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .flex_shrink_0()
            .text_xs()
            .child(
                div()
                    .text_color(rgb(if cap.used <= cap.available {
                        t.accent
                    } else {
                        0xee8877
                    }))
                    .child(format!(
                        "{} {} / {}",
                        crate::i18n::choose("Вместимость", "Capacity"),
                        cap.used,
                        cap.available
                    )),
            );
        for (name, value, unit) in stats.values.iter().take(2) {
            quick = quick.child(div().text_color(rgb(t.muted)).child(format!(
                "{}: {value:.1}{unit}",
                crate::helminth_ui::effect_label(name)
            )));
        }
        root = root.child(quick);
        if self.compact {
            root = root.child(div().flex().gap_1().flex_shrink_0().children(
                [false, true].into_iter().map(|inspector| {
                    crate::design_ui::tab(t, self.editor.compact_inspector == inspector)
                        .id(format!("editor-compact-{inspector}"))
                        .tab_index(0)
                        .focus_visible(move |st| st.border_color(rgb(t.accent)))
                        .text_xs()
                        .child(if inspector {
                            crate::i18n::choose("Статы и усиления", "Stats & upgrades")
                        } else {
                            crate::i18n::choose("Редактор", "Editor")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor.compact_inspector = inspector;
                            cx.notify();
                        }))
                }),
            ));
        }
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
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_xs()
                    .child(crate::i18n::choose("Минимум Форм", "Minimum Forma"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(format!(
                                "{}: {}",
                                crate::i18n::choose("Обычные", "Regular"),
                                cap.forma
                            ))
                            .child(format!(
                                "{}: {}",
                                crate::i18n::choose("Умбра", "Umbra"),
                                cap.umbra
                            ))
                            .child(format!(
                                "{}: {}",
                                crate::i18n::choose("Универсальные", "Universal"),
                                cap.universal
                            )),
                    ),
            );
        for (key, label) in [
            (
                "reactor",
                if matches!(d.category.as_str(), "warframes" | "companions" | "archwing") {
                    "Реактор Орокин"
                } else {
                    "Катализатор Орокин"
                },
            ),
            ("exilusUnlocked", "Эксилус"),
        ] {
            let key = key.to_owned();
            settings = settings.child(
                button(t, c[&key].as_bool() == Some(true))
                    .id(format!("editor-{key}"))
                    .text_xs()
                    .child(tr(format!(
                        "{label}: {}",
                        if c[&key] == true {
                            "установлен"
                        } else {
                            "не установлен"
                        }
                    )))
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
                let cost = cap.costs.get(slot).copied();
                let p = crate::builds_mods_ui::editor_slot_polarity(&d.item, c, slot);
                let tile = self.mod_tile(slot, &c["slots"][slot], Some(p), special, r > 0, cx);
                let cell = div().flex_1().min_w_0().child(tr(tile)).child(
                    div()
                        .text_size(px(10.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(crate::polarity_ui::icon(Some(p), t.muted, 12.))
                        .child(crate::builds_mods_ui::editor_slot_drain_label(
                            &c["slots"][slot],
                            slot,
                            p,
                            cost,
                        )),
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
                "{}: {}{}",
                crate::i18n::choose("Выбран", "Selected"),
                crate::builds_mods_ui::slot_label(selected),
                if p["mod"].is_object() {
                    format!(
                        " · {} · {} {}",
                        self.mod_name(&p["mod"]),
                        crate::i18n::choose("Ранг", "Rank"),
                        p["rank"].as_u64().unwrap_or(0)
                    )
                } else {
                    String::new()
                }
            )));
        if p["mod"].is_object() {
            let max = p["mod"]["fusionLimit"].as_u64().unwrap_or(0).min(20);
            let current = p["rank"].as_u64().unwrap_or(0);
            let mut ranks = div()
                .flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(tr("Ранг"));
            for rank in 0..=max {
                let slot = selected.to_owned();
                ranks = ranks.child(
                    button(t, rank == current)
                        .id(format!("editor-mod-rank-{rank}"))
                        .tab_index(0)
                        .text_xs()
                        .px_2()
                        .min_w(px(28.))
                        .child(rank.to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    c["slots"][&slot]["rank"] = rank.into();
                                    Ok(())
                                },
                                cx,
                            );
                        })),
                );
            }
            controls = controls.child(ranks);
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
        let current_polarity = crate::builds_mods_ui::editor_slot_polarity(&d.item, c, selected);
        let mut polarity_choices = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(tr("Полярность слота"));
        for &polarity in editor::polarities(selected) {
            let slot = selected.to_owned();
            polarity_choices = polarity_choices.child(
                button(t, polarity == current_polarity)
                    .id(format!("editor-slot-polarity-{polarity}"))
                    .tab_index(0)
                    .text_xs()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(crate::polarity_ui::labeled(
                        Some(polarity),
                        t.foreground,
                        14.,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor_change(
                            |_, c| {
                                c["formaPolarities"][&slot] = polarity.into();
                                Ok(())
                            },
                            cx,
                        );
                    })),
            );
        }
        controls = controls.child(polarity_choices);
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
                !c["slots"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .any(|(slot, p)| {
                        slot != selected
                            && p["mod"].is_object()
                            && editor::conflicts(&p["mod"], &m.data)
                    })
            })
            .filter(|m| {
                q.is_empty()
                    || nexus_domain::catalog::normalize(&format!("{} {}", m.name, m.name_ru))
                        .contains(&q)
            })
            .collect();
        let (page, pages, range) = mod_page_range(found.len(), self.editor.mod_page);
        let collisions = duplicate_mod_names(&found);
        let mut navigation = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .text_xs()
            .child(format!(
                "{} {}–{} / {}",
                crate::i18n::choose("Моды", "Mods"),
                if found.is_empty() { 0 } else { range.start + 1 },
                range.end,
                found.len()
            ));
        for (previous, enabled, target) in [
            (true, page > 0, page.saturating_sub(1)),
            (false, page + 1 < pages, (page + 1).min(pages - 1)),
        ] {
            let label = if previous {
                crate::i18n::choose("Назад", "Previous")
            } else {
                crate::i18n::choose("Далее", "Next")
            };
            let mut action = button(t, false)
                .id(format!("editor-mod-page-{previous}"))
                .text_xs()
                .child(label)
                .opacity(if enabled { 1. } else { 0.4 });
            if enabled {
                action = action
                    .tab_index(0)
                    .aria_label(label)
                    .focus_visible(move |st| st.border_color(rgb(t.accent)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.editor.mod_page = target;
                        this.editor.mod_scroll.set_offset(Point::default());
                        cx.notify();
                    }));
            }
            navigation = navigation.child(action);
        }
        palette = palette.child(navigation);
        if !collisions.is_empty() {
            palette = palette.child(div().text_xs().text_color(rgb(t.muted)).child(crate::i18n::choose(
                "Одноимённые моды имеют разные игровые ID; варианты показаны отдельно.",
                "Mods with the same name have distinct game IDs; variants are shown separately."
            )));
        }
        let palette_columns = if self.compact { 1 } else { 2 };
        let artwork = crate::media_ui::ArtworkWindow::for_scroll(
            found[range.clone()].len(),
            palette_columns as usize,
            84.,
            8.,
            &self.editor.mod_scroll,
            320.,
        );
        let mut list = div().grid().grid_cols(palette_columns).gap_2();
        for (index, m) in found[range].iter().enumerate() {
            let placed =
                json!({"mod":m.data,"rank":m.data["fusionLimit"].as_u64().unwrap_or(0).min(20)});
            let Some(drag) = self.editor_drag(None, placed) else {
                continue;
            };
            let click = drag.clone();
            let slot = selected.to_owned();
            let duplicate = [&m.name, &m.name_ru]
                .iter()
                .any(|name| collisions.contains(&nexus_domain::catalog::normalize(name)));
            let variant = modifier_variant(&m.id);
            let name = crate::core_ui::name(m).to_owned();
            let identity = m.id.clone();
            list = list.child(
                button(t, false)
                    .id(format!("editor-palette-mod-{}", m.id))
                    .h(px(84.))
                    .overflow_hidden()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .tab_index(0)
                    .aria_label(format!("{} · {}", crate::core_ui::name(m), m.id))
                    .focus_visible(move |st| st.border_color(rgb(t.accent)))
                    .text_xs()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(self.palette_mod_art(
                        &m.id,
                        &m.data,
                        m.data["fusionLimit"].as_u64(),
                        artwork.rank(index),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .line_clamp(2)
                                    .text_color(rgb(crate::builds_mods_ui::rarity(&m.data)))
                                    .child(tr(
                                        if crate::i18n::is_english() || m.name_ru.is_empty() {
                                            m.name.clone()
                                        } else {
                                            m.name_ru.clone()
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .items_center()
                                    .child(crate::polarity_ui::icon(
                                        m.data["polarity"].as_str(),
                                        t.muted,
                                        14.,
                                    ))
                                    .child(
                                        div().text_size(px(10.)).text_color(rgb(t.muted)).child(
                                            format!(
                                                "{} {}",
                                                crate::i18n::choose("Ранг", "Rank"),
                                                m.data["fusionLimit"].as_u64().unwrap_or(0).min(20)
                                            ),
                                        ),
                                    ),
                            )
                            .when(duplicate, |row| {
                                row.child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(rgb(t.muted))
                                        .line_clamp(2)
                                        .child(variant),
                                )
                            }),
                    )
                    .tooltip({
                        let polarity = crate::polarity_ui::name(m.data["polarity"].as_str());
                        let details = crate::builds_mods_ui::palette_effects(&m.data);
                        move |_, cx| {
                            cx.new(|_| ModIdentityTooltip {
                                name: name.clone(),
                                id: identity.clone(),
                                polarity,
                                details: details.clone(),
                            })
                            .into()
                        }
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
        palette = palette.child(
            div()
                .id("editor-palette")
                .max_h(px(320.))
                .overflow_y_scroll()
                .track_scroll(&self.editor.mod_scroll)
                .child(list),
        );
        workspace = workspace
            .child(div().text_sm().child(crate::i18n::choose(
                "Моды конфигурации",
                "Configuration mods",
            )))
            .child(left);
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
            workspace = workspace.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xee8877))
                    .child(tr(e.clone())),
            );
        }
        let mut results = div().flex().flex_col().gap_2().min_w_0().child(
            div()
                .text_lg()
                .line_height(px(24.))
                .child(tr("Характеристики")),
        );
        let purpose = editor::focus_tags(&d.item, c);
        let focus_label = format!(
            "{} · {}",
            crate::i18n::choose("Метки", "Focus"),
            purpose.len()
        );
        let notes_label = if stats.warnings.is_empty() {
            crate::i18n::choose("Методика", "Calculation notes").to_owned()
        } else {
            format!(
                "{} · {}",
                crate::i18n::choose("Не учтено", "Unaccounted effects"),
                stats.warnings.len()
            )
        };
        // One compact disclosure row, not several rows of controls before the actual stats.
        results = results.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(
                    button(t, self.editor.inspector_focus_open)
                        .id("editor-inspector-focus")
                        .min_h(px(24.))
                        .px_2()
                        .py_1()
                        .text_xs()
                        .aria_expanded(self.editor.inspector_focus_open)
                        .child(format!(
                            "{focus_label} {}",
                            if self.editor.inspector_focus_open {
                                "⌄"
                            } else {
                                "›"
                            }
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editor.inspector_focus_open = !this.editor.inspector_focus_open;
                            cx.notify();
                        })),
                )
                .child(
                    button(t, self.editor.inspector_notes_open)
                        .id("editor-inspector-notes")
                        .min_h(px(24.))
                        .px_2()
                        .py_1()
                        .text_xs()
                        .aria_expanded(self.editor.inspector_notes_open)
                        .text_color(rgb(if stats.warnings.is_empty() {
                            t.muted
                        } else {
                            t.accent
                        }))
                        .child(format!(
                            "{notes_label} {}",
                            if self.editor.inspector_notes_open {
                                "⌄"
                            } else {
                                "›"
                            }
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editor.inspector_notes_open = !this.editor.inspector_notes_open;
                            cx.notify();
                        })),
                ),
        );
        if self.editor.inspector_focus_open {
            let mut purpose_row = div().flex().flex_wrap().gap_1().items_center().child(
                div().text_xs().text_color(rgb(t.muted)).child(
                    if c["nexusFocusOverride"].is_array() {
                        crate::i18n::choose("Метки вручную", "Manual focus")
                    } else {
                        crate::i18n::choose("Метки по характеристикам", "Focus by stats")
                    },
                ),
            );
            for key in editor::FOCUS_TAGS {
                let selected = purpose.contains(&key);
                purpose_row = purpose_row.child(
                    button(t, selected)
                        .id(format!("editor-purpose-{key}"))
                        .min_h(px(24.))
                        .px_2()
                        .py_1()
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
                    .min_h(px(24.))
                    .px_2()
                    .py_1()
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
            results = results.child(
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .p_2()
                    .child(purpose_row),
            );
        }
        if self.editor.inspector_notes_open {
            // Long conditional-mod warnings must remain readable but cannot expand the
            // entire page by dozens of lines. All source warnings are kept.
            let mut notes = div().flex().flex_col().gap_2().text_xs();
            if !stats.warnings.is_empty() {
                notes = notes.child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.accent))
                        .child(tr("Неполный расчёт эффектов")),
                );
                for warning in &stats.warnings {
                    notes = notes.child(
                        div()
                            .text_color(rgb(t.accent))
                            .child(tr(format!("Не учтено: {warning}"))),
                    );
                }
            }
            if !stats.applied.is_empty() {
                notes = notes.child(div().text_sm().child(tr("Учтённые усиления")));
                for applied in &stats.applied {
                    notes = notes.child(div().text_color(rgb(t.accent)).child(tr(applied.clone())));
                }
            }
            if !stats.mechanics.is_empty() {
                notes = notes.child(div().text_sm().text_color(rgb(t.muted)).child(
                    crate::i18n::choose(
                        "Специальные и сценарные эффекты",
                        "Special and scenario effects",
                    ),
                ));
                for mechanic in &stats.mechanics {
                    notes = notes.child(div().text_color(rgb(t.muted)).child(tr(mechanic.clone())));
                }
            }
            notes = notes.child(div().text_color(rgb(t.muted)).child(tr("Статы для выбранного ранга, если он подтверждён; иначе показана база каталога с предупреждением. Burst DPS: непрерывная стрельба, средний крит, без брони, сопротивлений, урона статусов и перезарядки. Условия/стаки заданы вручную; это активное состояние, не средний DPS за бой. Не оценка реального боя.")));
            notes = notes.child(div().text_color(rgb(t.muted)).child(tr(format!(
                "Правила: {} · текущие {}",
                d.rules,
                editor::RULES
            ))));
            results = results.child(
                div()
                    .id("editor-inspector-notes-scroll")
                    .max_h(px(172.))
                    .overflow_y_scroll()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .p_2()
                    .child(notes),
            );
        }
        // Attack mode stays near the values it changes; a single mode needs no redundant button.
        if let Some(a) = d.item.data["attacks"].as_array().filter(|a| a.len() > 1) {
            let mut attacks = div().flex().flex_wrap().gap_1();
            for (i, v) in a.iter().enumerate() {
                attacks = attacks.child(
                    button(t, c["attack"].as_u64().unwrap_or(0) == i as u64)
                        .id(("editor-attack", i))
                        .text_xs()
                        .min_h(px(24.))
                        .px_2()
                        .py_1()
                        .child(tr(v["name"].as_str().unwrap_or("Режим").to_owned()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.editor_change(
                                |_, c| {
                                    c["attack"] = i.into();
                                    Ok(())
                                },
                                cx,
                            );
                        })),
                );
            }
            results = results.child(attacks);
        }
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
        for (name, n, unit) in &stats.values {
            let baseline = base_stats
                .values
                .iter()
                .find(|(k, _, u)| k == name && u == unit)
                .map(|(_, v, _)| *v);
            results = results.child(build_stat_row(t, name, baseline, *n, unit));
        }
        if !stats.damage.is_empty() || !base_stats.damage.is_empty() {
            results = results
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(t.muted))
                        .child(crate::i18n::choose("Типы урона", "Damage types")),
                )
                .children(build_damage_rows(t, &base_stats, &stats));
        }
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
            .gap_2()
            .min_h_0()
            .h_full()
            .when(!self.compact, |el| el.w(px(288.)).flex_shrink_0())
            .when(self.compact, |el| el.w_full())
            .child(inspector_tabs.flex_shrink_0())
            .child(
                div()
                    .id("editor-inspector-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.editor.inspector_scroll)
                    .child(inspector_body),
            );
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap_2()
            .when(!self.compact || !self.editor.compact_inspector, |el| {
                el.child(
                    div()
                        .id("editor-workspace-scroll")
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.editor.workspace_scroll)
                        .child(workspace),
                )
            })
            .when(!self.compact || self.editor.compact_inspector, |el| {
                el.child(inspector)
            });
        root.child(body)
    }
}

fn saved_build_card_can_open(deleting: Option<&str>, confirmation: Option<&str>, id: &str) -> bool {
    deleting.is_none() && confirmation != Some(id)
}

#[cfg(test)]
mod saved_build_card_tests {
    use super::*;
    #[test]
    fn opening_cards_never_interrupts_pending_deletion() {
        assert!(saved_build_card_can_open(None, None, "a"));
        assert!(!saved_build_card_can_open(None, Some("a"), "a"));
        assert!(saved_build_card_can_open(None, Some("a"), "b"));
        assert!(!saved_build_card_can_open(Some("a"), None, "a"));
        assert!(!saved_build_card_can_open(Some("a"), Some("a"), "b"));
    }
}

#[cfg(test)]
mod palette_paging_tests {
    use super::*;
    #[test]
    fn all_compatible_mods_are_reachable() {
        let pages = mod_page_range(146, 0).1;
        let ids: Vec<_> = (0..pages)
            .flat_map(|page| mod_page_range(146, page).2)
            .collect();
        assert_eq!(ids, (0..146).collect::<Vec<_>>());
        assert_eq!(mod_page_range(0, usize::MAX), (0, 1, 0..0));
        assert_eq!(mod_page_range(146, usize::MAX), (6, 7, 144..146));
        assert_ne!(
            modifier_variant("/Lotus/Upgrades/Mods/Nemesis/AvatarSentientArmourMod"),
            modifier_variant("/Lotus/Upgrades/Mods/Warframe/AvatarResistanceOnDamageMod")
        );
    }
    #[test]
    fn same_visible_name_does_not_merge_distinct_mod_ids() {
        let fixture = |id: &str| CatalogItem {
            id: id.into(),
            name: "Adaptation".into(),
            name_ru: "Адаптация".into(),
            category: "mods".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({}),
        };
        let a = fixture("/Lotus/Upgrades/Mods/Nemesis/AvatarSentientArmourMod");
        let b = fixture("/Lotus/Upgrades/Mods/Warframe/AvatarResistanceOnDamageMod");
        let collisions = duplicate_mod_names(&[&a, &b]);
        assert!(collisions.contains("adaptation"));
        assert!(collisions.contains("адаптация"));
        assert!(duplicate_mod_names(&[&a, &a]).is_empty());
        assert_ne!(modifier_variant(&a.id), modifier_variant(&b.id));
    }
}
