//! Through a vehicle's door with a calm view.
//!
//! Getting in and out, the game moves the character by its animation: its own place goes up to
//! 2 m/s in bursts while its speed still reads 0, and a camera attached to it goes along (runs 41
//! and 42: 6 to 10 cm in one picture, for half a second and more, before the character even counts
//! as in the vehicle). While the character is not drawn the view need not follow that: here it
//! has a place of its own ([`Glide`]) that goes after where it should end with limits on its
//! speed, on how fast the speed changes and on how fast that change comes, so it starts and ends
//! gently. Only the place. The headset's turn is no input here at all, and its movement is added
//! on top one to one ([`Glide::head`]), never smoothed.
//!
//! [`Leave`] says when the character is getting out (`veh_exit_unseen`): from the button to the
//! moment the player can walk. Whatever goes wrong ends it, and so does time.
//!
//! This file holds the arithmetic (tested); lib.rs wires it into the hook calls.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::car::{in_frame, to_frame};
use viper_rt::math::Vec3;

const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);

/// How the view may move: its speed (m/s), the change of it (m/s2), and the change of that (m/s3).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub speed: f32,
    pub accel: f32,
    pub jerk: f32,
}

/// The way through the door: some 1.2 m, 2 to 2.5 s with both gentle ends. (Slower, the view
/// would be outside the car long after the character sits in it.)
pub const WAY: Limits = Limits {
    speed: 1.0,
    accel: 1.6,
    jerk: 8.0,
};
/// The same with the character ahead of the view (entryway.rs `Lead`): from the door's opening to the seat the
/// game takes 1.2 s most of the time. No faster than a walk, and eased in at the end by this (1/s) more.
pub const BRISK: Limits = Limits {
    speed: 1.6,
    accel: 5.0,
    jerk: 40.0,
};
const BRISK_RATE: f32 = 2.5;
/// Outside the car, until the character stands.
pub const CLIMB: Limits = Limits {
    speed: 1.3,
    accel: 2.0,
    jerk: 10.0,
};
/// Small moves once it is there: down to the wires and up, a seat put right.
pub const SMALL: Limits = Limits {
    speed: 0.25,
    accel: 0.5,
    jerk: 3.0,
};
/// Further than this (m) from where it goes it is not there any more: the character was still on its way
/// into the seat as the view reached its place. (Down to the wires and up is 0.19 m, and a little more to
/// where the head sits in a seat not known.)
const THERE_NO_MORE_M: f32 = 0.35;
/// The player walks off, or something ended it: what is left goes quickly.
pub const QUICK: Limits = Limits {
    speed: 2.5,
    accel: 6.0,
    jerk: 40.0,
};
/// Out of the car and the player walks off at once: what is left goes on top of the walk, about as briskly
/// as a walk begins. (Run 54, with [`QUICK`]: "slight jump when getting out of a vehicle".)
pub const FOLLOW: Limits = Limits {
    speed: 1.2,
    accel: 2.5,
    jerk: 14.0,
};
/// ... and faster the more the character runs, over this speed (m/s), by these for each m/s: its speed, its
/// change, the change of that, and [`RATE`]. (Run 61: "it lags behind a bit when you immediately sprint".)
const WALK_MPS: f32 = 1.7;
const RUN: [f32; 4] = [1.2, 2.6, 30.0, 0.8];
/// How it eases in at the end: its speed is at most this (1/s) times what is left.
const RATE: f32 = 2.5;
/// The speed is brought to the wanted one over this long (s), within the limits.
const LAG_S: f32 = 0.10;
/// Long calls are gone through in steps no longer than this (s).
const STEP_S: f32 = 0.012;

/// A frame of reference: the world's (`id` 0), or a vehicle's (its address).
#[derive(Clone, Copy, Debug)]
pub struct Axes {
    pub id: usize,
    pub at: Vec3,
    pub b: [Vec3; 3],
}

impl Axes {
    pub const WORLD: Axes = Axes {
        id: 0,
        at: ZERO,
        b: [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ],
    };

    /// A world place in these axes, and back.
    pub fn to(&self, w: Vec3) -> Vec3 {
        to_frame(self.b, w - self.at)
    }

    pub fn from(&self, p: Vec3) -> Vec3 {
        self.at + in_frame(self.b, p)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The view is where the rest of the mod has it.
    Off,
    /// On its way into the seat, or out of it.
    In,
    Out,
    /// (tool.rs) Held before a slim jim, or the phone that copies a key, at a locked door.
    Tool,
    /// Over: what was left between the two goes away by degrees.
    Back,
}

/// Further than this (m) from where it goes, the character stays undrawn a little longer: the
/// view would see it from outside, or from inside its neck.
const SHOW_IN_M: f32 = 0.25;
const SHOW_OUT_M: f32 = 0.15;
/// ... but no longer than this (us) after the character sat, or could walk.
const SHOW_IN_US: u64 = 500_000;
const SHOW_OUT_US: u64 = 1_200_000;
/// The speed of the mod's own view is taken over this long (s); faster than this (m/s) it was put
/// somewhere else.
const OTHER_TAU_S: f32 = 0.06;
const OTHER_MOST: f32 = 6.0;
/// What is left between the two is never more than this (m): the viewport moves no picture much further.
const LEFT_MOST_M: f32 = 1.5;
/// A headset that moved this far (m) in one call was taken anew somewhere else.
const HEAD_JUMP_M: f32 = 0.30;
/// Faster than this (m/s) is a movement, for the count in the log.
const MOVING: f32 = 0.05;

/// What the way was, for the log: separate movements, its length (m), the most of its speed and
/// of the speed's change, the most of the character's own speed, and how long it took (us).
#[derive(Clone, Copy, Debug)]
pub struct Told {
    pub moves: u32,
    pub path: f32,
    pub speed: f32,
    pub accel: f32,
    pub root_speed: f32,
    pub us: u64,
}

/// The view's own place. All places are in `ax`, a vehicle's axes while the character is in one.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    kind: Kind,
    ax: Axes,
    /// Where it is, without the headset's movement since it began. With [`Kind::Back`]: what is
    /// left between the two views (a way, no place: it turns with the vehicle).
    p: Vec3,
    vel: Vec3,
    acc: Vec3,
    /// What the headset moved since it began, one to one, and its place at the last call.
    head: Vec3,
    raw: Option<[f32; 3]>,
    /// `head` less the headset's part of the other view: what the place it goes to is corrected
    /// by, so that the two views are the same when it is over.
    sub: Vec3,
    /// At the start: the eye from the character's own place, that place, and the eye.
    rel: Vec3,
    root0: Vec3,
    eye0: Vec3,
    far: f32,
    there: bool,
    quick: bool,
    follow: bool,
    /// ... and by how much the character runs then (m/s over a walk).
    runs: f32,
    /// Getting in: how much of [`BRISK`] is asked for, and is used at this call (0 to 1).
    hurry: f32,
    brisk: f32,
    may_hide: bool,
    began: u64,
    ended: u64,
    busy_us: u64,
    last: u64,
    last_root: Option<Vec3>,
    /// The mod's own view without the headset's part (in the axes): where it was and when (us), and how
    /// fast it goes ([`Glide::beside`]).
    other: Option<(Vec3, u64)>,
    other_vel: Vec3,
    /// Over, on foot: what is left is never lower than this (m, up): the view goes under neither of the two
    /// heights it goes between.
    low: f32,
    moving: bool,
    told: Told,
}

impl Glide {
    pub const NEW: Glide = Glide {
        kind: Kind::Off,
        ax: Axes::WORLD,
        p: ZERO,
        vel: ZERO,
        acc: ZERO,
        head: ZERO,
        raw: None,
        sub: ZERO,
        rel: ZERO,
        root0: ZERO,
        eye0: ZERO,
        far: 0.0,
        there: false,
        quick: false,
        follow: false,
        runs: 0.0,
        hurry: 0.0,
        brisk: 0.0,
        may_hide: false,
        began: 0,
        ended: 0,
        busy_us: 0,
        last: 0,
        last_root: None,
        other: None,
        other_vel: ZERO,
        low: f32::MIN,
        moving: false,
        told: Told {
            moves: 0,
            path: 0.0,
            speed: 0.0,
            accel: 0.0,
            root_speed: 0.0,
            us: 0,
        },
    };

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The view is its own now.
    pub fn on(&self) -> bool {
        matches!(self.kind, Kind::In | Kind::Out | Kind::Tool)
    }

    /// It begins where the picture is: `view` (world), of which `lean` is the headset's part;
    /// `root`: the character's own place. Begun anew on its way, it goes on as fast as it was.
    pub fn begin(&mut self, kind: Kind, view: Vec3, lean: Vec3, root: Vec3, ax: Axes, now_us: u64) {
        if !self.on() {
            self.vel = ZERO;
            self.acc = ZERO;
            self.raw = None;
            self.other = None;
            self.other_vel = ZERO;
        }
        self.frame(ax);
        self.kind = kind;
        self.p = ax.to(view);
        self.head = ZERO;
        self.sub = to_frame(ax.b, lean) * -1.0;
        self.eye0 = ax.to(view - lean);
        self.root0 = ax.to(root);
        self.rel = self.eye0 - self.root0;
        self.far = 0.0;
        self.there = false;
        self.quick = false;
        self.follow = false;
        self.runs = 0.0;
        self.hurry = 0.0;
        self.may_hide = true;
        self.began = now_us;
        self.busy_us = now_us;
        self.last = now_us;
        self.last_root = None;
        self.moving = false;
        self.told = Glide::NEW.told;
    }

    /// The axes of this call. Another frame: everything goes over to it, the picture unmoved.
    pub fn frame(&mut self, ax: Axes) {
        if self.on() && ax.id != self.ax.id {
            let old = self.ax;
            let turn = |v: Vec3| to_frame(ax.b, in_frame(old.b, v));
            let place = |p: Vec3| ax.to(old.from(p));
            self.p = place(self.p);
            self.root0 = place(self.root0);
            self.eye0 = place(self.eye0);
            self.vel = turn(self.vel);
            self.acc = turn(self.acc);
            self.head = turn(self.head);
            self.sub = turn(self.sub);
            self.rel = turn(self.rel);
            self.other_vel = turn(self.other_vel);
            self.other = None;
            self.last_root = None;
        } else if self.kind == Kind::Back && ax.id != self.ax.id {
            let old = self.ax.b;
            let turn = |v: Vec3| to_frame(ax.b, in_frame(old, v));
            self.p = turn(self.p);
            self.vel = turn(self.vel);
            self.acc = turn(self.acc);
        }
        self.ax = ax;
    }

    /// The headset at this call: `raw`, its place in the room (`None`: not told), `world` how a
    /// step in the room reads in the world now, `lean` its part of the other view (world; `None`:
    /// not known now, as it was). Step by step, so a view turned at once (out of the door) does
    /// not swing the place about.
    pub fn head(
        &mut self,
        raw: Option<[f32; 3]>,
        world: impl Fn([f32; 3]) -> Vec3,
        lean: Option<Vec3>,
    ) {
        if let (Some(now), Some(was)) = (raw, self.raw) {
            let d = world([now[0] - was[0], now[1] - was[1], now[2] - was[2]]);
            if d.is_finite() && d.length() < HEAD_JUMP_M {
                self.head = self.head + to_frame(self.ax.b, d);
            }
        }
        self.raw = raw;
        if let Some(l) = lean.filter(|l| l.is_finite()) {
            self.sub = self.head - to_frame(self.ax.b, l);
        }
    }

    /// One call while it is on: `other` is the mod's own view without the headset's part (world). How fast
    /// that goes is what the way ends with.
    pub fn beside(&mut self, other: Vec3, now_us: u64) {
        if !self.on() || !other.is_finite() {
            return;
        }
        let at = self.ax.to(other);
        if let Some((was, us)) = self.other {
            let dt = now_us.saturating_sub(us) as f32 / 1e6;
            if dt <= 0.004 {
                return;
            }
            let v = (at - was) * (1.0 / dt);
            // (Attached somewhere else meanwhile: no speed of the character's.)
            if v.length() < OTHER_MOST {
                let k = 1.0 - libm::expf(-dt / OTHER_TAU_S);
                self.other_vel = self.other_vel + (v - self.other_vel) * k;
            }
        }
        self.other = Some((at, now_us));
    }

    /// Getting in, on foot: the eye as it was when it began, over the character's own place
    /// `root` (world).
    pub fn eye_in(&self, root: Vec3) -> Vec3 {
        self.ax.to(root) + self.rel
    }

    /// Going to `seat` (a place in the axes) with the view still beside it and higher: down
    /// first and then in, or the way goes through the edge of the roof.
    pub fn under_roof(&self, seat: Vec3) -> Vec3 {
        let q = self.p + self.sub;
        let out = Vec3::new(q.x - seat.x, q.y - seat.y, 0.0);
        let far = out.length();
        let k = ease((q.z - seat.z - 0.05) / 0.35);
        if far < 1e-3 || !k.is_finite() {
            return seat;
        }
        seat + out * (far.min(0.6) * k / far)
    }

    /// Getting out: where the eye goes now. The character's own place as the animation carries
    /// it, and over it the eye as it was in the seat, by degrees as it stands (`stand`, world
    /// axes). Under the edge of the roof first, then up.
    pub fn eye_out(&self, root: Vec3, stand: Vec3) -> Vec3 {
        let root = self.ax.to(root);
        let d = root - self.root0;
        let w = ease(libm::hypotf(d.x, d.y) / 0.6);
        let mut eye = root + self.rel * (1.0 - w) + to_frame(self.ax.b, stand) * w;
        let flat = |v: Vec3| libm::hypotf(v.x - self.eye0.x, v.y - self.eye0.y);
        if flat(eye) > 0.7 && eye.z > self.eye0.z {
            let up = ease((flat(self.p + self.sub) - 0.35) / 0.30);
            let low = self.eye0.z - 0.04 * (1.0 - up);
            eye.z = low + (eye.z - low) * up;
        }
        eye
    }

    /// Getting in, on foot: the character walks (`speed`, m/s) and the view with it, as it does when
    /// the camera alone follows it. Not where the animation alone moves it. Whether it does.
    pub fn walk_with(&mut self, root: Vec3, speed: f32, now_us: u64) -> bool {
        let dt = now_us.saturating_sub(self.last) as f32 / 1e6;
        let Some(was) = self.last_root.filter(|_| speed > DOOR_STILL_MPS) else {
            return false;
        };
        let d = self.ax.to(root) - was;
        let walks = d.is_finite() && d.length() <= speed * dt.min(0.1) * 1.5 + 0.02;
        if walks {
            self.p = self.p + d;
        }
        walks
    }

    /// How long ago it began (s).
    pub fn since(&self, now_us: u64) -> f32 {
        now_us.saturating_sub(self.began) as f32 / 1e6
    }

    /// One call: towards `eye` (a place in the axes). `walk`: how fast the character walks by
    /// itself (m/s), which the view has to keep up with. `root`: its own place (world), for the
    /// log.
    pub fn step(&mut self, eye: Vec3, walk: f32, root: Vec3, now_us: u64) {
        let dt = now_us.saturating_sub(self.last) as f32 / 1e6;
        self.last = now_us;
        let root = self.ax.to(root);
        if let Some(r) = self.last_root.filter(|_| dt > 0.004) {
            self.told.root_speed = self.told.root_speed.max((root - r).length() / dt);
        }
        self.last_root = Some(root);
        let goal = eye - self.sub;
        if !goal.is_finite() {
            return;
        }
        self.brisk = if self.kind == Kind::In && !self.there {
            self.hurry
        } else {
            0.0
        };
        let part = |a: f32, b: f32| a + (b - a) * self.brisk;
        let mut lim = if self.there {
            SMALL
        } else {
            Limits {
                speed: part(WAY.speed, BRISK.speed),
                accel: part(WAY.accel, BRISK.accel),
                jerk: part(WAY.jerk, BRISK.jerk),
            }
        };
        if self.kind == Kind::Out {
            // (The climbing out, not the player's walk: that ends this.)
            if walk.is_finite() && walk > 0.3 {
                lim = CLIMB;
            }
        } else if walk.is_finite() && walk > 0.3 {
            lim = Limits {
                speed: lim.speed.max(walk * 1.3),
                accel: 4.0,
                jerk: 20.0,
            };
        }
        let before = self.p;
        self.go(goal, lim, dt.min(0.1));
        self.far = (goal - self.p).length();
        // In the seat's place, it moves only a little from then on. (Not on foot: the character
        // has yet to move.)
        if self.kind == Kind::In
            && self.ax.id != 0
            && self.far < 0.05
            && self.vel.length() < 0.15
            && self.acc.length() < SMALL.accel
        {
            self.there = true;
        } else if self.far > THERE_NO_MORE_M {
            self.there = false;
        }
        let v = self.vel.length();
        let moving = v > if self.moving { MOVING * 0.5 } else { MOVING };
        self.told.moves += u32::from(moving && !self.moving);
        self.moving = moving;
        self.told.path += (self.p - before).length();
        self.told.speed = self.told.speed.max(v);
        self.told.accel = self.told.accel.max(self.acc.length());
    }

    fn go(&mut self, goal: Vec3, lim: Limits, dt: f32) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        let n = (libm::ceilf(dt / STEP_S) as u32).clamp(1, 12);
        let h = dt / n as f32;
        for _ in 0..n {
            let left = goal - self.p;
            let far = left.length();
            let want = if far > 1e-5 {
                let v = lim
                    .speed
                    .min((RATE + RUN[3] * self.runs + BRISK_RATE * self.brisk) * far)
                    .min(libm::sqrtf(0.9 * lim.accel * far));
                left * (v / far)
            } else {
                ZERO
            };
            // (Faster than it may be now, it slows down as gently as on the way.)
            let fast = self.vel.length() > lim.speed * 1.05;
            let (most, jerk) = if fast {
                (lim.accel.max(WAY.accel), lim.jerk.max(WAY.jerk))
            } else {
                (lim.accel, lim.jerk)
            };
            // (Coming in briskly, its braking ends as quickly as it began: with the gentle limits it went on
            // past the seat and back.)
            let jerk = if self.acc.length() > most * 1.05 {
                jerk.max(BRISK.jerk)
            } else {
                jerk
            };
            let acc = no_longer((want - self.vel) * (1.0 / LAG_S), most);
            self.acc = self.acc + no_longer(acc - self.acc, jerk * h);
            self.vel = self.vel + self.acc * h;
            self.p = self.p + self.vel * h;
        }
    }

    /// Getting in: how much faster than calmly it is to go (0 to 1).
    pub fn hurry(&mut self, part: f32) {
        self.hurry = if part.is_finite() {
            part.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// The character still gets in, and is not drawn for that.
    pub fn busy(&mut self, now_us: u64) {
        self.busy_us = now_us;
    }

    /// Where the view is (world), the headset's movement with it.
    pub fn view(&self) -> Vec3 {
        self.ax.from(self.p + self.head)
    }

    /// The eye without the headset's part and its speed, in the axes `ax` of this call: for car.rs
    /// `Entry`. For the same vehicle as at the last call these are the numbers themselves. (They went
    /// by the world, out of the axes of the last call and into those of this one: a car that drives had
    /// the eye behind by its way in one call, so getting in was not over before its time was up, 8 to
    /// 10 s in, and the seat's eye point was put there: 37 cm back, and 63 cm at 16 m/s, run 48.)
    pub fn eye(&self, ax: &Axes) -> (Vec3, Vec3) {
        let (p, vel) = (self.p + self.sub, self.vel);
        if ax.id == self.ax.id {
            return (p, vel);
        }
        (
            ax.to(self.ax.from(p)),
            to_frame(ax.b, in_frame(self.ax.b, vel)),
        )
    }

    /// What [`Glide::eye`] leaves out, in the axes `ax`: how far the player's own head is from where the view
    /// counts it from.
    pub fn lean(&self, ax: &Axes) -> Vec3 {
        to_frame(ax.b, in_frame(self.ax.b, self.head - self.sub))
    }

    /// How far the view is from where it goes, as of the last call (m).
    pub fn away(&self) -> f32 {
        self.far
    }

    /// How fast the mod's own view goes by itself (m/s), as of [`Glide::beside`].
    pub fn other_speed(&self) -> f32 {
        self.other_vel.length()
    }

    /// Over: how far the view still is from the mod's own (m).
    pub fn left(&self) -> f32 {
        if self.kind == Kind::Back {
            self.p.length()
        } else {
            0.0
        }
    }

    /// The picture cannot be that far from where it is: the view is at `view` (world) instead.
    pub fn put(&mut self, view: Vec3) {
        self.p = self.ax.to(view) - self.head;
    }

    /// It is over: from now on what is left between the view and the mod's own (`other`, world)
    /// goes away by degrees. `quick`: the player walks off or something happened; `hide`: the
    /// character may stay undrawn for the moment the view needs. What the way was, for the log.
    /// The picture goes on as fast as it went: what is left is counted beside a view that moves itself.
    /// (Run 54: it stood still for one picture as the player walked off, and then went with its own 1.1 m/s
    /// on top of the character's.)
    pub fn release(&mut self, other: Vec3, quick: bool, hide: bool, now_us: u64) -> Told {
        let left = self.view() - other;
        let mut told = self.told;
        told.us = now_us.saturating_sub(self.began);
        self.kind = Kind::Back;
        self.brisk = 0.0;
        // (As it was at the last call, where `view` is from: `rest` goes on from there.)
        let dt = (now_us.saturating_sub(self.last) as f32 / 1e6).min(0.1);
        // (In the seat that view stands still: what was seen of it was this one's own way. Run 61: "goes at
        // 1.29 m/s itself", and 6 cm that were left became 15 and more.)
        // (Nor its way up: the game puts the character at its standing height in a call or two, and that is over
        // by now. Run 63, 881.37 s: taken for 2.3 m/s, the view went down as fast, over a metre, and was back
        // after some 2 s: "like 1 ft tall ... it fixed itself shortly after".)
        let goes = if self.ax.id != 0 {
            ZERO
        } else {
            Vec3::new(self.other_vel.x, self.other_vel.y, 0.0)
        };
        self.p = to_frame(self.ax.b, left) + goes * dt;
        self.vel = self.vel - goes;
        self.low = if self.ax.id != 0 {
            f32::MIN
        } else {
            self.p.z.min(0.0)
        };
        self.head = ZERO;
        self.quick = quick;
        self.may_hide = hide;
        self.ended = now_us;
        if !left.is_finite() {
            self.forget();
        }
        told
    }

    /// It is over because the player walks off: what is left goes at a walk's pace.
    pub fn follow(&mut self) {
        self.follow = true;
    }

    /// How fast the character goes by itself now (m/s): the mod's own view has that already, and what is left
    /// goes the faster for it.
    pub fn pace(&mut self, mps: f32) {
        self.runs = if self.follow && mps.is_finite() {
            (mps - WALK_MPS).clamp(0.0, 4.0)
        } else {
            0.0
        };
    }

    /// One call after it is over: what still goes on the mod's own view (world axes).
    pub fn rest(&mut self, now_us: u64) -> Vec3 {
        if self.kind != Kind::Back {
            return ZERO;
        }
        let dt = now_us.saturating_sub(self.last) as f32 / 1e6;
        self.last = now_us;
        let lim = match (self.quick, self.follow) {
            (true, _) => QUICK,
            (_, true) => Limits {
                speed: FOLLOW.speed + RUN[0] * self.runs,
                accel: FOLLOW.accel + RUN[1] * self.runs,
                jerk: FOLLOW.jerk + RUN[2] * self.runs,
            },
            _ => WAY,
        };
        self.go(ZERO, lim, dt.min(0.1));
        self.p = no_longer(self.p, LEFT_MOST_M);
        if self.p.z < self.low {
            self.p.z = self.low;
            self.vel.z = self.vel.z.max(0.0);
            self.acc.z = self.acc.z.max(0.0);
        }
        let small = self.p.length() < 0.002 && self.vel.length() < 0.02;
        if small || now_us.saturating_sub(self.ended) > 4_000_000 || !self.p.is_finite() {
            self.forget();
        }
        in_frame(self.ax.b, self.p)
    }

    /// The character is not to be drawn for the view's sake, though it sits, or could walk.
    pub fn hides(&self, now_us: u64) -> bool {
        self.may_hide
            && match self.kind {
                Kind::In => {
                    self.ax.id != 0
                        && self.far > SHOW_IN_M
                        && now_us.saturating_sub(self.busy_us) < SHOW_IN_US
                }
                Kind::Back => {
                    self.p.length() > SHOW_OUT_M && now_us.saturating_sub(self.ended) < SHOW_OUT_US
                }
                _ => false,
            }
    }

    pub fn forget(&mut self) {
        *self = Glide::NEW;
    }

    /// Nothing was stepped for a while (a menu, a scene): it is not gone on with.
    pub fn stale(&self, now_us: u64) -> bool {
        self.kind != Kind::Off && now_us.saturating_sub(self.last) > GAP_US
    }
}

/// (`veh_entry_soon`) Getting in, the view sets off at the button, towards the door and on top of the
/// character's own walk there: this far ahead of its eyes (m) within so long (s) for the button alone;
const SOON_LEAST_M: f32 = 0.15;
const SOON_FIRST_S: f32 = 1.0;
/// and this far, over so long, once the game takes the character in and it is near the door.
const SOON_S: f32 = 3.0;
const SOON_MOST_M: f32 = 0.60;
/// Down meanwhile (m): the seat is lower than a character that stands.
const SOON_DOWN_M: f32 = 0.15;
/// A car's side and its front seat, from its middle (m): the view stays outside the one on its way to
/// the other until the character is in.
const CAR_SIDE_M: f32 = 0.95;
const CAR_SEAT_M: [f32; 2] = [0.40, 0.20];
const CAR_ENDS_M: f32 = 1.6;

/// How much nearer to the vehicle the view is than the character's eyes at `eye` (the vehicle's
/// axes, and so is the answer), `s` seconds after the button. `task`: the game takes the character in.
pub fn towards(eye: Vec3, s: f32, task: bool) -> Vec3 {
    let side = if eye.x < 0.0 { -1.0 } else { 1.0 };
    let way = Vec3::new(side * CAR_SEAT_M[0] - eye.x, CAR_SEAT_M[1] - eye.y, 0.0);
    let far = way.length();
    if !far.is_finite() || far < 0.05 || !s.is_finite() {
        return ZERO;
    }
    // (Not through the car on the way round it to the other door.)
    let beside = eye.y.abs() < CAR_ENDS_M;
    let near = if beside && task {
        ease(2.0 - (eye.x.abs() - CAR_SIDE_M))
    } else {
        0.0
    };
    let k = ease(s / SOON_S);
    let most = SOON_LEAST_M * ease(s / SOON_FIRST_S) + (SOON_MOST_M - SOON_LEAST_M) * near * k;
    let room = if beside {
        (eye.x.abs() - CAR_SIDE_M).max(0.0) * far / way.x.abs().max(0.05)
    } else {
        SOON_LEAST_M
    };
    way * (most.min(room) / far) + Vec3::new(0.0, 0.0, -SOON_DOWN_M * k * near)
}

/// What [`Soon`] sees on one call.
#[derive(Clone, Copy, Debug)]
pub struct SoonSeen {
    pub inside: bool,
    /// A vehicle is in reach (asked at a press).
    pub near: bool,
    /// The game takes the character in (its own task; car.rs `EntryArms`).
    pub task: bool,
    /// The left stick's push, 0 to 1.
    pub stick: f32,
}

/// What became of a press, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    /// The game's task began, so long (us) after the button.
    Task(u64),
    /// Nothing, in that time.
    Nothing,
    /// The player walks.
    Walks,
}

/// (`veh_entry_soon`) From the press of the enter button by a vehicle until the game's own task of
/// getting in begins, which takes the view on; or until nothing came of it, or the player walks.
#[derive(Clone, Copy, Debug)]
pub struct Soon {
    was: bool,
    since: u64,
    /// The stick was pushed as the button went down: that push is no wish to stay.
    pushed: bool,
    push_us: u64,
}

const SOON_WAIT_US: u64 = 1_500_000;
const SOON_PUSH: f32 = 0.30;
const SOON_PUSH_US: u64 = 150_000;

impl Soon {
    pub const NEW: Soon = Soon {
        was: false,
        since: 0,
        pushed: false,
        push_us: 0,
    };

    /// Nothing is to come of the button (the vehicle is locked, locked.rs).
    pub fn stop(&mut self) {
        self.since = 0;
    }

    /// The button goes down now, on foot.
    pub fn press(&mut self, pressed: bool, inside: bool) -> bool {
        let edge = pressed && !self.was && !inside;
        self.was = pressed || inside;
        edge
    }

    pub fn on(&self) -> bool {
        self.since != 0
    }

    /// One call (`edge`: what [`Soon::press`] said). What became of the press, once.
    pub fn step(&mut self, edge: bool, s: SoonSeen, now_us: u64) -> Option<Came> {
        // (One that cannot be read counts as pushed.)
        let push = s.stick.is_nan() || s.stick >= SOON_PUSH;
        if edge && s.near && !s.task {
            self.since = now_us.max(1);
            self.pushed = push;
            self.push_us = 0;
            return None;
        }
        if self.since == 0 {
            return None;
        }
        let since = now_us.saturating_sub(self.since);
        self.pushed &= push;
        if !push || self.pushed {
            self.push_us = 0;
        } else if self.push_us == 0 {
            self.push_us = now_us.max(1);
        }
        let came = if s.task || s.inside {
            Came::Task(since)
        } else if self.push_us != 0 && now_us.saturating_sub(self.push_us) >= SOON_PUSH_US {
            Came::Walks
        } else if since >= SOON_WAIT_US {
            Came::Nothing
        } else {
            return None;
        };
        self.since = 0;
        Some(came)
    }
}

fn no_longer(v: Vec3, most: f32) -> Vec3 {
    let l = v.length();
    if l > most {
        v * (most / l)
    } else {
        v
    }
}

/// 0 to 1, with both ends gentle.
fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Calls further apart than this (us) are not one way through a door.
const GAP_US: u64 = 500_000;

/// Getting in on foot: from when on the view goes by itself. The walk to the door is the
/// player's view as ever; at the door the character stands, or is moved by the animation alone
/// (its place goes and its speed reads 0).
#[derive(Clone, Copy, Debug)]
pub struct AtDoor {
    root: Option<Vec3>,
    last: u64,
    busy: u64,
    still: u64,
}

const DOOR_STILL_MPS: f32 = 0.30;
const DOOR_CARRIED_MPS: f32 = 0.50;
const DOOR_STILL_US: u64 = 200_000;
/// The button pressed standing: the walk has begun by then.
const DOOR_WALK_US: u64 = 600_000;

impl AtDoor {
    pub const NEW: AtDoor = AtDoor {
        root: None,
        last: 0,
        busy: 0,
        still: 0,
    };

    /// One call on foot; `busy`: the character is getting into a vehicle. Whether it is at the
    /// door.
    pub fn step(&mut self, busy: bool, root: Vec3, speed: f32, now_us: u64) -> bool {
        if !busy || now_us.saturating_sub(self.last) > GAP_US {
            *self = AtDoor::NEW;
        }
        if !busy {
            return false;
        }
        let dt = now_us.saturating_sub(self.last) as f32 / 1e6;
        let carried = self
            .root
            .filter(|_| dt > 0.004)
            .map_or(0.0, |r| (root - r).length() / dt);
        self.root = Some(root);
        self.last = now_us;
        if self.busy == 0 {
            self.busy = now_us.max(1);
        }
        if speed.is_nan() || speed >= DOOR_STILL_MPS {
            self.still = 0;
            return false;
        }
        if self.still == 0 {
            self.still = now_us.max(1);
        }
        carried > DOOR_CARRIED_MPS
            || (now_us.saturating_sub(self.still) >= DOOR_STILL_US
                && now_us.saturating_sub(self.busy) >= DOOR_WALK_US)
    }
}

/// (`veh_sit_turn`) Sitting down, the view's heading comes round to the vehicle's front in one
/// turn that starts and ends gently, instead of at full speed from the first call and in as many
/// pieces as the character's own turn. Only the heading kept from before (`car_off`): the
/// headset's turn goes on top of it at once, as always.
#[derive(Clone, Copy, Debug)]
pub struct SitTurn {
    vel: f32,
    on: bool,
}

/// How fast the turn's speed may change (rad/s2): 150 degrees.
pub const TURN_ACCEL: f32 = 2.618;

impl SitTurn {
    pub const NEW: SitTurn = SitTurn {
        vel: 0.0,
        on: false,
    };

    /// One call of `dt` s: the heading kept (rad), the character's own from the vehicle's front,
    /// and the setting's speed (rad/s). The heading kept from now on.
    pub fn step(&mut self, off: f32, room: f32, rate: f32, dt: f32) -> f32 {
        let far = off.abs();
        // (It waits until the character itself has turned further than the view.)
        if !far.is_finite() || dt.is_nan() || dt <= 0.0 || (!self.on && far <= room + 0.05) {
            self.vel = 0.0;
            return off;
        }
        self.on = true;
        let want = rate.min(3.0 * far).min(libm::sqrtf(1.2 * TURN_ACCEL * far));
        let most = TURN_ACCEL * dt;
        self.vel += (want - self.vel).clamp(-most, most);
        let left = far - self.vel.max(0.0) * dt;
        if left < 0.002 {
            *self = SitTurn::NEW;
            return 0.0;
        }
        left * off.signum()
    }
}

/// (`veh_exit_turn`) Getting out, the view's heading comes round to face out of the door in one
/// turn that starts and ends gently (run 45: at once, it was "too jarring"). It gives what to add
/// to the heading at each call, so it goes on over the change from the vehicle's axes to the
/// world's. Only the heading the view hangs from: the headset's turn is on top of it at once.
#[derive(Clone, Copy, Debug)]
pub struct FaceTurn {
    /// The whole turn (rad), the speed it began with (rad/s), how long it takes and how long it
    /// has gone on (s; `long` 0: none).
    whole: f32,
    from: f32,
    long: f32,
    been: f32,
}

/// The least a turn takes (s).
const FACE_LEAST_S: f32 = 0.5;
/// Something ended it: it comes to rest in this long (s).
const FACE_STOP_S: f32 = 0.4;

impl FaceTurn {
    pub const NEW: FaceTurn = FaceTurn {
        whole: 0.0,
        from: 0.0,
        long: 0.0,
        been: 0.0,
    };

    pub fn on(&self) -> bool {
        self.long > 0.0
    }

    /// Turn by `whole` (rad) from here; a quarter turn takes `quarter_s`. One under way goes over
    /// into it without a jolt.
    pub fn begin(&mut self, whole: f32, quarter_s: f32) {
        let quarters = whole.abs() / core::f32::consts::FRAC_PI_2;
        let part = quarters.max(libm::sqrtf(quarters.min(1.0)));
        let long = (quarter_s * part).max(FACE_LEAST_S);
        if whole.is_finite() && long.is_finite() {
            *self = FaceTurn {
                whole,
                from: self.speed(),
                long,
                been: 0.0,
            };
        }
    }

    /// It is to end where it comes to rest from here.
    pub fn stop(&mut self) {
        let from = self.speed();
        *self = FaceTurn {
            whole: from * FACE_STOP_S * 0.5,
            from,
            long: if self.on() { FACE_STOP_S } else { 0.0 },
            been: 0.0,
        };
    }

    /// How far it has turned (rad): its speed and the change of it are 0 at the end.
    fn done(&self) -> f32 {
        if !self.on() {
            return 0.0;
        }
        let s = (self.been / self.long).clamp(0.0, 1.0);
        let s3 = s * s * s;
        self.whole * s3 * (10.0 - 15.0 * s + 6.0 * s * s)
            + self.from * self.long * (s - s3 * (6.0 - 8.0 * s + 3.0 * s * s))
    }

    fn speed(&self) -> f32 {
        if !self.on() {
            return 0.0;
        }
        let s = (self.been / self.long).clamp(0.0, 1.0);
        let s2 = s * s;
        self.whole / self.long * 30.0 * s2 * (1.0 - s) * (1.0 - s)
            + self.from * (1.0 - s2 * (18.0 - 32.0 * s + 15.0 * s2))
    }

    /// The call at which the character is out of the vehicle: the heading the view has now, `was`, goes on,
    /// and is turned to face `out` (the way out of the vehicle on the character's side, if that is known) at this
    /// turn's own pace, never in one picture. `faces`: it was turned to the door already, or is being so, and
    /// then only the other side asks for more. Run 58, walking off 1.2 s after the turn began: what was left
    /// of it, 51 degrees, came at once. Only with `quarter_s` 0 it does. The heading now.
    pub fn goes_out(&mut self, was: f32, out: Option<f32>, faces: bool, quarter_s: f32) -> f32 {
        let Some(out) = out.filter(|o| o.is_finite()) else {
            return was;
        };
        let wrap = viper_rt::math::wrap_angle;
        let far = wrap(out - was - self.left()).abs();
        if far < if faces || self.on() { 1.57 } else { 0.02 } {
            was
        } else if quarter_s > 0.0 {
            self.begin(wrap(out - was), quarter_s);
            was
        } else {
            out
        }
    }

    /// How much longer it takes (s).
    pub fn left_s(&self) -> f32 {
        (self.long - self.been).max(0.0)
    }

    /// What is left of it (rad).
    pub fn left(&self) -> f32 {
        if self.on() {
            self.whole - self.done()
        } else {
            0.0
        }
    }

    /// One call of `dt` s: how much to turn by (rad).
    pub fn step(&mut self, dt: f32) -> f32 {
        if !self.on() || dt.is_nan() || dt <= 0.0 {
            return 0.0;
        }
        let was = self.done();
        self.been += dt;
        let by = self.done() - was;
        if self.been >= self.long {
            *self = FaceTurn::NEW;
        }
        by
    }
}

/// Out on foot, the player turns by themselves: the head this far (rad) from where it was as the character
/// came out, or the right stick pushed this far.
const OWN_HEAD: f32 = 0.35;
const OWN_STICK: f32 = 0.30;

/// Whether the player takes the rest of the turn to the door over (the head, or the stick): it is
/// dropped then ([`FaceTurn::stop`]).
#[derive(Clone, Copy, Debug)]
pub struct Own {
    from: Option<f32>,
    told: bool,
}

impl Own {
    pub const NEW: Own = Own {
        from: None,
        told: false,
    };

    /// One call. `on`: the turn goes on with the character out; the headset's own heading (rad) and the
    /// right stick to the side. True once.
    pub fn takes(&mut self, on: bool, head: Option<f32>, stick: f32) -> bool {
        if !on {
            *self = Own::NEW;
            return false;
        }
        let from = self.from.or(head);
        self.from = from;
        let turned = match (from, head) {
            (Some(a), Some(b)) => viper_rt::math::wrap_angle(b - a).abs() > OWN_HEAD,
            _ => false,
        };
        let takes = !self.told && (turned || stick.abs() > OWN_STICK);
        self.told |= takes;
        takes
    }
}

/// What [`Leave::step`] is told at each call.
#[derive(Clone, Copy, Debug)]
pub struct LeaveSeen {
    /// The setting is on and the view is the player's own, with a picture that can be moved.
    pub set: bool,
    /// The button for getting out is down (asked in a vehicle only).
    pub pressed: bool,
    /// The vehicle the character is in (0: on foot).
    pub veh: usize,
    /// It is a car that stands upright, and the character is on one side of it.
    pub fits: bool,
    /// How fast the character goes (m/s), by the game's own word.
    pub speed: f32,
    /// Its own place and its head: in the vehicle's axes while in one, else in the world's. And
    /// its heading from the vehicle's front (rad).
    pub root: Vec3,
    pub head: Option<Vec3>,
    pub turn: f32,
    /// It fell, was thrown, swims, lies.
    pub bad: bool,
    /// It is getting into a vehicle (again).
    pub entering: bool,
    /// The stick is pushed.
    pub stick: bool,
    /// The game's task of moving about on foot runs (`None`: it cannot be asked).
    pub roams: Option<bool>,
}

impl LeaveSeen {
    /// Nothing known but that.
    pub const NONE: LeaveSeen = LeaveSeen {
        set: false,
        pressed: false,
        veh: 0,
        fits: false,
        speed: 0.0,
        root: ZERO,
        head: None,
        turn: 0.0,
        bad: false,
        entering: false,
        stick: false,
        roams: None,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The button did nothing.
    Nothing,
    /// The player can walk, the character stands, the player walks.
    Free,
    Stands,
    Walks,
    /// Still in the seat.
    Stayed,
    /// Fallen, thrown out, in the water, the vehicle moves, the view is another one.
    Bad,
    /// Into a vehicle again.
    Other,
    Long,
}

impl End {
    pub fn word(self) -> &'static str {
        match self {
            End::Nothing => "the button did nothing",
            End::Free => "the player can walk",
            End::Stands => "the character stands",
            End::Walks => "the player walks off",
            End::Stayed => "the character stayed in the vehicle",
            End::Bad => "a fall, water, a moving vehicle, or another view",
            End::Other => "into a vehicle again",
            End::Long => "it took too long",
        }
    }

    /// A usual end: the view may take the moment it needs.
    pub fn calm(self) -> bool {
        matches!(self, End::Free | End::Stands | End::Walks)
    }
}

/// Faster than this (m/s) nothing begins: the player jumps out of a moving car, or brakes first
/// (the press is kept for [`PRESS_US`]). Faster than the second, it is over at once.
const LEAVE_SLOW: f32 = 2.0;
const LEAVE_FAST: f32 = 3.0;
const PRESS_US: u64 = 4_000_000;
/// After the button the character has this long (us) to begin; it has when its place, its head or
/// its heading went this far (m, rad).
const ARMED_US: u64 = 1_500_000;
const MOVED_M: f32 = 0.06;
const MOVED_HEAD_M: f32 = 0.18;
const MOVED_TURN: f32 = 0.25;
/// Still in the vehicle after this (us), or out of it for this: it is over.
const IN_MOST_US: u64 = 5_000_000;
const OUT_MOST_US: u64 = 3_000_000;
/// Out, the character stands when its place keeps within the first (m) for the second (us).
const STANDS_M: f32 = 0.03;
const STANDS_US: u64 = 300_000;
/// A character that stands has its head this far over its own place (m).
const UPRIGHT_M: f32 = 0.45;
/// On foot faster than this (m/s) it is no getting out of a parked car.
const OUT_FAST: f32 = 7.0;
/// The stick pushed and the character this fast (m/s): the game answers.
const WALKS_MPS: f32 = 0.5;

/// (`veh_exit_unseen`) The character gets out of a car by the player's own button.
#[derive(Clone, Copy, Debug)]
pub struct Leave {
    /// 0: nothing, 1: the button (waiting for the character to move), 2: getting out.
    state: u8,
    was_pressed: bool,
    press: u64,
    since: u64,
    out: u64,
    last: u64,
    veh: usize,
    root: Vec3,
    head: Option<Vec3>,
    turn: f32,
    still_at: Vec3,
    still: u64,
    /// The on-foot task was seen not to run.
    gone: bool,
    /// Out, no getting in was seen: the next one is a new one.
    clear: bool,
    done: Option<(End, u64)>,
}

impl Leave {
    pub const NEW: Leave = Leave {
        state: 0,
        was_pressed: false,
        press: 0,
        since: 0,
        out: 0,
        last: 0,
        veh: 0,
        root: ZERO,
        head: None,
        turn: 0.0,
        still_at: ZERO,
        still: 0,
        gone: false,
        clear: false,
        done: None,
    };

    /// The character is not to be drawn.
    pub fn hides(&self) -> bool {
        self.state != 0
    }

    /// It gets out: the view is its own.
    pub fn going(&self) -> bool {
        self.state == 2
    }

    /// Whether the vehicle has to be looked at on this call.
    pub fn asks(&self, pressed: bool) -> bool {
        self.state != 0 || self.press != 0 || pressed
    }

    /// One that ended, once: how, and how long it lasted (us).
    pub fn take(&mut self) -> Option<(End, u64)> {
        self.done.take()
    }

    fn end(&mut self, end: End, now_us: u64) {
        self.done = Some((end, now_us.saturating_sub(self.since)));
        self.state = 0;
        self.press = 0;
    }

    pub fn step(&mut self, s: LeaveSeen, now_us: u64) {
        let gap = self.last != 0 && now_us.saturating_sub(self.last) > GAP_US;
        self.last = now_us.max(1);
        let edge = s.pressed && !self.was_pressed;
        // (Down since before the character was in, it is the press it got in by.)
        self.was_pressed = s.pressed || s.veh == 0 || !s.set;
        if gap || !s.set {
            self.press = 0;
            if self.state != 0 {
                self.end(End::Bad, now_us);
            }
            return;
        }
        let since = |t: u64| now_us.saturating_sub(t);
        // (Not a number counts as fast.)
        let over = |v: f32| s.speed.is_nan() || s.speed > v;
        if self.state == 0 {
            if s.veh == 0 || since(self.press) > PRESS_US {
                self.press = 0;
            }
            if edge && s.veh != 0 {
                self.press = now_us.max(1);
            }
            if self.press == 0 || !s.fits || s.bad || s.entering || over(LEAVE_SLOW) {
                return;
            }
            *self = Leave {
                state: 1,
                since: now_us,
                veh: s.veh,
                root: s.root,
                head: s.head,
                turn: s.turn,
                last: self.last,
                was_pressed: self.was_pressed,
                ..Leave::NEW
            };
            return;
        }
        if s.bad || (s.veh != 0 && over(LEAVE_FAST)) || over(OUT_FAST) {
            return self.end(End::Bad, now_us);
        }
        // (Run 45: the getting in from before was still on at the call the character was out, which
        // ended this with the view 0.9 m from its place.)
        self.clear |= s.veh == 0 && !s.entering;
        if (s.veh != 0 && (s.veh != self.veh || self.out != 0))
            || (s.veh == 0 && s.entering && self.clear)
        {
            return self.end(End::Other, now_us);
        }
        if self.state == 1 {
            let head = match (s.head, self.head) {
                (Some(h), Some(r)) => (h - r).length() > MOVED_HEAD_M,
                _ => false,
            };
            let moved = (s.root - self.root).length() > MOVED_M
                || head
                || viper_rt::math::wrap_angle(s.turn - self.turn).abs() > MOVED_TURN;
            if s.veh == 0 || (moved && s.fits) {
                self.state = 2;
                self.since = now_us;
            } else {
                if since(self.since) > ARMED_US {
                    self.end(End::Nothing, now_us);
                }
                return;
            }
        }
        if s.veh != 0 {
            if since(self.since) > IN_MOST_US {
                self.end(End::Stayed, now_us);
            }
            return;
        }
        if self.out == 0 {
            self.out = now_us.max(1);
        }
        if s.stick && s.speed > WALKS_MPS {
            return self.end(End::Walks, now_us);
        }
        // (It counts only if it was seen away: it may run all the time.)
        self.gone |= s.roams == Some(false);
        if self.gone && s.roams == Some(true) {
            return self.end(End::Free, now_us);
        }
        if self.still == 0 || (s.root - self.still_at).length() > STANDS_M {
            self.still_at = s.root;
            self.still = now_us.max(1);
        }
        let up = s.head.is_none_or(|h| h.z - s.root.z > UPRIGHT_M);
        if up && since(self.still) >= STANDS_US {
            return self.end(End::Stands, now_us);
        }
        if since(self.out) > OUT_MOST_US {
            self.end(End::Long, now_us);
        }
    }
}

/// The hook's word to the timer that the character is not to be drawn, as car.rs `entry_unseen`:
/// it lapses by itself when the hook's calls stop.
static UNSEEN_US: AtomicU64 = AtomicU64::new(0);
const UNSEEN_FRESH_US: u64 = 400_000;

pub fn set_unseen(on: bool, now_us: u64) {
    UNSEEN_US.store(if on { now_us.max(1) } else { 0 }, Ordering::Relaxed);
}

/// The hook's word to the timer that the eyes are this far (m) from the character's own, held at a lock or a safe or on the
/// way: then what is on its head can come before them. (Run 66, at the safe: the lenses of its sunglasses, 25 cm
/// before the eyes. Something draws those past the drawing of a person's parts; with the head's bone shrunk
/// they were gone, in 24 pictures of 24.)
static OFF_HEAD_US: AtomicU64 = AtomicU64::new(0);
const OFF_HEAD_M: f32 = 0.08;

pub fn set_off_head(far: f32, now_us: u64) {
    let on = far > OFF_HEAD_M;
    OFF_HEAD_US.store(if on { now_us.max(1) } else { 0 }, Ordering::Relaxed);
}

pub fn off_head(now_us: u64) -> bool {
    let t = OFF_HEAD_US.load(Ordering::Relaxed);
    t != 0 && now_us.saturating_sub(t) < UNSEEN_FRESH_US
}

/// For the log: nobody gets out, the view only is not at its place yet ([`Glide::hides`]).
static LAST_WAY: AtomicBool = AtomicBool::new(false);

pub fn set_last_way(on: bool) {
    LAST_WAY.store(on, Ordering::Relaxed);
}

pub fn last_way() -> bool {
    LAST_WAY.load(Ordering::Relaxed)
}

pub fn unseen(now_us: u64) -> bool {
    let t = UNSEEN_US.load(Ordering::Relaxed);
    t != 0 && now_us.saturating_sub(t) < UNSEEN_FRESH_US
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 33_333;
    /// A ped sits with its place here, the eye over it here; standing, the eye there.
    const SEAT: Vec3 = Vec3::new(-0.4, 0.0, 0.1);
    const EYE: Vec3 = Vec3::new(0.0, -0.1, 0.6);
    const STAND: Vec3 = Vec3::new(-0.1, 0.0, 0.66);

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// The character as the game's animation carries it out: nothing, then in two bursts.
    fn root_out(ms: u64) -> Vec3 {
        let t = ms as f32 / 1000.0;
        let a = ((t - 0.8) / 0.35).clamp(0.0, 1.0);
        let b = ((t - 1.5) / 0.3).clamp(0.0, 1.0);
        SEAT + v(-0.7 * a - 0.4 * b, 0.1 * b, 0.15 * a + 0.25 * b)
    }

    struct Seen {
        at: Vec3,
        speed: f32,
        accel: f32,
    }

    /// Steps `g` after `eye(ms, g)` for `ms`, and looks at every picture.
    fn run(
        g: &mut Glide,
        now: &mut u64,
        ms: u64,
        mut eye: impl FnMut(u64, &Glide) -> (Vec3, Vec3),
    ) -> Seen {
        let per_s = 1e6 / DT as f32;
        let (mut at, mut vel, mut speed, mut accel) = (g.view(), None::<Vec3>, 0.0f32, 0.0f32);
        for k in 1..=ms * 1000 / DT {
            *now += DT;
            let (e, root) = eye(k * DT / 1000, g);
            g.step(e, 0.0, root, *now);
            let d = (g.view() - at) * per_s;
            speed = speed.max(d.length());
            accel = accel.max(vel.map_or(0.0, |w| (d - w).length() * per_s));
            vel = Some(d);
            at = g.view();
        }
        Seen { at, speed, accel }
    }

    #[test]
    fn the_way_out_is_one_calm_movement_to_the_standing_eye() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        g.begin(Kind::Out, SEAT + EYE, ZERO, SEAT, Axes::WORLD, now);
        let s = run(&mut g, &mut now, 5000, |ms, g| {
            (g.eye_out(root_out(ms), STAND), root_out(ms))
        });
        let end = root_out(9000) + STAND;
        assert!((s.at - end).length() < 0.02, "{:?} {end:?}", s.at);
        assert!(s.speed <= WAY.speed * 1.05, "{}", s.speed);
        assert!(s.accel <= WAY.accel * 1.1, "{}", s.accel);
        let t = g.release(end, false, true, now);
        assert_eq!(t.moves, 1, "{t:?}");
        assert!(t.root_speed > 1.5);
        // No detour: hardly longer than the straight line.
        assert!(t.path < 1.25 * (end - SEAT - EYE).length(), "{t:?}");
    }

    #[test]
    fn it_goes_under_the_edge_of_the_roof_both_ways() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        g.begin(Kind::Out, SEAT + EYE, ZERO, SEAT, Axes::WORLD, now);
        for k in 1..150 {
            now += DT;
            let r = root_out(k * DT / 1000);
            g.step(g.eye_out(r, STAND), 0.0, r, now);
            let p = g.view();
            if (p.x - SEAT.x).abs() < 0.45 {
                assert!(p.z < SEAT.z + EYE.z + 0.08, "{p:?}");
            }
        }
        // In: beside the seat and 0.5 m higher, the character in the seat already.
        let ax = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let (seat, from) = (SEAT + EYE, v(-1.5, 0.2, 1.2));
        g.forget();
        g.begin(Kind::In, from, ZERO, SEAT, ax, now);
        for _ in 0..150 {
            now += DT;
            g.step(g.under_roof(seat), 0.0, SEAT, now);
            let p = g.view();
            if (p.x - seat.x).abs() < 0.35 {
                assert!(p.z < seat.z + 0.25, "{p:?}");
            }
        }
        assert!((g.view() - seat).length() < 0.02, "{:?}", g.view());
        assert_eq!(g.told.moves, 1);
    }

    #[test]
    fn the_way_in_is_one_movement_though_the_animation_comes_in_bursts() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        let door = v(-1.5, 0.1, 0.5);
        let root = |ms: u64| {
            let t = ms as f32 / 1000.0;
            let (a, b) = ((t - 0.2) / 0.35, (t - 0.8) / 0.3);
            door + (SEAT - door) * (a.clamp(0.0, 1.0) * 0.5 + b.clamp(0.0, 1.0) * 0.5)
        };
        g.begin(Kind::In, door + STAND, ZERO, door, Axes::WORLD, now);
        let a = run(&mut g, &mut now, 1100, |ms, g| {
            (g.eye_in(root(ms)), root(ms))
        });
        // In: the vehicle's axes from here on, and no jump for it.
        let (s, c) = (libm::sinf(1.0), libm::cosf(1.0));
        let ax = Axes {
            id: 9,
            at: v(3.0, -2.0, 0.3),
            b: [v(c, s, 0.0), v(-s, c, 0.0), v(0.0, 0.0, 1.0)],
        };
        let was = g.view();
        g.frame(ax);
        assert!((g.view() - was).length() < 1e-4);
        let seat = ax.to(SEAT + EYE);
        let z = run(&mut g, &mut now, 3500, |_, g| (g.under_roof(seat), SEAT));
        assert!((z.at - SEAT - EYE).length() < 0.02, "{:?}", z.at);
        assert!(a.speed.max(z.speed) <= WAY.speed * 1.05);
        assert!(
            a.accel.max(z.accel) <= WAY.accel * 1.15,
            "{} {}",
            a.accel,
            z.accel
        );
        assert_eq!(g.told.moves, 1);
        // The wires: once down and once up, slowly.
        assert!(g.there);
        let dip = seat + v(0.0, 0.1, -0.16);
        let d = run(&mut g, &mut now, 2500, |_, _| (dip, SEAT));
        let u = run(&mut g, &mut now, 2500, |_, _| (seat, SEAT));
        assert!(d.speed.max(u.speed) <= SMALL.speed * 1.05 && d.accel <= SMALL.accel * 1.1);
        assert!((u.at - SEAT - EYE).length() < 0.02);
        assert_eq!(g.told.moves, 3);
    }

    #[test]
    fn the_headset_passes_one_to_one_also_over_a_turn_of_the_view() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        let still = v(0.0, 0.0, 1.0);
        g.begin(Kind::In, still, ZERO, ZERO, Axes::WORLD, now);
        g.head(Some([0.0; 3]), |_| ZERO, None);
        let mut x = 0.0;
        for k in 0..60 {
            now += DT;
            let was = g.view();
            // A quick lean, there at once and all of it; then the same with the view turned a
            // quarter: no jump, and the lean goes the other way from there.
            let d = if k % 2 == 0 { 0.05 } else { -0.03 };
            x += d;
            let way = |d: f32| {
                if k < 30 {
                    v(d, 0.0, 0.0)
                } else {
                    v(0.0, d, 0.0)
                }
            };
            g.head(Some([x, 0.0, 0.0]), |d| way(d[0]), None);
            g.step(still, 0.0, ZERO, now);
            let m = g.view() - was;
            assert!((m - way(d)).length() < 1e-5, "{k}: {m:?}");
        }
        // Taken anew elsewhere in the room: not a step of the player's.
        let was = g.view();
        g.head(Some([5.0, 0.0, 0.0]), |d| v(d[0], 0.0, 0.0), None);
        assert!((g.view() - was).length() < 1e-5);
    }

    #[test]
    fn it_ends_where_the_other_view_is_with_the_headset_counted_once() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        let ax = Axes {
            id: 5,
            ..Axes::WORLD
        };
        g.begin(Kind::In, v(-1.0, 0.0, 1.0), v(0.1, 0.0, 0.0), ZERO, ax, now);
        // The player leans by 0.2 on the way; the seat's own count of it starts at 0.15.
        for k in 0..240 {
            now += DT;
            let x = (k as f32 * 0.01).min(0.2);
            let lean = (k > 20).then(|| v(x - 0.15, 0.0, 0.0));
            g.head(Some([x, 0.0, 0.0]), |d| v(d[0], 0.0, 0.0), lean);
            g.step(v(0.0, 0.0, 0.5), 0.0, ZERO, now);
        }
        let other = v(0.05, 0.0, 0.5);
        assert!((g.view() - other).length() < 0.01, "{:?}", g.view());
        g.release(other, false, true, now);
        assert!(!g.on() && !g.hides(now));
    }

    #[test]
    fn what_is_left_goes_away_from_where_the_picture_was() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        g.begin(Kind::Out, v(1.0, 0.0, 1.0), ZERO, ZERO, Axes::WORLD, now);
        let other = v(1.3, 0.2, 1.1);
        g.release(other, false, true, now);
        let mut was = g.view();
        assert!((was + other - v(1.0, 0.0, 1.0)).length() < 1e-5);
        assert!(g.hides(now));
        let (from, mut n) = (now, 0);
        while g.kind() == Kind::Back {
            now += DT;
            n += 1;
            let r = g.rest(now);
            assert!((r - was).length() <= WAY.speed * 0.034);
            was = r;
            // Never undrawn for longer than a moment, whatever the view does.
            assert!(!g.hides(now) || now - from < SHOW_OUT_US);
        }
        assert!(n < 120 && g.rest(now).length() == 0.0);
        // After a fall it is drawn at once.
        g.begin(Kind::Out, v(1.0, 0.0, 1.0), ZERO, ZERO, Axes::WORLD, now);
        g.release(other, true, false, now);
        assert!(!g.hides(now));
    }

    #[test]
    fn a_long_call_or_a_bad_number_breaks_nothing() {
        let mut g = Glide::NEW;
        g.begin(Kind::In, v(0.0, 0.0, 1.0), ZERO, ZERO, Axes::WORLD, 1);
        g.step(v(f32::NAN, 0.0, 0.0), 0.0, ZERO, 100_000);
        g.step(v(1.0, 0.0, 1.0), f32::NAN, ZERO, 9_000_000);
        g.step(v(1.0, 0.0, 1.0), 0.0, ZERO, 9_000_000);
        assert!(g.view().is_finite() && g.view().x < 0.1);
        assert!(!g.stale(9_100_000) && g.stale(9_600_000));
        for k in 1..60 {
            g.step(v(1.0, 0.0, 1.0), 0.0, ZERO, 9_000_000 + k * 100_000);
        }
        assert!((g.view() - v(1.0, 0.0, 1.0)).length() < 0.01);
    }

    #[test]
    fn the_door_is_told_from_the_walk_to_it() {
        let (mut d, mut now) = (AtDoor::NEW, 1_000_000u64);
        let mut x = 0.0;
        let mut go = |busy, mps: f32, speed, ms: u64| {
            let mut on = false;
            for _ in 0..ms * 1000 / DT {
                now += DT;
                x += mps * DT as f32 / 1e6;
                on |= d.step(busy, v(x, 0.0, 0.0), speed, now);
            }
            on
        };
        assert!(!go(false, 1.5, 0.0, 500));
        // The button pressed standing, the walk, and the door.
        assert!(!go(true, 0.0, 0.0, 300));
        assert!(!go(true, 1.5, 1.5, 2000));
        assert!(!go(true, 0.0, 0.0, 130));
        assert!(go(true, 0.0, 0.0, 200));
        // Carried by the animation: at once.
        assert!(!go(false, 0.0, 0.0, 100));
        assert!(!go(true, 1.5, 1.5, 1000));
        assert!(go(true, 1.9, 0.0, 70));
    }

    #[test]
    fn the_turn_to_the_front_starts_and_ends_gently() {
        let dt = DT as f32 / 1e6;
        for start in [1.4f32, -2.2, 0.2] {
            let (mut t, mut off) = (SitTurn::NEW, start);
            // The character has not turned yet: nothing.
            assert_eq!(t.step(off, 3.0, 1.57, dt), off);
            let (mut vel, mut n) = (0.0f32, 0);
            while off != 0.0 {
                let to = t.step(off, 0.0, 1.57, dt);
                let w = (off - to).abs() / dt;
                assert!(w <= 1.58 && to * start >= 0.0);
                if to != 0.0 {
                    assert!((w - vel).abs() <= TURN_ACCEL * dt * 1.05);
                }
                (off, vel, n) = (to, w, n + 1);
                assert!(n < 200);
            }
            assert!(n as f32 * dt < 4.5, "{start}: {n}");
        }
    }

    fn sits() -> LeaveSeen {
        LeaveSeen {
            set: true,
            pressed: false,
            veh: 77,
            fits: true,
            speed: 0.0,
            root: SEAT,
            head: Some(SEAT + EYE),
            turn: 0.0,
            bad: false,
            entering: false,
            stick: false,
            roams: Some(false),
        }
    }

    fn press() -> LeaveSeen {
        LeaveSeen {
            pressed: true,
            ..sits()
        }
    }

    fn out() -> LeaveSeen {
        let root = root_out(9000);
        LeaveSeen {
            veh: 0,
            root,
            head: Some(root + STAND),
            ..sits()
        }
    }

    /// How long (ms) it was hidden in the `ms` of `s`.
    fn walk(l: &mut Leave, now: &mut u64, ms: u64, s: LeaveSeen) -> u64 {
        let mut hid = 0;
        for _ in 0..(ms * 1000 / DT).max(1) {
            *now += DT;
            l.step(s, *now);
            hid += u64::from(l.hides()) * DT / 1000;
        }
        hid
    }

    /// The button, and the character moves.
    fn leaving(now: &mut u64) -> Leave {
        let mut l = Leave::NEW;
        walk(&mut l, now, 200, sits());
        assert!(!l.hides());
        walk(&mut l, now, 30, press());
        assert!(l.hides() && !l.going());
        let goes = LeaveSeen {
            root: SEAT + v(-0.1, 0.0, 0.0),
            ..press()
        };
        walk(&mut l, now, 30, goes);
        assert!(l.going());
        l
    }

    #[test]
    fn hidden_from_the_button_until_the_player_can_walk() {
        let mut now = 1_000_000;
        let (mut free, mut goes, mut blind, mut stick) = (out(), out(), out(), out());
        free.roams = Some(true);
        (goes.stick, goes.speed) = (true, 1.2);
        (blind.roams, blind.head) = (None, None);
        stick.stick = true;
        for (s, end) in [
            (free, End::Free),
            (goes, End::Walks),
            (out(), End::Stands),
            (blind, End::Stands),
        ] {
            let mut l = leaving(&mut now);
            walk(&mut l, &mut now, 60, out());
            assert!(l.going());
            walk(&mut l, &mut now, 500, s);
            assert!(!l.hides(), "{end:?}");
            assert_eq!(l.take().map(|e| e.0), Some(end));
            assert!(end.calm() && l.take().is_none());
        }
        // The stick pushed and nothing moves yet: not over for it.
        let mut l = leaving(&mut now);
        walk(&mut l, &mut now, 200, stick);
        assert!(l.going());
    }

    #[test]
    fn a_task_that_runs_all_the_time_ends_nothing_by_itself() {
        let (mut l, mut now) = (Leave::NEW, 1_000_000);
        let yes = |s: LeaveSeen| LeaveSeen {
            roams: Some(true),
            ..s
        };
        walk(&mut l, &mut now, 30, yes(press()));
        // Out from one call to the next counts as getting out as well.
        walk(&mut l, &mut now, 150, yes(out()));
        assert!(l.going());
        walk(&mut l, &mut now, 300, yes(out()));
        assert_eq!(l.take().map(|e| e.0), Some(End::Stands));
    }

    #[test]
    fn whatever_goes_wrong_shows_the_character_at_once() {
        let mut now = 1_000_000;
        let but = |mut s: LeaveSeen, f: fn(&mut LeaveSeen)| {
            f(&mut s);
            s
        };
        for (s, end) in [
            (but(out(), |s| s.bad = true), End::Bad),
            (but(sits(), |s| s.bad = true), End::Bad),
            (but(out(), |s| s.set = false), End::Bad),
            (but(sits(), |s| s.speed = 9.0), End::Bad),
            (but(sits(), |s| s.speed = f32::NAN), End::Bad),
            (but(sits(), |s| s.veh = 78), End::Other),
        ] {
            let mut l = leaving(&mut now);
            assert_eq!(walk(&mut l, &mut now, 30, s), 0, "{s:?}");
            assert_eq!(l.take().map(|e| e.0), Some(end), "{s:?}");
        }
        // Getting in again; but not the getting in from before, still on for a moment.
        let mut l = leaving(&mut now);
        let again = but(out(), |s| s.entering = true);
        walk(&mut l, &mut now, 60, again);
        assert!(l.going());
        walk(&mut l, &mut now, 30, out());
        assert_eq!(walk(&mut l, &mut now, 30, again), 0);
        assert_eq!(l.take().map(|e| e.0), Some(End::Other));
        // Out, and then in the same vehicle again by the game's doing.
        let mut l = leaving(&mut now);
        walk(&mut l, &mut now, 30, out());
        assert_eq!(walk(&mut l, &mut now, 30, sits()), 0);
        // No calls for a while (a scene, a menu).
        let mut l = leaving(&mut now);
        now += 2_000_000;
        assert_eq!(walk(&mut l, &mut now, 30, out()), 0);
    }

    #[test]
    fn the_view_comes_round_to_the_door_gently() {
        for whole in [1.57f32, -1.57, 0.4, -2.9] {
            for dt in [0.011f32, 0.032, 0.1] {
                let mut f = FaceTurn::NEW;
                f.begin(whole, 2.5);
                let (mut at, mut vel, mut t) = (0.0f32, 0.0f32, 0.0f32);
                while f.on() {
                    assert!((at + f.left() - whole).abs() < 1e-3);
                    let by = f.step(dt);
                    at += by;
                    t += dt;
                    // Never faster than 80 deg/s nor back, and no jolt in its speed (100 deg/s2).
                    assert!(
                        by * whole.signum() > -1e-4 && by.abs() <= 1.4 * dt,
                        "{whole} {by}"
                    );
                    assert!((by / dt - vel).abs() <= 1.75 * dt + 1e-2, "{whole} {t}");
                    vel = by / dt;
                    assert!(t < 5.2);
                }
                assert!((at - whole).abs() < 1e-3 && f.step(dt) == 0.0);
            }
        }
        // Half way it is to go to the other side, or to stop: the speed goes on from what it was.
        for other in [true, false] {
            let mut f = FaceTurn::NEW;
            f.begin(1.57, 2.5);
            let mut vel = 0.0;
            for _ in 0..125 {
                vel = f.step(0.01) / 0.01;
            }
            if other {
                f.begin(-2.0, 2.5);
            } else {
                f.stop();
            }
            assert!((f.step(0.01) / 0.01 - vel).abs() < 0.08);
            let mut more = 0.0;
            while f.on() {
                more += f.step(0.01);
            }
            assert!(
                if other {
                    (more + 2.0).abs() < 0.05
                } else {
                    (0.0..0.3).contains(&more)
                },
                "{more}"
            );
        }
        let mut f = FaceTurn::NEW;
        f.stop();
        f.begin(f32::NAN, 2.5);
        assert!(!f.on());
    }

    /// Run 58, 222.3 s: a quarter turn to the door, the stick pushed, and out 1168 ms after it began.
    #[test]
    fn walking_off_before_the_turn_is_over_is_no_step() {
        // (The left door; the vehicle's front is 0.)
        const OUT: f32 = 1.57;
        for (dt, ahead) in [(0.033f32, 0.0f32), (0.011, 0.0), (0.045, 0.4)] {
            let mut f = FaceTurn::NEW;
            f.begin(OUT, 2.5);
            let (mut view, mut t, mut most) = (0.0f32, 0.0f32, 0.0f32);
            let (mut is_out, mut path) = (false, None);
            while t < 4.0 {
                t += dt;
                let was = view;
                view += f.step(dt);
                if t > 1.168 && !is_out {
                    is_out = true;
                    assert!(OUT - view > 0.6, "{view}");
                    view = f.goes_out(view, Some(OUT), true, 2.5);
                }
                most = most.max((view - was).abs() / dt);
                // No picture turns by more than 4 degrees, nor faster than 90 a second.
                assert!((view - was).abs() < 0.07, "{t} {}", view - was);
                if is_out {
                    // The stick held as it is: one straight way, where it is to go when the turn is over.
                    let goes = view + ahead + f.left();
                    let from = *path.get_or_insert(goes);
                    assert!((goes - from).abs() < 1e-3 && (goes - OUT - ahead).abs() < 1e-3);
                }
            }
            assert!(most < 1.57 && (view - OUT).abs() < 1e-3 && !f.on());
        }
    }

    #[test]
    fn however_the_character_gets_out_the_view_comes_round_by_degrees() {
        // (Turned so far by then, the door faced already, the way out, where it ends.)
        for (done, faces, out, end) in [
            // Nothing was begun: the undrawn way was not on, or was over in the seat.
            (None, false, Some(1.57f32), 1.57f32),
            (None, false, Some(-1.57), -1.57),
            // The near door blocked: out on the other side, in the middle of the turn or after it.
            (Some(40), true, Some(-1.57), -1.57),
            (Some(200), true, Some(-1.57), -1.57),
            // The turn is over, and the head ate a part of it: no more of it.
            (Some(200), true, Some(1.9), 1.57),
            // Pulled out, a fall, the vehicle moves: no way out is known.
            (None, false, None, 0.0),
            (Some(40), true, None, 1.57),
        ] {
            let mut f = FaceTurn::NEW;
            let mut view = 0.0f32;
            if let Some(calls) = done {
                f.begin(1.57, 2.5);
                for _ in 0..calls {
                    view += f.step(0.033);
                }
            }
            let now = f.goes_out(view, out, faces, 2.5);
            assert!((now - view).abs() < 1e-6);
            for _ in 0..200 {
                let by = f.step(0.033);
                assert!(by.abs() < 0.07, "{by}");
                view += by;
            }
            assert!((view - end).abs() < 0.01, "{done:?} {out:?} {view}");
        }
        // Asked for with 0 it is at once, as the file says.
        let mut f = FaceTurn::NEW;
        assert_eq!(f.goes_out(0.0, Some(1.5), false, 0.0), 1.5);
    }

    #[test]
    fn the_players_own_turn_ends_it() {
        for (head, stick, takes) in [(0.0, 0.0, false), (0.5, 0.0, true), (0.0, -0.6, true)] {
            let (mut o, mut f) = (Own::NEW, FaceTurn::NEW);
            f.begin(1.57, 2.5);
            for _ in 0..35 {
                // (In the seat both are free.)
                assert!(!o.takes(false, Some(1.0), 1.0));
                f.step(0.033);
            }
            let (mut told, mut last, mut more) = (0, f.step(0.033), 0.0);
            for k in 0..100 {
                let h = 0.2 + head * (k as f32 / 10.0).min(1.0);
                if o.takes(f.on(), Some(h), if k > 3 { stick } else { 0.0 }) {
                    told += 1;
                    f.stop();
                }
                let by = f.step(0.033);
                assert!((by - last).abs() < 0.015, "{k}");
                last = by;
                more += by;
            }
            assert_eq!(told, i32::from(takes));
            assert!(!f.on() && (more > 0.8) != takes, "{more}");
        }
    }

    #[test]
    fn it_never_stays_hidden() {
        let mut now = 1_000_000;
        // The button does nothing.
        let mut l = Leave::NEW;
        assert!(walk(&mut l, &mut now, 20_000, press()) <= ARMED_US / 1000 + 70);
        assert_eq!(l.take().map(|e| e.0), Some(End::Nothing));
        // Stuck in the seat; a character that lies; a place that shakes for ever.
        let mut l = leaving(&mut now);
        assert!(walk(&mut l, &mut now, 20_000, sits()) <= IN_MOST_US / 1000 + 70);
        for shake in [0.0, 0.1] {
            let mut l = leaving(&mut now);
            let mut hid = 0;
            for k in 0..600 {
                let mut s = out();
                s.root.x += if k % 2 == 0 { shake } else { 0.0 };
                s.head = Some(s.root);
                hid += walk(&mut l, &mut now, 1, s);
            }
            assert!(hid <= OUT_MOST_US / 1000 + 70, "{hid}");
            assert!(!l.hides());
        }
        // And the word to the timer lapses when nobody says it again.
        set_off_head(0.33, 5_000_000);
        assert!(off_head(5_100_000) && !off_head(5_500_000));
        for near in [0.02, f32::NAN] {
            set_off_head(near, 5_100_000);
            assert!(!off_head(5_100_000));
        }
        set_unseen(true, 5_000_000);
        assert!(unseen(5_100_000) && !unseen(5_000_000 + UNSEEN_FRESH_US));
        set_unseen(false, 5_100_000);
        assert!(!unseen(5_100_001));
    }

    #[test]
    fn a_button_still_held_from_getting_in_is_no_getting_out() {
        // The enter button kept down from the street until after the character is in, which
        // then sits down (its place and its head move).
        let (mut l, mut now) = (Leave::NEW, 1_000_000);
        walk(&mut l, &mut now, 300, out());
        for k in 0..30 {
            let root = SEAT + v(-0.5 + k as f32 * 0.0166, 0.0, 0.0);
            let s = LeaveSeen { root, ..press() };
            assert_eq!(walk(&mut l, &mut now, 30, s), 0, "{k}");
        }
        // Let go and pressed again, it is.
        walk(&mut l, &mut now, 100, sits());
        assert!(walk(&mut l, &mut now, 60, press()) > 0);
    }

    #[test]
    fn it_does_not_begin_without_the_button_or_at_speed() {
        let mut now = 1_000_000;
        let at = |s: LeaveSeen, speed| LeaveSeen { speed, ..s };
        // Pulled out.
        let mut l = Leave::NEW;
        walk(&mut l, &mut now, 300, sits());
        assert_eq!(walk(&mut l, &mut now, 300, out()), 0);
        // A bike, a boat.
        let bike = LeaveSeen {
            fits: false,
            ..press()
        };
        walk(&mut l, &mut now, 30, sits());
        assert_eq!(walk(&mut l, &mut now, 300, bike), 0);
        // Jumped out at speed: nothing, in the vehicle or after.
        let mut l = Leave::NEW;
        assert_eq!(walk(&mut l, &mut now, 300, at(press(), 12.0)), 0);
        assert_eq!(walk(&mut l, &mut now, 900, at(out(), 12.0)), 0);
        // The car brakes for it: from the moment it is slow.
        let mut l = Leave::NEW;
        assert_eq!(walk(&mut l, &mut now, 900, at(press(), 6.0)), 0);
        walk(&mut l, &mut now, 30, at(press(), 1.0));
        assert!(l.hides());
    }

    /// (`veh_entry_soon`) The button 2.5 m from the door, the walk there, the door and the seat: the view
    /// moves from the first picture on, in one movement, never ahead of the car's side.
    #[test]
    fn getting_in_the_view_sets_off_at_the_button_and_is_one_movement() {
        let car = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let eyes = Vec3::new(0.0, 0.0, 0.65);
        // Walks from 0.4 s to 1.6 s; at the door until 2.6 s; then it is carried in, 1 s.
        let root = |t: f32| {
            let walked = -3.4 + 1.8 * (t - 0.4).clamp(0.0, 1.2);
            let carried = (t - 2.6).clamp(0.0, 1.0);
            Vec3::new(walked + 0.84 * carried, 0.1, 1.0 - 0.4 * carried)
        };
        let mut g = Glide::NEW;
        g.begin(Kind::In, root(0.0) + eyes, ZERO, root(0.0), Axes::WORLD, 1);
        let (mut was, mut first, mut stood, mut fastest) = (g.view(), None, 0u32, 0.0f32);
        for i in 1..180u64 {
            let (now, t) = (1 + i * 33_000, i as f32 * 0.033);
            let at = root(t);
            let inside = t > 2.7;
            if inside {
                g.frame(car);
                g.step(g.under_roof(Vec3::new(-0.4, 0.2, 1.15)), 0.0, at, now);
            } else {
                let speed = if (0.4..1.6).contains(&t) { 1.8 } else { 0.0 };
                let walks = g.walk_with(at, speed, now);
                let eye = g.eye_in(at);
                let eye = eye + towards(eye, g.since(now), t > 0.5);
                g.step(eye, if walks { 0.0 } else { speed }, at, now);
                assert!(g.view().x < -CAR_SIDE_M + 0.02, "{t}: {:?}", g.view());
            }
            let v = (g.view() - was).length() / 0.033;
            was = g.view();
            fastest = fastest.max(v);
            if v > 0.02 && first.is_none() {
                first = Some(t);
            }
            stood += u32::from((0.4..3.0).contains(&t) && v < 0.03);
        }
        assert!(first.is_some_and(|t| t < 0.35), "{first:?}");
        assert!(stood < 6, "{stood}");
        assert!(fastest < 2.6, "{fastest}");
        assert!((g.view() - Vec3::new(-0.4, 0.2, 1.15)).length() < 0.03);
    }

    /// Getting in as lib.rs `entry_tick` and `glide_view` do it, call by call: the character sits after
    /// 1 s, and 2 s after that the car, at `speed` (m/s) since a moment, turns at 68 degrees a second.
    /// With `ends` getting in is over as it drives or the character sits. When it was over (s), and
    /// the picture in the car's axes from the first call to 3 s after that.
    fn rides(speed: f32, ends: bool) -> (f32, Vec<Vec3>) {
        const CALL_S: f32 = 0.035;
        let seat = v(-0.39, 0.13, 0.60);
        let (mut at, mut heading) = (v(20.0, -30.0, 4.0), 0.4f32);
        let axes = |at: Vec3, h: f32| {
            let (s, c) = (libm::sinf(h), libm::cosf(h));
            Axes {
                id: 7,
                at,
                b: [v(c, s, 0.0), v(-s, c, 0.0), v(0.0, 0.0, 1.0)],
            }
        };
        let ax = axes(at, heading);
        let (mut g, mut now) = (Glide::NEW, 1_000_000u64);
        let from = seat + v(-0.6, 0.1, 0.25);
        g.begin(Kind::In, ax.from(from), ZERO, at, ax, now);
        let mut e = crate::car::Entry::begin(from, true, now, 7).with_own(true);
        let (mut over, mut seen) = (None, Vec::new());
        for k in 1..300 {
            let t = k as f32 * CALL_S;
            now += 35_000;
            if t > 3.0 {
                heading -= 68f32.to_radians() * CALL_S;
            }
            let goes = if t > 1.2 { speed } else { 0.0 };
            at = at + axes(at, heading).b[1] * (goes * CALL_S);
            let ax = axes(at, heading);
            if over.is_none() {
                // (`entry_tick` comes first: the view has the axes of the last call still.)
                e.carried = Some(g.eye(&ax));
                e.step(now, CALL_S, seat, Some(seat), t > 1.0, t > 1.0);
                if ends && t > 1.0 {
                    e.finish(now, Some(seat));
                }
            }
            g.frame(ax);
            if over.is_none() && e.over(now) {
                over = Some(t);
                assert!((e.rest() - seat).length() < 1e-3, "{:?}", e.rest());
                g.release(ax.from(e.rest()), false, true, now);
            }
            if over.is_none() {
                g.step(g.under_roof(e.goal()), 0.0, at, now);
                seen.push(ax.to(g.view()));
            } else {
                seen.push(seat + to_frame(ax.b, g.rest(now)));
            }
            if over.is_some_and(|o| t > o + 3.9) {
                break;
            }
        }
        (over.unwrap(), seen)
    }

    /// One getting in, as lib.rs does it: the times (s) count from the moment the game has the
    /// character in the vehicle.
    #[derive(Clone, Copy, Debug)]
    struct Gets {
        /// The view set off so long before; the character is carried from beside the car into the
        /// seat between these two; the engine runs from then on; it is bent down until then.
        set_off: f32,
        climbs: (f32, f32),
        engine: f32,
        bent: f32,
        /// The seat's place is known from another ride.
        known: bool,
    }

    /// The eyes' place in the seat (the car's axes), and the view there at every call from the
    /// moment the character is in.
    fn gets_in(c: Gets) -> (Vec3, Vec<Vec3>) {
        const CALL_S: f32 = 0.033;
        let car = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let (beside, seat) = (v(-1.10, 0.21, 0.18), v(-0.39, 0.13, 0.02));
        let eyes = v(0.0, -0.10, 0.55);
        let root = |t: f32| {
            let k = (t - c.climbs.0) / (c.climbs.1 - c.climbs.0);
            beside + (seat - beside) * k.clamp(0.0, 1.0)
        };
        let (mut g, mut now) = (Glide::NEW, 1_000_000u64);
        let stands = beside + v(0.0, 0.0, 0.65);
        g.begin(Kind::In, stands, ZERO, beside, Axes::WORLD, now);
        let (mut e, mut seen) = (None::<crate::car::Entry>, Vec::new());
        for k in 1..600 {
            let t = k as f32 * CALL_S - c.set_off;
            now += 33_000;
            let at = root(t);
            if t < 0.0 {
                let eye = g.eye_in(at);
                let eye = eye + towards(eye, g.since(now), true);
                g.step(eye, 0.0, at, now);
                continue;
            }
            let carried = g.eye(&car);
            let e = e.get_or_insert_with(|| {
                crate::car::Entry::begin(carried.0, c.known, now, 7).with_own(true)
            });
            e.carried = Some(carried);
            e.climbs = t < c.climbs.1 + 0.3;
            let sits = if e.climbs {
                crate::car::seat_ahead(at, Some(seat).filter(|_| c.known))
            } else {
                at
            };
            let down = if t < c.bent {
                v(0.08, 0.28, -0.22)
            } else {
                ZERO
            };
            let head = at + eyes + down;
            let (engine, still) = (t >= c.engine, t > c.climbs.1 + 0.5);
            // (Once it is finished lib.rs does not step it any more: its goal stays.)
            if !e.was_finished() {
                e.step(now, CALL_S, sits + eyes, Some(head), engine, still);
            }
            if engine && still && t > c.bent + 0.4 {
                e.finish(now, Some(head));
            }
            g.frame(car);
            g.step(g.under_roof(e.goal()), 0.0, at, now);
            seen.push(g.view());
        }
        (seat + eyes, seen)
    }

    #[test]
    fn once_the_character_is_in_the_view_goes_to_the_seat_and_only_then_to_the_wires() {
        let never = 1e9f32;
        for (set_off, climbs, engine, bent) in [
            // Not locked: on its way from the button on.
            (2.6, (0.0, 0.9), 1.5, 0.0),
            // Locked and opened late (run 50): the view sets off at the door; with the wires ...
            (0.5, (0.6, 2.4), 12.0, 12.0),
            // ... with the character low for the climb and the wires going on for ever ...
            (0.5, (0.6, 2.4), never, never),
            // ... and without.
            (0.5, (0.6, 2.4), 3.0, 0.0),
            // The door open already.
            (0.3, (0.0, 0.8), 1.2, 0.0),
            // Taken from its driver: the engine runs all along.
            (0.5, (1.0, 2.3), 0.0, 1.0),
        ] {
            for known in [true, false] {
                let c = Gets {
                    set_off,
                    climbs,
                    engine,
                    bent,
                    known,
                };
                let (eye, seen) = gets_in(c);
                // In the seat within 1.5 s whatever the character does, and from there only the slow
                // way to the wires and back, for a hotwire alone.
                let wires = bent > climbs.1;
                let dip = v(0.0, 0.10, -0.16);
                let mut low = 0.0f32;
                for (k, at) in seen.iter().enumerate().skip(45) {
                    let off = *at - eye;
                    let down = (off.z / dip.z).clamp(0.0, 1.0);
                    let beside = off - dip * if wires { down } else { 0.0 };
                    assert!(beside.length() < 0.12, "{c:?} {k}: {off:?}");
                    assert!(beside.z.abs() < 0.06, "{c:?} {k}: {off:?}");
                    // (Not before the character has climbed in.)
                    let early = (k as f32) * 0.033 < climbs.1 + 0.3;
                    assert!(!early || off.z > -0.06, "{c:?} {k}: {off:?}");
                    low = low.min(off.z);
                }
                assert_eq!(low < -0.15, wires, "{c:?} {low}");
                for w in seen[60..].windows(2) {
                    assert!((w[1] - w[0]).length() < 1.1 * SMALL.speed * 0.033, "{c:?}");
                }
                let end = seen[seen.len() - 1] - eye;
                assert!(end.length() < 0.02, "{c:?} {end:?}");
                // No faster than any other getting in.
                for w in seen.windows(2) {
                    assert!((w[1] - w[0]).length() < 1.1 * WAY.speed * 0.033, "{c:?}");
                }
            }
        }
    }

    #[test]
    fn a_getting_in_cut_short_halfway_goes_back_without_a_jump() {
        let car = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let (mut g, mut now) = (Glide::NEW, 1_000_000u64);
        let (door, eye) = (v(-1.1, 0.2, 0.8), v(-0.39, 0.03, 0.57));
        g.begin(Kind::In, door, ZERO, ZERO, car, now);
        for _ in 0..25 {
            now += 33_000;
            g.step(g.under_roof(eye), 0.0, ZERO, now);
        }
        let mut was = g.view();
        assert!((was - eye).length() > 0.05 && (was - door).length() > 0.05);
        // Out again: the mod's own view is the character's beside the car.
        g.release(door, true, false, now);
        for _ in 0..90 {
            now += 33_000;
            let at = door + g.rest(now);
            assert!((at - was).length() < 1.1 * QUICK.speed * 0.033);
            was = at;
        }
        assert!((was - door).length() < 0.01);
    }

    /// (eyewheel.rs) The car's wheel is measured while the view is on its way: the eyes' move for it is
    /// part of that way, and whatever is left of it goes on after the end without a jump.
    #[test]
    fn the_eyes_go_to_the_wheels_height_on_the_way_in() {
        let car = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let (door, seat) = (v(-0.9, 0.1, 0.9), v(-0.39, 0.03, 0.57));
        for ends in [30u64, 60] {
            let (mut g, mut now) = (Glide::NEW, 1_000_000u64);
            g.begin(Kind::In, door, ZERO, ZERO, car, now);
            let mut e = crate::car::Entry::begin(door, true, now, 7).with_own(true);
            let mut was = g.view();
            for k in 1..200u64 {
                now += 33_000;
                // 6 cm down in 1.1 s, from 0.7 s on.
                let by = v(0.0, 0.0, -0.06 * ease((k as f32 * 0.033 - 0.7) / 1.1));
                let at = if k < ends {
                    let (p, vel) = g.eye(&car);
                    e.carried = Some((p - by, vel));
                    e.step(now, 0.033, seat, Some(seat), false, false);
                    g.step(g.under_roof(e.goal() + by), 0.0, ZERO, now);
                    g.view()
                } else {
                    if k == ends {
                        e.finish(now, Some(seat));
                        assert!((e.rest() - seat).length() < 1e-4);
                        g.release(seat + by, false, true, now);
                    }
                    seat + by + g.rest(now)
                };
                assert!((at - was).length() < 1.3 * WAY.speed * 0.033, "{ends} {k}");
                was = at;
            }
            assert!((was - seat - v(0.0, 0.0, -0.06)).length() < 0.01, "{was:?}");
        }
    }

    #[test]
    fn driving_off_and_turning_hard_leaves_the_view_in_the_seat() {
        for ends in [false, true] {
            let (stood, still) = rides(0.0, ends);
            let (drove, moving) = rides(16.0, ends);
            // In the car's own frame it is the same way, whatever the car does meanwhile.
            assert_eq!((stood, still.len()), (drove, moving.len()), "{ends}");
            assert!(drove < if ends { 1.1 } else { 4.2 }, "{drove}");
            for (a, b) in still.iter().zip(&moving) {
                assert!((*a - *b).length() < 2e-3, "{ends} {a:?} {b:?}");
            }
            for w in moving.windows(2) {
                assert!((w[1] - w[0]).length() < 1.1 * WAY.speed * 0.035);
            }
            let last = moving[moving.len() - 1];
            assert!((last - v(-0.39, 0.13, 0.60)).length() < 0.01, "{last:?}");
        }
    }

    #[test]
    fn a_press_nothing_comes_of_or_a_walk_ends_it() {
        let none = SoonSeen {
            inside: false,
            near: true,
            task: false,
            stick: 0.0,
        };
        let run = |at_press: f32, after: &dyn Fn(u64) -> SoonSeen| {
            let mut s = Soon::NEW;
            let edge = s.press(true, false);
            assert!(edge);
            let press = SoonSeen {
                stick: at_press,
                ..none
            };
            s.step(edge, press, 1);
            assert!(s.on() && !s.press(true, false));
            (1..200u64).find_map(|i| {
                s.step(false, after(i * 33), i * 33_000)
                    .map(|c| (i * 33, c))
            })
        };
        let (ms, came) = run(0.0, &|_| none).unwrap();
        assert!(came == Came::Nothing && ms < 1600, "{ms}");
        let (ms, came) = run(0.0, &|ms| SoonSeen {
            stick: if ms > 300 { 0.9 } else { 0.0 },
            ..none
        })
        .unwrap();
        assert!(came == Came::Walks && ms < 560, "{ms}");
        // Running to the car as the button goes down is no wish to walk past it; the task takes it on.
        let (ms, came) = run(1.0, &|ms| SoonSeen {
            stick: 1.0,
            task: ms > 700,
            ..none
        })
        .unwrap();
        assert!(matches!(came, Came::Task(_)) && ms < 760, "{ms}");
        // No vehicle in reach, or in one: nothing.
        let mut s = Soon::NEW;
        s.step(
            true,
            SoonSeen {
                near: false,
                ..none
            },
            5,
        );
        assert!(!s.on() && !s.press(true, true));
    }

    #[test]
    fn towards_a_car_is_never_into_it_or_through_it() {
        for x in [-4.0f32, -2.0, -1.3, -1.0, 1.0, 1.5, 3.0] {
            for y in [-4.0f32, -2.0, 0.0, 1.0, 3.0] {
                for task in [false, true] {
                    let eye = Vec3::new(x, y, 1.6);
                    let to = eye + towards(eye, 9.0, task);
                    assert!((to - eye).length() < 0.64);
                    if y.abs() < CAR_ENDS_M {
                        assert!(to.x.abs() >= CAR_SIDE_M - 0.01 && to.x * x > 0.0, "{x} {y}");
                    }
                }
            }
        }
        // At the door it goes down a little too; the button alone moves little.
        let eye = Vec3::new(-1.6, 0.2, 1.6);
        assert!(towards(eye, 3.0, true).z < -0.14);
        assert!(towards(eye, 3.0, false).length() < 0.16);
        assert_eq!(towards(eye, 0.0, true).length(), 0.0);
    }

    #[test]
    fn held_at_a_lock_the_head_is_on_top_and_it_goes_on_from_there() {
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        let (from, spot) = (Vec3::new(0.0, 0.0, 1.62), Vec3::new(0.15, 0.10, 1.55));
        g.begin(Kind::Tool, from, ZERO, ZERO, Axes::WORLD, now);
        assert!(g.on() && !g.hides(now));
        for _ in 0..120 {
            now += 25_000;
            g.step(spot, 0.0, ZERO, now);
        }
        assert!((g.view() - spot).length() < 0.01);
        // The headset moves: the picture with it, at once and in full.
        let world = |d: [f32; 3]| Vec3::new(d[0], d[1], d[2]);
        let was = g.view();
        g.head(Some([0.0; 3]), world, None);
        g.head(Some([0.1, 0.0, 0.0]), world, None);
        assert!((g.view() - was - Vec3::new(0.1, 0.0, 0.0)).length() < 1e-5);
        // The door opens: on from where the picture is.
        let was = g.view();
        g.begin(Kind::In, was, ZERO, ZERO, Axes::WORLD, now);
        assert!((g.view() - was).length() < 1e-5);
    }

    /// Run 54, 468.4 s: out of the car, and the player walks off at once with the view 48 cm behind.
    #[test]
    fn over_as_the_player_walks_off_it_goes_on_without_a_step() {
        const CALL: u64 = 37_000;
        let dt = CALL as f32 / 1e6;
        for walks in [0.0f32, 0.6, 1.7] {
            let (mut g, mut now) = (Glide::NEW, 1_000_000);
            let mut own = Vec3::new(0.0, 0.0, 1.6);
            g.begin(Kind::Out, own, ZERO, ZERO, Axes::WORLD, now);
            g.beside(own, now);
            let (mut was, mut v) = (g.view(), ZERO);
            let mut most = 0.0f32;
            let mut go = |view: Vec3, steps: bool| {
                let now_v = (view - was) * (1.0 / dt);
                if steps {
                    most = most.max((now_v - v).length());
                }
                (was, v) = (view, now_v);
            };
            // (The character climbs out, 0.9 m at 1.1 m/s, and walks.)
            for k in 0..30 {
                now += CALL;
                own.x += if k < 22 { 1.1 } else { walks } * dt;
                g.beside(own, now);
                g.step(own, 1.1, own, now);
                go(g.view(), k > 24);
            }
            now += CALL;
            own.x += walks * dt;
            g.beside(own, now);
            g.release(own, false, true, now);
            g.follow();
            go(own + g.rest(now), true);
            let mut shown = 0;
            for k in 0..90 {
                now += CALL;
                own.x += walks * dt;
                shown = if g.hides(now) { k + 1 } else { shown };
                go(own + g.rest(now), true);
            }
            // (Of 2.5 m/s2 at most, some 0.1 m/s from one picture to the next.)
            assert!(most < 0.16, "{walks}: {most}");
            assert!((was - own).length() < 0.01, "{walks}");
            assert!(shown as u64 * CALL <= 1_300_000, "{walks}: {shown}");
        }
    }

    /// Run 63, 881.3 s: out of the car; the game puts the character at its standing height within a call, and the
    /// player walks off at once.
    #[test]
    fn walking_off_as_the_character_is_put_upright_the_view_never_goes_to_the_ground() {
        const CALL: u64 = 33_000;
        let dt = CALL as f32 / 1e6;
        // (How much it is put up in the last call; where the view was from there; a crouch of the player's own.)
        for (up, below, crouch) in [
            (0.18f32, 0.35f32, 0.0f32),
            (0.19, 0.0, 0.0),
            (0.18, -0.30, 0.0),
            (-0.18, 0.1, 0.0),
            (0.18, 0.35, -0.5),
        ] {
            let (mut g, mut now) = (Glide::NEW, 1_000_000);
            let stands = Vec3::new(0.0, 0.0, 1.6);
            let mut own = stands - Vec3::new(0.0, 0.0, up);
            let lean = Vec3::new(0.0, 0.0, crouch);
            let view = Vec3::new(-0.5, 0.0, 1.6 - below);
            g.begin(Kind::Out, view + lean, lean, ZERO, Axes::WORLD, now);
            for _ in 0..30 {
                now += CALL;
                g.beside(own, now);
                g.head(Some([0.0; 3]), |_| ZERO, Some(lean));
                g.step(view, 0.0, own, now);
            }
            now += CALL;
            own.z = 1.6;
            g.beside(own, now);
            // (That is what was taken for the speed of a character that goes up, or down.)
            assert!(g.other_speed() > 1.5, "{}", g.other_speed());
            let from = g.view();
            g.release(own + lean, false, true, now);
            g.follow();
            let floor = from.z.min(own.z + crouch) - 0.01;
            let (mut was, mut vel) = (from, ZERO);
            let mut there = 0.0;
            for k in 0..120 {
                now += CALL;
                own.x += 1.6 * dt;
                g.pace(1.6);
                let view = own + lean + g.rest(now);
                assert!(view.z > floor, "{up} {below} {k}: {view:?}");
                // No step up or down either.
                let v = (view - was) * (1.0 / dt);
                assert!((v.z - vel.z).abs() < 0.16, "{up} {below} {k}: {v:?}");
                (was, vel) = (view, v);
                if (view - own - lean).length() > 0.10 {
                    there = k as f32 * dt;
                }
            }
            assert!(there < 1.5, "{up} {below}: {there}");
        }
    }

    #[test]
    fn running_off_at_once_the_view_keeps_up() {
        // Run 61, 140.969 s: 962 ms after the button, 95 cm left, the character at 0.96 m/s then, and at a
        // sprint of 4.5 m/s within half a second.
        const CALL: u64 = 34_000;
        let dt = CALL as f32 / 1e6;
        let late = |runs: bool| {
            let (mut g, mut now) = (Glide::NEW, 1_000_000);
            let mut own = Vec3::new(0.0, 0.0, 1.6);
            g.begin(Kind::Out, own, ZERO, ZERO, Axes::WORLD, now);
            g.beside(own, now);
            for k in 0..28 {
                now += CALL;
                let goes = if k < 20 { 2.0 } else { 0.96 };
                own.x += goes * dt;
                g.beside(own, now);
                g.step(own, goes, own, now);
            }
            let (mut was, mut vel) = (g.view(), g.vel);
            now += CALL;
            own.x += 0.96 * dt;
            g.beside(own, now);
            g.release(own, false, true, now);
            g.follow();
            assert!((0.8..1.1).contains(&g.left()), "{}", g.left());
            let view = own + g.rest(now);
            (was, vel) = (view, (view - was) * (1.0 / dt));
            let (mut speed, mut most, mut there) = (0.96f32, 0.0f32, 0.0);
            for k in 1..120 {
                now += CALL;
                let faster = (speed + 7.0 * dt).min(4.5) - speed;
                speed += faster;
                own.x += speed * dt;
                g.pace(if runs { speed } else { 0.0 });
                let view = own + g.rest(now);
                let v = (view - was) * (1.0 / dt);
                // (What the view's speed changes by, less what the character's own does.)
                most = most.max((v - vel).length() - faster);
                (was, vel) = (view, v);
                if (view - own).length() > 0.15 {
                    there = k as f32 * dt;
                }
            }
            assert!((was - own).length() < 0.01);
            (there, most)
        };
        let ((with, step), (without, _)) = (late(true), late(false));
        // (It was 0.9 s; and no more than a third of a m/s from one picture to the next, at a sprint.)
        assert!(
            with < 0.65 && without > with + 0.2,
            "{with} {without} {step}"
        );
        assert!(step < 0.33, "{step}");
    }

    #[test]
    fn in_the_seat_what_is_left_does_not_grow() {
        // Run 61, 320.154 s: 6 cm left, and the view came in at 0.3 m/s.
        let ax = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let (mut g, mut now) = (Glide::NEW, 1_000_000);
        let seat = v(-0.4, 0.1, 0.6);
        g.begin(Kind::In, seat + v(-0.5, 0.0, 0.0), ZERO, seat, ax, now);
        while (g.view() - seat).length() > 0.06 {
            now += DT;
            g.beside(g.view(), now);
            g.step(seat, 0.0, seat, now);
        }
        now += DT;
        g.release(seat, false, true, now);
        let mut left = g.left();
        for _ in 0..60 {
            now += DT;
            g.rest(now);
            assert!(g.left() <= left + 1e-3, "{} {left}", g.left());
            left = g.left();
        }
        assert!(left < 0.01);
    }
}
