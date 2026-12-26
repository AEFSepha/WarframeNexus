use crate::design_ui::{accessible_button, panel};
use crate::i18n::{child as tr, choose};
use crate::{
    Nexus,
    updates::{self, Available, Ready},
};
use gpui::{Context, Div, PathPromptOptions, div, prelude::*, rgb};
use nexus_glass::THEMES;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

enum Event {
    Checked(anyhow::Result<Option<Available>>),
    Progress(u64, u64),
    Downloaded(anyhow::Result<Ready>),
    Launched(anyhow::Result<()>),
}
pub(crate) struct UpdatesState {
    pub repository: String,
    pub auto_check: bool,
    auto_checked: bool,
    pub available: Option<Available>,
    ready: Option<Ready>,
    busy: bool,
    pub preparing: bool,
    preparation_started: Option<Instant>,
    status: String,
    error: Option<String>,
    progress: Option<(u64, u64)>,
    rx: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
}
impl UpdatesState {
    pub fn new(repository: String, auto_check: bool) -> Self {
        Self {
            repository,
            auto_check,
            auto_checked: false,
            available: None,
            ready: None,
            busy: false,
            preparing: false,
            preparation_started: None,
            status: "Проверка обновлений ещё не выполнялась".into(),
            error: None,
            progress: None,
            rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
    fn fail(&mut self, error: anyhow::Error) {
        self.busy = false;
        self.preparing = false;
        self.rx = None;
        self.preparation_started = None;
        self.progress = None;
        self.error = Some(format!("{error:#}"));
    }
}
fn runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

impl Nexus {
    fn apply_update_source(&mut self, cx: &mut Context<Self>) {
        if self.updates.busy {
            return;
        }
        let value = self.update_source_input.read(cx).text().trim().to_owned();
        let result = if value.is_empty() {
            Ok(String::new())
        } else {
            updates::repository(&value)
        };
        match result {
            Ok(repo) => {
                self.updates.repository = repo.clone();
                self.updates.available = None;
                self.updates.ready = None;
                self.updates.status = "Источник сохранён".into();
                self.updates.error = None;
                self.updates.auto_checked = true;
                self.update_source_input
                    .update(cx, |input, cx| input.set_text(repo, cx));
                self.save_preferences();
            }
            Err(error) => self.updates.error = Some(error.to_string()),
        }
        cx.notify();
    }
    fn check_updates(&mut self, cx: &mut Context<Self>) {
        if self.updates.busy {
            return;
        }
        if self.updates.repository.is_empty() {
            self.updates.error =
                Some("Сначала укажи репозиторий Nexus или выбери установщик из файла.".into());
            cx.notify();
            return;
        }
        self.updates.busy = true;
        self.updates.error = None;
        self.updates.status = "Проверяем новую версию…".into();
        self.updates.progress = None;
        let repo = self.updates.repository.clone();
        let (tx, rx) = mpsc::channel();
        self.updates.rx = Some(rx);
        std::thread::spawn(move || {
            let result = (|| runtime()?.block_on(updates::check(&repo)))();
            let _ = tx.send(Event::Checked(result));
        });
        cx.notify();
    }
    fn download_update(&mut self, cx: &mut Context<Self>) {
        if self.updates.busy {
            return;
        }
        let Some(update) = self.updates.available.clone() else {
            return;
        };
        self.updates.busy = true;
        self.updates.error = None;
        self.updates.status = "Загружаем установщик…".into();
        self.updates.progress = Some((0, update.size));
        self.updates.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.updates.cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.updates.rx = Some(rx);
        std::thread::spawn(move || {
            let result = (|| {
                runtime()?.block_on(updates::download(update, cancel, |done, total| {
                    let _ = tx.send(Event::Progress(done, total));
                }))
            })();
            let _ = tx.send(Event::Downloaded(result));
        });
        cx.notify();
    }
    fn choose_update_file(&mut self, cx: &mut Context<Self>) {
        if self.updates.busy {
            return;
        }
        self.updates.busy = true;
        self.updates.error = None;
        let result = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Выбрать установщик новой версии Nexus".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = result.await;
            let _ = this.update(cx, |this, cx| {
                this.updates.busy = false;
                match result {
                    Ok(Ok(Some(paths))) if paths.len() == 1 => {
                        this.updates.busy = true;
                        this.updates.status = "Проверяем установщик…".into();
                        let path = paths[0].clone();
                        let (tx, rx) = mpsc::channel();
                        this.updates.rx = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(Event::Downloaded(updates::local(&path)));
                        });
                    }
                    Ok(Ok(_)) => {}
                    _ => this.updates.error = Some("Не удалось выбрать установщик.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn install_update(&mut self, cx: &mut Context<Self>) {
        if self.updates.busy || self.updates.ready.is_none() {
            return;
        }
        self.updates.busy = true;
        self.updates.preparing = true;
        self.updates.preparation_started = Some(Instant::now());
        self.updates.error = None;
        self.updates.status = "Сохраняем изменения и готовим обновление…".into();
        cx.notify();
    }
    pub(crate) fn poll_updates(&mut self, cx: &mut Context<Self>) {
        if !self.updates.auto_checked && self.startup.finished {
            self.updates.auto_checked = true;
            if self.updates.auto_check
                && !self.updates.repository.is_empty()
                && self.startup.online != Some(false)
            {
                self.check_updates(cx);
            }
        }
        let events: Vec<_> = self
            .updates
            .rx
            .as_ref()
            .map(|r| r.try_iter().collect())
            .unwrap_or_default();
        for event in events {
            match event {
                Event::Checked(Ok(update)) => {
                    self.updates.busy = false;
                    self.updates.rx = None;
                    self.updates.status = if let Some(u) = &update {
                        format!("Доступна версия {}", u.version)
                    } else {
                        "Установлена последняя стабильная версия".into()
                    };
                    self.updates.available = update;
                }
                Event::Checked(Err(error))
                | Event::Downloaded(Err(error))
                | Event::Launched(Err(error)) => self.updates.fail(error),
                Event::Progress(done, total) => self.updates.progress = Some((done, total)),
                Event::Downloaded(Ok(ready)) => {
                    self.updates.busy = false;
                    self.updates.rx = None;
                    self.updates.progress = None;
                    self.updates.status = format!("Версия {} готова к установке", ready.version);
                    self.updates.ready = Some(ready);
                }
                Event::Launched(Ok(())) => {
                    crate::diagnostics::note(
                        "Update installer acknowledged readiness; exiting normally",
                    );
                    cx.quit();
                    return;
                }
            }
            cx.notify();
        }
        if self.updates.preparing && self.updates.rx.is_none() {
            if self
                .updates
                .preparation_started
                .is_some_and(|t| t.elapsed() > Duration::from_secs(90))
            {
                self.updates.fail(anyhow::anyhow!(
                    "Не удалось дождаться сохранения билда. Приложение остаётся открытым."
                ));
                cx.notify();
                return;
            }
            if self.editor.saving {
                return;
            }
            if self.editor.dirty {
                if let Some(error) = self.editor.error.clone() {
                    self.updates
                        .fail(anyhow::anyhow!("Сначала сохрани текущий билд: {error}"));
                    cx.notify();
                    return;
                }
                self.editor_save(cx);
                return;
            }
            let result = (|| -> anyhow::Result<_> {
                self.persist_preferences()?;
                let prefs = crate::settings_ui::path();
                let data = std::fs::canonicalize(
                    prefs
                        .parent()
                        .ok_or_else(|| anyhow::anyhow!("Не найдена папка данных"))?,
                )?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos();
                let backup = data
                    .join("backups")
                    .join(format!("before-update-{}-{stamp}", updates::CURRENT));
                std::fs::create_dir_all(&backup)?;
                std::fs::copy(prefs, backup.join("preferences.json"))?;
                for name in ["star-chart-access.json", "saved-farm-routes.json"] {
                    let source = data.join(name);
                    if source.is_file() {
                        std::fs::copy(source, backup.join(name))?;
                    }
                }
                let (tx, rx) = mpsc::channel();
                self.core
                    .commands
                    .send(nexus_data_sync::Command::PrepareUpdate {
                        backup: backup.join("nexus.sqlite3"),
                        reply: tx,
                    })?;
                let exe = std::env::current_exe()?;
                let directory = exe
                    .parent()
                    .ok_or_else(|| anyhow::anyhow!("Не найдена папка Nexus"))?
                    .to_path_buf();
                let ready = self
                    .updates
                    .ready
                    .clone()
                    .ok_or_else(|| anyhow::anyhow!("Установщик недоступен"))?;
                Ok((rx, ready, directory, data))
            })();
            match result {
                Err(error) => {
                    self.updates.fail(error);
                    cx.notify();
                }
                Ok((barrier, ready, directory, data)) => {
                    let (tx, rx) = mpsc::channel();
                    self.updates.rx = Some(rx);
                    std::thread::spawn(move || {
                        let result = (|| {
                            barrier
                                .recv_timeout(Duration::from_secs(90))
                                .map_err(|_| {
                                    anyhow::anyhow!("Не удалось дождаться резервной копии базы")
                                })?
                                .map_err(anyhow::Error::msg)?;
                            updates::launch(&ready, &directory, &data)
                        })();
                        let _ = tx.send(Event::Launched(result));
                    });
                }
            }
        }
    }
    pub(crate) fn update_preparation_view(&self) -> Div {
        let t = THEMES[self.theme];
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .p_5()
            .gap_4()
            .font_family(self.preview_font_family())
            .bg(rgb(t.background))
            .text_color(rgb(t.foreground))
            .child(
                div()
                    .text_2xl()
                    .line_height(gpui::px(32.))
                    .child(tr("Готовим обновление Nexus")),
            )
            .child(tr("Сохраняем твои данные и открываем установщик…"))
    }
    pub(crate) fn updates_view(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let busy = self.updates.busy;
        let mut view=panel(t).w_full().gap_3().child(div().text_lg().line_height(gpui::px(24.)).child(tr("Обновления приложения")))
            .child(div().text_sm().text_color(rgb(t.muted)).child(tr(format!("Warframe Nexus {} · Windows x64",updates::CURRENT))))
            .child(div().text_sm().child(tr(if self.updates.repository.is_empty(){"Источник обновлений пока не подключён. Его можно указать после создания репозитория.".to_owned()}else{self.updates.status.clone()})))
            .child(div().text_sm().text_color(rgb(t.muted)).child(choose("Репозиторий обновлений","Update repository")))
            .child(tr(self.update_source_input.clone()))
            .child(div().flex().flex_wrap().gap_2()
                .child(accessible_button(t,false,"update-source-save",choose("Сохранить источник","Save source")).opacity(if busy{0.5}else{1.}).tab_stop(!busy).child(tr("Сохранить источник")).on_click(cx.listener(|this,_,_,cx|this.apply_update_source(cx))))
                .child(accessible_button(t,false,"check-app-update",choose("Проверить обновления","Check updates")).opacity(if busy{0.5}else{1.}).tab_stop(!busy).child(tr("Проверить обновления")).on_click(cx.listener(|this,_,_,cx|this.check_updates(cx))))
                .child(accessible_button(t,false,"local-app-update",choose("Из файла…","From file…")).opacity(if busy{0.5}else{1.}).tab_stop(!busy).child(tr("Из файла…")).on_click(cx.listener(|this,_,_,cx|this.choose_update_file(cx)))))
            .child(accessible_button(t,self.updates.auto_check,"auto-app-update",choose("Проверять при запуске","Check on startup")).child(tr(if self.updates.auto_check{"✓ Проверять при запуске"}else{"Проверять при запуске"})).on_click(cx.listener(|this,_,_,cx|{this.updates.auto_check = !this.updates.auto_check;this.save_preferences();cx.notify();})))
            .child(div().text_xs().text_color(rgb(t.muted)).child(tr("Новая версия устанавливается только по твоей команде. Коллекция, билды и настройки сохраняются; перед обновлением создаётся копия базы.")));
        if let Some((done, total)) = self.updates.progress {
            let percent = done
                .saturating_mul(100)
                .checked_div(total)
                .unwrap_or(0)
                .min(100);
            view = view
                .child(div().text_sm().child(if total == 0 {
                    format!(
                        "{} {:.1} {}",
                        choose("Загружено:", "Downloaded:"),
                        done as f64 / 1048576.,
                        choose("МБ", "MB")
                    )
                } else {
                    format!(
                        "{} {percent}% · {:.1} / {:.1} {}",
                        choose("Загрузка:", "Downloading:"),
                        done as f64 / 1048576.,
                        total as f64 / 1048576.,
                        choose("МБ", "MB")
                    )
                }))
                .child(
                    accessible_button(
                        t,
                        false,
                        "cancel-app-download",
                        choose("Отменить загрузку", "Cancel download"),
                    )
                    .child(tr("Отменить загрузку"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.updates.cancel.store(true, Ordering::Relaxed);
                        cx.notify();
                    })),
                );
        }
        if let Some(update) = &self.updates.available {
            let page = update.page.clone();
            view = view
                .child(
                    div()
                        .text_color(rgb(t.accent))
                        .child(tr(format!("Новая версия {}", update.version))),
                )
                .when(!update.notes.is_empty(), |el| {
                    el.child(div().text_sm().child(tr(update.notes.clone())))
                })
                .child(
                    accessible_button(
                        t,
                        false,
                        "open-update-release",
                        choose("Открыть страницу релиза", "Open release page"),
                    )
                    .child(tr("Открыть страницу релиза ↗"))
                    .on_click(move |_, _, cx| cx.open_url(&page)),
                )
                .when(self.updates.ready.is_none(), |el| {
                    el.child(
                        accessible_button(
                            t,
                            true,
                            "download-app-update",
                            choose("Загрузить обновление", "Download update"),
                        )
                        .tab_stop(!busy)
                        .opacity(if busy { 0.5 } else { 1. })
                        .child(tr("Загрузить обновление"))
                        .on_click(cx.listener(|this, _, _, cx| this.download_update(cx))),
                    )
                });
        }
        if let Some(ready) = &self.updates.ready {
            view = view
                .child(div().text_sm().child(tr(format!(
                    "Версия {} проверена и готова к установке",
                    ready.version
                ))))
                .child(
                    accessible_button(
                        t,
                        true,
                        "install-app-update",
                        choose("Установить и перезапустить", "Install and restart"),
                    )
                    .opacity(if busy { 0.5 } else { 1. })
                    .tab_stop(!busy)
                    .child(tr("Установить и перезапустить"))
                    .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
                );
        }
        if let Some(error) = &self.updates.error {
            view = view.child(
                div()
                    .text_sm()
                    .text_color(rgb(t.accent))
                    .child(tr(error.clone())),
            );
        }
        view
    }
}
