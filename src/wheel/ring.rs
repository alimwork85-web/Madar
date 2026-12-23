//! What is drawn between the hub and the slots: the volume, the time left for a second press, a connection at work.

use crate::maintenance;
use std::time::Duration;

/// An arc around the hub. Turns are counted from the top, clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub from: f32,
    /// 0 to 1. A dot when the ring is not `arc`.
    pub sweep: f32,
    pub arc: bool,
    /// Opacity.
    pub ink: f32,
    /// Drawn like disabled text: not in effect yet, or muted.
    pub quiet: bool,
}

/// Opacity of the volume while muted.
pub const MUTED: f32 = 0.6;
/// The dot goes round once.
const ORBIT_MS: f32 = 900.0;
/// The dot closing into a ring, and the ring fading after it.
const JOIN_MS: f32 = 260.0;
pub const JOINED_MS: f32 = 560.0;

pub fn level(level: f32, ink: f32, muted: bool) -> Ring {
    Ring { from: 0.0, sweep: level.clamp(0.0, 1.0), arc: true, ink, quiet: muted }
}

/// `ms` after a press that waits for a second one: fills while a press does not count yet, then runs
/// out until the question leaves the hub at `end`.
pub fn question(ms: f32, end: f32) -> Ring {
    let lock = maintenance::LOCK.as_secs_f32() * 1000.0;
    let waits = ms < lock;
    let sweep = if waits { ms / lock } else { 1.0 - (ms - lock) / (end - lock) };
    Ring { from: 0.0, sweep: sweep.clamp(0.0, 1.0), arc: true, ink: 1.0, quiet: waits }
}

pub fn orbit_turn(at: Duration) -> f32 {
    (at.as_secs_f32() * 1000.0 / ORBIT_MS).fract()
}

pub fn orbit(at: Duration) -> Ring {
    Ring { from: orbit_turn(at), sweep: 0.0, arc: false, ink: 1.0, quiet: false }
}

/// `ms` after a success: the dot, last at `turn`, runs round into a whole ring, which then fades.
pub fn joined(ms: f32, turn: f32) -> Ring {
    let part = (ms / JOIN_MS).min(1.0);
    let fade = ((ms - JOIN_MS) / (JOINED_MS - JOIN_MS)).clamp(0.0, 1.0);
    Ring { from: turn, sweep: 1.0 - (1.0 - part).powi(3), arc: true, ink: 1.0 - fade, quiet: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_question_ring_says_when_a_press_counts() {
        let first = Instant::now();
        for ms in [0, 500, 999, 1000, 1001, 2500, 3999] {
            let counts = maintenance::confirmed(Some(first), first + Duration::from_millis(ms));
            let ring = question(ms as f32, 4000.0);
            assert_eq!(counts, !ring.quiet, "{ms}");
            assert!(ms == 0 || ring.sweep > 0.0, "{ms}");
        }
        assert_eq!(question(1000.0, 4000.0).sweep, 1.0);
        assert_eq!(question(2500.0, 4000.0).sweep, 0.5);
        assert_eq!(question(4000.0, 4000.0).sweep, 0.0);
    }

    #[test]
    fn a_dot_goes_round_and_closes() {
        assert_eq!(orbit(Duration::from_millis(1125)).from, 0.25);
        assert_eq!(joined(0.0, 0.25).sweep, 0.0);
        assert_eq!((joined(JOIN_MS, 0.25).sweep, joined(JOIN_MS, 0.25).ink), (1.0, 1.0));
        assert_eq!(joined(JOINED_MS, 0.25).ink, 0.0);
    }
}
