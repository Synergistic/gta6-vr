//! (`veh_tool_hands_only`) At a car's locked door only the hands are drawn, with what they hold: a slim jim at
//! the window, or the phone that copies its key. The player's idea: "maybe we go hands only and hide the rest
//! of the body just to make that more consistent/smooth?" The eyes are not the character's there (tool.rs), so
//! its arms come from somewhere beside them.
//!
//! What of the body is not drawn is handsonly.rs's ([`crate::handsonly::Mode::Hands`]): all that is not the
//! hand ends at the wrist's joint. Here is only when:
//! * It begins with the thing in the hand.
//! * It is over at a moment that is not seen: on the way into the car the character is not drawn at all
//!   (`veh_entry_unseen`), and only once that holds for [`BEHIND_US`] is its body the player's own choice again.
//!   Without such a moment (given up at the door) a little after the last of it.
//!
//! Only with the motion controllers and in first person: in Gamepad mode all stays as it is. At the wires in
//! the seat it is so with `wires_by_hand` (wires.rs), where the character was not drawn before them.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static ON: AtomicBool = AtomicBool::new(true);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The character is not drawn for so long (us) before its body is the player's choice again: the timer hides it
/// a run or two after the hook said so, and pictures on their way still have it.
const BEHIND_US: u64 = 500_000;
/// The last sign of it is so old (us): over, where nothing hides the change.
const AFTER_US: u64 = 600_000;
/// What one hook call sees.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// The setting, the motion controllers, the player's own eyes.
    pub may: bool,
    /// The slim jim, or the phone that copies the key, is in the hand.
    pub tool: bool,
    /// The eyes are still held at the door.
    pub held: bool,
    /// The character is not drawn at all.
    pub unseen: bool,
}

/// From hook call to hook call.
#[derive(Clone, Copy, Debug)]
pub struct Alone {
    on: bool,
    /// The thing was last in the hand; the character is not drawn at all since (us; 0: it is).
    last_us: u64,
    unseen_us: u64,
}

impl Alone {
    pub const NEW: Alone = Alone {
        on: false,
        last_us: 0,
        unseen_us: 0,
    };

    /// One hook call: whether only the hands are to be drawn.
    pub fn step(&mut self, s: &Seen, now_us: u64) -> bool {
        if !s.may {
            *self = Alone::NEW;
            return false;
        }
        if !s.unseen {
            self.unseen_us = 0;
        } else if self.unseen_us == 0 {
            self.unseen_us = now_us.max(1);
        }
        if s.tool {
            (self.on, self.last_us) = (true, now_us);
        } else if s.unseen {
            self.on &= now_us.saturating_sub(self.unseen_us.max(self.last_us)) < BEHIND_US;
        } else {
            self.on &= s.held || now_us.saturating_sub(self.last_us) < AFTER_US;
        }
        self.on
    }
}

/// When a hook call last said so (us; 0: not now). It counts only while the calls go on.
static ALONE_US: AtomicU64 = AtomicU64::new(0);
const FRESH_US: u64 = 400_000;

pub fn tell(alone: bool, now_us: u64) {
    ALONE_US.store(if alone { now_us.max(1) } else { 0 }, Ordering::Relaxed);
}

/// The timer's question.
pub fn now(now_us: u64) -> bool {
    let at = ALONE_US.load(Ordering::Relaxed);
    at != 0 && now_us.saturating_sub(at) < FRESH_US
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 25_000;

    /// Hook calls with what `at` gives (ms): when it changed, and to what.
    fn run(ms: u64, at: impl Fn(u64) -> Seen) -> alloc::vec::Vec<(u64, bool)> {
        let (mut a, mut was, mut out) = (Alone::NEW, false, alloc::vec::Vec::new());
        for k in 0..ms * 1000 / DT {
            let t = k * DT / 1000;
            let on = a.step(&at(t), 5_000_000 + k * DT);
            if on != was {
                out.push((t, on));
            }
            was = on;
        }
        out
    }

    const MAY: Seen = Seen {
        may: true,
        tool: false,
        held: false,
        unseen: false,
    };

    #[test]
    fn the_body_is_back_behind_the_way_into_the_car() {
        // A key is over 0.7 s before the door opens; then the character is not drawn for 4 s.
        let key = |t: u64| Seen {
            tool: (1000..6000).contains(&t),
            held: (1000..6700).contains(&t),
            unseen: (6700..10_700).contains(&t),
            ..MAY
        };
        assert_eq!(run(14_000, key), [(1000, true), (7200, false)]);
        // A slim jim is still in the hand as the door opens.
        let jim = |t: u64| Seen {
            tool: (1000..7500).contains(&t),
            ..key(t)
        };
        assert_eq!(run(14_000, jim), [(1000, true), (7975, false)]);
        // Given up at the door, the eyes go back: soon after it, never in between.
        let left = |t: u64| Seen {
            tool: (1000..3000).contains(&t),
            held: (1000..3100).contains(&t),
            ..MAY
        };
        assert_eq!(run(9000, left), [(1000, true), (3575, false)]);
    }

    #[test]
    fn what_it_leaves_alone() {
        // The setting off, Gamepad mode, the view from behind; also in the middle of it.
        let not = |from: u64| {
            move |t: u64| Seen {
                may: t < from,
                tool: (1000..6000).contains(&t),
                ..MAY
            }
        };
        assert!(run(9000, not(0)).is_empty());
        assert_eq!(run(9000, not(2000)), [(1000, true), (2000, false)]);
        // An ordinary way into a car.
        let car = |t: u64| Seen {
            unseen: (500..4000).contains(&t),
            ..MAY
        };
        assert!(run(9000, car).is_empty());
    }

    #[test]
    fn the_timer_is_told_only_while_the_calls_go_on() {
        tell(true, 7_000_000);
        assert!(now(7_000_000) && !now(7_000_000 + FRESH_US));
        tell(false, 8_000_000);
        assert!(!now(8_000_000));
    }
}
