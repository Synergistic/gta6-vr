//! Getting into a car by its door's handle (`grab_by_hand`): a ring of light at the handle as an empty hand
//! comes near, a short buzz as the hand is there, and a grip closed there is the game's own button for getting
//! in, once. The game does the rest as ever (it walks to the door it chooses, opens it, sits down), and the
//! button itself works as before.
//!
//! Why a car's door is the first thing to take by the grip: its place is known without what the game offers
//! (offers.rs: no thing was named there yet), it stands in every street, and the button is always the same.
//!
//! * WHERE the handle is: a bone of the vehicle's, asked by its name with the game's own commands. `wheel_lf`
//!   was asked that way in the game by ViceHook and was right; that the handles have their names of the game
//!   before (`handle_dside_f`) is a guess, which the log settles for each model. Without that bone the handle is
//!   reckoned from the door's own (at its hinges), a guess too.
//! * WHICH cars: as it comes only one that is not locked, has nobody at the wheel and stands still: a grip
//!   closed by mistake there does no more than begin to get in. With "all" every car that stands still: the game
//!   then does what its button does (a lock to open, a driver to pull out), and that can be a crime.
//! * The TRUNK (a pickup's tailgate has the same door number in the game before this one): a grip closed at its
//!   handle and pulled up or back [`PULL_M`] opens it, with the game's own command for a vehicle's door; let go
//!   before that, it stays shut. The lid does not follow the hand: the command that would set how far a door
//!   stands open was never seen at work. Never on a locked car or one with a driver, also with "all". Its bones'
//!   names are guesses too, and where its handle is from the lid's own bone or the vehicle's box.
//! * The press is the host's (VRG1 version 15, viewport.rs `press_enter`); an older host gets no rings.
//!
//! Whether a hand is free (no gun, no holster, no magazine, no wheel, no ladder, no menu) is grab.rs' and
//! lib.rs' word, as for loose things and doors, which go first. All of it runs on the home thread.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper::{Door, EntityKind, Game, ScriptHandle};
use viper_rt::command::{self as raw, Args};
use viper_rt::engine::{self, Pool};
use viper_rt::hash::joaat;
use viper_rt::math::Vec3;

use crate::head::rotate;
use crate::{grab, guide, locked, minigame, pedask, phone, viewport, whichcar};

const OFF: u32 = 0;
const OPEN: u32 = 1;
const EVERY: u32 = 2;
static MODE: AtomicU32 = AtomicU32::new(OPEN);
static HOST: AtomicBool = AtomicBool::new(false);

/// What the word of the settings files says, as a number ([`set`]).
pub fn parse(word: &str) -> Option<f32> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["on", "true", "1", "yes", "si", "sí"]) {
        Some(1.0)
    } else if is(&["all", "2"]) {
        Some(2.0)
    } else if is(&["off", "false", "0", "no"]) {
        Some(0.0)
    } else {
        None
    }
}

pub fn set(v: f32) {
    let mode = match v {
        v if v > 1.5 => EVERY,
        v if v > 0.5 => OPEN,
        _ => OFF,
    };
    MODE.store(mode, Ordering::Relaxed);
}

pub fn value() -> f32 {
    MODE.load(Ordering::Relaxed) as f32
}

/// Each hook call: whether the host gives the press.
pub fn set_host(takes: bool) {
    HOST.store(takes, Ordering::Relaxed);
}

/// When the character last began to get out of a vehicle, and when it was last still at it (us).
static OUT_US: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The door it just came out of is not offered until it stands, and this much longer (us). Should the getting
/// out never be seen to end, it counts for no more than the second.
const STANDS_US: u64 = 600_000;
const OUT_MOST_US: u64 = 8_000_000;

/// Each hook call while the character gets out of a vehicle (`first`: it just began).
pub fn getting_out(first: bool, now: u64) {
    if first {
        OUT_US[0].store(now, Ordering::Relaxed);
    }
    OUT_US[1].store(now, Ordering::Relaxed);
}

/// Whether `now` is too soon after that: it began at `began` and was last seen at `last`.
fn just_out([began, last]: [u64; 2], now: u64) -> bool {
    last > 0 && now.saturating_sub(last) < STANDS_US && now.saturating_sub(began) < OUT_MOST_US
}

pub fn on() -> bool {
    // (Off in Gamepad mode and in third person, control.rs.)
    HOST.load(Ordering::Relaxed) && crate::control::gesture(MODE.load(Ordering::Relaxed) != OFF)
}

/// `int(Handle, u32 name)`: GET_ENTITY_BONE_INDEX_BY_NAME. `vec3(Handle, int)`:
/// GET_WORLD_POSITION_OF_ENTITY_BONE. Their ids are from ViceHook's list (THIRD_PARTY.md).
const BONE: u64 = 0x3893_EDB1_4535_7016;
const BONE_AT: u64 = 0xCB97_E35A_7D30_5AF1;
/// `(Handle vehicle, int door, bool, bool)`: SET_VEHICLE_DOOR_OPEN, id and what it takes from the same list. That
/// the two bools are "hangs loose" and "at once" is from the game before this one (a guess): both false.
const DOOR_OPEN: u64 = 0x5B98_DBED_AAF3_1C6D;

/// A door: its words, the bone of its handle and its own.
struct Side {
    words: &'static str,
    handle: u32,
    hinge: u32,
}
const SIDES: [Side; 3] = [
    Side {
        words: "driver's door",
        handle: joaat("handle_dside_f"),
        hinge: joaat("door_dside_f"),
    },
    Side {
        words: "passenger's door",
        handle: joaat("handle_pside_f"),
        hinge: joaat("door_pside_f"),
    },
    Side {
        words: "trunk",
        handle: joaat("handle_boot"),
        hinge: joaat("boot"),
    },
];
/// The last of them.
const TRUNK: usize = 2;
/// A bone that is known to be found by its name: without it the names are not asked as they should be.
const SURE: u32 = joaat("wheel_lf");
/// From a front door's hinges to its handle, in the vehicle's axes (right, ahead, up; m). A guess.
const FROM_HINGE: Vec3 = Vec3::new(0.0, -0.85, 0.12);
/// With so many doors a vehicle without a bone for its trunk may have one all the same.
const DOORS: u32 = 4;
/// The trunk opens once the hand that holds it went this far up, back or both (m).
const PULL_M: f32 = 0.15;
/// It is open when its door is this far from shut (0 to 1).
const AJAR: f32 = 0.05;
/// How far it is open is told at these times after the pull (us).
const LOOKS_US: [u64; 2] = [500_000, 2_000_000];

/// The vehicles looked at: so many, this near (their middle to the character, m), this often (us).
const MOST: usize = 3;
const NEAR_M: f32 = 5.0;
const LOOK_US: u64 = 250_000;
/// The ring is there from here on, and gone from there; the same for the hand at the handle (palm to handle,
/// m). A grip may close a little further out, as with doors.
const RING: [f32; 2] = [1.0, 1.1];
const REACH: [f32; 2] = [0.16, 0.20];
const SLACK: f32 = 0.03;
/// Faster than this a car is not taken (m/s).
const STILL: f32 = 0.5;
/// After a grab nothing is taken for so long; and what the game did is told after this long (us).
const QUIET_US: u64 = 3_000_000;
const TELL_US: u64 = 2_000_000;
/// The same handle is new again for the log after this long without a hand near it (us).
const AGAIN_US: u64 = 5_000_000;
const LINES: u32 = 80;
/// The game's task of getting into a vehicle (pedask.rs `ENTERING`).
const GETTING_IN: u16 = 157;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Zone {
    Out,
    Ring,
    Reach,
}

/// Where a palm is that is `d` from the handle and was in `was`.
fn zone(d: f32, was: Zone) -> Zone {
    let within = |z: Zone, m: [f32; 2]| d <= m[usize::from(was >= z)];
    if within(Zone::Reach, REACH) {
        Zone::Reach
    } else if within(Zone::Ring, RING) {
        Zone::Ring
    } else {
        Zone::Out
    }
}

/// A place that a front door's handle can have in a vehicle's axes.
fn sane(p: Vec3) -> bool {
    p.is_finite()
        && (0.3..1.9).contains(&p.x.abs())
        && p.y.abs() < 4.0
        && (-1.2..2.2).contains(&p.z)
}

/// A place that a trunk's handle can have there: near the middle line, behind.
fn sane_trunk(p: Vec3) -> bool {
    p.is_finite() && p.x.abs() < 0.9 && (-7.0..-0.5).contains(&p.y) && (-1.2..2.2).contains(&p.z)
}

/// Where a trunk's handle may be, from the place of its lid's bone (at the hinges; `None`: there is none) and the
/// vehicle's box. A guess: at the back of the box; a lid hinged low is a tailgate, one hinged at the roof a
/// hatch, and else the handle is a little under the hinges.
fn trunk_handle(hinge: Option<Vec3>, (lo, hi): (Vec3, Vec3)) -> Vec3 {
    let tall = hi.z - lo.z;
    let middle = lo.z + 0.55 * tall;
    let z = match hinge.map(|h| (h.z, (h.z - lo.z) / tall)) {
        Some((z, high)) if high < 0.45 => z + 0.45,
        Some((z, high)) if high < 0.80 => z - 0.15,
        _ => middle,
    };
    Vec3::new(hinge.map_or(0.0, |h| h.x), lo.y + 0.08, z)
}

/// How far a hand that took hold at `from` has pulled (both in the vehicle's axes, m): up and back count, down
/// and ahead do not.
fn pulled(from: Vec3, to: Vec3) -> f32 {
    libm::hypotf((to.z - from.z).max(0.0), (from.y - to.y).max(0.0))
}

/// Why a vehicle is not offered (`None`: it is).
fn refused(mode: u32, lock: Option<i32>, driven: bool, speed: f32) -> Option<&'static str> {
    if !(speed <= STILL) {
        Some("it moves")
    } else if mode == EVERY {
        None
    } else if lock.is_none() {
        Some("its locks are not known")
    } else if locked::shut(lock) {
        Some("it is locked")
    } else if driven {
        Some("somebody is at the wheel")
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct Car {
    ptr: usize,
    slot: u32,
    model: u64,
    /// Its handles ([`SIDES`]), in its axes.
    at: [Option<Vec3>; 3],
    /// How far its trunk is open (0 to 1).
    ajar: f32,
    lock: Option<i32>,
    driven: bool,
    speed: f32,
}

impl Car {
    fn alive(&self) -> bool {
        Pool::Vehicles.slot_of(self.ptr) == Some(self.slot)
    }
}

/// A handle: the vehicle and the side.
type Key = (usize, usize);

/// What a hand is at.
#[derive(Clone, Copy)]
struct At {
    key: Key,
    zone: Zone,
    d: f32,
}

/// A grab, until what came of it is told.
struct Try {
    n: u32,
    at_us: u64,
    ptr: usize,
    from: Vec3,
    began_us: Option<u64>,
}

/// A trunk in the hand.
struct Pull {
    n: u32,
    k: usize,
    car: Car,
    /// Where the palm took hold, in the vehicle's axes, and how far it came (m).
    from: Vec3,
    far: f32,
}

/// A trunk that was opened, until what came of it is told.
struct Opened {
    n: u32,
    at_us: u64,
    car: Car,
    half: Option<f32>,
}

struct Cars {
    /// The commands, once looked up (0: the game has none of that id).
    known: Option<[usize; 3]>,
    near: [Option<Car>; MOST],
    /// When a free hand was last there, and the next look.
    wanted_us: u64,
    next_us: u64,
    quiet_us: u64,
    hand: [Option<At>; 2],
    /// The handle that the log had last, how much of it (1 ring, 2 reach, 4 not offered), and when a hand was there.
    said: (Key, u32, u64),
    models: Vec<u64>,
    lines: u32,
    grabs: u32,
    trying: Option<Try>,
    pull: Option<Pull>,
    opened: Option<Opened>,
}

static CARS: grab::Cell<Cars> = grab::Cell::new(Cars {
    known: None,
    near: [None; MOST],
    wanted_us: 0,
    next_us: 0,
    quiet_us: 0,
    hand: [None; 2],
    said: ((0, 0), 0, 0),
    models: Vec::new(),
    lines: 0,
    grabs: 0,
    trying: None,
    pull: None,
    opened: None,
});

/// The home thread, each run of grab.rs' `tick`, also with nothing on: a press ends and a grab is told.
pub fn tick(g: &Game<'_>, now: u64) {
    viewport::enter_over(now);
    CARS.with(|c| {
        c.follow(g, now);
        c.follow_trunk(g, now);
        if !on() {
            (c.near, c.hand) = ([None; MOST], [None; 2]);
            c.pull = None;
        } else if now >= c.next_us && now.saturating_sub(c.wanted_us) < AGAIN_US {
            c.next_us = now + LOOK_US;
            c.look(g);
        }
    });
}

/// One hand: its palm (`None`: it is not free), its grip, and whether that closed just now. Whether it is at a
/// handle: the host then keeps the grip from the game, and buzzes as it begins; and whether it holds one.
pub fn step(
    g: &Game<'_>,
    k: usize,
    now: u64,
    palm: Option<Vec3>,
    closed: bool,
    pressed: bool,
) -> (bool, bool) {
    CARS.with(|c| {
        if c.pull.as_ref().is_some_and(|p| p.k == k) {
            return (false, c.pulls(now, palm.filter(|_| closed)));
        }
        let near = c.step(g, k, now, palm, closed, pressed);
        (near, c.pull.as_ref().is_some_and(|p| p.k == k))
    })
    .unwrap_or((false, false))
}

impl Cars {
    /// The vehicles near by, and where their handles are.
    fn look(&mut self, g: &Game<'_>) {
        self.near = [None; MOST];
        let [bone, bone_at, open] = *self.known.get_or_insert_with(|| {
            let c = [BONE, BONE_AT, DOOR_OPEN].map(|id| g.command_handler(id).unwrap_or(0));
            if c[..2].contains(&0) {
                viper::log!("vr handle: the game has no command for a bone's place: no door is taken by hand");
            } else if c[2] == 0 {
                viper::log!("vr handle: the game has no command to open a door: no trunk is");
            }
            c
        });
        if bone == 0 || bone_at == 0 {
            return;
        }
        let Some(at) = g.player().ok().and_then(|p| p.position().ok()) else {
            return;
        };
        // (The nearest first.)
        let all = g
            .entities_near(EntityKind::Vehicle, at, NEAR_M)
            .unwrap_or_default();
        for (to, e) in self.near.iter_mut().zip(&all) {
            let ptr = e.address();
            // SAFETY: a live vehicle, just told; both commands take it and a number.
            let place = |name: u32| unsafe { place(bone, bone_at, ptr, name) };
            let mut guess = [false; 3];
            let mut handles = [None; 3];
            for (i, side) in SIDES[..TRUNK].iter().enumerate() {
                handles[i] = place(side.handle).filter(|p| sane(*p)).or_else(|| {
                    guess[i] = true;
                    place(side.hinge)
                        .map(|p| p + FROM_HINGE)
                        .filter(|p| sane(*p))
                });
            }
            // SAFETY: as above; the locks' command is for vehicles.
            let (model, lock, speed) = unsafe {
                (
                    engine::model_of(ptr),
                    locked::LOCKS.number(ptr),
                    engine::velocity(ptr).map_or(0.0, |v| v.length()),
                )
            };
            let vehicle = e.as_vehicle();
            let trunk = &SIDES[TRUNK];
            let lid = place(trunk.hinge);
            if open != 0 {
                let doors = || vehicle.and_then(|v| v.door_count().ok()).unwrap_or(0);
                handles[TRUNK] = place(trunk.handle).filter(|p| sane_trunk(*p)).or_else(|| {
                    guess[TRUNK] = true;
                    (lid.is_some() || doors() >= DOORS)
                        .then(|| trunk_handle(lid, whichcar::sane(grab::model_box(model))))
                        .filter(|p| sane_trunk(*p))
                });
            }
            *to = Some(Car {
                ptr,
                slot: e.slot(),
                model,
                at: handles,
                lock,
                // (Not known counts as somebody.)
                driven: !vehicle.is_some_and(|v| matches!(v.driver(), Ok(None))),
                speed,
                ajar: vehicle
                    .and_then(|v| v.door_open_ratio(Door::Trunk).ok())
                    .unwrap_or(0.0),
            });
            if self.models.len() < 24 && !self.models.contains(&model) {
                self.models.push(model);
                let word = |i: usize| match (handles[i], guess[i]) {
                    (None, _) => String::from("none"),
                    (Some(p), false) => format!("its bone {:.2} {:.2} {:.2}", p.x, p.y, p.z),
                    (Some(p), true) => {
                        let of = match (i, lid) {
                            (TRUNK, None) => "the vehicle's box",
                            _ => "the hinges",
                        };
                        format!("GUESSED from {of} {:.2} {:.2} {:.2}", p.x, p.y, p.z)
                    }
                };
                viper::log!(
                    "vr handle: model {model:#018x}: handle on the driver's side: {}; on the passenger's: {}; at the trunk: {} (right, ahead, up of the middle, m); a wheel is {} by its name",
                    word(0),
                    word(1),
                    word(TRUNK),
                    if place(SURE).is_some() { "found" } else { "NOT found" }
                );
            }
        }
    }

    fn step(
        &mut self,
        g: &Game<'_>,
        k: usize,
        now: u64,
        palm: Option<Vec3>,
        closed: bool,
        pressed: bool,
    ) -> bool {
        let was = self.hand[k].take();
        if palm.is_some() {
            self.wanted_us = now;
        }
        // (At a lock, a key, with the phone out or on the way in the hands have their own work.)
        let busy = now < self.quiet_us
            || phone::out(now)
            || minigame::goes_on(now)
            || pedask::ENTERING.yes(now)
            || just_out(OUT_US.each_ref().map(|t| t.load(Ordering::Relaxed)), now);
        let Some(palm) = palm.filter(|p| on() && !busy && p.is_finite()) else {
            return false;
        };
        let mut best: Option<(f32, Car, usize, Vec3)> = None;
        for car in self.near.iter().flatten().filter(|c| c.alive()) {
            let (q, o) = grab::pose_of(car.ptr);
            for (side, p) in car.at.iter().enumerate() {
                let Some(at) = p.map(|p| o + rotate(q, p)) else {
                    continue;
                };
                let d = (palm - at).length();
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, *car, side, at));
                }
            }
        }
        let Some((d, car, side, at)) = best else {
            return false;
        };
        let key = (car.ptr, side);
        let was = was.filter(|w| w.key == key).map_or(Zone::Out, |w| w.zone);
        let is = zone(d, was);
        if is == Zone::Out {
            return false;
        }
        if self.said.0 != key || now.saturating_sub(self.said.2) > AGAIN_US {
            self.said = (key, 0, now);
        }
        self.said.2 = now;
        let words = |what: &str| {
            format!(
                "vr handle: {what}: {} hand, {d:.2} m from the handle of the {} of {:#018x}; locks {:?}, {} at the wheel",
                ["left", "right"][k],
                SIDES[side].words,
                car.model,
                car.lock,
                if car.driven { "somebody" } else { "nobody" }
            )
        };
        let mode = MODE.load(Ordering::Relaxed);
        // (A trunk is never broken open: only what is offered as it comes.)
        let why = if side == TRUNK && self.pull.is_some() {
            Some("the other hand has one")
        } else if side == TRUNK && car.ajar > AJAR {
            Some("it is open")
        } else {
            refused(
                if side == TRUNK { OPEN } else { mode },
                car.lock,
                car.driven,
                car.speed,
            )
        };
        if let Some(why) = why {
            self.say(4, || words(&format!("no ring ({why})")));
            return false;
        }
        self.hand[k] = Some(At { key, zone: is, d });
        self.say(1, || words("ring"));
        if is == Zone::Reach {
            self.say(2, || words("in reach"));
        }
        if pressed && d <= REACH[1] + SLACK {
            self.grabs += 1;
            if side == TRUNK {
                let n = self.grabs;
                self.line(|| words(&format!("grab {n}, to be pulled up or back")));
                let (q, o) = grab::pose_of(car.ptr);
                self.pull = Some(Pull {
                    n,
                    k,
                    car,
                    from: rotate(grab::conj(q), palm - o),
                    far: 0.0,
                });
                self.hand = [None; 2];
                return true;
            }
            self.quiet_us = now + QUIET_US;
            self.hand = [None; 2];
            viewport::press_enter(now);
            let n = self.grabs;
            self.line(|| {
                words(&format!(
                    "grab {n}, the button for getting in is pressed once"
                ))
            });
            self.trying = g
                .player()
                .ok()
                .and_then(|p| p.position().ok())
                .map(|from| Try {
                    n,
                    at_us: now,
                    ptr: car.ptr,
                    from,
                    began_us: None,
                });
            return true;
        }
        // One ring at one handle: the nearer hand's.
        let others = self.hand[1 - k].is_some_and(|o| o.key == key && o.d < d);
        if !closed && (is == Zone::Reach || !others) {
            guide::set_ring(k, at, is == Zone::Reach, now);
        }
        is == Zone::Reach
    }

    /// The hand that has a trunk, with its palm (`None`: it let go). Whether it still holds it.
    fn pulls(&mut self, now: u64, palm: Option<Vec3>) -> bool {
        let Some(mut p) = self.pull.take() else {
            return false;
        };
        self.wanted_us = now;
        if !p.car.alive() {
            return false;
        }
        let Some(palm) = palm.filter(|p| p.is_finite()) else {
            self.line(|| {
                format!(
                    "vr handle: grab {}: the trunk of {:#018x} let go after {:.0} cm: it stays shut",
                    p.n,
                    p.car.model,
                    p.far * 100.0
                )
            });
            return false;
        };
        let (q, o) = grab::pose_of(p.car.ptr);
        let far = pulled(p.from, rotate(grab::conj(q), palm - o));
        p.far = p.far.max(far);
        if far < PULL_M {
            self.pull = Some(p);
            return true;
        }
        let open = self.known.map_or(0, |c| c[2]);
        if open != 0 {
            let mut a = Args::new();
            a.handle(grab::handle(p.car.ptr))
                .i32(Door::Trunk.index())
                .bool(false)
                .bool(false);
            // SAFETY: the home thread; the command's own handler, a live vehicle and what it takes.
            unsafe { raw::invoke(open, &a, 0) };
        }
        self.quiet_us = now + QUIET_US;
        self.line(|| {
            format!(
                "vr handle: grab {}: the trunk of {:#018x} pulled {:.0} cm: the game is told to open it (it was {:.2} open)",
                p.n,
                p.car.model,
                far * 100.0,
                p.car.ajar
            )
        });
        self.opened = Some(Opened {
            n: p.n,
            at_us: now,
            car: p.car,
            half: None,
        });
        false
    }

    /// How far the trunk is open that was pulled last: half a second and two seconds later, in one line.
    fn follow_trunk(&mut self, g: &Game<'_>, now: u64) {
        let Some(t) = self.opened.as_mut() else {
            return;
        };
        let since = now.saturating_sub(t.at_us);
        let look = |car: &Car| {
            if !car.alive() {
                return f32::NAN;
            }
            g.entity_from_handle(ScriptHandle(grab::handle(car.ptr).0))
                .ok()
                .and_then(|e| e.as_vehicle())
                .and_then(|v| v.door_open_ratio(Door::Trunk).ok())
                .unwrap_or(f32::NAN)
        };
        if since >= LOOKS_US[0] && t.half.is_none() {
            t.half = Some(look(&t.car));
        }
        if since < LOOKS_US[1] {
            return;
        }
        let end = look(&t.car);
        let line = format!(
            "vr handle: grab {}: the trunk is {:.2} open 0.5 s later and {end:.2} after {:.1} s (0 shut, 1 wide open): {}",
            t.n,
            t.half.unwrap_or(f32::NAN),
            since as f32 * 1.0e-6,
            if end > AJAR {
                "it opened"
            } else {
                "it did NOT open"
            }
        );
        self.opened = None;
        self.line(|| line);
    }

    /// What the game made of the last grab: once, 2 s later or as the character is in.
    fn follow(&mut self, g: &Game<'_>, now: u64) {
        let Some(t) = self.trying.as_mut() else {
            return;
        };
        let since = now.saturating_sub(t.at_us);
        let Ok(player) = g.player() else { return };
        let ped = player.entity().address();
        // SAFETY: the home thread; the live player.
        let gets_in = unsafe { pedask::task_active(ped, GETTING_IN) };
        if gets_in == Some(true) {
            t.began_us.get_or_insert(since);
        }
        let inside = player
            .vehicle()
            .ok()
            .flatten()
            .map(|v| v.entity().address());
        if since < TELL_US && inside.is_none() {
            return;
        }
        let moved = player.position().map_or(0.0, |p| (p - t.from).length());
        let line = format!(
            "vr handle: grab {}: getting in {}; {:.1} s later the character is {}, {moved:.1} m from where it stood",
            t.n,
            match t.began_us {
                Some(us) => format!("began {} ms after it", us / 1000),
                None => String::from("did NOT begin"),
            },
            since as f32 * 1.0e-6,
            match inside {
                Some(v) if v == t.ptr => "in that vehicle",
                Some(_) => "in ANOTHER vehicle",
                None if gets_in == Some(true) => "still on the way in",
                None => "not in a vehicle",
            }
        );
        self.trying = None;
        self.line(|| line);
    }

    /// A line for the handle that a hand is at, once for each `bit`.
    fn say(&mut self, bit: u32, line: impl FnOnce() -> String) {
        if self.said.1 & bit == 0 {
            self.said.1 |= bit;
            self.line(line);
        }
    }

    fn line(&mut self, line: impl FnOnce() -> String) {
        if self.lines < LINES {
            self.lines += 1;
            viper::log!("{}", line());
        }
    }
}

/// Where the bone of that name is, in the vehicle's axes.
///
/// # Safety
/// The home thread; the handlers of [`BONE`] and [`BONE_AT`], and a live vehicle.
unsafe fn place(bone: usize, bone_at: usize, ptr: usize, name: u32) -> Option<Vec3> {
    let h = grab::handle(ptr);
    let n = raw::invoke(bone, Args::new().handle(h).u32(name), 1).i32();
    // (0 is the vehicle itself, under 0 none.)
    if n <= 0 {
        return None;
    }
    let at = raw::invoke(bone_at, Args::new().handle(h).i32(n), 2).vec3();
    let (q, o) = grab::pose_of(ptr);
    let p = rotate(grab::conj(q), at - o);
    p.is_finite().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_words_are_read_and_kept() {
        for (word, v) in [("true", 1.0), ("\"all\"", 2.0), ("Off", 0.0), ("on", 1.0)] {
            assert_eq!(parse(word), Some(v));
            set(v);
            assert_eq!(value(), v);
        }
        assert_eq!(parse("maybe"), None);
        set(1.0);
    }

    #[test]
    fn the_ring_comes_before_the_reach_and_neither_flickers() {
        let mut z = Zone::Out;
        let mut at = |d: f32| {
            z = zone(d, z);
            z
        };
        assert_eq!(at(1.05), Zone::Out);
        assert_eq!(at(0.99), Zone::Ring);
        assert_eq!(at(1.05), Zone::Ring);
        assert_eq!(at(0.18), Zone::Ring);
        assert_eq!(at(0.15), Zone::Reach);
        assert_eq!(at(0.19), Zone::Reach);
        assert_eq!(at(0.21), Zone::Ring);
        assert_eq!(at(1.2), Zone::Out);
        assert_eq!(at(f32::NAN), Zone::Out);
    }

    #[test]
    fn a_door_is_not_offered_to_one_who_still_gets_out_of_it() {
        let s = |t: f32| (t * 1e6) as u64;
        // Never yet; on the way out for two seconds; then standing.
        assert!(!just_out([0, 0], s(1.0)));
        assert!(just_out([s(10.0), s(10.0)], s(10.0)));
        assert!(just_out([s(10.0), s(12.0)], s(12.1)));
        assert!(!just_out([s(10.0), s(12.0)], s(12.7)));
        // It never seems to end: no matter after a while.
        assert!(!just_out([s(10.0), s(19.0)], s(19.0)));
    }

    #[test]
    fn as_it_comes_only_an_open_empty_car_that_stands_is_offered() {
        // 1 not locked, 7 a locked one in the street (locked.rs).
        assert_eq!(refused(OPEN, Some(1), false, 0.0), None);
        assert!(refused(OPEN, Some(7), false, 0.0).is_some());
        assert!(refused(OPEN, Some(1), true, 0.0).is_some());
        assert!(refused(OPEN, None, false, 0.0).is_some());
        assert_eq!(refused(EVERY, Some(7), true, 0.0), None);
        for mode in [OPEN, EVERY] {
            assert!(refused(mode, Some(1), false, 3.0).is_some());
            assert!(refused(mode, Some(1), false, f32::NAN).is_some());
        }
    }

    #[test]
    fn a_trunk_is_pulled_up_or_back() {
        let from = Vec3::new(0.0, -2.3, 0.3);
        let to = |x, y, z| pulled(from, from + Vec3::new(x, y, z));
        assert_eq!(to(0.0, 0.0, 0.0), 0.0);
        // Down, ahead and to a side: nothing.
        assert_eq!(to(0.4, 0.3, -0.3), 0.0);
        assert!(to(0.0, 0.0, 0.16) > PULL_M && to(0.0, -0.16, 0.0) > PULL_M);
        assert!(to(0.0, -0.12, 0.12) > PULL_M && to(0.0, -0.08, 0.08) < PULL_M);
    }

    #[test]
    fn a_trunks_handle_is_at_the_back_whatever_lid_it_has() {
        let (lo, hi) = (Vec3::new(-0.95, -2.4, -0.6), Vec3::new(0.95, 2.4, 0.9));
        let at = |y, z| trunk_handle(Some(Vec3::new(0.0, y, z)), (lo, hi));
        // A lid, a hatch hinged at the roof, a pickup's tailgate, and no bone.
        let all = [
            at(-1.4, 0.45),
            at(-1.6, 0.85),
            at(-2.3, -0.1),
            trunk_handle(None, (lo, hi)),
        ];
        for p in all {
            assert!(sane_trunk(p) && p.y < -2.2, "{p:?}");
            assert!((0.1..0.5).contains(&p.z), "{p:?}");
        }
        // No trunk's: a side, the front, what is not a number.
        assert!(!sane_trunk(Vec3::new(-1.0, -2.0, 0.3)));
        assert!(!sane_trunk(Vec3::new(0.0, 2.2, 0.3)));
        assert!(!sane_trunk(Vec3::new(0.0, f32::NAN, 0.3)));
    }

    #[test]
    fn a_handle_is_at_a_cars_side() {
        assert!(sane(Vec3::new(-0.95, 0.1, 0.25)) && sane(Vec3::new(0.95, 0.1, 0.25)));
        // The vehicle's middle, a place in the world, none.
        assert!(!sane(Vec3::new(0.0, 0.0, 0.0)));
        assert!(!sane(Vec3::new(812.0, -140.0, 20.0)));
        assert!(!sane(Vec3::new(f32::NAN, 0.0, 0.0)));
        // From a front door's hinges it is further back.
        assert!(sane(Vec3::new(-0.9, 0.9, 0.1) + FROM_HINGE));
    }
}
