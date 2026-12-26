//! Opt-in session-only tray service. It never uses game input or background capture.
//! Styled GPUI notifications are shown only while hidden; shell notifications are the quiet-state fallback.
use crate::{
    Nexus,
    design_ui::{accessible_button, button, panel},
    i18n::choose,
};
use gpui::{Context, Div, Window, div, prelude::*, rgb};
use nexus_data_sync::live::now;
use nexus_domain::live::timestamp;
use nexus_glass::THEMES;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct TrayState {
    service: Option<native::Service>,
    error: Option<String>,
    baro: bool,
    alerts: bool,
    craft: bool,
    notified: BTreeSet<String>,
    attempted_at: i64,
    styled: bool,
    popup_busy: bool,
    popup_generation: u64,
    popup: Option<gpui::WindowHandle<TrayPopup>>,
}

fn active_key(entry: &serde_json::Value, prefix: &str, current: i64) -> Option<String> {
    let start = entry["activation"].as_str().and_then(timestamp)?;
    let end = entry["expiry"].as_str().and_then(timestamp)?;
    let id = entry["id"].as_str()?;
    (!id.is_empty() && id.len() <= 256 && start <= current && current < end)
        .then(|| format!("{prefix}:{id}:{start}:{end}"))
}

fn event_line(label: &str, location: Option<&str>) -> String {
    let details: String = location
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    if details.trim().is_empty() {
        label.to_owned()
    } else {
        format!("{label} · {}", details.trim())
    }
}

#[derive(Clone, Copy)]
enum PopupTarget {
    Foundry,
    World,
    Home,
    Example,
}

struct TrayPopup {
    theme: nexus_glass::Theme,
    font: &'static str,
    performance: bool,
    rows: Vec<String>,
    total: usize,
    target: PopupTarget,
    owner: gpui::WeakEntity<Nexus>,
    no_activate: bool,
}

impl gpui::Render for TrayPopup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let t = self.theme;
        let heading = match self.target {
            PopupTarget::Foundry => choose("Готово в кузнице", "Foundry ready"),
            PopupTarget::World => choose("Состояние мира", "World state"),
            PopupTarget::Home => choose("Новые события", "New events"),
            PopupTarget::Example => choose("Пример уведомления", "Notification preview"),
        };
        let open_label = match self.target {
            PopupTarget::Foundry => choose("Открыть кузницу", "Open Foundry"),
            PopupTarget::World => choose("Открыть мир", "Open World"),
            PopupTarget::Home => choose("Открыть Nexus", "Open Nexus"),
            PopupTarget::Example => choose("Закрыть", "Dismiss"),
        };
        let mut contents = div().flex().flex_col().gap_1().min_w_0();
        for row in &self.rows {
            contents = contents.child(
                div()
                    .text_size(gpui::px(13.))
                    .line_height(gpui::px(20.))
                    .text_color(rgb(t.foreground))
                    .line_clamp(1)
                    .child(row.clone()),
            );
        }
        if self.total > self.rows.len() {
            contents = contents.child(div().text_xs().text_color(rgb(t.muted)).child(format!(
                "{} {}",
                choose("Ещё", "More:"),
                self.total - self.rows.len()
            )));
        }
        let owner = self.owner.clone();
        let target = self.target;
        let logo = crate::app_icon::render(t);
        div()
            .size_full()
            .bg(gpui::rgba(
                (t.background << 8)
                    | if self.performance {
                        0xff
                    } else {
                        u32::from(t.backdrop_alpha)
                    },
            ))
            .font_family(self.font)
            .text_color(rgb(t.foreground))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded(gpui::px(16.))
                    .bg(gpui::rgba(t.surface))
                    .border_1()
                    .border_color(gpui::rgba(t.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(gpui::img(logo).size(gpui::px(22.)))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(t.muted))
                                            .child("Warframe Nexus"),
                                    ),
                            )
                            .child(
                                button(t, false)
                                    .id("tray-popup-close")
                                    .px_2()
                                    .py_1()
                                    .text_xs()
                                    .child("×")
                                    .on_click(|_, window, _| window.remove_window()),
                            ),
                    )
                    .child(
                        div()
                            .text_lg()
                            .line_height(gpui::px(24.))
                            .text_color(rgb(t.accent))
                            .child(heading),
                    )
                    .child(contents)
                    .child(
                        div().flex().flex_1().items_end().justify_end().child(
                            button(t, false)
                                .id("tray-popup-open")
                                .px_3()
                                .py_1()
                                .text_sm()
                                .child(open_label)
                                .on_click(cx.listener(move |_, _, window, cx| {
                                    // Only an explicit click may activate the Nexus window.
                                    if !matches!(target, PopupTarget::Example) {
                                        let _ = owner.update(cx, |this, cx| {
                                            match target {
                                                PopupTarget::Foundry => {
                                                    this.open_ready_foundry(cx);
                                                }
                                                PopupTarget::World => this.navigate(3, cx),
                                                PopupTarget::Home => this.navigate(0, cx),
                                                PopupTarget::Example => {}
                                            }
                                            if let Some(service) = &this.tray.service {
                                                service.restore();
                                            }
                                        });
                                    }
                                    window.remove_window();
                                })),
                        ),
                    ),
            )
    }
}

impl Nexus {
    fn cancel_tray_popup(&mut self, cx: &mut Context<Self>) {
        self.tray.popup_generation = self.tray.popup_generation.wrapping_add(1);
        self.tray.popup_busy = false;
        if let Some(handle) = self.tray.popup.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn preview_tray_popup(&mut self, cx: &mut Context<Self>) {
        if self.tray.popup_busy || self.tray.service.is_none() {
            return;
        }
        let rows = vec![
            choose(
                "Пример: таймер изготовления завершён",
                "Example: a crafting timer has finished",
            )
            .to_owned(),
        ];
        self.start_tray_popup(rows, 1, PopupTarget::Example, Vec::new(), cx);
    }

    fn finish_tray_notification(
        &mut self,
        keys: Vec<String>,
        message: &str,
        cx: &mut Context<Self>,
    ) {
        if self
            .tray
            .service
            .as_ref()
            .is_some_and(|s| s.notify(message))
        {
            crate::diagnostics::note("Tray: Windows accepted shell notification");
            self.tray.notified.extend(keys);
        } else if self.tray.error.is_none() {
            self.tray.error = Some(
                choose(
                    "Windows не приняла уведомление. Проверь системные настройки.",
                    "Windows did not accept the notification. Check system settings.",
                )
                .into(),
            );
            cx.notify();
        }
    }

    fn start_tray_popup(
        &mut self,
        rows: Vec<String>,
        total: usize,
        target: PopupTarget,
        keys: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if self.tray.popup_busy {
            return;
        }
        let example = matches!(target, PopupTarget::Example);
        let mut message = rows.join("\n");
        if total > rows.len() {
            message.push_str(&format!(
                "\n{} {}",
                choose("Ещё", "More:"),
                total - rows.len()
            ));
        }
        let Some(service) = self.tray.service.as_ref() else {
            return;
        };
        let display = service.display_id();
        // A clicked preview is deliberate, not an unsolicited notification.
        let permitted = example || native::allows_popup();
        let display = display
            .and_then(|id| cx.displays().into_iter().find(|display| display.id() == id))
            .or_else(|| cx.primary_display());
        if !permitted || display.is_none() {
            if example {
                self.tray.error = Some(choose("Показ примера отложен: Windows занята, включён полноэкранный режим или нет доступного дисплея.",
                    "Preview deferred: Windows is busy, fullscreen, or no display is available.").into());
                cx.notify();
            } else {
                self.finish_tray_notification(keys, &message, cx);
            }
            return;
        }
        let display = display.expect("checked display");
        let work = display.visible_bounds();
        let wanted = gpui::size(
            gpui::px(368.),
            gpui::px(
                136. + rows.len().min(4) as f32 * 24. + if total > rows.len() { 20. } else { 0. },
            ),
        );
        if work.size.width < wanted.width + gpui::px(32.)
            || work.size.height < wanted.height + gpui::px(32.)
        {
            if example {
                self.tray.error = Some(
                    choose(
                        "Рабочая область экрана слишком мала для примера.",
                        "The screen work area is too small for the preview.",
                    )
                    .into(),
                );
                cx.notify();
            } else {
                self.finish_tray_notification(keys, &message, cx);
            }
            return;
        }
        let bounds = gpui::Bounds {
            origin: gpui::point(
                work.origin.x + work.size.width - wanted.width - gpui::px(16.),
                work.origin.y + work.size.height - wanted.height - gpui::px(16.),
            ),
            size: wanted,
        };
        self.tray.popup_busy = true;
        self.tray.popup_generation = self.tray.popup_generation.wrapping_add(1);
        let generation = self.tray.popup_generation;
        let owner = cx.weak_entity();
        let theme = THEMES[self.theme];
        let font = self.preview_font_family();
        let performance = crate::settings_ui::opaque_window(self.performance);
        let opening = cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                display_id: Some(display.id()),
                titlebar: None,
                focus: false,
                show: true,
                kind: gpui::WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                window_background: if performance {
                    gpui::WindowBackgroundAppearance::Opaque
                } else {
                    gpui::WindowBackgroundAppearance::Blurred
                },
                ..Default::default()
            },
            move |window, cx| {
                let no_activate = native::prevent_activation(window);
                cx.new(|_| TrayPopup {
                    theme,
                    font,
                    performance,
                    rows,
                    total,
                    target,
                    owner,
                    no_activate,
                })
            },
        );
        cx.spawn(async move |owner, cx| {
            let handle = opening.await.ok();
            let ready = handle.as_ref().is_some_and(|handle| {
                handle
                    .update(cx, |view, _, _| view.no_activate)
                    .unwrap_or(false)
            }) && (example || native::allows_popup());
            let accepted = owner
                .update(cx, |this, cx| {
                    if this.tray.popup_generation != generation || this.tray.service.is_none() {
                        return false;
                    }
                    if ready {
                        this.tray.popup = handle;
                        crate::diagnostics::note(&format!(
                            "Tray: themed popup displayed; theme={}; preview={example}",
                            theme.name
                        ));
                        this.tray.notified.extend(keys.clone());
                        this.tray.error = None;
                    } else {
                        this.tray.popup_busy = false;
                        if example {
                            this.tray.error = Some(
                                choose(
                                    "Не удалось показать пример без захвата фокуса.",
                                    "Could not safely show the non-activating preview.",
                                )
                                .into(),
                            );
                            cx.notify();
                        } else {
                            this.finish_tray_notification(keys.clone(), &message, cx);
                        }
                    }
                    ready
                })
                .unwrap_or(false);
            if let Some(handle) = handle {
                if accepted {
                    // A small bounded poll closes the popup immediately if the
                    // owner exits or tray mode is disabled; otherwise 8 seconds.
                    for _ in 0..32 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(250))
                            .await;
                        let still_open = owner
                            .update(cx, |this, _| {
                                this.tray.popup_generation == generation
                                    && this
                                        .tray
                                        .service
                                        .as_ref()
                                        .is_some_and(|service| service.is_alive())
                            })
                            .unwrap_or(false);
                        if !still_open
                            || (!example && !native::allows_popup())
                            || handle.update(cx, |_, _, _| ()).is_err()
                        {
                            break;
                        }
                    }
                }
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
            let _ = owner.update(cx, |this, cx| {
                if this.tray.popup_generation == generation {
                    this.tray.popup = None;
                    this.tray.popup_busy = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn toggle_tray(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.cancel_tray_popup(cx);
        if self.tray.service.take().is_none() {
            match native::Service::start(window, THEMES[self.theme]) {
                Ok(service) => {
                    self.tray.service = Some(service);
                    self.tray.error = None;
                    self.tray.craft = true;
                    self.tray.styled = true;
                    self.tray.attempted_at = 0;
                    if self.profile.view.is_none() {
                        self.profile_load(cx);
                    }
                }
                Err(error) => self.tray.error = Some(error),
            }
        }
        cx.notify();
    }

    /// The shell's own close button must hide rather than remove the GPUI window.
    /// The native subclass also handles WM_CLOSE (Alt+F4).
    pub(crate) fn close_or_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(service) = &self.tray.service {
            if service.hide() {
                return;
            }
            self.tray.service = None;
            self.tray.error = Some(
                choose(
                    "Значок трея недоступен. Режим выключен; нажми закрыть повторно.",
                    "Tray icon unavailable. Mode disabled; press close again.",
                )
                .into(),
            );
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    pub(crate) fn tray_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let active = self.tray.service.is_some();
        let mut card = panel(t).gap_2()
            .child(div().text_lg().child(choose("Фоновая работа и уведомления", "Tray and notifications")))
            .child(div().text_sm().text_color(rgb(t.muted)).child(choose(
                "Режим на текущий сеанс. Закрытие окна скрывает Nexus в трее; двойной щелчок возвращает его. Чтобы завершить приложение, выбери «Выход» в меню значка. Игру можно закрыть, но Nexus должен работать.",
                "Session-only mode. Closing hides Nexus in the tray; double-click to restore. Choose Quit from the tray menu to exit. You can close the game, but Nexus must keep running.",
            )))
            .child(accessible_button(t, active, "tray-toggle", choose("Режим трея", "Tray mode")).child(if active {
                choose("Выключить режим трея", "Disable tray mode")
            } else {
                choose("Оставлять Nexus в трее", "Keep Nexus in tray")
            }).on_click(cx.listener(|this, _, window, cx| this.toggle_tray(window, cx))));
        if active {
            card = card
                .child(div().flex().gap_2().flex_wrap()
                    .child(accessible_button(t, self.tray.styled, "tray-style", choose("Уведомления в теме Nexus", "Nexus-themed popups")).child(choose("Уведомления в теме Nexus", "Nexus-themed popups"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tray.styled = !this.tray.styled;
                            if !this.tray.styled { this.cancel_tray_popup(cx); }
                            cx.notify();
                        })))
                    .child(accessible_button(t, false, "tray-preview", choose("Проверить уведомление", "Preview notification")).child(choose("Проверить уведомление", "Preview notification"))
                        .on_click(cx.listener(|this, _, _, cx| this.preview_tray_popup(cx)))))
                .child(div().flex().gap_2().flex_wrap()
                    .child(accessible_button(t, self.tray.craft, "tray-craft", choose("Крафт готов", "Craft ready")).child(choose("Крафт готов", "Craft ready")).on_click(cx.listener(|this, _, _, cx| {
                        this.tray.craft = !this.tray.craft;
                        cx.notify();
                    })))
                    .child(accessible_button(t, self.tray.baro, "tray-baro", choose("Прибытие Баро", "Baro arrives")).child(choose("Прибытие Баро", "Baro arrives")).on_click(cx.listener(|this, _, _, cx| {
                        this.tray.baro = !this.tray.baro;
                        cx.notify();
                    })))
                    .child(accessible_button(t, self.tray.alerts, "tray-alerts", choose("Оповещения мира", "World alerts")).child(choose("Оповещения мира", "World alerts")).on_click(cx.listener(|this, _, _, cx| {
                        this.tray.alerts = !this.tray.alerts;
                        cx.notify();
                    }))))
                .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                    "В трее уведомление использует текущую тему и шрифт. При отключении или недоступности стилизованного окна, системном тихом или полноэкранном режиме используются уведомления Windows. События мира требуют актуального снимка. После выхода Nexus уведомлений нет.",
                    "When Nexus is hidden, the popup uses your current theme and font. Windows notifications are used when the popup is disabled, unavailable or the system reports quiet/fullscreen mode. World events require a fresh snapshot; no notifications after quitting Nexus.",
                )));
        }
        if let Some(error) = &self.tray.error {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(t.accent))
                    .child(error.clone()),
            );
        }
        card
    }

    pub(crate) fn tray_tick(&mut self, cx: &mut Context<Self>) {
        let current = now();
        if self.tray.service.is_none()
            || self.tray.popup_busy
            || current.saturating_sub(self.tray.attempted_at) < 15
        {
            return;
        }
        self.tray.attempted_at = current;
        let mut notices = Vec::new();
        if self.tray.craft {
            for job in self
                .profile
                .view
                .as_ref()
                .and_then(|v| v.profile.foundry.as_ref())
                .into_iter()
                .flatten()
            {
                if job.ready(current) {
                    notices.push((
                        format!("craft:{}", job.id),
                        format!(
                            "{} · {}",
                            choose("Готово по таймеру", "Timer finished"),
                            job.name
                        ),
                    ));
                }
            }
        }
        if self.live.world_error.is_none()
            && !self.live.world_cached
            && let Some(world) = &self.live.world
            && !world.stale(current, 900)
            && world.data["timestamp"]
                .as_str()
                .and_then(timestamp)
                .is_some_and(|time| time <= current && current.saturating_sub(time) < 900)
        {
            if self.tray.baro
                && let Some(key) = active_key(&world.data["voidTrader"], "baro", current)
            {
                notices.push((
                    key,
                    event_line(
                        choose("Баро Ки’Тиир прибыл", "Baro Ki'Teer has arrived"),
                        world.data["voidTrader"]["location"].as_str(),
                    ),
                ));
            }
            if self.tray.alerts {
                for alert in world.data["alerts"].as_array().into_iter().flatten() {
                    if let Some(key) = active_key(alert, "alert", current) {
                        notices.push((
                            key,
                            event_line(
                                choose("Новое оповещение мира", "Active world alert"),
                                alert["mission"]["node"].as_str(),
                            ),
                        ));
                    }
                }
            }
        }
        notices.retain(|(id, _)| !self.tray.notified.contains(id));
        if notices.is_empty() {
            return;
        }

        let count = notices.len();
        let has_craft = notices.iter().any(|(id, _)| id.starts_with("craft:"));
        let has_world = notices.iter().any(|(id, _)| !id.starts_with("craft:"));
        let target = match (has_craft, has_world) {
            (true, false) => PopupTarget::Foundry,
            (false, true) => PopupTarget::World,
            _ => PopupTarget::Home,
        };
        let rows = notices
            .iter()
            .take(3)
            .map(|(_, text)| text.clone())
            .collect::<Vec<_>>();
        let mut message = rows.join("\n");
        if count > 3 {
            message.push_str(&format!("\n{} {}", choose("Ещё", "More:"), count - 3));
        }
        let keys = notices.into_iter().map(|(key, _)| key).collect::<Vec<_>>();
        if self.tray.styled
            && self
                .tray
                .service
                .as_ref()
                .is_some_and(|service| service.hidden())
        {
            self.start_tray_popup(rows, count, target, keys, cx);
        } else {
            self.finish_tray_notification(keys, &message, cx);
        }
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
            UI::{Shell::*, WindowsAndMessaging::*},
        },
        core::PCWSTR,
    };
    const ICON_ID: u32 = 0x4e58;
    const SUBCLASS_ID: usize = 0x4e455855;
    const TRAY_MESSAGE: u32 = WM_APP + 0x721;
    const OPEN: usize = 1;
    const QUIT: usize = 2;

    fn fill_wide(dst: &mut [u16], text: &str) {
        let max = dst.len().saturating_sub(1);
        for (i, code) in text.encode_utf16().take(max).enumerate() {
            dst[i] = code;
        }
        if max > 0 && (0xD800..=0xDBFF).contains(&dst[max - 1]) {
            dst[max - 1] = 0;
        }
    }
    fn base(hwnd: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: ICON_ID,
            ..Default::default()
        }
    }
    fn add_icon(hwnd: HWND, icon: HICON) -> bool {
        let mut data = base(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = icon;
        fill_wide(&mut data.szTip, "Warframe Nexus");
        unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() }
    }
    fn restore(hwnd: HWND) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    fn taskbar_created() -> u32 {
        static MSG_ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        *MSG_ID
            .get_or_init(|| unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) })
    }
    fn remove(hwnd: HWND) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &base(hwnd));
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
        }
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        icon: usize,
    ) -> LRESULT {
        // All operations are on the owner window's UI thread. Refdata holds a retained icon handle.
        if message == WM_CLOSE {
            let mut probe = base(hwnd);
            probe.uFlags = NIF_TIP;
            fill_wide(&mut probe.szTip, "Warframe Nexus");
            if unsafe { Shell_NotifyIconW(NIM_MODIFY, &probe).as_bool() } {
                let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
                return LRESULT(0);
            }
            // Never strand a hidden window when Explorer's tray is unavailable.
            remove(hwnd);
        } else if message == WM_NCDESTROY {
            remove(hwnd);
        } else if message == TRAY_MESSAGE && wparam.0 == ICON_ID as usize {
            match lparam.0 as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore(hwnd),
                WM_RBUTTONUP => unsafe {
                    if let Ok(menu) = CreatePopupMenu() {
                        let open: Vec<u16> = choose("Открыть Nexus", "Open Nexus")
                            .encode_utf16()
                            .chain([0])
                            .collect();
                        let quit: Vec<u16> =
                            choose("Выход", "Quit").encode_utf16().chain([0]).collect();
                        let _ = AppendMenuW(menu, MF_STRING, OPEN, PCWSTR(open.as_ptr()));
                        let _ = AppendMenuW(menu, MF_STRING, QUIT, PCWSTR(quit.as_ptr()));
                        let mut pos = POINT::default();
                        if GetCursorPos(&mut pos).is_ok() {
                            let _ = SetForegroundWindow(hwnd);
                            let action = TrackPopupMenu(
                                menu,
                                TPM_RETURNCMD | TPM_NONOTIFY,
                                pos.x,
                                pos.y,
                                None,
                                hwnd,
                                None,
                            )
                            .0 as usize;
                            if action == OPEN {
                                restore(hwnd);
                            }
                            if action == QUIT {
                                // Explicit Quit bypasses the close-to-tray subclass.
                                remove(hwnd);
                                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                            }
                            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                        }
                        let _ = DestroyMenu(menu);
                    }
                },
                _ => {}
            }
            return LRESULT(0);
        } else if message != 0
            && message == taskbar_created()
            && !add_icon(hwnd, HICON(icon as *mut _))
        {
            restore(hwnd);
            remove(hwnd);
        }
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }

    pub(super) fn prevent_activation(window: &Window) -> bool {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return false;
        };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
            (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_NOACTIVATE.0 as isize) != 0
        }
    }

    /// Do not bypass the shell's quiet/presentation/fullscreen signal;
    /// additionally avoid borderless full-screen windows the shell may miss.
    pub(super) fn allows_popup() -> bool {
        use windows::Win32::{
            Foundation::RECT,
            Graphics::Gdi::{
                GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
            },
        };
        unsafe {
            if SHQueryUserNotificationState().ok() != Some(QUNS_ACCEPTS_NOTIFICATIONS) {
                return false;
            }
            let foreground = GetForegroundWindow();
            if foreground.is_invalid()
                || foreground == GetDesktopWindow()
                || foreground == GetShellWindow()
            {
                return true;
            }
            let monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mut rect = RECT::default();
            if !GetMonitorInfoW(monitor, &mut info).as_bool()
                || GetWindowRect(foreground, &mut rect).is_err()
            {
                return false;
            }
            let screen = info.rcMonitor;
            let fills_monitor = rect.left <= screen.left
                && rect.top <= screen.top
                && rect.right >= screen.right
                && rect.bottom >= screen.bottom;
            !fills_monitor
        }
    }

    pub(super) struct Service {
        hwnd: HWND,
        icon: HICON,
    }
    impl Service {
        pub(super) fn start(window: &Window, theme: nexus_glass::Theme) -> Result<Self, String> {
            let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)
                .map_err(|e| format!("{e:?}"))?
                .as_raw()
            else {
                return Err("Not a Win32 window".into());
            };
            let hwnd = HWND(handle.hwnd.get() as *mut _);
            let icon = unsafe {
                CreateIconFromResourceEx(
                    &crate::app_icon::dib(theme),
                    true,
                    0x00030000,
                    64,
                    64,
                    LR_DEFAULTCOLOR,
                )
            }
            .map_err(|e| e.to_string())?;
            if !add_icon(hwnd, icon) {
                let _ = unsafe { DestroyIcon(icon) };
                return Err(choose(
                    "Не удалось добавить значок в трей.",
                    "Could not add tray icon.",
                )
                .into());
            }
            let _ = taskbar_created();
            if !unsafe {
                SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, icon.0 as usize).as_bool()
            } {
                let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &base(hwnd)) };
                let _ = unsafe { DestroyIcon(icon) };
                return Err(choose(
                    "Не удалось включить режим трея.",
                    "Could not enable tray mode.",
                )
                .into());
            }
            Ok(Self { hwnd, icon })
        }

        pub(super) fn is_alive(&self) -> bool {
            unsafe { IsWindow(Some(self.hwnd)).as_bool() }
        }
        pub(super) fn hidden(&self) -> bool {
            unsafe { !IsWindowVisible(self.hwnd).as_bool() }
        }
        pub(super) fn display_id(&self) -> Option<gpui::DisplayId> {
            use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
            let monitor = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
            (!monitor.0.is_null()).then(|| gpui::DisplayId::new(monitor.0 as u64))
        }
        pub(super) fn restore(&self) {
            restore(self.hwnd);
        }

        pub(super) fn hide(&self) -> bool {
            let mut probe = base(self.hwnd);
            probe.uFlags = NIF_TIP;
            fill_wide(&mut probe.szTip, "Warframe Nexus");
            if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &probe).as_bool() } {
                return false;
            }
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            true
        }
        pub(super) fn notify(&self, text: &str) -> bool {
            let mut data = base(self.hwnd);
            data.uFlags = NIF_INFO;
            data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
            fill_wide(&mut data.szInfo, text);
            fill_wide(&mut data.szInfoTitle, "Warframe Nexus");
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() }
        }
    }
    impl Drop for Service {
        fn drop(&mut self) {
            unsafe {
                if IsWindow(Some(self.hwnd)).as_bool() {
                    remove(self.hwnd);
                }
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;
    pub(super) fn allows_popup() -> bool {
        false
    }
    pub(super) fn prevent_activation(_: &Window) -> bool {
        false
    }
    pub(super) struct Service;
    impl Service {
        pub(super) fn is_alive(&self) -> bool {
            false
        }
        pub(super) fn hidden(&self) -> bool {
            false
        }
        pub(super) fn display_id(&self) -> Option<gpui::DisplayId> {
            None
        }
        pub(super) fn restore(&self) {}
        pub(super) fn start(_: &Window, _: nexus_glass::Theme) -> Result<Self, String> {
            Err(choose(
                "Режим трея доступен только на Windows.",
                "Tray mode is only available on Windows.",
            )
            .into())
        }
        pub(super) fn hide(&self) -> bool {
            false
        }
        pub(super) fn notify(&self, _: &str) -> bool {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_observed_active_events() {
        let event = serde_json::json!({"id":"baro","activation":"2026-01-01T00:00:00Z","expiry":"2026-01-02T00:00:00Z"});
        let start = nexus_domain::live::timestamp("2026-01-01T00:00:00Z").unwrap();
        assert!(super::active_key(&event, "baro", start).is_some());
        assert!(super::active_key(&event, "baro", start - 1).is_none());
        assert!(super::active_key(&event, "baro", start + 86400).is_none());
        assert!(super::active_key(&serde_json::Value::Null, "baro", start).is_none());
    }
}
