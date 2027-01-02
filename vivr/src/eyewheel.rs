//! (`veh_eye_wheel`) The driver's eyes set by the steering wheel, so that every car feels like the
//! one the player has tuned by hand.
//!
//! The eye point of a seat was the character's head bone and the player's `veh_eye_up`. At the same
//! setting that put the top of the wheel's rim 2.5 cm under the eyes in one car and 7 cm over that in
//! a minivan (pictures of 1-1-2027; the head bone and the wrists were the same in both), and the
//! player put it right by hand to the same height over the rim. So: the top of the rim goes
//! `veh_eye_rim` below the eyes, and `veh_eye_up` comes on top of that.
//!
//! Nothing of the vehicle's wheel is readable by this mod (rim.rs). The host sees its rim in the depth
//! of the picture (its rimsee.rs): this module asks it for one look at a time while the player sits
//! at the wheel of a car not measured yet, and tells it with each frame where the picture is drawn
//! from, in the character's axes. The answers are in those axes too: neither the headset's place, nor a
//! slope, nor the setting changes them. [`AGREE`] of them alike are the car's, kept for its model while
//! the game runs. Cars without a wheel that is seen, and everything else that is ridden, stay as they were.
//!
//! (`veh_eye_reach`) How far ahead the wheel is goes the same way. The seat's own place, learnt from the
//! character's head, was 8 cm further ahead or back from one getting in to the next (runs 45 and 46),
//! and the game's own hands on the wheel were 12 to 34 cm from the eyes. In the pictures the height
//! was taken from, the top of the rim was 0.40 to 0.45 m ahead of the eyes: so it goes `veh_eye_reach`
//! ahead of them, and `veh_eye_forward` comes on top. The height is not touched by it.
//!
//! The correction has two parts that the view, the hands and the wheel's own code all see:
//! - [`EyeWheel::attached`], a part of the eye point the camera is attached at. It changes only with a
//!   new getting in (a known car: the view goes to the right height from the start) or where the
//!   camera is attached anew anyway;
//! - [`EyeWheel::loose`], on the picture's place, as the ride's steadying is (bumps.rs): each new
//!   attachment of the camera smears a picture, so a correction made during a ride glides here.
//!
//! Run 52: one car was measured 10 s after getting in, and the eyes were seen to sink. So a car is
//! looked at from the moment the character sits, and the correction is a part of the way in. Another
//! was measured with the eyes at the usual place of a seat; then they went 7 cm down to the head, and
//! the rim was 2 cm under the eyes and not the 5.5 meant. So once a car is measured the eyes do not go
//! with the seat's anchor any more ([`EyeWheel::follow`]), a fast car only makes the glide slower, and
//! after some driving the height is looked at once more as it is in the picture, the player's own height
//! in the seat with it.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{fence, AtomicU32, AtomicUsize, Ordering};

use viper_rt::math::Vec3;

use crate::seatkeep::Wheel;

// ---- The host's block (`Local\VivrRim1`, docs/PROTOCOLO_POSE.md) ----

pub const NAME: &str = "Local\\VivrRim1";
pub const SIZE: usize = HEAD + SLOT * SLOTS;
const MAGIC: u32 = 0x3152_5256; // "VRR1"
const VERSION: u32 = 1;
const HEAD: usize = 64;
const SLOT: usize = 64;
const SLOTS: usize = 8;
const ASK: usize = 8;
const ANSWER: usize = 12;

static BLOCK: AtomicUsize = AtomicUsize::new(0);
/// Frames are told to the host: a look is asked for.
static TELLS: AtomicU32 = AtomicU32::new(0);
/// What goes with each frame: the seat's eye point (the character's axes), the character's ahead and up
/// (world), and how far from that eye point the camera is attached (world): not at all once seated, but
/// while the view is on its way into the seat the camera stays attached where it was.
static WITH: [AtomicU32; 12] = [const { AtomicU32::new(0) }; 12];

pub fn set_block(base: usize) {
    BLOCK.store(base, Ordering::Release);
}

/// The host's block, if it is there and is the one known here (0: no).
fn block() -> usize {
    let b = BLOCK.load(Ordering::Acquire);
    if b != 0 && rd(b, 0) == MAGIC && rd(b, 4) == VERSION {
        b
    } else {
        0
    }
}

fn rd(base: usize, off: usize) -> u32 {
    // SAFETY: the host's mapping of SIZE bytes, kept for the life of the process; `off` is inside it.
    unsafe { core::ptr::read_volatile((base + off) as *const u32) }
}

fn wr(base: usize, off: usize, v: u32) {
    // SAFETY: as above.
    unsafe { core::ptr::write_volatile((base + off) as *mut u32, v) }
}

/// From the game's render path (viewport.rs), for each frame of our own camera: `moved` is what its
/// place was moved by from where the camera is attached (world, m).
pub fn frame(count: u32, moved: [f32; 3]) {
    if TELLS.load(Ordering::Acquire) == 0 || count == 0 {
        return;
    }
    let b = block();
    if b == 0 {
        return;
    }
    let slot = HEAD + (count as usize % SLOTS) * SLOT;
    let with = |k: usize| WITH[k].load(Ordering::Relaxed);
    wr(b, slot, 0);
    fence(Ordering::SeqCst);
    for (k, by) in moved.iter().enumerate() {
        wr(b, slot + 4 + 4 * k, with(k));
        let off = f32::from_bits(with(9 + k));
        wr(b, slot + 16 + 4 * k, (by + off).to_bits());
        wr(b, slot + 28 + 4 * k, with(3 + k));
        wr(b, slot + 40 + 4 * k, with(6 + k));
    }
    fence(Ordering::SeqCst);
    wr(b, slot, count);
}

/// Nobody sits at a wheel that is not known: no frame is told, and no look is asked for any more.
pub fn rest() {
    if TELLS.swap(0, Ordering::AcqRel) != 0 {
        let b = block();
        if b != 0 {
            wr(b, ASK, 0);
        }
    }
}

// ---- What is seen, and what follows from it ----

/// The roof's height when none was seen (the host's rimsee.rs).
const NO_ROOF: f32 = 1000.0;

/// A look's answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// The heights of the rim's top and of the roof (`None`: not seen), and how far ahead the rim's
    /// top is, the character's axes (m).
    Rim {
        rim: f32,
        roof: Option<f32>,
        ahead: f32,
    },
    /// No wheel: why, as [`WHY`] has it.
    None(usize),
}

const WHY: [&str; 4] = [
    "looking aside",
    "nothing like a rim",
    "no arc",
    "not a wheel's arc",
];

/// Looks that must agree, and how well (m).
pub const AGREE: usize = 4;
const ALIKE_M: f32 = 0.010;
/// Looks kept to choose from.
const KEEP: usize = 12;
/// A look every so long (us): the first ones of a ride quickly, so that a car is measured before it
/// drives off, and after many without a wheel more seldom.
const FIRST: u32 = 16;
const FIRST_US: u64 = 200_000;
const EVERY_US: u64 = 700_000;
const MANY: u32 = 40;
const SELDOM_US: u64 = 5_000_000;
/// No answer after this long (us): another look is asked for; after so many in a row none is any more
/// (a host that cannot: no depth).
const LOST_US: u64 = 3_000_000;
const LOST_MOST: u32 = 5;
/// Without the character's own sign of sitting (car.rs `SeatSign`): the seat and the view rest this long
/// (us) before a look. And the camera has been attached where it is for this long.
pub const REST_US: u64 = 1_500_000;
const HELD_US: u64 = 200_000;
/// On its way into the seat, the view is this near it (m) for a look.
pub const NEAR_M: f32 = 0.12;
/// The correction at most, down and up (m): two cars the player tuned were 10 cm apart.
pub const LEAST_M: f32 = -0.06;
pub const MOST_M: f32 = 0.14;
/// The correction back and ahead at most (m), and how well the looks must agree on it.
pub const REACH_M: f32 = 0.08;
const AHEAD_ALIKE_M: f32 = 0.030;
/// The eyes stay this far (m) under the roof, if it is the correction that takes them up to it.
const ROOM_M: f32 = 0.08;
/// A rim is at a height a wheel can have: this far (m) from the seat's anchor (the head bone).
pub const RIM_M: core::ops::Range<f32> = -0.40..0.25;
/// The glide: as fast as this at most (m/s), and as long as this at least and at most (s). Slow: the
/// player sits there and has the cabin before the eyes (run 52: a seat height "just got adjusted").
const GLIDE: (f32, f32, f32) = (0.025, 1.5, 10.5);
/// The same while the view is still on its way into the seat, as a part of that way; and in a vehicle
/// faster than [`SLOW_MPS`] (m/s).
const GLIDE_IN: (f32, f32, f32) = (0.12, 0.8, 2.2);
const GLIDE_FAST: (f32, f32, f32) = (0.015, 2.5, 14.0);
pub const SLOW_MPS: f32 = 5.0;
/// The seat's anchor goes less than this (m) in one call: the eyes do not go with it.
const HOLD_M: f32 = 0.03;
/// But no further up or down than this (m) from where the wheel has them. (Run 66: an anchor that had been taken
/// from a head lying low went 35 cm up to the seat, and the eyes stayed 34 cm under it for seconds.)
const HOLD_MOST_M: f32 = 0.12;
/// Looked at again after this much driving (s), with at most so many looks, and put right if the height
/// in the picture is more than this off (m). The player's own height in the seat counts up to this (m),
/// and only if it stayed within this (m) meanwhile.
const CHECK_S: f32 = 6.0;
const CHECK_LOOKS: u32 = 20;
const CHECK_M: f32 = 0.02;
const SLUMP_M: f32 = 0.05;
const SLUMP_STILL_M: f32 = 0.03;
/// A difference this small (m) is left.
const SAME_M: f32 = 0.002;

/// A way ahead and up (m, the character's axes).
type By = [f32; 2];

/// A model measured: the rim's top and the roof, and the seat's anchor then (the heights, m); how far
/// ahead the two are (the rim's: `None` where the looks did not agree on it).
#[derive(Clone, Copy, Debug)]
struct Car {
    model: usize,
    rim: f32,
    roof: Option<f32>,
    anchor: f32,
    ahead: Option<f32>,
    anchor_ahead: f32,
}

/// What held a correction back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    No,
    Limit,
    Roof,
}

impl Car {
    fn kept(model: usize, seat: Vec3, w: Wheel) -> Car {
        Car {
            model,
            rim: w.rim,
            roof: w.roof,
            anchor: seat.z,
            ahead: w.ahead,
            anchor_ahead: seat.y,
        }
    }

    fn wheel(&self) -> Wheel {
        Wheel {
            rim: self.rim,
            roof: self.roof,
            ahead: self.ahead,
        }
    }

    /// How much higher the eyes go than the anchor and `up` (`veh_eye_up`) alone have them: the
    /// rim's top goes `below` under the eyes at `up` 0, within the limits, and not up into the roof.
    fn correction(&self, below: f32, up: f32) -> (f32, Held) {
        let whole = self.rim + below - self.anchor;
        if !whole.is_finite() {
            return (0.0, Held::No);
        }
        let by = whole.clamp(LEAST_M, MOST_M);
        let held = if by == whole { Held::No } else { Held::Limit };
        let room = self.room(up);
        if by > room {
            (room, Held::Roof)
        } else {
            (by, held)
        }
    }

    /// How much higher the eyes can go before the roof is too near (m).
    fn room(&self, up: f32) -> f32 {
        self.roof
            .map_or(MOST_M, |r| r - ROOM_M - self.anchor - up)
            .max(0.0)
    }

    /// (`veh_eye_reach`) How much further ahead the eyes go than the anchor and `veh_eye_forward`
    /// alone have them: the rim's top `reach` ahead of them at `veh_eye_forward` 0, within the limit.
    fn nearer(&self, reach: f32) -> f32 {
        match self.ahead {
            Some(a) if reach > 0.0 => {
                let by = a - reach - self.anchor_ahead;
                if by.is_finite() {
                    by.clamp(-REACH_M, REACH_M)
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }
}

/// The settings that count here.
#[derive(Clone, Copy)]
pub struct Set {
    /// `veh_eye_wheel`, and the view has the headset's place.
    pub on: bool,
    /// `veh_eye_rim` and `veh_eye_up` (m).
    pub below: f32,
    pub up: f32,
    /// `veh_eye_reach` (m; 0: the distance is left alone).
    pub reach: f32,
}

/// What the hook sees on one call in a vehicle.
#[derive(Clone, Copy)]
pub struct Seen {
    pub now_us: u64,
    pub veh: usize,
    /// The vehicle's model (ride.rs `model`).
    pub model: usize,
    /// The player drives something with doors that is no aircraft and no bike, the character sits
    /// upright (the engine on or not), the view is in the seat or nearly, and nothing else has it.
    pub rests: bool,
    /// The view is on its way into the seat.
    pub coming: bool,
    /// The eye point's anchor (the character's axes, m); on the way into the seat the one it goes to.
    pub anchor: Option<Vec3>,
    /// The eye point with that anchor and where the camera is attached (the same axes), how far the
    /// second is from the first (world), and the character's ahead and up (world).
    pub eye: Vec3,
    pub cam: Vec3,
    pub off: Vec3,
    pub ahead: Vec3,
    pub up: Vec3,
    /// How much higher than its zero in this seat the headset is (m), and the vehicle's speed (m/s).
    pub head_up: f32,
    pub speed: f32,
}

/// A glide of the loose part: from, by, since (us), and how long (s).
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: By,
    by: By,
    since_us: u64,
    long_s: f32,
}

impl Glide {
    fn end(&self) -> By {
        [self.from[0] + self.by[0], self.from[1] + self.by[1]]
    }
}

pub struct EyeWheel {
    cars: [Car; EyeWheel::CARS],
    next: usize,
    /// The attached part, and all of the correction that is drawn.
    base: By,
    now: By,
    glide: Option<Glide>,
    /// The view is on its way into the seat; the vehicle is fast (lib.rs says them at each call).
    pub blends: bool,
    pub fast: bool,
    /// (selfdrive.rs) The eyes are at a place of their own: nothing of the loose part is drawn.
    pub quiet: bool,
    /// The seat's anchor at the last call (`None`: it did not rest then).
    anchor: Option<Vec3>,
    /// This ride: how long it drove with the model known (s), whether the height was looked at again or
    /// is just now, and what came of it on top of the model's correction (m, up).
    drove: f32,
    seen_us: u64,
    checked: bool,
    checking: bool,
    extra: f32,
    /// The model of this ride, its wheel looked at again just now with looks that agree ([`Self::take_good`]).
    good: Option<usize>,
    /// The getting in and the model the attached part is of.
    of: (u32, usize),
    /// The vehicle sat in, whether it has a car's wheels, and where the camera was last attached in
    /// it, since when.
    veh: usize,
    wheels: bool,
    cam: Vec3,
    cam_us: u64,
    /// The look asked for and not answered (0: none), the last number, and when it was asked.
    ask: u32,
    last: u32,
    asked_us: u64,
    /// In this ride: the looks answered and why there was no wheel; those never answered in a row.
    looks: u32,
    why: [u32; WHY.len()],
    lost: u32,
    /// The rims seen of this vehicle, with the roof.
    got: [Rim; KEEP],
    many: usize,
    /// How high the headset was with each of them, and now (m, from its zero in the seat).
    heads: [f32; KEEP],
    head: f32,
}

const NO_CAR: Car = Car {
    model: 0,
    rim: 0.0,
    roof: None,
    anchor: 0.0,
    ahead: None,
    anchor_ahead: 0.0,
};

/// One rim seen: its top's height, the roof's, and how far ahead it is.
type Rim = (f32, Option<f32>, f32);

impl EyeWheel {
    const CARS: usize = 16;
    pub const NEW: EyeWheel = EyeWheel {
        cars: [NO_CAR; EyeWheel::CARS],
        next: 0,
        base: [0.0; 2],
        now: [0.0; 2],
        glide: None,
        blends: false,
        fast: false,
        quiet: false,
        anchor: None,
        drove: 0.0,
        seen_us: 0,
        checked: false,
        checking: false,
        extra: 0.0,
        good: None,
        of: (0, 0),
        veh: 0,
        wheels: false,
        cam: Vec3::new(0.0, 0.0, 0.0),
        cam_us: 0,
        ask: 0,
        last: 0,
        asked_us: 0,
        looks: 0,
        why: [0; WHY.len()],
        lost: 0,
        got: [(0.0, None, 0.0); KEEP],
        many: 0,
        heads: [0.0; KEEP],
        head: 0.0,
    };

    fn car(&self, model: usize) -> Option<&Car> {
        self.cars.iter().find(|c| c.model == model && model != 0)
    }

    /// The correction (m, ahead and up) for a vehicle of this model; 0 while it is not measured.
    fn wanted(&self, model: usize, set: &Set) -> By {
        if !set.on {
            return [0.0; 2];
        }
        self.car(model).map_or([0.0; 2], |c| {
            let high = c.correction(set.below, set.up).0;
            let all = high + self.extra;
            let most = high.max(c.room(set.up));
            [c.nearer(set.reach), all.min(most)]
        })
    }

    /// (seatkeep.rs) A model's wheel as it was measured in another run of the game: known from the start, and
    /// looked at again in the ride as any other. Not over one measured in this run.
    pub fn know(&mut self, model: usize, seat: Vec3, w: Wheel) {
        if model != 0 && seat.is_finite() && self.car(model).is_none() {
            self.cars[self.next % EyeWheel::CARS] = Car::kept(model, seat, w);
            self.next += 1;
        }
    }

    /// The same for a vehicle not got into yet, its head's place at `seat`: how much further ahead and up (m)
    /// its wheel has the eyes, from this run or from the one `kept`.
    pub fn for_seat(&self, model: usize, seat: Vec3, kept: Option<Wheel>, set: &Set) -> By {
        let known = self.car(model).map(Car::wheel).or(kept);
        known.filter(|_| set.on).map_or([0.0; 2], |w| {
            let c = Car::kept(model, seat, w);
            [c.nearer(set.reach), c.correction(set.below, set.up).0]
        })
    }

    /// Once after a wheel was looked at again in the ride and the looks agree: the wheel as it counts now.
    pub fn take_good(&mut self) -> Option<Wheel> {
        let model = self.good.take()?;
        self.car(model).map(Car::wheel)
    }

    /// No model is known any more.
    pub fn forget(&mut self) {
        self.cars = [NO_CAR; EyeWheel::CARS];
        (self.next, self.good) = (0, None);
    }

    /// The headset has a new zero in the seat: what was said of its height there is void.
    pub fn sat_anew(&mut self) {
        (self.extra, self.drove) = (0.0, 0.0);
        (self.checked, self.checking) = (false, false);
    }

    /// The part of the correction in the eye point the camera is attached at (m, ahead and up).
    pub fn attached(&self) -> By {
        self.base
    }

    /// The rest of it, for the picture's place (the character's axes, m).
    pub fn loose(&self) -> Vec3 {
        if self.quiet {
            return Vec3::new(0.0, 0.0, 0.0);
        }
        self.rest_of_it()
    }

    /// The eyes go to a place of their own: the loose part stays as it is until they are back.
    pub fn halt(&mut self) {
        self.glide = None;
        self.quiet = true;
    }

    /// [`Self::loose`], drawn or not.
    pub fn rest_of_it(&self) -> Vec3 {
        Vec3::new(0.0, self.now[0] - self.base[0], self.now[1] - self.base[1])
    }

    /// Before the eye point of a vehicle's seat is worked out. `ins` counts the times of getting in:
    /// with a new one the eyes go to the model's height from the start. `anew`: the camera is
    /// attached anew anyway, so what is drawn of the correction can all be in that. (Model 0: in no
    /// vehicle, or not read on this call: the one there was goes on.) `seat`: the place the view goes
    /// to in it, so that the way from there to the wheel is the same again.
    pub fn begin(&mut self, ins: u32, model: usize, anew: bool, seat: Option<Vec3>, set: &Set) {
        if model == 0 && ins == self.of.0 {
            return;
        }
        if self.of != (ins, model) {
            self.of = (ins, model);
            let known = self.cars.iter_mut().find(|c| c.model == model);
            if let (Some(c), Some(at)) = (known, seat.filter(|at| at.is_finite())) {
                (c.anchor, c.anchor_ahead) = (at.z, at.y);
            }
            self.anchor = None;
            self.sat_anew();
            self.now = self.wanted(model, set);
            self.glide = None;
            self.base = self.now;
        } else if anew {
            self.base = self.now;
        }
    }

    /// One call seated: the loose part on its way to what is wanted. `may`: it may begin to move (the
    /// vehicle is slow). `leaves`: the character gets out, and the eye point follows its head.
    pub fn go(&mut self, now_us: u64, set: &Set, may: bool, leaves: bool) -> Vec3 {
        let to = if leaves {
            self.base
        } else {
            self.wanted(self.of.1, set)
        };
        // Out now: not to the end of a longer way first.
        if leaves && self.glide.is_some_and(|g| g.end() != to) {
            self.glide = None;
        }
        if let Some(g) = self.glide {
            let t = now_us.saturating_sub(g.since_us) as f32 / 1e6 / g.long_s;
            if t >= 1.0 {
                self.now = g.end();
                self.glide = None;
            } else {
                // Without a jerk at either end.
                let s = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
                self.now = [g.from[0] + g.by[0] * s, g.from[1] + g.by[1] * s];
            }
            return self.loose();
        }
        let by = [to[0] - self.now[0], to[1] - self.now[1]];
        let far = by[0].abs().max(by[1].abs());
        if far > SAME_M && (may || leaves) {
            // (Its fastest, in the middle, is 1.875 times the mean.)
            let (mps, least, most) = if self.blends {
                GLIDE_IN
            } else if self.fast {
                GLIDE_FAST
            } else {
                GLIDE
            };
            let long = (1.875 * far / mps).clamp(least, most);
            self.glide = Some(Glide {
                from: self.now,
                by,
                since_us: now_us,
                long_s: if leaves { 0.8 } else { long },
            });
        }
        self.loose()
    }

    /// One call in a vehicle: where the seat's anchor is now. The wheel is where it was, so the correction
    /// of a model measured is from there; and while the anchor goes, the eyes stay where they are.
    fn follow(&mut self, s: &Seen, set: &Set) {
        let (true, Some(a)) = (s.rests && s.model != 0, s.anchor) else {
            self.anchor = None;
            return;
        };
        let was = self.anchor.replace(a);
        let Some(c) = self.cars.iter_mut().find(|c| c.model == s.model) else {
            return;
        };
        (c.anchor, c.anchor_ahead) = (a.z, a.y);
        let went = a - was.unwrap_or(a);
        if set.on && self.of.1 == s.model && (s.coming || went.length() < HOLD_M) {
            let far = c.ahead.is_some() && set.reach > 0.0;
            let by = [if far { went.y } else { 0.0 }, went.z];
            for (k, by) in by.into_iter().enumerate() {
                self.now[k] -= by;
                if let Some(g) = self.glide.as_mut() {
                    g.from[k] -= by;
                }
            }
            let meant = self.wanted(s.model, set)[1];
            let back = self.now[1].clamp(meant - HOLD_MOST_M, meant + HOLD_MOST_M) - self.now[1];
            // (No more than the anchor itself went in this call: the eyes go with it then, and never by a step
            // of their own, as where a wheel just measured is further off.)
            let back = back.clamp(-went.z.abs(), went.z.abs());
            if back != 0.0 && back.is_finite() {
                self.now[1] += back;
                if let Some(g) = self.glide.as_mut() {
                    g.from[1] += back;
                }
            }
        }
    }

    /// One call in a vehicle: a look is asked of the host when one is due, and its answer taken.
    /// `wheels`: how many the vehicle has (asked once for each: a boat has none). A line for the log
    /// when a car is measured, or when no wheel is found in it.
    pub fn look(&mut self, s: &Seen, set: &Set, wheels: impl FnOnce() -> i32) -> Option<String> {
        if s.veh != self.veh {
            self.veh = s.veh;
            self.wheels = s.veh != 0 && wheels() >= 3;
            (self.ask, self.looks, self.many, self.lost) = (0, 0, 0, 0);
            self.why = [0; WHY.len()];
            self.checking = false;
        }
        self.head = if s.head_up.is_finite() {
            s.head_up
        } else {
            0.0
        };
        // (Where the camera is attached, and for how long.)
        if (s.cam - self.cam).length() > 0.0005 {
            self.cam = s.cam;
            self.cam_us = s.now_us;
        }
        self.follow(s, set);
        let known = self.car(s.model).is_some();
        let dt = s.now_us.saturating_sub(self.seen_us) as f32 / 1e6;
        self.seen_us = s.now_us;
        if known && s.rests && !s.coming && s.speed > SLOW_MPS {
            self.drove += dt.min(0.1);
        }
        // Driven for a while: once more, for the height as it is in the picture.
        if known && self.drove >= CHECK_S && !self.checked && !self.checking {
            self.checking = true;
            (self.ask, self.looks, self.many, self.lost) = (0, 0, 0, 0);
            self.why = [0; WHY.len()];
        }
        let b = block();
        let wants = set.on
            && s.rests
            && self.wheels
            && s.model != 0
            && (!known || self.checking)
            && self.lost < LOST_MOST
            && self.glide.is_none()
            && s.now_us.saturating_sub(self.cam_us) > HELD_US;
        let (true, Some(anchor)) = (wants && b != 0, s.anchor) else {
            self.ask = 0;
            rest();
            return None;
        };
        for (w, v) in WITH
            .iter()
            .zip([s.eye, s.ahead, s.up, s.off].iter().flat_map(each))
        {
            w.store(v.to_bits(), Ordering::Relaxed);
        }
        TELLS.store(1, Ordering::Release);
        if self.ask == 0 || rd(b, ASK) == 0 {
            self.ask = 0;
            if self.due(s.now_us) {
                // (A mod loaded again goes on from the host's last number.)
                self.last = self.last.max(rd(b, ANSWER)).wrapping_add(1).max(1);
                (self.ask, self.asked_us) = (self.last, s.now_us);
                wr(b, ASK, self.ask);
            }
            return None;
        }
        if rd(b, ANSWER) != self.ask {
            if s.now_us.saturating_sub(self.asked_us) > LOST_US {
                self.ask = 0;
                self.lost += 1;
                if self.lost == LOST_MOST && !self.checking {
                    return Some(String::from(
                        "veh_eye_wheel: the host answers no look for the steering wheel (is there no depth?): the eyes stay by Seat height alone",
                    ));
                }
            }
            return None;
        }
        fence(Ordering::SeqCst);
        self.ask = 0;
        self.lost = 0;
        let f = |off: usize| f32::from_bits(rd(b, off));
        let look = match rd(b, 16) {
            1 => Look::Rim {
                rim: f(28),
                roof: Some(f(32)).filter(|r| r.is_finite() && *r < NO_ROOF),
                ahead: f(24),
            },
            n => Look::None((n as usize).saturating_sub(2).min(WHY.len() - 1)),
        };
        self.take(look, s.model, anchor, set)
    }

    /// Whether another look is due.
    fn due(&self, now_us: u64) -> bool {
        let every = if self.looks < FIRST && !self.checking {
            FIRST_US
        } else if self.looks < MANY {
            EVERY_US
        } else {
            SELDOM_US
        };
        self.asked_us == 0 || now_us.saturating_sub(self.asked_us) >= every
    }

    /// One answer: with enough that agree the model is measured.
    fn take(&mut self, look: Look, model: usize, at: Vec3, set: &Set) -> Option<String> {
        let anchor = at.z;
        self.looks = self.looks.saturating_add(1);
        match look {
            Look::Rim { rim, roof, ahead } if RIM_M.contains(&(rim - anchor)) => {
                self.got[self.many % KEEP] = (rim, roof, ahead);
                self.heads[self.many % KEEP] = self.head;
                self.many += 1;
            }
            Look::Rim { .. } => self.why[WHY.len() - 1] += 1,
            Look::None(why) => self.why[why] += 1,
        }
        if self.checking {
            return self.again(model, anchor, set);
        }
        if let Some(((rim, roof, ahead), n)) = agreed(&self.got[..self.many.min(KEEP)]) {
            let car = Car {
                model,
                rim,
                roof,
                anchor,
                ahead,
                anchor_ahead: at.y,
            };
            self.cars[self.next % EyeWheel::CARS] = car;
            self.next += 1;
            self.drove = 0.0;
            let (by, held) = car.correction(set.below, set.up);
            return Some(format!(
                "veh_eye_wheel: this car's steering wheel is measured: the top of its rim is {:.1} cm {} the eyes as the head alone has them ({n} of {} looks agree; the roof {}): the eyes go {:.1} cm {}{}, and Seat height ({:.1} cm) comes on top; {}",
                (anchor - rim).abs() * 100.0,
                if rim <= anchor { "below" } else { "above" },
                self.looks,
                roof.map_or(String::from("not seen"), |r| format!(
                    "{:.0} cm above them",
                    (r - anchor) * 100.0
                )),
                by.abs() * 100.0,
                if by < 0.0 { "down" } else { "up" },
                match held {
                    Held::No => "",
                    Held::Limit => " (no further: the limit)",
                    Held::Roof => " (no further: the roof)",
                },
                set.up * 100.0,
                match ahead {
                    None => String::from(
                        "the looks do not agree on how far ahead it is: that stays by Seat forward alone"
                    ),
                    Some(a) => format!(
                        "it is {:.1} cm ahead of the head ({:.3} against {:.3}): the eyes go {:.1} cm ahead{}, and Seat forward comes on top",
                        (a - at.y) * 100.0,
                        a,
                        at.y,
                        car.nearer(set.reach) * 100.0,
                        if set.reach > 0.0 {
                            ""
                        } else {
                            " (veh_eye_reach is off)"
                        },
                    ),
                },
            ));
        }
        (self.looks == MANY).then(|| {
            let mut line = format!("veh_eye_wheel: no steering wheel made out in {MANY} looks in this vehicle ({} rims that do not agree", self.many);
            for (n, why) in self.why.iter().zip(WHY) {
                line.push_str(&format!(", {n} {why}"));
            }
            line.push_str("): the eyes stay by Seat height alone; now looked for more seldom");
            line
        })
    }

    /// Looked at again, once in a ride: how high over the rim the eyes are in the picture, the player's
    /// own height in the seat with it, against what is meant. What is off by more than [`CHECK_M`] is put
    /// right.
    fn again(&mut self, model: usize, anchor: f32, set: &Set) -> Option<String> {
        let seen = self.many.min(KEEP);
        let found = agreed(&self.got[..seen]);
        if found.is_none() && self.looks < CHECK_LOOKS {
            return None;
        }
        (self.checking, self.checked) = (false, true);
        let Some(((rim, roof, ahead), n)) = found else {
            return Some(format!(
                "veh_eye_wheel: looked at again after some driving: {} looks do not agree on the steering wheel: the eyes stay as they are",
                self.looks
            ));
        };
        self.good = Some(model);
        let mut heads = self.heads;
        let heads = &mut heads[..seen];
        heads.sort_unstable_by(f32::total_cmp);
        let head = heads[seen / 2];
        let still = heads[seen - 1] - heads[0] < SLUMP_STILL_M;
        let over = anchor + self.now[1] + set.up + head - rim;
        let meant = set.below + set.up;
        let off = (over - meant).abs() > CHECK_M;
        if off {
            let known = self.cars.iter_mut().find(|c| c.model == model);
            if let Some(c) = known.filter(|c| (c.rim - rim).abs() > ALIKE_M) {
                c.rim = rim;
                c.roof = roof.or(c.roof);
                c.ahead = ahead.or(c.ahead);
            }
            if still {
                self.extra = (-head).clamp(-SLUMP_M, SLUMP_M);
            }
        }
        let by = self.wanted(model, set)[1] - self.now[1];
        Some(format!(
            "veh_eye_wheel: looked at again after some driving ({n} of {} looks agree): the top of the rim is {:.1} cm below the eyes in the picture, {:.1} cm is meant; the headset {:.1} cm {} its zero in this seat{}: {}",
            self.looks,
            over * 100.0,
            meant * 100.0,
            head.abs() * 100.0,
            if head < 0.0 { "below" } else { "above" },
            if still { "" } else { " (not still: not counted)" },
            if off {
                format!(
                    "the eyes go {:.1} cm {}, slowly",
                    by.abs() * 100.0,
                    if by < 0.0 { "down" } else { "up" }
                )
            } else {
                String::from("left as it is")
            }
        ))
    }
}

fn each(v: &Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// What the looks agree on: the rim's top, the roof, and how far ahead the rim is.
type Agreed = (f32, Option<f32>, Option<f32>);

/// The largest lot of sorted numbers that lie within `tol` of each other.
fn alike(all: &[f32], tol: f32) -> core::ops::Range<usize> {
    let (mut from, mut best) = (0, 0..0);
    for to in 0..all.len() {
        while all[to] - all[from] > tol {
            from += 1;
        }
        if to + 1 - from > best.len() {
            best = from..to + 1;
        }
    }
    best
}

/// The height most of the looks agree on, if [`AGREE`] of them do, the roof's with them; how far ahead
/// the rim is, if as many of those agree on that; and how many.
fn agreed(got: &[Rim]) -> Option<(Agreed, usize)> {
    let mut all = [(0.0f32, None, 0.0f32); KEEP];
    let all = &mut all[..got.len().min(KEEP)];
    all.copy_from_slice(&got[..all.len()]);
    all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut high = [0f32; KEEP];
    for (h, g) in high.iter_mut().zip(all.iter()) {
        *h = g.0;
    }
    let on = &all[alike(&high[..all.len()], ALIKE_M)];
    if on.len() < AGREE {
        return None;
    }
    let mut roofs = [0f32; KEEP];
    let mut n = 0;
    for r in on.iter().filter_map(|g| g.1) {
        roofs[n] = r;
        n += 1;
    }
    roofs[..n].sort_unstable_by(f32::total_cmp);
    // (Seen in some of them: the lower ones count, to be safe.)
    let roof = (n > 0).then(|| roofs[(n - 1) / 2]);
    let mut far = [0f32; KEEP];
    let mut m = 0;
    for a in on.iter().map(|g| g.2).filter(|a| a.is_finite()) {
        far[m] = a;
        m += 1;
    }
    far[..m].sort_unstable_by(f32::total_cmp);
    let lot = &far[alike(&far[..m], AHEAD_ALIKE_M)];
    let ahead = (lot.len() >= AGREE).then(|| lot[lot.len() / 2]);
    Some(((on[on.len() / 2].0, roof, ahead), on.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: Set = Set {
        on: true,
        below: 0.055,
        up: 0.0,
        reach: 0.0,
    };
    const VAN: usize = 0x1000;
    /// The anchor of a seat (m), as the log has it.
    const ANCHOR: f32 = 0.48;
    const AT: Vec3 = Vec3::new(0.0, 0.02, ANCHOR);

    fn rim(under: f32) -> Look {
        Look::Rim {
            rim: ANCHOR - under,
            roof: Some(ANCHOR + 0.21),
            ahead: 0.50,
        }
    }

    fn measured(w: &mut EyeWheel, model: usize, under: f32) -> String {
        for _ in 0..AGREE - 1 {
            assert_eq!(w.take(rim(under), model, AT, &SET), None);
        }
        w.take(rim(under), model, AT, &SET).unwrap()
    }

    /// At the wheel, the camera still attached beside the seat's eye point.
    const SEEN: Seen = Seen {
        now_us: 1_000_000,
        veh: 0x5000,
        model: VAN,
        rests: true,
        coming: false,
        anchor: Some(AT),
        eye: AT,
        cam: Vec3::new(0.0, 0.10, ANCHOR + 0.04),
        off: Vec3::new(0.0, 0.08, 0.04),
        ahead: Vec3::new(0.0, 1.0, 0.0),
        up: Vec3::new(0.0, 0.0, 1.0),
        head_up: 0.0,
        speed: 0.0,
    };

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_rim_goes_under_the_eyes_and_seat_height_on_top() {
        // The minivan: the rim 0.9 cm over the eyes at 0. And run 43's car: 2.4 cm under them.
        for (under, by) in [(-0.009, 0.064), (0.024, 0.031), (0.085, -0.030)] {
            let car = Car {
                model: 1,
                rim: ANCHOR - under,
                roof: None,
                anchor: ANCHOR,
                ahead: None,
                anchor_ahead: 0.0,
            };
            assert!(near(car.correction(0.055, 0.0).0, by));
            // What the player adds does not change it: it comes on top.
            assert!(near(car.correction(0.055, 0.03).0, by));
            assert!(near(car.correction(0.075, 0.0).0, by + 0.02));
        }
    }

    #[test]
    fn the_correction_has_its_limits() {
        let car = |under: f32, roof: Option<f32>| Car {
            model: 1,
            rim: ANCHOR - under,
            roof: roof.map(|r| ANCHOR + r),
            anchor: ANCHOR,
            ahead: None,
            anchor_ahead: 0.0,
        };
        let by = |under, roof, up| car(under, roof).correction(0.055, up);
        assert_eq!(by(0.20, None, 0.0), (LEAST_M, Held::Limit));
        assert_eq!(by(-0.20, None, 0.0), (MOST_M, Held::Limit));
        // Under the roof, counting what the player's own setting takes of the room.
        let (up, held) = by(-0.05, Some(0.15), 0.0);
        assert!(near(up, 0.07) && held == Held::Roof);
        let (up, held) = by(-0.05, Some(0.15), 0.05);
        assert!(near(up, 0.02) && held == Held::Roof);
        // No room at all: it does not go up, but it is not pushed down either.
        assert_eq!(by(-0.05, Some(0.05), 0.05), (0.0, Held::Roof));
        // Down is always free.
        assert!(near(by(0.10, Some(0.05), 0.05).0, -0.045));
        assert_eq!(by(f32::NAN, None, 0.0).0, 0.0);
    }

    #[test]
    fn a_car_is_measured_when_looks_agree() {
        let mut w = EyeWheel::NEW;
        // Something else taken for a rim now and then, each time elsewhere.
        for under in [0.20, 0.04, 0.10] {
            assert_eq!(w.take(rim(under), VAN, AT, &SET), None);
            assert_eq!(w.take(Look::None(1), VAN, AT, &SET), None);
        }
        assert_eq!(w.wanted(VAN, &SET)[1], 0.0);
        let line = measured(&mut w, VAN, -0.009);
        assert!(line.contains("0.9 cm above the eyes"), "{line}");
        assert!(line.contains("go 6.4 cm up,"), "{line}");
        assert!(near(w.wanted(VAN, &SET)[1], 0.064));
        // Switched off, and in another model: as before.
        assert_eq!(w.wanted(VAN, &Set { on: false, ..SET })[1], 0.0);
        assert_eq!(w.wanted(VAN + 8, &SET)[1], 0.0);
        assert_eq!(w.wanted(0, &SET)[1], 0.0);
    }

    #[test]
    fn looks_that_do_not_agree_are_no_measurement() {
        let mut w = EyeWheel::NEW;
        let mut lines = 0;
        for i in 0..MANY * 2 {
            let under = 0.02 + 0.03 * (i % 6) as f32;
            // (Twelve kept, two at each height.)
            lines += usize::from(w.take(rim(under), VAN, AT, &SET).is_some());
        }
        assert!(w.car(VAN).is_none());
        assert_eq!(lines, 1);
        // A rim where no wheel is: behind the knees, over the head.
        for _ in 0..8 {
            assert_eq!(w.take(rim(0.9), VAN, AT, &SET), None);
        }
        assert!(w.car(VAN).is_none());
        // Looked for more seldom from then on.
        w.asked_us = 1;
        assert!(!w.due(1 + EVERY_US) && w.due(1 + SELDOM_US));
    }

    #[test]
    fn it_glides_once_and_only_when_slow() {
        let mut w = EyeWheel::NEW;
        w.begin(1, VAN, true, None, &SET);
        measured(&mut w, VAN, -0.009);
        let mut now = 1_000_000;
        // Fast: nothing moves.
        for _ in 0..100 {
            now += 25_000;
            assert_eq!(w.go(now, &SET, false, false).z, 0.0);
        }
        let (mut was, mut fastest, mut calls) = (0.0, 0.0f32, 0);
        // Once begun it is ended, fast or not; it never goes back, and the attached part stays.
        while w.loose().z < 0.0639 {
            now += 25_000;
            let at = w.go(now, &SET, calls == 0, false).z;
            assert!(at >= was);
            fastest = fastest.max((at - was) / 0.025);
            was = at;
            calls += 1;
            assert!(calls < 400 && w.attached()[1] == 0.0);
        }
        assert!(
            fastest < 0.045 && calls > 60,
            "{fastest} m/s, {calls} calls"
        );
        for _ in 0..50 {
            now += 25_000;
            assert!(near(w.go(now, &SET, true, false).z, 0.064));
        }
    }

    #[test]
    fn a_known_car_has_its_height_from_the_start() {
        let mut w = EyeWheel::NEW;
        w.begin(1, VAN, true, None, &SET);
        measured(&mut w, VAN, -0.009);
        // (Not read for a call, or on foot: nothing changes.)
        w.begin(1, 0, true, None, &SET);
        assert_eq!(w.of, (1, VAN));
        // On to a car not known, and back.
        w.begin(2, VAN + 8, false, None, &SET);
        assert!(w.attached()[1] == 0.0 && w.loose().z == 0.0);
        w.begin(3, VAN, false, None, &SET);
        assert!(near(w.attached()[1], 0.064) && w.loose().z == 0.0);
        assert_eq!(w.go(1, &SET, true, false).z, 0.0);
    }

    /// (seatkeep.rs) Kept from another run of the game it is the same, once two rows of looks agree; and a wheel
    /// that is another one by now is put right slowly.
    #[test]
    fn a_wheel_kept_from_another_day_counts_from_the_start() {
        let mut first = EyeWheel::NEW;
        first.begin(1, VAN, true, Some(AT), &SET);
        measured(&mut first, VAN, -0.009);
        assert_eq!(first.take_good(), None);
        first.checking = true;
        (first.many, first.looks) = (0, 0);
        measured(&mut first, VAN, -0.009);
        let kept = first.take_good().unwrap();
        assert!(near(kept.rim, ANCHOR + 0.009) && first.take_good().is_none());

        let (mut w, other) = (EyeWheel::NEW, 0x2000);
        assert!(near(w.for_seat(other, AT, Some(kept), &SET)[1], 0.064));
        assert_eq!(w.for_seat(other, AT, None, &SET), [0.0; 2]);
        assert_eq!(
            w.for_seat(other, AT, Some(kept), &Set { on: false, ..SET }),
            [0.0; 2]
        );
        w.know(other, AT, kept);
        w.know(0, AT, kept);
        w.begin(1, other, false, Some(AT), &SET);
        assert!(near(w.attached()[1], 0.064) && w.loose().z == 0.0);
        // Another day's is not put over what was measured since.
        w.know(other, AT, Wheel { rim: 0.3, ..kept });
        assert!(near(w.wanted(other, &SET)[1], 0.064));
        // In truth it is 5 cm lower.
        w.checking = true;
        measured(&mut w, other, 0.041);
        assert!(near(w.take_good().unwrap().rim, ANCHOR - 0.041));
        assert!(w.loose().z == 0.0 && near(w.wanted(other, &SET)[1], 0.014));
        let (mut now, mut was) = (1_000_000, 0.0);
        for _ in 0..600 {
            now += 25_000;
            let z = w.go(now, &SET, true, false).z;
            assert!((z - was).abs() < 0.001, "{was} to {z}");
            was = z;
        }
        assert!(near(was, -0.05));
        w.forget();
        assert_eq!(w.for_seat(other, AT, None, &SET), [0.0; 2]);
    }

    /// On the way into the seat the correction is done within that way; later it is hardly seen to move.
    /// And a known car's height does not hang on where its seat was the last time.
    #[test]
    fn on_the_way_in_it_is_quick_and_later_slow() {
        let ends = |blends: bool, fast: bool| {
            let mut w = EyeWheel::NEW;
            w.begin(1, VAN, true, None, &SET);
            measured(&mut w, VAN, 0.115);
            (w.blends, w.fast) = (blends, fast);
            let (mut now, mut was, mut fastest) = (1_000_000u64, 0.0f32, 0.0f32);
            while !near(w.loose().z, -0.06) {
                now += 25_000;
                let at = w.go(now, &SET, true, false).z;
                fastest = fastest.max((was - at) / 0.025);
                was = at;
                assert!(now < 30_000_000);
            }
            ((now - 1_000_000) as f32 / 1e6, fastest)
        };
        let (soon, quick) = ends(true, false);
        assert!(soon < 1.1 && quick < 0.13, "{soon} {quick}");
        let (late, slow) = ends(false, false);
        assert!(late > 4.0 && slow < 0.027, "{late} {slow}");
        let (later, slower) = ends(false, true);
        assert!(later > 6.5 && slower < 0.017, "{later} {slower}");
        let mut w = EyeWheel::NEW;
        w.begin(1, VAN, true, None, &SET);
        measured(&mut w, VAN, 0.024);
        for (ins, z) in [(2, ANCHOR + 0.02), (3, ANCHOR - 0.03)] {
            w.begin(ins, VAN, true, Some(Vec3::new(0.0, 0.0, z)), &SET);
            assert!(near(z + w.attached()[1], ANCHOR + 0.031), "{z}");
        }
    }

    /// Run 52, the car taken at 761 s: measured with the eyes at the usual place of a seat, the rim 9.1 cm
    /// under them; then the seat's anchor went 7 cm down to the head, in a car that drove.
    #[test]
    fn the_eyes_do_not_go_down_with_the_seats_anchor() {
        let mut w = EyeWheel::NEW;
        w.begin(1, VAN, true, None, &SET);
        measured(&mut w, VAN, 0.091);
        w.fast = true;
        let (mut now, mut at, mut was) = (1_000_000u64, AT, ANCHOR);
        for i in 0..800 {
            now += 25_000;
            if i > 4 {
                at.z += (ANCHOR - 0.07 - at.z) * 0.07;
            }
            let s = Seen {
                anchor: Some(at),
                ..SEEN
            };
            w.follow(&s, &SET);
            let high = at.z + w.attached()[1] + w.go(now, &SET, true, false).z;
            assert!((high - was).abs() < 0.001, "{i}: {was} to {high}");
            was = high;
        }
        assert!((was - (ANCHOR - 0.091 + 0.055)).abs() < 0.003, "{was}");
        // Looked at again, the player 2.8 cm lower than at the seat's zero: that is put right, once.
        w.checking = true;
        (w.many, w.looks, w.head) = (0, 0, -0.028);
        let mut line = None;
        for _ in 0..AGREE {
            line = line.or(w.take(rim(0.091), VAN, at, &SET));
        }
        let line = line.unwrap();
        assert!(line.contains("5.5 cm is meant"), "{line}");
        assert!(line.contains("cm up, slowly"), "{line}");
        assert!(near(w.extra, 0.028) && w.checked && !w.checking);
        assert!(near(at.z + w.wanted(VAN, &SET)[1], ANCHOR - 0.036 + 0.028));
        // Little off, or a head that does not keep still: as it is.
        for heads in [[-0.010; AGREE], [0.0, 0.0, -0.04, -0.04]] {
            w.begin(w.of.0 + 1, VAN, true, Some(at), &SET);
            assert!(w.extra == 0.0 && !w.checked);
            w.checking = true;
            (w.many, w.looks) = (0, 0);
            for head in heads {
                w.head = head;
                w.take(rim(0.091), VAN, at, &SET);
            }
            assert!(w.checked && w.extra == 0.0);
        }
    }

    /// Run 66, 391 to 421 s: the wheel was measured with the anchor at 0.23, taken from a head that lay low; then
    /// the anchor went to the seat's 0.612, and the picture stayed 34 cm under it.
    #[test]
    fn the_eyes_go_with_an_anchor_that_was_far_too_low() {
        let mut w = EyeWheel::NEW;
        w.begin(1, VAN, true, None, &SET);
        let low = Vec3::new(0.0, -0.09, 0.23);
        for _ in 0..AGREE {
            let look = Look::Rim {
                rim: 0.133,
                roof: Some(0.34),
                ahead: 0.214,
            };
            w.take(look, VAN, low, &SET);
        }
        w.fast = true;
        let (mut now, mut at, mut was) = (1_000_000u64, low, low.z);
        for i in 0..800 {
            now += 25_000;
            if i > 100 {
                at.z += (0.612 - at.z) * 0.04;
            }
            let s = Seen {
                anchor: Some(at),
                ..SEEN
            };
            w.follow(&s, &SET);
            let high = at.z + w.attached()[1] + w.go(now, &SET, true, false).z;
            assert!(at.z - high < 0.21, "{i}: {high} under {}", at.z);
            assert!((high - was).abs() < 0.017, "{i}: {was} to {high}");
            was = high;
        }
        assert!((was - (0.612 + LEAST_M)).abs() < 0.003, "{was}");
        // Held elsewhere nothing of it is drawn, and it is still there after.
        let loose = w.rest_of_it();
        w.halt();
        assert_eq!(w.loose(), Vec3::new(0.0, 0.0, 0.0));
        w.quiet = false;
        assert_eq!(w.loose(), loose);
    }

    /// (`veh_eye_reach`) The seat learnt 8 cm further ahead or back: the wheel stays where it was from
    /// the eyes, and the height is what it was without it.
    #[test]
    fn the_wheel_is_as_far_ahead_each_time() {
        const REACH: Set = Set { reach: 0.52, ..SET };
        let mut w = EyeWheel::NEW;
        let seat = |y: f32| Vec3::new(0.0, y, ANCHOR);
        w.begin(1, VAN, true, Some(seat(0.146)), &REACH);
        let look = |ahead: f32| Look::Rim {
            rim: ANCHOR + 0.009,
            roof: None,
            ahead,
        };
        let mut line = None;
        for ahead in [0.600, 0.590, 0.612, 0.604] {
            line = line.or(w.take(look(ahead), VAN, seat(0.146), &REACH));
        }
        let line = line.unwrap();
        assert!(line.contains("the eyes go -6.2 cm ahead"), "{line}");
        let [y, z] = w.wanted(VAN, &REACH);
        assert!(near(y, 0.604 - 0.52 - 0.146) && near(z, w.wanted(VAN, &SET)[1]));
        assert_eq!(w.wanted(VAN, &SET)[0], 0.0);
        // The next times the seat is elsewhere: the eyes are in the same place from the start.
        for (ins, at) in [(2, 0.081), (3, 0.121), (4, 0.03)] {
            w.begin(ins, VAN, true, Some(seat(at)), &REACH);
            assert!(near(at + w.attached()[0], 0.084), "{at}");
            assert!(w.loose().length() == 0.0);
        }
        // No further than the limit.
        w.begin(5, VAN, true, Some(seat(-0.085)), &REACH);
        assert_eq!(w.attached()[0], REACH_M);
        // Looks that agree on the height alone: the height alone.
        let mut w = EyeWheel::NEW;
        for (i, ahead) in [0.40, 0.45, 0.50, 0.55].into_iter().enumerate() {
            let line = w.take(look(ahead), VAN, seat(0.0), &REACH);
            assert_eq!(line.is_some(), i == 3);
        }
        assert_eq!(w.wanted(VAN, &REACH)[0], 0.0);
        assert!(near(w.wanted(VAN, &REACH)[1], 0.064));
    }

    /// The camera attached anew in the middle of a ride: the eyes do not move by it.
    #[test]
    fn a_new_attachment_takes_up_what_is_drawn() {
        let mut w = EyeWheel::NEW;
        w.begin(1, VAN, true, None, &SET);
        measured(&mut w, VAN, -0.009);
        w.go(1_000_000, &SET, true, false);
        w.go(2_200_000, &SET, true, false);
        let drawn = w.attached()[1] + w.loose().z;
        assert!(drawn > 0.005 && drawn < 0.06);
        w.begin(1, VAN, false, None, &SET);
        assert_eq!(w.attached()[1], 0.0);
        w.begin(1, VAN, true, None, &SET);
        assert!(near(w.attached()[1], drawn) && w.loose().z == 0.0);
        w.go(9_000_000, &SET, true, false);
        assert!(near(w.attached()[1] + w.loose().z, 0.064));
        // Getting out the loose part goes back to where the camera is.
        w.go(9_100_000, &SET, false, true);
        w.go(10_000_000, &SET, false, true);
        assert!(w.loose().z.abs() < 1e-4);
    }

    /// The host's side as the block has it: asked, told of each frame, answered. And nothing at all is
    /// asked in what has no car's wheels, without rest, or with the setting off.
    #[test]
    fn the_host_is_asked_only_at_the_wheel_of_a_car() {
        let mem: &'static mut [u32] = alloc::vec![0u32; SIZE / 4].leak();
        let b = mem.as_ptr() as usize;
        set_block(b);
        let seen = SEEN;
        let run = |w: &mut EyeWheel, s: Seen, set: Set, wheels: i32, from: u64| {
            for i in 0..100 {
                let now_us = from + i * 25_000;
                w.look(&Seen { now_us, ..s }, &set, || wheels);
            }
        };
        // No block of the host's (an older one): nothing.
        let mut w = EyeWheel::NEW;
        run(&mut w, seen, SET, 4, 1_000_000);
        assert_eq!(rd(b, ASK), 0);
        (mem[0], mem[1]) = (MAGIC, VERSION);
        let boat = (seen, SET, 0);
        let bike = (
            Seen {
                rests: false,
                ..seen
            },
            SET,
            2,
        );
        let off = (seen, Set { on: false, ..SET }, 4);
        for (s, set, wheels) in [boat, bike, off] {
            let mut w = EyeWheel::NEW;
            run(&mut w, s, set, wheels, 1_000_000);
            frame(5, [0.0; 3]);
            assert!(rd(b, ASK) == 0 && rd(b, HEAD + 5 * SLOT) == 0);
            assert!(w.go(5_000_000, &set, true, false).z == 0.0 && w.attached()[1] == 0.0);
        }
        // A car: asked, and once more only when answered.
        let mut w = EyeWheel::NEW;
        run(&mut w, seen, SET, 4, 1_000_000);
        assert_eq!(rd(b, ASK), 1);
        frame(13, [0.01, 0.02, 0.03]);
        let slot = HEAD + 5 * SLOT;
        assert_eq!(rd(b, slot), 13);
        assert_eq!(rd(b, slot + 12), ANCHOR.to_bits());
        // (What the picture was moved by is told from the seat's eye point, not from the camera's.)
        assert_eq!(rd(b, slot + 20), (0.02f32 + 0.08).to_bits());
        assert_eq!(rd(b, slot + 24), (0.03f32 + 0.04).to_bits());
        assert_eq!(rd(b, slot + 32), 1.0f32.to_bits());
        assert_eq!(rd(b, slot + 48), 1.0f32.to_bits());
        let (mut now_us, mut line) = (4_000_000, None);
        for _ in 0..1000 {
            now_us += 25_000;
            let ask = rd(b, ASK);
            if ask != 0 && ask != rd(b, ANSWER) {
                wr(b, 16, 1);
                wr(b, 24, 0.50f32.to_bits());
                wr(b, 28, (ANCHOR + 0.009).to_bits());
                wr(b, 32, NO_ROOF.to_bits());
                wr(b, ANSWER, ask);
            }
            line = line.or(w.look(&Seen { now_us, ..seen }, &SET, || 4));
        }
        let line = line.unwrap();
        assert!(
            line.contains("4 of 4 looks agree; the roof not seen"),
            "{line}"
        );
        // The character sits 3 cm lower the next time: the eyes are where they were over the rim.
        assert!(near(w.wanted(VAN, &SET)[1], 0.064));
        let lower = Seen {
            anchor: Some(Vec3::new(0.0, 0.02, ANCHOR - 0.03)),
            now_us,
            ..seen
        };
        w.look(&lower, &SET, || 4);
        assert!(near(w.wanted(VAN, &SET)[1], 0.094));
        // Measured: no more looks, no more frames.
        assert_eq!((rd(b, ANSWER), rd(b, ASK)), (4, 0));
        frame(14, [0.0; 3]);
        assert_eq!(rd(b, HEAD + 6 * SLOT), 0);
        set_block(0);
    }
}
