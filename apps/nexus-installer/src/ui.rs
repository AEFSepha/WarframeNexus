//! Custom, double-buffered window chrome. Standard child controls retain keyboard
//! navigation and accessibility; all buttons are painted with Nexus tokens.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::engine::{self, Arguments, Event, Installed};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const BG: u32 = 0x10151c;
const SURFACE: u32 = 0x1b232e;
const GOLD: u32 = 0xe7c887;
const TEXT: u32 = 0xf0f2f4;
const MUTED: u32 = 0xa5aebc;
const BORDER: u32 = 0x303a48;
const WIDTH: f32 = 920.;
const HEIGHT: f32 = 620.;
const MINIMIZE: u16 = 10;
const CLOSE: u16 = 11;
const NEXT: u16 = 12;
const BACK: u16 = 13;
const ACCEPT: u16 = 14;
const LICENSE: u16 = 15;
const BROWSE: u16 = 16;
const DESKTOP: u16 = 17;
const LOG: u16 = 18;
const FOLDER: u16 = 19;
const PATH_EDIT: u16 = 20;
const KEEP_DATA: u16 = 21;
const ERASE_DATA: u16 = 22;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    UninstallOptions,
    UninstallConfirm,
    Welcome,
    Options,
    License,
    Installing,
    Complete,
    Error,
}
struct Button {
    handle: HWND,
    label: String,
    rect: [f32; 4],
    primary: bool,
    enabled: bool,
}
struct State {
    window: HWND,
    page: Page,
    args: Arguments,
    buttons: BTreeMap<u16, Button>,
    edit: HWND,
    license: HWND,
    font: HFONT,
    scale: f32,
    error: String,
    status: String,
    progress: u32,
    displayed: f32,
    phase: f32,
    rx: Option<Receiver<Message>>,
    installed: Option<Installed>,
    log: Option<PathBuf>,
    license_scroll: crate::scroll::Scroll,
    scroll_grab: Option<f32>,
    waiting: bool,
    pending_auto: bool,
    wait_started: std::time::Instant,
}
enum Message {
    Update(Event),
    Finished(Result<Installed, String>),
}
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
fn color(hex: u32) -> COLORREF {
    COLORREF(((hex & 255) << 16) | (hex & 0xff00) | ((hex >> 16) & 255))
}
fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut slot| slot.as_mut().map(f))
    })
}
fn rect(s: f32, r: [f32; 4]) -> RECT {
    RECT {
        left: (r[0] * s) as i32,
        top: (r[1] * s) as i32,
        right: ((r[0] + r[2]) * s) as i32,
        bottom: ((r[1] + r[3]) * s) as i32,
    }
}

pub fn fatal(message: &str) {
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(wide(message).as_ptr()),
            w!("Warframe Nexus Setup"),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn run(args: Arguments) -> Result<(), String> {
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\NexusRustInstaller"))
            .map_err(|e| e.to_string())?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return Err("Установщик Nexus уже открыт. Вернись к его окну.".into());
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let wc = WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: w!("NexusSetupWindow"),
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(instance.into()), w!("NEXUS_ICON")).unwrap_or_default(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err("Не удалось создать класс окна установщика.".into());
        }
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let dpi = GetDpiForSystem() as f32 / 96.;
        let area = info.rcWork;
        let scale = dpi
            .min((area.right - area.left - 32) as f32 / WIDTH)
            .min((area.bottom - area.top - 32) as f32 / HEIGHT)
            .max(0.5);
        let width = (WIDTH * scale) as i32;
        let height = (HEIGHT * scale) as i32;
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("NexusSetupWindow"),
            if args.uninstall {
                w!("Warframe Nexus — Удаление")
            } else if args.update {
                w!("Warframe Nexus — Обновление")
            } else {
                w!("Warframe Nexus — Установка")
            },
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN,
            area.left + (area.right - area.left - width) / 2,
            area.top + (area.bottom - area.top - height) / 2,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            PCWSTR(wide(&args.directory.to_string_lossy()).as_ptr()),
            WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            0,
            0,
            Some(window),
            Some(HMENU(PATH_EDIT as usize as _)),
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(200)), None);
        let license = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            PCWSTR(
                wide(
                    &include_str!("../../../LICENSE")
                        .replace('\r', "")
                        .replace('\n', "\r\n"),
                )
                .as_ptr(),
            ),
            WS_CHILD
                | WS_TABSTOP
                | WINDOW_STYLE((ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32),
            0,
            0,
            0,
            0,
            Some(window),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        let auto = args.auto_install;
        let ready_file = args.ready_file.clone();
        let waiting = args.wait_pid.is_some();
        let state = State {
            window,
            page: if args.uninstall {
                Page::UninstallOptions
            } else if args.update && args.accepted {
                Page::Options
            } else {
                Page::Welcome
            },
            args,
            buttons: BTreeMap::new(),
            edit,
            license,
            font: HFONT::default(),
            scale,
            error: String::new(),
            status: String::new(),
            progress: 0,
            displayed: 0.,
            phase: 0.,
            rx: None,
            installed: None,
            log: None,
            license_scroll: crate::scroll::Scroll::default(),
            scroll_grab: None,
            waiting,
            pending_auto: auto && waiting,
            wait_started: std::time::Instant::now(),
        };
        STATE.with(|cell| *cell.borrow_mut() = Some(state));
        let _ = SetWindowSubclass(license, Some(license_proc), 2, 0);
        for id in [
            MINIMIZE, CLOSE, NEXT, BACK, ACCEPT, LICENSE, BROWSE, DESKTOP, LOG, FOLDER, KEEP_DATA,
            ERASE_DATA,
        ] {
            let button = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                w!(""),
                WS_CHILD | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as usize as _)),
                Some(instance.into()),
                None,
            )
            .map_err(|e| e.to_string())?;
            let _ = SetWindowSubclass(button, Some(button_proc), 1, 0);
            with_state(|s| {
                s.buttons.insert(
                    id,
                    Button {
                        handle: button,
                        label: String::new(),
                        rect: [0.; 4],
                        primary: false,
                        enabled: true,
                    },
                );
            });
        }
        layout();
        let _ = ShowWindow(window, SW_SHOW);
        let _ = UpdateWindow(window);
        if let Some(path) = ready_file {
            crate::handoff::acknowledge(&path)?;
        }
        if auto && !waiting {
            start_install();
        }
        SetTimer(Some(window), 1, 33, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize {
                let page = with_state(|s| s.page);
                action(
                    if matches!(
                        page,
                        Some(Page::Options | Page::License | Page::UninstallConfirm)
                    ) {
                        BACK
                    } else {
                        CLOSE
                    },
                );
                continue;
            }
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_RETURN.0 as usize {
                let focus = GetFocus();
                let id = GetDlgCtrlID(focus) as u16;
                action(if id == PATH_EDIT || id == 0 { NEXT } else { id });
                continue;
            }
            if !IsDialogMessageW(window, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(state) = STATE.with(|cell| cell.borrow_mut().take()) {
            let _ = DeleteObject(state.font.into());
        }
        CoUninitialize();
        let _ = CloseHandle(mutex);
        Ok(())
    }
}

unsafe extern "system" fn button_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        let mut tracking = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            ..Default::default()
        };
        let _ = TrackMouseEvent(&mut tracking);
        let _ = InvalidateRect(Some(hwnd), None, false);
    } else if msg == WM_MOUSELEAVE || msg == WM_SETFOCUS || msg == WM_KILLFOCUS {
        let _ = InvalidateRect(Some(hwnd), None, false);
    } else if msg == WM_SETCURSOR {
        SetCursor(LoadCursorW(None, IDC_HAND).ok());
        return LRESULT(1);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

unsafe extern "system" fn license_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEWHEEL {
        SendMessageW(
            hwnd,
            EM_LINESCROLL,
            None,
            Some(LPARAM(-((wp.0 >> 16) as i16 as isize) * 3 / 120)),
        );
        refresh_scroll();
        return LRESULT(0);
    }
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    if msg == WM_KEYUP || msg == WM_VSCROLL {
        refresh_scroll();
    }
    result
}

fn refresh_scroll() {
    let Some((license, window, scale, page)) =
        with_state(|s| (s.license, s.window, s.scale, s.page))
    else {
        return;
    };
    if page != Page::License {
        return;
    }
    unsafe {
        let first = SendMessageW(license, EM_GETFIRSTVISIBLELINE, None, None).0 as i32;
        let total = SendMessageW(license, EM_GETLINECOUNT, None, None).0 as i32;
        let dc = GetDC(Some(license));
        let font = SendMessageW(license, WM_GETFONT, None, None);
        let old = SelectObject(dc, HGDIOBJ(font.0 as _));
        let mut metrics = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(Some(license), dc);
        let visible =
            ((270. * scale) as i32 / (metrics.tmHeight + metrics.tmExternalLeading).max(1)).max(1);
        let scroll = crate::scroll::Scroll {
            first,
            total,
            visible,
        };
        if with_state(|s| {
            let changed = s.license_scroll != scroll;
            s.license_scroll = scroll;
            changed
        }) == Some(true)
        {
            let _ = InvalidateRect(
                Some(window),
                Some(&rect(scale, [839., 225., 24., 276.])),
                false,
            );
        }
    }
}

fn scroll_to(target: i32) {
    if let Some((license, first)) = with_state(|s| (s.license, s.license_scroll.first)) {
        unsafe {
            SendMessageW(
                license,
                EM_LINESCROLL,
                None,
                Some(LPARAM((target - first) as isize)),
            );
        }
        refresh_scroll();
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let point = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
            let hit = with_state(|s| {
                let (x, y) = (point.0 / s.scale, point.1 / s.scale);
                if s.page != Page::License
                    || !(839. ..=863.).contains(&x)
                    || !(228. ..=498.).contains(&y)
                {
                    return None;
                }
                let (top, length) = s.license_scroll.thumb(270.);
                s.scroll_grab = Some(if y >= 228. + top && y <= 228. + top + length {
                    y - 228. - top
                } else {
                    length / 2.
                });
                Some(
                    s.license_scroll
                        .target(y - 228. - s.scroll_grab.unwrap(), 270.),
                )
            })
            .flatten();
            if let Some(target) = hit {
                SetCapture(hwnd);
                scroll_to(target);
                return LRESULT(0);
            }
        }
        WM_MOUSEMOVE => {
            let target = with_state(|s| {
                s.scroll_grab.map(|grab| {
                    s.license_scroll
                        .target(((lp.0 >> 16) as i16 as f32) / s.scale - 228. - grab, 270.)
                })
            })
            .flatten();
            if let Some(target) = target {
                scroll_to(target);
                return LRESULT(0);
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let dragging = with_state(|s| s.scroll_grab.take().is_some()).unwrap_or(false);
            if dragging {
                let _ = InvalidateRect(Some(hwnd), None, false);
                if msg == WM_LBUTTONUP {
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
            }
        }
        WM_MOUSEWHEEL => {
            if let Some(scroll) =
                with_state(|s| (s.page == Page::License).then_some(s.license_scroll)).flatten()
            {
                scroll_to(scroll.first - ((wp.0 >> 16) as i16 as i32) * 3 / 120);
                return LRESULT(0);
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = HDC(wp.0 as _);
            SetTextColor(dc, color(TEXT));
            SetBkColor(dc, color(SURFACE));
            SetDCBrushColor(dc, color(SURFACE));
            return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
        }
        WM_NCHITTEST => {
            let mut point = POINT {
                x: lp.0 as i16 as i32,
                y: (lp.0 >> 16) as i16 as i32,
            };
            let _ = ScreenToClient(hwnd, &mut point);
            let scale = with_state(|s| s.scale).unwrap_or(1.);
            if point.y < (48. * scale) as i32 {
                return LRESULT(HTCAPTION as isize);
            }
            return LRESULT(HTCLIENT as isize);
        }
        WM_NCLBUTTONDBLCLK => return LRESULT(0), // Fixed-size wizard: no accidental maximize.
        WM_COMMAND => {
            if wp.0 >> 16 == BN_CLICKED as usize {
                action(wp.0 as u16);
            }
            return LRESULT(0);
        }
        WM_DRAWITEM => {
            let item = &*(lp.0 as *const DRAWITEMSTRUCT);
            with_state(|s| paint_button(s, item));
            return LRESULT(1);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            with_state(|s| paint(s, dc));
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_TIMER => {
            tick();
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let target = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                target.left,
                target.top,
                target.right - target.left,
                target.bottom - target.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            layout();
            return LRESULT(0);
        }
        WM_CLOSE => {
            action(CLOSE);
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn layout() {
    // Collect native operations first, then release RefCell before Win32 sends
    // synchronous notifications back to this window.
    let update = with_state(|s| {
        unsafe {
            let mut client = RECT::default();
            let _ = GetClientRect(s.window, &mut client);
            s.scale = (client.right as f32 / WIDTH).min(client.bottom as f32 / HEIGHT);
        }
        for button in s.buttons.values_mut() {
            button.rect = [0.; 4];
        }
        let busy = s.page == Page::Installing;
        let mut add = |id, label: &str, r, primary, enabled| {
            let b = s.buttons.get_mut(&id).unwrap();
            b.label = label.into();
            b.rect = r;
            b.primary = primary;
            b.enabled = enabled;
        };
        add(MINIMIZE, "−", [824., 10., 36., 30.], false, true);
        add(CLOSE, "×", [866., 10., 36., 30.], false, !busy);
        match s.page {
            Page::UninstallOptions => {
                add(
                    KEEP_DATA,
                    if !s.args.erase_data {
                        "●  Сохранить мои данные"
                    } else {
                        "○  Сохранить мои данные"
                    },
                    [306., 244., 540., 42.],
                    false,
                    true,
                );
                add(
                    ERASE_DATA,
                    if s.args.erase_data {
                        "●  Удалить всё полностью"
                    } else {
                        "○  Удалить всё полностью"
                    },
                    [306., 356., 540., 42.],
                    false,
                    true,
                );
                add(
                    NEXT,
                    if s.args.erase_data {
                        "Продолжить  →"
                    } else {
                        "Удалить приложение"
                    },
                    [656., 548., 216., 44.],
                    true,
                    true,
                );
                add(BACK, "Отмена", [286., 548., 124., 44.], false, true);
            }
            Page::UninstallConfirm => {
                add(BACK, "←  Назад", [286., 548., 124., 44.], false, true);
                add(NEXT, "Удалить всё", [656., 548., 216., 44.], true, true);
            }
            Page::Welcome => {
                add(
                    ACCEPT,
                    if s.args.accepted {
                        "✓  Принимаю условия лицензии MIT"
                    } else {
                        "□  Принимаю условия лицензии MIT"
                    },
                    [286., 450., 380., 34.],
                    false,
                    true,
                );
                add(LICENSE, "Лицензия ↗", [714., 450., 158., 34.], false, true);
                add(
                    NEXT,
                    "Продолжить  →",
                    [656., 548., 216., 44.],
                    true,
                    s.args.accepted,
                );
            }
            Page::Options => {
                if !s.args.update {
                    add(BACK, "←  Назад", [286., 548., 124., 44.], false, true);
                    add(BROWSE, "Обзор…", [754., 218., 118., 42.], false, true);
                    add(
                        DESKTOP,
                        if s.args.desktop {
                            "✓  Ярлык на рабочем столе"
                        } else {
                            "□  Ярлык на рабочем столе"
                        },
                        [286., 288., 370., 36.],
                        false,
                        true,
                    );
                }
                add(
                    NEXT,
                    if s.waiting {
                        "Закрываем Nexus…"
                    } else if s.args.update {
                        "Обновить →"
                    } else {
                        "Установить  →"
                    },
                    [656., 548., 216., 44.],
                    true,
                    !s.waiting,
                );
            }
            Page::License => {
                add(BACK, "←  Назад", [286., 548., 124., 44.], false, true);
            }
            Page::Installing => {
                add(
                    NEXT,
                    if s.args.uninstall {
                        "Идёт удаление…"
                    } else {
                        "Идёт установка…"
                    },
                    [656., 548., 216., 44.],
                    true,
                    false,
                );
            }
            Page::Complete => {
                if !s.args.uninstall || !s.args.erase_data {
                    add(
                        FOLDER,
                        "Открыть папку",
                        [286., 450., 196., 38.],
                        false,
                        true,
                    );
                }
                add(LOG, "Открыть журнал", [502., 450., 204., 38.], false, true);
                add(
                    NEXT,
                    if s.args.uninstall || s.installed.as_ref().is_some_and(|r| r.restart) {
                        "Готово"
                    } else {
                        "Запустить Nexus  ↗"
                    },
                    [656., 548., 216., 44.],
                    true,
                    true,
                );
            }
            Page::Error => {
                if s.log.is_some() {
                    add(LOG, "Открыть журнал", [286., 450., 204., 38.], false, true);
                }
                add(
                    BACK,
                    "←  К настройкам",
                    [286., 548., 200., 44.],
                    false,
                    true,
                );
                add(NEXT, "Повторить", [656., 548., 216., 44.], true, true);
            }
        }
        (
            s.window,
            s.edit,
            s.license,
            s.page,
            s.scale,
            s.buttons
                .values()
                .map(|b| (b.handle, b.label.clone(), b.rect, b.enabled))
                .collect::<Vec<_>>(),
        )
    });
    let Some((window, edit, license, page, scale, buttons)) = update else {
        return;
    };
    unsafe {
        let region = CreateRoundRectRgn(
            0,
            0,
            (WIDTH * scale) as i32 + 1,
            (HEIGHT * scale) as i32 + 1,
            (24. * scale) as i32,
            (24. * scale) as i32,
        );
        SetWindowRgn(window, Some(region), true); // Region ownership passes to Windows.
        for (hwnd, label, r, enabled) in buttons {
            let _ = ShowWindow(hwnd, if r[2] == 0. { SW_HIDE } else { SW_SHOWNA });
            let _ = EnableWindow(hwnd, enabled);
            let _ = SetWindowTextW(hwnd, PCWSTR(wide(&label).as_ptr()));
            let r = rect(scale, r);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        let font = font(scale, 15., 400);
        let old_font = with_state(|s| std::mem::replace(&mut s.font, font));
        for (control, visible, r) in [
            (edit, page == Page::Options, [300., 229., 432., 25.]),
            (license, page == Page::License, [300., 228., 530., 270.]),
        ] {
            if control == edit {
                SendMessageW(
                    edit,
                    EM_SETREADONLY,
                    Some(WPARAM(usize::from(
                        with_state(|s| s.args.update).unwrap_or(false),
                    ))),
                    None,
                );
            }
            SendMessageW(
                control,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
            let r = rect(scale, r);
            let _ = SetWindowPos(
                control,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(control, if visible { SW_SHOWNA } else { SW_HIDE });
        }
        if let Some(old) = old_font {
            let _ = DeleteObject(old.into());
        }
        let _ = InvalidateRect(Some(window), None, false);
    }
}

fn change_page(page: Page) {
    with_state(|s| {
        s.page = page;
        s.error.clear();
    });
    layout();
    focus_next();
}
fn focus_next() {
    if let Some(hwnd) = with_state(|s| s.buttons.get(&NEXT).map(|b| b.handle)).flatten() {
        unsafe {
            let _ = SetFocus(Some(hwnd));
        }
    }
}

fn action(id: u16) {
    let Some((window, page)) = with_state(|s| (s.window, s.page)) else {
        return;
    };
    if id == CLOSE {
        if page != Page::Installing {
            unsafe {
                let _ = DestroyWindow(window);
            }
        }
        return;
    }
    if (matches!(id, BROWSE | DESKTOP) || (id == BACK && page == Page::Options))
        && with_state(|s| s.args.update) == Some(true)
    {
        return;
    }
    match id {
        MINIMIZE => unsafe {
            let _ = ShowWindow(window, SW_MINIMIZE);
        },
        ACCEPT => {
            with_state(|s| s.args.accepted = !s.args.accepted);
            layout();
        }
        DESKTOP => {
            with_state(|s| s.args.desktop = !s.args.desktop);
            layout();
        }
        LICENSE => change_page(Page::License),
        KEEP_DATA => {
            with_state(|s| s.args.erase_data = false);
            layout();
        }
        ERASE_DATA => {
            with_state(|s| s.args.erase_data = true);
            layout();
        }
        BACK if page == Page::UninstallOptions => unsafe {
            let _ = DestroyWindow(window);
        },
        BACK if with_state(|s| s.args.uninstall) == Some(true) => {
            change_page(Page::UninstallOptions)
        }
        BACK => change_page(if page == Page::Error {
            Page::Options
        } else {
            Page::Welcome
        }),
        BROWSE => browse(window),
        FOLDER => {
            if let Some(path) = with_state(|s| s.args.directory.clone()) {
                open_path(window, &path);
            }
        }
        LOG => {
            if let Some(path) = with_state(|s| s.log.clone()).flatten() {
                open_path(window, &path);
            }
        }
        NEXT => match page {
            Page::UninstallOptions => {
                if with_state(|s| s.args.erase_data) == Some(true) {
                    change_page(Page::UninstallConfirm);
                } else {
                    start_remove();
                }
            }
            Page::UninstallConfirm => start_remove(),
            Page::Welcome => {
                if with_state(|s| s.args.accepted) == Some(true) {
                    change_page(Page::Options);
                }
            }
            Page::Options | Page::Error => start_install(),
            Page::Complete if with_state(|s| s.args.uninstall) == Some(true) => unsafe {
                let _ = DestroyWindow(window);
            },
            Page::Complete => {
                let launch = with_state(|s| {
                    (!s.installed.as_ref().is_some_and(|r| r.restart))
                        .then(|| s.args.directory.clone())
                })
                .flatten();
                if let Some(path) = launch {
                    let mut command = std::process::Command::new(path.join("nexus-desktop.exe"));
                    command.current_dir(&path).env_remove("NEXUS_DATA_DIR");
                    if let Some(data) = with_state(|s| s.args.data_dir.clone()).flatten() {
                        command.env("NEXUS_DATA_DIR", data);
                    }
                    match command.spawn() {
                        Ok(_) => unsafe {
                            let _ = DestroyWindow(window);
                        },
                        Err(error) => {
                            with_state(|s| {
                                s.error = format!("Не удалось запустить Nexus: {error}")
                            });
                            unsafe {
                                let _ = InvalidateRect(Some(window), None, false);
                            }
                        }
                    }
                } else {
                    unsafe {
                        let _ = DestroyWindow(window);
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn browse(window: HWND) {
    unsafe {
        let result = (|| -> windows::core::Result<String> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(
                FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR,
            )?;
            dialog.SetTitle(w!("Выбери папку для Warframe Nexus"))?;
            dialog.Show(Some(window))?;
            let item = dialog.GetResult()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0.cast()));
            Ok(path?)
        })();
        if let Ok(path) = result {
            let path = PathBuf::from(path);
            let path = if path.join("nexus-desktop.exe").exists()
                || path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Warframe Nexus"))
            {
                path
            } else {
                path.join("Warframe Nexus")
            };
            if let Some(edit) = with_state(|s| {
                s.args.directory = path.clone();
                s.edit
            }) {
                let _ = SetWindowTextW(edit, PCWSTR(wide(&path.to_string_lossy()).as_ptr()));
            }
        }
    }
}
fn open_path(window: HWND, path: &std::path::Path) {
    unsafe {
        ShellExecuteW(
            Some(window),
            w!("open"),
            PCWSTR(wide(&path.to_string_lossy()).as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn start_install() {
    if with_state(|s| s.waiting) == Some(true) {
        return;
    }
    if with_state(|s| s.args.uninstall) == Some(true) {
        start_remove();
        return;
    }
    let Some((edit, accepted)) = with_state(|s| (s.edit, s.args.accepted)) else {
        return;
    };
    if !accepted {
        return;
    }
    let mut buffer = vec![0u16; 32768];
    let length = unsafe { GetWindowTextW(edit, &mut buffer) } as usize;
    let directory = PathBuf::from(String::from_utf16_lossy(&buffer[..length]).trim());
    if let Err(error) = engine::validate_directory(&directory) {
        with_state(|s| s.error = error);
        layout();
        return;
    }
    let (tx, rx) = mpsc::channel();
    let Some((desktop, update)) = with_state(|s| {
        s.page = Page::Installing;
        s.error.clear();
        s.args.directory = directory.clone();
        s.progress = 0;
        s.displayed = 0.;
        s.status = "Подготовка файлов".into();
        s.installed = None;
        s.log = None;
        s.rx = Some(rx);
        (s.args.desktop, s.args.update)
    }) else {
        return;
    };
    layout();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            engine::install_mode(&directory, desktop, update, |event| {
                let _ = tx.send(Message::Update(event));
            })
        })
        .unwrap_or_else(|_| {
            Err("Не удалось завершить установку. Вернись к настройкам и попробуй снова.".into())
        });
        let _ = tx.send(Message::Finished(result));
    });
}

fn start_remove() {
    let (tx, rx) = mpsc::channel();
    let Some((directory, erase)) = with_state(|s| {
        s.page = Page::Installing;
        s.error.clear();
        s.progress = 0;
        s.displayed = 0.;
        s.status = "Подготовка к удалению".into();
        s.installed = None;
        s.log = None;
        s.rx = Some(rx);
        (s.args.directory.clone(), s.args.erase_data)
    }) else {
        return;
    };
    layout();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(|| {
            crate::uninstall::remove(&directory, erase, |event| {
                let _ = tx.send(Message::Update(event));
            })
        })
        .unwrap_or_else(|_| Err("Не удалось завершить удаление. Попробуй снова.".into()));
        let _ = tx.send(Message::Finished(result));
    });
}

fn tick() {
    if with_state(|s| s.waiting) == Some(true) {
        let outcome = with_state(|s| {
            if s.wait_started.elapsed() > std::time::Duration::from_secs(90) {
                return Err(
                    "Nexus ещё не закрылся. Закрой приложение и повтори обновление.".into(),
                );
            }
            crate::handoff::alive(s.args.wait_pid.unwrap())
        });
        match outcome {
            Some(Ok(false)) => {
                let auto = with_state(|s| {
                    s.waiting = false;
                    s.pending_auto
                })
                .unwrap_or(false);
                layout();
                if auto {
                    start_install();
                }
            }
            Some(Err(error)) => {
                with_state(|s| {
                    s.waiting = false;
                    s.pending_auto = false;
                    s.page = Page::Error;
                    s.error = error;
                });
                layout();
            }
            _ => {}
        }
    }
    refresh_scroll();
    let result = with_state(|s| {
        if s.page != Page::Installing {
            return (false, false, s.window);
        }
        let mut changed_page = false;
        if let Some(rx) = &s.rx {
            while let Ok(message) = rx.try_recv() {
                match message {
                    Message::Update(Event::Preparing) => {
                        s.status = if s.args.uninstall {
                            "Удаляем приложение"
                        } else {
                            "Подготовка файлов"
                        }
                        .into()
                    }
                    Message::Update(Event::Log(path)) => s.log = Some(path),
                    Message::Update(Event::Progress(value)) => {
                        s.progress = value;
                        s.status = "Устанавливаем Nexus".into();
                    }
                    Message::Update(Event::Finishing) => {
                        s.status = if s.args.uninstall && s.args.erase_data {
                            "Удаляем личные данные и кеш"
                        } else if s.args.uninstall {
                            "Завершаем удаление"
                        } else {
                            "Завершаем установку"
                        }
                        .into()
                    }
                    Message::Finished(result) => {
                        match result {
                            Ok(installed) => {
                                s.progress = 100;
                                s.displayed = 100.;
                                s.installed = Some(installed);
                                s.page = Page::Complete;
                            }
                            Err(error) => {
                                s.error = error;
                                s.page = Page::Error;
                            }
                        }
                        changed_page = true;
                    }
                }
            }
        }
        if changed_page {
            s.rx = None;
        }
        // Ease toward reported progress. Never invent work or show 100 before success.
        s.displayed = (s.displayed + ((s.progress as f32 - s.displayed) * 0.22).max(0.))
            .min(s.progress as f32);
        s.phase += 0.07;
        (true, changed_page, s.window)
    });
    if let Some((repaint, changed, window)) = result {
        if changed {
            layout();
            focus_next();
            if with_state(|s| {
                s.page == Page::Complete
                    && s.args.update
                    && s.installed.as_ref().is_some_and(|r| !r.restart)
            }) == Some(true)
            {
                action(NEXT);
            }
        }
        if repaint {
            unsafe {
                let _ = InvalidateRect(Some(window), None, false);
            }
        }
    }
}

unsafe fn font(scale: f32, size: f32, weight: i32) -> HFONT {
    CreateFontW(
        -(size * scale).round() as i32,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        0,
        w!("Segoe UI"),
    )
}
unsafe fn fill(dc: HDC, scale: f32, bounds: [f32; 4], hex: u32) {
    let brush = CreateSolidBrush(color(hex));
    FillRect(dc, &rect(scale, bounds), brush);
    let _ = DeleteObject(brush.into());
}
unsafe fn rounded(dc: HDC, scale: f32, bounds: [f32; 4], hex: u32, edge: u32, radius: f32) {
    let brush = CreateSolidBrush(color(hex));
    let pen = CreatePen(PS_SOLID, 1, color(edge));
    let old_brush = SelectObject(dc, brush.into());
    let old_pen = SelectObject(dc, pen.into());
    let r = rect(scale, bounds);
    let _ = RoundRect(
        dc,
        r.left,
        r.top,
        r.right,
        r.bottom,
        (radius * scale) as i32,
        (radius * scale) as i32,
    );
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let _ = DeleteObject(pen.into());
    let _ = DeleteObject(brush.into());
}
#[allow(clippy::too_many_arguments)] // A single draw command, mirroring DrawText.
unsafe fn text(
    dc: HDC,
    scale: f32,
    bounds: [f32; 4],
    value: &str,
    size: f32,
    hex: u32,
    weight: i32,
    flags: DRAW_TEXT_FORMAT,
) {
    let font = font(scale, size, weight);
    let previous = SelectObject(dc, font.into());
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, color(hex));
    let mut value: Vec<u16> = value.encode_utf16().collect();
    DrawTextW(
        dc,
        &mut value,
        &mut rect(scale, bounds),
        flags | DT_NOPREFIX,
    );
    SelectObject(dc, previous);
    let _ = DeleteObject(font.into());
}
unsafe fn line(dc: HDC, scale: f32, points: &[(f32, f32)], hex: u32, width: f32) {
    let pen = CreatePen(PS_SOLID, (width * scale).max(1.) as i32, color(hex));
    let previous = SelectObject(dc, pen.into());
    let points: Vec<_> = points
        .iter()
        .map(|(x, y)| POINT {
            x: (x * scale) as i32,
            y: (y * scale) as i32,
        })
        .collect();
    let _ = Polyline(dc, &points);
    SelectObject(dc, previous);
    let _ = DeleteObject(pen.into());
}
unsafe fn emblem(dc: HDC, scale: f32, x: f32, y: f32, size: f32) {
    for (points, width) in [
        (
            &[(0.5, 0.), (1., 0.5), (0.5, 1.), (0., 0.5), (0.5, 0.)][..],
            1.,
        ),
        (
            &[(0.28, 0.68), (0.28, 0.32), (0.72, 0.68), (0.72, 0.32)][..],
            3.,
        ),
    ] {
        line(
            dc,
            scale,
            &points
                .iter()
                .map(|(a, b)| (x + a * size, y + b * size))
                .collect::<Vec<_>>(),
            GOLD,
            width,
        );
    }
}

unsafe fn paint_button(state: &State, item: &DRAWITEMSTRUCT) {
    let Some(button) = state.buttons.get(&(item.CtlID as u16)) else {
        return;
    };
    let scale = state.scale;
    let width = (item.rcItem.right - item.rcItem.left) as f32 / scale;
    let height = (item.rcItem.bottom - item.rcItem.top) as f32 / scale;
    let mut cursor = POINT::default();
    let _ = GetCursorPos(&mut cursor);
    let _ = ScreenToClient(item.hwndItem, &mut cursor);
    let hover = cursor.x >= 0
        && cursor.y >= 0
        && cursor.x < item.rcItem.right
        && cursor.y < item.rcItem.bottom
        && button.enabled;
    let focus = item.itemState.0 & ODS_FOCUS.0 != 0;
    let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
    if item.CtlID == KEEP_DATA as u32 || item.CtlID == ERASE_DATA as u32 {
        let selected = if item.CtlID == KEEP_DATA as u32 {
            !state.args.erase_data
        } else {
            state.args.erase_data
        };
        fill(item.hDC, scale, [0., 0., width, height], SURFACE);
        rounded(
            item.hDC,
            scale,
            [0., 0., width, height],
            if hover { 0x28313e } else { SURFACE },
            if focus { GOLD } else { SURFACE },
            10.,
        );
        text(
            item.hDC,
            scale,
            [0., 0., width, height],
            &button.label,
            16.,
            if selected { GOLD } else { TEXT },
            500,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
        );
        return;
    }
    fill(item.hDC, scale, [0., 0., width, height], BG);
    let chrome = item.CtlID == CLOSE as u32 || item.CtlID == MINIMIZE as u32;
    let face = if !button.enabled {
        SURFACE
    } else if button.primary {
        if pressed {
            0xc3a36a
        } else if hover {
            0xf4dca8
        } else {
            GOLD
        }
    } else if hover {
        if item.CtlID == CLOSE as u32 {
            0x66323c
        } else {
            0x2a3442
        }
    } else if chrome {
        BG
    } else {
        SURFACE
    };
    rounded(
        item.hDC,
        scale,
        [0., 0., width, height],
        face,
        if focus {
            GOLD
        } else if chrome {
            face
        } else {
            BORDER
        },
        12.,
    );
    text(
        item.hDC,
        scale,
        [8., 0., width - 16., height],
        &button.label,
        if chrome { 23. } else { 14. },
        if !button.enabled {
            0x69717d
        } else if button.primary {
            BG
        } else {
            TEXT
        },
        if button.primary { 600 } else { 400 },
        DT_SINGLELINE | DT_CENTER | DT_VCENTER,
    );
}

unsafe fn paint(state: &State, target: HDC) {
    let scale = state.scale;
    let width = (WIDTH * scale).ceil() as i32;
    let height = (HEIGHT * scale).ceil() as i32;
    let dc = CreateCompatibleDC(Some(target));
    let bitmap = CreateCompatibleBitmap(target, width, height);
    let old = SelectObject(dc, bitmap.into());
    fill(dc, scale, [0., 0., WIDTH, HEIGHT], BG);
    // Quiet gradient and architectural lines echo the application's Umbra theme.
    for y in 0..620 {
        let t = y as f32 / 620.;
        let r = (24. - t * 8.) as u32;
        let g = (31. - t * 8.) as u32;
        let b = (41. - t * 9.) as u32;
        fill(
            dc,
            scale,
            [0., y as f32, 244., 1.5],
            (r << 16) | (g << 8) | b,
        );
    }
    line(dc, scale, &[(244., 0.), (244., 620.)], BORDER, 1.);
    line(
        dc,
        scale,
        &[
            (-80., 260.),
            (122., 58.),
            (324., 260.),
            (122., 462.),
            (-80., 260.),
        ],
        0x343b44,
        1.,
    );
    line(
        dc,
        scale,
        &[
            (-35., 260.),
            (122., 103.),
            (279., 260.),
            (122., 417.),
            (-35., 260.),
        ],
        0x48483f,
        1.,
    );
    emblem(dc, scale, 76., 205., 92.);
    text(
        dc,
        scale,
        [30., 321., 184., 45.],
        "N E X U S",
        27.,
        GOLD,
        600,
        DT_CENTER | DT_SINGLELINE,
    );
    text(
        dc,
        scale,
        [30., 366., 184., 28.],
        "WARFRAME COMPANION",
        10.,
        MUTED,
        500,
        DT_CENTER | DT_SINGLELINE,
    );
    text(
        dc,
        scale,
        [30., 542., 190., 20.],
        "ТВОЯ СЛЕДУЮЩАЯ ЦЕЛЬ",
        10.,
        GOLD,
        500,
        DT_SINGLELINE,
    );
    text(
        dc,
        scale,
        [30., 566., 190., 24.],
        "Начинается здесь.",
        14.,
        MUTED,
        400,
        DT_SINGLELINE,
    );
    text(
        dc,
        scale,
        [286., 18., 430., 24.],
        &format!(
            "NEXUS  /  {}  ·  {}",
            if state.args.uninstall {
                "УДАЛЕНИЕ"
            } else if state.args.update {
                "ОБНОВЛЕНИЕ"
            } else {
                "УСТАНОВКА"
            },
            env!("CARGO_PKG_VERSION")
        ),
        11.,
        MUTED,
        500,
        DT_SINGLELINE,
    );
    line(dc, scale, &[(286., 518.), (872., 518.)], BORDER, 1.);
    let step = match state.page {
        Page::Welcome | Page::License | Page::UninstallOptions => 1,
        Page::Options | Page::UninstallConfirm => 2,
        _ => 3,
    };
    let steps = if state.args.uninstall {
        ["Параметры", "Подтверждение", "Удаление"]
    } else if state.args.update {
        ["Подготовка", "Завершение Nexus", "Обновление"]
    } else {
        ["Знакомство", "Параметры", "Установка"]
    };
    for (i, label) in steps.iter().enumerate() {
        let x = 286. + i as f32 * 196.;
        let active = i + 1 == step;
        rounded(
            dc,
            scale,
            [x, 69., 22., 22.],
            if active { GOLD } else { SURFACE },
            if active { GOLD } else { BORDER },
            22.,
        );
        text(
            dc,
            scale,
            [x, 69., 22., 22.],
            &format!("{}", i + 1),
            11.,
            if active { BG } else { MUTED },
            600,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        text(
            dc,
            scale,
            [x + 32., 70., 154., 22.],
            label,
            12.,
            if active { TEXT } else { MUTED },
            500,
            DT_SINGLELINE,
        );
    }
    let (heading, subtitle) = match state.page {
        Page::UninstallOptions => (
            "До следующей миссии.",
            "Выбери, что сделать с твоими данными.",
        ),
        Page::UninstallConfirm => ("Удалить личные данные?", "Это действие нельзя отменить."),
        Page::Welcome => (
            "Всё для следующей миссии.",
            "Твой Warframe-компаньон. В одном месте.",
        ),
        Page::Options if state.args.update => (
            "Обновим твой Nexus.",
            "Коллекция, билды и настройки останутся с тобой.",
        ),
        Page::Options => ("Устроимся поудобнее.", "Выбери, где будет жить Nexus."),
        Page::License => ("Открытый код. Твой Nexus.", "Лицензия MIT · Warframe Nexus"),
        Page::Installing if state.args.uninstall => (
            "Завершаем нашу миссию.",
            "Подожди, пока Nexus освободит своё место.",
        ),
        Page::Installing if state.args.update => (
            "Nexus становится лучше.",
            "Обновляем приложение. Твои данные остаются на месте.",
        ),
        Page::Installing => (
            "Nexus обретает форму.",
            "Можно выдохнуть. Всё остальное — за нами.",
        ),
        Page::Complete if state.args.uninstall => ("Nexus удалён.", "Спасибо, что был с нами."),
        Page::Complete if state.args.update => (
            "Nexus обновлён.",
            "Открываем новую версию с твоими данными.",
        ),
        Page::Complete => ("Ты готов к следующей цели.", "Warframe Nexus установлен."),
        Page::Error => (
            "Давай попробуем ещё раз.",
            if state.args.uninstall {
                "Удаление не завершено."
            } else {
                "Установка не завершена."
            },
        ),
    };
    text(
        dc,
        scale,
        [286., 117., 590., 42.],
        heading,
        28.,
        TEXT,
        600,
        DT_SINGLELINE,
    );
    text(
        dc,
        scale,
        [286., 167., 590., 28.],
        subtitle,
        15.,
        MUTED,
        400,
        DT_SINGLELINE,
    );
    match state.page {
        Page::UninstallOptions => {
            for (y, selected, body) in [
                (
                    228.,
                    !state.args.erase_data,
                    "Коллекция, билды, настройки и фото останутся.\nПри повторной установке ты сможешь продолжить.",
                ),
                (
                    340.,
                    state.args.erase_data,
                    "Удалить приложение, коллекцию, билды, настройки\nи кеш из папки Nexus.",
                ),
            ] {
                rounded(
                    dc,
                    scale,
                    [286., y, 586., 100.],
                    SURFACE,
                    if selected { GOLD } else { BORDER },
                    16.,
                );
                text(
                    dc,
                    scale,
                    [306., y + 62., 540., 34.],
                    body,
                    12.,
                    MUTED,
                    400,
                    DT_WORDBREAK,
                );
            }
            text(
                dc,
                scale,
                [286., 463., 586., 32.],
                &state.args.directory.to_string_lossy(),
                12.,
                MUTED,
                400,
                DT_SINGLELINE | DT_PATH_ELLIPSIS,
            );
        }
        Page::UninstallConfirm => {
            rounded(dc, scale, [286., 228., 586., 194.], SURFACE, 0x806344, 16.);
            text(
                dc,
                scale,
                [310., 251., 536., 30.],
                "Коллекция и билды будут удалены",
                20.,
                GOLD,
                600,
                DT_SINGLELINE,
            );
            text(
                dc,
                scale,
                [310., 303., 536., 94.],
                "Вместе с приложением удалятся сохранённые цели,\nизбранное, настройки, фото и другие данные Nexus.\n\nЧтобы оставить их, нажми «Назад» и выбери сохранение.",
                14.,
                MUTED,
                400,
                DT_WORDBREAK,
            );
            text(
                dc,
                scale,
                [286., 451., 586., 40.],
                "Файлы, добавленные вручную вне папки data, не затрагиваются.",
                12.,
                MUTED,
                400,
                DT_WORDBREAK,
            );
        }
        Page::Welcome => {
            for (i, (icon, title, body)) in [
                (
                    "01",
                    "Твой арсенал",
                    "Энциклопедия, коллекция и конструктор билдов.",
                ),
                (
                    "02",
                    "Твой следующий фарм",
                    "Реликвии, награды, цены Market и состояние мира.",
                ),
                (
                    "03",
                    "Всегда под рукой",
                    "Каталог включён. Сохранённые данные доступны без сети.",
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = 220. + i as f32 * 67.;
                text(
                    dc,
                    scale,
                    [286., y + 4., 34., 24.],
                    icon,
                    13.,
                    GOLD,
                    500,
                    DT_SINGLELINE,
                );
                text(
                    dc,
                    scale,
                    [334., y, 536., 25.],
                    title,
                    16.,
                    TEXT,
                    600,
                    DT_SINGLELINE,
                );
                text(
                    dc,
                    scale,
                    [334., y + 29., 536., 25.],
                    body,
                    13.,
                    MUTED,
                    400,
                    DT_SINGLELINE,
                );
            }
            text(
                dc,
                scale,
                [286., 558., 340., 23.],
                "Windows 10 / 11 · x64 · Без прав администратора",
                11.,
                MUTED,
                400,
                DT_SINGLELINE,
            );
        }
        Page::Options => {
            rounded(dc, scale, [286., 218., 454., 42.], SURFACE, BORDER, 10.);
            text(
                dc,
                scale,
                [286., 267., 586., 19.],
                if state.args.update {
                    if state.waiting {
                        "Ждём завершения приложения перед заменой файлов."
                    } else {
                        "Обновление в текущей папке. Твои данные сохраняются."
                    }
                } else {
                    "Можно выбрать другой диск. Нужно около 100 МБ свободного места."
                },
                12.,
                MUTED,
                400,
                DT_SINGLELINE,
            );
            rounded(dc, scale, [286., 350., 586., 102.], SURFACE, BORDER, 16.);
            text(
                dc,
                scale,
                [306., 369., 540., 24.],
                "Твои данные останутся с тобой",
                15.,
                GOLD,
                500,
                DT_SINGLELINE,
            );
            text(
                dc,
                scale,
                [306., 402., 540., 40.],
                "Обновление и удаление приложения сохраняют коллекцию,\nнастройки и билды. Новые фото и цены требуют интернета.",
                13.,
                MUTED,
                400,
                DT_WORDBREAK,
            );
        }
        Page::License => {
            rounded(dc, scale, [286., 214., 586., 294.], SURFACE, BORDER, 12.);
            let (top, length) = state.license_scroll.thumb(270.);
            rounded(dc, scale, [848., 228., 6., 270.], BG, BG, 6.);
            let thumb = if state.scroll_grab.is_some() {
                GOLD
            } else {
                0x84775f
            };
            rounded(dc, scale, [848., 228. + top, 6., length], thumb, thumb, 6.);
        }
        Page::Installing => {
            let cx = 579.;
            let cy = 288.;
            for i in 0..12 {
                let angle = state.phase + i as f32 * std::f32::consts::TAU / 12.;
                let x = cx + angle.cos() * 38.;
                let y = cy + angle.sin() * 38.;
                let shade = if i < 4 { GOLD } else { BORDER };
                rounded(dc, scale, [x - 3., y - 3., 6., 6.], shade, shade, 6.);
            }
            text(
                dc,
                scale,
                [286., 351., 586., 32.],
                &state.status,
                18.,
                TEXT,
                500,
                DT_CENTER | DT_SINGLELINE,
            );
            if !state.args.uninstall {
                rounded(dc, scale, [286., 405., 586., 7.], SURFACE, SURFACE, 7.);
                if state.displayed > 0.1 {
                    rounded(
                        dc,
                        scale,
                        [286., 405., 586. * state.displayed / 100., 7.],
                        GOLD,
                        GOLD,
                        7.,
                    );
                }
                text(
                    dc,
                    scale,
                    [286., 427., 586., 28.],
                    &format!("{}%", state.displayed.floor() as u32),
                    15.,
                    GOLD,
                    500,
                    DT_CENTER | DT_SINGLELINE,
                );
            }
            text(
                dc,
                scale,
                [286., 474., 586., 24.],
                if state.args.uninstall {
                    "Закончим удаление, прежде чем закрыть это окно."
                } else {
                    "Закончим настройку, прежде чем закрыть установщик."
                },
                12.,
                MUTED,
                400,
                DT_CENTER | DT_SINGLELINE,
            );
        }
        Page::Complete => {
            rounded(dc, scale, [286., 223., 586., 184.], SURFACE, BORDER, 18.);
            text(
                dc,
                scale,
                [310., 242., 536., 30.],
                if state.args.uninstall {
                    "✓  Всё готово"
                } else {
                    "✓  Добро пожаловать в Nexus"
                },
                21.,
                GOLD,
                500,
                DT_SINGLELINE,
            );
            text(
                dc,
                scale,
                [310., 287., 536., 50.],
                if state.args.uninstall && state.args.erase_data {
                    "Приложение и его личные данные удалены.\nТы всегда можешь установить Nexus заново."
                } else if state.args.uninstall {
                    "Твои данные сохранены в папке приложения.\nУстанови Nexus в ту же папку, чтобы продолжить."
                } else if state.installed.as_ref().is_some_and(|r| r.restart) {
                    "Чтобы завершить обновление файлов, перезагрузи компьютер.\nПосле этого запусти Nexus через меню «Пуск»."
                } else {
                    "Каталог готов к работе. При первом запуске Nexus\nобновит игровые данные, если есть интернет."
                },
                14.,
                MUTED,
                400,
                DT_WORDBREAK,
            );
            text(
                dc,
                scale,
                [310., 357., 536., 32.],
                &state.args.directory.to_string_lossy(),
                12.,
                MUTED,
                400,
                DT_SINGLELINE | DT_PATH_ELLIPSIS,
            );
        }
        Page::Error => {
            text(
                dc,
                scale,
                [286., 226., 586., 210.],
                state
                    .error
                    .split("\nЖурнал:")
                    .next()
                    .unwrap_or(&state.error),
                15.,
                MUTED,
                400,
                DT_WORDBREAK,
            );
        }
    }
    if !state.error.is_empty() && state.page != Page::Error {
        text(
            dc,
            scale,
            [286., 464., 586., 45.],
            &state.error,
            12.,
            0xffa6a0,
            400,
            DT_WORDBREAK,
        );
    }
    let pen = CreatePen(PS_SOLID, 1, color(BORDER));
    let old_pen = SelectObject(dc, pen.into());
    let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
    let _ = RoundRect(
        dc,
        0,
        0,
        width,
        height,
        (24. * scale) as i32,
        (24. * scale) as i32,
    );
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    let _ = DeleteObject(pen.into());
    let _ = BitBlt(target, 0, 0, width, height, Some(dc), 0, 0, SRCCOPY);
    SelectObject(dc, old);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(dc);
}
