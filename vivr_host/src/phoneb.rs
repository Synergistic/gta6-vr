//! (0.5.36) B while the phone is out, on foot. The B that closes the phone is followed by 1.5 s (from its
//! home screen) to 4.9 s (from the scanner) in which the phone still counts as out, and a second B in
//! there crouches the player.
//!
//! At first a B that came 0.7 to 1.7 s after another waited until the 1.7 s were over and was then given if the phone was still held up. Run 58 showed what that was worth: a step back came up to a
//! second late, and one B was given 0.5 s after the player's, just as the phone went down, with a crouch
//! in its wake. Now a B is the game's at once while the phone is held up and does not go away, and never
//! when it does; the mod says which (`GAME_NO_B`: the phone's own last step back, or the hand letting it
//! down) and keeps the crouch from the game meanwhile (vivr's phoneleave.rs). Nothing is ever given later.

use std::fmt::Write;
use std::time::{Duration, Instant};

/// The press that takes back a crouch nobody asked for.
const PULSE: Duration = Duration::from_millis(120);
/// Presses kept for the line, and lines a session at most.
const KEPT: usize = 10;
const LINES: u32 = 60;

#[derive(Clone, Copy)]
struct Press {
    down: Instant,
    up: Option<Instant>,
    /// The game had it from the start; and until when, if it was cut off.
    given: bool,
    cut: Option<Instant>,
}

/// One press of a button for the mod, which asks for it: one each time it begins to ask, over by itself.
pub(crate) struct Pulse {
    asked: bool,
    until: Option<Instant>,
}

impl Pulse {
    pub(crate) const NEW: Self = Self {
        asked: false,
        until: None,
    };

    /// Whether the button is down now, and whether that begins.
    pub(crate) fn step(&mut self, asked: bool, now: Instant) -> (bool, bool) {
        let begins = !std::mem::replace(&mut self.asked, asked) && asked;
        if begins {
            self.until = Some(now + PULSE);
        }
        (self.until.is_some_and(|t| now < t), begins)
    }
}

pub(crate) struct PhoneB {
    down: bool,
    /// This press goes to the game.
    given: bool,
    presses: [Option<Press>; KEPT],
    count: usize,
    lines: u32,
    /// The press that the mod asks for.
    stand: Pulse,
}

impl PhoneB {
    pub(crate) const NEW: Self = Self {
        down: false,
        given: false,
        presses: [None; KEPT],
        count: 0,
        lines: 0,
        stand: Pulse::NEW,
    };

    /// The last press, if it was kept.
    fn last(&mut self) -> Option<&mut Press> {
        let at = self.count.checked_sub(1)?;
        self.presses.get_mut(at)?.as_mut()
    }

    /// Whether the game gets B now: `b` the controllers' button, `held` the phone is held up and
    /// not going away.
    pub(crate) fn step(&mut self, b: bool, held: bool, now: Instant) -> bool {
        if b && !self.down {
            self.given = held;
            if let Some(p) = self.presses.get_mut(self.count) {
                *p = Some(Press {
                    down: now,
                    up: None,
                    given: held,
                    cut: None,
                });
            }
            self.count += 1;
        } else if !b && self.down {
            if let Some(p) = self.last() {
                p.up = Some(now);
            }
        }
        self.down = b;
        if !held && std::mem::take(&mut self.given) && b {
            if let Some(p) = self.last() {
                p.cut = Some(now);
            }
        }
        b && self.given
    }

    /// The phone is away (or the player no longer on foot): what became of each B, for the log, once.
    /// One still held is not the game's (pad.rs).
    pub(crate) fn over(&mut self, now: Instant) -> Option<String> {
        self.down = false;
        self.given = false;
        let count = std::mem::take(&mut self.count);
        if count == 0 || self.lines >= LINES {
            return None;
        }
        self.lines += 1;
        let s = |from: Instant, to: Instant| to.saturating_duration_since(from).as_secs_f32();
        let mut line = format!("pad: B {count} times with the phone out, before it was away:");
        for p in self.presses.iter().take(count).flatten() {
            let _ = write!(line, " {:.2} s down", s(p.down, now));
            let _ = match p.up {
                Some(up) => write!(line, " for {:.2} s", s(p.down, up)),
                None => write!(line, " and still down"),
            };
            line += match (p.given, p.cut) {
                (false, _) => ", NOT given (the phone came out or went away);",
                (true, None) => ", the game's at once;",
                (true, Some(_)) => ", the game's at once, cut off as the phone went away;",
            };
        }
        line += " none is given later";
        Some(line)
    }

    /// Whether the game gets a press of B for the mod, which asks for it (`asked`) to take back a
    /// crouch: one press each time it begins to ask. The second word: it begins.
    pub(crate) fn stand(&mut self, asked: bool, now: Instant) -> (bool, bool) {
        self.stand.step(asked, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B down for 100 ms at each of `at` (ms), or longer; the phone held up until `until` and away at
    /// `away`. When the game got B, and the line.
    fn run(at: &[u64], until: u64, away: u64) -> (Vec<u64>, Option<String>) {
        let (mut p, t0) = (PhoneB::NEW, Instant::now());
        let (mut out, mut was, mut line) = (vec![], false, None);
        for ms in (0..away + 3000).step_by(10) {
            let now = t0 + Duration::from_millis(ms);
            let b = at.iter().any(|a| (*a..*a + 100).contains(&ms));
            let g = if ms < away {
                p.step(b, ms < until, now)
            } else {
                line = line.or(p.over(now));
                // (As pad.rs: the button is the game's own again.)
                b && at
                    .iter()
                    .any(|a| *a >= away && (*a..*a + 100).contains(&ms))
            };
            if g && !was {
                out.push(ms);
            }
            was = g;
        }
        (out, line)
    }

    #[test]
    fn three_bs_in_a_row_while_the_phone_closes_never_reach_the_game() {
        // Closed from the home screen by the B at 0: the last step back is told 160 ms later.
        for gap in (200..500).step_by(20) {
            let (got, _) = run(&[0, gap, 2 * gap, 3 * gap], 160, 1660);
            assert_eq!(got, vec![0], "{gap}");
        }
        for second in (200..1600).step_by(50) {
            assert_eq!(run(&[0, second], 160, 1660).0, vec![0], "{second}");
        }
        // The first one after it is the game's at once.
        assert_eq!(run(&[0, 400, 800, 1200, 1700], 160, 1660).0, vec![0, 1700]);
    }

    /// Run 58 from the scanner's B at 329.24 s: what the player pressed, as far as the log tells, came
    /// to the game at 0, 1.70, 1.80 and 3.50 s. The hand let the phone down at about 333.2, and it
    /// was away at 334.06.
    #[test]
    fn each_b_arrives_when_it_is_pressed_or_not_at_all() {
        let (got, line) = run(&[0, 1000, 1800, 2900, 4100], 3970, 4820);
        assert_eq!(got, vec![0, 1000, 1800, 2900]);
        let line = line.unwrap();
        assert!(line.contains("B 5 times"), "{line}");
        assert_eq!(line.matches("the game's at once;").count(), 4, "{line}");
        assert!(line.contains("0.72 s down for 0.10 s, NOT given"), "{line}");
    }

    #[test]
    fn steps_back_in_the_menus_all_arrive_at_once() {
        let at: Vec<u64> = (0..12).map(|i| i * 430).collect();
        assert_eq!(run(&at, 9000, 9500).0, at);
    }

    #[test]
    fn one_held_as_the_phone_goes_ends_there() {
        let (mut p, t) = (PhoneB::NEW, Instant::now());
        let at = |ms: u64| t + Duration::from_millis(ms);
        assert!(p.step(true, true, at(0)));
        assert!(!p.step(true, false, at(50)));
        // (Nor does it begin again.)
        assert!(!p.step(true, true, at(100)));
        assert!(p
            .over(at(200))
            .unwrap()
            .contains("still down, the game's at once, cut off"));
        assert!(p.over(at(210)).is_none());
    }

    #[test]
    fn the_mod_gets_one_press_each_time_it_asks() {
        let (mut p, t) = (PhoneB::NEW, Instant::now());
        let at = |ms: u64| t + Duration::from_millis(ms);
        assert_eq!(p.stand(false, at(0)), (false, false));
        assert_eq!(p.stand(true, at(10)), (true, true));
        assert_eq!(p.stand(true, at(100)), (true, false));
        // (Its asking may end before the press does.)
        assert_eq!(p.stand(false, at(120)), (true, false));
        assert_eq!(p.stand(false, at(130)), (false, false));
        assert_eq!(p.stand(true, at(700)), (true, true));
        assert_eq!(p.stand(true, at(900)), (false, false));
    }
}
