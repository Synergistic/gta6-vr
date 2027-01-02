//! The dot where the gun's shot lands, out in the world (`aim_dot`): the host draws it (guide.rs,
//! [`crate::guide::DOT`]) over the picture of the same frame, as deep as that shows the thing that is
//! hit. So it is not in the game's interface, whose panel is elsewhere, and the pictures made in
//! between do not bend it.
//!
//! How far the shot goes is found by the one look along the gun's line that there was before
//! (lib.rs `dot_tick`). Which way, here, for the picture being made: the game tells the line of the
//! picture before, and the hand has moved on since. The gun is fast in the hand, so its line is
//! turned as the hand turned since that line was told. That this is nearer to the line the game tells
//! next is measured all the time; where it is not, the line is taken as told.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

use crate::phoneaim::off;

/// Kept this long (us): the distance, and that the dot can be placed.
const FRESH_US: u64 = 150_000;
/// How many calls back the hand is known.
const KEPT: usize = 24;
/// A line told longer ago than this (us), or a hand that turned more than this since (degrees): as told.
const LEAD_US: u64 = 120_000;
const LEAD_DEG: f32 = 30.0;
/// The line turns in full with a gun that turned this much (degrees), and by a part with less, down to
/// [`STILL_PART`] in [`STEP_US`]: only what trembles is held back, never by more than about a sixth of a
/// degree, less than half the dot.
const STEADY_DEG: f32 = 0.6;
const STILL_PART: f32 = 0.35;
const STEP_US: f32 = 33_000.0;
/// One of the interface's 1920 pixels (the unit of the dot's size) as a tangent: on the panel as it
/// comes, 1.4 m wide and 1.5 m away. So the dot is as large as it was there.
const PX: f32 = 1.4 / 1.5 / 1920.0;

static AHEAD: AtomicU32 = AtomicU32::new(0);
static AHEAD_US: AtomicU64 = AtomicU64::new(0);
static PLACED_US: AtomicU64 = AtomicU64::new(0);
/// For the log and the choice: how far (degrees, f32 bits) the next line was from the one told before
/// it, and from that one turned with the hand.
static OFF_TOLD: AtomicU32 = AtomicU32::new(0);
static OFF_LED: AtomicU32 = AtomicU32::new(0);

fn fresh(at: u64, now_us: u64) -> bool {
    at != 0 && now_us.saturating_sub(at) < FRESH_US
}

/// The gun's line meets something, or ends, this far ahead (m).
pub fn met(now_us: u64, far: f32) {
    AHEAD.store(far.to_bits(), Ordering::Relaxed);
    AHEAD_US.store(now_us, Ordering::Release);
}

pub fn ahead(now_us: u64) -> Option<f32> {
    let far = f32::from_bits(AHEAD.load(Ordering::Relaxed));
    (fresh(AHEAD_US.load(Ordering::Acquire), now_us) && far.is_finite()).then_some(far)
}

/// The hands are placed in the world now and the host draws a dot there: it need not be anywhere else.
pub fn placed_here(now_us: u64) {
    PLACED_US.store(now_us, Ordering::Relaxed);
}

pub fn is_placed(now_us: u64) -> bool {
    fresh(PLACED_US.load(Ordering::Relaxed), now_us)
}

/// The mark's radius for each metre away, of a dot `side` of the interface's pixels wide.
pub fn radius(side: f32) -> f32 {
    (side * 0.5 * PX).clamp(0.0005, 0.19)
}

/// The mark's kind, with how solid it is (`alpha`: up to 255).
pub fn kind(alpha: u32) -> u32 {
    crate::guide::DOT | ((alpha.min(255) * 100 + 127) / 255) << 8
}

/// Where a place `d` (world) from the eyes is in the headset's space, the headset being at `head`.
pub fn seen_at(head: [f32; 3], d: Vec3, yaw: f32, pitch: f32, center: f32) -> [f32; 3] {
    let v = crate::world_to_headset(d, yaw, pitch, center);
    [head[0] + v[0], head[1] + v[1], head[2] + v[2]]
}

pub fn note() -> alloc::string::String {
    let of = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
    alloc::format!(
        "in the world, drawn by the host; the gun's next line is {:.2} deg from where the dot was put, {:.2} without the hand's move",
        of(&OFF_LED),
        of(&OFF_TOLD)
    )
}

/// The hand with the gun (world): where it is, its fingers and its thumb's side, and where the other one
/// is while both hold the gun.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub at: Vec3,
    pub turn: (Vec3, Vec3),
    pub other: Option<Vec3>,
}

impl Hand {
    /// The axes the gun is fast in, and whether they are those of both hands.
    fn axes(&self) -> Option<([Vec3; 3], bool)> {
        let (along, thumb) = self.turn;
        let both = self
            .other
            .and_then(|o| crate::twohand::frame((o - self.at, thumb)));
        match both {
            Some(f) => Some((f, true)),
            None => crate::twohand::frame((along, thumb)).map(|f| (f, false)),
        }
    }
}

#[derive(Clone, Copy)]
struct Held {
    time_us: u64,
    at: Vec3,
    axes: [Vec3; 3],
    both: bool,
    /// The line then: as told, and turned with the hand.
    told: Vec3,
    led: Vec3,
}

pub struct Lead {
    past: [Held; KEPT],
    next: usize,
    /// The last line that was compared.
    seen_us: u64,
    dir: Vec3,
    dir_us: u64,
}

impl Lead {
    pub const NEW: Lead = Lead {
        past: [Held {
            time_us: 0,
            at: Vec3::ZERO,
            axes: [Vec3::ZERO; 3],
            both: false,
            told: Vec3::ZERO,
            led: Vec3::ZERO,
        }; KEPT],
        next: 0,
        seen_us: 0,
        dir: Vec3::ZERO,
        dir_us: 0,
    };

    /// The gun's line for the picture being made: from the one the game told at `told_us`.
    pub fn step(
        &mut self,
        now_us: u64,
        hand: Hand,
        told_us: u64,
        start: Vec3,
        dir: Vec3,
    ) -> (Vec3, Vec3) {
        // The hand as the gun was posed with for that line: the last one given before it.
        let then = self
            .past
            .iter()
            .filter(|h| h.time_us != 0 && h.time_us <= told_us)
            .max_by_key(|h| h.time_us)
            .filter(|h| told_us.saturating_sub(h.time_us) < LEAD_US)
            .copied();
        if let Some(h) = then.filter(|_| self.seen_us != told_us) {
            self.seen_us = told_us;
            for (to, put) in [(&OFF_TOLD, h.told), (&OFF_LED, h.led)] {
                let was = f32::from_bits(to.load(Ordering::Relaxed));
                let v = was + (off(put, dir).min(LEAD_DEG) - was) * 0.05;
                to.store(v.to_bits(), Ordering::Relaxed);
            }
        }
        let now = hand.axes();
        let led = then
            .zip(now)
            .filter(|(h, (_, both))| h.both == *both && now_us.saturating_sub(told_us) < LEAD_US)
            .map(|(h, (axes, _))| {
                let turned = |v: Vec3| {
                    axes[0] * v.dot(h.axes[0])
                        + axes[1] * v.dot(h.axes[1])
                        + axes[2] * v.dot(h.axes[2])
                };
                (hand.at + turned(start - h.at), turned(dir))
            })
            .filter(|(s, d)| s.is_finite() && d.is_finite() && off(*d, dir) < LEAD_DEG)
            .unwrap_or((start, dir));
        if let Some((axes, both)) = now {
            self.past[self.next] = Held {
                time_us: now_us,
                at: hand.at,
                axes,
                both,
                told: dir,
                led: led.1,
            };
            self.next = (self.next + 1) % KEPT;
        }
        let of = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        let (start, dir) = if of(&OFF_LED) <= of(&OFF_TOLD) + 0.05 {
            led
        } else {
            (start, dir)
        };
        let gone = now_us.saturating_sub(self.dir_us);
        self.dir = if self.dir_us == 0 || gone > FRESH_US {
            dir
        } else {
            steady(self.dir, dir, gone as f32 / STEP_US)
        };
        self.dir_us = now_us;
        (start, self.dir)
    }
}

/// From `was` towards `dir` (unit lengths), `steps` of [`STEP_US`] later.
fn steady(was: Vec3, dir: Vec3, steps: f32) -> Vec3 {
    let part = (off(was, dir) / STEADY_DEG).clamp(STILL_PART, 1.0);
    let part = 1.0 - libm::powf(1.0 - part, steps);
    let v = was + (dir - was) * part;
    let l = v.length();
    if part < 1.0 && l.is_finite() && l > 1e-3 {
        v * (1.0 / l)
    } else {
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(deg: f32) -> Vec3 {
        let a = deg.to_radians();
        Vec3::new(libm::sinf(a), libm::cosf(a), 0.0)
    }

    const UP: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    /// The gun points 12 degrees beside the fingers; the game tells its line of each picture after it.
    /// The dot is put with the hand of the picture being made, however fast that turns.
    #[test]
    fn the_dot_goes_with_the_gun_not_after_it() {
        let hand = |deg: f32, both: bool| {
            let at = Vec3::new(3.0, 5.0, 1.2) + way(deg) * 0.4;
            Hand {
                at,
                turn: (way(deg), UP),
                other: both.then(|| at + way(deg + 4.0) * 0.3),
            }
        };
        for both in [false, true] {
            let mut lead = Lead::NEW;
            let (mut t, mut told) = (1_000_000u64, None);
            for i in 0..40 {
                // 120 degrees a second, 30 pictures a second, two calls for each.
                let deg = 4.0 * i as f32;
                let h = hand(deg, both);
                let gun = (h.at + way(deg) * 0.3, way(deg + 12.0));
                for _ in 0..2 {
                    let (at, start, dir) = told.unwrap_or((t - 5_000, gun.0, gun.1));
                    let (s, d) = lead.step(t, h, at, start, dir);
                    if i > 3 {
                        assert!(off(d, gun.1) < 0.1, "{both} {i}: {}", off(d, gun.1));
                        assert!((s - gun.0).length() < 1e-3);
                    }
                    t += 2_000;
                }
                told = Some((t + 10_000, gun.0, gun.1));
                t += 29_000;
            }
        }
    }

    #[test]
    fn a_tremble_is_held_back_and_a_slow_aim_is_not_late() {
        let (mut v, mut most) = (way(0.0), 0.0f32);
        for i in 0..60 {
            v = steady(v, way(if i % 2 == 0 { 0.15 } else { -0.15 }), 1.0);
            if i > 20 {
                most = most.max(off(v, way(0.0)));
            }
        }
        assert!(most < 0.1, "{most}");
        // From 1 to 60 degrees a second: never further behind than part of the dot.
        for speed in [1.0f32, 3.0, 6.0, 10.0, 20.0, 60.0] {
            let mut v = way(0.0);
            for i in 1..=60 {
                let to = way(speed / 30.0 * i as f32);
                v = steady(v, to, 1.0);
                assert!(off(v, to) < 0.2, "{speed}: {}", off(v, to));
            }
        }
        // As much in one picture's time, however many calls it has; and a jump at once.
        let (one, two) = (
            steady(way(0.0), way(0.1), 1.0),
            steady(steady(way(0.0), way(0.1), 0.5), way(0.1), 0.5),
        );
        assert!((one - two).length() < 1e-5);
        assert!(off(steady(way(0.0), way(5.0), 0.1), way(5.0)) < 0.1);
    }

    /// A shot straight ahead of the headset and one 20 degrees to its side, with the body and the head
    /// turned any way: in the headset's space the mark is ahead of it, and 20 degrees to the side.
    #[test]
    fn the_mark_is_where_the_shot_goes_from_the_headset() {
        let head = [0.2, 1.6, -0.3];
        for (yaw, pitch, center) in [(0.0, 0.0, 0.0), (1.1, 0.0, -0.4), (-2.0, 0.25, 0.9)] {
            for deg in [0.0f32, 20.0, -20.0] {
                let (s, c) = (libm::sinf(deg.to_radians()), libm::cosf(deg.to_radians()));
                let way = [12.0 * s, 0.0, -12.0 * c];
                let d = crate::headset_to_world(way, yaw, pitch, center);
                let at = seen_at(head, d, yaw, pitch, center);
                for k in 0..3 {
                    assert!((at[k] - head[k] - way[k]).abs() < 1e-3, "{at:?}");
                }
            }
        }
    }

    #[test]
    fn its_size_and_how_solid_it_is() {
        // 14 pixels of 1920 on a panel 1.4 m wide, 1.5 m away.
        assert!((2.0 * radius(14.0) - 0.0068).abs() < 1e-4);
        assert!(radius(2.0) >= 0.0004 && radius(400.0) < 0.2);
        assert_eq!(kind(255), crate::guide::DOT | 100 << 8);
        assert_eq!(kind(51) >> 8, 20);
        assert_eq!(kind(u32::from(crate::dot_alpha(0.55))) >> 8, 55);
    }

    #[test]
    fn nothing_old_is_shown() {
        let t = 70_000_000;
        met(t, 8.0);
        assert_eq!(ahead(t + 1), Some(8.0));
        assert_eq!(ahead(t + FRESH_US), None);
        placed_here(t);
        assert!(is_placed(t + 1) && !is_placed(t + FRESH_US));
    }
}
