//! Whether the character really gets into the vehicle, or only tries its door.
//!
//! The game's task of getting in (pedask.rs `ENTERING`) begins for a locked door too: the character
//! walks there, pulls the handle, and stays outside (run 48: the view had gone 62 and 94 cm by itself,
//! with the character not drawn, and "given up at the door" after 3.5 and 5 s). So neither the button
//! nor the task says enough. [`Way`] does, from three things: the vehicle's own lock state and whether
//! somebody sits at its wheel, both read as the button goes down, and its doors.
//!
//! * Not locked, and nobody at the wheel: the view sets off at the button (`veh_entry_soon`).
//! * Locked, taken, or not known: nothing of this mod's happens (the view stays with the character's
//!   own head, the character is drawn) until a door of that vehicle opens, or the character is in by
//!   the game's own word. That holds for a slim jim, a smashed window, a copied key, a driver pulled
//!   out, and for either side of the vehicle. Late is better than wrong.
//! * Set off at the button, and the vehicle turns out to be locked: taken back at once.
//! * A vehicle that was given up at the door with none of its doors open is not set off to at the
//!   button again, whatever its state says, until the character has been in it.
//!
//! The arithmetic is tested here; lib.rs (`entry_arms_now`) wires it into the hook calls.

use alloc::format;
use alloc::string::String;

use crate::pedask::Ask;

/// `(Handle vehicle) -> i32`: the vehicle's door lock state. Found 1-1-2027: the handlers of the
/// script commands lie in alphabetical order, and this one comes right after
/// `GET_VEHICLE_DOOR_ANGLE_RATIO` (0x04A8_6410). It gives the u32 at +0xF4C of the vehicle's own
/// component (0 when there is none), the field that the command which sets the state writes
/// (handler 0x04A9_2FE0, which takes 0 to 0x14). First bytes: push rsi; push rdi; sub rsp, 0x38;
/// cmp dword [rcx+0x10], 0; mov rsi, rcx.
pub static LOCKS: Ask = Ask::new(
    "the command for a vehicle's locks",
    0x04A8_6480,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    None,
);

/// The states that are known from the game's code: a vehicle begins with the first; the second is set
/// where a lock is opened; with the third each door has a state of its own (one of them was opened).
/// What the others (2 to 10, 20) mean one by one is not known; the game's "is it locked for this
/// character" looks at all of them. 7 is what a parked car that is locked gets as it appears.
const NONE: i32 = 0;
const UNLOCKED: i32 = 1;
const EACH_DOOR: i32 = 11;

fn unlocked(state: Option<i32>) -> bool {
    matches!(state, Some(NONE | UNLOCKED))
}

/// The lock is known, and shut.
pub fn shut(state: Option<i32>) -> bool {
    state.is_some() && !unlocked(state)
}

fn word(state: Option<i32>) -> String {
    match state {
        None => String::from("not known"),
        Some(s @ (NONE | UNLOCKED)) => format!("{s} (not locked)"),
        Some(s @ EACH_DOOR) => format!("{s} (each door by itself)"),
        Some(s) => format!("{s} (locked)"),
    }
}

/// A door is open when it is this much more so than it was (0 to 1; car.rs has the same).
const OPENS: f32 = 0.05;
/// The stick pushed this far: the player walks off, and that says nothing about the door.
const PUSHED: f32 = 0.30;
/// Calls further apart than this (us) are not one try.
const GAP_US: u64 = 500_000;

/// What one hook call sees.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// The enter button is down.
    pub pressed: bool,
    /// The character is in a vehicle, by the game's own word.
    pub inside: bool,
    /// Its task of getting in runs (car.rs `EntryArms`: the arms are the game's).
    pub busy: bool,
    /// The press is still waited with, or the character still gets in (`EntryArms::asks`).
    pub asks: bool,
    /// The vehicle nearest at the press (0: none): which one, its lock state, whether nobody sits at
    /// its wheel (`None`: not known) and how far its widest door is open.
    pub veh: usize,
    pub lock: Option<i32>,
    pub free: Option<bool>,
    pub door: f32,
    /// The left stick's push.
    pub stick: f32,
}

/// Why the view sets off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Button,
    Door,
    Inside,
}

/// How a try ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The character got in.
    In,
    /// The game's task ended with the character outside.
    GivenUp,
    /// The task never began.
    Nothing,
}

/// One try, for the log. Times are from the button (us).
#[derive(Clone, Copy, Debug)]
pub struct Told {
    pub end: End,
    pub us: u64,
    pub lock: Option<i32>,
    pub free: Option<bool>,
    /// It had been given up at the door before.
    pub known_shut: bool,
    /// The lock states that came after the one at the button, and when.
    pub changes: [Option<(Option<i32>, u64)>; 3],
    pub door: Option<u64>,
    pub went: Option<(Go, u64)>,
    /// Set off at the button, and taken back as the vehicle turned out to be locked.
    pub back: Option<u64>,
}

impl Told {
    pub fn line(&self) -> String {
        let s = |us: u64| us as f32 / 1e6;
        let mut line = format!(
            "vr car: a try to get in: lock state at the button {}, {}{}",
            word(self.lock),
            match self.free {
                Some(true) => "nobody at the wheel",
                Some(false) => "somebody at the wheel",
                None => "whether somebody is at the wheel not known",
            },
            if self.known_shut {
                ", given up at its door before"
            } else {
                ""
            }
        );
        for (state, us) in self.changes.iter().flatten() {
            line += &format!("; then {} after {:.1} s", word(*state), s(*us));
        }
        line += &match self.door {
            Some(us) => format!(" | a door opened after {:.1} s", s(us)),
            None => String::from(" | no door seen to open"),
        };
        if let Some(us) = self.back {
            line += &format!(
                " | set off at the button and back after {:.1} s: it is locked",
                s(us)
            );
        }
        line += &match self.went {
            Some((go, us)) => format!(
                " | the view set off after {:.1} s ({})",
                s(us),
                match go {
                    Go::Button => "at the button",
                    Go::Door => "as the door opened",
                    Go::Inside => "as the character was in",
                }
            ),
            None => String::from(" | the view stayed with the character, which was drawn"),
        };
        line += &format!(
            " | {} after {:.1} s",
            match self.end {
                End::In => "in",
                End::GivenUp => "given up at the door",
                End::Nothing => "nothing came of the button",
            },
            s(self.us)
        );
        line
    }
}

/// How many vehicles that were given up at the door are kept in mind.
const SHUT: usize = 6;

/// From the button until the character is in, or it is given up.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    was: bool,
    on: bool,
    veh: usize,
    press_us: u64,
    last_us: u64,
    /// The task was seen to run.
    began: bool,
    /// The least its doors were open since the button.
    door0: f32,
    lock: Option<i32>,
    told: Told,
    pushed_off: bool,
    shut: [usize; SHUT],
    next: usize,
    done: Option<Told>,
}

impl Way {
    const NOTHING: Told = Told {
        end: End::Nothing,
        us: 0,
        lock: None,
        free: None,
        known_shut: false,
        changes: [None; 3],
        door: None,
        went: None,
        back: None,
    };

    pub const NEW: Way = Way {
        was: false,
        on: false,
        veh: 0,
        press_us: 0,
        last_us: 0,
        began: false,
        door0: 0.0,
        lock: None,
        told: Way::NOTHING,
        pushed_off: false,
        shut: [0; SHUT],
        next: 0,
        done: None,
    };

    /// The button goes down now, on foot, and no getting in is under way: the vehicle nearest is to be
    /// looked for.
    pub fn presses(&self, pressed: bool, inside: bool, busy: bool) -> bool {
        pressed && !self.was && !inside && !busy
    }

    /// A try goes on: its vehicle is to be looked at.
    pub fn on(&self) -> bool {
        self.on
    }

    /// (whichcar.rs) The character is at another vehicle than the one nearest at the button: what `s` says of
    /// it counts from now on. A view that set off to the first one goes on only if nothing holds it here either.
    pub fn is_at(&mut self, s: &Seen, now_us: u64) {
        if !self.on || self.veh == s.veh {
            return;
        }
        let known_shut = s.veh != 0 && self.shut.contains(&s.veh);
        let open = s.veh != 0 && unlocked(s.lock) && s.free == Some(true) && !known_shut;
        let went = self.told.went.filter(|w| open && w.0 == Go::Button);
        let back = if went.is_none() && self.told.went.is_some() {
            Some(now_us.saturating_sub(self.press_us))
        } else {
            self.told.back
        };
        self.veh = s.veh;
        self.door0 = if s.door.is_finite() { s.door } else { 0.0 };
        self.lock = s.lock;
        self.told = Told {
            lock: s.lock,
            free: s.free,
            known_shut,
            went,
            back,
            ..Way::NOTHING
        };
    }

    /// Nobody sat at its wheel as the button went down, as far as is known.
    pub fn free(&self) -> bool {
        self.told.free == Some(true)
    }

    /// A door of it was seen to open since the button.
    pub fn opened(&self) -> bool {
        self.on && self.told.door.is_some()
    }

    /// Nothing goes on (VR off, another character). What was learnt of the doors stays.
    pub fn stop(&mut self) {
        self.on = false;
        self.was = false;
        self.last_us = 0;
    }

    /// One try that ended, once.
    pub fn take(&mut self) -> Option<Told> {
        self.done.take()
    }

    fn end(&mut self, end: End, now_us: u64) {
        self.on = false;
        self.told.end = end;
        self.told.us = now_us.saturating_sub(self.press_us);
        self.done = Some(self.told);
        if self.veh == 0 {
            return;
        }
        match end {
            End::In => {
                for v in self.shut.iter_mut().filter(|v| **v == self.veh) {
                    *v = 0;
                }
            }
            End::GivenUp
                if self.told.door.is_none()
                    && !self.pushed_off
                    && !self.shut.contains(&self.veh) =>
            {
                self.shut[self.next] = self.veh;
                self.next = (self.next + 1) % SHUT;
            }
            _ => {}
        }
    }

    /// One call: whether the character really gets in, as far as is known: the view may leave it, and it
    /// need not be drawn. (Without a try, as bent to the wires again later: in a vehicle only.)
    pub fn step(&mut self, s: Seen, now_us: u64) -> bool {
        let gap = self.last_us != 0 && now_us.saturating_sub(self.last_us) > GAP_US;
        self.last_us = now_us.max(1);
        if gap {
            self.on = false;
        }
        let edge = self.presses(s.pressed, s.inside, s.busy);
        self.was = s.pressed || s.inside;
        // (Not a number: shut.)
        let door = if s.door.is_finite() { s.door } else { 0.0 };
        if edge {
            let known_shut = s.veh != 0 && self.shut.contains(&s.veh);
            self.on = true;
            self.veh = s.veh;
            self.press_us = now_us;
            self.began = false;
            self.door0 = door;
            self.lock = s.lock;
            self.pushed_off = false;
            self.told = Told {
                lock: s.lock,
                free: s.free,
                known_shut,
                ..Way::NOTHING
            };
            if s.veh != 0 && unlocked(s.lock) && s.free == Some(true) && !known_shut {
                self.told.went = Some((Go::Button, 0));
            }
        }
        if !self.on {
            return s.inside;
        }
        let since = now_us.saturating_sub(self.press_us);
        self.began |= s.busy;
        self.pushed_off = s.stick.is_nan() || s.stick >= PUSHED;
        if !s.inside {
            if s.lock != self.lock {
                self.lock = s.lock;
                if let Some(c) = self.told.changes.iter_mut().find(|c| c.is_none()) {
                    *c = Some((s.lock, since));
                }
            }
            if door > self.door0 + OPENS && self.told.door.is_none() {
                self.told.door = Some(since);
            }
            self.door0 = self.door0.min(door);
            // The first try of the handle may be what tells it.
            if matches!(self.told.went, Some((Go::Button, _)))
                && self.told.door.is_none()
                && !unlocked(s.lock)
            {
                self.told.went = None;
                self.told.back = Some(since);
            }
        }
        if self.told.went.is_none() {
            if s.inside {
                self.told.went = Some((Go::Inside, since));
            } else if self.told.door.is_some() {
                self.told.went = Some((Go::Door, since));
            }
        }
        if s.inside {
            self.end(End::In, now_us);
            return true;
        }
        if self.began && !s.busy {
            self.end(End::GivenUp, now_us);
            return false;
        }
        if !s.asks {
            self.end(End::Nothing, now_us);
            return false;
        }
        self.told.went.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 33_000;
    const CAR: usize = 0x1000;
    const LOCKED: Option<i32> = Some(7);

    #[test]
    fn at_another_car_than_the_nearest_its_own_lock_and_doors_count() {
        const OTHER: usize = 0x2000;
        for first in [Some(1), LOCKED] {
            let mut w = Way::NEW;
            let press = Seen {
                pressed: true,
                ..by(first)
            };
            assert_eq!(w.step(press, 1_000_000), first == Some(1));
            // (The door of the first one may stand open: that is no door of this one.)
            let there = Seen {
                busy: true,
                veh: OTHER,
                door: 0.5,
                ..by(LOCKED)
            };
            w.is_at(&there, 1_500_000);
            assert!(!w.step(there, 1_500_000) && w.on() && w.free());
            let open = Seen {
                lock: Some(1),
                ..there
            };
            assert!(!w.step(open, 1_533_000));
            assert!(w.step(Seen { door: 0.9, ..open }, 1_566_000));
        }
    }

    /// On foot by a car, nothing going on.
    fn by(lock: Option<i32>) -> Seen {
        Seen {
            pressed: false,
            inside: false,
            busy: false,
            asks: true,
            veh: CAR,
            lock,
            free: Some(true),
            door: 0.0,
            stick: 0.0,
        }
    }

    /// The button, and the game's task 0.15 s after it.
    fn press(w: &mut Way, now: &mut u64, s: Seen) -> bool {
        *now += DT;
        let at = w.step(Seen { pressed: true, ..s }, *now);
        assert_eq!(run(w, now, 130, s), if at { 130 / 33 } else { 0 });
        at
    }

    /// `ms` of the same; on how many calls the view was away from the character.
    fn run(w: &mut Way, now: &mut u64, ms: u64, s: Seen) -> u64 {
        (0..ms * 1000 / DT)
            .filter(|_| {
                *now += DT;
                w.step(s, *now)
            })
            .count() as u64
    }

    fn task(s: Seen) -> Seen {
        Seen { busy: true, ..s }
    }

    #[test]
    fn an_unlocked_car_sets_off_at_the_button() {
        for lock in [Some(0), Some(1)] {
            let (mut w, mut now) = (Way::NEW, 1_000_000);
            let s = by(lock);
            assert!(press(&mut w, &mut now, s));
            assert_eq!(run(&mut w, &mut now, 1980, task(s)), 60);
            let open = Seen {
                door: 0.8,
                ..task(s)
            };
            assert_eq!(run(&mut w, &mut now, 990, open), 30);
            let inside = Seen {
                inside: true,
                ..open
            };
            assert_eq!(run(&mut w, &mut now, 990, inside), 30);
            let t = w.take().unwrap();
            assert_eq!((t.end, t.went), (End::In, Some((Go::Button, 0))));
            assert!(t.door.is_some() && t.back.is_none() && w.take().is_none());
            assert!(t.line().contains("1 (not locked)") == (lock == Some(1)));
        }
    }

    #[test]
    fn only_the_handle_of_a_locked_car_moves_nothing() {
        let (mut w, mut now) = (Way::NEW, 1_000_000);
        let s = by(LOCKED);
        assert!(!press(&mut w, &mut now, s));
        assert_eq!(run(&mut w, &mut now, 3500, task(s)), 0);
        assert_eq!(run(&mut w, &mut now, 200, s), 0);
        let t = w.take().unwrap();
        assert_eq!((t.end, t.went, t.door), (End::GivenUp, None, None));
        let line = t.line();
        assert!(line.contains("7 (locked)") && line.contains("given up at the door"));
        assert!(line.contains("the view stayed with the character"));
    }

    #[test]
    fn a_tool_is_watched_from_the_characters_own_head_until_the_door_opens() {
        // A slim jim, a smashed window, a copied key: the state may turn to another at any time.
        for after in [LOCKED, Some(1), Some(EACH_DOOR), None] {
            let (mut w, mut now) = (Way::NEW, 1_000_000);
            let s = by(LOCKED);
            press(&mut w, &mut now, s);
            assert_eq!(run(&mut w, &mut now, 4000, task(s)), 0);
            let picked = task(by(after));
            assert_eq!(run(&mut w, &mut now, 1000, picked), 0);
            let open = Seen {
                door: 0.06,
                ..picked
            };
            assert_eq!(run(&mut w, &mut now, 990, open), 30);
            // Closing again behind the character: still on its way.
            assert_eq!(run(&mut w, &mut now, 330, picked), 10);
            now += DT;
            assert!(w.step(
                Seen {
                    inside: true,
                    ..picked
                },
                now
            ));
            let t = w.take().unwrap();
            assert!(matches!(t.went, Some((Go::Door, us)) if us > 5_000_000));
            assert_eq!(t.changes[0].is_some(), after != LOCKED);
        }
        // Through the window, or no door that is known: from the character being in.
        let (mut w, mut now) = (Way::NEW, 1_000_000);
        press(&mut w, &mut now, by(LOCKED));
        run(&mut w, &mut now, 3000, task(by(LOCKED)));
        now += DT;
        let inside = Seen {
            inside: true,
            ..task(by(LOCKED))
        };
        assert!(w.step(inside, now));
        assert!(matches!(w.take().unwrap().went, Some((Go::Inside, _))));
    }

    #[test]
    fn a_taken_car_or_one_not_known_waits_for_its_door() {
        let taken = Seen {
            free: Some(false),
            ..by(Some(1))
        };
        let unasked = Seen {
            free: None,
            ..by(Some(1))
        };
        for s in [taken, unasked, by(None), by(Some(EACH_DOOR))] {
            let (mut w, mut now) = (Way::NEW, 1_000_000);
            assert!(!press(&mut w, &mut now, s));
            assert_eq!(run(&mut w, &mut now, 1000, task(s)), 0);
            let open = Seen {
                door: 0.5,
                ..task(s)
            };
            assert!(run(&mut w, &mut now, 1000, open) > 28);
        }
        // No vehicle in reach: only once in one.
        let none = Seen { veh: 0, ..by(None) };
        let (mut w, mut now) = (Way::NEW, 1_000_000);
        assert!(!press(&mut w, &mut now, none));
        assert_eq!(run(&mut w, &mut now, 1000, task(none)), 0);
    }

    #[test]
    fn a_lock_only_the_handle_tells_of_takes_the_view_back_at_once() {
        let (mut w, mut now) = (Way::NEW, 1_000_000);
        assert!(press(&mut w, &mut now, by(Some(1))));
        run(&mut w, &mut now, 1000, task(by(Some(1))));
        now += DT;
        assert!(!w.step(task(by(Some(2))), now));
        assert_eq!(run(&mut w, &mut now, 1000, task(by(Some(2)))), 0);
        run(&mut w, &mut now, 100, by(Some(2)));
        assert!(w.take().unwrap().back.is_some());
    }

    #[test]
    fn a_car_given_up_at_the_door_is_not_believed_again_until_it_was_got_into() {
        let (mut w, mut now) = (Way::NEW, 1_000_000);
        let s = by(Some(1));
        let try_it = |w: &mut Way, now: &mut u64, last: Seen| {
            let at = press(w, now, s);
            run(w, now, 1000, task(s));
            run(w, now, 100, last);
            run(w, now, 200, s);
            at
        };
        // Walked off with the stick: that says nothing.
        let off = Seen { stick: 1.0, ..s };
        assert!(try_it(&mut w, &mut now, off));
        assert!(try_it(&mut w, &mut now, s));
        let inside = Seen { inside: true, ..s };
        assert!(!try_it(&mut w, &mut now, inside));
        assert!(w.take().unwrap().known_shut);
        assert!(try_it(&mut w, &mut now, inside));
    }

    #[test]
    fn nothing_hangs_on() {
        // The button with no task after it.
        let (mut w, mut now) = (Way::NEW, 1_000_000);
        press(&mut w, &mut now, by(Some(1)));
        let over = Seen {
            asks: false,
            ..by(Some(1))
        };
        assert_eq!(run(&mut w, &mut now, 100, over), 0);
        assert_eq!(w.take().unwrap().end, End::Nothing);
        // Bent to the wires later in the ride: that is in the vehicle.
        let wires = Seen {
            inside: true,
            ..task(by(None))
        };
        assert_eq!(run(&mut w, &mut now, 330, wires), 10);
        // A pause in the middle of it.
        run(&mut w, &mut now, 100, by(Some(1)));
        assert!(press(&mut w, &mut now, by(Some(1))) && w.on());
        now += 2_000_000;
        assert!(!w.step(task(by(Some(1))), now));
        assert!(!w.on());
    }
}
