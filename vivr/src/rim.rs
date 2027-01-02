//! (`veh_hands_hold`) The hands on the steering wheel held by this mod.
//!
//! With `arms_in_vehicle` a hand on the wheel was the game's own arm, and the game moves that arm
//! when it likes: along the rim, to the lap, off it while steering (run 43: "left one is twitching
//! right now"); blocking its idle gestures did not end it. And with the trunk leaned back
//! (`veh_trunk_back`) the right hand was this mod's already, held still where it was when the lean
//! began (body.rs `wheel_hand`): "right one stays awkwardly fixed while steering".
//!
//! Nothing of the vehicle's wheel is readable by this mod: neither its place nor its angle. So:
//! - The grip is the game's own, seen once: both its hands still on the rim with nothing steering
//!   ([`Learn`]); each hand's place and turn (the ped's axes) and its fingers (fingers.rs). It is
//!   kept for the vehicle's model while the game runs.
//! - The wheel is taken to be a car's: measured in the pictures of 1-1-2027 (the depth of 13 points
//!   of the rim): radius 0.172 m, leaning 22 degrees from upright, the wrists 0.18 m
//!   from its axis and 5 cm nearer the driver. Its middle then follows from the two wrists ([`wheel_of`]).
//!   Run 45's van, measured the same way, has the same wheel (0.18 m to the rim's outer edge); its
//!   driver's hands are at a quarter to three, 0.35 m apart, not at ten to two. Hands further apart
//!   than the circle allows mean a bigger one: it grows with them, to [`HANDS_MOST_M`].
//! - Its angle is made from the steering and the speed, smoothed ([`Turn`], [`full_deg`]). It is
//!   NOT the drawn wheel's: a difference shows as the hand sliding along the rim, never off it.
//!
//! The hook says what is wanted ([`tell`]); the pose calls learn and hold (pose.rs). Not told for
//! [`FRESH_US`], the arms are the game's again.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::math::Vec3;

use crate::fingers::axis_turn;
use crate::head::{qmul, rotate, Xform};
use crate::pose::Seq;

/// The circle the wrists go round on (m), and how far the wheel leans from upright (degrees).
pub const RIM_M: f32 = 0.18;
/// Wrists further apart than this (m) are not both on a wheel: one is on the door or the lever.
/// (The game's grips: 0.28 to 0.35.)
const HANDS_MOST_M: f32 = 0.37;
/// The circle is at least this much wider than the wrists are apart: its middle stays below them.
const RIM_OVER: f32 = 1.03;
const TILT_DEG: f32 = 22.0;
/// The wheel's turn at full steering (degrees) standing and slowly; at [`HALF_MPS`] half of it.
/// (Run 43: the game's own left hand went 0.35 m along the rim at 10 m/s with the stick full over,
/// 0.14 m at 32 m/s.)
const FULL_DEG: f32 = 100.0;
const HALF_MPS: f32 = 32.0;
/// The turn follows the steering as a spring of this rate (1/s) that never overshoots.
const TURN_RATE: f32 = 12.0;
/// How far round a hand goes with the wheel (degrees) before it lets the rim slide through it:
/// over the top, across the body, and down its own side.
const OVER_DEG: f32 = 50.0;
const DOWN_DEG: f32 = 75.0;
/// A hand comes to the wheel and leaves it in this long (us).
pub const FADE_US: u64 = 200_000;
/// What the hook said counts this long (us).
const FRESH_US: u64 = 250_000;
/// The game's hands still within this (m) for this long (us) are its grip.
const STILL_M: f32 = 0.012;
const STILL_US: u64 = 400_000;
/// One wrist higher than the other by more than this (m) is a grip too, up to the most, but only
/// when they stay so much longer: a hand on its way along the rim is not one.
const UNEVEN_M: f32 = 0.06;
const UNEVEN_MOST_M: f32 = 0.20;
const UNEVEN_STILL_US: u64 = 1_500_000;
/// A crash or a big hit: the vehicle's velocity changes by this much (m/s) within [`JOLT_US`]
/// (the hardest braking: 1 m/s). The hands are the game's until it has been calm this long (us).
const JOLT_MPS: f32 = 3.0;
const JOLT_US: u64 = 100_000;
const CALM_US: u64 = 1_000_000;

fn unit(v: Vec3) -> Option<Vec3> {
    let n = v.length();
    (n.is_finite() && n > 1.0e-4).then(|| v * (1.0 / n))
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

/// The steering wheel: its middle, and the way out of it to the driver (the ped's axes).
#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub middle: Vec3,
    pub out: Vec3,
}

/// The wheel the two wrists are on, if they can be on one: beside each other, in the plane of a
/// car's wheel, no further apart than [`HANDS_MOST_M`]; seen from the eyes before the chest, not on the
/// lap, the door or the gear lever. One may be lower than the other (run 44, a car driven with the
/// hands at about 8 and 1 o'clock: (-0.21, 0.33, -0.26) and (0.05, 0.38, -0.10) from the eyes).
/// Up to 8 cm over the eyes counts: run 45's view sat too low for a while, the hands were a grip.
pub fn wheel_of(l: Vec3, r: Vec3, eyes: Vec3) -> Option<Wheel> {
    let (d, mid) = (r - l, (l + r) * 0.5);
    let from = mid - eyes;
    let (s, c) = (
        libm::sinf(TILT_DEG.to_radians()),
        libm::cosf(TILT_DEG.to_radians()),
    );
    let fits = (0.16..HANDS_MOST_M).contains(&d.x)
        && (d.y * c - d.z * s).abs() < 0.06
        && d.z.abs() < UNEVEN_MOST_M
        && d.length() < HANDS_MOST_M
        && from.x.abs() < 0.10
        && (0.18..0.62).contains(&from.y)
        && (-0.42..0.08).contains(&from.z);
    if !fits {
        return None;
    }
    let side = unit(d)?;
    // Up along the wheel: its top is further from the driver.
    let up = Vec3::new(0.0, s, c);
    let up = unit(up - side * up.dot(side))?;
    let half = d.length() * 0.5;
    let rim = RIM_M.max(half * RIM_OVER);
    let down = libm::sqrtf((rim * rim - half * half).max(0.0));
    Some(Wheel {
        middle: mid - up * down,
        out: cross(side, up),
    })
}

/// A hand on the wheel turned by `deg` (clockwise as the driver sees it).
pub fn placed(w: &Wheel, x: Xform, deg: f32) -> Xform {
    let q = axis_turn(w.out, -deg);
    Xform {
        q: qmul(q, x.q),
        t: w.middle + rotate(q, x.t - w.middle),
    }
}

/// How far round hand `k` (0 left, 1 right) goes for the wheel's `deg`: with it at first, then
/// less and less, never past its end (the rim slides through the hand).
pub fn travel(k: usize, deg: f32) -> f32 {
    // Clockwise the left hand goes over the top, the other way the right one does.
    let end = if (k == 0) == (deg > 0.0) {
        OVER_DEG
    } else {
        DOWN_DEG
    };
    end * libm::tanhf(deg / end)
}

/// The wheel's turn at full steering (degrees) at this speed (m/s).
pub fn full_deg(speed: f32) -> f32 {
    let v = if speed.is_finite() { speed } else { 0.0 } / HALF_MPS;
    FULL_DEG / (1.0 + v * v)
}

/// The wheel's turn (degrees, clockwise), following what the steering asks.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub deg: f32,
    vel: f32,
    last_us: u64,
}

impl Turn {
    pub const NEW: Turn = Turn {
        deg: 0.0,
        vel: 0.0,
        last_us: 0,
    };

    /// One call: the stick (-1 to 1, right positive) and the speed (m/s).
    pub fn step(&mut self, now_us: u64, stick: f32, speed: f32) -> f32 {
        let stick = if stick.is_finite() {
            stick.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let to = stick * full_deg(speed);
        let gap = now_us.saturating_sub(self.last_us);
        if self.last_us == 0 || gap > 1_000_000 {
            (self.deg, self.vel) = (to, 0.0);
        } else {
            let dt = gap as f32 / 1e6;
            let (off, e) = (self.deg - to, libm::expf(-TURN_RATE * dt));
            let push = (self.vel + off * TURN_RATE) * dt;
            self.vel = (self.vel - push * TURN_RATE) * e;
            self.deg = to + (off + push) * e;
        }
        self.last_us = now_us.max(1);
        self.deg
    }
}

/// Crashes and big hits, from the vehicle's velocity.
#[derive(Clone, Copy, Debug)]
pub struct Jolts {
    from: Option<(u64, Vec3)>,
    hit_us: u64,
    /// The last one's change (m/s), for the log.
    pub by: f32,
}

impl Jolts {
    pub const NEW: Jolts = Jolts {
        from: None,
        hit_us: 0,
        by: 0.0,
    };

    /// One call with the velocity (m/s, world): whether it is calm.
    pub fn step(&mut self, now_us: u64, v: Option<Vec3>) -> bool {
        match (self.from, v.filter(|v| v.is_finite())) {
            (Some((at, was)), Some(v)) if now_us.saturating_sub(at) <= 2 * JOLT_US => {
                let by = (v - was).length();
                if by >= JOLT_MPS {
                    self.by = by;
                    self.hit_us = now_us.max(1);
                    self.from = Some((now_us, v));
                } else if now_us.saturating_sub(at) >= JOLT_US {
                    self.from = Some((now_us, v));
                }
            }
            (_, v) => self.from = v.map(|v| (now_us, v)),
        }
        self.hit_us == 0 || now_us.saturating_sub(self.hit_us) >= CALM_US
    }
}

/// The game's own hands on their way to being its grip: still, both, for [`STILL_US`].
#[derive(Clone, Copy, Debug)]
pub struct Learn {
    at: [Vec3; 2],
    since: u64,
    last_us: u64,
}

impl Learn {
    pub const NEW: Learn = Learn {
        at: [Vec3::new(0.0, 0.0, 0.0); 2],
        since: 0,
        last_us: 0,
    };

    /// One pose with both hands the game's and nothing steering: whether it is the grip.
    pub fn step(&mut self, now_us: u64, hands: [Vec3; 2], eyes: Vec3) -> Option<Wheel> {
        let gap = now_us.saturating_sub(self.last_us) > FRESH_US;
        self.last_us = now_us.max(1);
        let wheel = wheel_of(hands[0], hands[1], eyes);
        let moved = (0..2).any(|k| (hands[k] - self.at[k]).length() > STILL_M);
        if self.since == 0 || gap || moved || wheel.is_none() {
            self.at = hands;
            self.since = now_us.max(1);
            return None;
        }
        let least = if (hands[1].z - hands[0].z).abs() < UNEVEN_M {
            STILL_US
        } else {
            UNEVEN_STILL_US
        };
        wheel.filter(|_| now_us.saturating_sub(self.since) >= least)
    }
}

// ---- What the hook tells the pose calls, and back ----

/// What the hook wants of the hands at the wheel.
#[derive(Clone, Copy)]
pub struct Told {
    pub time_us: u64,
    /// The vehicle's model (ride.rs `model`).
    pub model: usize,
    /// Each hand is this mod's to hold (once the grip is known).
    pub hold: [u32; 2],
    /// Nothing steers, the character sits: the game's hands may be learnt.
    pub learn: u32,
    /// A weapon is out (the left hand's): the right one may be held as it is with a gun.
    pub armed: u32,
    /// The wheel's turn (degrees, clockwise) and the eye point (the ped's axes).
    pub deg: f32,
    pub eyes: [f32; 3],
}

const NOT_TOLD: Told = Told {
    time_us: 0,
    model: 0,
    hold: [0; 2],
    learn: 0,
    armed: 0,
    deg: 0.0,
    eyes: [0.0; 3],
};
static TOLD: Seq<Told> = Seq::new(NOT_TOLD);

pub fn tell(t: Told) {
    TOLD.write(t);
}

/// What the hook said, while it is fresh: the hands at the wheel are this module's matter.
pub fn told(now_us: u64) -> Option<Told> {
    TOLD.read()
        .filter(|t| t.time_us != 0 && now_us.saturating_sub(t.time_us) < FRESH_US)
}

/// The grips kept: one for each of the last models ridden.
pub const SLOTS: usize = 6;

#[derive(Clone, Copy)]
struct Slot {
    /// The model and the character's skeleton they are of (0: free).
    model: usize,
    skel: usize,
    hands: [[f32; 7]; 2],
    middle: [f32; 3],
    out: [f32; 3],
}

static KEPT: [Seq<Slot>; SLOTS] = [const {
    Seq::new(Slot {
        model: 0,
        skel: 0,
        hands: [[0.0; 7]; 2],
        middle: [0.0; 3],
        out: [0.0; 3],
    })
}; SLOTS];
static NEXT: AtomicU32 = AtomicU32::new(0);
static LEARN: Seq<Learn> = Seq::new(Learn::NEW);
/// The player's skeleton as last posed at a wheel (0: none yet).
static SKEL: AtomicUsize = AtomicUsize::new(0);
/// For the log: how many grips were learnt, and when each hand was last held (us).
static LEARNT: AtomicU32 = AtomicU32::new(0);
static HELD_US: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// For the log: how far (mm) a held wrist stayed from its place on the rim at most.
static SHORT_MM: AtomicU32 = AtomicU32::new(0);

fn find(model: usize, skel: usize) -> Option<(usize, Slot)> {
    KEPT.iter().enumerate().find_map(|(i, s)| {
        s.read()
            .filter(|s| s.model == model && s.skel == skel && model != 0 && skel != 0)
            .map(|s| (i, s))
    })
}

/// Whether the grip on this model's wheel is learnt, from the skeleton the player has now (another
/// one, after a respawn or a change of character, has its own to learn: [`hold`] asks for it).
pub fn known(model: usize) -> bool {
    find(model, SKEL.load(Ordering::Relaxed)).is_some()
}

/// The middle of this model's wheel (the character's axes), once its grip is learnt.
pub fn middle(model: usize) -> Option<Vec3> {
    let (_, slot) = find(model, SKEL.load(Ordering::Relaxed))?;
    let [x, y, z] = slot.middle;
    Some(Vec3::new(x, y, z))
}

/// A pose of the player's skeleton with both hands the game's: their bones now. `fingers` keeps
/// the fingers of both for a place ([`SLOTS`]), and says whether it could.
pub fn look(t: &Told, skel: usize, hands: [Xform; 2], fingers: impl FnOnce(usize) -> bool) {
    SKEL.store(skel, Ordering::Relaxed);
    if t.learn == 0 || t.model == 0 || skel == 0 || find(t.model, skel).is_some() {
        return;
    }
    let Some(mut l) = LEARN.read() else { return };
    let eyes = Vec3::new(t.eyes[0], t.eyes[1], t.eyes[2]);
    let sane = hands.iter().all(|x| x.q.iter().all(|v| v.is_finite()));
    let wheel = l.step(t.time_us, hands.map(|x| x.t), eyes).filter(|_| sane);
    LEARN.write(l);
    let Some(w) = wheel else { return };
    let i = NEXT.load(Ordering::Relaxed) as usize % SLOTS;
    if !fingers(i) {
        return;
    }
    NEXT.store((i + 1) as u32, Ordering::Relaxed);
    KEPT[i].write(Slot {
        model: t.model,
        skel,
        hands: hands.map(|x| [x.q[0], x.q[1], x.q[2], x.q[3], x.t.x, x.t.y, x.t.z]),
        middle: [w.middle.x, w.middle.y, w.middle.z],
        out: [w.out.x, w.out.y, w.out.z],
    });
    LEARNT.fetch_add(1, Ordering::Relaxed);
}

/// Where the two hands go in this pose (`None`: that one is not held), and the place of their
/// fingers ([`SLOTS`]).
pub fn hold(t: &Told, skel: usize) -> Option<([Option<Xform>; 2], usize)> {
    SKEL.store(skel, Ordering::Relaxed);
    if t.hold == [0; 2] || !t.deg.is_finite() {
        return None;
    }
    let (i, s) = find(t.model, skel)?;
    let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
    let w = Wheel {
        middle: v(s.middle),
        out: v(s.out),
    };
    let at = [0, 1].map(|k: usize| {
        (t.hold[k] != 0).then(|| {
            let h = s.hands[k];
            HELD_US[k].store(t.time_us, Ordering::Relaxed);
            let x = Xform {
                q: [h[0], h[1], h[2], h[3]],
                t: Vec3::new(h[4], h[5], h[6]),
            };
            placed(&w, x, travel(k, t.deg))
        })
    });
    Some((at, i))
}

/// For the log: a held wrist is this far (m) from where it should be (the arm is too short).
pub fn short(m: f32) {
    if m.is_finite() {
        SHORT_MM.fetch_max((m.clamp(0.0, 10.0) * 1000.0) as u32, Ordering::Relaxed);
    }
}

/// Which hands are held now.
pub fn held(now_us: u64) -> [bool; 2] {
    [0, 1].map(|k: usize| {
        let t = HELD_US[k].load(Ordering::Relaxed);
        t != 0 && now_us.saturating_sub(t) < FRESH_US
    })
}

// ---- The hook's side ----

/// What the hook sees on one call in a vehicle.
#[derive(Clone, Copy)]
pub struct Seen {
    pub now_us: u64,
    pub veh: usize,
    pub model: usize,
    /// The player drives something with doors that is no aircraft and no bike.
    pub drives: bool,
    /// Each hand was let go with its grip.
    pub free: [bool; 2],
    pub armed: bool,
    /// The phone is out (the right hand's).
    pub phone: bool,
    /// The character sits at the wheel: not getting in, not at the wires, the engine on.
    pub sits: bool,
    /// Its body went away from its seat (thrown by a hit, or ducking).
    pub thrown: bool,
    /// The button for getting out is down.
    pub leaves: bool,
    /// The seat and the view have come to rest: the game's hands may be learnt.
    pub rests: bool,
    pub stick: f32,
    pub velocity: Option<Vec3>,
    pub eyes: Vec3,
    /// The game's own hands as last seen (the ped's axes), for the log.
    pub own: [Vec3; 2],
}

/// After the button for getting out the hands are the game's this long (us).
const LEAVE_US: u64 = 3_000_000;
/// No grip known after this long (us) of sitting there is told once in a ride.
const MISSING_US: u64 = 10_000_000;
/// The stick this far over for this long (us) is told, so many times in a ride.
const FULL_STICK: f32 = 0.9;
const FULL_US: u64 = 700_000;
const FULL_LINES: u8 = 4;
/// Lines of this kind in a session.
const LINES: u32 = 120;

/// Why a hand on the wheel is not held.
const WHY: [&str; 6] = [
    "nothing keeps them",
    "a crash or a big hit",
    "the body was thrown or ducks",
    "the button for getting out",
    "the character does not sit as it drives",
    "the game's grip on this wheel is not learnt yet",
];

/// The hook's side: what it tells the pose calls, and what the log is told.
pub struct Hook {
    turn: Turn,
    jolts: Jolts,
    veh: usize,
    wheels: bool,
    off_until: u64,
    off_why: u8,
    /// For the log: the hands held, why not, since when the grip is missing (0: told, or known),
    /// since when the stick is full over, and the lines left.
    was: ([bool; 2], u8),
    missing_us: u64,
    learnt: u32,
    full_us: u64,
    full_lines: u8,
    lines: u32,
}

impl Hook {
    pub const NEW: Hook = Hook {
        turn: Turn::NEW,
        jolts: Jolts::NEW,
        veh: 0,
        wheels: false,
        off_until: 0,
        off_why: 0,
        was: ([false; 2], 0),
        missing_us: 0,
        learnt: 0,
        full_us: 0,
        full_lines: 0,
        lines: 0,
    };

    /// This vehicle has no steering wheel to be learnt: a boat.
    pub fn no_wheel(&self, veh: usize) -> bool {
        self.veh == veh && !self.wheels
    }

    /// What the pose calls are to be told now. `wheels`: how many the vehicle has (asked once for
    /// each: a boat has none).
    fn decide(&mut self, s: &Seen, wheels: impl FnOnce() -> i32) -> (Told, u8) {
        if s.veh != self.veh {
            *self = Hook {
                veh: s.veh,
                learnt: self.learnt,
                lines: self.lines,
                ..Hook::NEW
            };
            self.wheels = s.veh != 0 && wheels() >= 3;
        }
        let calm = self.jolts.step(s.now_us, s.velocity);
        let speed = s.velocity.map_or(0.0, |v| v.length());
        let deg = self.turn.step(s.now_us, s.stick, speed);
        if !s.drives || !self.wheels {
            return (NOT_TOLD, 0);
        }
        let off = [(s.leaves, 3, LEAVE_US), (s.thrown, 2, CALM_US)];
        for (_, why, us) in off.iter().filter(|o| o.0) {
            (self.off_until, self.off_why) = (self.off_until.max(s.now_us + us), *why);
        }
        let why = if s.now_us < self.off_until {
            self.off_why
        } else if !calm {
            1
        } else if !s.sits {
            4
        } else {
            0
        };
        let ok = why == 0;
        let hold = [ok && !s.free[0] && !s.armed, ok && !s.free[1] && !s.phone];
        let quiet = s.stick.abs() < 0.05 && deg.abs() < 2.0;
        let learn = ok && !s.armed && !s.phone && s.free == [false; 2] && s.rests && quiet;
        let told = Told {
            time_us: s.now_us,
            model: s.model,
            hold: hold.map(u32::from),
            learn: u32::from(learn),
            armed: u32::from(s.armed),
            deg,
            eyes: [s.eyes.x, s.eyes.y, s.eyes.z],
        };
        (told, why)
    }

    /// One hook call in a vehicle; a line for the log when something changed.
    pub fn step(&mut self, s: &Seen, wheels: impl FnOnce() -> i32) -> Option<String> {
        let (told, why) = self.decide(s, wheels);
        tell(told);
        if told.time_us == 0 || self.lines >= LINES {
            return None;
        }
        let at = |v: Vec3| format!("({:.2}, {:.2}, {:.2})", v.x, v.y, v.z);
        let learnt = LEARNT.load(Ordering::Relaxed);
        if learnt != self.learnt {
            self.learnt = learnt;
            let k = KEPT
                .iter()
                .filter_map(|k| k.read())
                .find(|k| k.model == s.model)?;
            let hand = |k: [f32; 7]| at(Vec3::new(k[4], k[5], k[6]) - s.eyes);
            let middle = Vec3::new(k.middle[0], k.middle[1], k.middle[2]) - s.eyes;
            self.lines += 1;
            return Some(format!(
                "veh_hands_hold: the game's grip on this model's wheel is learnt: the left hand at {}, the right at {} from the eyes, the wheel's middle taken at {}",
                hand(k.hands[0]), hand(k.hands[1]), at(middle)
            ));
        }
        let held = held(s.now_us);
        let wanted = told.hold != [0; 2];
        if self.missing_us == u64::MAX {
            // (Told in this ride.)
        } else if self.missing_us == 0 || !wanted || held != [false; 2] {
            self.missing_us = s.now_us;
        } else if s.now_us.saturating_sub(self.missing_us) > MISSING_US {
            self.missing_us = u64::MAX;
            self.lines += 1;
            return Some(format!(
                "veh_hands_hold: {} after 10 s: the game's own hands at {} and {} from the eyes (stick {:.2}): the arms stay the game's",
                WHY[5], at(s.own[0] - s.eyes), at(s.own[1] - s.eyes), s.stick
            ));
        }
        if (held, why) != self.was {
            self.was = (held, why);
            self.lines += 1;
            let word = |k: usize| match (held[k], s.free[k]) {
                (true, _) => "held on the wheel by the mod",
                (_, true) => "free",
                _ => "the game's",
            };
            return Some(format!(
                "veh_hands_hold: the left hand is {}, the right one {} ({}; the last hit {:.1} m/s; a held wrist was {} mm from its place at most)",
                word(0),
                word(1),
                WHY[usize::from(why).min(4)],
                self.jolts.by,
                SHORT_MM.swap(0, Ordering::Relaxed)
            ));
        }
        if s.stick.abs() < FULL_STICK || held == [false; 2] {
            self.full_us = 0;
        } else if self.full_us == 0 {
            self.full_us = s.now_us;
        } else if self.full_us != u64::MAX
            && self.full_lines < FULL_LINES
            && s.now_us.saturating_sub(self.full_us) > FULL_US
        {
            self.full_us = u64::MAX;
            self.full_lines += 1;
            self.lines += 1;
            return Some(format!(
                "veh_hands_hold: the stick at {:.2}, {:.1} m/s: the wheel is taken to be turned {:.0} deg (the drawn one's spokes tell the real turn), the left hand went {:.0} deg with it, the right one {:.0}",
                s.stick,
                s.velocity.map_or(0.0, |v| v.length()),
                told.deg,
                travel(0, told.deg),
                travel(1, told.deg)
            ));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYES: Vec3 = Vec3::new(0.0, -0.11, 0.53);
    // Run 43's car, parked: the game's wrists from the eyes.
    const L: Vec3 = Vec3::new(-0.13, 0.34, -0.09);
    const R: Vec3 = Vec3::new(0.15, 0.36, -0.10);

    fn car() -> (Wheel, [Xform; 2]) {
        let hands = [L, R].map(|t| Xform {
            q: [0.0, 0.0, 0.0, 1.0],
            t: EYES + t,
        });
        (wheel_of(hands[0].t, hands[1].t, EYES).unwrap(), hands)
    }

    #[test]
    fn the_wheel_is_under_and_between_the_hands() {
        let (w, hands) = car();
        let m = w.middle - EYES;
        // (The pictures have the rim's middle 0.125 m under the wrists there.)
        assert!(m.x.abs() < 0.03 && (-0.24..-0.16).contains(&m.z), "{m:?}");
        // It faces the driver, leaning back.
        assert!(w.out.y < -0.9 && w.out.z > 0.3 && (w.out.length() - 1.0).abs() < 1e-4);
        for h in hands {
            assert!(((h.t - w.middle).length() - RIM_M).abs() < 1e-3);
        }
        // Places run 43 had that are no grip: one hand over the top, one by the lap, one away.
        for l in [
            Vec3::new(0.0, 0.36, -0.07),
            Vec3::new(0.18, 0.31, 0.01),
            Vec3::new(-0.31, 0.02, -0.14),
            Vec3::new(-0.43, 0.10, -0.26),
        ] {
            assert!(wheel_of(EYES + l, EYES + R, EYES).is_none(), "{l:?}");
        }
        let low = Vec3::new(0.0, 0.0, -0.45);
        assert!(wheel_of(EYES + L + low, EYES + R + low, EYES).is_none());
        assert!(wheel_of(Vec3::new(f32::NAN, 0.0, 0.0), EYES + R, EYES).is_none());
    }

    #[test]
    fn the_hands_go_round_with_the_wheel() {
        let (w, [l, r]) = car();
        let same = placed(&w, l, 0.0);
        assert!((same.t - l.t).length() < 1e-5);
        // To the right: the left hand up and over, the right one down; both stay on the rim.
        let (a, b) = (placed(&w, l, 40.0), placed(&w, r, 40.0));
        assert!(a.t.x > l.t.x + 0.05 && a.t.z > l.t.z, "{a:?}");
        assert!(b.t.z < r.t.z - 0.05, "{b:?}");
        for x in [a, b] {
            assert!(((x.t - w.middle).length() - RIM_M).abs() < 1e-3);
            assert!((x.t - w.middle).dot(w.out).abs() < 1e-3);
        }
        // And each turned with it, in its own plane.
        let way = rotate(a.q, w.out);
        assert!((way - w.out).length() < 1e-4);
        assert!((a.q[3] - libm::cosf(20f32.to_radians())).abs() < 1e-4);
    }

    #[test]
    fn a_hand_slides_rather_than_twists() {
        for k in 0..2 {
            let (mut was, mut deg) = (travel(k, -200.0), -200.0);
            while deg < 200.0 {
                deg += 1.0;
                let now = travel(k, deg);
                // Never back, never faster than the wheel, never past its end.
                assert!(now >= was && now - was <= 1.001, "{k} {deg}");
                assert!(now.abs() <= DOWN_DEG);
                was = now;
            }
            assert!((travel(k, 10.0) - 10.0).abs() < 0.3 && travel(k, 0.0) == 0.0);
        }
        assert!(travel(0, 200.0) <= OVER_DEG && travel(1, -200.0) >= -OVER_DEG);
        assert!(travel(1, 200.0) > 70.0 && travel(0, -200.0) < -70.0);
    }

    #[test]
    fn the_turn_follows_the_steering_without_jumps_or_overshoot() {
        let (mut t, mut now) = (Turn::NEW, 1_000_000u64);
        assert_eq!(t.step(now, 0.0, 5.0), 0.0);
        let (full, mut was, mut most) = (full_deg(5.0), 0.0, 0.0f32);
        for _ in 0..40 {
            now += 33_000;
            let d = t.step(now, 1.0, 5.0);
            assert!(d >= was && d <= full + 0.01, "{d}");
            most = most.max(d - was);
            was = d;
        }
        assert!((was - full).abs() < 0.5 && most < 35.0, "{was} {most}");
        // Faster, the same stick turns it less; nothing odd comes of what is not read.
        assert!(full_deg(32.0) < 51.0 && full_deg(0.0) == FULL_DEG);
        assert!(t.step(now + 33_000, f32::NAN, f32::NAN).is_finite());
    }

    #[test]
    fn a_crash_gives_the_hands_to_the_game_for_a_second() {
        let (mut j, mut now) = (Jolts::NEW, 1_000_000u64);
        let v = |y: f32| Some(Vec3::new(0.0, y, 0.0));
        // Braking hard (10 m/s2) is none.
        let mut y = 30.0;
        for _ in 0..60 {
            now += 33_000;
            y -= 0.33;
            assert!(j.step(now, v(y)));
        }
        // Into a wall, over three frames.
        for d in [1.5, 2.0, 2.0] {
            now += 33_000;
            y -= d;
            j.step(now, v(y));
        }
        let mut calm_after = 0;
        while !j.step(now, v(y)) {
            now += 33_000;
            calm_after += 33_000;
        }
        assert!((900_000..=1_100_000).contains(&calm_after), "{calm_after}");
        // Calls that stopped for a while (another place): no crash.
        now += 2_000_000;
        assert!(j.step(now, v(40.0)));
    }

    #[test]
    fn the_grip_is_learnt_from_hands_that_stay() {
        let (_, hands) = car();
        let at = hands.map(|h| h.t);
        let (mut l, mut now) = (Learn::NEW, 1_000_000u64);
        let mut steps = 0;
        while l.step(now, at, EYES).is_none() {
            now += 33_000;
            steps += 1;
            assert!(steps < 20);
        }
        assert!(steps >= 12);
        // One that slides along the rim is not still.
        let mut l = Learn::NEW;
        for i in 0..60 {
            now += 33_000;
            let slide = Vec3::new(0.002 * (i % 30) as f32, 0.0, 0.0);
            assert!(l.step(now, [at[0] + slide, at[1]], EYES).is_none() || i % 30 < 7);
        }
    }

    #[test]
    fn who_has_the_hands() {
        let seen = |now_us: u64| Seen {
            now_us,
            veh: 0x10,
            model: 0x20,
            drives: true,
            free: [false; 2],
            armed: false,
            phone: false,
            sits: true,
            thrown: false,
            leaves: false,
            rests: true,
            stick: 0.0,
            velocity: Some(Vec3::new(0.0, 10.0, 0.0)),
            eyes: EYES,
            own: [EYES; 2],
        };
        let (mut h, mut now) = (Hook::NEW, 1_000_000u64);
        let mut go = |h: &mut Hook, f: &dyn Fn(Seen) -> Seen| {
            now += 33_000;
            h.decide(&f(seen(now)), || 4)
        };
        let (t, why) = go(&mut h, &|s| s);
        assert!(t.hold == [1, 1] && t.learn == 1 && why == 0);
        // Each hand by its own grip; the gun is the left one's, the phone the right one's.
        let free = |s: Seen| Seen {
            free: [true, false],
            ..s
        };
        assert_eq!(go(&mut h, &free).0.hold, [0, 1]);
        assert_eq!(go(&mut h, &|s| Seen { armed: true, ..s }).0.hold, [0, 1]);
        assert_eq!(go(&mut h, &|s| Seen { phone: true, ..s }).0.hold, [1, 0]);
        // Steering: held, but nothing is learnt.
        let (t, _) = go(&mut h, &|s| Seen { stick: 0.8, ..s });
        assert!(t.hold == [1, 1] && t.learn == 0);
        // Thrown about: the game's, though told, and back a second after.
        let (t, why) = go(&mut h, &|s| Seen { thrown: true, ..s });
        assert!(t.hold == [0, 0] && t.time_us != 0 && why == 2);
        let mut calls = 0;
        while go(&mut h, &|s| s).0.hold == [0, 0] {
            calls += 1;
        }
        assert!((29..=31).contains(&calls), "{calls}");
        // A wall: 10 m/s gone at once.
        let hit = |s: Seen| Seen {
            velocity: Some(Vec3::new(0.0, 0.0, 0.0)),
            ..s
        };
        assert_eq!(go(&mut h, &hit).1, 1);
        // Getting out, and not sitting.
        assert_eq!(go(&mut h, &|s| Seen { leaves: true, ..s }).1, 3);
        let mut h = Hook::NEW;
        assert_eq!(go(&mut h, &|s| Seen { sits: false, ..s }).1, 4);
        // A boat, or a passenger: nothing is told, all as it was.
        let mut h = Hook::NEW;
        assert_eq!(h.decide(&seen(9_000_000), || 0).0.time_us, 0);
        let mut h = Hook::NEW;
        let rides = Seen {
            drives: false,
            ..seen(9_000_000)
        };
        assert_eq!(h.decide(&rides, || 4).0.time_us, 0);
    }

    #[test]
    fn what_was_learnt_is_held_for_that_model_and_skeleton() {
        let (_, hands) = car();
        let told = |time_us: u64| Told {
            time_us,
            model: 0x77,
            hold: [1, 0],
            learn: 1,
            armed: 0,
            deg: 30.0,
            eyes: [EYES.x, EYES.y, EYES.z],
        };
        let mut now = 5_000_000u64;
        assert!(hold(&told(now), 0x99).is_none());
        for _ in 0..20 {
            now += 33_000;
            look(&told(now), 0x99, hands, |_| true);
        }
        let (at, slot) = hold(&told(now), 0x99).unwrap();
        assert!(slot < SLOTS && at[1].is_none());
        let want = placed(
            &wheel_of(hands[0].t, hands[1].t, EYES).unwrap(),
            hands[0],
            travel(0, 30.0),
        );
        assert!((at[0].unwrap().t - want.t).length() < 1e-4);
        assert!(known(0x77));
        assert!(hold(&told(now), 0x98).is_none());
        // Another body (a respawn, the other character): its hands have yet to be learnt.
        assert!(!known(0x77));
        assert_eq!(held(now), [true, false]);
        assert!(!held(now + 1_000_000)[0]);
    }

    /// The game's hands as runs 43 to 45 had them, from the eyes: every grip is one, and its wheel
    /// is a wheel's size, below and between the hands, in the plane they are in.
    #[test]
    fn the_rim_follows_the_hands_of_the_runs() {
        let at = |l: [f32; 3], r: [f32; 3]| [l, r].map(|p| EYES + Vec3::new(p[0], p[1], p[2]));
        for (l, r) in [
            ([-0.13, 0.34, -0.09], [0.15, 0.36, -0.10]),
            ([-0.18, 0.27, -0.15], [0.12, 0.27, -0.14]),
            // Run 45, all refused before: 0.33 to 0.35 m apart, once with the view too low.
            ([-0.17, 0.25, -0.09], [0.16, 0.25, -0.11]),
            ([-0.16, 0.20, 0.05], [0.19, 0.21, 0.06]),
            ([-0.20, 0.34, -0.09], [0.15, 0.34, -0.07]),
            ([-0.21, 0.34, -0.11], [0.13, 0.35, -0.08]),
        ] {
            let hands = at(l, r);
            let w = wheel_of(hands[0], hands[1], EYES).expect("a grip");
            let (a, b) = ((hands[0] - w.middle), (hands[1] - w.middle));
            assert!((a.length() - b.length()).abs() < 1e-3);
            assert!(
                (0.1799..0.191).contains(&a.length()),
                "{l:?} {}",
                a.length()
            );
            assert!(a.dot(w.out).abs() < 0.01 && b.dot(w.out).abs() < 0.01);
            let below = (hands[0].z + hands[1].z) * 0.5 - w.middle.z;
            assert!((0.035..0.13).contains(&below), "{l:?} {below}");
            // An even grip: learnt after the short while.
            let (mut learn, mut t) = (Learn::NEW, 1u64);
            while learn.step(t, hands, EYES).is_none() {
                t += 30_000;
                assert!(t < 500_000, "{l:?}");
            }
        }
        // The same runs' hands that were on no wheel, each with a hand that was on one.
        let (l, r) = ([-0.20, 0.34, -0.09], [0.15, 0.34, -0.07]);
        for p in [
            [0.08, 0.14, -0.45],
            [0.10, 0.14, -0.52],
            [0.42, 0.19, 0.15],
            [0.12, 0.00, -0.31],
            [0.61, -0.33, -0.35],
            [0.13, 0.14, -0.39],
        ] {
            let h = at(l, p);
            assert!(wheel_of(h[0], h[1], EYES).is_none(), "{p:?}");
        }
        for p in [
            [0.02, 0.19, -0.30],
            [-0.31, 0.02, -0.14],
            [-0.43, 0.10, -0.26],
            [-0.14, -0.24, -0.76],
            // On the sill of the door, as far ahead and as high as the wheel.
            [-0.31, 0.30, -0.10],
        ] {
            let h = at(p, r);
            assert!(wheel_of(h[0], h[1], EYES).is_none(), "{p:?}");
        }
    }

    /// Run 44: the hands at about 8 and 1 o'clock are a grip, once they stay so.
    #[test]
    fn an_uneven_grip_is_one_when_it_lasts() {
        let (l, r) = (Vec3::new(-0.21, 0.33, -0.26), Vec3::new(0.05, 0.38, -0.10));
        let w = wheel_of(EYES + l, EYES + r, EYES).unwrap();
        for h in [l, r] {
            let d = EYES + h - w.middle;
            assert!((d.length() - RIM_M).abs() < 0.01 && d.dot(w.out).abs() < 0.02);
        }
        // Its middle is between and below them, and it faces the driver.
        assert!(w.middle.z < EYES.z - 0.15 && w.out.y < -0.7);
        // A hand low by the gear lever, or on the door, is none.
        for (l, r) in [
            (Vec3::new(-0.14, 0.35, -0.13), Vec3::new(0.13, 0.14, -0.39)),
            (Vec3::new(-0.31, 0.02, -0.14), Vec3::new(0.15, 0.36, -0.10)),
            (Vec3::new(0.0, 0.36, -0.07), Vec3::new(0.15, 0.36, -0.10)),
        ] {
            assert!(wheel_of(EYES + l, EYES + r, EYES).is_none(), "{l:?} {r:?}");
        }
        let (mut learn, mut at) = (Learn::NEW, None);
        for i in 0..200u64 {
            let t = 1 + i * 30_000;
            if learn.step(t, [EYES + l, EYES + r], EYES).is_some() {
                at = Some(t);
                break;
            }
        }
        assert!(
            at.is_some_and(|t| (1_500_000..1_600_000).contains(&t)),
            "{at:?}"
        );
    }
}
