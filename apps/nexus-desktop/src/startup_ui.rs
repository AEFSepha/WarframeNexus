use crate::Nexus;
use crate::design_ui::button;
use crate::i18n::child as tr;
use gpui::{
    Animation, AnimationExt, Context, Div, PathBuilder, Window, canvas, div, point, prelude::*, px,
    rgb, rgba,
};
use nexus_data_sync::startup::StartupEvent;
use nexus_glass::{THEMES, Theme};
use std::time::{Duration, Instant};

pub(crate) struct StartupState {
    began: Instant,
    pub ready: bool,
    pub finished: bool,
    pub dismissed: bool,
    pub online: Option<bool>,
    pub completed: usize,
    pub failures: usize,
    pub status: String,
    catalog_progress: f32,
    preparing_views: bool,
    pub sources: Vec<(&'static str, bool)>,
    finished_at: Option<Instant>,
    reveal_started: Option<Instant>,
}
impl Default for StartupState {
    fn default() -> Self {
        Self {
            began: Instant::now(),
            ready: false,
            finished: false,
            dismissed: false,
            online: None,
            completed: 0,
            failures: 0,
            status: "Открываем сохранённые данные…".into(),
            catalog_progress: 0.,
            preparing_views: false,
            sources: Vec::new(),
            finished_at: None,
            reveal_started: None,
        }
    }
}
// Keep the launch screen until every job has completed or fallen back to cache.
fn show_splash(
    ready: bool,
    dismissed: bool,
    finished: bool,
    elapsed: Duration,
    settled: Duration,
) -> bool {
    !dismissed
        && (!ready
            || !finished
            || elapsed < Duration::from_millis(400)
            || settled < Duration::from_millis(450))
}
impl StartupState {
    pub fn reveal(&mut self) -> bool {
        self.reveal_started
            .get_or_insert_with(Instant::now)
            .elapsed()
            < Duration::from_millis(650)
    }
    pub fn needs_frame(&self) -> bool {
        self.visible()
            || self
                .reveal_started
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
    }
    pub fn visible(&self) -> bool {
        show_splash(
            self.ready,
            self.dismissed,
            self.finished,
            self.began.elapsed(),
            self.finished_at.map(|t| t.elapsed()).unwrap_or_default(),
        )
    }
    fn message(&self, has_cache: bool) -> &'static str {
        if !self.ready {
            "Запускаем Nexus…"
        } else if !self.finished && self.preparing_views {
            "Подготавливаем разделы…"
        } else if !self.finished {
            match self.online {
                Some(true) => "Обновляем данные…",
                Some(false) => "Проверяем источники и сохранённые данные…",
                None => "Проверяем обновления…",
            }
        } else if self.online == Some(false) {
            if has_cache {
                "Готово · сохранённые данные доступны"
            } else {
                "Данные пока недоступны"
            }
        } else if self.failures > 0 {
            "Готово · часть данных обновим позже"
        } else {
            "Всё готово"
        }
    }
    pub fn percent(&self) -> u32 {
        if self.finished {
            return 100;
        }
        let others = self
            .sources
            .iter()
            .filter(|(label, _)| *label != "Каталог и переводы")
            .count();
        let catalog = if self
            .sources
            .iter()
            .any(|(label, _)| *label == "Каталог и переводы")
        {
            1.
        } else {
            self.catalog_progress
        };
        let resolved = if self.preparing_views {
            (others as f32 + catalog).max(5.)
        } else {
            others as f32 + catalog
        };
        ((resolved / 6. * 100.).floor() as u32).min(99)
    }
    pub fn event(&mut self, event: StartupEvent) {
        match event {
            StartupEvent::CatalogProgress { completed, total } => {
                if total > 0 {
                    self.catalog_progress = self
                        .catalog_progress
                        .max(completed as f32 / total as f32)
                        .min(1.);
                }
            }
            StartupEvent::Network(online) => {
                self.online = Some(online);
                self.status = if online {
                    "Источники доступны · обновляем данные"
                } else {
                    "Проверяем источники независимо · используем сохранённые данные при сбое"
                }
                .into();
            }
            StartupEvent::PreparingViews { offline } => {
                self.preparing_views = true;
                self.online = Some(!offline);
                self.status =
                    "Подготавливаем разделы из полученных снимков и локальной базы".into();
            }
            StartupEvent::Step { label, success } => {
                if !self.sources.iter().any(|(name, _)| *name == label) {
                    self.sources.push((label, success));
                }
                self.completed = self.sources.len();
                if !success {
                    self.failures += 1;
                }
                self.status = format!(
                    "{label} · {}",
                    if success {
                        "обновлено"
                    } else {
                        "используем предыдущие данные"
                    }
                );
            }
            StartupEvent::Finished { offline, failures } => {
                self.online = Some(!offline);
                self.finished = true;
                self.finished_at = Some(Instant::now());
                self.failures = failures;
                self.status = if offline {
                    "Нет связи с источниками · доступны данные прошлого обновления".into()
                } else if failures > 0 {
                    format!(
                        "Обновление завершено · {failures} источников недоступны, сохранён предыдущий кеш"
                    )
                } else {
                    "Все общие данные обновлены".into()
                };
            }
        }
    }
}
// Match the icon geometry at display resolution, avoiding an enlarged taskbar bitmap.
fn paint_emblem(
    center: gpui::Point<gpui::Pixels>,
    size: f32,
    theme: Theme,
    phase: f32,
    window: &mut Window,
) {
    let unit = size / 64.;
    let alpha = ((0.9 + 0.1 * (phase * std::f32::consts::PI).sin().powi(2)) * 255.) as u32;
    let ink = rgba((theme.accent << 8) | alpha);
    for (radius, mut path, color) in [
        (
            26. * unit,
            PathBuilder::fill(),
            rgba((theme.background << 8) | 0xff),
        ),
        (24. * unit, PathBuilder::stroke(px(2. * unit)), ink),
    ] {
        path.move_to(point(center.x, center.y - px(radius)));
        path.line_to(point(center.x + px(radius), center.y));
        path.line_to(point(center.x, center.y + px(radius)));
        path.line_to(point(center.x - px(radius), center.y));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
    let mut monogram = PathBuilder::stroke(px(2. * unit));
    let offset = px(10. * unit);
    monogram.move_to(point(center.x - offset, center.y + offset));
    monogram.line_to(point(center.x - offset, center.y - offset));
    monogram.line_to(point(center.x + offset, center.y + offset));
    monogram.line_to(point(center.x + offset, center.y - offset));
    if let Ok(path) = monogram.build() {
        window.paint_path(path, ink);
    }
}

impl Nexus {
    pub(crate) fn reveal_main(
        &mut self,
        main: impl IntoElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let reveal = self.startup.reveal() && !cx.reduce_motion();
        div()
            .relative()
            .size_full()
            .child(main)
            .when(reveal, |root| {
                root.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .child(self.startup_view(window, cx))
                        .with_animation(
                            "startup-to-main",
                            Animation::new(Duration::from_millis(650))
                                .with_easing(|t| t * t * (3. - 2. * t)),
                            |el, delta| el.opacity(1. - delta),
                        ),
                )
            })
            .into_any_element()
    }
    pub(crate) fn startup_view(&self, window: &Window, _cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let percent = self.startup.percent();
        let short = window.viewport_size().height < px(650.);
        let logo_size = if short { 112. } else { 184. };
        let halo_size = if short { 224. } else { 352. };
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_5()
            .font_family(self.preview_font_family())
            .text_color(rgb(t.foreground))
            .bg(rgba((t.background << 8) | 0xff))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .id("startup-drag")
                            .flex_1()
                            .h(px(48.))
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .text_color(rgb(t.accent))
                            .child(tr("WARFRAME NEXUS")),
                    )
                    .child(
                        button(t, false)
                            .id("startup-close")
                            .child(tr("×"))
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(
                div()
                    .id("startup-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .min_h_full()
                            .py_2()
                            .gap(if short { px(8.) } else { px(20.) })
                            .child(
                                div()
                                    .relative()
                                    .size(px(halo_size))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .with_animation(
                                        "startup-logo",
                                        Animation::new(Duration::from_millis(4200))
                                            .repeat_synced()
                                            .with_max_fps(if self.performance { 30. } else { 60. }),
                                        move |el, delta| {
                                            el.child(
                                                canvas(
                                                    |_, _, _| (),
                                                    move |bounds, (), window, _| {
                                                        let center = bounds.center();
                                                        for wave in 0..3 {
                                                            let phase =
                                                                (delta + wave as f32 / 3.).fract();
                                                            // Begin at the emblem edge; fade at both ends
                                                            // so wrapping the phase never produces a flash.
                                                            let radius = logo_size * 0.375
                                                                + (halo_size * 0.5
                                                                    - 4.
                                                                    - logo_size * 0.375)
                                                                    * (phase
                                                                        * phase
                                                                        * (3. - 2. * phase));
                                                            let alpha = (0.32
                                                                * (phase * std::f32::consts::PI)
                                                                    .sin()
                                                                    .powi(2)
                                                                * 255.)
                                                                as u32;
                                                            let mut path =
                                                                PathBuilder::stroke(px(1.));
                                                            path.move_to(point(
                                                                center.x,
                                                                center.y - px(radius),
                                                            ));
                                                            path.line_to(point(
                                                                center.x + px(radius),
                                                                center.y,
                                                            ));
                                                            path.line_to(point(
                                                                center.x,
                                                                center.y + px(radius),
                                                            ));
                                                            path.line_to(point(
                                                                center.x - px(radius),
                                                                center.y,
                                                            ));
                                                            path.close();
                                                            if let Ok(path) = path.build() {
                                                                window.paint_path(
                                                                    path,
                                                                    rgba((t.accent << 8) | alpha),
                                                                );
                                                            }
                                                        }
                                                        paint_emblem(
                                                            center, logo_size, t, delta, window,
                                                        );
                                                    },
                                                )
                                                .absolute()
                                                .top_0()
                                                .left_0()
                                                .size_full(),
                                            )
                                        },
                                    ),
                            )
                            .child(
                                div()
                                    .text_3xl()
                                    .text_color(rgb(t.accent))
                                    .child(tr("NEXUS")),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(t.muted))
                                    .child(tr(self.startup.message(self.core.stats.count > 0))),
                            )
                            .child(
                                div()
                                    .text_2xl()
                                    .line_height(gpui::px(32.))
                                    .text_color(rgb(t.accent))
                                    .child(tr(format!("{percent}%"))),
                            )
                            .child(
                                div()
                                    .w(px(320.))
                                    .h(px(5.))
                                    .rounded_md()
                                    .bg(rgba(t.border))
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_md()
                                            .bg(rgb(t.accent))
                                            .w(px(3.2 * percent as f32)),
                                    ),
                            ),
                    ),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reveal_runs_once_and_stops_requesting_frames() {
        let mut state = StartupState {
            ready: true,
            finished: true,
            dismissed: true,
            ..Default::default()
        };
        assert!(state.reveal());
        assert!(state.needs_frame());
        let start = Instant::now() - Duration::from_secs(2);
        state.reveal_started = Some(start);
        assert!(!state.reveal());
        assert_eq!(state.reveal_started, Some(start));
        assert!(!state.needs_frame());
    }
    #[test]
    fn launch_waits_for_all_jobs_and_briefly_shows_completion() {
        assert!(show_splash(
            true,
            false,
            false,
            Duration::from_secs(90),
            Duration::ZERO
        ));
        assert!(show_splash(
            true,
            false,
            true,
            Duration::from_secs(30),
            Duration::from_millis(100)
        ));
        assert!(!show_splash(
            true,
            false,
            true,
            Duration::from_secs(30),
            Duration::from_millis(500)
        ));
        assert!(show_splash(
            false,
            false,
            true,
            Duration::from_secs(3),
            Duration::from_secs(1)
        ));
        assert!(!show_splash(
            false,
            true,
            false,
            Duration::ZERO,
            Duration::ZERO
        ));
    }
    #[test]
    fn source_progress_is_monotonic_and_failure_does_not_claim_success() {
        let mut s = StartupState {
            ready: true,
            ..Default::default()
        };
        s.event(StartupEvent::CatalogProgress {
            completed: 10,
            total: 20,
        });
        assert_eq!(s.percent(), 8);
        s.event(StartupEvent::Step {
            label: "Состояние мира",
            success: true,
        });
        assert_eq!(s.percent(), 25);
        s.event(StartupEvent::Step {
            label: "Состояние мира",
            success: true,
        });
        assert_eq!(s.percent(), 25);
        s.event(StartupEvent::CatalogProgress {
            completed: 1,
            total: 20,
        });
        assert_eq!(s.percent(), 25);
        s.event(StartupEvent::Step {
            label: "Каталог и переводы",
            success: false,
        });
        assert_eq!(s.percent(), 33);
        s.event(StartupEvent::PreparingViews { offline: false });
        assert_eq!(s.percent(), 83);
        assert!(!s.finished);
        assert_eq!(s.message(true), "Подготавливаем разделы…");
        s.event(StartupEvent::Finished {
            offline: false,
            failures: 1,
        });
        assert_eq!(s.percent(), 100);
        assert_eq!(s.failures, 1);
        assert!(s.status.contains("предыдущий"));
    }
}
