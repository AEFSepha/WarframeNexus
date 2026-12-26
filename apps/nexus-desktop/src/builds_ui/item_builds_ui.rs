//! A separate item-scoped community list; never mutate the global build search.
use super::{BuildCommand, Command, Page, Query, Snapshot, Sort, ViewSource, display_date, now};
use crate::{
    Nexus,
    design_ui::{button, panel},
    i18n::choose,
};
use gpui::{Context, Div, div, prelude::*, px, rgb, rgba};
use nexus_domain::catalog::CatalogItem;
use nexus_glass::THEMES;

// BuildCommand::List shares the transport with the global list. A reserved
// high bit identifies item-list replies, including errors without a query.
pub(super) const ITEM_BUILD_LIST_GENERATION: u64 = 1 << 63;

#[derive(Default)]
pub(super) struct ItemBuildsState {
    query: Option<Query>,
    snapshot: Option<Snapshot<Page>>,
    // Bounded per-item/page snapshots keep immediate return scroll stable,
    // even after exploring another equipment page from a build.
    cache: std::collections::BTreeMap<(String, usize), Snapshot<Page>>,
    generation: u64,
    loading: bool,
    warning: Option<String>,
}

fn item_query(id: &str, page: usize) -> Query {
    Query {
        item: Some(id.to_owned()),
        sort: Sort::Newest,
        page: page.clamp(1, 500),
        ..Query::default()
    }
}

fn next_generation(previous: u64) -> u64 {
    ITEM_BUILD_LIST_GENERATION
        | ((previous & !ITEM_BUILD_LIST_GENERATION).wrapping_add(1) & !ITEM_BUILD_LIST_GENERATION)
}

impl ItemBuildsState {
    fn accepts(&self, generation: u64, query: &Query) -> bool {
        generation == self.generation && self.query.as_ref() == Some(query)
    }

    fn accepts_page(query: &Query, page: &Page) -> bool {
        page.page == query.page
            && page.limit == 24
            && page.builds.len() <= page.limit
            && page.builds.len() <= page.total
            && query
                .item
                .as_ref()
                .is_some_and(|id| page.builds.iter().all(|b| &b.item_id == id))
    }
}
impl Nexus {
    pub(crate) fn item_build_page(&self, id: &str) -> usize {
        self.builds
            .item_list
            .query
            .as_ref()
            .filter(|q| q.item.as_deref() == Some(id))
            .map_or(1, |q| q.page)
    }

    pub(crate) fn ensure_item_builds(&mut self, id: String, page: usize, cx: &mut Context<Self>) {
        let query = item_query(&id, page);
        let state = &self.builds.item_list;
        if state.query.as_ref() != Some(&query)
            || (!state.loading
                && state.warning.is_none()
                && state.snapshot.as_ref().is_none_or(|s| s.stale(now(), 300)))
        {
            self.load_item_builds(id, page, false, cx);
        }
    }

    fn load_item_builds(&mut self, id: String, page: usize, force: bool, cx: &mut Context<Self>) {
        let state = &mut self.builds.item_list;
        let query = item_query(&id, page);
        if state.loading && state.query.as_ref() == Some(&query) {
            return;
        }
        if state.query.as_ref() != Some(&query) {
            state.snapshot = state.cache.get(&(id, query.page)).cloned();
        }
        state.query = Some(query.clone());
        state.generation = next_generation(state.generation);
        state.loading = true;
        state.warning = None;
        if self
            .core
            .commands
            .send(Command::Builds(BuildCommand::List {
                generation: state.generation,
                query,
                force,
            }))
            .is_err()
        {
            state.loading = false;
            state.warning =
                Some(choose("Сервис билдов недоступен", "Build service unavailable").into());
        }
        cx.notify();
    }

    pub(super) fn item_builds_result(
        &mut self,
        generation: u64,
        query: Query,
        snapshot: Snapshot<Page>,
        warning: Option<String>,
    ) {
        if !self.builds.item_list.accepts(generation, &query) {
            return;
        }
        self.builds.item_list.loading = false;
        if !ItemBuildsState::accepts_page(&query, &snapshot.data) {
            self.builds.item_list.warning = Some(
                choose(
                    "Источник вернул записи другого предмета или страницы.",
                    "The source returned a different item or page.",
                )
                .into(),
            );
            return;
        }
        for summary in &snapshot.data.builds {
            self.builds
                .observe_views(summary, snapshot.fetched_at, ViewSource::List);
        }
        let state = &mut self.builds.item_list;
        if let Some(id) = query.item {
            let key = (id, query.page);
            state.cache.insert(key.clone(), snapshot.clone());
            if state.cache.len() > 16
                && let Some(oldest) = state
                    .cache
                    .iter()
                    .filter(|(k, _)| **k != key)
                    .min_by_key(|(_, value)| value.fetched_at)
                    .map(|(k, _)| k.clone())
            {
                state.cache.remove(&oldest);
            }
        }
        state.snapshot = Some(snapshot);
        state.warning = warning;
    }

    pub(super) fn item_builds_error(&mut self, generation: u64, message: String) {
        let state = &mut self.builds.item_list;
        if state.generation == generation {
            state.loading = false;
            // Do not discard a previously verified page for this exact query.
            state.warning = Some(message);
        }
    }

    pub(super) fn can_open_item_build(&self, id: &str, slug: &str) -> bool {
        let state = &self.builds.item_list;
        self.core.full_page
            && self.core.detail_tab == 3
            && self
                .core
                .selected
                .as_ref()
                .is_some_and(|item| item.id == id)
            && state
                .query
                .as_ref()
                .is_some_and(|q| q.item.as_deref() == Some(id))
            && state.snapshot.as_ref().is_some_and(|snapshot| {
                snapshot
                    .data
                    .builds
                    .iter()
                    .any(|b| b.item_id == id && b.slug == slug)
            })
    }

    fn item_build_pager(
        &self,
        item_id: &str,
        page: usize,
        total_pages: usize,
        where_: &'static str,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = THEMES[self.theme];
        let mut row = div().flex().flex_wrap().gap_2().items_center();
        for (next_page, enabled, direction) in [
            (page.saturating_sub(1).max(1), page > 1 && !disabled, "prev"),
            (
                (page + 1).min(500),
                page < total_pages && page < 500 && !disabled,
                "next",
            ),
        ] {
            let item_id = item_id.to_owned();
            let mut action = button(t, false)
                .id(format!("item-build-page-{where_}-{direction}"))
                .text_xs()
                .child(if direction == "prev" {
                    choose("← Назад", "← Previous")
                } else {
                    choose("Далее →", "Next →")
                })
                .opacity(if enabled { 1.0 } else { 0.42 })
                .tab_stop(enabled);
            if enabled {
                action = action.on_click(cx.listener(move |this, _, _, cx| {
                    this.load_item_builds(item_id.clone(), next_page, false, cx);
                    this.core.full_scroll.set_offset(Default::default());
                }));
            }
            row = row.child(action);
        }
        row.child(
            div()
                .text_xs()
                .text_color(rgb(t.muted))
                .child(format!("{page} / {total_pages}")),
        )
    }

    pub(crate) fn item_community_builds(&self, item: &CatalogItem, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let id = item.id.clone();
        let state = &self.builds.item_list;
        let matches = state
            .query
            .as_ref()
            .is_some_and(|q| q.item.as_deref() == Some(id.as_str()));
        let loading = matches && state.loading;
        let page = self.item_build_page(&id);
        let mut header = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_lg()
                            .child(choose("Билды сообщества", "Community builds")),
                    )
                    .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                        "Только этот предмет · новые публикации",
                        "This exact item · newest publications",
                    ))),
            );
        let refresh_id = id.clone();
        let mut refresh = button(t, false)
            .id("item-builds-refresh")
            .text_xs()
            .child(if loading {
                choose("Обновление…", "Refreshing…")
            } else {
                choose("Обновить", "Refresh")
            })
            .opacity(if loading { 0.55 } else { 1.0 })
            .tab_stop(!loading);
        if !loading {
            refresh = refresh.on_click(cx.listener(move |this, _, _, cx| {
                this.load_item_builds(refresh_id.clone(), page, true, cx)
            }));
        }
        header = header.child(refresh);
        let mut root = panel(t).gap_3().child(header);
        if let Some(warning) = state.warning.as_ref().filter(|_| matches) {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(warning.clone()),
            );
        }
        let Some(snapshot) = state.snapshot.as_ref().filter(|_| matches) else {
            return root.child(
                div()
                    .py_2()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(if loading {
                        choose(
                            "Загружаем билды этого предмета…",
                            "Loading builds for this item…",
                        )
                    } else {
                        choose(
                            "Список недоступен. Нажми «Обновить», чтобы повторить запрос.",
                            "No list available. Refresh to retry.",
                        )
                    }),
            );
        };
        let page = &snapshot.data;
        let total_pages = page.total.div_ceil(page.limit).max(1);
        root = root.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .justify_between()
                .items_center()
                .child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                    "{} {} · {}",
                    choose("Найдено", "Found"),
                    page.total,
                    crate::live_ui::age(snapshot.fetched_at)
                )))
                .child(self.item_build_pager(&id, page.page, total_pages, "top", loading, cx)),
        );
        if total_pages > 500 {
            root = root.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Источник поддерживает до 500 страниц выдачи.",
                "The source supports up to 500 result pages.",
            )));
        }
        if snapshot.stale(now(), 300) {
            root = root.child(div().text_xs().text_color(rgb(t.accent)).child(choose(
                "Сохранённый снимок; обнови для проверки новых публикаций.",
                "Saved snapshot; refresh to check for new publications.",
            )));
        }
        if page.builds.is_empty() {
            root = root.child(
                div()
                    .py_2()
                    .text_sm()
                    .text_color(rgb(t.muted))
                    .child(choose(
                        "Для этого предмета нет публичных билдов на выбранной странице.",
                        "No public builds for this item on the selected page.",
                    )),
            );
        }
        for b in &page.builds {
            let slug = b.slug.clone();
            let id = id.clone();
            let author = b
                .organization
                .as_ref()
                .map_or_else(|| b.author.clone(), |org| format!("{} · {org}", b.author));
            let views = self
                .builds
                .view_label(b, snapshot.fetched_at, ViewSource::List);
            let mut meta = format!(
                "{} {} · {} {} · {} {}",
                choose("Формы:", "Forma:"),
                b.forma,
                choose("Голоса:", "Votes:"),
                b.likes,
                choose("Просмотры:", "Views:"),
                views
            );
            if b.guide {
                meta.push_str(choose(" · есть гайд", " · guide"));
            }
            if b.shards && b.category == "warframes" {
                meta.push_str(choose(" · осколки", " · shards"));
            }
            let date = if b.updated_ms != b.created_ms {
                format!(
                    "{} {} · {} {}",
                    choose("Опубликован", "Published"),
                    display_date(b.created_ms),
                    choose("Обновлён", "Updated"),
                    display_date(b.updated_ms)
                )
            } else {
                format!(
                    "{} {}",
                    choose("Опубликован", "Published"),
                    display_date(b.created_ms)
                )
            };
            root = root.child(
                div()
                    .id(format!("item-build-open-{slug}"))
                    .role(gpui::Role::Button)
                    .aria_label(format!(
                        "{}: {}",
                        choose("Открыть билд", "Open build"),
                        b.title
                    ))
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .gap_2()
                    .items_center()
                    .p_3()
                    .min_w_0()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba(t.border))
                    .hover(move |el| el.bg(rgba((t.foreground << 8) | 0x0c)))
                    .focus_visible(move |el| el.border_color(rgb(t.accent)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.build_open_from_item(id.clone(), slug.clone(), cx)
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .line_height(px(20.))
                                    .line_clamp(2)
                                    .child(b.title.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .line_clamp(1)
                                    .child(author),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .line_clamp(2)
                                    .child(date),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(t.foreground))
                                    .line_clamp(2)
                                    .child(meta),
                            ),
                    )
                    .child(div().flex_shrink_0().text_color(rgb(t.accent)).child("→")),
            );
        }
        if page.builds.len() > 5 {
            root = root.child(self.item_build_pager(
                &id,
                page.page,
                total_pages,
                "bottom",
                loading,
                cx,
            ));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_item_query_is_independent_and_newest() {
        let global = Query {
            search: "nova".into(),
            sort: Sort::Popular,
            page: 5,
            ..Query::default()
        };
        let item = item_query("/Lotus/Test", 3);
        assert!(item.validate());
        assert_eq!(item.item.as_deref(), Some("/Lotus/Test"));
        assert_eq!(item.sort, Sort::Newest);
        assert!(item.search.is_empty() && item.category.is_empty() && !item.guide);
        assert_eq!(item.page, 3);
        assert_eq!(global.search, "nova");
        assert_eq!(global.page, 5);
        assert_eq!(item_query("/Lotus/Test", 0).page, 1);
        assert_eq!(item_query("/Lotus/Test", usize::MAX).page, 500);
    }

    #[test]
    fn replies_are_isolated_by_generation_exact_item_and_page() {
        let query = item_query("/Lotus/Test", 2);
        let generation = next_generation(0);
        let state = ItemBuildsState {
            query: Some(query.clone()),
            generation,
            ..Default::default()
        };
        assert_eq!(
            generation & ITEM_BUILD_LIST_GENERATION,
            ITEM_BUILD_LIST_GENERATION
        );
        assert_ne!(generation, next_generation(generation));
        assert!(state.accepts(generation, &query));
        assert!(!state.accepts(generation + 1, &query));
        assert!(!state.accepts(generation, &item_query("/Lotus/Other", 2)));
        assert!(!state.accepts(generation, &item_query("/Lotus/Test", 1)));
        assert!(ItemBuildsState::accepts_page(
            &query,
            &Page {
                builds: vec![],
                total: 0,
                page: 2,
                limit: 24
            }
        ));
        assert!(!ItemBuildsState::accepts_page(
            &query,
            &Page {
                builds: vec![],
                total: 0,
                page: 1,
                limit: 24
            }
        ));
    }
}
