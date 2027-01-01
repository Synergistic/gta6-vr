//! (`wheel_horn`) The horn by pushing a hand onto the middle of the steering wheel. (The idea is
//! from the mod TRUE VR for PS5; none of its code is here.)
//!
//! Driving a car or a lorry, Motion mode, first person, no weapon out: a hand the headset gives
//! comes within a few cm of the wheel's middle while moving onto it (along the steering column:
//! a push), and the horn sounds for as long as the hand stays there. A hand that passes across
//! the wheel's face does not count, nor one that lies there without having pushed, nor one with
//! its grip closed (it holds the rim, or the gun).
//!
//! Where the middle is: half way between the game's own two hands, which are on the rim while
//! they are the game's (pose.rs `own_hands`, as car.rs takes the wheel's place from them),
//! followed slowly: they go round the middle as the wheel turns. No such hands, no horn.
//! (Guess: with the game's hands at "ten and two" that is some cm above the real middle.)
//!
//! This module only finds the push. The horn itself is the game's left stick click, and only the
//! host gives the game its pad: it is asked through VRG1 (offset 56, bits 8 and 9: which hand),
//! and only a host that says it knows (the block's version 3 or later) is asked at all.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

/// A hand starts the horn this near the middle (m, across the wheel's face) and not more than
/// this short of it (m, along the column); it goes on out to the second pair.
const NEAR_M: [f32; 2] = [0.09, 0.05];
const KEEP_M: [f32; 2] = [0.13, 0.09];
/// Beyond the wheel's face by more than this (m) it is not the wheel that is meant.
const BEYOND_M: f32 = 0.18;
/// A push: the hand went at least this far (m) along the column in about [`PUSH_TAU_S`], and
/// that was at least this part of all its way.
const PUSH_M: f32 = 0.03;
const PUSH_PART: f32 = 0.6;
const PUSH_TAU_S: f32 = 0.25;
/// The column, from the seat (vehicle axes: x right, y ahead, z up): ahead and 30 degrees down
/// (a car's is less steep, a lorry's more).
const COLUMN: [f32; 3] = [0.0, 0.866, -0.5];
/// The game's own hands on a rim are this far apart (m).
const RIM_M: [f32; 2] = [0.20, 0.56];
/// The middle follows the point between them with this time constant (s).
const HUB_TAU_S: f32 = 1.5;
/// A grip closed this far holds something.
pub const GRIP_CLOSED: f32 = 0.5;
/// What was asked counts while the hook calls go on (us).
const FRESH_US: u64 = 350_000;

static ON: AtomicBool = AtomicBool::new(false);
/// What the host is asked for now (0 nothing, 1 the left hand sounds it, 2 the right), and when
/// that was last said.
static ASKED: AtomicU32 = AtomicU32::new(0);
static ASKED_US: AtomicU64 = AtomicU64::new(0);

/// The setting `wheel_horn`.
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Whether a host that wrote this version in VRG1 sounds the horn when asked at offset 56 (3 or
/// later). An older one compares that word with 1 (the pause) and must see nothing else there.
pub const fn known_to(host_version: u32) -> bool {
    host_version >= 3
}

/// For the host (VRG1): 0, or the hand that sounds the horn + 1. Nothing once the calls stop.
pub fn asked(now_us: u64) -> u32 {
    let t = ASKED_US.load(Ordering::Relaxed);
    if t != 0 && now_us.saturating_sub(t) < FRESH_US {
        ASKED.load(Ordering::Relaxed)
    } else {
        0
    }
}

fn dot(a: Vec3, b: [f32; 3]) -> f32 {
    a.x * b[0] + a.y * b[1] + a.z * b[2]
}

/// Where a hand is from the middle: across the wheel's face, and along the column (beyond the
/// face positive), m.
fn from_hub(at: Vec3, hub: Vec3) -> [f32; 2] {
    let d = at - hub;
    let along = dot(d, COLUMN);
    let across = (d.dot(d) - along * along).max(0.0);
    [libm::sqrtf(across), along]
}

fn within(at: Vec3, hub: Vec3, most: [f32; 2]) -> bool {
    let [across, along] = from_hub(at, hub);
    at.is_finite() && across <= most[0] && along >= -most[1] && along <= BEYOND_M
}

/// The point between the game's own hands (from the seat's eye point, vehicle axes), if both
/// are on a rim (`on_rim`: car.rs says so of each).
pub fn between(own: [Vec3; 2], on_rim: [bool; 2]) -> Option<Vec3> {
    let [l, r] = own;
    let apart = (l - r).length();
    (on_rim[0] && on_rim[1] && (RIM_M[0]..=RIM_M[1]).contains(&apart)).then(|| (l + r) * 0.5)
}

/// One hand's way of late.
#[derive(Clone, Copy, Debug, Default)]
struct Way {
    last: Option<Vec3>,
    /// How far it went along the column, and how far in all (m; both fade with [`PUSH_TAU_S`]).
    along: f32,
    all: f32,
}

impl Way {
    fn step(&mut self, at: Option<Vec3>, dt: f32) {
        let Some(at) = at.filter(|v| v.is_finite()) else {
            *self = Self::default();
            return;
        };
        let keep = libm::expf(-dt / PUSH_TAU_S);
        self.along *= keep;
        self.all *= keep;
        if let Some(last) = self.last {
            let d = at - last;
            self.along += dot(d, COLUMN);
            self.all += d.length();
        }
        self.last = Some(at);
    }

    fn pushes(&self) -> bool {
        self.along >= PUSH_M && self.along >= PUSH_PART * self.all
    }
}

/// What is seen on one hook call in a vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// Driving a car or a lorry, Motion mode, first person, no weapon out, the VR menu closed.
    pub may: bool,
    /// The point between the game's own hands on the rim ([`between`]), if they are there.
    pub between: Option<Vec3>,
    /// Each hand the headset gives (from the seat's eye point, vehicle axes; `None`: not given).
    pub hands: [Option<Vec3>; 2],
    /// Its grip is closed, or it holds the rim.
    pub grips: [bool; 2],
}

/// The horn in one vehicle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Horn {
    hub: Option<Vec3>,
    ways: [Way; 2],
    /// The hand that sounds it.
    by: Option<usize>,
    last_us: u64,
    /// It sounded in this vehicle (the log has its line).
    pub told: bool,
}

impl Horn {
    pub const fn new() -> Self {
        Self {
            hub: None,
            ways: [Way {
                last: None,
                along: 0.0,
                all: 0.0,
            }; 2],
            by: None,
            last_us: 0,
            told: false,
        }
    }

    /// Another vehicle, or none: nothing is known of its wheel.
    pub fn forget(&mut self) {
        *self = Self::new();
    }

    pub fn hub(&self) -> Option<Vec3> {
        self.hub
    }

    /// One hook call. The hand that sounds the horn now, and whether it has just begun.
    pub fn step(&mut self, s: Seen, now_us: u64) -> (Option<usize>, bool) {
        let dt = (now_us.saturating_sub(self.last_us) as f32 / 1e6).clamp(0.0, 0.2);
        self.last_us = now_us;
        // The middle: slowly after the point between the game's hands (never a hand of the
        // player's, and nothing of the head).
        if let Some(b) = s.between.filter(|b| b.is_finite()) {
            self.hub = Some(match self.hub {
                Some(h) => h + (b - h) * (1.0 - libm::expf(-dt / HUB_TAU_S)),
                None => b,
            });
        }
        for (w, at) in self.ways.iter_mut().zip(s.hands) {
            w.step(at, dt);
        }
        let Some(hub) = self.hub.filter(|_| s.may) else {
            self.by = None;
            return (None, false);
        };
        // The hand that sounds it goes on while it stays, open.
        if let Some(k) = self.by {
            if !s.grips[k] && s.hands[k].is_some_and(|at| within(at, hub, KEEP_M)) {
                return (Some(k), false);
            }
            self.by = None;
        }
        self.by = (0..2).find(|&k| {
            !s.grips[k]
                && self.ways[k].pushes()
                && s.hands[k].is_some_and(|at| within(at, hub, NEAR_M))
        });
        (self.by, self.by.is_some())
    }
}

/// After [`Horn::step`]: what the host is to be asked (`host`: it knows of the horn).
pub fn ask(by: Option<usize>, host: bool, now_us: u64) {
    let word = match by {
        Some(k) if host => k as u32 + 1,
        _ => 0,
    };
    ASKED.store(word, Ordering::Relaxed);
    ASKED_US.store(now_us.max(1), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: Vec3 = Vec3::new(-0.02, 0.45, -0.33);
    const DT_US: u64 = 25_000;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// A horn that knows its wheel's middle.
    fn horn() -> Horn {
        let mut h = Horn::new();
        let rim = [HUB + v(-0.18, 0.0, 0.0), HUB + v(0.18, 0.0, 0.0)];
        assert!((between(rim, [true; 2]).unwrap() - HUB).length() < 1e-6);
        h.step(seen(None, false), 1);
        assert_eq!(h.hub(), Some(HUB));
        h
    }

    fn seen(right: Option<Vec3>, grip: bool) -> Seen {
        Seen {
            may: true,
            between: Some(HUB),
            hands: [None, right],
            grips: [false, grip],
        }
    }

    /// The right hand goes from `from` to `to` in `steps` calls, then stays for `stay` calls.
    /// Whether the horn sounded at any call, and at the last one.
    fn go(h: &mut Horn, from: Vec3, to: Vec3, steps: u32, stay: u32, grip: bool) -> (bool, bool) {
        let (mut ever, mut last, mut began) = (false, false, 0);
        for i in 0..=steps + stay {
            let f = (i.min(steps) as f32) / steps as f32;
            let at = from + (to - from) * f;
            let now = h.last_us + DT_US;
            let (by, b) = h.step(seen(Some(at), grip), now);
            assert!(by.is_none() || by == Some(1));
            began += u32::from(b);
            last = by.is_some();
            ever |= last;
        }
        assert!(began <= 1, "it begins once");
        (ever, last)
    }

    #[test]
    fn a_push_onto_the_middle_sounds_for_as_long_as_the_hand_stays() {
        let mut h = horn();
        // From the chest, 25 cm along the column onto the middle in 0.3 s, then 2 s there.
        let from = HUB - v(0.0, 0.866, -0.5) * 0.25;
        assert_eq!(go(&mut h, from, HUB, 12, 80, false), (true, true));
        // It draws back: the horn stops.
        assert_eq!(go(&mut h, HUB, from, 12, 4, false).1, false);
        // Straight ahead (not down the column) and a little off the middle counts as well.
        let mut h = horn();
        let to = HUB + v(0.04, 0.0, 0.03);
        assert!(go(&mut h, to - v(0.0, 0.20, 0.0), to, 10, 10, false).1);
    }

    #[test]
    fn a_hand_that_passes_by_does_not_sound_it() {
        // Across the wheel's face, right through the middle: from side to side, and from above.
        for (from, to) in [
            (HUB + v(-0.30, 0.0, 0.0), HUB + v(0.30, 0.0, 0.0)),
            (HUB + v(0.0, 0.15, 0.26), HUB + v(0.0, -0.15, -0.26)),
            (HUB + v(0.25, 0.0, 0.10), HUB + v(-0.25, 0.0, -0.10)),
        ] {
            let mut h = horn();
            assert_eq!(
                go(&mut h, from, to, 16, 8, false),
                (false, false),
                "{from:?}"
            );
            // Nor if it stops on the middle on its way across.
            let mut h = horn();
            assert_eq!(
                go(&mut h, from, HUB, 10, 40, false),
                (false, false),
                "{from:?}"
            );
        }
        // A hand that lies on the middle and did not push (it came there slowly).
        let mut h = horn();
        let from = HUB - v(0.0, 0.866, -0.5) * 0.25;
        assert_eq!(go(&mut h, from, HUB, 200, 40, false), (false, false));
        // A push beside the wheel (onto the dashboard), or one that stops short of it.
        let mut h = horn();
        let side = HUB + v(0.30, 0.0, 0.0);
        assert_eq!(
            go(&mut h, side - v(0.0, 0.2, 0.0), side, 10, 10, false),
            (false, false)
        );
        let mut h = horn();
        let short = HUB - v(0.0, 0.866, -0.5) * 0.12;
        assert_eq!(
            go(&mut h, short - v(0.0, 0.2, 0.0), short, 10, 10, false),
            (false, false)
        );
    }

    #[test]
    fn a_hand_with_its_grip_closed_does_not_sound_it() {
        let from = HUB - v(0.0, 0.866, -0.5) * 0.25;
        // Pushed onto the middle with the grip closed (it holds the rim, or something).
        let mut h = horn();
        assert_eq!(go(&mut h, from, HUB, 12, 20, true), (false, false));
        // Steering on the rim: round the middle, 18 cm from it, a quarter turn each way.
        let mut h = horn();
        for i in 0..200u32 {
            let a = libm::sinf(i as f32 * 0.1) * 1.6;
            let at = HUB
                + v(
                    libm::cosf(a) * 0.18,
                    libm::sinf(a) * 0.09,
                    libm::sinf(a) * 0.156,
                );
            for grip in [true, false] {
                let now = h.last_us + DT_US;
                assert_eq!(h.step(seen(Some(at), grip), now).0, None, "{i}");
            }
        }
        // And it stops when the grip closes on a sounding horn.
        let mut h = horn();
        assert!(go(&mut h, from, HUB, 12, 4, false).1);
        let now = h.last_us + DT_US;
        assert_eq!(h.step(seen(Some(HUB), true), now), (None, false));
    }

    #[test]
    fn no_horn_where_it_may_not_be_or_the_wheel_is_not_known() {
        let from = HUB - v(0.0, 0.866, -0.5) * 0.25;
        // The wheel's middle is not known: the game's hands were never seen on a rim.
        let mut h = Horn::new();
        for i in 0..40u32 {
            let at = from + (HUB - from) * (i.min(12) as f32 / 12.0);
            let s = Seen {
                between: None,
                ..seen(Some(at), false)
            };
            assert_eq!(h.step(s, 1_000_000 + u64::from(i) * DT_US), (None, false));
        }
        // A bike, a gun out, the view from behind, Gamepad mode: `may` is off, also in mid horn.
        let mut h = horn();
        assert!(go(&mut h, from, HUB, 12, 4, false).1);
        let s = Seen {
            may: false,
            ..seen(Some(HUB), false)
        };
        assert_eq!(h.step(s, h.last_us + DT_US), (None, false));
        // The game's hands on no rim (one on the gear lever, both on one side) give no middle.
        let rim = [HUB + v(-0.18, 0.0, 0.0), HUB + v(0.18, 0.0, 0.0)];
        assert_eq!(between(rim, [true, false]), None);
        assert_eq!(
            between([rim[0], rim[0] + v(0.05, 0.0, 0.0)], [true; 2]),
            None
        );
        assert_eq!(
            between([rim[0], rim[0] + v(0.80, 0.0, 0.0)], [true; 2]),
            None
        );
        // The host is asked only if it knows of the horn, and not once the calls have stopped.
        assert!(!known_to(0) && !known_to(1) && !known_to(2) && known_to(3) && known_to(4));
        ask(Some(1), false, 5_000_000);
        assert_eq!(asked(5_000_001), 0);
        ask(Some(1), true, 5_000_000);
        assert_eq!(asked(5_100_000), 2);
        assert_eq!(asked(5_000_000 + FRESH_US), 0);
        ask(None, true, 6_000_000);
        assert_eq!(asked(6_000_001), 0);
    }
}
