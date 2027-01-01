//! (`wheel_horn`) The horn by pushing a hand onto the middle of the steering wheel. (The idea is
//! from the mod TRUE VR for PS5; none of its code is here.)
//!
//! Driving a car or a lorry, Motion mode, first person, no weapon out: a hand the headset gives
//! comes within a few cm of the wheel's middle while moving onto it (along the steering column:
//! a push), and the horn sounds for as long as the hand stays there. A hand that passes across
//! the wheel's face does not count, nor one that lies there without having pushed, nor one with
//! its grip closed (it holds the rim, or the gun).
//!
//! Where the middle is: from the game's own two hands, which are on the rim while they are the
//! game's (pose.rs `own_hands`, as car.rs takes the wheel's place from them): half way between
//! them and, with the hands at "ten and two", down the wheel's face from there ([`between`]),
//! followed slowly: they go round the middle as the wheel turns. Until such hands are seen in a
//! vehicle it is where three cars had it ([`USUAL_HUB`]).
//!
//! A push that came near and was not taken is handed over with the reason ([`Refused`]): the log
//! tells a few of them in each vehicle, which is how the places above are checked in play.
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
/// The wrists of hands on a car's rim are this far from its middle (m). A guess: a car's rim is
/// 0.18 to 0.19 m, and the wrist is nearer the middle than the fingers that hold it. Hands nearer
/// each other than twice this are above the middle ("ten and two").
const RIM_WRIST_M: f32 = 0.17;
/// The middle of a car's wheel from the seat's eye point (vehicle axes, m), until the game's own
/// hands give this vehicle's. Run 38 (build 1.0.2.1), three cars: the game's hands at
/// (-0.15, 0.35, -0.17) and (0.16, 0.36, -0.16), at (-0.20, 0.33, -0.20) and (0.08, 0.39, -0.11),
/// and one hand on the top of the rim at (0.00, 0.40, -0.09); a rim of 0.18 m down the face from
/// those gives this within 2 cm each time. A lorry's is lower and further: there the horn waits
/// for the game's hands.
pub const USUAL_HUB: Vec3 = Vec3::new(0.0, 0.31, -0.245);
/// A push this near the middle (m, across the face; and not more than the second short of it)
/// that is not taken is told ([`Refused`]). Hands at rest on the lap are some 0.20 m across.
const TRY_M: [f32; 2] = [0.18, 0.20];
/// A push is over this long after the hand stopped pushing (s).
const TRY_OVER_S: f32 = 0.3;
/// An open hand that lies on the middle this long (s) without having pushed is told once.
const LAIN_S: f32 = 0.6;
/// Refused pushes handed over in one vehicle, at most.
pub const REFUSALS: u8 = 4;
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

/// The wheel's middle from the game's own hands (from the seat's eye point, vehicle axes), if
/// both are on a rim (`on_rim`: car.rs says so of each): the point between them, and for hands
/// nearer each other than the rim is wide, down the wheel's face from there by what is missing
/// ([`RIM_WRIST_M`]). "Down" turns with the hands as the wheel turns: it is the column crossed
/// with the line from the left hand to the right.
pub fn between(own: [Vec3; 2], on_rim: [bool; 2]) -> Option<Vec3> {
    let [l, r] = own;
    let apart = (l - r).length();
    if !(on_rim[0] && on_rim[1] && (RIM_M[0]..=RIM_M[1]).contains(&apart)) {
        return None;
    }
    let mid = (l + r) * 0.5;
    let half = apart * 0.5;
    let drop = libm::sqrtf((RIM_WRIST_M * RIM_WRIST_M - half * half).max(0.0));
    let u = (r - l) * (1.0 / apart);
    let [cx, cy, cz] = COLUMN;
    let down = Vec3::new(
        cy * u.z - cz * u.y,
        cz * u.x - cx * u.z,
        cx * u.y - cy * u.x,
    );
    Some(mid + down * drop)
}

/// Why a push near the middle was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The horn may not sound now (the caller knows which of its conditions is not met).
    NotNow,
    /// The hand's grip is closed, or it steers.
    Grip,
    /// Too far from the middle across the wheel's face.
    Side,
    /// It stopped short of the wheel's face.
    Short,
    /// An open hand lay on the middle without having pushed along the column.
    NoPush,
}

/// A push that was not taken, for the log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refused {
    pub hand: usize,
    pub why: Why,
    /// Where the hand was (as [`Seen::hands`]), and from the middle: across, along (m).
    pub at: Vec3,
    pub off: [f32; 2],
    /// Its way of late: along the column, and in all (m).
    pub way: [f32; 2],
}

/// A push near the middle that has not sounded the horn (yet).
#[derive(Clone, Copy, Debug)]
struct Try {
    seen: Refused,
    idle_s: f32,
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
    /// Pushes near the middle that have not sounded it, and for how long an open hand has lain
    /// on the middle (s; negative: told).
    tries: [Option<Try>; 2],
    lain_s: [f32; 2],
    refused: Option<Refused>,
    refusals: u8,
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
            tries: [None; 2],
            lain_s: [0.0; 2],
            refused: None,
            refusals: 0,
        }
    }

    /// Another vehicle, or none: nothing is known of its wheel.
    pub fn forget(&mut self) {
        *self = Self::new();
    }

    /// The middle as the game's own hands gave it in this vehicle, if they did.
    pub fn hub(&self) -> Option<Vec3> {
        self.hub
    }

    /// The middle the pushes are held against: this vehicle's, or a usual car's.
    pub fn middle(&self) -> Vec3 {
        self.hub.unwrap_or(USUAL_HUB)
    }

    /// A push that was not taken, once, and only [`REFUSALS`] of them in a vehicle.
    pub fn take_refused(&mut self) -> Option<Refused> {
        let r = self.refused.take()?;
        if self.refusals >= REFUSALS {
            return None;
        }
        self.refusals += 1;
        Some(r)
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
        let hub = self.middle();
        // The hand that sounds it goes on while it stays, open.
        let stays = self.by.filter(|&k| {
            s.may && !s.grips[k] && s.hands[k].is_some_and(|at| within(at, hub, KEEP_M))
        });
        let began = stays.is_none() && s.may;
        self.by = stays.or_else(|| {
            (0..2).filter(|_| s.may).find(|&k| {
                !s.grips[k]
                    && self.ways[k].pushes()
                    && s.hands[k].is_some_and(|at| within(at, hub, NEAR_M))
            })
        });
        for k in 0..2 {
            self.refuse(k, &s, hub, dt);
        }
        (self.by, began && self.by.is_some())
    }

    /// Hand `k`'s push near the middle that does not sound the horn, for the log: kept while it
    /// pushes (the last of it is the deepest), handed over when it is over.
    fn refuse(&mut self, k: usize, s: &Seen, hub: Vec3, dt: f32) {
        if self.by == Some(k) {
            self.tries[k] = None;
            self.lain_s[k] = -1.0;
            return;
        }
        let at = s.hands[k].filter(|v| v.is_finite());
        let off = at.map(|at| from_hub(at, hub));
        let near = off.is_some_and(|[across, along]| {
            across <= TRY_M[0] && (-TRY_M[1]..=BEYOND_M).contains(&along)
        });
        let way = [self.ways[k].along, self.ways[k].all];
        let seen = |why: Why| {
            at.zip(off).map(|(at, off)| Refused {
                hand: k,
                why,
                at,
                off,
                way,
            })
        };
        if near && self.ways[k].pushes() {
            let [across, along] = off.unwrap_or([0.0; 2]);
            let why = if !s.may {
                Some(Why::NotNow)
            } else if s.grips[k] {
                Some(Why::Grip)
            } else if across > NEAR_M[0] {
                Some(Why::Side)
            } else if along < -NEAR_M[1] {
                Some(Why::Short)
            } else {
                // (Taken: the other hand sounds it already.)
                None
            };
            self.tries[k] = why.and_then(seen).map(|seen| Try { seen, idle_s: 0.0 });
        } else if let Some(t) = self.tries[k].as_mut() {
            t.idle_s += dt;
            if !near || t.idle_s >= TRY_OVER_S {
                self.refused = Some(t.seen);
                self.tries[k] = None;
            }
        }
        // An open hand that lies on the middle and did not push.
        let lies = s.may && !s.grips[k] && at.is_some_and(|at| within(at, hub, NEAR_M));
        if !lies {
            self.lain_s[k] = 0.0;
        } else if self.lain_s[k] >= 0.0 {
            self.lain_s[k] += dt;
            if self.lain_s[k] >= LAIN_S && self.tries[k].is_none() {
                self.lain_s[k] = -1.0;
                self.refused = seen(Why::NoPush);
            }
        }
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
        // The game's hands were never seen on a rim: the middle is a usual car's, and a push
        // 25 cm beside it sounds nothing.
        for (to, sounds) in [(USUAL_HUB, true), (USUAL_HUB + v(0.25, 0.0, 0.0), false)] {
            let mut h = Horn::new();
            let from = to - v(0.0, 0.866, -0.5) * 0.25;
            let mut ever = false;
            for i in 0..40u32 {
                let at = from + (to - from) * (i.min(12) as f32 / 12.0);
                let s = Seen {
                    between: None,
                    ..seen(Some(at), false)
                };
                ever |= h.step(s, 1_000_000 + u64::from(i) * DT_US).0.is_some();
            }
            assert_eq!(ever, sounds, "{to:?}");
            assert_eq!(h.hub(), None);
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
        // Hands at ten and two (0.30 m apart) are above the middle: it is 8 cm down the face
        // from the point between them, also with the wheel a quarter turned.
        let drop = libm::sqrtf(0.17 * 0.17 - 0.15 * 0.15);
        let up = v(0.0, 0.5, 0.866);
        let ten_two = [
            HUB + v(-0.15, 0.0, 0.0) + up * drop,
            HUB + v(0.15, 0.0, 0.0) + up * drop,
        ];
        assert!((between(ten_two, [true; 2]).unwrap() - HUB).length() < 1e-4);
        let turned = [
            HUB + up * 0.15 + v(drop, 0.0, 0.0),
            HUB - up * 0.15 + v(drop, 0.0, 0.0),
        ];
        assert!((between(turned, [true; 2]).unwrap() - HUB).length() < 1e-4);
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

    /// The refusals a hand's way gives: each with its reason, at the end of the push.
    fn refused(
        h: &mut Horn,
        from: Vec3,
        to: Vec3,
        steps: u32,
        stay: u32,
        s: Seen,
    ) -> alloc::vec::Vec<Why> {
        let mut all = alloc::vec::Vec::new();
        for i in 0..=steps + stay {
            let at = from + (to - from) * (i.min(steps) as f32 / steps as f32);
            let now = h.last_us + DT_US;
            let s = Seen {
                hands: [None, Some(at)],
                ..s
            };
            assert_eq!(h.step(s, now).0, None);
            all.extend(h.take_refused().map(|r| {
                assert_eq!(r.hand, 1);
                assert!((r.at - to).length() < 0.03, "{r:?}");
                r.why
            }));
        }
        all
    }

    #[test]
    fn a_push_that_is_not_taken_is_told_once_with_its_reason() {
        let col = v(0.0, 0.866, -0.5);
        let open = seen(None, false);
        // Beside the middle, short of the face, with the grip closed, and where it may not be.
        let side = HUB + v(0.14, 0.0, 0.0);
        let short = HUB - col * 0.12;
        for (to, s, why) in [
            (side, open, Why::Side),
            (short, open, Why::Short),
            (HUB, seen(None, true), Why::Grip),
            (HUB, Seen { may: false, ..open }, Why::NotNow),
        ] {
            let mut h = horn();
            assert_eq!(
                refused(&mut h, to - col * 0.2, to, 10, 30, s),
                [why],
                "{why:?}"
            );
        }
        // A hand that came slowly onto the middle and lies there: once.
        let mut h = horn();
        assert_eq!(
            refused(&mut h, HUB - col * 0.25, HUB, 200, 80, open),
            [Why::NoPush]
        );
        // Nothing of a push that sounds the horn, of one far from the wheel, or of a hand that
        // goes across it.
        let mut h = horn();
        assert!(go(&mut h, HUB - col * 0.25, HUB, 12, 20, false).1);
        assert_eq!(go(&mut h, HUB, HUB - col * 0.25, 12, 20, false).1, false);
        assert_eq!(h.take_refused(), None);
        let far = HUB + v(0.30, 0.0, 0.0);
        assert!(refused(&mut h, far - col * 0.2, far, 10, 30, open).is_empty());
        let (a, b) = (HUB + v(-0.30, 0.0, 0.0), HUB + v(0.30, 0.0, 0.0));
        assert!(refused(&mut h, a, b, 16, 30, open).is_empty());
        // And only a few in one vehicle.
        let mut h = horn();
        let n: usize = (0..10)
            .map(|_| {
                let back = refused(&mut h, side, side - col * 0.2, 10, 10, open).len();
                back + refused(&mut h, side - col * 0.2, side, 10, 30, open).len()
            })
            .sum();
        assert_eq!(n, usize::from(REFUSALS));
        h.forget();
        assert_eq!(refused(&mut h, HUB, HUB, 1, 1, open), []);
    }
}
