//! B and the phone on foot (`phone_no_crouch`): a B that puts the phone away, or that comes while it
//! goes, is never a crouch, neither then nor later.
//!
//! Run 58: the scanner's B closed it at 329.2 s, three more Bs reached the game before the phone was away
//! at 334.1, and at 336.5 the character went down with no button given for 3.9 s. The game's wanted
//! posture goes over some 30 ms after the button (stance.rs), and it did not do so once the phone was
//! away (stance.rs would have written that), so the crouch was asked for with the phone out and the body
//! only followed later. Run 53 had the same three Bs and the same crouch. So:
//!
//! * with the phone out the game's own crouch control is kept from it, call by call;
//! * the interface's event for the last step back says that the phone goes away: the host gives the game
//!   no more B from there (`GAME_NO_B`, before the hand lets the phone down);
//! * should the game want a crouch all the same once the hand has let the phone down, or later with no
//!   new B, the host is asked for one press of B, which takes it back.
//!
//! The first B pressed once the phone is away is the player's own, and ends all this at once.
//!
//! For the log: what ran from the app's exit until the phone was away. After the scanner that took 4.4 to
//! 4.9 s each of the 8 times that B closed it (runs 53, 54 and 58), however many Bs followed; from the
//! home screen it takes 1.5 s.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::phoneui::{self, Event};
use crate::toolwatch::Tasks;

/// The last step back is believed for this long at most (4.6 s was the longest until the phone was away).
const GOING_US: u64 = 6_000_000;
/// After the hand has let the phone down a B that was cut off there has ended for the game too.
const SETTLE_US: u64 = 250_000;
/// The host is asked for the press for this long (it gives one, of 120 ms, as it is first asked), and
/// again after this long if the game still wants the crouch; so many times at most.
const ASK_US: u64 = 200_000;
const AGAIN_US: u64 = 700_000;
const ASKS: u8 = 2;
/// With the phone away a crouch nobody asked for is looked out for this long (2.8 s in run 58).
const AFTER_US: u64 = 5_000_000;
/// The tasks are followed this long from the app's exit.
const TASKS_US: u64 = 8_000_000;
/// Lines a session at most.
const LINES: u32 = 40;

static ON: AtomicBool = AtomicBool::new(true);

/// The setting `phone_no_crouch`.
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

// --- What the interface tells ----------------------------------------------------------------------

/// When an app was left last, and when the phone's last step back was (us; 0: never).
static EXIT_US: AtomicU64 = AtomicU64::new(0);
static BACK_US: AtomicU64 = AtomicU64::new(0);
/// The phone goes away since that step back.
static GOING: AtomicBool = AtomicBool::new(false);

/// An event of the phone's interface is queued (phonehooks.rs; any thread). "Back" came 9 times in the
/// runs 51 to 58 and the phone went away each time; an app that is left for the home screen says "exit",
/// and where the phone stays out something has the focus afterwards.
pub fn event(e: &Event, now_us: u64) {
    match (e.kind, e.hash) {
        (phoneui::SELECT, phoneui::EXIT) => EXIT_US.store(now_us.max(1), Ordering::Relaxed),
        (phoneui::SELECT, phoneui::BACK) => {
            BACK_US.store(now_us.max(1), Ordering::Relaxed);
            GOING.store(true, Ordering::Release);
        }
        (phoneui::FOCUS, _) => GOING.store(false, Ordering::Release),
        _ => {}
    }
}

fn still_going(going: bool, back_us: u64, now_us: u64) -> bool {
    going && now_us.saturating_sub(back_us) < GOING_US
}

/// The phone is out and goes away: no B is the game's.
pub fn going(now_us: u64) -> bool {
    ON.load(Ordering::Relaxed)
        && still_going(
            GOING.load(Ordering::Acquire),
            BACK_US.load(Ordering::Relaxed),
            now_us,
        )
}

// --- One outing of the phone -----------------------------------------------------------------------

/// What one call sees.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// On foot; the phone is out; the hand holds it up (the task that ends first, pedask.rs).
    pub on_foot: bool,
    pub out: bool,
    pub held_up: bool,
    /// The controllers' B is down.
    pub b: bool,
    /// The game's word (sidestep.rs): the posture the character is in, and the one it is to be in.
    pub posture: Option<(u32, u32)>,
}

pub struct Leave {
    /// Followed, from the phone's coming out until a while after it was away.
    on: bool,
    out: bool,
    since: u64,
    away: u64,
    /// The character was to stand as the phone came out.
    stood: bool,
    /// The hand has held it up, and when it let it down.
    held: bool,
    down: u64,
    b: bool,
    presses: u32,
    /// When the game first wanted a crouch.
    low: u64,
    asked: u8,
    next: u64,
    /// The app's exit, or the last step back, from which the tasks are followed.
    from: u64,
    tasks: Tasks,
    lines: u32,
}

impl Leave {
    pub const NEW: Leave = Leave {
        on: false,
        out: false,
        since: 0,
        away: 0,
        stood: false,
        held: false,
        down: 0,
        b: false,
        presses: 0,
        low: 0,
        asked: 0,
        next: 0,
        from: 0,
        tasks: Tasks::NEW,
        lines: 0,
    };

    /// Whether the posture is wanted (an outing is followed).
    pub fn on(&self) -> bool {
        self.on
    }

    /// One hook call. A line for the log when an outing is over.
    pub fn step(&mut self, l: Look, now_us: u64) -> Option<String> {
        let pressed = l.b && !self.b;
        self.b = l.b;
        if !l.out {
            GOING.store(false, Ordering::Release);
        }
        if !l.on_foot {
            (self.on, self.out) = (false, false);
            return None;
        }
        let mut line = None;
        if l.out && !self.out {
            line = self.end(l, now_us);
            *self = Leave {
                on: true,
                since: now_us,
                stood: l.posture.is_some_and(|p| p.1 == 0),
                b: l.b,
                lines: self.lines,
                ..Leave::NEW
            };
        }
        self.out = l.out;
        if !self.on {
            return line;
        }
        if l.out {
            self.presses += u32::from(pressed);
            if l.held_up {
                (self.held, self.down) = (true, 0);
            } else if self.held && self.down == 0 {
                self.down = now_us;
            }
        } else {
            if self.away == 0 {
                self.away = now_us;
            }
            // The player's own button from here.
            if pressed || now_us.saturating_sub(self.away) >= AFTER_US {
                return self.end(l, now_us);
            }
        }
        let low = self.stood && l.posture.is_some_and(|p| p.1 == 1);
        if low && self.low == 0 {
            self.low = now_us;
        }
        let over =
            self.away != 0 || self.down != 0 && now_us.saturating_sub(self.down) >= SETTLE_US;
        if ON.load(Ordering::Relaxed)
            && over
            && low
            && self.presses != 0
            && self.asked < ASKS
            && now_us >= self.next
        {
            self.asked += 1;
            self.next = now_us + AGAIN_US;
        }
        line
    }

    /// The host is to give the game one press of B.
    pub fn stand(&self, now_us: u64) -> bool {
        self.on && self.asked != 0 && now_us + AGAIN_US < self.next + ASK_US
    }

    /// The game's crouch control is kept from it at this call (not while it is to get that press).
    pub fn no_crouch(&self, now_us: u64) -> bool {
        ON.load(Ordering::Relaxed) && self.on && self.out && now_us >= self.next
    }

    /// The tasks that run are asked now.
    ///
    /// # Safety
    /// Inside the hook; `ped` is the live local player's.
    pub unsafe fn watch(&mut self, ped: usize, now_us: u64) {
        if let Some(ms) = self.watched(
            EXIT_US.load(Ordering::Relaxed),
            BACK_US.load(Ordering::Relaxed),
            now_us,
        ) {
            self.tasks.sweep(ped, ms);
        }
    }

    /// How long after the app's exit this is (ms), while the phone goes away for it.
    fn watched(&mut self, exit: u64, back: u64, now_us: u64) -> Option<u32> {
        if !self.on || !self.out {
            return None;
        }
        let mark = exit.max(back);
        if mark >= self.since && (self.from == 0 || mark > self.from + TASKS_US) {
            self.from = if exit >= self.since && back.saturating_sub(exit) < TASKS_US {
                exit
            } else {
                mark
            };
            self.tasks = Tasks::NEW;
        }
        let us = now_us.saturating_sub(self.from);
        (self.from != 0 && us < TASKS_US).then_some((us / 1000) as u32)
    }

    fn end(&mut self, l: Look, now_us: u64) -> Option<String> {
        if !core::mem::take(&mut self.on) || self.lines >= LINES {
            return None;
        }
        self.lines += 1;
        let away = if self.away == 0 { now_us } else { self.away };
        let before = |at: u64| {
            if at < self.since.max(1) {
                String::from("never")
            } else if at > away {
                format!("{:.2} s after", (at - away) as f32 / 1e6)
            } else {
                format!("{:.2} s before", (away - at) as f32 / 1e6)
            }
        };
        Some(format!(
            "vr phone leave: phone_no_crouch={}; out {:.1} s on foot, B pressed {} times; counted from when it was away: an app left {}, the last step back {}, the hand let it down {}; a crouch wanted by the game {}{}, the host asked {} times to take it back; the posture now {:?}; tasks that ran after the app was left (from, to, s):{}",
            ON.load(Ordering::Relaxed),
            away.saturating_sub(self.since) as f32 / 1e6,
            self.presses,
            before(EXIT_US.load(Ordering::Relaxed)),
            before(BACK_US.load(Ordering::Relaxed)),
            before(self.down),
            before(self.low),
            if self.stood { "" } else { " (it was crouched, or not read, as the phone came out)" },
            self.asked,
            l.posture,
            self.tasks.ran()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1000;
    /// The times of run 58, from the phone's coming out at 322.278 s (ms).
    const DOWN: u64 = 10_930;
    const AWAY: u64 = 11_783;
    const CROUCHED: u64 = 14_566;

    /// The game as the logs have it: a press of B that reaches its crouch control turns the posture it
    /// wants over some 30 ms after it ends.
    struct Game {
        want: u32,
        /// The control is kept from it as it should be.
        obeys: bool,
        /// Presses that count (ms, from and to).
        presses: Vec<(u64, u64)>,
        turn_at: Option<u64>,
    }

    /// One outing, a call every 35 ms until `to`; the phone held up until `DOWN` and away at `AWAY`.
    /// When the host was asked, and the line.
    fn run(l: &mut Leave, g: &mut Game, hands: &[u64], to: u64) -> (Vec<u64>, Vec<String>) {
        let (mut asked, mut lines, mut was) = (Vec::new(), Vec::new(), false);
        for ms in (0..to).step_by(35) {
            let now = ms * MS + 1_000_000;
            if g.turn_at.is_some_and(|t| ms >= t) {
                (g.want, g.turn_at) = (1 - g.want, None);
            }
            let look = Look {
                on_foot: true,
                out: ms < AWAY,
                held_up: ms < DOWN,
                b: hands.iter().any(|b| (*b..b + 110).contains(&ms)),
                posture: Some((0, g.want)),
            };
            lines.extend(l.step(look, now));
            let ends = g.presses.iter().any(|p| (ms..ms + 35).contains(&p.1));
            if ends && !(g.obeys && l.no_crouch(now)) {
                g.turn_at = Some(ms + 30);
            }
            let stand = l.stand(now);
            if stand && !was {
                asked.push(ms);
                // (The host's press, which ends 120 ms later.)
                g.presses.push((ms + 20, ms + 140));
            }
            was = stand;
        }
        (asked, lines)
    }

    /// The three Bs in a row that the game had in run 58 while the phone closed.
    fn three() -> Vec<(u64, u64)> {
        vec![(8_662, 8_780), (8_762, 8_862), (10_462, 10_582)]
    }
    const HANDS: [u64; 4] = [6_960, 8_000, 8_762, 9_800];

    #[test]
    fn three_bs_in_a_row_as_the_phone_closes_are_no_crouch() {
        let mut g = Game {
            want: 0,
            obeys: true,
            presses: three(),
            turn_at: None,
        };
        let mut l = Leave::NEW;
        let (asked, lines) = run(&mut l, &mut g, &HANDS, 20_000);
        assert_eq!((g.want, asked), (0, vec![]));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("B pressed 4 times"), "{}", lines[0]);
        assert!(
            lines[0].contains("wanted by the game never"),
            "{}",
            lines[0]
        );
    }

    #[test]
    fn a_crouch_that_came_all_the_same_is_taken_back_before_it_shows() {
        for n in 1..=3 {
            // (An even number of them takes itself back.)
            let mut g = Game {
                want: 0,
                obeys: false,
                presses: three()[..n].to_vec(),
                turn_at: None,
            };
            let mut l = Leave::NEW;
            let (asked, _) = run(&mut l, &mut g, &HANDS, CROUCHED);
            assert_eq!((g.want, asked.len()), (0, n % 2), "{n}");
            assert!(asked.iter().all(|t| (DOWN + 250..AWAY).contains(t)));
        }
    }

    #[test]
    fn one_that_comes_late_is_taken_back_too() {
        let mut g = Game {
            want: 0,
            obeys: true,
            presses: vec![(AWAY + 2_300, AWAY + 2_400)],
            turn_at: None,
        };
        let (asked, _) = run(&mut Leave::NEW, &mut g, &HANDS, 20_000);
        assert_eq!((g.want, asked.len()), (0, 1));
    }

    #[test]
    fn the_first_b_once_the_phone_is_away_crouches() {
        for at in [AWAY + 40, AWAY + 400, AWAY + 2_400] {
            let mut g = Game {
                want: 0,
                obeys: true,
                presses: [three(), vec![(at, at + 110)]].concat(),
                turn_at: None,
            };
            let hands = [&HANDS[..], &[at]].concat();
            let (asked, lines) = run(&mut Leave::NEW, &mut g, &hands, 20_000);
            assert_eq!((g.want, asked.len(), lines.len()), (1, 0, 1), "{at}");
        }
    }

    #[test]
    fn a_crouch_that_is_the_players_stays() {
        // Crouched as the phone came out; and one of the game's own, with no B.
        for (want, hands) in [(1, &HANDS[..]), (0, &[][..])] {
            let mut g = Game {
                want,
                obeys: true,
                presses: vec![],
                turn_at: (want == 0).then_some(5_000),
            };
            let (asked, _) = run(&mut Leave::NEW, &mut g, hands, 20_000);
            assert_eq!((g.want, asked.len()), (1, 0));
        }
    }

    #[test]
    fn a_game_that_does_not_stand_up_is_not_asked_for_ever() {
        let mut l = Leave::NEW;
        let mut asked = 0;
        let mut was = false;
        for ms in (0..20_000).step_by(35) {
            let now = ms * MS + 1_000_000;
            l.step(
                Look {
                    on_foot: true,
                    out: ms < AWAY,
                    held_up: ms < DOWN,
                    b: (7_000..7_100).contains(&ms),
                    posture: Some((0, u32::from(ms > 8_000))),
                },
                now,
            );
            asked += u8::from(l.stand(now) && !was);
            was = l.stand(now);
        }
        assert_eq!(asked, ASKS);
    }

    #[test]
    fn the_last_step_back_is_believed_for_a_while() {
        let t = 50_000_000;
        assert!(still_going(true, t, t + 4_600 * MS));
        assert!(!still_going(true, t, t + GOING_US) && !still_going(false, t, t));
    }

    #[test]
    fn the_tasks_are_counted_from_the_apps_exit() {
        let mut l = Leave::NEW;
        let s = 1_000_000;
        assert_eq!(l.watched(5 * s, 0, 6 * s), None);
        (l.on, l.out, l.since) = (true, true, 10 * s);
        // One of an earlier outing is not this one's.
        assert_eq!(l.watched(5 * s, 0, 11 * s), None);
        assert_eq!(l.watched(12 * s, 0, 13 * s), Some(1000));
        // The step back after it does not begin it anew (run 58, the second time).
        assert_eq!(l.watched(12 * s, 12 * s + 356_000, 14 * s), Some(2000));
        assert_eq!(l.watched(12 * s, 0, 20 * s), None);
        // The home screen's step back, with no app before it.
        assert_eq!(l.watched(12 * s, 90 * s, 91 * s), Some(1000));
    }
}
