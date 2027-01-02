//! The game's small games at a vehicle: the lock of its door (a slim jim), its key copied with the phone
//! at that door, and the wires under its wheel. Their interface is the game's own, on the host's panel like the rest of it. Two
//! cuts that the host makes in that panel went through it: the round hole in its middle, which hides
//! the crosshair, and the radar's corner, which goes to the dash the moment the player sits in the
//! car (just as the wires begin). So the host is told while one of them goes on
//! (viewport.rs, offset 56) and leaves its panel whole (`ui_games` there).
//!
//! A key is copied at the door ([`Door`]), and that is not the game's task of getting in: run 53 had it
//! twice, once from 4.7 s on only (after the key) and once over after 3.3 s with the phone at work for
//! 5.5 s more, and the hole was there both times. So a try counts from the button, and after it, for as
//! long as the phone is held up by that same locked door. The phone's viewfinder is WAiNK's: it scans
//! cars from some way off, before any of this, and its own aimer stays hidden.
//!
//! The wires' own sign comes late: in runs 53, 58 and 61 the character was in the car for 1.9 to 3.1 s before it,
//! with the hole and the dash's corner cut, and in run 61 their rumble was at work 0.4 s before it, and only
//! 0.3 s were left to play after it. So the host is told from the seat on ([`Seat`]), while the engine has not run yet.
//!
//! They are played with the sticks, so those are the game's alone meanwhile ([`Sticks`]): the view does not
//! turn by them.
//!
//! What they are drawn with is not known yet: the log's `vr minigame:` lines name each part of the
//! interface that is on screen meanwhile, with its place. Only the parts' own memory is read, never
//! their ActionScript (reading that while the game takes a part down closed the game: vivr_hud).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use viper::Game;

use crate::{memok, pedask, phoneaim, safe, viewport};

/// The player is told to be at it this long after the last sign of it (us): a game's end is still shown.
const KEEP_US: u64 = 1_000_000;

static LOCK_US: AtomicU64 = AtomicU64::new(0);
static KEY_US: AtomicU64 = AtomicU64::new(0);
/// For the log: which of the key's signs there were since it began ([`Sign`]).
static KEY_SIGNS: AtomicU32 = AtomicU32::new(0);
static WIRES_US: AtomicU64 = AtomicU64::new(0);
static SEAT_US: AtomicU64 = AtomicU64::new(0);
static SAFE_US: AtomicU64 = AtomicU64::new(0);

/// (safe.rs) On a hook call: the character is knelt at something by itself.
pub fn at_safe(now_us: u64) {
    SAFE_US.store(now_us.max(1), Ordering::Relaxed);
}

/// No wires by then (us in the seat): it is a vehicle that stands with its engine off. (They began 1.9 to
/// 3.1 s after getting in, and after 26 s once, the game's menu open meanwhile.)
const WIRES_BY_US: u64 = 30_000_000;

/// The player's vehicle from getting in on, while its engine has not run: the wires may begin.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seat {
    veh: usize,
    since_us: u64,
    /// The engine has run, or the wires' sign has come and was told.
    over: bool,
}

impl Seat {
    pub const NEW: Seat = Seat {
        veh: 0,
        since_us: 0,
        over: false,
    };

    /// One run of the timer: the vehicle (0: none), whether its engine is on (`None`: not read), and whether
    /// the wires' own sign is there. Whether they may begin; and, once, how long after getting in (us)
    /// that sign came.
    fn step(
        &mut self,
        veh: usize,
        engine: Option<bool>,
        wires: bool,
        now_us: u64,
    ) -> (bool, Option<u64>) {
        if veh != self.veh {
            *self = Seat {
                veh,
                since_us: now_us,
                over: false,
            };
        }
        if veh == 0 || self.over {
            return (false, None);
        }
        let sat = now_us.saturating_sub(self.since_us);
        self.over = wires || engine == Some(true);
        let may = !self.over && engine == Some(false) && sat < WIRES_BY_US;
        (may, wires.then_some(sat))
    }

    /// The same, told to the host; a line for the log for each hotwire.
    pub fn now(&mut self, veh: usize, engine: Option<bool>, now_us: u64) {
        let wires = veh != 0 && pedask::WIRES.yes(now_us);
        let (may, came) = self.step(veh, engine, wires, now_us);
        if may {
            SEAT_US.store(now_us.max(1), Ordering::Relaxed);
        }
        if let Some(us) = came {
            viper::log!(
                "vr minigame: the wires' sign came {:.2} s after getting in; the interface was {} until then (`ui_games`)",
                us as f32 * 1e-6,
                if us < WIRES_BY_US { "whole from the seat on" } else { "cut" }
            );
        }
    }
}

/// A vehicle by its address and its place in the pool.
pub type Veh = (usize, u32);

/// The phone at a door, by the character's tasks (pedask.rs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sign {
    /// It is held up (355): any use of it.
    pub held_up: bool,
    /// Task 298, seen both times a key was copied and in no try without the phone.
    pub task_298: bool,
}

impl Sign {
    fn any(self) -> bool {
        self.held_up || self.task_298
    }
}

/// The phone is at work on a door within this (m, from the vehicle's middle).
const KEY_NEAR_M: f32 = 4.0;
/// This long (us) after the last try and the last sign of the phone there, it is somebody else's phone.
const DOOR_KEPT_US: u64 = 3_000_000;

/// The door of the locked vehicle that was last tried, from hook call to hook call.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    veh: Option<Veh>,
    last_us: u64,
}

impl Door {
    pub const NEW: Door = Door {
        veh: None,
        last_us: 0,
    };

    /// Whose door it is, if any. `trying`: a try goes on at this locked vehicle; `inside`: the player is
    /// in one.
    pub fn at(&mut self, trying: Option<Veh>, inside: bool, now_us: u64) -> Option<Veh> {
        if inside || now_us.saturating_sub(self.last_us) > DOOR_KEPT_US {
            self.veh = None;
        }
        if trying.is_some() && !inside {
            (self.veh, self.last_us) = (trying, now_us);
        }
        self.veh
    }

    /// That door is known to be shut still, and the character this far (m) from the vehicle.
    fn step(&mut self, trying: bool, far: f32, sign: Sign, now_us: u64) -> Option<At> {
        // (Not a number: far.)
        if far <= KEY_NEAR_M && sign.any() {
            self.last_us = now_us;
            Some(At::Key)
        } else {
            trying.then_some(At::Lock)
        }
    }

    /// One hook call at that door, shut still: the host is told. Whether the phone is at work there.
    pub fn told(&mut self, trying: bool, far: f32, sign: Sign, now_us: u64) -> bool {
        let at = self.step(trying, far, sign, now_us);
        match at {
            Some(At::Key) => {
                let bits = u32::from(sign.held_up) | u32::from(sign.task_298) << 1;
                KEY_SIGNS.fetch_or(bits, Ordering::Relaxed);
                KEY_US.store(now_us.max(1), Ordering::Relaxed);
            }
            Some(_) => LOCK_US.store(now_us.max(1), Ordering::Relaxed),
            None => {}
        }
        at == Some(At::Key)
    }
}

/// The timer's question: whether the player sits at the wheel of a vehicle still to be hotwired.
///
/// # Safety
/// On the game's home thread; `ped` and `vehicle` are live.
pub unsafe fn ask_wires(ped: usize, vehicle: usize, now_us: u64) {
    pedask::WIRES.look_with(ped, Some(vehicle), now_us);
    if pedask::WIRES.yes(now_us) {
        WIRES_US.store(now_us.max(1), Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Lock,
    /// Its key is copied with the phone.
    Key,
    Wires,
    /// In the seat, the engine still off: the wires may begin.
    Seat,
    /// The character is knelt at a safe, or at something like it (safe.rs).
    Safe,
    /// The phone's viewfinder (WAiNK): only for the log.
    Phone,
}

impl At {
    /// The host is to leave its panel whole.
    fn whole(self) -> bool {
        self != At::Phone && (self != At::Safe || safe::on())
    }
}

/// The timer said so no longer ago than this (us): in the seat nothing is shown after it.
const SEAT_KEEP_US: u64 = 300_000;

fn fresh(at_us: u64, now_us: u64) -> bool {
    at_us != 0 && now_us.saturating_sub(at_us) < KEEP_US
}

/// When each was last seen, and whether the phone's viewfinder is open.
#[derive(Clone, Copy, Debug, Default)]
struct Last {
    lock: u64,
    key: u64,
    wires: u64,
    seat: u64,
    safe: u64,
    finder: bool,
}

impl Last {
    fn read(now_us: u64) -> Last {
        Last {
            lock: LOCK_US.load(Ordering::Relaxed),
            key: KEY_US.load(Ordering::Relaxed),
            wires: WIRES_US.load(Ordering::Relaxed),
            seat: SEAT_US.load(Ordering::Relaxed),
            safe: SAFE_US.load(Ordering::Relaxed),
            finder: phoneaim::line(now_us).is_some(),
        }
    }
}

fn now_at(last: Last, now_us: u64) -> Option<At> {
    if fresh(last.wires, now_us) {
        Some(At::Wires)
    } else if last.seat != 0 && now_us.saturating_sub(last.seat) < SEAT_KEEP_US {
        Some(At::Seat)
    } else if last.finder {
        // (Also just after a try at a door: what the app's aimer is hidden for is open.)
        Some(At::Phone)
    } else if fresh(last.key, now_us) {
        Some(At::Key)
    } else {
        let safe = fresh(last.safe, now_us).then_some(At::Safe);
        fresh(last.lock, now_us).then_some(At::Lock).or(safe)
    }
}

/// The last sign of it is no older than this (us): it goes on (the wires are asked ten times a second).
const PLAYED_US: u64 = 300_000;

fn played(last: Last, now_us: u64) -> bool {
    let now = |at_us: u64| at_us != 0 && now_us.saturating_sub(at_us) < PLAYED_US;
    // (The phone aimed at a car from some way off is the player's own aim.)
    now(last.wires)
        || (safe::on() && now(last.safe))
        || (!last.finder && (now(last.lock) || now(last.key)))
}

/// On a hook call: whether the game's own sign of a hotwire is there.
pub fn wires_on(now_us: u64) -> bool {
    let at = WIRES_US.load(Ordering::Relaxed);
    at != 0 && now_us.saturating_sub(at) < PLAYED_US
}

/// On a hook call: whether the player is at a lock, a key or the wires right now.
pub fn goes_on(now_us: u64) -> bool {
    played(Last::read(now_us), now_us)
}

/// The right stick is back in the middle within this (0 to 1).
const MIDDLE: f32 = 0.20;

/// Whose the sticks are, from hook call to hook call. Run 58: "it moves the camera when slim jimming/key
/// copying/hot wiring": the same right stick turned the view round the character, or looked back from the seat.
/// While one of these games goes on both are the game's, and the view stays where it was; after it the
/// right stick is the view's again once it has been in the middle.
#[derive(Clone, Copy, Debug)]
pub struct Sticks {
    games: bool,
    shut: bool,
    /// For the log: since when (us), the most each was pushed (right, left), and the game's camera's
    /// heading then.
    since_us: u64,
    most: [f32; 2],
    from: f32,
}

impl Sticks {
    pub const NEW: Sticks = Sticks {
        games: false,
        shut: false,
        since_us: 0,
        most: [0.0; 2],
        from: 0.0,
    };

    /// They are the game's, both.
    pub fn games(&self) -> bool {
        self.games
    }

    /// The right one is not the view's: the game's, or not in the middle since.
    pub fn shut(&self) -> bool {
        self.shut
    }

    /// One call: whether such a game goes on, the right stick as the player holds it, how far the left
    /// one is pushed, and the heading of the game's own camera (rad). A line for the log as it is over.
    pub fn step(
        &mut self,
        on: bool,
        right: [f32; 2],
        left: f32,
        camera: f32,
        now_us: u64,
    ) -> Option<String> {
        let was = core::mem::replace(&mut self.games, on);
        let push = libm::hypotf(right[0], right[1]);
        if on {
            if !was {
                (self.since_us, self.most, self.from) = (now_us, [0.0; 2], camera);
            }
            self.shut = true;
            self.most = [self.most[0].max(push), self.most[1].max(left)];
            return None;
        }
        // (One that cannot be read holds nothing back.)
        if self.shut && (push.is_nan() || push < MIDDLE) {
            self.shut = false;
        }
        was.then(|| {
            format!(
                "vr sticks: at a lock, a key, the wires or a safe for {:.1} s: both sticks were the game's (pushed by {:.2} right, {:.2} left at most), the view stayed (the game's own camera turned {:.0} deg); the right one is the view's again {}",
                now_us.saturating_sub(self.since_us) as f32 * 1e-6,
                self.most[0],
                self.most[1],
                viper_rt::math::wrap_angle(camera - self.from).to_degrees(),
                if self.shut { "once it was in the middle" } else { "now" }
            )
        })
    }
}

/// One part of the interface: its component, name, drawing order, and the place (left, top) and size
/// of its view.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    component: usize,
    name: String,
    order: i32,
    view: Option<[f32; 4]>,
}

/// A movie component's view, and in the view its place (4 numbers) and its size (2): build 1.0.2.1,
/// found by vivr_hud's dumps (its `VIEW_RECT`).
const VIEW: usize = 120;
const VIEW_RECT: usize = 0x90;

fn view_rect(component: usize) -> Option<[f32; 4]> {
    if !memok::readable(component + VIEW, 8) {
        return None;
    }
    // SAFETY: just checked readable.
    let view = unsafe { core::ptr::read_unaligned((component + VIEW) as *const usize) };
    if view < 0x10000 || !memok::readable(view + VIEW_RECT, 24) {
        return None;
    }
    // SAFETY: just checked readable.
    let r = unsafe { core::ptr::read_unaligned((view + VIEW_RECT) as *const [f32; 6]) };
    Some([r[0], r[1], r[4], r[5]])
}

fn parts(g: &Game<'_>) -> Vec<Part> {
    g.game_movies()
        .into_iter()
        .map(|m| Part {
            view: view_rect(m.component),
            component: m.component,
            name: m.name,
            order: m.order,
        })
        .collect()
}

/// All of them, those that were not there `before` with a plus.
fn told(now: &[Part], before: &[Part]) -> String {
    let mut s = String::new();
    for p in now {
        let new = !before.iter().any(|b| b.component == p.component);
        s += &format!(
            "{}{}{}({})",
            if s.is_empty() { "" } else { ", " },
            if new { "+" } else { "" },
            p.name,
            p.order
        );
        if let Some([x, y, w, h]) = p.view {
            s += &format!(" at {x:.0},{y:.0} size {w:.0}x{h:.0}");
        }
    }
    s
}

/// How often the parts are looked at meanwhile, and lines at most in one run of the game.
const LOOK_US: u64 = 400_000;
const LINES: u32 = 60;

#[derive(Default)]
pub struct Watch {
    at: Option<At>,
    since_us: u64,
    next_us: u64,
    first: Vec<Part>,
    last: Vec<Part>,
    lines: u32,
}

impl Watch {
    /// Each call of the dot's task (home thread).
    pub fn run(&mut self, g: &Game<'_>, now_us: u64) {
        let at = now_at(Last::read(now_us), now_us);
        viewport::set_minigame(at.is_some_and(At::whole));
        if at != self.at {
            // (The seat is no game: [`Seat::now`] has its line.)
            let told = self.at.filter(|at| *at != At::Seat);
            if let Some(was) = told.filter(|_| self.lines < LINES) {
                let signs = match KEY_SIGNS.load(Ordering::Relaxed) {
                    _ if was != At::Key => "",
                    1 => " (the phone held up; task 298 did not run)",
                    2 => " (task 298; the phone not held up)",
                    _ => " (the phone held up, and task 298)",
                };
                viper::log!(
                    "vr minigame: {was:?} over after {:.1} s{signs}",
                    now_us.saturating_sub(self.since_us) as f32 * 1e-6
                );
            }
            if self.at == Some(At::Key) {
                KEY_SIGNS.store(0, Ordering::Relaxed);
            }
            self.at = at;
            (self.since_us, self.next_us) = (now_us, now_us);
            self.first.clear();
            self.last.clear();
        }
        let Some(at) =
            at.filter(|at| *at != At::Seat && now_us >= self.next_us && self.lines < LINES)
        else {
            return;
        };
        self.next_us = now_us + LOOK_US;
        let now = parts(g);
        if now == self.last {
            return;
        }
        if self.last.is_empty() {
            self.first.clone_from(&now);
        }
        self.lines += 1;
        viper::log!(
            "vr minigame: {at:?}, {:.1} s: the interface's parts (+ new since it began): {}",
            now_us.saturating_sub(self.since_us) as f32 * 1e-6,
            told(&now, &self.first)
        );
        self.last = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_while_it_goes_on_and_a_moment_more() {
        let now = 10_000_000;
        let none = Last::default();
        let lock = |lock| Last { lock, ..none };
        assert_eq!(now_at(none, now), None);
        assert_eq!(now_at(lock(now - 900_000), now), Some(At::Lock));
        assert_eq!(now_at(lock(now - 1_100_000), now), None);
        // The key at the same door, and in the car at once after it the wires.
        let key = Last {
            key: now - 50,
            ..lock(now)
        };
        assert_eq!(now_at(key, now), Some(At::Key));
        let wires = Last { wires: now, ..key };
        assert_eq!(now_at(wires, now), Some(At::Wires));
        // The viewfinder keeps its hole, also just after a door.
        for last in [none, lock(now), key] {
            let at = now_at(
                Last {
                    finder: true,
                    ..last
                },
                now,
            );
            assert_eq!(at, Some(At::Phone));
        }
        assert!(!At::Phone.whole());
        assert!([At::Lock, At::Key, At::Wires].iter().all(|a| a.whole()));
    }

    #[test]
    fn the_interface_is_whole_from_the_seat_on_until_the_engine_runs() {
        const S: u64 = 1_000_000;
        let (off, on) = (Some(false), Some(true));
        let mut s = Seat::NEW;
        assert_eq!(s.step(0, None, false, S), (false, None));
        // A hotwire: in at 2 s, its sign at 4.3 s, and no gap for the host between the two.
        for now in [2 * S, 3 * S, 4_200_000] {
            assert_eq!(s.step(7, off, false, now), (true, None));
        }
        assert_eq!(s.step(7, off, true, 4_300_000), (false, Some(2_300_000)));
        assert_eq!(s.step(7, off, true, 4_400_000), (false, None));
        assert_eq!(s.step(7, on, false, 5 * S), (false, None));
        // The engine off again in the same ride is none; the next vehicle is.
        assert_eq!(s.step(7, off, false, 6 * S), (false, None));
        assert_eq!(s.step(9, off, false, 6 * S), (true, None));
        // It stands with its engine off, or that cannot be read.
        assert_eq!(s.step(9, off, false, 37 * S), (false, None));
        assert_eq!(s.step(0, None, false, 38 * S), (false, None));
        assert_eq!(s.step(9, None, false, 39 * S), (false, None));
        // One that runs already.
        assert_eq!(s.step(8, on, false, 40 * S), (false, None));
        let seat = Last {
            seat: 20 * S,
            ..Last::default()
        };
        let at = now_at(seat, 20 * S + 200_000);
        assert!(at == Some(At::Seat) && At::Seat.whole());
        assert_eq!(now_at(seat, 20 * S + 400_000), None);
        // The sticks are the view's until the wires' own sign.
        assert!(!played(seat, 20 * S));
    }

    #[test]
    fn the_sticks_are_the_games_while_it_goes_on() {
        let now = 10_000_000;
        let none = Last::default();
        assert!(!played(none, now));
        for last in [
            Last { lock: now, ..none },
            Last { key: now, ..none },
            Last { wires: now, ..none },
        ] {
            assert!(played(last, now + 200_000) && !played(last, now + 400_000));
            // The phone aimed from some way off is the player's, but not in the seat.
            let aims = Last {
                finder: true,
                ..last
            };
            assert_eq!(played(aims, now), last.wires != 0);
        }
    }

    #[test]
    fn after_it_the_stick_counts_from_the_middle_on() {
        let mut s = Sticks::NEW;
        let mut now = 1_000_000;
        let mut go = |s: &mut Sticks, on, right| {
            now += 33_000;
            s.step(on, right, 0.1, 0.5, now)
        };
        // Held before any of it: the view's own.
        assert!(go(&mut s, false, [0.9, 0.0]).is_none() && !s.shut() && !s.games());
        for _ in 0..30 {
            assert!(go(&mut s, true, [0.0, -1.0]).is_none() && s.shut() && s.games());
        }
        let line = go(&mut s, false, [0.8, -0.3]).unwrap();
        assert!(
            line.contains("1.00 right, 0.10 left") && line.contains("once it was in the middle")
        );
        for _ in 0..30 {
            assert!(go(&mut s, false, [0.25, 0.0]).is_none() && s.shut() && !s.games());
        }
        assert!(go(&mut s, false, [0.1, 0.1]).is_none() && !s.shut());
        assert!(go(&mut s, false, [1.0, 0.0]).is_none() && !s.shut());
        // At rest as it ends, and one that cannot be read.
        for right in [[0.0, 0.1], [f32::NAN, 0.0]] {
            go(&mut s, true, right);
            assert!(go(&mut s, false, right).unwrap().contains("again now") && !s.shut());
        }
    }

    /// The stick held through the game and after it turns nothing: round the character, steps, a look back.
    #[test]
    fn a_stick_held_over_the_end_turns_nothing() {
        use crate::{lookback, orbit, thirdstick};
        let (mut s, mut o) = (Sticks::NEW, orbit::Orbit::NEW);
        let (mut flick, mut pull) = (thirdstick::Flick::NEW, lookback::Pull::NEW);
        let way = orbit::Way {
            rate: 1.9,
            most: 0.35,
            curve: 0.7,
            games: true,
        };
        let (mut now, mut turned) = (1_000_000, 0.0);
        let height = o.lifted();
        for k in 0..400 {
            now += 33_000;
            // (At it from 1 to 5 s; the thumb goes round, and is pulled back until 9 s.)
            let on = (30..150).contains(&k);
            let held = match k {
                0..30 | 270.. => [0.0, 0.0],
                30..150 if k % 20 < 10 => [1.0, 0.0],
                _ => [0.0, -1.0],
            };
            s.step(on, held, 0.0, 0.0, now);
            let ours = if s.shut() { [0.0, 0.0] } else { held };
            if s.games() {
                o.stop();
            } else {
                turned += o.step(now, [ours, [0.0, 0.0]], way, 0.0).abs();
            }
            assert_eq!(flick.step((!s.games()).then_some(ours)), None, "{k}");
            assert_eq!(pull.step(Some(ours)), (false, false), "{k}");
        }
        assert!(turned < 1e-4 && (o.lifted() - height).abs() < 1e-4 && !s.shut());
    }

    const CAR: Veh = (0x1000, 3);
    const UP: Sign = Sign {
        held_up: true,
        task_298: true,
    };
    const NO: Sign = Sign {
        held_up: false,
        task_298: false,
    };

    /// `ms` at the door, a call each 33 ms: how many of them were which.
    fn stay(
        d: &mut Door,
        now: &mut u64,
        ms: u64,
        trying: bool,
        far: f32,
        sign: Sign,
    ) -> [usize; 3] {
        let mut n = [0; 3];
        for _ in 0..ms / 33 {
            *now += 33_000;
            let at = d.at(trying.then_some(CAR), false, *now);
            let at = at.and_then(|_| d.step(trying, far, sign, *now));
            n[match at {
                Some(At::Key) => 0,
                Some(_) => 1,
                None => 2,
            }] += 1;
        }
        n
    }

    #[test]
    fn a_key_is_copied_from_the_button_until_the_phone_is_away() {
        // Run 53, the second car: the button and the phone at once, the getting in only after the key.
        let (mut d, mut now) = (Door::NEW, 1_000_000);
        assert_eq!(stay(&mut d, &mut now, 330, true, 1.9, NO), [0, 10, 0]);
        assert_eq!(stay(&mut d, &mut now, 3_300, true, 1.9, UP), [100, 0, 0]);
        // And the first: the try is over, the phone goes on, with a moment without a sign.
        assert_eq!(stay(&mut d, &mut now, 330, false, 1.9, NO), [0, 0, 10]);
        assert_eq!(stay(&mut d, &mut now, 9_900, false, 1.9, UP), [300, 0, 0]);
        // In the car it is over at once.
        assert_eq!(d.at(None, true, now), None);
        assert_eq!(stay(&mut d, &mut now, 330, false, 1.9, UP), [0, 0, 10]);
    }

    #[test]
    fn a_phone_elsewhere_is_no_key() {
        let (mut d, mut now) = (Door::NEW, 1_000_000);
        // No door was tried.
        assert_eq!(stay(&mut d, &mut now, 330, false, 1.0, UP), [0, 0, 10]);
        // A door without the phone, then away from it with the phone, and back with it later.
        assert_eq!(stay(&mut d, &mut now, 330, true, 1.9, NO), [0, 10, 0]);
        for far in [6.0, f32::NAN] {
            assert_eq!(stay(&mut d, &mut now, 1_650, false, far, UP)[0], 0);
        }
        assert_eq!(stay(&mut d, &mut now, 330, false, 1.9, UP), [0, 0, 10]);
    }

    #[test]
    fn the_line_names_each_part_its_place_and_what_is_new() {
        let part = |component, name: &str, view| Part {
            component,
            name: name.into(),
            order: 3,
            view,
        };
        let hud = part(1, "hud", None);
        let wires = part(2, "generic_movie", Some([10.0, 20.0, 640.0, 360.0]));
        assert_eq!(
            told(&[hud.clone(), wires], &[hud]),
            "hud(3), +generic_movie(3) at 10,20 size 640x360"
        );
    }
}
