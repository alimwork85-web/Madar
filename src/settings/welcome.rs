//! The first start: says how to open the wheel and where to fill it.

use super::*;

const WELCOME_CLASS: PCWSTR = w!("MadarWelcome");
const WELCOME_STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0);
const WELCOME_W: i32 = 420;
const WELCOME_H: i32 = 210;

struct Welcome {
    hwnd: HWND,
    dpi: u32,
    font: HFONT,
    intro: HWND,
    ok: HWND,
    done: bool,
}

thread_local! {
    static WELCOME: RefCell<Option<Welcome>> = const { RefCell::new(None) };
    static INIT: Cell<u32> = const { Cell::new(96) };
}

fn with_welcome<R>(f: impl FnOnce(&mut Welcome) -> R) -> Option<R> {
    WELCOME.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Modal, with no owner. None when the window could not open.
pub fn show(theme: &str, hotkey: &str) -> Option<()> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        look::set(theme);
        let class = WNDCLASSW {
            lpfnWndProc: Some(welcome_proc),
            hInstance: module.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszClassName: WELCOME_CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut unused) = (96, 0);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        INIT.set(dpi.max(96));
        let area = info.rcWork;
        // Never larger than the screen, so its buttons stay in reach.
        let w = px(WELCOME_W, dpi).min(area.right - area.left);
        let h = px(WELCOME_H, dpi).min(area.bottom - area.top);
        let x = (area.left + area.right - w) / 2;
        let y = (area.top + area.bottom - h) / 2;
        let hwnd = CreateWindowExW(
            FORM_EX,
            WELCOME_CLASS,
            w!("Welcome to Madar"),
            WELCOME_STYLE,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(module.into()),
            None,
        )
        .ok()?;
        let text = format!(
            "Open the wheel with {hotkey}, or hold the Back mouse button.\n\n\
             To add your programs and sites, right-click the tray icon and choose Settings."
        );
        let (intro, ok) = with_welcome(|p| (p.intro, p.ok))?;
        set_text(intro, &text);
        look::show(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(ok));
        run(hwnd);
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
        Some(())
    }
}

fn run(hwnd: HWND) {
    let mut msg = MSG::default();
    unsafe {
        while IsWindow(Some(hwnd)).as_bool() {
            if with_welcome(|p| p.done).unwrap_or(true) {
                break;
            }
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                if msg.message == WM_QUIT {
                    PostQuitMessage(msg.wParam.0 as i32);
                }
                break;
            }
            if msg.message == WM_KEYDOWN && key(&msg) {
                continue;
            }
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Enter and Esc both close it.
fn key(msg: &MSG) -> bool {
    let close = matches!(VIRTUAL_KEY(msg.wParam.0 as u16), VK_ESCAPE | VK_RETURN);
    if close {
        with_welcome(|p| p.done = true);
    }
    close
}

fn create(hwnd: HWND) -> bool {
    let dpi = INIT.get();
    let label = WS_CHILD | WS_VISIBLE;
    let make = |class, text, style, id| unsafe { make(hwnd, class, text, style, id) };
    let p = Welcome {
        hwnd,
        dpi,
        font: message_font(dpi),
        intro: make(w!("STATIC"), "", label, 0),
        ok: make(w!("BUTTON"), "OK", button_style(true), IDOK.0 as u16),
        done: false,
    };
    let all = [p.intro, p.ok];
    let font = p.font;
    let complete = all.iter().all(|h| !h.is_invalid());
    WELCOME.with(|slot| *slot.borrow_mut() = Some(p));
    for h in all {
        look::font(h, font);
    }
    // A failed create ends in WM_NCDESTROY, which frees the rest.
    complete
}

fn arrange() {
    let Some((hwnd, dpi)) = with_welcome(|p| (p.hwnd, p.dpi)) else {
        return;
    };
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let at = |v| px(v, dpi);
    let (m, inner) = (at(MARGIN), rc.right - 2 * at(MARGIN));
    let btn = at(FORM_BTN_W);
    // The button keeps its place at the bottom; the text takes what is left.
    let by = rc.bottom - m - at(BTN_H);
    let plan = with_welcome(|p| {
        [
            (p.intro, m, m, inner, (by - at(GAP) - m).max(0)),
            (p.ok, rc.right - m - btn, by, btn, at(BTN_H)),
        ]
    });
    for (h, x, y, w, h2) in plan.into_iter().flatten() {
        let _ = unsafe { MoveWindow(h, x, y, w, h2, true) };
    }
    repaint(hwnd);
}

fn change_dpi(dpi: u32) {
    let font = message_font(dpi);
    let old = with_welcome(|p| {
        p.dpi = dpi;
        replace(&mut p.font, font)
    });
    let all = with_welcome(|p| [p.intro, p.ok]);
    for h in all.into_iter().flatten() {
        look::font(h, font);
    }
    if let Some(old) = old.filter(|f| !f.is_invalid()) {
        let _ = unsafe { DeleteObject(old.into()) };
    }
    arrange();
}

unsafe extern "system" fn welcome_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(done) = look::handle(hwnd, msg, w, l) {
        return done;
    }
    match msg {
        WM_CREATE if !create(hwnd) => return LRESULT(-1),
        WM_SIZE => arrange(),
        WM_COMMAND => match loword(w.0 as u32) {
            id if id == IDOK.0 as u16 || id == IDCANCEL.0 as u16 => {
                with_welcome(|p| p.done = true);
            }
            _ => {}
        },
        WM_CLOSE => {
            with_welcome(|p| p.done = true);
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let r = unsafe { *(l.0 as *const RECT) };
            let (cx, cy) = (r.right - r.left, r.bottom - r.top);
            let keep = SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, cx, cy, keep) };
            change_dpi((w.0 & 0xFFFF) as u32);
        }
        WM_NCDESTROY => {
            let gone = WELCOME.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.take()));
            if let Some(p) = gone.filter(|p| !p.font.is_invalid()) {
                let _ = unsafe { DeleteObject(p.font.into()) };
            }
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}
