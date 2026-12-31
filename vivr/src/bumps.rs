//! (`veh_ride`) A steadier view on a bumpy road, as the "lock to horizon" and "head movement"
//! settings of driving simulators.
//!
//! Seated in first person the eye rides on the character, which is fixed to the vehicle: every
//! bump of the suspension reaches the eye in full, as a nod and a roll of the whole view (the
//! cockpit frame, car.rs) and as a hop up and down. Two things are taken out here, both of the
//! VEHICLE's movement only:
//!
//! * the fast part of the cockpit frame's pitch and roll, before the headset's rotation is put
//!   on it (lib.rs). The headset's own rotation is never an input of this module: it goes on the
//!   filtered frame whole and at once. The frame's heading is not touched.
//! * the fast part of the eye's height in the world (the picture's place on the viewport).
//!
//! Both are held within a hard limit of the vehicle's real tilt and height, so the cabin never
//! drifts from the player: a hill, a kerb or a jump is followed, a little later. Something too
//! big to be a bump (a crash, a rollover, a jump of the place) is let through as it is.
//!
//! All of it is plain arithmetic on a few numbers a call: no allocation, no logging.

use alloc::format;
use alloc::string::String;
use core::f32::consts::PI;

pub const OFF: u8 = 0;
pub const LOW: u8 = 1;
pub const MEDIUM: u8 = 2;
pub const HIGH: u8 = 3;

/// How much is taken out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// The cockpit frame's pitch and roll follow the vehicle's with this time constant (s)...
    tilt_s: f32,
    /// ...and are never farther from them than this (rad).
    tilt_max: f32,
    /// The eye's height follows the vehicle's as a spring of this frequency (Hz) that knows its
    /// speed (a steady climb is followed with no lag)...
    heave_hz: f32,
    /// ...and is never farther from it than this (m).
    heave_max: f32,
}

const fn l(tilt_s: f32, tilt_max: f32, heave_hz: f32, heave_max: f32) -> Level {
    Level {
        tilt_s,
        tilt_max,
        heave_hz,
        heave_max,
    }
}

/// Low: 1.5 degrees and 2 cm at most. Medium: 3 degrees and 4 cm. High: 5 degrees and 6 cm.
const LEVEL_LOW: Level = l(0.12, 0.026_18, 1.5, 0.02);
const LEVEL_MEDIUM: Level = l(0.25, 0.052_36, 1.0, 0.04);
const LEVEL_HIGH: Level = l(0.40, 0.087_27, 0.6, 0.06);

/// (`veh_ride`) The setting's levels. `None`: off.
pub fn level(set: u8) -> Option<Level> {
    match set {
        LOW => Some(LEVEL_LOW),
        MEDIUM => Some(LEVEL_MEDIUM),
        HIGH => Some(LEVEL_HIGH),
        _ => None,
    }
}

/// The setting's word.
pub fn parse(word: &str) -> Option<u8> {
    match word.trim().trim_matches('"').to_ascii_lowercase().as_str() {
        "off" | "false" | "no" | "0" => Some(OFF),
        "low" | "1" => Some(LOW),
        "medium" | "true" | "on" | "2" => Some(MEDIUM),
        "high" | "3" => Some(HIGH),
        _ => None,
    }
}

pub const fn word(set: u8) -> &'static str {
    match set {
        LOW => "low",
        MEDIUM => "medium",
        HIGH => "high",
        _ => "off",
    }
}

/// Calls farther apart than this (s) are not one ride: all is taken anew.
const GAP_S: f32 = 0.25;
/// Switched on or off, it comes and goes over this long (s): no step in the view.
const EASE_S: f32 = 0.6;
/// A tilt this far (rad) from the smoothed one, or a height this far (m), is no bump (a crash, a
/// rollover, a landing, a jump of the place): the view goes with the vehicle at once.
const BIG_TILT: f32 = 0.35;
const BIG_HEAVE: f32 = 0.5;
/// The spring is stepped in pieces no longer than this (s), so uneven frames give the same ride.
const STEP_S: f32 = 0.01;
/// At the limit the smoothed height's speed goes to the vehicle's own with this time constant (s).
const LIMIT_S: f32 = 0.15;
/// What is taken out of the height changes at most this fast (m/s).
const SLEW_MPS: f32 = 0.6;

fn wrap(a: f32) -> f32 {
    let mut a = a;
    while a > PI {
        a -= 2.0 * PI;
    }
    while a < -PI {
        a += 2.0 * PI;
    }
    a
}

/// For the report: how far the vehicle shook about its smoothed path, and what of it was left
/// in the view (sums and the most, over `n` calls).
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub n: u32,
    /// Up and down (m), pitch and roll (rad): the shake's sum and most, then what was left.
    shake: [(f32, f32); 3],
    left: [(f32, f32); 3],
    /// Calls held at the limit, and times something too big was let through.
    pub limited: u32,
    pub through: u32,
}

impl Stats {
    fn add(&mut self, k: usize, shake: f32, left: f32) {
        let (s, l) = (shake.abs(), left.abs());
        if !s.is_finite() || !l.is_finite() {
            return;
        }
        self.shake[k].0 += s;
        self.shake[k].1 = self.shake[k].1.max(s);
        self.left[k].0 += l;
        self.left[k].1 = self.left[k].1.max(l);
    }

    /// For the vehicle's report line.
    pub fn line(&self, set: u8) -> String {
        if self.n == 0 {
            return format!("ride {}: no calls seated", word(set));
        }
        let n = self.n as f32;
        let cm = |v: (f32, f32)| (v.0 / n * 100.0, v.1 * 100.0);
        let deg = |v: (f32, f32)| ((v.0 / n).to_degrees(), v.1.to_degrees());
        let (h, hl) = (cm(self.shake[0]), cm(self.left[0]));
        let (p, pl) = (deg(self.shake[1]), deg(self.left[1]));
        let (r, rl) = (deg(self.shake[2]), deg(self.left[2]));
        format!(
            "ride {}: shake about the smoothed path, mean/most (left in the view): up-down {:.1}/{:.1} cm ({:.1}/{:.1}), pitch {:.2}/{:.1} deg ({:.2}/{:.1}), roll {:.2}/{:.1} deg ({:.2}/{:.1}); {} calls, {} at the limit, let through {} times",
            word(set),
            h.0, h.1, hl.0, hl.1,
            p.0, p.1, pl.0, pl.1,
            r.0, r.1, rl.0, rl.1,
            self.n, self.limited, self.through
        )
    }
}

/// The vehicle's smoothed tilt and height, call after call.
#[derive(Clone, Copy, Debug)]
pub struct Bumps {
    last_us: u64,
    /// How much of it is on (0 to 1).
    gain: f32,
    /// The smoothed pitch and roll (rad).
    tilt: Option<(f32, f32)>,
    /// The eye's height at the last call, the smoothed one and its speed (m, m/s).
    z: Option<(f32, f32, f32)>,
    z_us: u64,
    pub stats: Stats,
}

impl Bumps {
    pub const NEW: Bumps = Bumps {
        last_us: 0,
        gain: 0.0,
        tilt: None,
        z: None,
        z_us: 0,
        stats: Stats {
            n: 0,
            shake: [(0.0, 0.0); 3],
            left: [(0.0, 0.0); 3],
            limited: 0,
            through: 0,
        },
    };

    /// Nothing is carried on (out of the vehicle, the view from behind, getting in).
    pub fn forget(&mut self) {
        let stats = self.stats;
        *self = Bumps::NEW;
        self.stats = stats;
    }

    /// One call at `now_us`, seated in first person: the vehicle's `pitch` and `roll` (rad, of
    /// its cockpit frame). What the view's frame is to have instead. With `set` off (and nothing
    /// left of a level switched off) these are the very numbers given; the shake is measured for
    /// the report all the same.
    pub fn tilt(&mut self, set: u8, pitch: f32, roll: f32, now_us: u64) -> (f32, f32) {
        if !pitch.is_finite() || !roll.is_finite() {
            self.forget();
            return (pitch, roll);
        }
        let dt = now_us.saturating_sub(self.last_us) as f32 / 1_000_000.0;
        if self.last_us == 0 || dt > GAP_S {
            self.forget();
        }
        self.last_us = now_us.max(1);
        let lvl = level(set);
        // (Off: measured as medium would do it.)
        let m = lvl.unwrap_or(LEVEL_MEDIUM);
        let Some((p, r)) = self.tilt else {
            // The first call: from the vehicle's own tilt, and nothing of it on yet.
            self.tilt = Some((pitch, roll));
            self.gain = 0.0;
            return (pitch, roll);
        };
        let want = if lvl.is_some() { 1.0 } else { 0.0 };
        let most = dt / EASE_S;
        self.gain = (self.gain + (want - self.gain).clamp(-most, most)).clamp(0.0, 1.0);
        let a = 1.0 - libm::expf(-dt / m.tilt_s);
        let (mut p, mut r) = (p + a * wrap(pitch - p), r + a * wrap(roll - r));
        let (ep, er) = (wrap(p - pitch), wrap(r - roll));
        if ep.abs() > BIG_TILT || er.abs() > BIG_TILT {
            (p, r) = (pitch, roll);
            self.stats.through += 1;
        } else {
            if ep.abs() > m.tilt_max || er.abs() > m.tilt_max {
                self.stats.limited += 1;
            }
            p = pitch + ep.clamp(-m.tilt_max, m.tilt_max);
            r = roll + er.clamp(-m.tilt_max, m.tilt_max);
        }
        self.tilt = Some((p, r));
        let (dp, dr) = (wrap(p - pitch), wrap(r - roll));
        self.stats.n += 1;
        self.stats.add(1, dp, dp * (1.0 - self.gain));
        self.stats.add(2, dr, dr * (1.0 - self.gain));
        if self.gain == 0.0 {
            return (pitch, roll);
        }
        (pitch + self.gain * dp, roll + self.gain * dr)
    }

    /// The same call, after [`Self::tilt`]: the eye's height in the world is `z` (m). How far up
    /// the picture is to be drawn from instead (m; 0 with `set` off).
    pub fn heave(&mut self, set: u8, z: f32, now_us: u64) -> f32 {
        if !z.is_finite() || self.tilt.is_none() {
            self.z = None;
            return 0.0;
        }
        let dt = now_us.saturating_sub(self.z_us) as f32 / 1_000_000.0;
        if self.z_us == 0 || dt > GAP_S {
            self.z = None;
        }
        self.z_us = now_us.max(1);
        let m = level(set).unwrap_or(LEVEL_MEDIUM);
        let Some((was, mut zs, mut vs)) = self.z else {
            self.z = Some((z, z, f32::NAN));
            return 0.0;
        };
        if dt <= 0.0 {
            return self.gain * (zs - z);
        }
        if vs.is_nan() {
            // The second call: its speed is known now.
            self.z = Some((z, z, (z - was) / dt));
            return 0.0;
        }
        // A spring to the vehicle's height that carries its speed, in short steps along the
        // way the height went since the last call.
        let zs_was = zs;
        let w = 2.0 * PI * m.heave_hz;
        let steps = libm::ceilf(dt / STEP_S).clamp(1.0, 30.0);
        let h = dt / steps;
        for k in 0..steps as u32 {
            // (Where the vehicle was at the start of the step, as the smoothed height is: the
            // end's would put it a step's way ahead, 6 cm at 6 m/s up.)
            let at = was + (z - was) * (k as f32 / steps);
            let e = at - zs;
            zs += (vs + 2.0 * w * e) * h;
            vs += w * w * e * h;
        }
        let e = zs - z;
        if !e.is_finite() || e.abs() > BIG_HEAVE {
            (zs, vs) = (z, (z - was) / dt);
            self.stats.through += 1;
        } else if e.abs() > m.heave_max {
            zs = z + e.clamp(-m.heave_max, m.heave_max);
            // Held at the limit it takes the vehicle's own speed: or it would stay there long
            // after (a hill's start left it at the limit for seconds).
            vs += ((z - was) / dt - vs) * (1.0 - libm::expf(-dt / LIMIT_S));
            self.stats.limited += 1;
        }
        // What is taken out changes no faster than this, so a hard landing (the vehicle stops
        // dead, the smoothed height goes on) is no step in the view from one limit to the other.
        let before = zs_was - was;
        let most = SLEW_MPS * dt;
        let d = (zs - z).clamp(before - most, before + most);
        let zs = z + d;
        self.z = Some((z, zs, vs));
        self.stats.add(0, d, d * (1.0 - self.gain));
        self.gain * d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car;
    use alloc::vec::Vec;
    use viper_rt::math::Rotation;

    /// One call of [`drive`].
    type Call = (f32, (f32, f32, f32), (f32, f32, f32));

    /// A drive over `road` (time s -> the eye's height m, pitch and roll rad) for `secs`, with
    /// the frames `ms` long in turn. Each call: (time, what was given, what came out).
    fn drive(
        b: &mut Bumps,
        set: u8,
        ms: &[u64],
        secs: f32,
        road: impl Fn(f32) -> (f32, f32, f32),
    ) -> Vec<Call> {
        let (mut now, mut out, mut k) = (1_000_000u64, Vec::new(), 0);
        let t0 = now;
        while ((now - t0) as f32) < secs * 1e6 {
            let t = (now - t0) as f32 / 1e6;
            let (z, p, r) = road(t);
            let (p2, r2) = b.tilt(set, p, r, now);
            let up = b.heave(set, z, now);
            out.push((t, (z, p, r), (z + up, p2, r2)));
            now += ms[k % ms.len()] * 1000;
            k += 1;
        }
        out
    }

    const EVEN: &[u64] = &[33];
    const UNEVEN: &[u64] = &[28, 40, 33, 61, 30, 45, 29];

    /// A road of bumps: 2 cm at 6 Hz up and down, 1.5 degrees of pitch at 5 Hz and of roll at
    /// 7 Hz, on a gentle climb.
    fn bumpy(t: f32) -> (f32, f32, f32) {
        (
            10.0 + 0.5 * t + 0.02 * libm::sinf(2.0 * PI * 6.0 * t),
            0.026 * libm::sinf(2.0 * PI * 5.0 * t),
            0.026 * libm::sinf(2.0 * PI * 7.0 * t + 1.0),
        )
    }

    #[test]
    fn off_is_the_very_numbers_given() {
        let mut b = Bumps::NEW;
        for c in drive(&mut b, OFF, UNEVEN, 5.0, bumpy) {
            assert_eq!(c.1 .1.to_bits(), c.2 .1.to_bits());
            assert_eq!(c.1 .2.to_bits(), c.2 .2.to_bits());
            assert_eq!(c.1 .0.to_bits(), c.2 .0.to_bits());
        }
        // And the shake was measured for the report all the same.
        assert!(b.stats.n > 100 && b.stats.shake[0].1 > 0.005 && b.stats.left[0].1 > 0.005);
        assert!(b.stats.line(OFF).starts_with("ride off: shake"));
    }

    /// What is left of the shake after 2 s, as a part of the road's own: up and down about the
    /// climb, pitch, roll.
    fn left(d: &[Call]) -> [f32; 3] {
        let d: Vec<_> = d.iter().filter(|c| c.0 > 2.0).collect();
        let mean =
            |f: &dyn Fn(&Call) -> f32| d.iter().map(|c| f(c).abs()).sum::<f32>() / d.len() as f32;
        let climb = |t: f32| 10.0 + 0.5 * t;
        [
            mean(&|c| c.2 .0 - climb(c.0)) / mean(&|c| c.1 .0 - climb(c.0)),
            mean(&|c| c.2 .1) / mean(&|c| c.1 .1),
            mean(&|c| c.2 .2) / mean(&|c| c.1 .2),
        ]
    }

    #[test]
    fn a_bumpy_road_shakes_the_view_much_less() {
        let mut least = [1.0f32; 3];
        for set in [LOW, MEDIUM, HIGH] {
            let mut b = Bumps::NEW;
            let d = drive(&mut b, set, EVEN, 8.0, bumpy);
            let part = left(&d);
            for k in 0..3 {
                // Each level takes more out than the one before.
                assert!(part[k] < least[k], "level {set}, part {k}: {part:?}");
                least[k] = part[k];
            }
            if set == MEDIUM {
                assert!(
                    part[0] < 0.5 && part[1] < 0.25 && part[2] < 0.25,
                    "{part:?}"
                );
            }
            // The climb is followed: at the end the eye is where the vehicle is, within the
            // bumps.
            let end = d.last().unwrap();
            assert!((end.2 .0 - end.1 .0).abs() < 0.03);
        }
    }

    #[test]
    fn uneven_frames_give_the_same_ride() {
        let (mut a, mut b) = (Bumps::NEW, Bumps::NEW);
        let even = left(&drive(&mut a, MEDIUM, EVEN, 8.0, bumpy));
        let uneven = left(&drive(&mut b, MEDIUM, UNEVEN, 8.0, bumpy));
        for k in 0..3 {
            assert!(uneven[k] < 0.5, "{uneven:?}");
            assert!((even[k] - uneven[k]).abs() < 0.12, "{even:?} {uneven:?}");
        }
    }

    #[test]
    fn a_kerb_a_hill_and_a_jump_are_followed_within_the_limit() {
        let lvl = level(MEDIUM).unwrap();
        // A kerb: 12 cm up in a tenth of a second. A hill: level, then 6 m/s up a 15 degree
        // slope. A jump: off a ramp, a second in the air, and down.
        let kerb = |t: f32| (0.12 * ((t - 3.0) / 0.1).clamp(0.0, 1.0), 0.0, 0.0);
        let hill = |t: f32| {
            // (Its speed up goes from 0 to 6 m/s in 1.5 s, and stays.)
            let a = (t - 3.0).clamp(0.0, 1.5);
            (2.0 * a * a + 6.0 * (t - 4.5).max(0.0), 0.26 * a / 1.5, 0.0)
        };
        let jump = |t: f32| {
            let a = (t - 3.0).clamp(0.0, 1.0);
            (
                4.9 * a - 4.9 * a * a,
                if a > 0.0 && a < 1.0 { -0.2 } else { 0.0 },
                0.0,
            )
        };
        let roads: [&dyn Fn(f32) -> (f32, f32, f32); 3] = [&kerb, &hill, &jump];
        for (k, road) in roads.iter().enumerate() {
            let mut b = Bumps::NEW;
            let d = drive(&mut b, MEDIUM, UNEVEN, 8.0, road);
            for c in &d {
                // Never farther from the vehicle than the limit: the cabin stays about the
                // player.
                assert!(
                    (c.2 .0 - c.1 .0).abs() <= lvl.heave_max + 1e-4,
                    "road {k} at {}",
                    c.0
                );
                assert!(
                    wrap(c.2 .1 - c.1 .1).abs() <= lvl.tilt_max + 1e-4,
                    "road {k} at {}",
                    c.0
                );
            }
            // And with it again soon after: nothing is left over.
            let end = d.last().unwrap();
            assert!((end.2 .0 - end.1 .0).abs() < 0.004, "road {k}: {end:?}");
            assert!((end.2 .1 - end.1 .1).abs() < 0.004, "road {k}: {end:?}");
            // No step in the view: from call to call the eye moves no more than the vehicle
            // did plus the limit's worth.
            for w in d.windows(2) {
                let (given, out) = ((w[1].1 .0 - w[0].1 .0).abs(), (w[1].2 .0 - w[0].2 .0).abs());
                assert!(
                    out <= given + lvl.heave_max + 1e-4,
                    "road {k} at {}",
                    w[1].0
                );
            }
        }
    }

    #[test]
    fn a_crash_and_a_jump_of_the_place_are_let_through() {
        let mut b = Bumps::NEW;
        // On its side at once at 3 s, and 40 m away at 5 s.
        let d = drive(&mut b, HIGH, EVEN, 7.0, |t| {
            (
                if t >= 5.0 { 40.0 } else { 0.0 },
                0.0,
                if t >= 3.0 { 1.2 } else { 0.0 },
            )
        });
        let at = |t: f32| d.iter().find(|c| c.0 >= t).unwrap();
        assert_eq!(at(3.0).2 .2, 1.2);
        assert_eq!(at(5.0).2 .0, 40.0);
        assert!(b.stats.through >= 2);
        // A stall of the calls: all taken anew, from the vehicle as it is.
        let mut b = Bumps::NEW;
        drive(&mut b, HIGH, EVEN, 3.0, bumpy);
        assert_eq!(b.tilt(HIGH, 0.3, -0.2, 60_000_000), (0.3, -0.2));
        assert_eq!(b.heave(HIGH, 7.0, 60_000_000), 0.0);
        // Not numbers: nothing, and nothing kept.
        assert!(b.tilt(HIGH, f32::NAN, 0.0, 60_030_000).0.is_nan());
        assert_eq!(b.heave(HIGH, 7.0, 60_030_000), 0.0);
    }

    #[test]
    fn switched_live_it_comes_and_goes_without_a_step() {
        let mut b = Bumps::NEW;
        // 3 s off, 3 s high, 3 s off, on a road that pitches up steadily (0.1 rad/s): what is
        // taken out is then the smoothed pitch's lag, 0.04 rad, times how much of it is on.
        let (mut now, mut last, mut most, mut deepest) = (1_000_000u64, 0.0f32, 0.0f32, 0.0f32);
        for k in 0..270 {
            let t = k as f32 * 0.033;
            let set = if (3.0..6.0).contains(&t) { HIGH } else { OFF };
            let p = 0.1 * t;
            let (out, _) = b.tilt(set, p, 0.0, now);
            let took = out - p;
            most = most.max((took - last).abs());
            deepest = deepest.min(took);
            last = took;
            if t < 3.0 || t > 6.0 + EASE_S + 0.1 {
                assert_eq!(out.to_bits(), p.to_bits(), "at {t}");
            }
            now += 33_000;
        }
        // All of it was on in the middle, and it came and went by a little a call.
        assert!((deepest + 0.04).abs() < 0.006, "{deepest}");
        assert!(most < 0.004, "{most}");
    }

    #[test]
    fn the_headsets_rotation_goes_on_whole() {
        // The vehicle's frame as it is and with its bumps taken out: the head's turn inside
        // either one is the headset's own, to the last bit of what the arithmetic keeps.
        let veh = car::basis_of(Rotation {
            pitch: 0.10,
            roll: -0.06,
            yaw: 1.1,
        });
        let calm = car::with_tilt(veh, 0.07, -0.03);
        let (p, r) = car::tilt_of(calm);
        assert!((p - 0.07).abs() < 1e-4 && (r + 0.03).abs() < 1e-4);
        // (The heading is the vehicle's own.)
        assert!((car::heading(calm) - car::heading(veh)).abs() < 1e-5);
        for head in [
            Rotation {
                pitch: 0.3,
                roll: 0.1,
                yaw: -0.8,
            },
            Rotation {
                pitch: -0.5,
                roll: -0.2,
                yaw: 2.0,
            },
        ] {
            let h = car::basis_of(head);
            for frame in [veh, calm] {
                let view = car::basis_of(car::compose_in(frame, h, 0.0, false));
                for k in 0..3 {
                    let inside = car::to_frame(frame, view[k]);
                    assert!((inside - h[k]).length() < 1e-4, "{inside:?} {:?}", h[k]);
                }
            }
        }
        // And a head that turns between two calls turns the view by as much at once, whatever
        // the filter holds: the filter has no input of the head.
        let ahead = Rotation {
            pitch: 0.0,
            roll: 0.0,
            yaw: 0.0,
        };
        let aside = Rotation { yaw: 0.5, ..ahead };
        let look = |r: Rotation| {
            let view = car::basis_of(car::compose_in(calm, car::basis_of(r), 0.0, false));
            car::to_frame(calm, view[1])
        };
        assert!((look(ahead).dot(look(aside)) - libm::cosf(0.5)).abs() < 1e-4);
    }
}
