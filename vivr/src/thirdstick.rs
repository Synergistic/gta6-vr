//! What the right stick does on foot with the view from behind the character (`third_stick`).
//!
//! The game's way is to swing its camera round the character with the stick. In a headset that carries the
//! eyes sideways along a circle while the world turns, which is about the worst there is for the stomach.
//! The head looks round by itself, so the stick has little left to do:
//!
//! - **`"steps"`**: a flick to a side puts the view an eighth of a turn further round the character, once for
//!   each flick, at once and with a short dim (the host's blink.rs; the pictures in between and the 3D depth take it for
//!   the cut it is). Pulled back: behind the character at once, the way it faces. Ahead: nothing, as how far
//!   away the view is comes from the game's camera.
//! - **`"smooth"`**: round the character, over and under it as the stick goes (orbit.rs).
//! - **`"off"`**: nothing: the head alone.
//!
//! With any of them the view's heading is this mod's own: nothing the game's camera does turns it, and the view is
//! always straight behind by it, as far off as the game's camera is (lib.rs, `third_tick`; the height is the
//! settings', [`level`]; with the second the distance too). That camera is brought round behind the view, unseen,
//! with the stick's push the host gives the game ([`Behind`]): there it is the game that keeps the way free of walls. While a weapon is
//! aimed the stick is the game's own, its fine aim, and the view turns with it.
//!
//! The view does not come round behind the character by itself (but slowly with the second, the left stick nearly
//! ahead): that stick is taken from where the player looks, so with it held to a side the character would be sent to that side again at each step, in
//! a circle, and with it held back there and back.
//!
//! No game calls here: lib.rs gives the numbers (tested below).

use viper_rt::math::Vec3;

/// The view goes this far round the character for each flick (radians).
pub const STEP: f32 = core::f32::consts::FRAC_PI_4;
/// Pulled back with less than this to go (radians) the view is behind the character already.
pub const THERE: f32 = 0.09;
/// Pulled back this far (0 to 1), with no more than this much to a side for each unit back.
const PULL: f32 = 0.75;
const ASKEW: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Steps,
    Smooth,
    Off,
}

impl Mode {
    pub fn word(self) -> &'static str {
        match self {
            Mode::Steps => "steps",
            Mode::Smooth => "smooth",
            Mode::Off => "off",
        }
    }

    /// The number the VR menu has for it.
    pub fn number(self) -> f32 {
        match self {
            Mode::Steps => 0.0,
            Mode::Smooth => 1.0,
            Mode::Off => 2.0,
        }
    }

    pub fn of(number: f32) -> Mode {
        if number > 1.5 {
            Mode::Off
        } else if number > 0.5 {
            Mode::Smooth
        } else {
            Mode::Steps
        }
    }
}

/// The word of the settings files.
pub fn parse(word: &str) -> Option<Mode> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["steps", "pasos"]) {
        Some(Mode::Steps)
    } else if is(&["smooth", "suave"]) {
        Some(Mode::Smooth)
    } else if is(&["off", "no", "false"]) {
        Some(Mode::Off)
    } else {
        None
    }
}

/// What a flick asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Round the character by this (radians, the view's heading to the left positive).
    Turn(f32),
    /// Behind the character, the way it faces.
    Behind,
}

/// The stick, from call to call: one answer for each time it leaves the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flick {
    armed: bool,
}

impl Flick {
    pub const NEW: Self = Self { armed: false };

    /// One call: the right stick (x to the right, y ahead; `None`: not known, or something else's now: one
    /// held from then does not count).
    pub fn step(&mut self, stick: Option<[f32; 2]>) -> Option<Ask> {
        let Some([x, y]) = stick.filter(|s| s.iter().all(|v| v.is_finite())) else {
            self.armed = false;
            return None;
        };
        if !self.armed {
            self.armed = x.abs() < crate::snap::REARM && y > -crate::snap::REARM;
            return None;
        }
        let ask = if y <= -PULL && x.abs() <= ASKEW * -y {
            Ask::Behind
        } else if x.abs() > crate::snap::FLICK && x.abs() > y.abs() {
            Ask::Turn(-STEP * x.signum())
        } else {
            return None;
        };
        self.armed = false;
        Some(ask)
    }
}

/// The game's camera is brought behind the view from this far off it (radians), until it is this near ...
const BEGIN: f32 = 0.21;
const DONE: f32 = 0.05;
/// ... for no longer than this (us), and then not again for this long: something else holds it.
const PUSH_MOST_US: u64 = 1_500_000;
const REST_US: u64 = 4_000_000;

/// The push of the stick that brings the game's camera round behind the view, which does not show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Behind {
    since_us: u64,
    rest_us: u64,
}

impl Behind {
    pub const NEW: Self = Self {
        since_us: 0,
        rest_us: 0,
    };

    /// The view was put somewhere else: the camera is to come now.
    pub fn anew(&mut self) {
        *self = Self::NEW;
    }

    /// One call, the view being `apart` from the game's camera (radians, to its left positive): the stick's
    /// push the game is given (XInput; 0: none, and not the player's either).
    pub fn step(&mut self, now_us: u64, apart: f32) -> i16 {
        let far = apart.abs();
        if !far.is_finite() || now_us < self.rest_us {
            self.since_us = 0;
            return 0;
        }
        if self.since_us == 0 {
            if far < BEGIN {
                return 0;
            }
            self.since_us = now_us.max(1);
        } else if far < DONE {
            self.since_us = 0;
            return 0;
        } else if now_us.saturating_sub(self.since_us) > PUSH_MOST_US {
            self.since_us = 0;
            self.rest_us = now_us + REST_US;
            return 0;
        }
        crate::car::align_push(apart)
    }
}

/// The game's camera is so near to behind the view (radians) that the way it keeps free is the view's: to
/// take its distance, and to go on with it.
const NEAR_START: f32 = 0.35;
const NEAR_ON: f32 = 0.60;

pub fn near(apart: f32, on: bool) -> bool {
    apart.abs() < if on { NEAR_ON } else { NEAR_START }
}

/// The place `v` of the game's camera from the character's eyes, as far off but `height` over them for each
/// `distance` behind: the stick tilts that camera too, and a view that stays level would be at the ground, or
/// over the character's head (in run 47 it was 1.2 m under the eyes).
pub fn level(v: Vec3, height: f32, distance: f32) -> Vec3 {
    let (flat, len) = (libm::hypotf(v.x, v.y), v.length());
    let set = libm::hypotf(height, distance);
    if !(flat > 0.01 && len.is_finite() && set.is_finite() && distance > 0.1) {
        return v;
    }
    let out = len * distance / set / flat;
    Vec3::new(v.x * out, v.y * out, len * height / set)
}

/// Nearer than this (m) to the character's eyes, a place is not one to come back to.
const LEAST_M: f32 = 1.0;

/// Where the view was from the character's eyes by the view's own heading, while the game's camera said so:
/// so far off and so high it goes on while that camera is somewhere else.
#[derive(Clone, Copy, Debug)]
pub struct Kept(Option<Vec3>);

impl Kept {
    pub const NEW: Self = Self(None);

    pub fn forget(&mut self) {
        self.0 = None;
    }

    /// The view is `v` from the eyes (world axes, m), looking along `heading`.
    pub fn put(&mut self, v: Vec3, heading: f32) {
        let v = crate::clearway::turned(v, -heading);
        if v.is_finite() && v.length() >= LEAST_M {
            self.0 = Some(v);
        }
    }

    /// Where that is for a view looking along `heading`.
    pub fn at(&self, heading: f32) -> Option<Vec3> {
        self.0
            .map(|v| crate::clearway::turned(v, heading))
            .filter(|v| v.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_flick_is_one_step() {
        let mut f = Flick::NEW;
        // Held from before it was ours: nothing until it has been in the middle.
        assert_eq!(f.step(Some([1.0, 0.0])), None);
        assert_eq!(f.step(Some([0.0, 0.0])), None);
        assert_eq!(f.step(Some([0.5, 0.1])), None);
        // To the right the heading goes down; held, nothing more.
        assert_eq!(f.step(Some([0.9, 0.1])), Some(Ask::Turn(-STEP)));
        for _ in 0..200 {
            assert_eq!(f.step(Some([1.0, 0.0])), None);
        }
        assert_eq!(f.step(Some([0.1, 0.0])), None);
        assert_eq!(f.step(Some([-0.9, -0.2])), Some(Ask::Turn(STEP)));
        // Across to the other side without a stop in the middle: not a flick.
        assert_eq!(f.step(Some([0.9, 0.0])), None);
    }

    #[test]
    fn pulled_back_is_behind_and_ahead_is_nothing() {
        let mut f = Flick::NEW;
        f.step(Some([0.0, 0.0]));
        assert_eq!(f.step(Some([0.1, 0.9])), None);
        assert_eq!(f.step(Some([0.2, -0.9])), Some(Ask::Behind));
        assert_eq!(f.step(Some([0.0, -1.0])), None);
        f.step(Some([0.0, 0.0]));
        // Between back and a side: neither, until it is one of them.
        assert_eq!(f.step(Some([0.6, -0.6])), None);
        // Something else's stick for a moment, or one that does not read.
        assert_eq!(f.step(None), None);
        assert_eq!(f.step(Some([0.0, -1.0])), None);
        f.step(Some([0.0, 0.0]));
        assert_eq!(f.step(Some([f32::NAN, -1.0])), None);
        assert_eq!(f.step(Some([1.0, 0.0])), None);
    }

    #[test]
    fn the_games_camera_comes_behind_and_is_then_left_alone() {
        let mut b = Behind::NEW;
        assert_eq!(b.step(1, 0.1), 0);
        // A step to the left: the camera is to turn left, a push to the left.
        let (mut apart, mut now) = (STEP, 1_000u64);
        let mut calls = 0;
        while b.step(now, apart) != 0 {
            assert!(b.step(now, apart) < 0);
            apart -= 0.1f32.min(apart * 0.5);
            now += 31_000;
            calls += 1;
            assert!(calls < 40);
        }
        assert!(apart < DONE, "{apart}");
        assert_eq!(b.step(now, 0.15), 0);
        assert!(b.step(now, -0.3) > 0);
    }

    #[test]
    fn a_camera_that_does_not_come_is_not_pushed_for_ever() {
        let mut b = Behind::NEW;
        let pushed = (1..400u64).filter(|n| b.step(n * 31_000, 1.0) != 0).count();
        // 12.4 s: 1.5 of 5.5 each.
        assert!((90..160).contains(&pushed), "{pushed}");
        b.step(13_000_000, f32::NAN);
        b.anew();
        assert!(b.step(13_000_100, 1.0) != 0);
    }

    #[test]
    fn the_view_is_as_far_off_and_as_high_on_every_side() {
        let mut k = Kept::NEW;
        assert!(k.at(0.0).is_none());
        // Ahead by the heading is (-sin, cos): behind a view to the north is the south.
        k.put(Vec3::new(0.2, -3.0, 0.5), 0.0);
        // (To the left: the view looks west, from the east.)
        let v = k.at(core::f32::consts::FRAC_PI_2).unwrap();
        assert!(
            (v - Vec3::new(3.0, 0.2, 0.5)).length() < 1e-4,
            "{:?}",
            (v.x, v.y, v.z)
        );
        // Right before a wall, or nowhere: the place before stays.
        k.put(Vec3::new(0.0, -0.4, 0.0), 0.0);
        k.put(Vec3::new(f32::NAN, 0.0, 0.0), 0.0);
        assert!((k.at(0.0).unwrap().y + 3.0).abs() < 1e-4);
        k.forget();
        assert!(k.at(0.0).is_none());
    }

    #[test]
    fn the_stick_does_not_lift_or_lower_the_view() {
        // As far off as the game's camera, whatever it is tilted by.
        let low = level(Vec3::new(1.5, -2.0, -1.2), 0.35, 2.5);
        let high = level(Vec3::new(0.9, -1.2, 2.3), 0.35, 2.5);
        for (v, len) in [(low, 2.773), (high, 2.746)] {
            assert!((v.length() - len).abs() < 2e-3, "{}", v.length());
            assert!((v.z / libm::hypotf(v.x, v.y) - 0.14).abs() < 1e-4);
            assert!((v.x / v.y + 0.75).abs() < 1e-4);
        }
        // Straight over the head there is no way behind: left as it is.
        let over = Vec3::new(0.0, 0.0, 2.0);
        assert_eq!(level(over, 0.35, 2.5), over);
    }

    #[test]
    fn its_words() {
        for m in [Mode::Steps, Mode::Smooth, Mode::Off] {
            assert_eq!(parse(m.word()), Some(m));
            assert_eq!(Mode::of(m.number()), m);
        }
        assert_eq!(parse(" \"Pasos\" "), Some(Mode::Steps));
        assert_eq!(parse("fast"), None);
        assert!(near(0.5, true) && !near(0.5, false) && !near(-STEP, true));
    }
}
