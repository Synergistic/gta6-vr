//! (0.5.52) A wider view while the head turns (`square_turn_ms`). A picture reaches the eyes some
//! hundredths of a second after the head pose it was drawn with; with the head turning fast the
//! eye on that side looks past the picture's edge, and black shows there. So the view asked of the
//! game grows with the head's turn, by what the head will have turned meanwhile, and goes back
//! once the head is quiet. The head pose itself is not touched.
//!
//! In steps, not little by little: each change is one frame in which the pictures of before are of
//! less use (the other eye's gaps, `capture.rs`), and a step up covers the whole turn at once.
//!
//! (0.5.118) `square_turn_need`: only when it is needed. With `square_margin` near 1 the view above
//! is wide at 6 degrees a second, so nearly always, and its pixels are spread over what is not
//! seen. So: not while the head only looks around (`SLOW_DPS`), for as long as the pictures
//! really take and stay now (`shown`; `square_turn_ms` is then the most), and back sooner.

use std::time::Instant;

use crate::math::Pose;

/// The steps over the usual view, in degrees to each side.
const STEP_DEG: f32 = 5.5;
/// No wider than this to a side (degrees): beyond, the pixels are spread too thin.
const SIDE_MOST_DEG: f32 = 70.0;
/// A little more than the turn itself (degrees).
const SPARE_DEG: f32 = 0.5;
/// How long the turn must ask for less before the view narrows (s).
const HOLD_S: f32 = 0.4;
/// The speed is measured over at least this long (s): the poses of single headset frames tremble.
const OVER_S: f32 = 0.02;
/// Poses further apart (s), or a faster turn (degrees a second), are not a head's turn.
const GAP_S: f32 = 0.2;
const RATE_MOST: f32 = 900.0;

/// (0.5.118) With `need`: a head that turns no faster than this (degrees a second) only looks
/// around, and what little black that shows at the far side is let be; a view that is wide goes
/// back under the second.
const SLOW_DPS: f32 = 40.0;
const STILL_DPS: f32 = 25.0;
const NEED_HOLD_S: f32 = 0.25;
/// In the middle of a turn a wide view only gets narrower after this long: a turn is one change
/// wide and one back, not one at each of its speeds.
const NEED_LESS_S: f32 = 1.0;
const NEED_OVER_S: f32 = 0.03;
/// Asked for less by at least this (degrees), a wide view is a step narrower.
const LESS_DEG: f32 = 1.0;

#[derive(Default)]
pub(crate) struct TurnWide {
    /// (0.5.118) `square_turn_need`.
    pub need: bool,
    /// How long a picture is seen after its pose, until the next (ms; 0: not known), and when the
    /// last one was first shown.
    seen_ms: f32,
    seen_at: Option<Instant>,
    /// The last gain of speed: one alone may be a tremble.
    gain: f32,
    /// Headset frames with the view asked for, and with a wide one, for the log.
    pub frames: [u32; 2],
    /// The pose the speed is measured from, and its time (ns).
    from: Option<([f32; 4], i64)>,
    /// The last speed (degrees a second, to a side); not known just after a gap.
    rate: Option<f32>,
    /// The step in use, and since when less is asked (ns).
    step: u32,
    less_since: Option<i64>,
    /// Times the view was widened, for the log.
    pub times: u32,
}

/// How far (degrees) the view turned to a side from `a` to `b`: up and down, and the head's tilt,
/// do not count.
fn turned_deg(a: [f32; 4], b: [f32; 4]) -> f32 {
    let ahead = crate::math::rotate(b, [0.0, 0.0, -1.0]);
    let back = [-a[0], -a[1], -a[2], a[3]];
    let v = crate::math::rotate(back, ahead);
    v[0].atan2(-v[2]).to_degrees()
}

impl TurnWide {
    /// The head's pose for the time `at_ns`. How far it may turn to a side in `ahead_s` (degrees),
    /// with the speed it has and is gaining.
    fn lead_deg(&mut self, head: Option<Pose>, at_ns: i64, ahead_s: f32) -> f32 {
        let Some(q) = head.map(|h| h.q) else {
            self.from = None;
            self.rate = None;
            return 0.0;
        };
        let mut gain = 0.0;
        match self.from {
            None => self.from = Some((q, at_ns)),
            Some((was, t)) => {
                let dt = (at_ns - t) as f32 / 1e9;
                if !(0.0..GAP_S).contains(&dt) {
                    self.from = Some((q, at_ns));
                    self.rate = None;
                } else if dt >= if self.need { NEED_OVER_S } else { OVER_S } {
                    let rate = turned_deg(was, q) / dt;
                    self.from = Some((q, at_ns));
                    if rate.is_nan() || rate.abs() >= RATE_MOST {
                        self.rate = None;
                        return 0.0;
                    }
                    if let Some(old) = self.rate.filter(|old| rate * old >= 0.0) {
                        gain = ((rate.abs() - old.abs()) / dt).max(0.0);
                    }
                    let before = std::mem::replace(&mut self.gain, gain);
                    if self.need {
                        gain = gain.min(before);
                    }
                    self.rate = Some(rate);
                }
            }
        }
        self.rate.map_or(0.0, f32::abs) * ahead_s + 0.5 * gain * ahead_s * ahead_s
    }

    /// (0.5.118) A new picture is shown, `age_ms` after its pose.
    pub(crate) fn shown(&mut self, age_ms: f32, now: Instant) {
        let since = self.seen_at.replace(now).map(|t| now - t);
        let Some(stays) = since.map(|d| d.as_secs_f32() * 1000.0) else {
            return;
        };
        // (A hitch or a pause is not the pace of the pictures.)
        if age_ms.is_finite() && (0.0..500.0).contains(&age_ms) && stays < 200.0 {
            let now = age_ms + stays;
            self.seen_ms = if self.seen_ms > 0.0 {
                self.seen_ms + 0.1 * (now - self.seen_ms)
            } else {
                now
            };
        }
    }

    /// How long a turn is to be covered (ms), of the `most` that is set.
    pub(crate) fn ahead_ms(&self, most: f32) -> f32 {
        if self.need && self.seen_ms > 0.0 {
            most.min(self.seen_ms)
        } else {
            most
        }
    }

    /// No view of the headset's own now: the next one starts with the head taken as still.
    pub(crate) fn reset(&mut self) {
        self.from = None;
        self.rate = None;
        self.step = 0;
        self.less_since = None;
    }

    /// The tangent to a side the view should reach now: `usual` (a tangent, what is drawn with the
    /// head still), or more in a turn, for eyes that see up to the tangent `side`. `ahead_ms`: how
    /// long a picture takes to the eyes, and stays there; 0: always `usual`.
    pub(crate) fn step(
        &mut self,
        head: Option<Pose>,
        at_ns: i64,
        side: f32,
        usual: f32,
        ahead_ms: f32,
    ) -> f32 {
        let ahead_ms = self.ahead_ms(ahead_ms);
        let lead = self.lead_deg(head, at_ns, ahead_ms / 1000.0);
        let base = usual.atan().to_degrees();
        let most = ((SIDE_MOST_DEG - base) / STEP_DEG).ceil().max(0.0) as u32;
        let over = side.atan().to_degrees() + lead + SPARE_DEG - base;
        // (Not for the spare alone: with no turn the view is the usual one, whatever its margin.)
        let steps = |over: f32| ((over / STEP_DEG).ceil() as u32).min(most);
        // The turn's own speed over that time, what it gains included.
        let slow = if self.step > 0 { STILL_DPS } else { SLOW_DPS };
        let turns = !self.need || lead >= slow * ahead_ms / 1000.0;
        let want = if ahead_ms > 0.0 && lead > SPARE_DEG && over > 0.0 && turns {
            let less = steps(over + LESS_DEG);
            if self.need && less == self.step {
                less
            } else {
                steps(over)
            }
        } else {
            0
        };
        let hold_s = match (self.need, want) {
            (false, _) => HOLD_S,
            (true, 0) => NEED_HOLD_S,
            (true, _) => NEED_LESS_S,
        };
        if want >= self.step {
            if want > self.step && self.step == 0 {
                self.times = self.times.wrapping_add(1);
            }
            self.step = want;
            self.less_since = None;
        } else {
            let since = *self.less_since.get_or_insert(at_ns);
            if (at_ns - since) as f32 / 1e9 >= hold_s || head.is_none() {
                self.step = want;
                self.less_since = None;
            }
        }
        self.frames[0] = self.frames[0].wrapping_add(1);
        if self.step == 0 {
            return usual;
        }
        self.frames[1] = self.frames[1].wrapping_add(1);
        (base + STEP_DEG * self.step as f32)
            .min(SIDE_MOST_DEG)
            .to_radians()
            .tan()
            .max(usual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a Quest 3's eye sees to its outer side, and the usual margin.
    const SIDE: f32 = 1.376;
    const USUAL: f32 = SIDE * 1.2;

    fn yaw(deg: f32) -> Option<Pose> {
        Some(Pose {
            q: crate::math::from_yaw(deg.to_radians()),
            p: [0.0; 3],
        })
    }

    /// Runs the head along `yaw_at` (degrees at a time in s) at 90 Hz; the half width (degrees)
    /// asked for at each time.
    fn run(until: f32, yaw_at: impl Fn(f32) -> f32) -> Vec<(f32, f32)> {
        let mut w = TurnWide::default();
        (0..(until * 90.0) as i64)
            .map(|k| {
                let t = k as f32 / 90.0;
                let ns = k * 1_000_000_000 / 90;
                let tan = w.step(yaw(yaw_at(t)), ns, SIDE, USUAL, 80.0);
                (t, tan.atan().to_degrees())
            })
            .collect()
    }

    #[test]
    fn a_quiet_or_slow_head_keeps_the_usual_view() {
        let usual = USUAL.atan().to_degrees();
        for (_, deg) in run(3.0, |t| 0.05 * (t * 40.0).sin()) {
            assert!((deg - usual).abs() < 1e-3, "{deg}");
        }
        for (_, deg) in run(3.0, |t| 30.0 * t) {
            assert!((deg - usual).abs() < 1e-3, "{deg}");
        }
    }

    #[test]
    fn a_turn_widens_it_at_once_and_it_comes_back_after() {
        // Half a second still, 80 degrees at 120 a second (either way), and still again.
        for way in [1.0, -1.0] {
            let seen = run(2.5, |t| way * ((t - 0.5) * 120.0).clamp(0.0, 80.0));
            let side = SIDE.atan().to_degrees();
            for (t, deg) in &seen {
                if (0.56..1.16).contains(t) {
                    assert!(*deg >= side + 120.0 * 0.08, "{t}: {deg}");
                }
                assert!(*deg <= SIDE_MOST_DEG + 1e-3);
            }
            let usual = USUAL.atan().to_degrees();
            assert!((seen.first().unwrap().1 - usual).abs() < 1e-3);
            assert!((seen.last().unwrap().1 - usual).abs() < 1e-3);
            // Few changes: each costs a little.
            let changes = seen.windows(2).filter(|w| w[0].1 != w[1].1).count();
            assert!(changes <= 4, "{changes}");
        }
    }

    #[test]
    fn looking_up_or_tilting_the_head_is_no_turn_to_a_side() {
        let mut w = TurnWide::default();
        for k in 0..200i64 {
            let a = (k as f32 * 1.5).to_radians() * 0.5;
            let q = if k < 60 {
                [a.sin(), 0.0, 0.0, a.cos()]
            } else {
                [0.0, 0.0, a.sin(), a.cos()]
            };
            if k == 60 {
                w = TurnWide::default();
            }
            let head = Some(Pose { q, p: [0.0; 3] });
            assert_eq!(w.step(head, k * 11_111_111, SIDE, USUAL, 80.0), USUAL);
        }
    }

    #[test]
    fn off_lost_or_jumping_it_is_the_usual_view() {
        let mut w = TurnWide::default();
        for k in 0..100i64 {
            let head = yaw(k as f32 * 3.0);
            assert_eq!(w.step(head, k * 11_111_111, SIDE, USUAL, 0.0), USUAL);
        }
        // A recentre: 90 degrees in one frame.
        let mut w = TurnWide::default();
        for k in 0..100i64 {
            let head = yaw(if k < 50 { 0.0 } else { 90.0 });
            assert_eq!(w.step(head, k * 11_111_111, SIDE, USUAL, 80.0), USUAL);
        }
        // Lost in the middle of a turn.
        let mut w = TurnWide::default();
        for k in 0..50i64 {
            w.step(yaw(k as f32 * 2.0), k * 11_111_111, SIDE, USUAL, 80.0);
        }
        assert!(w.step(yaw(100.0), 50 * 11_111_111, SIDE, USUAL, 80.0) > USUAL);
        assert_eq!(w.step(None, 51 * 11_111_111, SIDE, USUAL, 80.0), USUAL);
        // The clock going back.
        assert_eq!(w.step(yaw(0.0), 0, SIDE, USUAL, 80.0), USUAL);
    }

    /// The view of a Steam Frame with `square_margin` 1.05 and `fov_margin` 0.92, in play.
    const FRAME_SIDE: f32 = 1.671;
    const FRAME_USUAL: f32 = 1.754;

    /// What a head turning by `yaw_at` (degrees) for `until` s sees, with pictures `fps` a second
    /// first shown 83 ms after their pose (as in play) in place of the last.
    struct Seen {
        /// Parts of the pictures drawn wide; pixels a degree ahead, on average; black at the side
        /// the head turns to (degrees), at the most and on average; changes of the view.
        wide: f32,
        px: f32,
        black: [f32; 2],
        changes: usize,
    }

    fn see(need: bool, ms: f32, fps: f32, until: f32, yaw_at: impl Fn(f32) -> f32) -> Seen {
        const AGE: f32 = 0.083;
        let mut w = TurnWide {
            need,
            seen_ms: AGE * 1000.0 + 1000.0 / fps,
            ..Default::default()
        };
        let (mut drawn, mut next) = (Vec::new(), 0.0);
        for k in 0..(until * 90.0) as i64 {
            let t = k as f32 / 90.0;
            let ns = k * 1_000_000_000 / 90;
            let tan = w.step(yaw(yaw_at(t)), ns, FRAME_SIDE, FRAME_USUAL, ms);
            if t >= next {
                next += 1.0 / fps;
                drawn.push((t, yaw_at(t), tan));
            }
        }
        let side = FRAME_SIDE.atan().to_degrees();
        let (mut most, mut sum, mut n) = (0.0f32, 0.0, 0);
        for k in 20..(until * 90.0) as i64 {
            let t = k as f32 / 90.0;
            if let Some((_, was, tan)) = drawn.iter().rev().find(|(at, _, _)| at + AGE <= t) {
                let black = (yaw_at(t) - was).abs() + side - tan.atan().to_degrees();
                most = most.max(black);
                sum += black.max(0.0);
                n += 1;
            }
        }
        let count = drawn.len() as f32;
        let px = |tan: f32| 2880.0 / (2.0 * tan) * 1f32.to_radians();
        Seen {
            wide: drawn.iter().filter(|d| d.2 > FRAME_USUAL).count() as f32 / count,
            px: drawn.iter().map(|d| px(d.2)).sum::<f32>() / count,
            black: [most, sum / n as f32],
            changes: drawn.windows(2).filter(|d| d[0].2 != d[1].2).count(),
        }
    }

    /// A turn at a steady speed, a head's tremble on it.
    fn steady(dps: f32) -> impl Fn(f32) -> f32 {
        move |t| dps * t + 0.05 * (t * 40.0).sin()
    }

    /// Looks to one side and the other, `deg` in `s`, softly begun and ended, one each second.
    fn glances(deg: f32, s: f32) -> impl Fn(f32) -> f32 {
        move |t| {
            let x = ((t % 1.0) / s).min(1.0);
            let part = x * x * x * (10.0 - 15.0 * x + 6.0 * x * x);
            deg * if t % 2.0 < 1.0 { part } else { 1.0 - part } + 0.05 * (t * 40.0).sin()
        }
    }

    #[test]
    fn looking_around_slowly_keeps_the_sharp_view_only_when_needed() {
        for dps in [6.0, 10.0, 20.0, 30.0] {
            let new = see(true, 120.0, 25.0, 4.0, steady(dps));
            assert!(new.wide == 0.0 && new.changes == 0, "{dps}: {}", new.wide);
            // What is let be is little.
            assert!(new.black[0] < 3.0, "{dps}: {:?}", new.black);
        }
        assert!(see(false, 120.0, 25.0, 4.0, steady(10.0)).wide > 0.9);
        // Soft glances of 8 degrees, one after another, reach 30 a second for a moment.
        assert!(see(true, 120.0, 25.0, 8.0, glances(8.0, 0.5)).wide == 0.0);
        assert!(see(false, 120.0, 25.0, 8.0, glances(8.0, 0.5)).wide > 0.7);
    }

    #[test]
    fn a_fast_turn_is_covered_and_the_view_does_not_hop() {
        for fps in [22.0, 28.0] {
            for dps in [60.0, 80.0] {
                let new = see(true, 200.0, fps, 4.0, steady(dps));
                assert!(new.wide > 0.9 && new.changes <= 2, "{dps}: {}", new.changes);
                assert!(new.black[1] < 0.6, "{dps}: {:?}", new.black);
            }
        }
        // Every speed there is, slowly gone through: no hop back and forth.
        let new = see(true, 120.0, 25.0, 20.0, |t| {
            5.0 * t * t + 0.05 * (t * 40.0).sin()
        });
        assert!(new.changes <= 6, "{}", new.changes);
        let at_the_limit = see(true, 120.0, 25.0, 10.0, steady(40.0));
        assert!(at_the_limit.changes <= 2, "{}", at_the_limit.changes);
    }

    #[test]
    fn the_room_is_for_as_long_as_pictures_are_seen_and_no_more_than_set() {
        let mut w = TurnWide::default();
        let from = Instant::now();
        let at = |ms: u64| from + std::time::Duration::from_millis(ms);
        w.shown(83.0, at(0));
        assert_eq!(w.ahead_ms(120.0), 120.0);
        w.need = true;
        assert_eq!(w.ahead_ms(120.0), 120.0); // not known yet
        w.shown(83.0, at(20));
        assert!((w.ahead_ms(120.0) - 103.0).abs() < 0.1);
        // A hitch does not count; slower pictures do, up to what is set.
        w.shown(83.0, at(1000));
        w.shown(f32::NAN, at(1020));
        assert!((w.ahead_ms(120.0) - 103.0).abs() < 0.1);
        for k in 0..100 {
            w.shown(90.0, at(1080 + 60 * k));
        }
        assert!((w.ahead_ms(200.0) - 150.0).abs() < 1.0);
        assert_eq!((w.ahead_ms(120.0), w.ahead_ms(0.0)), (120.0, 0.0));
        w.need = false;
        assert_eq!(w.ahead_ms(200.0), 200.0);
    }

    /// `cargo test --release turn_table -- --ignored --nocapture`: before against now.
    #[test]
    #[ignore]
    fn turn_table() {
        let show = |what: &str, fps: f32, until: f32, yaw_at: &dyn Fn(f32) -> f32| {
            let one = |need| {
                let s = see(need, 120.0, fps, until, yaw_at);
                format!(
                    "wide {:3.0} %, {:4.1} px/deg, black {:4.1} most {:4.1} mean, {:2} changes",
                    s.wide * 100.0,
                    s.px,
                    s.black[0].max(0.0),
                    s.black[1],
                    s.changes
                )
            };
            println!("{what} at {fps}: before {} | now {}", one(false), one(true));
        };
        for fps in [22.0, 28.0] {
            for dps in [10.0, 30.0, 45.0, 60.0, 120.0, 200.0] {
                show(&format!("{dps} deg/s"), fps, 4.0, &steady(dps));
            }
            for (deg, s) in [(8.0, 0.5), (15.0, 0.6), (30.0, 0.5), (60.0, 0.7)] {
                let what = format!("a glance of {deg} deg in {s} s each second");
                show(&what, fps, 20.0, &glances(deg, s));
            }
        }
    }
}
