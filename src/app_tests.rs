//! The wheel's behavior, on a desktop nobody sees, without the real pointer or keys.

use super::*;
use std::cell::Cell;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::GetCurrentThreadId;

thread_local! {
    static POINTER: Cell<POINT> = const { Cell::new(POINT { x: 0, y: 0 }) };
}

pub fn pointer() -> POINT {
    POINTER.get()
}

fn point_at(x: i32, y: i32) {
    POINTER.set(POINT { x, y });
}

/// Every window this thread makes from now on stays out of sight.
pub fn hide_thread() {
    unsafe {
        let name = HSTRING::from(format!("MadarTest{}", GetCurrentThreadId()));
        let access = DESKTOP_CREATEWINDOW.0 | DESKTOP_READOBJECTS.0 | DESKTOP_WRITEOBJECTS.0;
        let desktop =
            CreateDesktopW(&name, None, None, Default::default(), access, None).unwrap();
        SetThreadDesktop(desktop).unwrap();
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// A wheel in the middle of the main screen, where the pointer is.
fn app(config: Config) -> App {
    hide_thread();
    let mut app = new_app(config, false).unwrap();
    // No summon button, so nothing hooks the mouse for it.
    app.paused = true;
    point_at(800, 500);
    app
}

fn at_slot(a: &App, i: usize) -> POINT {
    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 8.0).sin_cos();
    let r = wheel::ICON_R * a.scale;
    POINT {
        x: a.center.x + (r * sin) as i32,
        y: a.center.y - (r * cos) as i32,
    }
}

#[test]
fn a_page_knows_the_slot_under_the_pointer() {
    let mut a = app(Config::default());
    a.open(false);
    assert_eq!((a.hot, a.hub_hot), (None, true));
    POINTER.set(at_slot(&a, 4));
    a.set_hot(a.hit(pointer()));
    a.choose(4);
    assert_eq!((a.page, a.hot), (Page::System, Some(4)));
    a.back();
    assert_eq!((a.page, a.hot), (Page::Root, Some(4)));
    a.close();
    // In the corner the wheel moves away from the pointer.
    point_at(0, 0);
    a.open(false);
    assert_eq!(a.hit(pointer()), Hit::Outside);
    point_at(0, a.center.y);
    a.close();
    a.open(false);
    assert_eq!((a.hot, a.hub_hot), (Some(6), false));
}

#[test]
fn a_mark_puts_the_wheel_where_it_was_drawn() {
    let mut a = app(Config::default());
    a.open(false);
    a.close();
    // Toward slot 1, Eclipse, from another place than the last wheel.
    let start = POINT { x: 300, y: 900 };
    a.mark(start, POINT { x: 400, y: 800 });
    assert_eq!((a.center.x, a.center.y), (300, 900));
}

#[test]
fn a_late_result_leaves_a_newer_wheel_open() {
    let mut a = app(Config::default());
    // A mark started something slow; then the user opened the wheel.
    let slow = started(&mut a, Action::Google, None);
    a.open(false);
    slow.send(Ok(())).unwrap();
    a.launched();
    assert!(a.visible && a.running.is_empty());
    // Its error still shows, also after another wheel came and went.
    let slow = started(&mut a, Action::Google, None);
    a.close();
    slow.send(Err("Not found".into())).unwrap();
    a.launched();
    assert!(a.visible && a.message.as_deref() == Some("Not found"));
    // What was chosen in the wheel that shows closes it, on its slot.
    let ours = a.opening;
    let done = started(&mut a, Action::Google, Some(ours));
    done.send(Ok(())).unwrap();
    a.launched();
    assert_eq!((a.visible, a.chosen), (false, Some(3)));
}

/// An action at work that ends when the test says so.
fn started(a: &mut App, action: Action, opening: Option<u32>) -> std::sync::mpsc::Sender<Result<(), String>> {
    let (tx, result) = channel();
    a.running.push(Run { action, result, opening, slot: Some(3) });
    tx
}

#[test]
fn a_slow_start_does_not_hold_up_the_others() {
    let mut c = Config::default();
    c.system = vec![SystemItem::App(config::App {
        label: "Gone".into(),
        path: "C:\\madar-test\\gone.exe".into(),
        args: String::new(),
    })];
    let mut a = app(c);
    a.open(false);
    let ours = a.opening;
    let _slow = started(&mut a, Action::Google, Some(ours));
    a.launch(Action::SystemApp(0), Some(0));
    assert_eq!(a.running.len(), 2);
    // The same one again is the same press.
    a.launch(Action::SystemApp(0), Some(0));
    assert_eq!(a.running.len(), 2);
    // A question still gets its answer, but nothing is run here: only the first press.
    a.config.system.push(SystemItem::BuiltIn(config::SystemAction::ShutDown));
    a.go(Page::System);
    a.choose(1);
    assert!(a.asking().is_some_and(|ms| ms < 500.0));
}

#[test]
fn only_moving_and_volume_keys_repeat() {
    for page in [Page::Root, Page::System, Page::Sound] {
        for (_, key) in WHEEL_KEYS {
            let arrow = [VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN].contains(&key);
            let volume = [VK_1, VK_3, VK_NUMPAD1, VK_NUMPAD3].contains(&key);
            assert_eq!(repeats(key, page), arrow || (volume && page == Page::Sound), "{key:?}");
        }
    }
}

#[test]
fn pages_spread_from_the_slot_that_opened_them() {
    let mut a = app(Config::default());
    a.open(false);
    a.choose(7);
    assert_eq!(a.page_in.map(|(_, from, back)| (from, back)), Some((7, false)));
    a.back();
    assert_eq!(a.page_in.map(|(_, from, back)| (from, back)), Some((7, true)));
}

fn with_tools(names: &[&str]) -> Config {
    let tool = |n: &&str| config::App {
        label: n.to_string(),
        path: format!("C:\\madar-test\\{n}.exe"),
        args: String::new(),
    };
    Config { tools: names.iter().map(tool).collect(), ..Config::default() }
}

fn labels(a: &App) -> Vec<&str> {
    a.slots.iter().map(|s| s.label.as_str()).filter(|l| !l.is_empty()).collect()
}

#[test]
fn dragging_an_item_moves_it_and_saves() {
    let mut a = app(with_tools(&["A", "B", "C", "D"]));
    a.open(false);
    a.go(Page::Tools);
    let p: Vec<POINT> = (0..8).map(|i| at_slot(&a, i)).collect();
    let hub = a.center;
    // Within the drag distance it is still a press.
    a.left_down(p[1]);
    a.mouse_moved(POINT { x: p[1].x + 5, y: p[1].y });
    assert!(a.drag_item.is_none());
    // Esc puts it back and keeps the page; letting go then does nothing.
    a.mouse_moved(p[3]);
    assert_eq!(a.drag_item.map(|d| (d.from, d.to)), Some((1, 3)));
    a.key(FIRST_WHEEL_KEY);
    assert!(a.drag_item.is_none() && a.page == Page::Tools);
    assert!(a.left_up(p[3]).is_none() && a.running.is_empty());
    // Over the hub it goes home, and letting go there neither saves nor goes back.
    a.left_down(p[1]);
    a.mouse_moved(p[3]);
    assert!(a.left_up(hub).is_none() && a.page == Page::Tools);
    // Add and the free places are no items, and past the last item is the last place.
    a.left_down(p[4]);
    a.mouse_moved(p[1]);
    assert!(a.drag_item.is_none());
    a.pressed = None;
    a.left_down(p[1]);
    a.mouse_moved(p[2]);
    a.mouse_moved(p[4]);
    let (list, from, to) = a.left_up(p[4]).unwrap();
    assert_eq!((list, from, to), (List::Tools, 1, 3));
    assert_eq!(labels(&a), ["A", "C", "D", "B", "Add app"]);
    let _ = std::fs::create_dir_all(settings_path().parent().unwrap());
    APP.with(|cell| *cell.borrow_mut() = Some(a));
    // An open Settings window follows, and keeps its chosen item (B).
    settings::open(HOST, Some(List::Tools)).unwrap();
    let items = unsafe {
        let window = FindWindowW(w!("MadarSettings"), None).unwrap();
        FindWindowExW(Some(window), None, w!("ListBox"), None).unwrap()
    };
    let ask = |m, i| unsafe { SendMessageW(items, m, Some(WPARAM(i)), None).0 };
    ask(LB_SETCURSEL, 1);
    reorder(list, from, to);
    assert_eq!((ask(LB_GETCURSEL, 0), ask(LB_GETCOUNT, 0)), (3, 4));
    let mut text = [0u16; 8];
    unsafe { SendMessageW(items, LB_GETTEXT, Some(WPARAM(3)), Some(LPARAM(text.as_mut_ptr() as isize))) };
    assert_eq!(text[0], u16::from(b'B'));
    assert!(!settings::is_editing());
    settings::close();
    let saved = config::load(&settings_path()).unwrap();
    let names: Vec<_> = saved.tools.iter().map(|t| t.label.clone()).collect();
    assert_eq!(names, ["A", "C", "D", "B"]);
    with_app(|a| {
        assert!(a.visible && a.message.is_none());
        assert_eq!(labels(a), ["A", "C", "D", "B", "Add app"]);
        a.close();
    });
    APP.with(|cell| cell.take());
    let _ = std::fs::remove_dir_all(settings_path().parent().unwrap());
}

#[test]
fn a_drag_from_the_hub_or_the_first_page_moves_nothing() {
    let mut a = app(with_tools(&["A", "B"]));
    a.open(false);
    let (first, third) = (at_slot(&a, 0), at_slot(&a, 2));
    a.left_down(first);
    a.mouse_moved(third);
    assert!(a.drag_item.is_none() && a.left_up(third).is_none());
    assert_eq!(a.page, Page::Root);
    a.left_down(a.center);
    a.mouse_moved(first);
    assert!(a.drag_item.is_none() && a.left_up(first).is_none());
    // As before: from the hub to a slot chooses it.
    assert_eq!(a.page, Page::MyApps);
}

#[test]
fn frames_stop_when_nothing_moves() {
    let mut a = app(Config::default());
    a.open(true);
    assert!(a.moving());
    std::thread::sleep(std::time::Duration::from_millis(200));
    a.tick();
    assert!(!a.moving());
    // At work: the dot moves until the answer comes, then a ring closes and goes.
    a.headset_connecting = true;
    a.start_orbit();
    assert!(a.moving() && !a.rings()[0].arc);
    a.join_orbit();
    a.headset_connecting = false;
    assert!(a.moving() && a.rings()[0].arc);
    std::thread::sleep(std::time::Duration::from_millis(600));
    a.tick();
    assert!(!a.moving() && a.rings().is_empty());
}

#[test]
fn the_volume_ring_follows_the_sound_slot() {
    let mut a = app(Config::default());
    a.open(false);
    let set = |a: &mut App, percent, muted| {
        a.volume = Some(Ok(Volume { percent, muted }));
        a.draw();
        std::thread::sleep(std::time::Duration::from_millis(160));
        a.rings()
    };
    assert!(set(&mut a, 40, false).is_empty());
    a.hot = Some(6);
    let ring = set(&mut a, 40, false)[0];
    assert_eq!((ring.sweep, ring.ink, ring.quiet), (0.4, 1.0, false));
    let ring = set(&mut a, 90, true)[0];
    assert_eq!((ring.sweep, ring.ink, ring.quiet), (0.9, wheel::ring::MUTED, true));
    a.hot = None;
    assert!(set(&mut a, 90, true).is_empty());
}
