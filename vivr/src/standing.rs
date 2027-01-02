//! Whether the character stands as it will go on standing, or is only on its way there.
//!
//! The eye point on foot (lead.rs) and the stance the body is held in (body.rs) are both taken from a
//! pose of the game's. Out of a car they were taken from a character still bent and straightening up:
//! its animation moves it while its speed reads 0, and a body bent by 45 degrees counted as upright.
//! The body was then HELD in that pose, so the head never came up either, and the eye point agreed with
//! it: 12 to 14 cm ahead of the standing place for half a minute (run 49), 20 cm ahead and 16 cm low
//! for over a minute, until the crouch button had the stance given up.
//!
//! So a pose counts when the head is over the pelvis, or low (a crouch); just out of a vehicle only once
//! it has also been still for a moment; and a bent one only when it stays as it is for long: that is how
//! the character stands there. Meanwhile the eye point has the standing place it had before.

use viper_rt::math::Vec3;

/// The head bone of a character that stands (m, the ped's axes): 0.03 to 0.06, -0.01 to 0.02 and 0.53
/// to 0.55 in the log of run 49. Until its own is learnt.
pub const USUAL: Vec3 = Vec3::new(0.04, 0.01, 0.54);
/// A place further than this (m) to a side of it or ahead is not learnt.
const ODD_M: f32 = 0.12;

/// The head this far beside the line up from the pelvis, for each metre above it, is a bent body (20
/// degrees). Standing and seated it was 2 to 5 degrees, bent at a car's door 26 and 37.
const LEANS: f32 = 0.36;
/// Lower than this (m) it is a crouch, whatever its lean; higher than the second it stands (stance.rs).
const LOW_M: f32 = 0.28;
const HIGH_M: f32 = 0.40;

/// Head and pelvis within this (m) of where they were are still.
const CALM_M: f32 = 0.025;
/// Still for this long (us): it has come to rest; for this long: its standing place is learnt; for this
/// long: bent as it is, it stays so.
const CALM_US: u64 = 300_000;
const LEARN_US: u64 = 1_000_000;
const BENT_US: u64 = 3_000_000;
/// A body bent this low (under [`HIGH_M`]) for this long (us), still or not, is the way the character goes
/// now. One bent at its full height is only running: the player ran off from a car, and the eye point was
/// taken from that: 24 cm ahead and 9 cm low for 5 minutes (run 50).
const BENT_MOST_US: u64 = 6_000_000;
/// Out of a vehicle the eye point waits no longer than this (us) for the character to stand.
const WAIT_US: u64 = 3_000_000;
/// Calls further apart than this (us) say nothing about one another.
const GAP_US: u64 = 500_000;

fn low(head: Vec3) -> bool {
    head.z < LOW_M
}

/// The head is over the pelvis.
pub fn straight(head: Vec3, pelvis: Vec3) -> bool {
    let d = head - pelvis;
    d.z > 0.2 && libm::hypotf(d.x, d.y) <= LEANS * d.z
}

/// (body.rs) Whether the body may be held in this pose later: `calm` is how long it has been still (us),
/// `changing` whether the character came out of a vehicle a moment ago.
pub fn fits(head: Vec3, pelvis: Vec3, calm: u64, changing: bool) -> bool {
    if low(head) || straight(head, pelvis) {
        !changing || calm >= CALM_US
    } else {
        calm >= BENT_US
    }
}

/// How long the head and the pelvis have been still.
#[derive(Clone, Copy, Debug)]
pub struct Calm {
    at: Option<(Vec3, Vec3)>,
    since: u64,
}

impl Calm {
    pub const NEW: Calm = Calm { at: None, since: 0 };

    /// One look: for how long (us).
    pub fn step(&mut self, head: Vec3, pelvis: Vec3, now_us: u64) -> u64 {
        // (Not a number is never still.)
        let still = self
            .at
            .is_some_and(|(h, p)| (head - h).length() <= CALM_M && (pelvis - p).length() <= CALM_M);
        if !still {
            self.at = Some((head, pelvis));
            self.since = now_us;
        }
        now_us.saturating_sub(self.since)
    }
}

/// What one call on foot knows.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// The head bone, and the pelvis (`None`: the body is held in a stance that was looked at as it
    /// was taken).
    pub head: Option<Vec3>,
    pub pelvis: Option<Vec3>,
    /// The body goes where it goes (swimming, a parachute).
    pub free: bool,
    /// The player asked for a crouch: the eyes go with the head.
    pub asked: bool,
    /// The eye point goes with a head that changes its stance.
    pub chases: bool,
}

/// The head the eye point on foot is given.
#[derive(Clone, Copy, Debug)]
pub struct Standing {
    calm: Calm,
    /// Where the head is when the character stands, once seen.
    place: Option<Vec3>,
    /// The last head that was not bent.
    last: Option<Vec3>,
    /// Out of a vehicle since (us; 0: not now); bent since.
    wait: u64,
    bent: u64,
    seen_us: u64,
    done: Option<(u64, bool)>,
}

impl Standing {
    pub const NEW: Standing = Standing {
        calm: Calm::NEW,
        place: None,
        last: None,
        wait: 0,
        bent: 0,
        seen_us: 0,
        done: None,
    };

    /// Out of a vehicle now: the eye point goes to the standing place, whatever the head does yet.
    pub fn begin(&mut self, now_us: u64) {
        *self = Standing {
            place: self.place,
            wait: now_us.max(1),
            seen_us: now_us,
            ..Standing::NEW
        };
    }

    /// The character's standing place.
    pub fn place(&self) -> Vec3 {
        self.place.unwrap_or(USUAL)
    }

    /// Once after [`Standing::begin`]: how long it took the character to stand (us), and whether it did.
    pub fn take(&mut self) -> Option<(u64, bool)> {
        self.done.take()
    }

    fn waited(&mut self, stands: bool, now_us: u64) {
        if self.wait != 0 {
            self.done = Some((now_us.saturating_sub(self.wait), stands));
            self.wait = 0;
        }
    }

    /// One call: the head the eye point is to go by (`None`: none was read).
    pub fn head(&mut self, l: Look, now_us: u64) -> Option<Vec3> {
        let h = l.head.filter(|h| h.is_finite())?;
        if now_us.saturating_sub(self.seen_us) > GAP_US {
            (self.calm, self.last, self.bent) = (Calm::NEW, None, 0);
        }
        self.seen_us = now_us;
        let calm = self.calm.step(h, l.pelvis.unwrap_or(h), now_us);
        let good = low(h)
            || match l.pelvis {
                Some(p) => straight(h, p),
                // (Held: the head's lean is told by how far it is from the standing place.)
                None => {
                    let d = h - self.place();
                    calm >= CALM_US || libm::hypotf(d.x, d.y) <= ODD_M
                }
            };
        if l.free || l.asked {
            self.waited(good, now_us);
            self.bent = 0;
            self.last = Some(h);
            return Some(h);
        }
        if self.wait != 0 {
            if good && calm >= CALM_US {
                self.waited(true, now_us);
            } else if now_us.saturating_sub(self.wait) >= WAIT_US {
                self.waited(false, now_us);
            } else {
                return Some(self.place());
            }
        }
        if good {
            self.bent = 0;
            self.last = Some(h);
            let side = libm::hypotf(h.x - USUAL.x, h.y - USUAL.y);
            if h.z > HIGH_M && side <= ODD_M && calm >= LEARN_US {
                self.place = Some(h);
            }
            return Some(h);
        }
        if self.bent == 0 {
            self.bent = now_us.max(1);
        }
        let long = h.z <= HIGH_M && now_us.saturating_sub(self.bent) >= BENT_MOST_US;
        if l.chases || long || calm >= BENT_US {
            return Some(h);
        }
        Some(self.last.unwrap_or(self.place()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lead::EyePoint;

    const DT: u64 = 33_000;
    /// As it stood before, and bent out of the car (the log of run 49).
    const STOOD: (Vec3, Vec3) = (Vec3::new(0.05, 0.0, 0.55), Vec3::new(0.03, -0.01, -0.04));
    const BENT: (Vec3, Vec3) = (Vec3::new(-0.09, 0.13, 0.49), Vec3::new(0.07, -0.06, -0.03));
    const WORSE: (Vec3, Vec3) = (Vec3::new(0.02, 0.22, 0.36), Vec3::new(0.06, -0.12, -0.09));

    fn look(at: (Vec3, Vec3)) -> Look {
        Look {
            head: Some(at.0),
            pelvis: Some(at.1),
            free: false,
            asked: false,
            chases: false,
        }
    }

    /// Between the two: 0 the first, 1 the second.
    fn between(a: (Vec3, Vec3), b: (Vec3, Vec3), k: f32) -> (Vec3, Vec3) {
        let k = k.clamp(0.0, 1.0);
        (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
    }

    /// `ms` of the eye point going by it, `pose` at each ms: the furthest it was from where the
    /// character stood, and where it is at the end.
    fn run(
        s: &mut Standing,
        e: &mut EyePoint,
        now: &mut u64,
        ms: u64,
        pose: impl Fn(u64) -> (Vec3, Vec3),
    ) -> (f32, Vec3) {
        let (mut far, mut at) = (0.0f32, STOOD.0);
        for k in 0..ms * 1000 / DT {
            *now += DT;
            let l = look(pose(k * DT / 1000));
            let h = s.head(l, *now);
            at = e.follow(h, DT as f32 / 1e6, *now).unwrap();
            far = far.max((at - STOOD.0).length());
        }
        (far, at)
    }

    #[test]
    fn the_poses_of_the_log_are_told_apart() {
        let seat = (Vec3::new(0.0, -0.18, 0.61), Vec3::new(0.01, -0.16, 0.05));
        let idle = (Vec3::new(-0.11, 0.03, 0.54), Vec3::new(-0.10, 0.01, -0.04));
        for (h, p) in [STOOD, seat, idle] {
            assert!(straight(h, p), "{h:?}");
            assert!(fits(h, p, 0, false) && !fits(h, p, 0, true) && fits(h, p, CALM_US, true));
        }
        for (h, p) in [BENT, WORSE] {
            assert!(!straight(h, p), "{h:?}");
            assert!(!fits(h, p, 1_000_000, false) && !fits(h, p, 1_000_000, true));
            assert!(fits(h, p, BENT_US, false));
        }
        // A crouch leans as it likes.
        let crouch = (Vec3::new(0.0, 0.25, 0.05), Vec3::new(0.0, -0.15, -0.35));
        assert!(fits(crouch.0, crouch.1, 0, false));
        let nan = Vec3::new(f32::NAN, 0.0, 0.5);
        assert!(!straight(nan, STOOD.1) && !fits(nan, STOOD.1, 0, false));
    }

    #[test]
    fn straightening_up_out_of_a_car_the_eye_point_is_at_the_standing_place() {
        for from in [BENT, WORSE] {
            let (mut s, mut e, mut now) = (Standing::NEW, EyePoint::NEW, 1_000_000u64);
            run(&mut s, &mut e, &mut now, 2000, |_| STOOD);
            assert!((s.place() - STOOD.0).length() < 0.03);
            // The seat in between is another eye point, and out of it that is forgotten.
            now += 60_000_000;
            s.begin(now);
            e.forget();
            // Bent for 0.6 s, then straight over a second, then as it stands.
            let up = |ms: u64| between(from, STOOD, (ms as f32 - 600.0) / 1000.0);
            let (far, at) = run(&mut s, &mut e, &mut now, 8000, up);
            assert!(far < 0.03, "{far}");
            assert!((at - STOOD.0).length() < 0.03, "{at:?}");
            let (us, stands) = s.take().unwrap();
            assert!(stands && (1_200_000..2_200_000).contains(&us), "{us}");
            assert!(s.take().is_none());
        }
    }

    #[test]
    fn running_off_from_the_car_the_eye_point_stays_over_the_body() {
        for held in [false, true] {
            let (mut s, mut e, mut now) = (Standing::NEW, EyePoint::NEW, 1_000_000u64);
            run(&mut s, &mut e, &mut now, 2000, |_| STOOD);
            s.begin(now);
            e.forget();
            // 20 s of running with the head 24 cm ahead, swaying (the log of run 50).
            for k in 0..600u64 {
                now += DT;
                let sway = if k % 8 < 4 { 0.03 } else { -0.03 };
                let l = Look {
                    head: Some(Vec3::new(-0.03 + sway, 0.24, 0.45)),
                    pelvis: Some(Vec3::new(-0.06, -0.05, -0.01)).filter(|_| !held),
                    ..look(STOOD)
                };
                let at = e.follow(s.head(l, now), DT as f32 / 1e6, now).unwrap();
                assert!((at - STOOD.0).length() < 0.03, "{held} {k}: {at:?}");
            }
            // It stands again: as before.
            let (_, at) = run(&mut s, &mut e, &mut now, 3000, |_| STOOD);
            assert!((at - STOOD.0).length() < 0.03, "{at:?}");
        }
    }

    #[test]
    fn with_nothing_learnt_it_is_the_usual_place() {
        let (mut s, mut e, mut now) = (Standing::NEW, EyePoint::NEW, 1_000_000u64);
        // VR switched on while the character climbs or gets up.
        let up = |ms: u64| between(WORSE, STOOD, (ms as f32 - 600.0) / 1000.0);
        let (far, _) = run(&mut s, &mut e, &mut now, 6000, up);
        assert!(far < 0.10, "{far}");
        assert!((s.place() - STOOD.0).length() < 0.03);
    }

    #[test]
    fn a_body_that_stays_bent_is_gone_to_in_the_end() {
        let (mut s, mut e, mut now) = (Standing::NEW, EyePoint::NEW, 1_000_000u64);
        run(&mut s, &mut e, &mut now, 2000, |_| STOOD);
        let (far, _) = run(&mut s, &mut e, &mut now, 2500, |_| BENT);
        assert!(far < 0.03, "{far}");
        let (_, at) = run(&mut s, &mut e, &mut now, 8000, |_| BENT);
        assert!((at - BENT.0).length() < 0.05, "{at:?}");
        // Nothing of that is the standing place; upright again it comes back.
        assert!((s.place() - STOOD.0).length() < 0.03);
        let (_, at) = run(&mut s, &mut e, &mut now, 8000, |_| STOOD);
        assert!((at - STOOD.0).length() < 0.05, "{at:?}");
    }

    #[test]
    fn a_crouch_the_water_and_a_stance_that_is_held_are_followed_as_ever() {
        let (mut s, mut now) = (Standing::NEW, 1_000_000u64);
        let low = (Vec3::new(0.0, 0.25, 0.0), Vec3::new(0.0, -0.15, -0.35));
        s.begin(now);
        for asked in [false, true] {
            now += DT;
            let l = Look {
                asked,
                free: !asked,
                ..look(BENT)
            };
            assert_eq!(s.head(l, now), Some(BENT.0));
        }
        now += DT;
        assert_eq!(s.head(look(low), now), Some(low.0));
        let chased = Look {
            chases: true,
            ..look(WORSE)
        };
        now += DT;
        assert_eq!(s.head(chased, now), Some(WORSE.0));
        let held = Look {
            pelvis: None,
            ..look(STOOD)
        };
        now += DT;
        assert_eq!(s.head(held, now), Some(STOOD.0));
        let none = Look {
            head: None,
            ..look(STOOD)
        };
        assert!(s.head(none, now).is_none());
        // One that never comes to rest holds nothing up for long.
        s.begin(now);
        let sways = |k: u64| Vec3::new(if k % 8 < 4 { 0.05 } else { 0.0 }, 0.0, 0.0);
        let mut waits = 0u64;
        for k in 0..200 {
            now += DT;
            let at = (STOOD.0 + sways(k), STOOD.1);
            waits += u64::from(s.head(look(at), now) != Some(at.0));
        }
        assert!(waits * DT <= WAIT_US + DT, "{waits}");
        assert!(matches!(s.take(), Some((_, false))));
    }
}
