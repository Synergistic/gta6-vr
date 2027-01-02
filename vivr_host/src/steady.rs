//! `hand_steady`: the hands given to the game keep still when the player's do.
//!
//! The runtime says where a controller will be from where it is and how fast it goes. That speed trembles
//! with the hand (an arm held out shakes some ten times a second) and with the tracking, and every
//! millisecond of prediction makes more of it: a shake of 1 mm with none is about 1.7 mm at
//! `predict_ms = 25` (reckoned with made-up hands, `steady_tests.rs`; the real shake is in the log). The head has a filter of its own (`headfilter.rs`); the hands had none.
//!
//! Three things, each by degrees, so that there is never a step:
//!
//! * The prediction asked for (`predict_ms`) is whole in a quick move. In a slow one only the even part of
//!   the speed counts ([`SLOW_HZ`]), and a hand that only trembles has none.
//! * What is given follows at once when it is well behind ([`SHUT`], [`OPEN`]: how far, not how fast, so it
//!   is never further behind than a few millimetres) and slowly when the two are all but the same.
//! * In a slow even move it aims ahead by part of its own delay: a gun turned slowly is where it was without.
//!
//! All in the room's axes, before the head comes into it: turning the head or walking moves no hand.
//! A hand the cameras do not see is the runtime's guess: its place is not predicted further.

use crate::math::{qmul, Pose};

type V3 = [f32; 3];

/// A hand's place (m) and its turn (radians): behind by no more than SHUT it is only followed slowly, from
/// OPEN on at once.
const SHUT: [f32; 2] = [0.0015, 0.0044];
const OPEN: [f32; 2] = [0.008, 0.026];
/// Speeds (m/s, radians/s): up to SLOW only the even part of it is predicted, from QUICK on all of it.
const SLOW: [f32; 2] = [0.06, 0.21];
const QUICK: [f32; 2] = [0.30, 1.05];
/// How slowly a still hand is followed (s), and the speed's changes up to this (Hz) are its even part.
const STILL_S: f32 = 0.1;
const SLOW_HZ: f32 = 1.5;
/// The part of its own delay that is made good in a slow even move. (All of it would sway at the end.)
const MAKE_GOOD: f32 = 0.6;
/// The speed is told from two poses this far apart (s), at least.
pub(crate) const PROBE_S: f32 = 0.020;
/// A hand lost from the cameras' sight, or back in it: in so long (s).
const SEEN_S: f32 = 0.15;
/// For the log: a hand slower than this (m/s) is held still, and what changes faster than this (Hz) is shake.
const REST_MPS: f32 = 0.05;
const SHAKE_HZ: f32 = 2.0;

fn times(v: V3, by: f32) -> V3 {
    v.map(|x| x * by)
}

fn plus(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] + b[i])
}

fn less(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn size(v: V3) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

/// 0 up to `from`, 1 from `to` on, smooth between.
fn rise(x: f32, from: f32, to: f32) -> f32 {
    let s = ((x - from) / (to - from).max(1e-9)).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// How much of a new value a low-pass of `hz` takes after `dt`.
fn share(dt: f32, hz: f32) -> f32 {
    dt / (dt + 1.0 / (std::f32::consts::TAU * hz))
}

/// The turn from `from` to `to`, the short way, in the room's axes (axis times radians).
fn turn_between(from: [f32; 4], to: [f32; 4]) -> V3 {
    let d = qmul(to, [-from[0], -from[1], -from[2], from[3]]);
    let sign = if d[3] < 0.0 { -1.0 } else { 1.0 };
    let v = [d[0] * sign, d[1] * sign, d[2] * sign];
    let sine = size(v);
    if sine < 1e-7 {
        return times(v, 2.0);
    }
    times(v, 2.0 * sine.atan2(d[3] * sign) / sine)
}

/// `q` turned by `by`.
fn turned(q: [f32; 4], by: V3) -> [f32; 4] {
    let angle = size(by);
    let k = if angle < 1e-6 {
        0.5
    } else {
        (0.5 * angle).sin() / angle
    };
    let r = qmul([by[0] * k, by[1] * k, by[2] * k, (0.5 * angle).cos()], q);
    let n = r.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 1e-6 && n.is_finite() {
        r.map(|x| x / n)
    } else {
        q
    }
}

/// What the runtime says of a hand now.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Told {
    /// Where it is when this frame is shown, and [`Told::probe_s`] later.
    pub shown: Pose,
    pub probe: Pose,
    pub probe_s: f32,
    /// Where it is `predict_ms` later than that, and how long that is (s).
    pub ahead: Pose,
    pub ahead_s: f32,
    /// The cameras see it.
    pub tracked: bool,
}

/// The place's or the turn's part of the work.
#[derive(Clone, Copy, Debug, Default)]
struct Part {
    /// The speed while it was slow, and how much of the time that was (both fade): their quotient is the
    /// even part of the speed, and nothing of a quick move is left in it.
    slow: V3,
    time: f32,
}

/// What [`Part::plan`] says: how much to predict, how much to aim ahead for each second of delay, and how
/// quick the move is (0 to 1).
struct Plan {
    ahead: V3,
    lead: V3,
    quick: f32,
}

impl Part {
    fn even(&self) -> V3 {
        times(self.slow, 1.0 / self.time.max(1e-4))
    }

    /// `way`: from the pose at the frame's own time to the one `predict_ms` later; `sure`: how much of the
    /// prediction is to be had (0 to 1); `much`: `hand_steady`, as the thresholds' factor.
    fn plan(
        &mut self,
        k: usize,
        told: &Told,
        [way, speed]: [V3; 2],
        sure: f32,
        much: f32,
        dt: f32,
    ) -> Plan {
        let quick = rise(size(speed), SLOW[k] * much, QUICK[k] * much);
        let s = share(dt, SLOW_HZ);
        self.slow = plus(
            self.slow,
            times(less(times(speed, 1.0 - quick), self.slow), s),
        );
        self.time += (1.0 - quick - self.time) * s;
        let even = times(self.even(), 1.0 - quick);
        let calm = times(plus(times(way, quick), times(even, told.ahead_s)), sure);
        let whole = much.min(1.0);
        Plan {
            ahead: plus(way, times(less(calm, way), whole)),
            lead: times(even, MAKE_GOOD * whole),
            quick,
        }
    }

    /// The way to go now for a hand that is `behind` by so much.
    fn follow(&self, k: usize, plan: &Plan, behind: V3, much: f32, dt: f32) -> V3 {
        let shut = 1.0 - rise(size(behind), SHUT[k] * much, OPEN[k] * much);
        let late = STILL_S * much * shut * (1.0 - plan.quick);
        times(plus(behind, times(plan.lead, late)), dt / (dt + late))
    }
}

/// One hand.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Steady {
    given: Option<Pose>,
    place: Part,
    turn: Part,
    /// How much the cameras see it (0 to 1, slewed), and that they ever did (a runtime that never says so is
    /// not one that has lost it).
    seen: f32,
    ever_seen: bool,
}

impl Steady {
    pub(crate) fn forget(&mut self) {
        *self = Steady {
            ever_seen: self.ever_seen,
            ..Steady::default()
        };
    }

    /// The pose to give the game. `much`: `hand_steady` (0: as the runtime says, to 1); `dt`: since the
    /// last one (s).
    pub(crate) fn step(&mut self, told: &Told, much: f32, dt: f32) -> Pose {
        // At one half the numbers above are as they stand; at 1 all of them are twice that.
        let much = 2.0 * much.clamp(0.0, 1.0);
        self.ever_seen |= told.tracked;
        let there = if told.tracked || !self.ever_seen {
            1.0
        } else {
            0.0
        };
        let Some(last) = self.given.filter(|_| much > 0.0) else {
            self.seen = there;
            self.place = Part::default();
            self.turn = Part::default();
            self.given = Some(told.ahead);
            return told.ahead;
        };
        let dt = dt.clamp(0.002, 0.1);
        self.seen += (there - self.seen).clamp(-dt / SEEN_S, dt / SEEN_S);
        let per_s = 1.0 / told.probe_s.max(1e-3);

        let way = less(told.ahead.p, told.shown.p);
        let speed = times(less(told.probe.p, told.shown.p), per_s);
        let plan = self.place.plan(0, told, [way, speed], self.seen, much, dt);
        let behind = less(plus(told.shown.p, plan.ahead), last.p);
        let p = plus(last.p, self.place.follow(0, &plan, behind, much, dt));

        let way = turn_between(told.shown.q, told.ahead.q);
        let speed = times(turn_between(told.shown.q, told.probe.q), per_s);
        let plan = self.turn.plan(1, told, [way, speed], 1.0, much, dt);
        let behind = turn_between(last.q, turned(told.shown.q, plan.ahead));
        let q = turned(last.q, self.turn.follow(1, &plan, behind, much, dt));

        let out = Pose { q, p };
        let out = if p.iter().chain(&q).all(|v| v.is_finite()) {
            out
        } else {
            told.ahead
        };
        self.given = Some(out);
        out
    }

    /// The hand goes slowly or not at all.
    fn rests(&self) -> bool {
        self.place.time > 0.5 && size(self.place.even()) < REST_MPS
    }
}

/// How much a pose shakes: what it does faster than [`SHAKE_HZ`].
#[derive(Clone, Copy, Debug, Default)]
struct Shake {
    mean: Option<Pose>,
    /// Sums of the squares: m, radians.
    sum: [f32; 2],
}

impl Shake {
    fn see(&mut self, pose: Pose, rests: bool, dt: f32) {
        let Some(mean) = self.mean.filter(|_| rests) else {
            self.mean = Some(pose);
            return;
        };
        let off = [less(pose.p, mean.p), turn_between(mean.q, pose.q)];
        for (sum, v) in self.sum.iter_mut().zip(off) {
            *sum += v.iter().map(|x| x * x).sum::<f32>();
        }
        let s = share(dt, SHAKE_HZ);
        self.mean = Some(Pose {
            p: plus(mean.p, times(off[0], s)),
            q: turned(mean.q, times(off[1], s)),
        });
    }

    /// The sums so far, as mm and degrees over `n` frames; they begin anew.
    fn take(&mut self, n: u32) -> [f32; 2] {
        let sum = std::mem::take(&mut self.sum).map(|s| (s / n.max(1) as f32).sqrt());
        [sum[0] * 1000.0, sum[1].to_degrees()]
    }
}

/// Both hands, with what the log says of them.
#[derive(Default)]
pub(crate) struct Hands {
    hand: [Steady; 2],
    told: [Shake; 2],
    given: [Shake; 2],
    /// Headset frames since the last report: with the hand's place, those in which the cameras did not see
    /// it, those in which it rested.
    frames: [[u32; 3]; 2],
    /// The last frame's time (ns).
    at: Option<i64>,
}

impl Hands {
    /// The time since the last frame (s); `at`: this frame's (ns).
    pub(crate) fn next(&mut self, at: i64) -> f32 {
        let last = self.at.replace(at);
        last.map_or(0.011, |t| at.saturating_sub(t) as f32 * 1e-9)
            .clamp(0.002, 0.1)
    }

    pub(crate) fn forget(&mut self, k: usize) {
        self.hand[k].forget();
        self.told[k].mean = None;
        self.given[k].mean = None;
    }

    pub(crate) fn step(&mut self, k: usize, told: &Told, much: f32, dt: f32) -> Pose {
        let out = self.hand[k].step(told, much, dt);
        let rests = self.hand[k].rests();
        self.told[k].see(told.ahead, rests, dt);
        self.given[k].see(out, rests, dt);
        let n = &mut self.frames[k];
        n[0] += 1;
        n[1] += u32::from(!told.tracked);
        n[2] += u32::from(rests);
        out
    }

    /// For the log: what the last frames were like; `None` without hands.
    pub(crate) fn note(&mut self) -> Option<String> {
        let frames = std::mem::take(&mut self.frames);
        if frames.iter().all(|n| n[0] == 0) {
            return None;
        }
        let one = |k: usize, told: [f32; 2], given: [f32; 2]| {
            let [all, blind, rest] = frames[k];
            let part = |n: u32| 100.0 * n as f32 / all.max(1) as f32;
            format!(
                "{} held still or moved slowly {:.0} % of the time: it shook by {:.2} mm and {:.2} degrees as the runtime says it, {:.2} mm and {:.2} degrees as given to the game; not seen by the cameras {:.0} %",
                ["left", "right"][k],
                part(rest),
                told[0],
                told[1],
                given[0],
                given[1],
                part(blind)
            )
        };
        let [left, right] = [0, 1].map(|k| {
            let n = frames[k][2];
            one(k, self.told[k].take(n), self.given[k].take(n))
        });
        Some(format!("{left}; {right}"))
    }
}

#[cfg(test)]
#[path = "steady_tests.rs"]
mod tests;
