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
use crate::motion::{Frames, WM_FRAME};
use std::cell::RefCell;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_ESCAPE, VK_RETURN, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("MadarEclipse");
/// Closes the window a moment after a choice.
const TIMER_HIDE: usize = 1;
const AUTO_HIDE_MS: u32 = 750;

const OPEN_MS: f32 = 150.0;
const CLOSE_MS: f32 = 170.0;
/// Full dark <-> light choreography duration (~1.55s: smooth glide, brief dwell at totality, glide out).
const TOGGLE_MS: f32 = 1550.0;
const MIDPOINT_T: f32 = MIDPOINT_SEC / DURATION_SEC;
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
    frames: Frames,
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
    dragging: bool,
    /// Space or Enter was down when the window opened, as after Enter on the wheel;
    /// until it is let go it is not a press here.
    key_held: bool,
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
            frames: Frames::new(hwnd),
            painter,
            center: POINT::default(),
            scale: 1.0,
            visible: false,
            t: 0.0,
            applied_light: false,
            anim: Anim::Idle,
            opening: None,
            closing: None,
            dragging: false,
            key_held: false,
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
        self.stop_hiding();
        self.dragging = false;
        self.drag_moved = false;
        self.key_held = key_down();
        self.visible = true;

        self.draw();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.frames.run();
    }

    fn stop_hiding(&self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_HIDE) };
    }

    /// Leaving for another window does not undo a choice whose eclipse is still under way.
    fn leave(&mut self) {
        if let Anim::Glide { to, .. } = self.anim
            && self.visible
            && self.closing.is_none()
        {
            self.anim = Anim::Idle;
            self.apply_os_theme(to >= MIDPOINT_T);
        }
        self.begin_close();
    }

    fn on_key(&mut self, vk: VIRTUAL_KEY, repeat: bool) {
        if repeat {
            return;
        }
        if vk == VK_ESCAPE {
            self.begin_close();
        } else if (vk == VK_SPACE || vk == VK_RETURN) && !self.key_held {
            self.toggle(true);
        }
    }

    fn begin_close(&mut self) {
        if !self.visible || self.closing.is_some() {
            return;
        }
        self.closing = Some(Instant::now());
        self.opening = None;
        self.stop_hiding();
        self.dragging = false;
        let _ = unsafe { ReleaseCapture() };
        self.frames.run();
    }

    fn hide_now(&mut self) {
        self.visible = false;
        self.opening = None;
        self.closing = None;
        self.stop_hiding();
        self.anim = Anim::Idle;
        self.dragging = false;
        self.frames.stop();
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Linear time progression: `paint::thumb_pos_norm(t)` already carries the two-stage ease + totality dwell.
    fn toggle(&mut self, auto_hide: bool) {
        let target = if self.t < MIDPOINT_T { 1.0 } else { 0.0 };
        self.start_glide(target, TOGGLE_MS, auto_hide);
    }

    fn start_glide(&mut self, to: f32, duration_ms: f32, auto_hide: bool) {
        self.closing = None;
        self.stop_hiding();
        self.anim = Anim::Glide {
            from: self.t,
            to,
            started: Instant::now(),
            duration_ms: duration_ms.max(120.0),
            auto_hide,
        };
        self.frames.run();
    }

    /// Fires Windows OS theme + wallpaper switch right at totality (`MIDPOINT_T`).
    fn maybe_apply_os_theme(&mut self) {
        self.apply_os_theme(self.t >= MIDPOINT_T);
    }

    fn apply_os_theme(&mut self, want_light: bool) {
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
        let mut moving = false;
        // A key let go before this window had the keyboard sends it no message.
        self.key_held = self.key_held && key_down();

        if let Some(started) = self.opening {
            if started.elapsed().as_secs_f32() * 1000.0 >= OPEN_MS {
                self.opening = None;
            } else {
                moving = true;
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
                    unsafe { SetTimer(Some(self.hwnd), TIMER_HIDE, AUTO_HIDE_MS, None) };
                }
            } else {
                moving = true;
            }
        }

        if let Some(started) = self.closing {
            if started.elapsed().as_secs_f32() * 1000.0 >= CLOSE_MS {
                self.hide_now();
                return;
            }
            moving = true;
        }

        self.draw();

        if !moving {
            self.frames.stop();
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
            self.leave();
            return;
        }
        if Self::in_track(lx, ly) {
            self.dragging = true;
            self.drag_moved = false;
            self.drag_start_x = lx;
            self.drag_start_pos = thumb_pos_norm(self.t);
            self.anim = Anim::Idle;
            self.stop_hiding();
            unsafe { SetCapture(self.hwnd) };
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
            // Drawn with the next refresh, however often the mouse reports.
            self.frames.run();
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

fn key_down() -> bool {
    [VK_SPACE, VK_RETURN].iter().any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_FRAME => {
            with_state(State::tick);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_HIDE => {
            with_state(State::begin_close);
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
            // Bit 30: the key was down already.
            with_state(|s| s.on_key(VIRTUAL_KEY(wparam.0 as u16), lparam.0 >> 30 & 1 == 1));
            LRESULT(0)
        }
        WM_KEYUP => {
            with_state(|s| s.key_held = false);
            LRESULT(0)
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            with_state(State::leave);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: VIRTUAL_KEY, repeat: bool) {
        let hwnd = with_state(|s| s.hwnd).unwrap();
        let l = LPARAM(1 | (repeat as isize) << 30);
        unsafe { SendMessageW(hwnd, WM_KEYDOWN, Some(WPARAM(vk.0 as usize)), Some(l)) };
    }

    /// Where the thumb is going, if it moves.
    fn going() -> Option<f32> {
        with_state(|s| match s.anim {
            Anim::Glide { to, .. } => Some(to),
            Anim::Idle => None,
        })
        .unwrap()
    }

    #[test]
    fn a_held_key_toggles_once() {
        crate::app_tests::hide_thread();
        open(POINT { x: 800, y: 500 }, None, None);
        with_state(|s| s.t = 0.0);
        key(VK_SPACE, false);
        assert_eq!(going(), Some(1.0));
        // As if past the middle: a second toggle would turn back.
        with_state(|s| s.t = 0.9);
        key(VK_SPACE, true);
        key(VK_RETURN, true);
        assert_eq!(going(), Some(1.0));
        key(VK_SPACE, false);
        assert_eq!(going(), Some(0.0));
        // Enter still down from the wheel is no press here until it is let go.
        with_state(|s| (s.t, s.anim, s.key_held) = (0.0, Anim::Idle, true));
        key(VK_RETURN, false);
        assert_eq!(going(), None);
        let hwnd = with_state(|s| s.hwnd).unwrap();
        unsafe { SendMessageW(hwnd, WM_KEYUP, Some(WPARAM(VK_RETURN.0 as usize)), None) };
        key(VK_RETURN, false);
        assert_eq!(going(), Some(1.0));
    }

    #[test]
    fn leaving_keeps_the_chosen_theme() {
        crate::app_tests::hide_thread();
        open(POINT { x: 800, y: 500 }, None, None);
        with_state(|s| (s.t, s.applied_light) = (0.0, false));
        key(VK_SPACE, false);
        let hwnd = with_state(|s| s.hwnd).unwrap();
        unsafe { SendMessageW(hwnd, WM_ACTIVATE, Some(WPARAM(WA_INACTIVE as usize)), None) };
        std::thread::sleep(std::time::Duration::from_millis(200));
        with_state(State::tick);
        assert_eq!(with_state(|s| (s.visible, s.applied_light)), Some((false, true)));
    }

    #[test]
    fn dwell_holds_thumb_at_center() {
        let a = thumb_pos_norm(2.15 / DURATION_SEC);
        let b = thumb_pos_norm(2.45 / DURATION_SEC);
        assert!(a.abs() < 1e-4);
        assert!(b.abs() < 1e-4);
    }
}
