//! The wheel: pages, slots, hit testing and placement. Drawing is in `paint`.

pub mod paint;
pub mod ring;

use crate::audio::output::Device;
use crate::config::{Config, SystemAction, SystemItem};
use crate::icons::Icon;
use std::rc::Rc;
use windows::Win32::Foundation::{POINT, RECT};

/// Places of every wheel.
const PLACES: usize = 8;
/// Where the output devices start on the Sound page.
pub const FIRST_OUTPUT: usize = 6;

// Logical pixels, from DESIGN.md.
pub const PLATE_R: f32 = 170.0;
pub const OUTER_R: f32 = 166.0;
pub const INNER_R: f32 = 66.0;
pub const HUB_R: f32 = 58.0;
pub const ICON_R: f32 = 117.0;
pub const GAP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Root,
    System,
    MyApps,
    Tools,
    Sites,
    Sound,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Run,
    TaskManager,
    Terminal,
    ScreenOff,
    ShutDown,
    RestartPc,
    Downloads,
    RestartExplorer,
    Settings,
    MyApp(usize),
    Tool(usize),
    SystemApp(usize),
    Site(usize),
    /// The first free place of a folder.
    AddItems,
    VolumeUp,
    VolumeDown,
    Mute,
    /// An output device.
    Output(usize),
    SoundSettings,
    Bluetooth,
    BluetoothSettings,
    PlayPause,
    Headset,
    Google,
    Eclipse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Open(Page),
    Do(Action),
    Disabled,
    /// A free place: keeps the wheel whole and does nothing.
    Empty,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub label: String,
    /// Segoe Fluent Icons code point.
    pub icon: char,
    /// Drawn instead of `icon` once it is loaded.
    pub image: Option<Rc<Icon>>,
    /// `icon` is a site's first letter, drawn on a disc until its icon is saved.
    pub letter: bool,
    /// Icon color on dark themes, then on light ones, when Colored icons is on.
    pub color: Option<(u32, u32)>,
    pub target: Target,
}

fn slot(label: &str, icon: char, target: Target) -> Slot {
    Slot {
        label: label.to_string(),
        icon,
        image: None,
        letter: false,
        color: None,
        target,
    }
}

fn tinted(s: Slot, dark: u32, light: u32) -> Slot {
    Slot { color: Some((dark, light)), ..s }
}

/// A site shows its first letter or digit until its own icon is saved.
fn site(label: &str, i: usize) -> Slot {
    let first = label.chars().find(|c| c.is_alphanumeric());
    let first = first.and_then(|c| c.to_uppercase().next());
    Slot {
        letter: first.is_some(),
        ..slot(label, first.unwrap_or('\u{E774}'), Target::Do(Action::Site(i)))
    }
}

/// Icon color of a built-in System action on dark themes, then on light ones.
fn system_color(a: SystemAction) -> (u32, u32) {
    match a {
        SystemAction::Run => (0x4CC9F0, 0x0B7FAB),
        SystemAction::TaskManager => (0x6BD48A, 0x1F8A43),
        SystemAction::RestartExplorer => (0xF7C948, 0xA06E00),
        SystemAction::Terminal => (0xB9A6FF, 0x6B4FD8),
        SystemAction::Downloads => (0x4C8DF6, 0x1A66E0),
        SystemAction::ShutDown => (0xFF6B6B, 0xD23B3B),
        SystemAction::RestartPc => (0xFF9F5A, 0xBF590D),
        SystemAction::ScreenOff => (0x9AA8C7, 0x56658A),
    }
}

fn system_action(a: SystemAction) -> Action {
    match a {
        SystemAction::Run => Action::Run,
        SystemAction::TaskManager => Action::TaskManager,
        SystemAction::RestartExplorer => Action::RestartExplorer,
        SystemAction::Terminal => Action::Terminal,
        SystemAction::Downloads => Action::Downloads,
        SystemAction::ShutDown => Action::ShutDown,
        SystemAction::RestartPc => Action::RestartPc,
        SystemAction::ScreenOff => Action::ScreenOff,
    }
}

pub fn slots(page: Page, c: &Config) -> Vec<Slot> {
    use Action::*;
    use Target::*;
    let fill = |mut items: Vec<Slot>| {
        while items.len() < PLACES {
            items.push(slot("", ' ', Empty));
        }
        items
    };
    let folder = |mut items: Vec<Slot>, add: &str| {
        if items.len() < PLACES {
            items.push(slot(add, '\u{E710}', Do(AddItems)));
        }
        fill(items)
    };
    match page {
        Page::Root => vec![
            tinted(slot("My Apps", '\u{E734}', Open(Page::MyApps)), 0xF7C948, 0xA06E00),
            tinted(slot("Eclipse", '\u{E708}', Do(Eclipse)), 0xFFFFFF, 0x5B6B8C),
            tinted(slot("Sites", '\u{E774}', Open(Page::Sites)), 0x4CC9A6, 0x0E8A6A),
            tinted(slot("Google", '\u{E721}', Do(Google)), 0x4C8DF6, 0x1A66E0),
            tinted(slot("System", '\u{E770}', Open(Page::System)), 0xB9A6FF, 0x6B4FD8),
            tinted(slot("Win Settings", '\u{E713}', Do(Settings)), 0xAEB8C2, 0x6B7785),
            tinted(slot("Sound", '\u{E767}', Open(Page::Sound)), 0xFF9F5A, 0xBF590D),
            tinted(slot("Tools", '\u{EC7A}', Open(Page::Tools)), 0xFF6B6B, 0xD23B3B),
        ],
        Page::System => folder(
            (c.system.iter().enumerate())
                .map(|(i, item)| match item {
                    SystemItem::BuiltIn(a) => {
                        let (dark, light) = system_color(*a);
                        tinted(slot(a.label(), a.icon(), Do(system_action(*a))), dark, light)
                    }
                    SystemItem::App(a) => slot(&a.label, '\u{ECAA}', Do(SystemApp(i))),
                })
                .collect(),
            "Add app",
        ),
        Page::MyApps => folder(
            (c.my_apps.iter().enumerate())
                .map(|(i, a)| slot(&a.label, '\u{ECAA}', Do(MyApp(i))))
                .collect(),
            "Add app",
        ),
        Page::Tools => folder(
            (c.tools.iter().enumerate())
                .map(|(i, a)| slot(&a.label, '\u{ECAA}', Do(Tool(i))))
                .collect(),
            "Add app",
        ),
        Page::Sites => folder(
            (c.sites.iter().enumerate())
                .map(|(i, s)| site(&s.label, i))
                .collect(),
            "Add site",
        ),
        Page::Sound => fill(vec![
            tinted(slot("Volume up", '\u{E995}', Do(VolumeUp)), 0x6BD48A, 0x1F8A43),
            tinted(slot("Mute", '\u{E74F}', Do(Mute)), 0xFF6B6B, 0xD23B3B),
            tinted(slot("Volume down", '\u{E993}', Do(VolumeDown)), 0xFF9F5A, 0xBF590D),
            tinted(slot("Bluetooth", '\u{E702}', Do(Bluetooth)), 0x4C8DF6, 0x1A66E0),
            tinted(slot("Play/Pause", '\u{E768}', Do(PlayPause)), 0xB9A6FF, 0x6B4FD8),
            tinted(slot("Connect", '\u{E7F6}', Do(Headset)), 0x4CC9F0, 0x0B7FAB),
        ]),
    }
}

/// The Sound page's last places. Windows' own page shows the rest.
pub fn outputs(devices: &[Device]) -> Vec<Slot> {
    let places = PLACES - FIRST_OUTPUT;
    let mut shown: Vec<usize> = (0..devices.len()).collect();
    let more = devices.len() > places;
    if more {
        shown.truncate(places - 1);
        // The one in use is never hidden.
        if let Some(i) = devices.iter().position(|d| d.current)
            && !shown.contains(&i)
        {
            shown[places - 2] = i;
        }
    }
    let mut all: Vec<Slot> = (shown.into_iter())
        .map(|i| {
            let icon = if devices[i].current {
                '\u{E73E}'
            } else {
                '\u{E7F5}'
            };
            slot(&devices[i].name, icon, Target::Do(Action::Output(i)))
        })
        .collect();
    if more {
        all.push(slot("More", '\u{E712}', Target::Do(Action::SoundSettings)));
    }
    while all.len() < places {
        all.push(slot("", ' ', Target::Empty));
    }
    all
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Hub,
    Slot(usize),
    Outside,
}

/// Slot under an offset from the center, by angle only.
pub fn slot_at_angle(dx: f32, dy: f32, n: usize) -> usize {
    let step = std::f32::consts::TAU / n as f32;
    let from_top = dx.atan2(-dy);
    (from_top / step).round().rem_euclid(n as f32) as usize
}

/// Where an offset from the center points, in slots clockwise from the top: 0 to `n`.
pub fn turn_at(dx: f32, dy: f32, n: usize) -> f32 {
    (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0) * n as f32
}

/// `turn` counted so that it lies within half a round of `to`.
pub fn near(turn: f32, to: f32, n: usize) -> f32 {
    let half = n as f32 / 2.0;
    (turn - to + half).rem_euclid(n as f32) - half + to
}

/// The place closest to `turn` among the first `count` of `n`.
pub fn nearest_place(turn: f32, count: usize, n: usize) -> usize {
    let away = |i: usize| (near(turn, i as f32, n) - i as f32).abs();
    (0..count).min_by(|&a, &b| away(a).total_cmp(&away(b))).unwrap_or(0)
}

/// Where item `i` goes when the one at `from` moves to `to`.
pub fn moved(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        to
    } else if from < i && i <= to {
        i - 1
    } else if to <= i && i < from {
        i + 1
    } else {
        i
    }
}

/// What lies under an offset from the center, in logical pixels.
pub fn hit(dx: f32, dy: f32, n: usize) -> Hit {
    match dx.hypot(dy) {
        r if r < (HUB_R + INNER_R) / 2.0 => Hit::Hub,
        r if r <= PLATE_R => Hit::Slot(slot_at_angle(dx, dy, n)),
        _ => Hit::Outside,
    }
}

/// Center closest to `p` that keeps a wheel of radius `r` inside `area`.
pub fn place(p: POINT, r: i32, area: RECT) -> POINT {
    let fit = |v: i32, lo: i32, hi: i32| {
        if hi - lo < 2 * r {
            (lo + hi) / 2
        } else {
            v.clamp(lo + r, hi - r)
        }
    };
    POINT {
        x: fit(p.x, area.left, area.right),
        y: fit(p.y, area.top, area.bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_slot_is_at_twelve_and_order_is_clockwise() {
        for n in 1..=8 {
            for i in 0..n {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                let (dx, dy) = (ICON_R * a.sin(), -ICON_R * a.cos());
                assert_eq!(hit(dx, dy, n), Hit::Slot(i), "{i} of {n}");
            }
        }
    }

    #[test]
    fn slot_borders() {
        // Seven slots: the first one ends 25.71 degrees from the top.
        let at = |deg: f32| slot_at_angle(deg.to_radians().sin(), -deg.to_radians().cos(), 7);
        assert_eq!(at(25.0), 0);
        assert_eq!(at(26.5), 1);
        assert_eq!(at(-25.0), 0);
        assert_eq!(at(-26.5), 6);
        assert_eq!(at(180.5), 4);
        assert_eq!(at(179.5), 3);
    }

    #[test]
    fn moving_an_item_makes_room() {
        let after = |from, to| (0..5).map(|i| moved(i, from, to)).collect::<Vec<_>>();
        assert_eq!(after(1, 3), [0, 3, 1, 2, 4]);
        assert_eq!(after(3, 0), [1, 2, 3, 0, 4]);
        assert_eq!(after(2, 2), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_dragged_item_stays_among_the_items() {
        assert_eq!(turn_at(1.0, 0.0, 8), 2.0);
        assert_eq!(turn_at(-1.0, 0.0, 8), 6.0);
        assert_eq!(near(7.5, 0.0, 8), -0.5);
        assert_eq!(near(0.5, 7.0, 8), 8.5);
        // Three items: past them the nearer end is the place.
        assert_eq!(nearest_place(1.2, 3, 8), 1);
        assert_eq!(nearest_place(4.0, 3, 8), 2);
        assert_eq!(nearest_place(7.0, 3, 8), 0);
        assert_eq!(nearest_place(7.6, 8, 8), 0);
    }

    #[test]
    fn radii() {
        assert_eq!(hit(0.0, 0.0, 7), Hit::Hub);
        assert_eq!(hit(0.0, -61.0, 7), Hit::Hub);
        assert_eq!(hit(0.0, -63.0, 7), Hit::Slot(0));
        assert_eq!(hit(0.0, -170.5, 7), Hit::Outside);
    }

    #[test]
    fn placement_stays_on_screen() {
        let area = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let at = |x, y| {
            let c = place(POINT { x, y }, 170, area);
            (c.x, c.y)
        };
        assert_eq!(at(-900, 500), (-900, 500));
        assert_eq!(at(-1920, 0), (-1750, 170));
        assert_eq!(at(-1, 1079), (-170, 870));
        let small = RECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 1000,
        };
        let c = place(POINT { x: 5, y: 5 }, 170, small);
        assert_eq!((c.x, c.y), (100, 170));
    }

    #[test]
    fn output_devices() {
        let some = |n: usize, current: usize| -> Vec<Device> {
            (0..n)
                .map(|i| Device {
                    id: i.to_string(),
                    name: format!("Device {i}"),
                    current: i == current,
                })
                .collect()
        };
        let shown = |n, current| -> Vec<Target> {
            outputs(&some(n, current))
                .iter()
                .map(|s| s.target)
                .collect()
        };
        let out = |i| Target::Do(Action::Output(i));
        let more = Target::Do(Action::SoundSettings);
        assert_eq!(shown(0, 0), [Target::Empty; 2]);
        assert_eq!(shown(1, 0), [out(0), Target::Empty]);
        assert_eq!(shown(2, 1), [out(0), out(1)]);
        assert_eq!(shown(3, 0), [out(0), more]);
        assert_eq!(shown(9, 7), [out(7), more]);
        let icons: Vec<char> = outputs(&some(2, 1)).iter().map(|s| s.icon).collect();
        assert_eq!(icons[..2], ['\u{E7F5}', '\u{E73E}']);
    }

    #[test]
    fn pages() {
        let mut c = Config::default();
        assert_eq!(slots(Page::Root, &c).len(), 8);
        let system = slots(Page::System, &c);
        assert_eq!(system.len(), 8);
        assert_eq!(system[2].target, Target::Do(Action::RestartExplorer));
        assert_eq!(system[3].target, Target::Do(Action::Terminal));
        assert_eq!(system[4].target, Target::Do(Action::Downloads));
        assert_eq!(system[5].target, Target::Do(Action::ShutDown));
        assert_eq!(system[6].target, Target::Do(Action::RestartPc));
        assert_eq!(system[7].target, Target::Do(Action::ScreenOff));
        c.system = vec![
            SystemItem::BuiltIn(SystemAction::Run),
            SystemItem::App(crate::config::App {
                label: "Custom".into(),
                path: "C:\\cmd.exe".into(),
                args: String::new(),
            }),
        ];
        let custom_sys = slots(Page::System, &c);
        assert_eq!(custom_sys[0].target, Target::Do(Action::Run));
        assert_eq!(custom_sys[1].target, Target::Do(Action::SystemApp(1)));
        assert_eq!(custom_sys[2].target, Target::Do(Action::AddItems));
        assert_eq!(custom_sys[3].target, Target::Empty);
        assert_eq!(slots(Page::Sound, &c).len(), 8);
        assert_eq!(
            slots(Page::MyApps, &c)[0].target,
            Target::Do(Action::AddItems)
        );
        c.my_apps.push(crate::config::App {
            label: "مدار".into(),
            path: "C:\\madar.exe".into(),
            args: String::new(),
        });
        let mine = slots(Page::MyApps, &c);
        assert_eq!(mine[0].target, Target::Do(Action::MyApp(0)));
        assert_eq!(
            slots(Page::Tools, &c)[0].target,
            Target::Do(Action::AddItems)
        );
        let sound = slots(Page::Sound, &c);
        assert_eq!(sound[3].target, Target::Do(Action::Bluetooth));
        assert_eq!(sound[4].target, Target::Do(Action::PlayPause));
        assert_eq!(sound[5].target, Target::Do(Action::Headset));
        let root = slots(Page::Root, &c);
        assert_eq!(root[1].target, Target::Do(Action::Eclipse));
        assert_eq!(root[3].target, Target::Do(Action::Google));
        assert_eq!(root[7].target, Target::Open(Page::Tools));
        c.tools = vec![c.my_apps[0].clone(); 8];
        let tools = slots(Page::Tools, &c);
        assert_eq!(tools.len(), 8);
        assert_eq!(tools[7].target, Target::Do(Action::Tool(7)));
        c.sites.push(crate::config::Site {
            label: "قوقل".into(),
            url: "https://google.com".into(),
            browser: None,
        });
        let sites = slots(Page::Sites, &c);
        let targets: Vec<_> = sites.iter().map(|s| s.target).collect();
        let mut expected = [Target::Empty; 8];
        expected[0] = Target::Do(Action::Site(0));
        expected[1] = Target::Do(Action::AddItems);
        assert_eq!(targets, expected);
        for (items, can_add) in [(6, true), (7, true), (8, false)] {
            c.sites = vec![c.sites[0].clone(); items];
            let all = slots(Page::Sites, &c);
            assert_eq!(all.len(), 8);
            let add = Target::Do(Action::AddItems);
            assert_eq!(all.iter().any(|s| s.target == add), can_add);
            let empty = all.iter().filter(|s| s.target == Target::Empty).count();
            assert_eq!(empty, 8 - items - can_add as usize);
        }
    }
}
