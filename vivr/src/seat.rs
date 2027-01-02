//! The seat of the vehicle, for the host: where the headset was when the player sat down and
//! which way the vehicle's front is, both in the headset's space (OpenXR LOCAL). With them the
//! host can hang something in the cabin that stays where it is as the head moves (the radar on
//! the dash, its `ui_dash`).
//!
//! The block `Local\VivrSeat1` ("VRS1", 64 bytes, made by the host): 0 magic, 4 version,
//! 8 sequence (odd while it is written), 12 state (0 none, 1 seated), 16 the seat x, y, z (m, f32),
//! 28 the front's x and z (f32, a unit vector on the floor).

//!
//! And the headset's zero in the seat ([`Zero`], `veh_seat_steady`): it was wherever the headset was as the
//! seat settled, and ten seconds later the player sat 4 cm behind to 5.4 cm ahead of it and up to
//! 8.5 cm to a side (run 46). So it is put right once the player sits still.

use core::sync::atomic::{fence, AtomicUsize, Ordering};

pub const NAME: &str = "Local\\VivrSeat1";
pub const SIZE: usize = 64;
const MAGIC: u32 = 0x3153_5256; // "VRS1"

static BLOCK: AtomicUsize = AtomicUsize::new(0);

pub fn set_block(base: usize) {
    BLOCK.store(base, Ordering::Release);
}

/// Once a hook call in a vehicle: the seat and the front (none: not seated yet, or no longer).
pub fn publish(seat: Option<([f32; 3], [f32; 2])>) {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return;
    }
    // SAFETY: the host's block of SIZE bytes, mapped for the life of the process; every offset
    // below is inside it.
    unsafe {
        let wr = |off: usize, v: u32| core::ptr::write_volatile((b + off) as *mut u32, v);
        let rd = |off: usize| core::ptr::read_volatile((b + off) as *const u32);
        if rd(0) != MAGIC {
            return;
        }
        let Some((at, front)) = seat else {
            // Nothing to take back: one word, and only when it says otherwise.
            if rd(12) != 0 {
                wr(12, 0);
            }
            return;
        };
        let seq = rd(8).wrapping_add(1) | 1;
        wr(8, seq);
        fence(Ordering::SeqCst);
        for (k, v) in at.iter().chain(front.iter()).enumerate() {
            wr(16 + 4 * k, v.to_bits());
        }
        wr(12, 1);
        fence(Ordering::SeqCst);
        wr(8, seq.wrapping_add(1));
    }
}

/// The headset counts as still while it stays within this (m, each way on the floor) for this long (us).
const STILL_M: f32 = 0.015;
const STILL_US: u64 = 1_200_000;
/// Looks at a still headset whose middle is taken, and how well they must agree (m).
const LOOKS: usize = 3;
const AGREE_M: f32 = 0.025;
/// Only this long (us) after the seat settled: a lean later in the ride is a lean.
const UNTIL_US: u64 = 20_000_000;
/// A smaller way (m) is left, a longer one is no way a player sits: it is left too.
const LEAST_M: f32 = 0.008;
const MOST_M: f32 = 0.12;
/// The glide: as fast as this at most (m/s), and as long as this at least (s).
const GLIDE_MPS: f32 = 0.03;
const GLIDE_S: f32 = 1.5;
/// Looking further than this (rad) to a side the head is not where it sits.
pub const AHEAD_RAD: f32 = 0.45;

/// The headset's zero in a seat on its way to where the player sits. On the floor only: its height stays.
#[derive(Clone, Copy, Debug)]
pub struct Zero {
    since: u64,
    spot: [f32; 2],
    spot_us: u64,
    got: [[f32; 2]; LOOKS],
    many: usize,
    /// From, by, since, and how long (s).
    glide: Option<([f32; 2], [f32; 2], u64, f32)>,
    done: bool,
}

impl Zero {
    /// A seat settled: a new zero.
    pub const fn new(now_us: u64) -> Zero {
        Zero {
            since: now_us,
            spot: [f32::MAX; 2],
            spot_us: 0,
            got: [[0.0; 2]; LOOKS],
            many: 0,
            glide: None,
            done: false,
        }
    }

    /// One call: the headset at `at` (OpenXR LOCAL), looking about ahead or not. The zero moves with
    /// it; how far it goes in all (m, x and z) when it begins to.
    pub fn step(
        &mut self,
        now_us: u64,
        zero: &mut [f32; 3],
        at: [f32; 3],
        ahead: bool,
    ) -> Option<[f32; 2]> {
        if let Some((from, by, since, long)) = self.glide {
            let t = (now_us.saturating_sub(since) as f32 / 1e6 / long).min(1.0);
            // Without a jerk at either end.
            let s = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
            (zero[0], zero[2]) = (from[0] + by[0] * s, from[1] + by[1] * s);
            if t >= 1.0 {
                self.glide = None;
            }
            return None;
        }
        if self.done {
            return None;
        }
        if now_us.saturating_sub(self.since) > UNTIL_US {
            self.done = true;
            return None;
        }
        let p = [at[0], at[2]];
        let near = (0..2).all(|k| (p[k] - self.spot[k]).abs() <= STILL_M);
        // (A place that is none is never near.)
        if !near || !ahead {
            (self.spot, self.spot_us) = (p, now_us);
            return None;
        }
        if now_us.saturating_sub(self.spot_us) < STILL_US {
            return None;
        }
        self.got[self.many % LOOKS] = p;
        self.many += 1;
        self.spot_us = now_us;
        if self.many < LOOKS {
            return None;
        }
        let mut middle = [0.0; 2];
        for (k, m) in middle.iter_mut().enumerate() {
            let mut v = self.got.map(|g| g[k]);
            v.sort_unstable_by(f32::total_cmp);
            if v[LOOKS - 1] - v[0] > AGREE_M {
                return None;
            }
            *m = v[LOOKS / 2];
        }
        self.done = true;
        let by = [middle[0] - zero[0], middle[1] - zero[2]];
        let far = by[0].abs().max(by[1].abs());
        if !(LEAST_M..MOST_M).contains(&far) {
            return None;
        }
        // (Its fastest, in the middle, is 1.875 times the mean.)
        let long = (1.875 * far / GLIDE_MPS).max(GLIDE_S);
        self.glide = Some(([zero[0], zero[2]], by, now_us, long));
        Some(by)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Calls of 25 ms for `s` seconds, the headset where `at` says (s); the way told, and the longest
    /// step of the zero (m).
    fn sit(
        z: &mut Zero,
        zero: &mut [f32; 3],
        s: f32,
        ahead: bool,
        at: impl Fn(f32) -> [f32; 3],
    ) -> (Option<[f32; 2]>, f32) {
        let (mut told, mut most) = (None, 0.0f32);
        for i in 0..(s / 0.025) as u64 {
            let was = *zero;
            told = told.or(z.step(1 + i * 25_000, zero, at(i as f32 * 0.025), ahead));
            most = most.max((zero[0] - was[0]).abs().max((zero[2] - was[2]).abs()));
        }
        (told, most)
    }

    #[test]
    fn the_zero_goes_to_where_the_player_sits_still() {
        // Run 46, 575 s: 4.6 cm ahead (-z) and 8.5 to the right, still moving the first 3 s.
        let mut zero = [0.0, 0.40, 0.0];
        let at = |t: f32| {
            let k = (t / 3.0).min(1.0);
            [0.085 * k + 0.003 * libm::sinf(t * 5.0), 0.43, -0.046 * k]
        };
        let (told, most) = sit(&mut Zero::new(1), &mut zero, 18.0, true, at);
        assert!(told.is_some());
        assert!(
            (zero[0] - 0.085).abs() < 0.005 && (zero[2] + 0.046).abs() < 0.005,
            "{zero:?}"
        );
        // Its height stays; and it goes slowly.
        assert_eq!(zero[1], 0.40);
        assert!(most < 0.0011, "{most}");
    }

    #[test]
    fn a_player_who_moves_or_looks_aside_moves_nothing() {
        let rocks = |t: f32| [0.0, 0.4, 0.05 * libm::sinf(t * 3.0)];
        let still = |_: f32| [0.05, 0.4, 0.0];
        let far = |_: f32| [0.30, 0.4, 0.0];
        let late = |t: f32| [0.0, 0.4, if t < 21.0 { 0.0 } else { -0.10 }];
        let bad = |_: f32| [f32::NAN, 0.4, 0.0];
        for n in 0..5 {
            let mut zero = [0.0, 0.40, 0.0];
            let mut z = Zero::new(1);
            let (told, _) = match n {
                0 => sit(&mut z, &mut zero, 30.0, true, rocks),
                1 => sit(&mut z, &mut zero, 30.0, false, still),
                2 => sit(&mut z, &mut zero, 30.0, true, far),
                3 => sit(&mut z, &mut zero, 30.0, true, late),
                _ => sit(&mut z, &mut zero, 30.0, true, bad),
            };
            assert!(told.is_none() && zero == [0.0, 0.40, 0.0], "{n}: {zero:?}");
        }
    }
}
