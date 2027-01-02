//! The game's crouch button (`crouch_free`): one short press and the character goes down, the next
//! and it stands up, as on a flat screen.
//!
//! Seen in the logs (run 47): the game acts as a SHORT press ENDS (its crouch control is down for one
//! call right after the button is let go of; held for 0.45 s it does nothing of the kind). Then the
//! picture came down after 0.5 s, 0.7 s, 2 s or not at all, and pressing again meanwhile took the
//! crouch back. Most of that was this mod's: it holds the body in the stance it stood in (body.rs), and gave
//! that up only once the game's pelvis had been 18 cm lower for 0.4 s; the eye point set off
//! after that. So from the end of the press on the body is the game's (nor held to the
//! view: sidestep.rs, lib.rs), and the eye point goes with the head as soon as that moves.
//!
//! The log says for each press what came of it and when, counted from the end of the press.

use alloc::string::String;

/// The head bone (m, the character's axes): under the first it is low, over the second it stands;
/// between the two it is as it was. (Standing 0.45 to 0.66, crouched 0.05 to -0.05.)
const LOW_M: f32 = 0.28;
const HIGH_M: f32 = 0.40;
/// The head, or the eye point, this far (m) from its height at the end of the press has begun to
/// move; the eye point this far has gone most of the way.
const BEGAN_M: f32 = 0.06;
const MOST_M: f32 = 0.25;
/// The body stays the game's this long after a press at most, and this long after the head moved.
const FREE_US: u64 = 1_500_000;
const AFTER_US: u64 = 400_000;
/// A press held for longer is no crouch (0.18 s was one, 0.45 s was not).
const TAP_US: u64 = 400_000;
/// The game's own control comes within this long after the button's end: the same press.
const PULSE_US: u64 = 250_000;
/// A reading of the head older than this says nothing.
const FRESH_US: u64 = 200_000;
/// The crouch control counts as pressed from here.
const PRESSED: f32 = 0.3;
/// The controllers' B without the crouch control is taken for no crouch button after this many
/// presses in a row that the game made nothing of (another pad layout of the game's, or the Touch
/// layout here, where B is the bullet time).
const NOT_ITS: u8 = 3;
/// Lines a session at most.
const LINES: u32 = 60;

/// What one call sees.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// The game's own crouch control (`INPUT_DUCK`, 0 to 1): what came through to it.
    pub duck: f32,
    /// The controllers' B is down: the button in the layouts the host gives.
    pub b: bool,
    /// On foot with nothing else of the player's going on: the button is the crouch.
    pub may: bool,
    /// The mod holds the body now, in which way (for the log).
    pub hold: &'static str,
    /// The character's speed (m/s).
    pub speed: f32,
    /// The eye point's height (m, the character's axes), for the log.
    pub eye: Option<f32>,
    /// The game's own word (sidestep.rs `posture`): the posture the character is in, and the one
    /// it is to be in (0 standing, 1 crouched).
    pub posture: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    at: u64,
    /// When it ended (0: still held).
    let_go: u64,
    /// At its end: the character, its head bone and the eye point.
    low: Option<bool>,
    z: Option<f32>,
    eye: Option<f32>,
    /// When the head had begun to move, and had gone over to the other side (0: not yet).
    began: u64,
    moved: u64,
    /// When the eye point had begun to move, and had gone most of the way.
    eye_began: u64,
    eye_there: u64,
    /// The game's own control was down for it.
    duck: bool,
    /// When the game's wanted posture changed for it, and when the character was in it.
    wanted: u64,
    taken: u64,
    /// ... and that it is to be crouched.
    to_low: bool,
    look: Look,
}

pub struct Stance {
    head: Option<(f32, u64)>,
    low: bool,
    b: bool,
    duck: bool,
    posture: Option<(u32, u32)>,
    press: Option<Press>,
    /// The head has begun to move for the press, not yet told ([`Stance::take_began`]).
    began: bool,
    misses: u8,
    lines: u32,
}

impl Stance {
    pub const NEW: Stance = Stance {
        head: None,
        low: false,
        b: false,
        duck: false,
        posture: None,
        press: None,
        began: false,
        misses: 0,
        lines: 0,
    };

    /// The head bone as the game has it now (on foot, a body this mod does not bend).
    pub fn head(&mut self, z: f32, now_us: u64) {
        if !z.is_finite() {
            return;
        }
        self.head = Some((z, now_us));
        self.low = if self.low { z < HIGH_M } else { z < LOW_M };
        let Some(p) = self.press.as_mut().filter(|p| p.let_go != 0) else {
            return;
        };
        let from = *p.z.get_or_insert(z);
        if p.began == 0 && (z - from).abs() >= BEGAN_M {
            p.began = now_us;
            self.began = true;
        }
    }

    /// Whether the character is low now (`None`: its head has not been read for a moment).
    pub fn low(&self, now_us: u64) -> Option<bool> {
        self.head
            .filter(|(_, at)| now_us.saturating_sub(*at) < FRESH_US)
            .map(|_| self.low)
    }

    /// Once for a press: the head has begun to move, the eye point goes with it from here.
    pub fn take_began(&mut self) -> bool {
        core::mem::take(&mut self.began)
    }

    /// One call. What to write to the log when a press is over.
    pub fn step(&mut self, look: Look, now_us: u64) -> Option<String> {
        let low = self.low(now_us);
        let duck = look.duck >= PRESSED;
        let b = look.b && self.misses < NOT_ITS;
        let (b_down, duck_down) = (b && !self.b, duck && !self.duck);
        (self.b, self.duck) = (b, duck);
        if duck {
            self.misses = 0;
        }
        // The game's control comes as the button ends, or a call later: the same press. Without the
        // button before it, it is a press of its own (a real pad), and that has ended already.
        // (The game's wanted posture goes over, with no press seen: the game itself, or a button that
        // is not read here. As a press that has ended.)
        let was = core::mem::replace(&mut self.posture, look.posture);
        let goes = |k: fn((u32, u32)) -> u32| match (was.map(k), look.posture.map(k)) {
            (Some(a), Some(b)) => a != b && a <= 1 && b <= 1,
            _ => false,
        };
        let (wanted, taken) = (goes(|p| p.1), goes(|p| p.0));
        let to_low = look.posture.is_some_and(|p| p.1 == 1);
        let same = self
            .press
            .is_some_and(|p| p.let_go == 0 || now_us.saturating_sub(p.let_go) < PULSE_US);
        let pressed = b_down || duck_down && !same || wanted && self.press.is_none();
        let mut line = None;
        if let Some(p) = &mut self.press {
            p.duck |= duck && !pressed;
            if p.let_go == 0 && !b && !pressed {
                p.let_go = now_us;
                p.low = low;
                p.z = self.head.filter(|_| low.is_some()).map(|(z, _)| z);
                p.eye = look.eye;
            }
            let free = now_us.saturating_sub(p.let_go);
            if wanted && p.wanted == 0 {
                p.wanted = now_us;
                p.to_low = to_low;
            }
            if taken && p.taken == 0 {
                p.taken = now_us;
            }
            if p.let_go != 0 {
                if p.moved == 0 && p.low.is_some() && low.is_some() && low != p.low {
                    p.moved = now_us;
                }
                if let (Some(from), Some(eye)) = (p.eye, look.eye) {
                    let far = (eye - from).abs();
                    if p.eye_began == 0 && far >= BEGAN_M {
                        p.eye_began = now_us;
                    }
                    if p.eye_there == 0 && far >= MOST_M {
                        p.eye_there = now_us;
                    }
                }
            }
            let long = p.let_go != 0 && !p.duck && p.let_go - p.at > TAP_US;
            let over = p.let_go != 0
                && (long
                    || free >= FREE_US
                    || p.moved != 0 && now_us.saturating_sub(p.moved) >= AFTER_US);
            if over || pressed || !look.may {
                line = Some(*p);
                if p.duck || p.moved != 0 || p.wanted != 0 {
                    self.misses = 0;
                } else if over && !long {
                    self.misses = self.misses.saturating_add(1);
                }
                self.press = None;
                self.began = false;
            }
        }
        if pressed && look.may {
            let ended = !b;
            self.press = Some(Press {
                at: now_us,
                let_go: if ended { now_us } else { 0 },
                low,
                z: self.head.filter(|_| low.is_some()).map(|(z, _)| z),
                eye: look.eye,
                began: 0,
                moved: 0,
                eye_began: 0,
                eye_there: 0,
                duck,
                wanted: if wanted { now_us } else { 0 },
                taken: 0,
                to_low,
                look,
            });
        }
        let p = line.filter(|p| p.let_go != 0 && self.lines < LINES)?;
        self.lines += 1;
        let ms = |t: u64| t.saturating_sub(p.let_go) / 1000;
        let at = |t: u64| {
            if t == 0 {
                String::from("never")
            } else {
                alloc::format!("{} ms", ms(t))
            }
        };
        Some(alloc::format!(
            "vr stance: a press of the crouch button ({}), held {} ms; counted from its end: {}; the game wanted the character {} and had it there after {}; the head began to move after {}, the view after {}, and the view had gone most of the way after {}; the character {}, at {:.1} m/s, its body {}; the game's own control {}",
            match p.low {
                Some(false) => "standing",
                Some(true) => "crouched",
                None => "its head not read",
            },
            (p.let_go - p.at) / 1000,
            match (p.moved, pressed) {
                (0, true) => alloc::format!("NOTHING yet after {} ms, and it came again", ms(now_us)),
                (0, _) => alloc::format!("NOTHING came of it in {} ms", ms(now_us)),
                (at, _) => alloc::format!(
                    "the head was {} after {} ms",
                    if p.low == Some(true) { "up" } else { "down" },
                    ms(at)
                ),
            },
            match (p.wanted, self.posture) {
                (0, None) => String::from("(its posture not read)"),
                (0, Some((now, want))) => alloc::format!("as it was ({now}, {want})"),
                (t, _) => alloc::format!(
                    "{} after {} ms",
                    if p.to_low { "down" } else { "up" },
                    ms(t)
                ),
            },
            at(p.taken),
            at(p.began),
            at(p.eye_began),
            at(p.eye_there),
            if p.look.speed >= 0.3 { "moved" } else { "stood" },
            p.look.speed,
            p.look.hold,
            if p.duck { "had it" } else { "did NOT have it" },
        ))
    }

    /// The body is the game's now: a short press has ended and the character has not yet gone down
    /// or up for it. `Some(true)` at the first call.
    pub fn free(&self, now_us: u64) -> Option<bool> {
        self.press
            .filter(|p| p.let_go != 0 && (p.duck || p.let_go - p.at <= TAP_US))
            .map(|p| p.let_go == now_us)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1000;

    fn look(b: bool, duck: bool) -> Look {
        Look {
            duck: if duck { 1.0 } else { 0.0 },
            b,
            may: true,
            hold: "was held to the view",
            speed: 0.0,
            eye: None,
            posture: None,
        }
    }

    /// Calls every 25 ms from `from` to `to` (ms) with the head at `z(ms)`; the button down in
    /// `presses`, and the game's control for one call at the end of each (`duck`). The lines, and
    /// when the body was the game's.
    fn run(
        s: &mut Stance,
        from: u64,
        to: u64,
        z: impl Fn(u64) -> f32,
        presses: &[(u64, u64)],
        duck: bool,
    ) -> (Vec<String>, Vec<u64>) {
        let (mut lines, mut free) = (Vec::new(), Vec::new());
        for ms in (from..to).step_by(25) {
            s.head(z(ms), ms * MS);
            let down = presses.iter().any(|(a, b)| (*a..*b).contains(&ms));
            let pulse = duck && presses.iter().any(|(_, b)| ms == b + 25);
            lines.extend(s.step(look(down, pulse), ms * MS));
            if let Some(first) = s.free(ms * MS) {
                assert_eq!(first, free.last().is_none_or(|l| ms - l > 25), "{ms}");
                free.push(ms);
            }
        }
        (lines, free)
    }

    #[test]
    fn the_end_of_a_press_frees_the_body_until_the_character_is_down() {
        let mut s = Stance::NEW;
        let z = |ms: u64| (0.55 - (ms.max(1300) - 1300) as f32 * 0.002).max(0.0);
        let (lines, free) = run(&mut s, 25, 3000, z, &[(1000, 1150)], true);
        // Not while it is held: a long one is something else.
        assert_eq!(*free.first().unwrap(), 1150);
        // Low (under 0.28 m) at 1.45 s: 0.4 s more, no longer.
        assert!((1800..1900).contains(free.last().unwrap()), "{free:?}");
        // The game's own control, a call after the end, is no press of its own.
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("held 150 ms"), "{}", lines[0]);
        assert!(
            lines[0].contains("the head was down after 300 ms"),
            "{}",
            lines[0]
        );
        assert!(
            lines[0].contains("began to move after 200 ms"),
            "{}",
            lines[0]
        );
        assert!(lines[0].contains("control had it"), "{}", lines[0]);
        // And up again.
        let z = |ms: u64| if ms < 4300 { 0.0 } else { 0.5 };
        let (lines, free) = run(&mut s, 3000, 6000, z, &[(4000, 4100)], true);
        assert!(lines[0].contains("the head was up"), "{}", lines[0]);
        assert!(*free.last().unwrap() < 4750);
    }

    #[test]
    fn the_eye_point_is_told_once_and_only_when_the_head_moves() {
        let mut s = Stance::NEW;
        s.head(0.55, 1000 * MS);
        s.step(look(true, false), 1000 * MS);
        // Moving while the button is held is not for it.
        s.head(0.45, 1050 * MS);
        assert!(!s.take_began());
        s.step(look(false, false), 1100 * MS);
        // (The sway of a standing head.)
        s.head(0.48, 1125 * MS);
        assert!(!s.take_began());
        s.head(0.38, 1150 * MS);
        assert!(s.take_began() && !s.take_began());
        s.head(0.20, 1175 * MS);
        assert!(!s.take_began());
    }

    #[test]
    fn the_line_says_when_the_view_went() {
        let mut s = Stance::NEW;
        let mut lines = Vec::new();
        for ms in (1000..2500).step_by(25) {
            s.head(if ms < 1300 { 0.55 } else { 0.0 }, ms * MS);
            let l = Look {
                eye: Some(if ms < 1400 {
                    0.55
                } else if ms < 1500 {
                    0.45
                } else {
                    0.0
                }),
                ..look((1000..1100).contains(&ms), false)
            };
            lines.extend(s.step(l, ms * MS));
        }
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains(
                "the view after 300 ms, and the view had gone most of the way after 400 ms"
            ),
            "{}",
            lines[0]
        );
    }

    #[test]
    fn a_press_nothing_comes_of_gives_the_body_back_and_says_so() {
        let mut s = Stance::NEW;
        let (lines, free) = run(&mut s, 25, 5000, |_| 0.55, &[(1000, 1100)], true);
        assert!((2550..2650).contains(free.last().unwrap()), "{free:?}");
        assert!(lines[0].contains("NOTHING came of it"), "{}", lines[0]);
        assert!(lines[0].contains("standing"));
        // Pressed again meanwhile: a line for the first, the second has its own time.
        let (lines, free) = run(
            &mut s,
            5000,
            9000,
            |_| 0.55,
            &[(6000, 6100), (6600, 6700)],
            true,
        );
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("it came again"), "{}", lines[0]);
        assert!(*free.last().unwrap() > 8000);
    }

    #[test]
    fn a_long_hold_is_no_crouch() {
        let mut s = Stance::NEW;
        let (lines, free) = run(&mut s, 25, 4000, |_| 0.55, &[(1000, 1700)], false);
        assert!(free.is_empty());
        assert_eq!(lines.len(), 1);
        // Nor is the button given up for it.
        for n in 0..4 {
            let at = 5000 + n * 3000;
            run(
                &mut s,
                at,
                at + 3000,
                |_| 0.55,
                &[(at + 100, at + 800)],
                false,
            );
        }
        let (_, free) = run(&mut s, 18_000, 19_000, |_| 0.55, &[(18_100, 18_200)], false);
        assert!(!free.is_empty());
    }

    #[test]
    fn the_games_control_alone_is_a_press_that_has_ended() {
        // A real pad: the controllers' B says nothing.
        let mut s = Stance::NEW;
        s.head(0.55, 1000 * MS);
        s.step(look(false, true), 1000 * MS);
        assert_eq!(s.free(1000 * MS), Some(true));
        s.step(look(false, false), 1025 * MS);
        assert_eq!(s.free(1025 * MS), Some(false));
        // A second one soon after is a press of its own only once the first pulse is long over.
        s.step(look(false, true), 1500 * MS);
        assert_eq!(s.free(1500 * MS), Some(true));
    }

    #[test]
    fn the_games_own_posture_is_in_the_line_and_starts_a_press_by_itself() {
        let with = |b: bool, posture: (u32, u32)| Look {
            posture: Some(posture),
            ..look(b, false)
        };
        // Seen from behind: the head is not read.
        let mut s = Stance::NEW;
        let mut lines = Vec::new();
        for ms in (1000..3000).step_by(25) {
            let now = u32::from(ms >= 1350);
            let want = u32::from(ms >= 1150);
            lines.extend(s.step(with((1000..1100).contains(&ms), (now, want)), ms * MS));
        }
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains(
                "the game wanted the character down after 50 ms and had it there after 250 ms"
            ),
            "{}",
            lines[0]
        );
        // The game stands it up by itself: the body is the game's for that too.
        assert!(s.free(3000 * MS).is_none());
        s.step(with(false, (1, 0)), 3000 * MS);
        assert_eq!(s.free(3000 * MS), Some(true));
        // Another posture than those two is not this.
        let mut s = Stance::NEW;
        s.step(with(false, (0, 0)), 1000 * MS);
        s.step(with(false, (0, 3)), 1025 * MS);
        assert!(s.free(1025 * MS).is_none());
        // Nor the first reading, whatever it says.
        let mut s = Stance::NEW;
        s.step(with(false, (1, 1)), 1000 * MS);
        assert!(s.free(1000 * MS).is_none());
    }

    #[test]
    fn a_walking_head_is_not_a_crouch_and_an_old_reading_says_nothing() {
        let mut s = Stance::NEW;
        // Walking: the head goes up and down 6 cm.
        let z = |ms: u64| if ms / 200 % 2 == 0 { 0.48 } else { 0.54 };
        run(&mut s, 25, 2000, z, &[], false);
        assert_eq!(s.low(1990 * MS), Some(false));
        // A half bent stance (0.32 to 0.36 in the logs) is what it was before.
        s.head(0.33, 2000 * MS);
        assert_eq!(s.low(2000 * MS), Some(false));
        s.head(0.0, 2033 * MS);
        s.head(0.33, 2066 * MS);
        assert_eq!(s.low(2066 * MS), Some(true));
        assert_eq!(s.low(2300 * MS), None);
        s.head(f32::NAN, 2400 * MS);
        assert_eq!(s.low(2400 * MS), None);
    }

    #[test]
    fn the_controllers_b_counts_until_the_game_shows_it_is_something_else() {
        let mut s = Stance::NEW;
        let freed = |s: &mut Stance, at: u64| {
            let (_, free) = run(s, at, at + 2000, |_| 0.55, &[(at, at + 100)], false);
            !free.is_empty()
        };
        for n in 0..3 {
            assert!(freed(&mut s, 1000 + n * 2000), "{n}");
        }
        assert!(!freed(&mut s, 8000));
        // The game's control always counts, and brings B back.
        s.step(look(false, true), 11_000 * MS);
        assert!(s.free(11_000 * MS).is_some());
        s.step(look(false, false), 13_000 * MS);
        assert!(freed(&mut s, 14_000));
    }

    #[test]
    fn where_the_button_is_something_else_nothing_is_freed() {
        let mut s = Stance::NEW;
        s.head(0.55, 1000 * MS);
        let other = Look {
            may: false,
            ..look(false, true)
        };
        assert!(s.step(other, 1000 * MS).is_none() && s.free(1000 * MS).is_none());
        // Held on into the time when it would count: no press of its own.
        assert!(s.step(look(false, true), 1033 * MS).is_none());
        assert!(s.free(1033 * MS).is_none());
        // A control that cannot be read is no press.
        let bad = Look {
            duck: f32::NAN,
            ..look(false, false)
        };
        assert!(s.step(bad, 1066 * MS).is_none() && s.free(1066 * MS).is_none());
        // And what takes the player elsewhere ends one.
        s.step(look(false, true), 1100 * MS);
        assert!(s.free(1100 * MS).is_some());
        s.step(other, 1133 * MS);
        assert!(s.free(1133 * MS).is_none());
    }
}
