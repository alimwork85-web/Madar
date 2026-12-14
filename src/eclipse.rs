//! Magical Eclipse Dark Mode overlay window for Windows.
//!
//! Opens centered on the active monitor as a frameless layered window (`WS_EX_LAYERED`),
//! supports both click-to-toggle (smooth eclipse animation) and horizontal drag scrubbing,
//! and flips Windows OS Light/Dark mode (apps + taskbar/system) + desktop wallpaper
//! right at the peak of the solar eclipse (`t = 0.5`).

pub mod paint;
pub mod theme;

use paint::{
    CARD_H, CARD_W, DURATION_SEC, EclipsePainter, MIDPOINT_SEC, THUMB_R, THUMB_TRAVEL, TRACK_H,
    TRACK_W, t_from_pos_norm, thumb_pos_norm, thumb_x,
};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_ESCAPE, VK_RETURN, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("MadarEclipse");
const TIMER_FRAME: usize = 1;
const FRAME_MS: u32 = 16;

const OPEN_MS: f32 = 150.0;
const CLOSE_MS: f32 = 170.0;
/// Full dark <-> light choreography duration (~1.55s: smooth glide, brief dwell at totality, glide out).
const TOGGLE_MS: f32 = 1550.0;
const MIDPOINT_T: f32 = MIDPOINT_SEC / DURATION_SEC;
const AUTO_HIDE_AFTER: Duration = Duration::from_millis(750);
const DRAG_THRESHOLD: f32 = 6.0;

#[derive(Clone, Copy)]
enum Anim {
    Idle,
    /// Smooth toggle animation from `from` to `to` over `duration_ms`.
    Glide {
        from: f32,
        to: f32,
        started: Instant,
        duration_ms: f32,
        auto_hide: bool,
    },
}

struct State {
    hwnd: HWND,
    painter: EclipsePainter,
    center: POINT,
    scale: f32,
    visible: bool,
    /// 0.0 = Dark (Moon on right), 1.0 = Light (Sun on left).
    t: f32,
    /// Current OS theme state already applied by us (or read on open).
    applied_light: bool,
    anim: Anim,
    opening: Option<Instant>,
    closing: Option<Instant>,
    auto_hide_at: Option<Instant>,
    dragging: bool,
    drag_moved: bool,
    drag_start_x: f32,
    drag_start_pos: f32,
    dark_wallpaper: Option<String>,
    light_wallpaper: Option<String>,
}

thread_local! {
    static ECLIPSE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    ECLIPSE.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Opens the Magical Eclipse overlay centered on the monitor containing `near`.
pub fn open(near: POINT, dark_wallpaper: Option<String>, light_wallpaper: Option<String>) {
    let initialized = ECLIPSE.with(|cell| cell.borrow().is_some());
    if !initialized {
        let Ok(state) = create_state() else {
            return;
        };
        ECLIPSE.with(|cell| *cell.borrow_mut() = Some(state));
    }
    with_state(|s| s.show(near, dark_wallpaper, light_wallpaper));
}

fn create_state() -> windows::core::Result<State> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Madar Eclipse"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let painter = EclipsePainter::new()?;
        Ok(State {
            hwnd,
            painter,
            center: POINT::default(),
            scale: 1.0,
            visible: false,
            t: 0.0,
            applied_light: false,
            anim: Anim::Idle,
            opening: None,
            closing: None,
            auto_hide_at: None,
            dragging: false,
            drag_moved: false,
            drag_start_x: 0.0,
            drag_start_pos: 1.0,
            dark_wallpaper: None,
            light_wallpaper: None,
        })
    }
}

fn monitor_center_and_scale(near: POINT) -> (POINT, f32) {
    unsafe {
        let hmon = MonitorFromPoint(near, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let center = if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcWork;
            POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            }
        } else {
            near
        };
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() {
            (dpi_x as f32 / 96.0).clamp(1.0, 3.0)
        } else {
            1.0
        };
        (center, scale)
    }
}

impl State {
    fn show(
        &mut self,
        near: POINT,
        dark_wallpaper: Option<String>,
        light_wallpaper: Option<String>,
    ) {
        let (center, scale) = monitor_center_and_scale(near);
        self.center = center;
        self.scale = scale;
        self.dark_wallpaper = dark_wallpaper;
        self.light_wallpaper = light_wallpaper;

        let is_light = theme::is_light();
        self.applied_light = is_light;
        self.t = if is_light { 1.0 } else { 0.0 };
        self.anim = Anim::Idle;
        self.opening = Some(Instant::now());
        self.closing = None;
        self.auto_hide_at = None;
        self.dragging = false;
        self.drag_moved = false;
        self.visible = true;

        self.draw();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None);
        }
    }

    fn begin_close(&mut self) {
        if !self.visible || self.closing.is_some() {
            return;
        }
        self.closing = Some(Instant::now());
        self.opening = None;
        self.auto_hide_at = None;
        self.dragging = false;
        unsafe {
            let _ = ReleaseCapture();
            SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None);
        }
    }

    fn hide_now(&mut self) {
        self.visible = false;
        self.opening = None;
        self.closing = None;
        self.auto_hide_at = None;
        self.anim = Anim::Idle;
        self.dragging = false;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_FRAME);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// Linear time progression: `paint::thumb_pos_norm(t)` already carries the two-stage ease + totality dwell.
    fn toggle(&mut self, auto_hide: bool) {
        let target = if self.t < MIDPOINT_T { 1.0 } else { 0.0 };
        self.start_glide(target, TOGGLE_MS, auto_hide);
    }

    fn start_glide(&mut self, to: f32, duration_ms: f32, auto_hide: bool) {
        self.closing = None;
        self.auto_hide_at = None;
        self.anim = Anim::Glide {
            from: self.t,
            to,
            started: Instant::now(),
            duration_ms: duration_ms.max(120.0),
            auto_hide,
        };
        unsafe { SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None) };
    }

    /// Fires Windows OS theme + wallpaper switch right at totality (`MIDPOINT_T`).
    fn maybe_apply_os_theme(&mut self) {
        let want_light = self.t >= MIDPOINT_T;
        if want_light == self.applied_light {
            return;
        }
        self.applied_light = want_light;
        let dark_wp = self.dark_wallpaper.clone();
        let light_wp = self.light_wallpaper.clone();
        std::thread::spawn(move || {
            theme::apply(want_light, dark_wp.as_deref(), light_wp.as_deref());
        });
    }

    fn tick(&mut self) {
        if !self.visible {
            return;
        }
        let mut keep_timer = false;

        if let Some(started) = self.opening {
            if started.elapsed().as_secs_f32() * 1000.0 >= OPEN_MS {
                self.opening = None;
            } else {
                keep_timer = true;
            }
        }

        if let Anim::Glide {
            from,
            to,
            started,
            duration_ms,
            auto_hide,
        } = self.anim
        {
            let u = (started.elapsed().as_secs_f32() * 1000.0 / duration_ms).min(1.0);
            self.t = from + (to - from) * u;
            self.maybe_apply_os_theme();
            if u >= 1.0 {
                self.t = to;
                self.anim = Anim::Idle;
                if auto_hide {
                    self.auto_hide_at = Some(Instant::now() + AUTO_HIDE_AFTER);
                    keep_timer = true;
                }
            } else {
                keep_timer = true;
            }
        }

        if let Some(when) = self.auto_hide_at {
            if Instant::now() >= when {
                self.begin_close();
                keep_timer = true;
            } else {
                keep_timer = true;
            }
        }

        if let Some(started) = self.closing {
            if started.elapsed().as_secs_f32() * 1000.0 >= CLOSE_MS {
                self.hide_now();
                return;
            }
            keep_timer = true;
        }

        self.draw();

        if !keep_timer && !self.dragging {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_FRAME) };
        }
    }

    fn current_alpha(&self) -> f32 {
        if let Some(s) = self.closing {
            let u = (s.elapsed().as_secs_f32() * 1000.0 / CLOSE_MS).min(1.0);
            (1.0 - u).powi(2)
        } else if let Some(s) = self.opening {
            let u = (s.elapsed().as_secs_f32() * 1000.0 / OPEN_MS).min(1.0);
            1.0 - (1.0 - u).powi(3)
        } else {
            1.0
        }
    }

    fn draw(&mut self) {
        let alpha = self.current_alpha();
        let _ = self
            .painter
            .present(self.hwnd, self.center, self.scale, self.t, alpha);
    }

    fn local_pt(&self, lparam: LPARAM) -> (f32, f32) {
        let px = (lparam.0 & 0xFFFF) as i16 as f32;
        let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        let w = (paint::WIN_W * self.scale).ceil();
        let h = (paint::WIN_H * self.scale).ceil();
        ((px - w * 0.5) / self.scale, (py - h * 0.5) / self.scale)
    }

    fn in_card(lx: f32, ly: f32) -> bool {
        lx.abs() <= CARD_W * 0.5 && ly.abs() <= CARD_H * 0.5
    }

    fn in_track(lx: f32, ly: f32) -> bool {
        lx.abs() <= TRACK_W * 0.5 + 12.0 && ly.abs() <= TRACK_H * 0.5 + 12.0
    }

    fn on_lbutton_down(&mut self, lparam: LPARAM) {
        let (lx, ly) = self.local_pt(lparam);
        if !Self::in_card(lx, ly) {
            self.begin_close();
            return;
        }
        if Self::in_track(lx, ly) {
            self.dragging = true;
            self.drag_moved = false;
            self.drag_start_x = lx;
            self.drag_start_pos = thumb_pos_norm(self.t);
            self.anim = Anim::Idle;
            self.auto_hide_at = None;
            unsafe {
                SetCapture(self.hwnd);
                SetTimer(Some(self.hwnd), TIMER_FRAME, FRAME_MS, None);
            }
        }
    }

    fn on_mouse_move(&mut self, lparam: LPARAM) {
        if !self.dragging {
            return;
        }
        let (lx, _ly) = self.local_pt(lparam);
        let dx = lx - self.drag_start_x;
        if dx.abs() >= DRAG_THRESHOLD {
            self.drag_moved = true;
        }
        if self.drag_moved {
            // Keep the liquid-glass thumb attached 1:1 to the pointer via inverse smoothstep.
            let next_pos = (self.drag_start_pos + dx / THUMB_TRAVEL).clamp(-1.0, 1.0);
            self.t = t_from_pos_norm(next_pos);
            self.maybe_apply_os_theme();
            self.draw();
        }
    }

    fn on_lbutton_up(&mut self, lparam: LPARAM) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        let _ = unsafe { ReleaseCapture() };

        if !self.drag_moved {
            // Simple click on the track or thumb -> full magical eclipse toggle!
            let (lx, _ly) = self.local_pt(lparam);
            let tx = thumb_x(self.t);
            let clicked_thumb = (lx - tx).abs() <= THUMB_R;
            let target = if clicked_thumb {
                if self.t < MIDPOINT_T { 1.0 } else { 0.0 }
            } else if lx < 0.0 {
                1.0
            } else {
                0.0
            };
            if (target - self.t).abs() < 0.05 {
                // Already on that side: toggle anyway so any click feels responsive.
                self.toggle(true);
            } else {
                self.start_glide(target, TOGGLE_MS, true);
            }
        } else {
            // Released after dragging: snap cleanly to nearest side.
            let target = if self.t >= MIDPOINT_T { 1.0 } else { 0.0 };
            let dist = (target - self.t).abs();
            let ms = (dist * TOGGLE_MS).clamp(180.0, TOGGLE_MS);
            self.start_glide(target, ms, true);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TIMER_FRAME => {
            with_state(State::tick);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            with_state(|s| s.on_lbutton_down(lparam));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with_state(|s| s.on_mouse_move(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with_state(|s| s.on_lbutton_up(lparam));
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            with_state(State::begin_close);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = VIRTUAL_KEY(wparam.0 as u16);
            if vk == VK_ESCAPE {
                with_state(State::begin_close);
            } else if vk == VK_SPACE || vk == VK_RETURN {
                with_state(|s| s.toggle(true));
            }
            LRESULT(0)
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            with_state(State::begin_close);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwell_holds_thumb_at_center() {
        let a = thumb_pos_norm(2.15 / DURATION_SEC);
        let b = thumb_pos_norm(2.45 / DURATION_SEC);
        assert!(a.abs() < 1e-4);
        assert!(b.abs() < 1e-4);
    }
}
