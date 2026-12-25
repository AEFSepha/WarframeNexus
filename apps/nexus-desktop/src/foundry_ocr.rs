//! Explicitly enabled, one-shot Foundry OCR preview.
//! No global keyboard hook, video stream, process memory access or game input.
use crate::Nexus;
use crate::design_ui::{button, panel};
use crate::i18n::choose;
use gpui::{Context, Div, div, prelude::*, rgb};
use nexus_data_sync::{Command, live::now, profile::ProfileCommand};
use nexus_database::profile::ProfileChange;
use nexus_domain::profile::Identity;
use nexus_glass::THEMES;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Hotkey {
    #[default]
    F9,
    F10,
}
impl Hotkey {
    fn label(self) -> &'static str {
        match self {
            Self::F9 => "Ctrl+Alt+F9",
            Self::F10 => "Ctrl+Alt+F10",
        }
    }
}

#[derive(Default)]
enum Status {
    #[default]
    Off,
    Starting,
    Armed,
    Reading,
    Recognized(String),
    Failed(String),
}
enum Event {
    Armed,
    Reading,
    Recognized(String, i64),
    Failed(String),
    Stopped(String),
}
#[derive(Default)]
pub(crate) struct FoundryOcrState {
    hotkey: Hotkey,
    service: Option<native::Service>,
    status: Status,
    generation: u64,
    lookup_generation: u64,
    captured_at: i64,
    matches: Vec<Identity>,
    lookup_pending: bool,
    lookup_error: Option<String>,
    selected_item: Option<String>,
    selected_timer: Option<String>,
    importing: Option<u64>,
    saved: bool,
}
#[cfg(windows)]
pub(crate) fn foreground_game_handle() -> Option<usize> {
    native::foreground_game().ok().map(|hwnd| hwnd.0 as usize)
}
#[cfg(not(windows))]
pub(crate) fn foreground_game_handle() -> Option<usize> {
    None
}
impl FoundryOcrState {
    pub(crate) fn present_at_top(&self) -> bool {
        !matches!(self.status, Status::Off)
    }
    pub(crate) fn overlay_shortcut(&self) -> String {
        if self.service.is_some() && !matches!(self.status, Status::Off | Status::Starting) {
            format!(
                "{} · {}",
                self.hotkey.label(),
                choose(
                    "один снимок кузницы; подтверди импорт в Nexus",
                    "single Foundry snapshot; confirm import in Nexus"
                )
            )
        } else {
            choose(
                "Распознавание выключено. Включается отдельно в Кузнице.",
                "Recognition is off. Enable separately in Foundry.",
            )
            .into()
        }
    }
    fn reset_review(&mut self) {
        self.lookup_generation = self.lookup_generation.wrapping_add(1);
        self.matches.clear();
        self.lookup_pending = false;
        self.lookup_error = None;
        self.selected_item = None;
        self.selected_timer = None;
        self.captured_at = 0;
        self.saved = false;
    }
    pub(crate) fn set_matches(&mut self, generation: u64, matches: Result<Vec<Identity>, String>) {
        if generation != self.lookup_generation {
            return;
        }
        self.lookup_pending = false;
        match matches {
            Ok(items) => self.matches = items,
            Err(error) => self.lookup_error = Some(error),
        }
    }
    pub(crate) fn import_saved(&mut self) {
        if let Some(generation) = self.importing.take() {
            self.saved = generation == self.lookup_generation;
        }
    }
    pub(crate) fn import_failed(&mut self) {
        self.importing = None;
    }
    fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(service) = &self.service {
            match service.events.try_recv() {
                Ok(event) => {
                    changed = true;
                    self.status = match event {
                        Event::Armed => Status::Armed,
                        Event::Reading => {
                            self.reset_review();
                            Status::Reading
                        }
                        Event::Recognized(text, captured_at) => {
                            self.captured_at = captured_at;
                            Status::Recognized(text)
                        }
                        Event::Failed(error) => Status::Failed(error),
                        Event::Stopped(error) => {
                            self.service = None;
                            Status::Failed(error)
                        }
                    };
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.service = None;
                    self.status = Status::Failed(
                        choose(
                            "Служба горячей клавиши остановилась.",
                            "The hotkey service stopped.",
                        )
                        .into(),
                    );
                    changed = true;
                }
            }
        }
        changed
    }
}

// Read only process identity metadata; do not use partial names or a title match.
fn is_warframe_executable(path: &str) -> bool {
    path.rsplit(['\\', '/']).next().is_some_and(|file| {
        file.eq_ignore_ascii_case("Warframe.x64.exe") || file.eq_ignore_ascii_case("Warframe.exe")
    })
}

// Clock-like text is advisory until the user explicitly selects and confirms it.
fn time_hints(text: &str) -> Vec<String> {
    let mut hints = Vec::new();
    for token in text.split(|c: char| !c.is_ascii_digit() && c != ':') {
        let parts: Vec<_> = token.split(':').collect();
        if parts.len() != 3
            || !(1..=4).contains(&parts[0].len())
            || parts[1].len() != 2
            || parts[2].len() != 2
        {
            continue;
        }
        let (Ok(hours), Ok(minutes), Ok(seconds)) = (
            parts[0].parse::<u32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u32>(),
        ) else {
            continue;
        };
        if hours <= 8760 && minutes < 60 && seconds < 60 && !hints.iter().any(|hint| hint == token)
        {
            hints.push(token.to_string());
        }
    }
    hints
}

fn timer_seconds(text: &str) -> Option<u64> {
    let parts: Vec<_> = text.split(':').collect();
    if parts.len() != 3
        || !(1..=4).contains(&parts[0].len())
        || parts[1].len() != 2
        || parts[2].len() != 2
    {
        return None;
    }
    let h = parts[0].parse::<u64>().ok()?;
    let m = parts[1].parse::<u64>().ok()?;
    let sec = parts[2].parse::<u64>().ok()?;
    if h > 8760 || m >= 60 || sec >= 60 {
        return None;
    }
    let total = h * 3600 + m * 60 + sec;
    (1..=31_536_000).contains(&total).then_some(total)
}

fn name_hints(text: &str) -> Vec<String> {
    // Preserve entire title lines. Remove only complete recognised clock tokens;
    // never search substrings or infer a name from partial text.
    let mut hints = Vec::new();
    for line in text.lines().take(50) {
        let mut title = line.to_owned();
        for timer in time_hints(line) {
            title = title.replace(&timer, " ");
        }
        let title = title
            .trim_matches(|c: char| c.is_whitespace() || c == '·' || c == '|' || c == ':')
            .to_owned();
        if !title.is_empty() && title.len() <= 800 && !hints.contains(&title) {
            hints.push(title);
        }
    }
    hints
}

impl Nexus {
    fn import_foundry_snapshot(&mut self, cx: &mut Context<Self>) {
        if self.profile.busy || self.profile.view.is_none() || self.foundry.pending {
            return;
        }
        let state = &mut self.foundry.ocr;
        if state.saved || state.importing.is_some() {
            return;
        }
        let Some(item_id) = state
            .selected_item
            .clone()
            .filter(|id| state.matches.iter().any(|m| &m.id == id))
        else {
            return;
        };
        let Some(seconds) = state.selected_timer.as_deref().and_then(timer_seconds) else {
            return;
        };
        let captured_at = state.captured_at;
        let current = now();
        if captured_at <= 0 || captured_at > current || current - captured_at > 600 {
            state.lookup_error = Some(
                choose(
                    "Снимок устарел. Сделай новый.",
                    "Snapshot expired. Capture again.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        state.importing = Some(state.lookup_generation);
        self.foundry.pending = true;
        self.foundry.filter = 1;
        self.profile_change(
            ProfileChange::FoundryImport {
                item_id,
                seconds,
                captured_at,
            },
            cx,
        );
        if !self.profile.busy {
            self.foundry.pending = false;
            self.foundry.ocr.import_failed();
        }
    }
    fn toggle_foundry_ocr(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.foundry.ocr;
        state.reset_review();
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        if state.service.take().is_some() {
            state.status = Status::Off;
            cx.notify();
            return;
        }
        match native::Service::start(state.hotkey) {
            Ok(service) => {
                state.service = Some(service);
                state.status = Status::Starting;
            }
            Err(error) => {
                state.status = Status::Failed(error);
                cx.notify();
                return;
            }
        }
        cx.notify();
        // This only receives service status; it never looks at a game or desktop frame.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let active = this
                    .update(cx, |this, cx| {
                        let state = &mut this.foundry.ocr;
                        if state.generation != generation {
                            return false;
                        }
                        if state.poll() {
                            if let Status::Recognized(text) = &state.status
                                && !state.lookup_pending
                                && state.matches.is_empty()
                            {
                                state.lookup_pending = true;
                                let names = name_hints(text);
                                if this
                                    .core
                                    .commands
                                    .send(Command::Profile(ProfileCommand::FoundryMatches {
                                        generation: state.lookup_generation,
                                        names,
                                    }))
                                    .is_err()
                                {
                                    state.lookup_pending = false;
                                    state.lookup_error = Some(
                                        choose("Каталог недоступен.", "Catalog unavailable.")
                                            .into(),
                                    );
                                }
                                if this.profile.view.is_none() && !this.profile.busy {
                                    this.profile_load(cx);
                                }
                            }
                            cx.notify();
                        }
                        this.foundry.ocr.service.is_some()
                    })
                    .unwrap_or(false);
                if !active {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn foundry_ocr_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = THEMES[self.theme];
        let state = &self.foundry.ocr;
        let active = state.service.is_some();
        let mut keys = div().flex().flex_wrap().gap_2();
        for (index, key) in [Hotkey::F9, Hotkey::F10].into_iter().enumerate() {
            keys = keys.child(
                button(t, state.hotkey == key)
                    .id(("foundry-ocr-key", index))
                    .child(key.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.foundry.ocr.service.is_none() {
                            this.foundry.ocr.hotkey = key;
                            cx.notify();
                        }
                    })),
            );
        }
        let mut card = panel(t)
            .gap_2()
            .child(div().text_lg().child(choose("Импорт из кузницы · эксперимент", "Foundry import · experimental")))
            .child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                "Включи горячую клавишу и нажми её в активном окне Warframe. Один снимок окна, локальное OCR; нет фоновой съёмки, сохранения снимков или отправки данных. Выбери совпадение и время; таймер создаётся только после подтверждения.",
                "Enable the hotkey, then press it in the active Warframe window. One window snapshot, local OCR; no background capture, saved images or data uploads. Select the matching item and time; no timer is created until you confirm.",
            )))
            .child(keys)
            .child(button(t, active).id("foundry-ocr-toggle").self_start().child(if active {
                choose("Выключить горячую клавишу", "Disable hotkey")
            } else {
                choose("Включить горячую клавишу", "Enable hotkey")
            }).on_click(cx.listener(|this, _, _, cx| this.toggle_foundry_ocr(cx))));
        match &state.status {
            Status::Off => card = card.child(div().text_xs().child(choose("Выключено", "Off"))),
            Status::Starting => {
                card = card.child(choose("Регистрация клавиши…", "Registering hotkey…"))
            }
            Status::Armed => {
                card = card.child(choose(
                    "Готово: открой кузницу в игре и нажми выбранное сочетание.",
                    "Ready: open the in-game Foundry and press the selected hotkey.",
                ))
            }
            Status::Reading => {
                card = card.child(choose(
                    "Обрабатываем один снимок…",
                    "Processing one snapshot…",
                ))
            }
            Status::Failed(error) => {
                card = card.child(div().text_color(rgb(t.accent)).child(error.clone()))
            }
            Status::Recognized(text) => {
                let hints = time_hints(text);
                if state.saved {
                    card = card.child(div().text_color(rgb(t.accent)).child(choose(
                        "Таймер добавлен. Проверь очередь.",
                        "Timer imported. Check the queue.",
                    )));
                } else {
                    card = card.child(div().text_sm().child(choose(
                        "1. Подтверди точное совпадение предмета в каталоге.",
                        "1. Confirm the exact catalog item.",
                    )));
                    if state.lookup_pending {
                        card = card.child(choose("Сверяем каталог…", "Checking catalog…"));
                    } else if state.matches.is_empty() {
                        card = card.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                            "Точного совпадения нет. Выбери рецепт вручную или повтори снимок.",
                            "No exact match. Pick a recipe manually or capture again.",
                        )));
                    }
                    if let Some(error) = &state.lookup_error {
                        card = card.child(
                            div()
                                .text_xs()
                                .text_color(rgb(t.accent))
                                .child(error.clone()),
                        );
                    }
                    for (i, item) in state.matches.iter().enumerate() {
                        let id = item.id.clone();
                        let selected = state.selected_item.as_ref() == Some(&id);
                        card = card.child(
                            button(t, selected)
                                .id(("foundry-ocr-item", i))
                                .child(format!(
                                    "{} · {} · {}",
                                    item.name,
                                    item.category,
                                    item.id.rsplit('/').next().unwrap_or(&item.id)
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.foundry.ocr.selected_item = Some(id.clone());
                                    cx.notify();
                                })),
                        );
                    }
                    card = card.child(div().text_sm().child(choose(
                        "2. Выбери оставшееся время именно этого предмета.",
                        "2. Select the remaining time for this item.",
                    )));
                    let mut timers = div().flex().gap_2().flex_wrap();
                    for (i, timer) in hints
                        .into_iter()
                        .filter(|s| timer_seconds(s).is_some())
                        .enumerate()
                    {
                        let selected = state.selected_timer.as_ref() == Some(&timer);
                        timers = timers.child(
                            button(t, selected)
                                .id(("foundry-ocr-time", i))
                                .child(timer.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.foundry.ocr.selected_timer = Some(timer.clone());
                                    cx.notify();
                                })),
                        );
                    }
                    card = card.child(timers);
                    card = card.child(div().text_xs().text_color(rgb(t.muted)).child(choose(
                        "Сверь название и время с игрой. Таймер отсчитывается от момента снимка. Одна запланированная партия может быть связана с таймером; повторный импорт блокируется.",
                        "Verify name and time in-game. Countdown starts at capture. One existing planned batch can be linked; duplicate running jobs are blocked.",
                    )));
                    if state.selected_item.is_some()
                        && state.selected_timer.is_some()
                        && state.importing.is_none()
                        && !self.profile.busy
                        && self.profile.view.is_some()
                    {
                        card = card.child(
                            button(t, true)
                                .id("foundry-ocr-confirm")
                                .child(choose(
                                    "3. Подтвердить и добавить таймер",
                                    "3. Confirm & import timer",
                                ))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.import_foundry_snapshot(cx)),
                                ),
                        );
                    }
                }
                card = card
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(choose("Исходный текст снимка:", "Recognized source text:")),
                    )
                    .child(div().text_sm().child(text.clone()));
            }
        }
        card
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        ffi::c_void,
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU32, Ordering},
        },
        thread,
    };
    use windows::{
        Globalization::Language,
        Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
        Win32::{
            Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM},
            Graphics::Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HGDIOBJ, SelectObject,
            },
            Storage::Xps::{PW_CLIENTONLY, PrintWindow},
            System::{
                Threading::{
                    GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
                    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
                },
                WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
            },
            UI::{
                Input::KeyboardAndMouse::{
                    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F9,
                    VK_F10,
                },
                WindowsAndMessaging::{
                    GetClientRect, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
                    IsIconic, IsWindowVisible, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
                    PostThreadMessageW, WM_HOTKEY, WM_QUIT,
                },
            },
        },
        core::PWSTR,
    };

    const HOTKEY_ID: i32 = 1;
    pub(super) struct Service {
        pub(super) events: Receiver<Event>,
        stop: Arc<AtomicBool>,
        thread_id: Arc<AtomicU32>,
    }
    impl Service {
        pub(super) fn start(hotkey: Hotkey) -> Result<Self, String> {
            let (sender, events) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let thread_id = Arc::new(AtomicU32::new(0));
            let stop_thread = stop.clone();
            let id_thread = thread_id.clone();
            thread::Builder::new()
                .name("foundry-ocr".into())
                .spawn(move || {
                    run(hotkey, sender, stop_thread, id_thread);
                })
                .map_err(|error| error.to_string())?;
            Ok(Self {
                events,
                stop,
                thread_id,
            })
        }
    }
    impl Drop for Service {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            let thread_id = self.thread_id.load(Ordering::Acquire);
            if thread_id != 0 {
                // Wake the sleeping service thread; no hook or simulated input is used.
                let _ = unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    fn run(hotkey: Hotkey, event: Sender<Event>, stop: Arc<AtomicBool>, id: Arc<AtomicU32>) {
        let mut message = MSG::default();
        unsafe {
            // Create this thread's message queue before publishing its native id.
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            id.store(GetCurrentThreadId(), Ordering::Release);
            if stop.load(Ordering::Acquire) {
                id.store(0, Ordering::Release);
                return;
            }
            let key = match hotkey {
                Hotkey::F9 => VK_F9,
                Hotkey::F10 => VK_F10,
            };
            if RegisterHotKey(
                None,
                HOTKEY_ID,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                key.0 as u32,
            )
            .is_err()
            {
                let _ = event.send(Event::Stopped(
                    choose(
                        "Сочетание занято или недоступно. Выбери другое.",
                        "This hotkey is in use or unavailable. Choose another.",
                    )
                    .into(),
                ));
                id.store(0, Ordering::Release);
                return;
            }
            let _ = event.send(Event::Armed);
            while !stop.load(Ordering::Acquire) {
                let received = GetMessageW(&mut message, None, 0, 0);
                if received.0 <= 0 || stop.load(Ordering::Acquire) {
                    break;
                }
                if message.message != WM_HOTKEY || message.wParam.0 != HOTKEY_ID as usize {
                    continue;
                }
                if event.send(Event::Reading).is_err() {
                    break;
                }
                let result = read_one_snapshot(&stop);
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let outcome = match result {
                    Ok((text, captured_at)) => Event::Recognized(text, captured_at),
                    Err(error) => Event::Failed(error),
                };
                if event.send(outcome).is_err() {
                    break;
                }
                // Never accumulate a capture backlog if pressed repeatedly during recognition.
                while PeekMessageW(&mut message, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE).as_bool() {}
            }
            let _ = UnregisterHotKey(None, HOTKEY_ID);
            id.store(0, Ordering::Release);
        }
    }

    fn failure(ru: &str, en: &str) -> String {
        choose(ru, en).to_string()
    }

    pub(super) fn foreground_game() -> Result<HWND, String> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return Err(failure(
                    "Сначала открой окно Warframe.",
                    "Open the Warframe window first.",
                ));
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return Err(failure(
                    "Не удалось проверить окно.",
                    "Could not verify the window.",
                ));
            }
            let process =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|_| {
                    failure(
                        "Не удалось проверить процесс окна. Снимок не сделан.",
                        "Could not verify the window process. No screenshot was taken.",
                    )
                })?;
            let mut name = vec![0u16; 32768];
            let mut len = name.len() as u32;
            let queried = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(name.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            if queried.is_err()
                || !is_warframe_executable(&String::from_utf16_lossy(
                    &name[..len.min(name.len() as u32) as usize],
                ))
            {
                return Err(failure(
                    "Активное окно не Warframe. Снимок не сделан.",
                    "The active window is not Warframe. No screenshot was taken.",
                ));
            }
            Ok(hwnd)
        }
    }

    struct Winrt;
    impl Drop for Winrt {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    fn read_one_snapshot(stop: &AtomicBool) -> Result<(String, i64), String> {
        let game = foreground_game()?;
        // Initialize OCR before capturing; if unavailable no screenshot is taken.
        let _init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map(|_| Winrt)
            .map_err(|_| {
                failure(
                    "Windows OCR недоступен. Снимок не сделан.",
                    "Windows OCR is unavailable. No screenshot was taken.",
                )
            })?;
        let tag = if crate::i18n::is_english() {
            "en-US"
        } else {
            "ru-RU"
        };
        let engine = Language::CreateLanguage(&windows::core::HSTRING::from(tag))
            .and_then(|language| OcrEngine::TryCreateFromLanguage(&language))
            .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
            .map_err(|_| failure(
                "Windows OCR недоступен: проверь языковый пакет OCR. Классическому предпросмотру также может требоваться установка с удостоверением MSIX. Снимок не сделан.",
                "Windows OCR is unavailable: check the OCR language pack. The desktop preview may also need MSIX package identity. No screenshot was taken.",
            ))?;
        let limit = OcrEngine::MaxImageDimension()
            .map_err(|e| e.to_string())?
            .min(4096);
        if stop.load(Ordering::Acquire) || foreground_game()? != game {
            return Err(failure(
                "Окно игры изменилось. Нажми клавишу ещё раз.",
                "The game window changed. Press the hotkey again.",
            ));
        }
        let (pixels, width, height) = snapshot(game, limit)?;
        let captured_at = nexus_data_sync::live::now();
        if stop.load(Ordering::Acquire) || foreground_game()? != game {
            return Err(failure(
                "Фокус изменился. Снимок отброшен.",
                "Focus changed. Snapshot discarded.",
            ));
        }
        if blank_frame(&pixels) {
            return Err(failure(
                "Получен пустой кадр. Попробуй оконный режим или безрамочный режим игры.",
                "The frame was blank. Try windowed or borderless mode.",
            ));
        }
        let writer = DataWriter::new().map_err(|e| e.to_string())?;
        writer.WriteBytes(&pixels).map_err(|e| e.to_string())?;
        let buffer = writer.DetachBuffer().map_err(|e| e.to_string())?;
        drop(pixels);
        let bitmap = SoftwareBitmap::CreateWithAlpha(
            BitmapPixelFormat::Bgra8,
            width,
            height,
            BitmapAlphaMode::Ignore,
        )
        .map_err(|e| e.to_string())?;
        bitmap.CopyFromBuffer(&buffer).map_err(|e| e.to_string())?;
        drop(buffer);
        if stop.load(Ordering::Acquire) {
            return Err(failure("Распознавание отменено.", "Recognition cancelled."));
        }
        let result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|operation| operation.join())
            .map_err(|_| {
                failure(
                    "Не удалось выполнить локальное Windows OCR. Ручной ввод по-прежнему доступен.",
                    "Local Windows OCR failed. Manual entry remains available.",
                )
            })?;
        let lines = result.Lines().map_err(|e| e.to_string())?;
        let count = lines.Size().map_err(|e| e.to_string())?;
        let mut text = String::new();
        for index in 0..count.min(50) {
            let line = lines
                .GetAt(index)
                .and_then(|line| line.Text())
                .map_err(|e| e.to_string())?;
            if !text.is_empty() {
                text.push('\n');
            }
            text.extend(line.to_string_lossy().chars().take(200));
        }
        if text.trim().is_empty() {
            Err(failure(
                "Текст не распознан. Открой видимую очередь кузницы и повтори.",
                "No text recognized. Open the visible Foundry queue and retry.",
            ))
        } else {
            Ok((text, captured_at))
        }
    }

    fn blank_frame(bgra: &[u8]) -> bool {
        // Sample every 64 pixels; ignore undefined GDI alpha channel.
        let mut low = 255u8;
        let mut high = 0u8;
        for pixel in bgra.as_chunks::<4>().0.iter().step_by(64) {
            for &channel in &pixel[..3] {
                low = low.min(channel);
                high = high.max(channel);
            }
        }
        high.saturating_sub(low) < 8
    }

    fn snapshot(hwnd: HWND, limit: u32) -> Result<(Vec<u8>, i32, i32), String> {
        unsafe {
            let mut bounds = RECT::default();
            GetClientRect(hwnd, &mut bounds).map_err(|e| e.to_string())?;
            let width = bounds.right - bounds.left;
            let height = bounds.bottom - bounds.top;
            if width <= 0 || height <= 0 || width as u32 > limit || height as u32 > limit {
                return Err(failure(
                    "Размер окна не поддерживается Windows OCR. Уменьши размер окна игры.",
                    "Window size is unsupported by Windows OCR. Use a smaller game window.",
                ));
            }
            let count = width as usize * height as usize * 4;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    biSizeImage: count as u32,
                    ..Default::default()
                },
                bmiColors: Default::default(),
            };
            // Memory-only bitmap. PrintWindow targets the verified HWND client directly;
            // it never reads the desktop DC or an unrelated application's pixels.
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(failure(
                    "Не удалось выделить кадр.",
                    "Could not allocate a frame.",
                ));
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(h) => h,
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error.to_string());
                }
            };
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            let result = if old.is_invalid() || bits.is_null() {
                Err(failure(
                    "Не удалось выделить кадр.",
                    "Could not allocate a frame.",
                ))
            } else {
                std::ptr::write_bytes(bits.cast::<u8>(), 0, count);
                if PrintWindow(hwnd, dc, PW_CLIENTONLY).as_bool() {
                    let _ = GdiFlush();
                    let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), count).to_vec();
                    Ok((pixels, width, height))
                } else {
                    Err(failure(
                        "Не удалось получить кадр окна. Попробуй оконный режим игры.",
                        "Window capture failed. Try windowed mode.",
                    ))
                }
            };
            if !old.is_invalid() {
                let _ = SelectObject(dc, old);
            }
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            result
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;
    pub(super) struct Service {
        pub(super) events: Receiver<Event>,
    }
    impl Service {
        pub(super) fn start(_: Hotkey) -> Result<Self, String> {
            Err(choose(
                "Прототип доступен только в Windows.",
                "This preview is only available on Windows.",
            )
            .into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_title_and_timer_review() {
        assert_eq!(
            name_hints("Нова Прайм   01:02:03\nUnknown 99:67:00\nForma\nForma"),
            vec!["Нова Прайм", "Unknown 99:67:00", "Forma"]
        );
        assert_eq!(timer_seconds("01:02:03"), Some(3723));
        assert_eq!(timer_seconds("00:00:00"), None);
        assert_eq!(timer_seconds("10:60:00"), None);
        assert_eq!(timer_seconds("8760:00:01"), None);
    }
    #[test]
    fn only_exact_warframe_game_executables() {
        assert!(is_warframe_executable(
            r"D:\Games\Warframe\Warframe.x64.exe"
        ));
        assert!(is_warframe_executable("warframe.EXE"));
        assert!(!is_warframe_executable(r"D:\Other\WarframeLauncher.exe"));
        assert!(!is_warframe_executable("NotWarframe.x64.exe"));
        assert!(!is_warframe_executable("Warframe.x64.exe.bak"));
        assert!(!is_warframe_executable(""));
    }
    #[test]
    fn time_hints_deduplicate_and_reject_invalid_values() {
        assert_eq!(
            time_hints("Remaining 12:34:56\n12:34:56\nBad 02:99:19 and 21:00"),
            vec!["12:34:56".to_string()]
        );
        assert!(time_hints("Element 4.500\n12:00:60").is_empty());
    }
}
