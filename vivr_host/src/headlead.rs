//! `head_lead`: the game draws each picture for where the head will be when that picture is really seen.
//!
//! A picture reaches the eyes some 65 ms after its head pose was taken (run 61: 5.9 headset frames), and nearly all
//! of that is the card drawing it and the processor preparing it: no waiting is left to take away (the emulator's
//! Reflex begins each game tick as late as the card allows; `early_wait` in vivr does it for a frame lock). The
//! headset turns the finished picture by what the head turned since, so the delay is not seen as such, but all
//! of that turn is missing at the picture's edge, and the sharp middle and the eyes' places lie that far off.
//! `predict_ms` covers a part of it, for the head and the hands alike, and more of it makes a held hand tremble.
//!
//! * `"turn"`: the head's turn alone is asked of the runtime for the delay the pictures really have (measured
//!   here), instead of for `predict_ms`. Only in a real turn: a still or slow head keeps the pose it has now,
//!   tremble and all. There is no filter: the head of the headset frame itself goes on for that long with the speed the
//!   runtime says it has (`XrSpaceVelocity`); where it says none, or one that is not so, as its last poses went
//!   ([`rate_of`]). So it does not matter whether, or how far, a runtime foretells a pose. What that adds to the pose the
//!   game would get is added to it as it is, smoothed by `head_filter` (on by default) or not. The pose given to the
//!   game is the one the picture is sent with.
//! * `"place"`: `move_between` draws what stands still for the place the head has in the headset frame itself. Without,
//!   the head's place goes with the moment the picture is of (`Clock::at`): even from frame to frame, but as late as
//!   the pictures are, some 40 ms with `predict_ms` 25. What is near then follows a lean that much later.
//! * `"both"`, and `"off"`.
//!
//! In the player's own recorded turns (704 steps of 32 bursts, runs 50 to 60) the headset had 4.3 degrees left to turn
//! a picture by above 60 degrees a second, and would have 1.4 with the lead; 1.6 and 0.8 between 20 and 60.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::config::HeadLead;
use crate::cuts::distance;
use crate::math::{qmul, Pose};

type Q = [f32; 4];

/// Never further ahead than this (ms): past it the head has changed its mind too often.
const MOST_MS: f32 = 70.0;
/// Pictures later than this (ms), or none for so long: the game stands or stutters, nothing is led.
const SLOW_MS: f32 = 130.0;
const STALE: Duration = Duration::from_millis(250);
/// Less than this over `predict_ms` (ms) is not worth it, and too short to tell the turn's speed from.
const LEAST_MS: f32 = 5.0;
/// A turn slower than the first (degrees a second) is not led, one faster than the second in full.
const TURN_DPS: [f32; 2] = [10.0, 25.0];
/// Faster is no head's turn (a recentre, tracking lost and found); and no more than this is ever led (degrees).
const RATE_MOST: f32 = 900.0;
const MOST_DEG: f32 = 15.0;
/// For the log: the head turns, and moves.
const TURNS_DPS: f32 = 20.0;
const MOVES_MPS: f32 = 0.05;
/// The head's own poses say how it turned over this long (ns).
const PAST_NS: std::ops::RangeInclusive<i64> = 5_000_000..=60_000_000;
/// The runtime's speed points the way the head went (cosine) and is about as much (parts of it), and how often that must
/// be so (0 to 1, smoothed) for it to be believed.
const SAME_WAY: f32 = 0.7;
const AS_MUCH: std::ops::RangeInclusive<f32> = 0.6..=1.7;
const TRUST_LEAST: f32 = 0.5;
/// For the log: a hand moves.
const HAND_MPS: f32 = 0.2;
/// Head poses remembered (1.4 s at 90 Hz).
const RING: usize = 128;

/// The turn `q` as its axis times its angle (radians).
fn turn_of(q: Q) -> [f32; 3] {
    let s = if q[3] < 0.0 { -1.0 } else { 1.0 };
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    if n < 1e-9 {
        return [0.0; 3];
    }
    let k = s * 2.0 * n.atan2(q[3].abs()) / n;
    [q[0] * k, q[1] * k, q[2] * k]
}

fn turn_by(v: [f32; 3]) -> Q {
    let a = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if a < 1e-9 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let (s, c) = (a * 0.5).sin_cos();
    [v[0] / a * s, v[1] / a * s, v[2] / a * s, c]
}

/// The turn from `a` to `b`, and its angle (degrees; right for very small ones too).
fn between(a: Q, b: Q) -> ([f32; 3], f32) {
    let v = turn_of(qmul(b, [-a[0], -a[1], -a[2], a[3]]));
    let rad = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (v, rad.to_degrees())
}

/// How far ahead the turn is taken (ms after the next headset frame), with pictures `delay_ms` late and
/// `predict_ms` covered already.
fn ahead_ms(delay_ms: f32, predict_ms: f32) -> Option<f32> {
    let to = delay_ms.min(MOST_MS);
    (delay_ms > 0.0 && delay_ms <= SLOW_MS && to - predict_ms >= LEAST_MS).then_some(to)
}

/// How long `v` is, in degrees when it is a turn.
fn deg(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
        .sqrt()
        .to_degrees()
}

fn same_way(a: [f32; 3], b: [f32; 3]) -> bool {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    dot.to_degrees() >= SAME_WAY * deg(a) * deg(b).to_radians()
}

/// What to add to the turn of the pose the game gets: `near` is that pose as the runtime told it, `here` the head in
/// the headset frame itself, which turns by `rate` (a turn a second), and `ahead_ms` how long after that frame the picture
/// is seen. Nothing for a slow head or no turn of a head.
fn more(near: Q, here: Q, rate: [f32; 3], ahead_ms: f32) -> [f32; 3] {
    let dps = deg(rate);
    // (Not a number is no turn either.)
    if !(TURN_DPS[0]..RATE_MOST).contains(&dps) {
        return [0.0; 3];
    }
    let then = qmul(turn_by(rate.map(|x| x * ahead_ms / 1000.0)), here);
    let (v, by) = between(near, then);
    if !by.is_finite() {
        return [0.0; 3];
    }
    let part = ((dps - TURN_DPS[0]) / (TURN_DPS[1] - TURN_DPS[0])).min(1.0)
        * (MOST_DEG / by.max(1e-3)).min(1.0);
    v.map(|x| x * part)
}

/// Who says how fast the head turns.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Word {
    /// The runtime's own speed.
    Runtime,
    /// The poses it foretells.
    Foretold,
    /// The poses of the last headset frames.
    Past,
}

/// How fast the head turns (a turn a second): `vel`, the runtime's speed, if it is believed; else as it turned, `past`; and
/// by the poses it foretells only where nothing else is known. (Run 64: SteamVR moves a foretold head by about a quarter
/// of what its speed makes.)
fn rate_of(
    vel: Option<[f32; 3]>,
    past: Option<[f32; 3]>,
    foretold: Option<[f32; 3]>,
) -> Option<([f32; 3], Word)> {
    let some = |v: Option<[f32; 3]>, from| v.filter(|v| deg(*v).is_finite()).map(|v| (v, from));
    some(vel, Word::Runtime)
        .or(some(past, Word::Past))
        .or(some(foretold, Word::Foretold))
}

/// What the runtime says of the head in one headset frame.
#[derive(Clone, Copy, Default)]
pub(crate) struct Told {
    /// The frame's time (ns).
    pub at_ns: i64,
    /// The head's turn `near.1` ms after it (`predict_ms`: the pose the game gets) and, for the lead, `far.1` ms after.
    pub near: Option<(Q, f32)>,
    pub far: Option<(Q, f32)>,
    /// At that time, with its place if it has one; and how it turns then (radians a second, in the poses' space).
    pub here: Option<(Q, Option<[f32; 3]>)>,
    pub vel: Option<[f32; 3]>,
}

/// What is known of one head pose given to the game.
#[derive(Clone, Copy)]
struct Given {
    seq: u32,
    at: Instant,
    /// Its turn without the lead and with it, whichever the game got.
    plain: Q,
    led: Q,
}

#[derive(Clone, Copy, Default)]
struct Sum {
    n: u32,
    sum: f32,
    most: f32,
}

impl Sum {
    fn add(&mut self, v: f32) {
        if v.is_finite() {
            *self = Sum {
                n: self.n + 1,
                sum: self.sum + v,
                most: self.most.max(v),
            };
        }
    }

    fn mean(&self) -> f32 {
        self.sum / self.n.max(1) as f32
    }
}

#[derive(Default)]
struct Counts {
    frames: u32,
    ahead: Sum,
    /// What the headset had left to turn the picture by (degrees), head turning: without the lead, with it.
    left: [Sum; 2],
    /// How far the place the picture was drawn for was off the head's in that headset frame (mm), head moving.
    off: Sum,
    /// From the head's pose to the game's present, and on to the headset taking the picture (ms).
    steps: [Sum; 2],
}

/// What the runtime makes of being asked ahead, while the head turns or a hand moves.
#[derive(Default)]
struct Asked {
    /// For `predict_ms` and for the lead: how far the head's turn is from that in the headset frame itself (degrees), and
    /// how far it goes in that time by its speed.
    head: [[Sum; 2]; 2],
    /// The same of the hands' places, for `predict_ms` (mm).
    hand: [Sum; 2],
    /// The head's speed as the runtime says it, and as its poses went (degrees a second).
    speed: [Sum; 2],
    /// Poses led by whose speed ([`Word`]).
    from: [u32; 3],
}

pub(crate) struct Lead {
    ring: Vec<Option<Given>>,
    /// How old pictures are when first shown (ms, smoothed; 0: not known), and when the last one was.
    delay_ms: f32,
    shown: Option<Instant>,
    told: Told,
    /// The heads of the last headset frames, the newest first, and how fast the head turns, by whose word.
    heads: [Option<(i64, Q)>; 2],
    rate: Option<([f32; 3], Word)>,
    /// How often the runtime's speed went the way the head did.
    trust: f32,
    /// Its place at the last headset frame, and whether it moves.
    was: Option<([f32; 3], Instant)>,
    moves: bool,
    /// Each hand's place in the last headset frame, for its speed.
    hands: [Option<(i64, [f32; 3])>; 2],
    counts: Counts,
    asked: Asked,
}

impl Lead {
    pub(crate) fn new() -> Lead {
        Lead {
            ring: vec![None; RING],
            delay_ms: 0.0,
            shown: None,
            told: Told::default(),
            heads: [None; 2],
            rate: None,
            trust: 1.0,
            was: None,
            moves: false,
            hands: [None; 2],
            counts: Counts::default(),
            asked: Asked::default(),
        }
    }

    /// How far ahead to ask for the head now (ms after the headset frame's time), if at all.
    pub(crate) fn ahead_ms(&self, predict_ms: f32, now: Instant) -> Option<f32> {
        self.shown
            .filter(|t| now.saturating_duration_since(*t) < STALE)?;
        ahead_ms(self.delay_ms, predict_ms)
    }

    /// A headset frame begins, with what the runtime says of the head.
    pub(crate) fn frame(&mut self, told: Told) {
        self.told = told;
        let Some((here, _)) = told.here else {
            (self.heads, self.rate) = ([None; 2], None);
            return;
        };
        // Over two headset frames: the poses of single ones tremble.
        let past = self.heads[1].or(self.heads[0]).and_then(|(t, q)| {
            let ns = told.at_ns - t;
            PAST_NS.contains(&ns).then(|| {
                let (v, _) = between(q, here);
                v.map(|x| x / (ns as f32 * 1e-9))
            })
        });
        self.heads = [Some((told.at_ns, here)), self.heads[0]];
        let turns = past.filter(|p| (TURNS_DPS..RATE_MOST).contains(&deg(*p)));
        if let (Some(v), Some(p)) = (told.vel, turns) {
            // (A speed in the head's own axes, and not the space's as it should be, fails here with the head tilted.)
            let same = AS_MUCH.contains(&(deg(v) / deg(p))) && same_way(v, p);
            self.trust += 0.05 * (f32::from(u8::from(same)) - self.trust);
            self.asked.speed[0].add(deg(v));
            self.asked.speed[1].add(deg(p));
        }
        let foretold = told.far.or(told.near).filter(|f| f.1 >= LEAST_MS);
        let foretold = foretold.map(|(q, ms)| between(here, q).0.map(|x| x / (ms / 1000.0)));
        self.rate = rate_of(
            told.vel.filter(|_| self.trust >= TRUST_LEAST),
            past,
            foretold,
        );
        if let Some(p) = turns {
            for (k, t) in [told.near, told.far].into_iter().enumerate() {
                if let Some((q, ms)) = t.filter(|t| t.1 > 0.0) {
                    self.asked.head[k][0].add(between(here, q).1);
                    self.asked.head[k][1].add(deg(p) * ms / 1000.0);
                }
            }
        }
    }

    /// The turn for the game in place of `plain`, the turn it would get (smoothed or not).
    pub(crate) fn turn(&mut self, plain: Q) -> Q {
        let t = &self.told;
        let (Some((near, _)), Some((_, ms)), Some((here, _)), Some((rate, from))) =
            (t.near, t.far, t.here, self.rate)
        else {
            return plain;
        };
        let v = more(near, here, rate, ms);
        if v == [0.0; 3] {
            return plain;
        }
        self.asked.from[from as usize] += 1;
        qmul(turn_by(v), plain)
    }

    /// The hand `k` in the headset frame at `at_ns`, and `ahead_ms` after it, as the runtime says: for the log.
    pub(crate) fn hand(
        &mut self,
        k: usize,
        at_ns: i64,
        here: [f32; 3],
        then: [f32; 3],
        ahead_ms: f32,
    ) {
        let Some((t, was)) = self.hands[k].replace((at_ns, here)) else {
            return;
        };
        let s = (at_ns - t) as f32 * 1e-9;
        if !PAST_NS.contains(&(at_ns - t)) || ahead_ms <= 0.0 {
            return;
        }
        let mps = distance(was, here) / s;
        if (HAND_MPS..10.0).contains(&mps) {
            self.asked.hand[0].add(distance(here, then) * 1000.0);
            self.asked.hand[1].add(mps * ahead_ms);
        }
    }

    /// The pose published as `seq`: `plain` as without the lead, `led` its turn with it; `placed`: its place counts.
    pub(crate) fn given(&mut self, seq: u32, plain: Pose, led: Q, placed: bool, now: Instant) {
        // (Out of focus or just recentred its place is given to nobody.)
        if let Some(h) = self.told.here.as_mut().filter(|_| !placed) {
            h.1 = None;
        }
        self.ring[(seq as usize >> 1) % RING] = Some(Given {
            seq,
            at: now,
            plain: plain.q,
            led,
        });
        self.counts.frames += 1;
        let (_, deg) = between(plain.q, led);
        if deg > 0.01 {
            self.counts.ahead.add(deg);
        }
        let is = self.place().map(|p| (p, now));
        let was = std::mem::replace(&mut self.was, is);
        self.moves = match (was, self.was) {
            (Some((a, t)), Some((b, _))) => {
                let s = now.saturating_duration_since(t).as_secs_f32();
                (0.002..0.1).contains(&s) && distance(a, b) / s >= MOVES_MPS
            }
            _ => false,
        };
    }

    fn of(&self, seq: u32) -> Option<&Given> {
        self.ring[(seq as usize >> 1) % RING]
            .as_ref()
            .filter(|g| seq != 0 && g.seq == seq)
    }

    /// Where the head is in this headset frame.
    pub(crate) fn place(&self) -> Option<[f32; 3]> {
        self.told.here?.1
    }

    /// A new picture (the present `serial`, drawn with the pose `seq`) is shown, `age_ms` after that pose.
    pub(crate) fn shown(&mut self, seq: u32, serial: u64, age_ms: f32, now: Instant) {
        let again = self
            .shown
            .replace(now)
            .is_some_and(|t| now.saturating_duration_since(t) < STALE);
        if !(age_ms.is_finite() && (1.0..500.0).contains(&age_ms)) {
            return;
        }
        // (After a pause it is learnt anew.)
        self.delay_ms = if again && self.delay_ms > 0.0 {
            self.delay_ms + 0.1 * (age_ms - self.delay_ms)
        } else {
            age_ms
        };
        let (Some(g), Some(t)) = (self.of(seq).copied(), presented_at(serial)) else {
            return;
        };
        if let (Some(a), Some(b)) = (
            t.checked_duration_since(g.at),
            now.checked_duration_since(t),
        ) {
            self.counts.steps[0].add(a.as_secs_f32() * 1000.0);
            self.counts.steps[1].add(b.as_secs_f32() * 1000.0);
        }
    }

    /// A headset frame shows the picture drawn with the pose `seq`, for the head at `drawn_for`; `interval_ms`: between
    /// two such frames.
    pub(crate) fn seen(
        &mut self,
        seq: u32,
        drawn_for: Option<[f32; 3]>,
        newest: u32,
        interval_ms: f32,
    ) {
        let Some((here, place)) = self.told.here else {
            return;
        };
        if let (Some(a), Some(b), true) = (drawn_for, place, self.moves) {
            self.counts.off.add(distance(a, b) * 1000.0);
        }
        // The head's own speed, from the poses given as it went (plain: what the runtime says).
        let (Some(a), Some(b)) = (self.of(newest.wrapping_sub(6)), self.of(newest)) else {
            return;
        };
        let dps = between(a.plain, b.plain).1 / (3.0 * interval_ms / 1000.0);
        if !(TURNS_DPS..RATE_MOST).contains(&dps) {
            return;
        }
        let Some(g) = self.of(seq).copied() else {
            return;
        };
        self.counts.left[0].add(between(g.plain, here).1);
        self.counts.left[1].add(between(g.led, here).1);
    }

    /// For the log, since the last time.
    pub(crate) fn note(&mut self, how: HeadLead) -> Option<String> {
        let c = std::mem::take(&mut self.counts);
        if c.steps[0].n == 0 && c.left[0].n == 0 {
            return None;
        }
        Some(format!(
            "pictures {:.1} ms old when shown: {:.1} (most {:.1}) from the head's pose to the game's present, {:.1} (most {:.1}) until the card had it and the headset took it ({} pictures); head turning ({} headset frames of {}): the headset had {:.2} deg left to turn the picture by on average (most {:.1}) without the lead, {:.2} (most {:.1}) with it: {}, {:.2} deg led (most {:.1}) in {} poses; head moving ({}): the pictures were drawn for a place {:.1} mm off the head's on average (most {:.1}), {}",
            self.delay_ms,
            c.steps[0].mean(),
            c.steps[0].most,
            c.steps[1].mean(),
            c.steps[1].most,
            c.steps[0].n,
            c.left[0].n,
            c.frames,
            c.left[0].mean(),
            c.left[0].most,
            c.left[1].mean(),
            c.left[1].most,
            if how.turn() { "IN USE" } else { "not in use" },
            c.ahead.mean(),
            c.ahead.most,
            c.ahead.n,
            c.off.n,
            c.off.mean(),
            c.off.most,
            if how.place() { "its own asked for" } else { "as late as they are" },
        ))
    }

    /// For the log: whether the runtime foretells, since the last time.
    pub(crate) fn note_asked(&mut self) -> Option<String> {
        let a = std::mem::take(&mut self.asked);
        let [near, far] = a.head;
        if near[0].n == 0 && far[0].n == 0 && a.hand[0].n == 0 {
            return None;
        }
        Some(format!(
            "asked for predict_ms the runtime turns the head on by {:.2} deg on average, where its speed makes {:.2} ({} headset frames, head turning); asked for the lead {:.2}, where it makes {:.2} ({}); it says a speed in {} of them, {:.0} deg/s on average where the poses went by {:.0} (the same way: {:.0} %); led by that speed {} poses, by the poses it foretells {}, by those before {}; asked for predict_ms it moves the hands on by {:.1} mm, where their speed makes {:.1} ({}, a hand moving)",
            near[0].mean(),
            near[1].mean(),
            near[0].n,
            far[0].mean(),
            far[1].mean(),
            far[0].n,
            a.speed[0].n,
            a.speed[0].mean(),
            a.speed[1].mean(),
            self.trust * 100.0,
            a.from[Word::Runtime as usize],
            a.from[Word::Foretold as usize],
            a.from[Word::Past as usize],
            a.hand[0].mean(),
            a.hand[1].mean(),
            a.hand[0].n,
        ))
    }
}

/// When the last presents came: the present's number (16 bits) and the time (us since `EPOCH`), in one word each, so
/// that the present hook never waits for the headset's thread.
static PRESENTS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static EPOCH: OnceLock<Instant> = OnceLock::new();
const TIME_BITS: u32 = 48;

/// The present hook: the picture `serial` is handed to the card now.
pub(crate) fn presented(serial: u64) {
    let us = EPOCH.get_or_init(Instant::now).elapsed().as_micros() as u64;
    PRESENTS[(serial % 8) as usize].store(
        (serial << TIME_BITS) | (us & ((1 << TIME_BITS) - 1)),
        Ordering::Relaxed,
    );
}

fn presented_at(serial: u64) -> Option<Instant> {
    let w = PRESENTS[(serial % 8) as usize].load(Ordering::Relaxed);
    if w == 0 || w >> TIME_BITS != serial & 0xFFFF {
        return None;
    }
    Some(*EPOCH.get()? + Duration::from_micros(w & ((1 << TIME_BITS) - 1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::from_yaw;

    const FRAME_MS: f32 = 1000.0 / 90.0;

    fn yaw(deg: f32) -> Q {
        from_yaw(deg.to_radians())
    }

    fn apart(a: Q, b: Q) -> f32 {
        between(a, b).1
    }

    /// A turn to the side, `dps` degrees a second.
    fn aside(dps: f32) -> [f32; 3] {
        [0.0, dps.to_radians(), 0.0]
    }

    /// What is added, in degrees to the side, for a head at 10 degrees and a pose for the game `near_ms` after it.
    fn added(dps: f32, near_ms: f32) -> f32 {
        let near = yaw(10.0 + dps * near_ms / 1000.0);
        more(near, yaw(10.0), aside(dps), 65.0)[1].to_degrees()
    }

    #[test]
    fn a_turn_is_led_in_full_and_a_still_head_not_at_all() {
        for way in [1.0, -1.0] {
            // 100 degrees a second: 6.5 degrees until the picture is seen, 2.5 of them in the pose already; or none, with a
            // runtime that holds its poses.
            assert!((added(way * 100.0, 25.0) - way * 4.0).abs() < 0.01);
            assert!((added(way * 100.0, 0.0) - way * 6.5).abs() < 0.01);
            // A tremble, and a slow look: nothing at all.
            assert_eq!(more(yaw(10.2), yaw(10.0), aside(way * 5.0), 65.0), [0.0; 3]);
        }
    }

    #[test]
    fn it_grows_without_a_step_and_never_past_the_most() {
        let mut last = 0.0;
        for n in 0..=1700 {
            let dps = n as f32 * 0.5;
            let by = added(dps, 25.0);
            assert!(
                by <= dps * 0.04 + 0.01 && by <= MOST_DEG + 0.01,
                "{dps}: {by}"
            );
            assert!(by - last < 0.06 && by >= last - 0.01, "{dps}: {last} {by}");
            last = by;
        }
        assert!(last > MOST_DEG - 0.01);
        // A jump of the space is no turn, and neither is nonsense.
        assert_eq!(more(yaw(0.0), yaw(0.0), aside(3000.0), 65.0), [0.0; 3]);
        assert_eq!(more(yaw(0.0), yaw(0.0), [f32::NAN; 3], 65.0), [0.0; 3]);
        assert_eq!(more([f32::NAN; 4], yaw(0.0), aside(100.0), 65.0), [0.0; 3]);
    }

    #[test]
    fn the_runtimes_speed_goes_first_and_what_it_foretells_last() {
        let (a, b, c) = (Some(aside(90.0)), Some(aside(100.0)), Some(aside(25.0)));
        assert_eq!(rate_of(a, b, c), Some((aside(90.0), Word::Runtime)));
        assert_eq!(rate_of(None, b, c), Some((aside(100.0), Word::Past)));
        assert_eq!(rate_of(None, None, c), Some((aside(25.0), Word::Foretold)));
        assert_eq!(rate_of(Some([f32::NAN; 3]), None, None), None);
    }

    #[test]
    fn the_lead_is_the_pictures_own_delay_within_bounds() {
        assert_eq!(ahead_ms(65.0, 25.0), Some(65.0));
        assert_eq!(ahead_ms(90.0, 25.0), Some(MOST_MS));
        // Not known, covered already, or a game that stutters.
        assert_eq!(ahead_ms(0.0, 25.0), None);
        assert_eq!(ahead_ms(65.0, 62.0), None);
        assert_eq!(ahead_ms(140.0, 0.0), None);
        assert_eq!(ahead_ms(f32::NAN, 0.0), None);
    }

    #[test]
    fn no_pictures_no_lead() {
        let mut l = Lead::new();
        let t = Instant::now();
        assert_eq!(l.ahead_ms(25.0, t), None);
        l.shown(2, 1, 65.0, t);
        assert_eq!(l.ahead_ms(25.0, t), Some(65.0));
        assert_eq!(l.ahead_ms(25.0, t + Duration::from_millis(300)), None);
        // And after the pause the first picture's delay counts at once.
        l.shown(2, 2, 50.0, t + Duration::from_millis(400));
        assert_eq!(l.ahead_ms(25.0, t + Duration::from_millis(401)), Some(50.0));
    }

    /// A runtime that foretells by `part` of the speed of the last headset frame, and says that speed (`Some`: turned
    /// round by so many degrees from that space's axes, and so much of it) or not.
    struct Runtime {
        part: f32,
        speed: Option<(f32, f32)>,
    }

    const TRUE: Option<(f32, f32)> = Some((0.0, 1.0));
    const SPEAKS: Runtime = Runtime {
        part: 1.0,
        speed: TRUE,
    };
    /// As SteamVR was in run 64, as far as its numbers say; and the same with no speed told, or a speed damped as well.
    const DAMPS: Runtime = Runtime {
        part: 0.25,
        speed: TRUE,
    };
    const DAMPS_SILENT: Runtime = Runtime {
        part: 0.25,
        speed: None,
    };
    const DAMPS_BOTH: Runtime = Runtime {
        part: 0.25,
        speed: Some((0.0, 0.25)),
    };
    /// Holds its poses.
    const HOLDS: Runtime = Runtime {
        part: 0.0,
        speed: TRUE,
    };
    /// Foretells a good half.
    const HALF_SILENT: Runtime = Runtime {
        part: 0.6,
        speed: None,
    };

    /// Runs a head along `yaw_at` (degrees at a time in ms) at 90 Hz for `frames` with pictures 6 frames late, one in
    /// three frames new, and poses asked for 25 ms ahead; `off`: what the smoothing leaves the game's pose off the
    /// runtime's (degrees). Gives what was left to turn without the lead and with it.
    fn run_on(
        rt: &Runtime,
        frames: u32,
        off: f32,
        yaw_at: impl Fn(f32) -> f32,
    ) -> (Lead, [Sum; 2]) {
        let mut l = Lead::new();
        let start = Instant::now();
        let speed = |t: f32| (yaw_at(t) - yaw_at(t - FRAME_MS)) / FRAME_MS;
        let told = |t: f32, ahead: f32| yaw(yaw_at(t) + speed(t) * ahead * rt.part);
        for n in 1..frames {
            let t = n as f32 * FRAME_MS;
            let now = start + Duration::from_micros((t * 1000.0) as u64);
            l.frame(Told {
                at_ns: (t * 1e6) as i64,
                near: Some((told(t, 25.0), 25.0)),
                far: l.ahead_ms(25.0, now).map(|ms| (told(t, ms), ms)),
                here: Some((yaw(yaw_at(t)), Some([0.0; 3]))),
                vel: rt.speed.map(|(round, part)| {
                    crate::math::rotate(
                        turn_by([round.to_radians(), 0.0, 0.0]),
                        aside(speed(t) * 1000.0 * part),
                    )
                }),
            });
            let plain = qmul(yaw(off), told(t, 25.0));
            let given = l.turn(plain);
            let p = Pose {
                q: plain,
                p: [0.0; 3],
            };
            l.given(2 * n, p, given, true, now);
            if n > 8 {
                let seq = 2 * (n - 6 - n % 3);
                if n % 3 == 0 {
                    l.shown(seq, 0, 6.0 * FRAME_MS, now);
                }
                l.seen(seq, None, 2 * n, FRAME_MS);
            }
        }
        let left = l.counts.left;
        (l, left)
    }

    fn run(yaw_at: impl Fn(f32) -> f32) -> (f32, f32) {
        let (_, left) = run_on(&SPEAKS, 400, 0.0, yaw_at);
        (left[0].mean(), left[1].mean())
    }

    #[test]
    fn less_is_left_to_turn_in_even_and_in_swinging_turns() {
        let (before, after) = run(|t| t * 0.1);
        assert!(before > 4.5 && after < 1.5, "{before} {after}");
        // Left and right, 30 degrees each way, in 1.5 s: most of it is gaining or losing speed.
        let (before, after) = run(|t| 30.0 * (t / 1500.0 * std::f32::consts::TAU).sin());
        assert!(before > 3.0 && after < 0.6 * before, "{before} {after}");
        // A head that only looks around slowly: nothing counted, nothing led.
        assert_eq!(run(|t| t * 0.005), (0.0, 0.0));
    }

    /// Every kind of runtime, and by whose word the head is led; the log says which kind it is.
    #[test]
    fn a_runtime_that_holds_or_damps_its_poses_is_led_as_well() {
        for (rt, from) in [
            (SPEAKS, Word::Runtime),
            (DAMPS, Word::Runtime),
            (HOLDS, Word::Runtime),
            (DAMPS_SILENT, Word::Past),
            (HALF_SILENT, Word::Past),
            (DAMPS_BOTH, Word::Past),
        ] {
            let (mut l, left) = run_on(&rt, 400, 0.0, |t| t * 0.1);
            let (before, after) = (left[0].mean(), left[1].mean());
            // (Shown 6 to 8 headset frames after the pose, which has a part of 25 ms.)
            let due = 7.8 - 2.5 * rt.part;
            assert!((before - due).abs() < 0.4, "{from:?} {}: {before}", rt.part);
            assert!(after < 1.5, "{from:?} {}: {after}", rt.part);
            assert!(l.asked.from[from as usize] > 300, "{:?}", l.asked.from);
            for sums in l.asked.head {
                assert!((sums[0].mean() - rt.part * sums[1].mean()).abs() < 0.1);
            }
            let [near, far] = l.asked.head;
            assert!((near[1].mean() - 2.5).abs() < 0.1 && far[1].mean() > 6.0);
            assert!(l.note_asked().is_some() && l.note_asked().is_none());
        }
    }

    #[test]
    fn a_smoothed_pose_is_led_by_as_much() {
        // (Run 64: `head_filter` is on by default, and the lead was left out with it.)
        let (_, left) = run_on(&SPEAKS, 400, 0.0, |t| t * 0.1);
        let (l, off) = run_on(&SPEAKS, 400, -0.3, |t| t * 0.1);
        assert!(l.counts.ahead.n > 300 && l.counts.ahead.mean() > 3.5);
        assert!((off[1].mean() - left[1].mean() - 0.3).abs() < 0.05);
    }

    #[test]
    fn a_speed_in_other_axes_is_not_believed_for_long() {
        let odd = Runtime {
            part: 1.0,
            speed: Some((80.0, 1.0)),
        };
        let (l, left) = run_on(&odd, 400, 0.0, |t| t * 0.1);
        assert!(l.trust < 0.1);
        let [runtime, _, past] = l.asked.from;
        assert!(runtime < 30 && past > 300, "{:?}", l.asked.from);
        assert!(left[1].mean() < 2.0, "{}", left[1].mean());
    }

    /// Fast looks up and down as the player made them (run 64, two recordings): headset frames and degrees.
    #[rustfmt::skip]
    const LOOKS: [&[(f32, f32)]; 2] = [
        &[
            (0.0, -31.0), (3.0, -30.6), (6.0, -27.5), (9.0, -16.8), (12.0, -12.1), (15.0, -4.9),
            (17.0, 0.1), (20.0, 6.4), (23.0, 13.4), (26.0, 18.5), (29.0, 22.6), (31.0, 24.8),
            (34.0, 27.4), (37.0, 28.3), (40.0, 27.4), (43.0, 23.8), (46.0, 18.7), (49.0, 13.2),
            (52.0, 7.1), (55.0, -0.2), (58.0, -7.9), (61.0, -15.9), (65.0, -26.8), (68.0, -32.8),
        ],
        &[
            (0.0, -8.0), (3.0, -9.1), (6.0, -21.0), (8.0, -23.9), (11.0, -26.8), (13.0, -28.3),
            (16.0, -27.7), (19.0, -27.0), (22.0, -28.0), (25.0, -25.6), (28.0, -19.2), (31.0, -9.5),
            (34.0, -0.1), (37.0, 7.1), (40.0, 15.4), (44.0, 23.6), (47.0, 25.8), (50.0, 32.0),
            (53.0, 35.9), (56.0, 37.0), (59.0, 33.0), (63.0, 25.0), (65.0, 19.7), (68.0, 14.7),
        ],
    ];

    fn look(of: &[(f32, f32)], t_ms: f32) -> f32 {
        let f = (t_ms / FRAME_MS - 10.0).clamp(of[0].0, of[of.len() - 1].0);
        let k = of.iter().rposition(|p| p.0 <= f).unwrap().min(of.len() - 2);
        let ((a, from), (b, to)) = (of[k], of[k + 1]);
        from + (to - from) * (f - a) / (b - a)
    }

    /// Where the head turns round or stops it goes on too far for a moment: still less is left on average, and the worst
    /// is hardly worse than it was.
    #[test]
    fn looks_that_turn_round_are_better_led_than_not() {
        for of in LOOKS {
            for rt in [SPEAKS, DAMPS, DAMPS_SILENT, DAMPS_BOTH, HOLDS] {
                let (_, [before, after]) = run_on(&rt, 79, 0.0, |t| look(of, t));
                let say = format!(
                    "{} {:?}: {:.1} ({:.1}) {:.1} ({:.1})",
                    rt.part,
                    rt.speed,
                    before.mean(),
                    before.most,
                    after.mean(),
                    after.most
                );
                println!("{say}");
                assert!(
                    before.mean() > 5.0 && after.mean() < 0.9 * before.mean(),
                    "{say}"
                );
                assert!(after.most < before.most + 2.0, "{say}");
            }
        }
    }

    #[test]
    fn what_the_runtime_makes_of_a_hand_is_counted_when_it_moves() {
        let mut l = Lead::new();
        for n in 0..10i64 {
            // 1 m/s and told 25 mm ahead; the other hand still.
            let at = [n as f32 * 0.011_111, 0.0, 0.0];
            l.hand(0, n * 11_111_111, at, [at[0] + 0.025, 0.0, 0.0], 25.0);
            l.hand(1, n * 11_111_111, [0.0; 3], [0.0; 3], 25.0);
        }
        let [gave, due] = l.asked.hand;
        assert_eq!(gave.n, 9);
        assert!((gave.mean() - 25.0).abs() < 0.1 && (due.mean() - 25.0).abs() < 0.1);
    }

    /// The place of a head that goes sideways by 3 mm a headset frame, 6 frames late without the setting: as the clock of
    /// `move_between` says, whose moment is that much before the newest head pose.
    #[test]
    fn the_place_is_the_headset_frames_own() {
        let mut c = crate::ahead::Clock::default();
        for n in 0..60u32 {
            c.picture(n + 1, 2 * (100 + 3 * n), 2 * (106 + 3 * n));
        }
        let newest = 2 * (106 + 3 * 59) + 2;
        let moment = c.at(newest).1;
        assert!((moment - 1.0).abs() < 0.1, "{moment}");
        let late = (newest - 2 * (100 + 3 * 59)) as f32 / 2.0 - moment;
        assert!((late - 6.0).abs() < 0.1, "{late}");

        let mut l = Lead::new();
        let start = Instant::now();
        let at = |n: u32| [n as f32 * 0.003, 0.0, 0.0];
        for n in 1..40u32 {
            l.frame(Told {
                here: Some((yaw(0.0), Some(at(n)))),
                ..Told::default()
            });
            let now = start + Duration::from_micros(u64::from(n) * 11_111);
            let pose = Pose {
                q: yaw(0.0),
                p: at(n),
            };
            l.given(2 * n, pose, pose.q, true, now);
            assert_eq!(l.place(), Some(at(n)));
            if n > 8 {
                l.seen(2 * (n - 6), Some(at(n - 6)), 2 * n, FRAME_MS);
            }
        }
        assert!((l.counts.off.mean() - 18.0).abs() < 0.1);
        // Out of focus or just recentred: no place of its own, the clock's is taken.
        l.given(80, Pose::IDENTITY, yaw(0.0), false, start);
        assert_eq!(l.place(), None);
        l.frame(Told::default());
        assert_eq!(l.place(), None);
    }

    #[test]
    fn a_present_is_known_by_its_number() {
        let before = Instant::now();
        presented(0x1_0003);
        let at = presented_at(0x1_0003).unwrap();
        // (Kept in whole microseconds.)
        assert!(at + Duration::from_micros(2) >= before && at <= Instant::now());
        assert!(presented_at(0x1_0003 + 8).is_none());
    }
}
