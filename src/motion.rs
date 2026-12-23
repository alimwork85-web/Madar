//! What moves: a value on its way to another, and one message per screen refresh while anything does.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_APP};

/// The screen refreshed: time to draw the next frame.
pub const WM_FRAME: u32 = WM_APP + 51;
/// Between frames when Windows cannot say when the screen refreshes.
const FALLBACK: Duration = Duration::from_millis(10);

/// Sends `WM_FRAME` once per screen refresh while it runs. Its thread sleeps the rest of the time.
pub struct Frames(Arc<(Mutex<bool>, Condvar)>);

impl Frames {
    /// One for each window that lives as long as the program, so the thread is never ended.
    pub fn new(target: HWND) -> Self {
        let shared = Arc::new((Mutex::new(false), Condvar::new()));
        let (state, target) = (shared.clone(), target.0 as usize);
        std::thread::spawn(move || {
            let (on, wake) = &*state;
            loop {
                {
                    let on = on.lock().unwrap_or_else(PoisonError::into_inner);
                    drop(wake.wait_while(on, |on| !*on));
                }
                let asked = Instant::now();
                let waited = unsafe { DwmFlush() }.is_ok();
                // It can also return at once, as with the screen off.
                if !waited || asked.elapsed() < Duration::from_millis(1) {
                    std::thread::sleep(FALLBACK);
                }
                // Waits until the frame is drawn, so a slow one never piles up behind others.
                let hwnd = HWND(target as *mut _);
                unsafe { SendMessageW(hwnd, WM_FRAME, Some(WPARAM(0)), Some(LPARAM(0))) };
            }
        });
        Self(shared)
    }

    pub fn run(&self) {
        self.set(true);
    }

    pub fn stop(&self) {
        self.set(false);
    }

    fn set(&self, on: bool) {
        *self.0.0.lock().unwrap_or_else(PoisonError::into_inner) = on;
        if on {
            self.0.1.notify_one();
        }
    }
}

/// How long a `Glide` takes.
const GLIDE_MS: f32 = 140.0;

/// A value that eases to its goal, also when the goal changes on the way.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: f32,
    goal: f32,
    since: Option<Instant>,
}

impl Glide {
    pub fn at(value: f32) -> Self {
        Self { from: value, goal: value, since: None }
    }

    pub fn to(&mut self, goal: f32) {
        if goal != self.goal {
            *self = Self { from: self.now(), goal, since: Some(Instant::now()) };
        }
    }

    pub fn now(&self) -> f32 {
        let part = self.since.map_or(1.0, |s| (s.elapsed().as_secs_f32() * 1000.0 / GLIDE_MS).min(1.0));
        self.goal - (self.goal - self.from) * (1.0 - part).powi(3)
    }

    pub fn moving(&self) -> bool {
        self.since.is_some_and(|s| s.elapsed().as_secs_f32() * 1000.0 < GLIDE_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    #[test]
    fn a_glide_turns_without_a_jump() {
        let mut g = Glide::at(0.2);
        assert_eq!((g.now(), g.moving()), (0.2, false));
        g.to(0.8);
        assert!(g.moving() && g.now() < 0.4);
        std::thread::sleep(Duration::from_millis(40));
        let before = g.now();
        g.to(0.0);
        assert!((g.now() - before).abs() < 0.1 && before > 0.3);
        std::thread::sleep(Duration::from_millis(160));
        assert_eq!((g.now(), g.moving()), (0.0, false));
    }

    #[test]
    fn frames_come_only_while_they_run() {
        unsafe {
            let hwnd = CreateWindowExW(
                Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0,
                Some(HWND_MESSAGE), None, None, None,
            )
            .unwrap();
            let sent = |ms: u64| {
                // Sent messages arrive while the thread waits for any; the hidden STATIC ignores them.
                let end = Instant::now() + Duration::from_millis(ms);
                COUNT.set(0);
                let mut msg = MSG::default();
                while Instant::now() < end {
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE);
                    std::thread::sleep(Duration::from_millis(1));
                }
                COUNT.get()
            };
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, count as *const () as isize);
            let frames = Frames::new(hwnd);
            assert_eq!(sent(60), 0);
            frames.run();
            let n = sent(300);
            assert!((5..=200).contains(&n), "{n}");
            frames.stop();
            sent(40);
            assert_eq!(sent(60), 0);
            let _ = DestroyWindow(hwnd);
        }
    }

    thread_local! {
        static COUNT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    unsafe extern "system" fn count(
        h: HWND, m: u32, w: WPARAM, l: LPARAM,
    ) -> windows::Win32::Foundation::LRESULT {
        if m == WM_FRAME {
            COUNT.set(COUNT.get() + 1);
        }
        unsafe { DefWindowProcW(h, m, w, l) }
    }
}
