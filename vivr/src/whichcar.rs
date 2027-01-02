//! Which vehicle the character is at work on: the one it stands before and faces.
//!
//! What goes on at a door was read from the vehicle nearest at the button, by its middle. Run 58, a car
//! park: the character went to the car next to that one. The slim jim's view was reckoned from the wrong
//! car and put the eyes into the right one ("it started good, but then like transported me IN the car?"),
//! and the lock that was watched was not the one being opened. The game's task of getting in knows its
//! vehicle, but where it keeps it is not known. So: from the character, straight ahead, the first
//! vehicle whose box is right before it ([`faced`]). In every try seen it stands square to the side it works
//! at (88 to 93 degrees from the car's front), 1.1 to 1.6 m from the car's middle line.
//!
//! The boxes are read on the home thread ten times a second while a vehicle is tried ([`find`]); the
//! hook calls take the vehicles' places as they are then ([`near`]). The arithmetic is tested here.

use alloc::vec::Vec;
use core::sync::atomic::{fence, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::engine::{self, Pool};
use viper_rt::math::Vec3;

use crate::{car, grab};

/// A vehicle by its address and its place in the pool.
pub type Veh = (usize, u32);

/// One of the vehicles near: its place and axes (right, ahead, up), and its box in them (the corners, m).
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub veh: Veh,
    pub at: Vec3,
    pub b: [Vec3; 3],
    pub lo: Vec3,
    pub hi: Vec3,
}

/// So many of them at most, the nearest within this (m, from their middle).
pub const MOST: usize = 6;
const NEAR_M: f32 = 8.0;
pub type Near = [Option<Car>; MOST];
pub const NONE: Near = [None; MOST];

/// The box of a vehicle whose own is not told, or cannot be one (a car's).
pub const CAR_LO: Vec3 = Vec3::new(-0.95, -2.4, -0.6);
pub const CAR_HI: Vec3 = Vec3::new(0.95, 2.4, 0.9);

/// The character stands before a vehicle when its box begins within this straight ahead (m), and goes
/// on for this much at least (the mirror of one behind it does not).
const REACH_M: f32 = 0.9;
const DEEP_M: f32 = 0.6;
/// A box is so much larger at its sides than the body (m): the mirrors, the bumpers.
const SKIN_M: f32 = 0.15;
/// The vehicle taken at the button is given up for another only further from the character than this (m)
/// and with the character still, within this (m), for this long (us).
const AWAY_M: f32 = 0.6;
const STILL_M: f32 = 0.10;
const STILL_US: u64 = 300_000;

/// The heading `h` as a way on the level.
fn way(h: f32) -> Vec3 {
    Vec3::new(-libm::sinf(h), libm::cosf(h), 0.0)
}

/// From `from` along `dir` (on the level): where the box begins and ends (m; `None`: not met).
fn along(c: &Car, from: Vec3, dir: Vec3) -> Option<[f32; 2]> {
    let (p, d) = (car::to_frame(c.b, from - c.at), car::to_frame(c.b, dir));
    // (On another floor of a car park.)
    if p.z < c.lo.z - 1.0 || p.z > c.hi.z + 1.0 {
        return None;
    }
    let mut t = [f32::MIN, f32::MAX];
    for (p, d, lo, hi) in [(p.x, d.x, c.lo.x, c.hi.x), (p.y, d.y, c.lo.y, c.hi.y)] {
        if d.abs() < 1e-4 {
            if p < lo || p > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - p) / d, (hi - p) / d);
        t = [t[0].max(a.min(b)), t[1].min(a.max(b))];
    }
    (t[0] <= t[1]).then_some(t)
}

/// How far before the character at `root`, heading `body`, the vehicle begins, if it stands before it (m).
pub fn reach(c: &Car, root: Vec3, body: f32) -> Option<f32> {
    along(c, root, way(body))
        .filter(|t| t[0] <= REACH_M && t[1] >= DEEP_M)
        .map(|t| t[0].max(0.0))
}

/// The vehicle the character stands before: the first one straight ahead.
pub fn faced(near: &Near, root: Vec3, body: f32) -> Option<(Car, f32)> {
    let mut best: Option<(Car, f32)> = None;
    for c in near.iter().flatten() {
        if let Some(d) = reach(c, root, body).filter(|d| best.is_none_or(|b| *d < b.1)) {
            best = Some((*c, d));
        }
    }
    best
}

/// `p` is over or in the body of the vehicle, seen from above.
pub fn covers(c: &Car, p: Vec3) -> bool {
    let v = car::to_frame(c.b, p - c.at);
    v.x > c.lo.x + SKIN_M && v.x < c.hi.x - SKIN_M && v.y > c.lo.y + SKIN_M && v.y < c.hi.y - SKIN_M
}

/// How far `p` is from its box, seen from above (m).
fn away(c: &Car, p: Vec3) -> f32 {
    let v = car::to_frame(c.b, p - c.at);
    let out = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
    libm::hypotf(out(v.x, c.lo.x, c.hi.x), out(v.y, c.lo.y, c.hi.y))
}

/// Whether the character is at another vehicle than was thought, from hook call to hook call.
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    other: Option<Veh>,
    since_us: u64,
    root: Vec3,
}

impl Pick {
    pub const NEW: Pick = Pick {
        other: None,
        since_us: 0,
        root: Vec3::new(0.0, 0.0, 0.0),
    };

    /// One call with the character getting in, or at a locked door: `thought` the vehicle so far. The one it
    /// is at instead, once.
    pub fn step(
        &mut self,
        near: &Near,
        thought: Option<Veh>,
        root: Vec3,
        body: f32,
        now_us: u64,
    ) -> Option<Veh> {
        let by = near
            .iter()
            .flatten()
            .any(|c| Some(c.veh) == thought && away(c, root) <= AWAY_M);
        let other = faced(near, root, body)
            .map(|(c, _)| c.veh)
            .filter(|v| !by && Some(*v) != thought);
        if other.is_none() || other != self.other || (root - self.root).length() > STILL_M {
            *self = Pick {
                other,
                since_us: now_us,
                root,
            };
            return None;
        }
        if now_us.saturating_sub(self.since_us) < STILL_US {
            return None;
        }
        *self = Pick::NEW;
        other
    }
}

// ---- The vehicles near: looked for on the home thread, their places read on the hook calls ----

/// When a hook call last wanted them (us; 0: not now).
static WANT_US: AtomicU64 = AtomicU64::new(0);
/// Each: address, pool slot, the corners of its box (address 0: none). `SEQ` is odd while they are written.
static CARS: [[AtomicUsize; 8]; MOST] = [const { [const { AtomicUsize::new(0) }; 8] }; MOST];
static SEQ: AtomicU32 = AtomicU32::new(0);
static FOUND_US: AtomicU64 = AtomicU64::new(0);
const FRESH_US: u64 = 400_000;

/// A box that a vehicle can have, or else a car's.
pub fn sane(b: Option<(Vec3, Vec3)>) -> (Vec3, Vec3) {
    b.filter(|(lo, hi)| {
        let d = *hi - *lo;
        d.is_finite()
            && (0.3..6.0).contains(&d.x)
            && (0.8..25.0).contains(&d.y)
            && lo.x < 0.0
            && hi.x > 0.0
            && lo.y < 0.0
            && hi.y > 0.0
    })
    .unwrap_or((CAR_LO, CAR_HI))
}

/// Ten times a second on the home thread; it looks only while a vehicle is tried.
pub fn find(now_us: u64) {
    let want = WANT_US.load(Ordering::Relaxed);
    let ped = engine::local_ped();
    if want == 0 || now_us.saturating_sub(want) > FRESH_US || !engine::plausible(ped) {
        return;
    }
    // SAFETY: the local player's ped right now, checked to read as an entity.
    let at = unsafe { engine::position(ped) };
    let mut all: Vec<(f32, usize, u32)> = Vec::new();
    for v in Pool::Vehicles.live() {
        let Some(slot) = Pool::Vehicles.slot_of(v).filter(|_| engine::plausible(v)) else {
            continue;
        };
        // SAFETY: a live vehicle of the game's own pool, checked to read as an entity.
        let far = (unsafe { engine::position(v) } - at).length();
        if far < NEAR_M {
            all.push((far, v, slot));
        }
    }
    all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut rows = [[0usize; 8]; MOST];
    for (row, &(_, v, slot)) in rows.iter_mut().zip(&all) {
        // SAFETY: as above.
        let (lo, hi) = sane(grab::model_box(unsafe { engine::model_of(v) }));
        let corners = [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z];
        (row[0], row[1]) = (v, slot as usize);
        for (w, c) in row[2..].iter_mut().zip(corners) {
            *w = c.to_bits() as usize;
        }
    }
    SEQ.fetch_add(1, Ordering::SeqCst);
    fence(Ordering::SeqCst);
    for (to, w) in CARS.iter().flatten().zip(rows.iter().flatten()) {
        to.store(*w, Ordering::Relaxed);
    }
    fence(Ordering::SeqCst);
    SEQ.fetch_add(1, Ordering::SeqCst);
    FOUND_US.store(now_us.max(1), Ordering::SeqCst);
}

/// On a hook call: the vehicles near, where they are now. `want`: a vehicle is tried.
pub fn near(want: bool, now_us: u64) -> Near {
    WANT_US.store(if want { now_us.max(1) } else { 0 }, Ordering::Relaxed);
    let us = FOUND_US.load(Ordering::SeqCst);
    if !want || us == 0 || now_us.saturating_sub(us) > FRESH_US {
        return NONE;
    }
    let seq = SEQ.load(Ordering::SeqCst);
    fence(Ordering::SeqCst);
    let rows = CARS
        .each_ref()
        .map(|r| r.each_ref().map(|w| w.load(Ordering::Relaxed)));
    fence(Ordering::SeqCst);
    if seq & 1 == 1 || SEQ.load(Ordering::SeqCst) != seq {
        return NONE;
    }
    rows.map(|r| {
        let (v, slot) = (r[0], r[1] as u32);
        if v == 0 || Pool::Vehicles.slot_of(v) != Some(slot) || !engine::plausible(v) {
            return None;
        }
        let f = |k: usize| f32::from_bits(r[k] as u32);
        // SAFETY: inside the hook; still the live vehicle that was found (its slot is the same).
        let (at, b) = unsafe { (engine::position(v), engine::basis(v)) };
        at.is_finite().then_some(Car {
            veh: (v, slot),
            at,
            b,
            lo: Vec3::new(f(2), f(3), f(4)),
            hi: Vec3::new(f(5), f(6), f(7)),
        })
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A car's box at `at`, its front towards +y.
    pub const fn parked(id: usize, at: Vec3) -> Car {
        Car {
            veh: (id, id as u32),
            at,
            b: [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
            lo: CAR_LO,
            hi: CAR_HI,
        }
    }

    pub const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);
    /// Run 58, 370.4 s: between two parked cars, at the one on the left; the one nearest at the button is at 0.
    /// (Where the other's middle is was not written down: as far from the character as in the good tries.)
    pub const PARK: Near = [
        Some(parked(1, ZERO)),
        Some(parked(2, Vec3::new(-4.0, 0.3, 0.0))),
        None,
        None,
        None,
        None,
    ];
    pub const AT_OTHER: (Vec3, f32) = (Vec3::new(-2.84, 0.02, 0.18), 1.6232);
    /// The same run, 560.4 s: at the car nearest at the button.
    pub const AT_FIRST: (Vec3, f32) = (Vec3::new(-1.21, 0.50, 0.12), -1.5359);

    #[test]
    fn the_car_before_the_character_is_the_one() {
        let at = |(root, body): (Vec3, f32)| faced(&PARK, root, body).map(|(c, d)| (c.veh.0, d));
        let (other, d) = at(AT_OTHER).unwrap();
        assert!(other == 2 && (0.1..0.3).contains(&d), "{d}");
        let (first, d) = at(AT_FIRST).unwrap();
        assert!(first == 1 && (0.2..0.3).contains(&d), "{d}");
        // Looking along the row, away from both, from too far, and on the floor above: none.
        let (root, body) = AT_OTHER;
        for (root, body) in [
            (root, 0.0),
            (Vec3::new(-2.0, 0.0, 0.2), body - core::f32::consts::PI),
            (Vec3::new(-2.0, 0.0, 0.2), body),
            (root + Vec3::new(0.0, 0.0, 3.0), body),
        ] {
            assert!(faced(&PARK, root, body).is_none(), "{root:?} {body}");
        }
        assert!(faced(&NONE, root, body).is_none());
        // Leaning on it, inside the box of its mirrors, still it, and not the one behind.
        let lean = (Vec3::new(-0.85, 0.5, 0.1), -1.57);
        assert_eq!(at(lean).unwrap(), (1, 0.0));
        assert!(covers(&parked(1, ZERO), Vec3::new(-0.7, 0.0, 0.8)));
        assert!(!covers(&parked(1, ZERO), Vec3::new(-0.85, 0.0, 0.8)));
    }

    #[test]
    fn another_car_is_taken_once_the_character_stands_before_it() {
        let (first, other) = (Some((1, 1)), Some((2, 2)));
        let stay = |p: &mut Pick, from: u64, thought, (root, body): (Vec3, f32)| {
            (0..30)
                .map(|k| from + k * 33_000)
                .find(|now| p.step(&PARK, thought, root, body, *now).is_some())
                .map(|now| now - from)
        };
        let mut p = Pick::NEW;
        let took = stay(&mut p, 1_000_000, first, AT_OTHER).unwrap();
        assert!((300_000..400_000).contains(&took), "{took}");
        // It is the one from then on; and the right one from the beginning stays.
        assert_eq!(stay(&mut p, 3_000_000, other, AT_OTHER), None);
        assert_eq!(stay(&mut p, 5_000_000, first, AT_FIRST), None);
        // None was near at the button.
        assert!(stay(&mut p, 7_000_000, None, AT_FIRST).is_some());
        // By the door of the right one, turned along it with another car ahead: that one stays.
        let mut near = PARK;
        near[1] = Some(parked(2, Vec3::new(-1.2, 3.3, 0.0)));
        for k in 0..60 {
            let now = 9_000_000 + k * 33_000;
            let root = Vec3::new(-1.3, 0.3, 0.1);
            assert!(faced(&near, root, 0.0).is_some_and(|(c, _)| c.veh.0 == 2));
            assert_eq!(p.step(&near, first, root, 0.0, now), None);
        }
        // Walking past it.
        let mut p = Pick::NEW;
        for k in 0..60 {
            let root = AT_OTHER.0 + Vec3::new(0.0, -1.5 + 0.05 * k as f32, 0.0);
            let now = 12_000_000 + k * 33_000;
            assert_eq!(p.step(&PARK, first, root, AT_OTHER.1, now), None);
        }
    }

    #[test]
    fn a_box_that_cannot_be_one_is_a_cars() {
        let v = Vec3::new;
        let bike = (v(-0.4, -1.1, -0.5), v(0.4, 1.1, 0.8));
        assert_eq!(sane(Some(bike)).0.x, -0.4);
        for bad in [
            None,
            Some((ZERO, ZERO)),
            Some((v(0.2, -1.0, 0.0), v(1.0, 1.0, 1.0))),
            Some((v(f32::NAN, -1.0, 0.0), v(1.0, 1.0, 1.0))),
        ] {
            assert_eq!(sane(bad).1.y, CAR_HI.y);
        }
    }
}
