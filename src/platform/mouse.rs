//! Turning with the mouse (ours): while a mission holds the mouse (the desktop keeps it in the
//! window, a page captures it), its movement to the side turns player 1's robot by as much as
//! it moved (`dinput::robot_physics`). Not in a network game, whose computers tell each other
//! only the keys, and not while the map is up.

use super::advapi32;
use crate::host::time::Instant;
use std::sync::Mutex;
use std::time::Duration;

/// Preferences' choices: percent of one step of the 4096 a turn has for a count of the mouse
/// (100: a whole turn for 4096 counts), 0 off. REG_DWORD `MouseTurning`.
pub const CHOICES: [u32; 11] = [0, 25, 50, 75, 100, 125, 150, 200, 250, 300, 400];
const DEFAULT: u32 = 100;
/// Movement older than this is from a pause or a loading screen: it turns nothing.
const STALE: Duration = Duration::from_millis(250);
/// The most one of the game's frames turns: a quarter.
const MOST: i32 = 1024;

/// The movement to the side since the robot last took it.
#[derive(Default)]
struct Motion {
    counts: f32,
    /// what was less than a whole step last time
    rest: f32,
    taken: Option<Instant>,
}

impl Motion {
    fn moved(&mut self, counts: f32) {
        self.counts += counts;
    }

    /// The turn for the movement since the last call, in the game's 4096 a turn.
    fn take(&mut self, now: Instant, percent: u32) -> i32 {
        let counts = std::mem::take(&mut self.counts);
        let stale = self.taken.replace(now).is_none_or(|before| now.saturating_duration_since(before) > STALE);
        if stale || percent == 0 {
            self.rest = 0.0;
            return 0;
        }
        let steps = counts * percent as f32 / 100.0 + self.rest;
        let turn = steps.trunc();
        self.rest = steps - turn;
        (turn as i32).clamp(-MOST, MOST)
    }
}

static MOTION: Mutex<Motion> = Mutex::new(Motion { counts: 0.0, rest: 0.0, taken: None });

/// The window system: the held mouse went `counts` to the right (left: less than 0).
pub fn moved(counts: f32) {
    MOTION.lock().unwrap_or_else(|e| e.into_inner()).moved(counts);
}

/// The turn for this frame of the game.
pub fn take() -> i32 {
    MOTION.lock().unwrap_or_else(|e| e.into_inner()).take(Instant::now(), percent())
}

/// The setting in effect.
pub fn percent() -> u32 {
    advapi32::value("", "MouseTurning")
        .and_then(|(_, d)| Some(u32::from_le_bytes(d.get(..4)?.try_into().ok()?)))
        .map_or(DEFAULT, |p| p.min(CHOICES[CHOICES.len() - 1]))
}

/// Preferences' "Ok" or the page's bar: kept, and used from the next frame on.
pub fn set_percent(percent: u32) {
    advapi32::set_value("", "MouseTurning", 4, &percent.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::{MOST, Motion};
    use crate::host::time::Instant;
    use std::time::Duration;

    const FRAME: Duration = Duration::from_millis(27);

    /// A mouse already taken once, and the time of the next frame.
    fn running() -> (Motion, Instant) {
        let mut mouse = Motion::default();
        let start = Instant::now();
        mouse.take(start, 100);
        (mouse, start + FRAME)
    }

    #[test]
    fn the_robot_turns_as_far_as_the_mouse_went_once() {
        let (mut mouse, now) = running();
        mouse.moved(120.0);
        mouse.moved(-20.0);
        assert_eq!(mouse.take(now, 100), 100);
        assert_eq!(mouse.take(now + FRAME, 100), 0);
        mouse.moved(-300.0);
        assert_eq!(mouse.take(now + 2 * FRAME, 50), -150);
    }

    #[test]
    fn slow_movement_adds_up() {
        let (mut mouse, mut now) = running();
        let mut turned = 0;
        for _ in 0..8 {
            mouse.moved(1.0);
            turned += mouse.take(now, 25);
            now += FRAME;
        }
        assert_eq!(turned, 2);
    }

    #[test]
    fn movement_from_a_pause_turns_nothing() {
        let (mut mouse, now) = running();
        mouse.moved(500.0);
        assert_eq!(mouse.take(now + Duration::from_secs(3), 100), 0);
        mouse.moved(10.0);
        assert_eq!(mouse.take(now + Duration::from_secs(3) + FRAME, 100), 10, "and the next counts again");
    }

    #[test]
    fn off_turns_nothing_and_a_jerk_is_bounded() {
        let (mut mouse, now) = running();
        mouse.moved(500.0);
        assert_eq!(mouse.take(now, 0), 0);
        assert_eq!(mouse.take(now + FRAME, 100), 0, "nothing is saved up while it is off");
        mouse.moved(-9000.0);
        assert_eq!(mouse.take(now + 2 * FRAME, 100), -MOST);
    }
}
