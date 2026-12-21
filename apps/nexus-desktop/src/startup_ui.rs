use crate::Nexus;
use crate::i18n::child as tr;
use gpui::{Animation, AnimationExt, Context, Div, Window, div, img, prelude::*, px, rgb, rgba};
use nexus_data_sync::startup::StartupEvent;
use nexus_glass::{THEMES, button};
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
    pub sources: Vec<(&'static str, bool)>,
    finished_at: Option<Instant>,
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
            sources: Vec::new(),
            finished_at: None,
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
        } else if !self.finished {
            match self.online {
                Some(true) => "Обновляем данные…",
                Some(false) => "Открываем сохранённые данные…",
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
        (((others as f32 + catalog) / 5. * 100.).floor() as u32).min(99)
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
                    "Источники недоступны · открываем сохранённые данные"
                }
                .into();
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
impl Nexus {
    pub(crate) fn startup_view(&self, window: &Window, _cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let percent = self.startup.percent();
        let short = window.viewport_size().height < px(650.);
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_5()
            .font_family("Segoe UI")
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
                                    .child(img(self.icon.clone()).size(px(if short {
                                        64.
                                    } else {
                                        112.
                                    })))
                                    .with_animation(
                                        "startup-logo",
                                        Animation::new(Duration::from_millis(1600)).repeat(),
                                        |el, delta| {
                                            el.opacity(
                                                0.55 + 0.45 * (delta * std::f32::consts::PI).sin(),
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
        let mut s = StartupState::default();
        s.event(StartupEvent::CatalogProgress {
            completed: 10,
            total: 20,
        });
        assert_eq!(s.percent(), 10);
        s.event(StartupEvent::Step {
            label: "Состояние мира",
            success: true,
        });
        assert_eq!(s.percent(), 30);
        s.event(StartupEvent::Step {
            label: "Состояние мира",
            success: true,
        });
        assert_eq!(s.percent(), 30);
        s.event(StartupEvent::CatalogProgress {
            completed: 1,
            total: 20,
        });
        assert_eq!(s.percent(), 30);
        s.event(StartupEvent::Step {
            label: "Каталог и переводы",
            success: false,
        });
        assert_eq!(s.percent(), 40);
        s.event(StartupEvent::Finished {
            offline: false,
            failures: 1,
        });
        assert_eq!(s.percent(), 100);
        assert_eq!(s.failures, 1);
        assert!(s.status.contains("предыдущий"));
    }
}
