//! The first start: offers a few programs from the Start menu, so the wheel
//! does not open empty.

use super::*;
use start_menu::Entry;
use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW};

const WELCOME_CLASS: PCWSTR = w!("MadarWelcome");
const WELCOME_STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0);
const WELCOME_W: i32 = 420;
const WELCOME_H: i32 = 420;
const WELCOME_MIN: i32 = 320;
/// Room for three lines of the intro.
const INTRO_H: i32 = 64;
const ID_LIST: u16 = 410;
/// Start menu ids worth offering after the default browser, in this order.
const SUGGESTED: [&str; 5] = [
    "Microsoft.Windows.Explorer",
    "Microsoft.WindowsTerminal_",
    "Microsoft.WindowsNotepad_",
    "Microsoft.WindowsCalculator_",
    "Microsoft.ScreenSketch_",
];
/// The browser and the next two start checked.
const CHECKED: usize = 3;

struct Welcome {
    hwnd: HWND,
    dpi: u32,
    font: HFONT,
    intro: HWND,
    list: HWND,
    add: HWND,
    skip: HWND,
    offered: Vec<Entry>,
    done: bool,
    chosen: Option<Vec<Entry>>,
}

thread_local! {
    static WELCOME: RefCell<Option<Welcome>> = const { RefCell::new(None) };
    static INIT: Cell<u32> = const { Cell::new(96) };
}

fn with_welcome<R>(f: impl FnOnce(&mut Welcome) -> R) -> Option<R> {
    WELCOME.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The name Windows gives the program that opens web links.
fn default_browser() -> String {
    let mut buf = [0u16; 260];
    let mut len = buf.len() as u32;
    let got = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_FRIENDLYAPPNAME,
            w!("https"),
            w!("open"),
            Some(windows::core::PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    };
    if got.is_err() {
        return String::new();
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// The programs to offer, best first: the default browser, then `SUGGESTED`.
fn suggestions(entries: &[Entry], browser: &str) -> Vec<Entry> {
    let id = |e: &Entry| e.path.strip_prefix(actions::START_APPS).unwrap_or("").to_string();
    let browser = browser.trim();
    let mut out: Vec<Entry> = (entries.iter())
        .filter(|e| !browser.is_empty() && e.name.eq_ignore_ascii_case(browser))
        .take(1)
        .cloned()
        .collect();
    for wanted in SUGGESTED {
        let found = entries.iter().find(|e| {
            let id = id(e);
            id == wanted.trim_end_matches('_') || (wanted.ends_with('_') && id.starts_with(wanted))
        });
        if let Some(e) = found.filter(|e| !out.contains(e)) {
            out.push(e.clone());
        }
    }
    out
}

/// Modal, with no owner. None when the user skips or nothing could be offered.
pub fn ask(theme: &str, hotkey: &str) -> Option<Vec<Entry>> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let wait = SetCursor(LoadCursorW(None, IDC_WAIT).ok());
        let offered = suggestions(&start_menu::entries(), &default_browser());
        SetCursor(Some(wait));
        if offered.is_empty() {
            return None;
        }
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
        let intro = format!(
            "Open the wheel with {hotkey}, or hold the Back mouse button. \
             Checked programs go on its Apps page; Settings changes them later."
        );
        let (list, intro_h) = with_welcome(|p| {
            p.offered = offered.clone();
            (p.list, p.intro)
        })?;
        set_text(intro_h, &intro);
        fill(list, offered.iter().map(|e| &e.name));
        for i in 0..offered.len().min(CHECKED) {
            send(list, LB_SETSEL, 1, i as isize);
        }
        look::show(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(list));
        run(hwnd);
        let chosen = with_welcome(|p| p.chosen.take()).flatten();
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
        chosen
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

/// Enter adds, Esc skips; Space in the list checks a row by itself.
fn key(msg: &MSG) -> bool {
    let Some(skip) = with_welcome(|p| p.skip) else {
        return false;
    };
    match VIRTUAL_KEY(msg.wParam.0 as u16) {
        VK_ESCAPE => {
            with_welcome(|p| p.done = true);
        }
        VK_RETURN if msg.hwnd == skip => {
            with_welcome(|p| p.done = true);
        }
        VK_RETURN => add(),
        _ => return false,
    }
    true
}

fn add() {
    with_welcome(|p| {
        let checked = |&i: &usize| send(p.list, LB_GETSEL, i, 0) > 0;
        let chosen = (0..p.offered.len()).filter(checked);
        p.chosen = Some(chosen.map(|i| p.offered[i].clone()).collect());
        p.done = true;
    });
}

fn create(hwnd: HWND) -> bool {
    let dpi = INIT.get();
    let label = WS_CHILD | WS_VISIBLE;
    let checklist = (list_style() | WINDOW_STYLE((LBS_NOINTEGRALHEIGHT | LBS_MULTIPLESEL) as u32))
        & !WINDOW_STYLE(LBS_NOTIFY as u32);
    let make = |class, text, style, id| unsafe { make(hwnd, class, text, style, id) };
    let p = Welcome {
        hwnd,
        dpi,
        font: message_font(dpi),
        intro: make(w!("STATIC"), "", label, 0),
        list: make(w!("LISTBOX"), "", checklist, ID_LIST),
        add: make(w!("BUTTON"), "Add", button_style(true), IDOK.0 as u16),
        skip: make(w!("BUTTON"), "Skip", button_style(false), IDCANCEL.0 as u16),
        offered: Vec::new(),
        done: false,
        chosen: None,
    };
    let all = [p.intro, p.list, p.add, p.skip];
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
    let (btn, gap) = (at(FORM_BTN_W), at(GAP));
    let top = m + at(INTRO_H);
    // The buttons keep their place at the bottom; the list takes what is left.
    let by = rc.bottom - m - at(BTN_H);
    let plan = with_welcome(|p| {
        [
            (p.intro, m, m, inner, at(INTRO_H) - gap),
            (p.list, m, top, inner, (by - at(12) - top).max(0)),
            (p.add, rc.right - m - 2 * btn - gap, by, btn, at(BTN_H)),
            (p.skip, rc.right - m - btn, by, btn, at(BTN_H)),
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
    let all = with_welcome(|p| [p.intro, p.list, p.add, p.skip]);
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
        WM_GETMINMAXINFO => {
            let dpi = with_welcome(|p| p.dpi).unwrap_or(96);
            let info = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
            (info.ptMinTrackSize.x, info.ptMinTrackSize.y) =
                (px(WELCOME_MIN, dpi), px(WELCOME_MIN, dpi));
            return LRESULT(0);
        }
        WM_COMMAND => match loword(w.0 as u32) {
            id if id == IDOK.0 as u16 => add(),
            id if id == IDCANCEL.0 as u16 => {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, id: &str) -> Entry {
        Entry {
            name: name.into(),
            path: format!("{}{id}", actions::START_APPS),
        }
    }

    #[test]
    fn offers_browser_then_known_programs() {
        let all = [
            entry("Calculator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            entry("Google Chrome", "Chrome"),
            entry("File Explorer", "Microsoft.Windows.Explorer"),
            entry("Explorer Plus", "Microsoft.Windows.ExplorerPlus"),
            entry("Terminal", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
            entry("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App"),
        ];
        let names = |v: Vec<Entry>| v.into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(
            names(suggestions(&all, "google chrome")),
            ["Google Chrome", "File Explorer", "Terminal", "Calculator"]
        );
        assert_eq!(
            names(suggestions(&all, "")),
            ["File Explorer", "Terminal", "Calculator"]
        );
        assert!(suggestions(&[], "Edge").is_empty());
    }
}
