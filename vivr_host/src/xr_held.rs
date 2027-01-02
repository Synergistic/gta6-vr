//! `stereo_held`: the 3D depth of the gun, the hands and the arms, or of the whole picture while the player
//! aims. Two eyes' pictures are made from the game's one, and beside what is an arm's length away the one
//! that is moved has a strip that the game never drew. Round a gun's sights that is where the player looks.
//! What is held is told from the rest by its depth alone: on foot, with a gun in the hand.

use crate::config::HeldDepth;
use crate::math;
use crate::render::Held;
use crate::shm::Gun;

/// From here on nearer it is in the hands, and from there on farther it is not (m). In a picture of the game a
/// short gun held up and the arm behind it end 0.35 m from the eyes, and a car stood 0.78 m away; the ground is
/// 1.6 m from the eyes of somebody standing. (A long barrel's muzzle may be farther than this.)
const HELD_M: f32 = 0.75;
/// The depth is whole again no nearer than this (m), whatever `stereo_held_far` says.
const WHOLE_M: f32 = 1.0;
/// The depth goes over this long, and comes back more slowly (s): so it does not jump as the gun is moved.
const GOES_S: f32 = 0.12;
const COMES_S: f32 = 0.4;

/// What is done now, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct HeldNow {
    flat: f32,
    aim: f32,
    still: bool,
}

/// (Even at both ends.)
fn soft(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

impl HeldNow {
    /// Each headset frame, `dt` seconds after the last. `aiming`: the left trigger is held, on foot.
    pub(super) fn step(&mut self, dt: f32, how: HeldDepth, gun: Gun, aiming: bool) {
        let to = |now: &mut f32, on: bool| {
            let by = if on { dt / GOES_S } else { -dt / COMES_S };
            *now = (*now + by).clamp(0.0, 1.0);
        };
        let flat = matches!(how, HeldDepth::Flat | HeldDepth::Still);
        to(&mut self.flat, gun.held && flat);
        // (With the trigger the gun is at the eye by the game's own hand, as in Gamepad mode.)
        let at_eye = aiming || gun.at_eye;
        to(&mut self.aim, at_eye && how == HeldDepth::Aim);
        self.still = match how {
            HeldDepth::Still => gun.held,
            HeldDepth::Aim => at_eye,
            HeldDepth::Full | HeldDepth::Flat => false,
        };
    }

    /// `move_between` leaves near things as the game drew them. The dot of a red dot sight has the depth and the
    /// motion of the street seen through the glass: a gun that goes on in between goes away from its own dot,
    /// and both are together again in the game's next picture.
    pub(super) fn still(&self) -> bool {
        self.still
    }

    /// The part of the whole picture's depth that is left.
    pub(super) fn depth_left(&self) -> f32 {
        1.0 - soft(self.aim)
    }

    /// For the eyes' pictures; `near`: the game's near plane (m). `far`: from the hands to there (m) the depth
    /// comes back little by little, so that the ground at the feet does not stand out from a flat gun.
    pub(super) fn in_hands(&self, near: f32, far: f32) -> Held {
        if self.flat <= 0.0 {
            return Held::default();
        }
        Held {
            depths: (
                math::depth_at(near, HELD_M),
                math::depth_at(near, far.max(WHOLE_M)),
            ),
            flat: soft(self.flat),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 90.0;
    const HELD: Gun = Gun {
        held: true,
        at_eye: false,
    };
    const AT_EYE: Gun = Gun {
        held: true,
        at_eye: true,
    };

    fn after(now: &mut HeldNow, s: f32, how: HeldDepth, gun: Gun, aiming: bool) {
        for _ in 0..(s / DT).round() as u32 {
            now.step(DT, how, gun, aiming);
        }
    }

    #[test]
    fn nothing_changes_as_it_is_normally_or_with_no_gun() {
        for how in [
            HeldDepth::Full,
            HeldDepth::Flat,
            HeldDepth::Still,
            HeldDepth::Aim,
        ] {
            let mut now = HeldNow::default();
            let (gun, aiming) = if how == HeldDepth::Full {
                (AT_EYE, true)
            } else {
                (Gun::default(), false)
            };
            after(&mut now, 1.0, how, gun, aiming);
            assert_eq!(now, HeldNow::default());
            assert_eq!(now.in_hands(0.05, 1.0), Held::default());
            assert_eq!(now.depth_left(), 1.0);
        }
    }

    #[test]
    fn while_aiming_all_depth_goes_and_comes_back_softly() {
        let mut now = HeldNow::default();
        after(&mut now, 1.0, HeldDepth::Aim, HELD, false);
        assert_eq!(now.depth_left(), 1.0);
        let mut last = 1.0;
        for _ in 0..10 {
            now.step(DT, HeldDepth::Aim, AT_EYE, false);
            assert!(now.depth_left() < last && last - now.depth_left() < 0.16);
            last = now.depth_left();
        }
        assert!(now.still());
        // (To nothing at all: the eyes' pictures are the same one then.)
        now.step(DT, HeldDepth::Aim, AT_EYE, false);
        assert_eq!(now.depth_left(), 0.0);
        after(&mut now, 0.2, HeldDepth::Aim, HELD, false);
        assert!((0.3..0.7).contains(&now.depth_left()));
        after(&mut now, 0.3, HeldDepth::Aim, HELD, false);
        assert_eq!(now.depth_left(), 1.0);
        // The trigger does it too, without the mod's word.
        after(&mut now, 0.2, HeldDepth::Aim, Gun::default(), true);
        assert_eq!(now.depth_left(), 0.0);
        // And what is held has nothing of its own here.
        assert_eq!(now.in_hands(0.05, 1.0), Held::default());
    }

    #[test]
    fn what_is_held_is_within_reach_and_the_ground_is_not() {
        let mut now = HeldNow::default();
        after(&mut now, 0.2, HeldDepth::Flat, HELD, false);
        let held = now.in_hands(0.05, 1.0);
        assert!(held.flat == 1.0 && !now.still());
        let depth = |m: f32| 0.05 / m;
        assert!(depth(0.7) > held.depths.0 && depth(1.6) < held.depths.1);
        // With the depth coming back farther out, the gun has none all the same, and the ground some.
        let soft = now.in_hands(0.05, 3.0);
        assert!(soft.depths.0 == held.depths.0 && depth(1.6) > soft.depths.1);
        assert!(depth(3.1) < soft.depths.1 && now.in_hands(0.05, 0.2) == held);
        // `Still` is the same, and the pictures in between leave it; the gun put away, all comes back.
        after(&mut now, 0.1, HeldDepth::Still, HELD, false);
        assert!(now.in_hands(0.05, 1.0) == held && now.still());
        let mut away = now;
        after(&mut away, 0.5, HeldDepth::Still, Gun::default(), false);
        assert_eq!(away, HeldNow::default());
        // A near plane that makes no sense: nothing is told to be held.
        assert_eq!(now.in_hands(0.0, 1.0).depths, (0.0, 0.0));
    }
}
