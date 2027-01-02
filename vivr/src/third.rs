//! The view from behind the character (`camera = "third"`) or the vehicle (`veh_camera = "third"`):
//! the game as it is played on a flat screen, seen in the headset. Each of the two is chosen on
//! its own: on foot and in a vehicle the view can be the first-person one or this one.
//!
//! The script camera stays on the screen, attached to the character once, at a point over its
//! middle at about the height of the eyes (the pivot). It is not moved from there: attaching it
//! anew smears a picture, and placing it in the world every call leaves it behind a running
//! character. What takes the view out behind the character is put on the picture's own frame
//! (viewport.rs, `set_arm`): the arm, from where the camera is to where the view is.
//!
//! The view's place (the anchor) is behind, above and to a side of the pivot, by the heading the
//! view has without the head: only the right stick and the snap turn take it round the character;
//! turning the head looks round from where it is. It stays level. The headset's own movement from
//! where it was at the last recentre moves the view one to one. Nothing of the head's turn is
//! smoothed; only the height the anchor takes from the character is (stairs, a jump).
//!
//! In a vehicle the anchor is behind and above the vehicle's own place, by the heading the view
//! has there (the vehicle's, level, when the cockpit view is on: lib.rs, `cockpit_frame`), further
//! away. Getting in or out with both views from behind, the anchor goes from one place to the other
//! in a moment ([`Glide`]) and does not jump. Walls: clearway.rs (`third_place`, `third_walls`)
//! takes the game's own camera's place instead of this one, or holds this one before a wall.
//!
//! No game calls here: lib.rs gives the numbers (tested below).

use core::sync::atomic::{AtomicBool, Ordering};

use viper_rt::math::Vec3;

/// The settings' ranges and what they are when the file says nothing: (least, most, default), m.
pub const DISTANCE: (f32, f32, f32) = (1.0, 6.0, 2.5);
pub const HEIGHT: (f32, f32, f32) = (-0.5, 2.0, 0.35);
pub const SIDE: (f32, f32, f32) = (-1.0, 1.0, 0.30);
/// In a vehicle (`third_veh_distance`, `third_veh_height`): behind the vehicle's own place and
/// above it (m). No side there: the view is straight behind.
pub const VEH_DISTANCE: (f32, f32, f32) = (2.0, 12.0, 5.0);
pub const VEH_HEIGHT: (f32, f32, f32) = (0.0, 4.0, 1.2);
/// A vehicle whose own place is further than this (m) from the character seated in it: the view
/// is behind the character's place instead (the arm has its most, viewport.rs).
pub const VEHICLE_MOST_M: f32 = 8.0;
/// Getting in or out, the anchor takes this long (s) to go from one place to the other, and does
/// not if they are further apart than `GLIDE_CUT_M` (taken somewhere else).
const GLIDE_S: f32 = 0.8;
const GLIDE_CUT_M: f32 = 25.0;
/// The headset's movement moves the view at most this far from the anchor (m).
pub const MOVED_MOST_M: f32 = 1.5;
/// How quickly the anchor takes the character's height (s to cover about two thirds of a change).
const HEIGHT_TAU_S: f32 = 0.15;
/// The anchor is never further than this from the character's own height (m), and a change of
/// height larger than `HEIGHT_CUT_M` at once (taken somewhere else) is not followed but taken.
const HEIGHT_MOST_M: f32 = 1.0;
const HEIGHT_CUT_M: f32 = 3.0;

/// Where the view is from the pivot (m): behind it, above it, and to its right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub distance: f32,
    pub height: f32,
    pub side: f32,
}

/// Which of the two settings counts now: the view from behind is asked for on foot (`foot`,
/// `camera`) and in a vehicle (`vehicle`, `veh_camera`) each on its own.
pub const fn wanted(foot: bool, vehicle: bool, on_foot: bool) -> bool {
    if on_foot {
        foot
    } else {
        vehicle
    }
}

/// The word of the settings files for `camera` and `veh_camera`: whether it says the view from
/// behind.
pub fn parse(word: &str) -> Option<bool> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["first", "1", "primera", "first_person"]) {
        Some(false)
    } else if is(&["third", "3", "tercera", "third_person"]) {
        Some(true)
    } else {
        None
    }
}

/// The word written to the settings files.
pub const fn word(third: bool) -> &'static str {
    if third {
        "third"
    } else {
        "first"
    }
}

/// Why the view is the first-person one though the setting says the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoPed,
    LarpVr,
    Settings,
    Placed,
    NoHook,
    Unchecked,
}

impl Why {
    pub const fn text(self) -> &'static str {
        match self {
            Why::NoPed => "the player's character is not the one the camera is on",
            Why::LarpVr => "larpvr_view is on: larp-vr moves the view itself",
            Why::Settings => "it needs camera_lead and head_position on (one of them is false in settings.toml or vivr.toml)",
            Why::Placed => "it needs the camera attached to the character (head_move is coord)",
            Why::NoHook => "the picture's hook is not in",
            Why::Unchecked => "the picture's frames are not checked as the camera's (yet)",
        }
    }
}

/// For the VR menu, when the view from behind is chosen, on foot or in a vehicle (`third`: either
/// of them): what the player must turn on for
/// it, by the settings' names (they have no row). `None`: nothing.
pub const fn menu_notice(
    third: bool,
    camera_lead: bool,
    head_position: bool,
) -> Option<&'static str> {
    if !third || (camera_lead && head_position) {
        None
    } else if !head_position {
        Some("VR: Third person needs head_position = true in settings.toml")
    } else {
        Some("VR: Third person needs camera_lead = true in settings.toml")
    }
}

/// What the view is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// First person, as the setting says (or VR is off).
    Off,
    /// From behind.
    On,
    /// First person though the setting says from behind.
    Not(Why),
}

/// The view stays behind the character this long (us) after the check of the picture's frames
/// (lead.rs, `Verify`) stops passing, and goes back to first person only if it has not passed
/// again by then: a few bad looks must not take the view through the character and back.
pub const HOLD_US: u64 = 2_000_000;
/// At most one line about the view's state goes to the log in this time (us); the changes
/// between are counted for the report.
pub const SAY_US: u64 = 5_000_000;

/// Whether the frames' check still counts as passed for a view that is behind the character:
/// `ok` is what it says now, `since` when it first failed (0: it has not; kept here).
pub fn held(ok: bool, since: &mut u64, now_us: u64) -> bool {
    if ok {
        *since = 0;
        return true;
    }
    if *since == 0 {
        *since = now_us.max(1);
    }
    now_us.saturating_sub(*since) < HOLD_US
}

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// The view is from behind now (for the timer: the whole body is drawn, the head too).
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn set_active(on: bool) {
    ACTIVE.store(on, Ordering::Relaxed);
}

fn flat(heading: f32) -> [Vec3; 2] {
    let (s, c) = (libm::sinf(heading), libm::cosf(heading));
    [Vec3::new(c, s, 0.0), Vec3::new(-s, c, 0.0)]
}

/// The view's place from the character's own (world axes): over it by the pivot's height and the
/// setting's, behind it and to its right by the heading `heading` (radians, the view's without
/// the head).
pub fn anchor(heading: f32, pivot: f32, shape: Shape) -> Vec3 {
    let [right, ahead] = flat(heading);
    Vec3::new(0.0, 0.0, pivot + shape.height) - ahead * shape.distance + right * shape.side
}

/// The headset's movement (world axes, m) as it goes on the view: no further than
/// [`MOVED_MOST_M`]; nothing if it does not read.
pub fn moved(v: Vec3) -> Vec3 {
    let len = v.length();
    if !v.is_finite() || !len.is_finite() {
        Vec3::new(0.0, 0.0, 0.0)
    } else if len > MOVED_MOST_M {
        v * (MOVED_MOST_M / len)
    } else {
        v
    }
}

/// The arm: from where the camera is (`place`, from the character's own place, world axes) to the
/// view at `view` (from the same place: [`anchor`] or [`anchor_vehicle`], through [`Glide`]),
/// raised by `lift` (see [`Height`]) and moved as the headset is (`moved`). `None`: a number that
/// does not read.
pub fn arm_to(view: Vec3, place: Vec3, lift: f32, moved: Vec3) -> Option<Vec3> {
    let v = view - place + Vec3::new(0.0, 0.0, lift) + moved;
    v.is_finite().then_some(v)
}

/// The view's place in a vehicle, from the character's own (world axes): behind the vehicle's
/// place (`vehicle`, from the character's) by the heading `heading` and above it. No pivot and
/// no side: the heights are from the vehicle's own place.
pub fn anchor_vehicle(vehicle: Vec3, heading: f32, distance: f32, height: f32) -> Vec3 {
    vehicle
        + anchor(
            heading,
            0.0,
            Shape {
                distance,
                height,
                side: 0.0,
            },
        )
}

/// The anchor between its place on foot and its place in a vehicle: getting in or out it goes from
/// where it was to where it belongs now in [`GLIDE_S`], slowly at both ends. Only the place: the
/// way the view looks is the head's, and is never eased.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: Vec3,
    last: Option<(bool, Vec3)>,
    t: f32,
}

impl Glide {
    pub const NEW: Glide = Glide {
        from: Vec3::new(0.0, 0.0, 0.0),
        last: None,
        t: GLIDE_S,
    };

    /// Whether the anchor is on its way from one place to the other.
    #[cfg(test)]
    pub fn going(&self) -> bool {
        self.t < GLIDE_S
    }

    /// One call, `dt` seconds after the last: the anchor belongs at `goal` now (from the
    /// character's place, world axes), `seated` in a vehicle or not. Where it is.
    pub fn step(&mut self, seated: bool, goal: Vec3, dt: f32) -> Vec3 {
        if !goal.is_finite() {
            return goal;
        }
        match self.last {
            Some((was, at)) if was != seated => {
                if (goal - at).length() < GLIDE_CUT_M {
                    self.from = at;
                    self.t = 0.0;
                } else {
                    self.t = GLIDE_S;
                }
            }
            Some(_) => {}
            None => self.t = GLIDE_S,
        }
        if dt.is_finite() && dt > 0.0 {
            self.t = (self.t + dt).min(GLIDE_S);
        }
        let x = (self.t / GLIDE_S).clamp(0.0, 1.0);
        let now = if x >= 1.0 {
            goal
        } else {
            self.from + (goal - self.from) * (x * x * (3.0 - 2.0 * x))
        };
        self.last = Some((seated, now));
        now
    }
}

/// The height the anchor takes from the character, eased: the character goes up and down stairs
/// and jumps in the view, and the view comes after it.
#[derive(Clone, Copy, Debug)]
pub struct Height {
    z: Option<f32>,
}

impl Height {
    pub const NEW: Height = Height { z: None };

    /// One call with the character at the height `z`, `dt` seconds after the last: how far over
    /// (or under) the character's own height the anchor's is.
    pub fn step(&mut self, z: f32, dt: f32) -> f32 {
        if !z.is_finite() {
            return 0.0;
        }
        let was = match self.z {
            Some(w) if (w - z).abs() < HEIGHT_CUT_M => w,
            _ => z,
        };
        let ease = if dt.is_finite() && dt > 0.0 {
            1.0 - libm::expf(-dt / HEIGHT_TAU_S)
        } else {
            0.0
        };
        let now = (was + (z - was) * ease).clamp(z - HEIGHT_MOST_M, z + HEIGHT_MOST_M);
        self.z = Some(now);
        now - z
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape {
        distance: 2.5,
        height: 0.35,
        side: 0.30,
    };

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    /// The arm on foot, as lib.rs makes it.
    fn arm(
        place: Vec3,
        heading: f32,
        pivot: f32,
        shape: Shape,
        lift: f32,
        moved: Vec3,
    ) -> Option<Vec3> {
        arm_to(anchor(heading, pivot, shape), place, lift, moved)
    }

    #[test]
    fn the_menu_says_what_the_view_from_behind_needs() {
        // First person, or all it needs is on: nothing to say.
        assert_eq!(menu_notice(false, false, false), None);
        assert_eq!(menu_notice(true, true, true), None);
        // Else the setting to turn on is named.
        assert!(menu_notice(true, true, false)
            .unwrap()
            .contains("head_position"));
        assert!(menu_notice(true, false, true)
            .unwrap()
            .contains("camera_lead"));
        assert!(menu_notice(true, false, false)
            .unwrap()
            .contains("head_position"));
    }

    #[test]
    fn the_words_of_the_files() {
        assert_eq!(parse("first"), Some(false));
        assert_eq!(parse(" \"Third\" "), Some(true));
        assert_eq!(parse("TERCERA"), Some(true));
        assert_eq!(parse("second"), None);
        assert_eq!(parse(""), None);
        for third in [false, true] {
            assert_eq!(parse(word(third)), Some(third));
        }
    }

    #[test]
    fn a_check_that_fails_for_a_moment_does_not_change_the_view() {
        let mut since = 0;
        assert!(held(true, &mut since, 1_000_000));
        // It fails: still behind the character, for a while.
        assert!(held(false, &mut since, 1_100_000));
        assert!(held(false, &mut since, 1_100_000 + HOLD_US - 1));
        // It passes again: nothing happened, and the next failure starts anew.
        assert!(held(true, &mut since, 2_000_000));
        assert_eq!(since, 0);
        assert!(held(false, &mut since, 9_000_000));
        // It goes on failing: first person.
        assert!(!held(false, &mut since, 9_000_000 + HOLD_US));
        assert!(!held(false, &mut since, 20_000_000));
        assert!(held(true, &mut since, 20_000_001));
    }

    #[test]
    fn the_defaults_are_within_their_ranges() {
        for (least, most, def) in [DISTANCE, HEIGHT, SIDE, VEH_DISTANCE, VEH_HEIGHT] {
            assert!(least < most && (least..=most).contains(&def));
        }
    }

    #[test]
    fn the_longest_arm_of_the_settings_goes_on_the_picture() {
        // Behind a vehicle at the settings' most, the driver at the far end of it, the headset
        // moved and the height behind: still an arm viewport.rs puts on a frame.
        let most = libm::sqrtf(VEH_DISTANCE.1 * VEH_DISTANCE.1 + VEH_HEIGHT.1 * VEH_HEIGHT.1)
            + VEHICLE_MOST_M
            + MOVED_MOST_M
            + HEIGHT_MOST_M
            + 1.0;
        assert!(most <= crate::viewport::ARM_MOST_M, "{most}");
        // And on foot.
        let foot = DISTANCE.1 + HEIGHT.1 + SIDE.1 + MOVED_MOST_M + HEIGHT_MOST_M + 1.0;
        assert!(foot <= crate::viewport::ARM_MOST_M);
    }

    #[test]
    fn on_foot_and_in_a_vehicle_are_chosen_each_on_its_own() {
        // (camera, veh_camera, on foot) -> from behind.
        assert!(wanted(true, false, true) && !wanted(true, false, false));
        assert!(!wanted(false, true, true) && wanted(false, true, false));
        assert!(wanted(true, true, true) && wanted(true, true, false));
        assert!(!wanted(false, false, true) && !wanted(false, false, false));
    }

    #[test]
    fn the_view_is_behind_and_above_the_vehicle() {
        // The driver sits 0.4 m to the left of the vehicle's place and 0.3 m over it; heading 0.
        let vehicle = Vec3::new(0.4, 0.0, -0.3);
        let a = anchor_vehicle(vehicle, 0.0, 5.0, 1.2);
        assert!(near(a, Vec3::new(0.4, -5.0, 0.9)));
        // The vehicle turned a quarter to the left: behind it is +X.
        let a = anchor_vehicle(vehicle, core::f32::consts::FRAC_PI_2, 5.0, 1.2);
        assert!(near(a, Vec3::new(5.4, 0.0, 0.9)));
        // The arm from a camera over the driver's middle to there, the headset's movement on top.
        let place = Vec3::new(0.0, 0.0, 0.58);
        let v = arm_to(a, place, 0.1, Vec3::new(0.0, 0.2, 0.0)).unwrap();
        assert!(near(v, Vec3::new(5.4, 0.2, 0.42)));
        assert!(arm_to(a, place, f32::NAN, Vec3::new(0.0, 0.0, 0.0)).is_none());
    }

    #[test]
    fn getting_in_the_anchor_goes_over_and_does_not_jump() {
        let foot = Vec3::new(0.3, -2.5, 1.0);
        let seat = Vec3::new(0.4, -5.0, 0.9);
        let mut g = Glide::NEW;
        // The first call: where it belongs, at once (nothing to come from).
        assert!(near(g.step(false, foot, 0.016), foot));
        assert!(!g.going());
        assert!(near(g.step(false, foot, 0.016), foot));
        // Seated: it starts from where it was and gets there, never further in a call than the
        // whole way would be in a tenth of the time.
        let mut last = foot;
        let mut calls = 0;
        loop {
            let now = g.step(true, seat, 0.016);
            assert!((now - last).length() < (seat - foot).length() * 0.04);
            last = now;
            calls += 1;
            if !g.going() {
                break;
            }
            assert!(calls < 200);
        }
        assert!(near(last, seat));
        assert!((calls as f32 * 0.016 - GLIDE_S).abs() < 0.02);
        // Then it is where it belongs, wherever that goes (the vehicle turns): no easing.
        let turned = Vec3::new(5.4, 0.0, 0.9);
        assert!(near(g.step(true, turned, 0.016), turned));
        // Out again half way through getting in: from where it is, not from either end.
        let mut g = Glide::NEW;
        g.step(false, foot, 0.016);
        let mut mid = foot;
        for _ in 0..25 {
            mid = g.step(true, seat, 0.016);
        }
        let back = g.step(false, foot, 0.016);
        assert!((back - mid).length() < 0.05);
        // Taken somewhere else in the change: no way across the map.
        let mut g = Glide::NEW;
        g.step(false, foot, 0.016);
        let far = Vec3::new(900.0, 0.0, 0.0);
        assert!(near(g.step(true, far, 0.016), far));
        // A place that does not read is given back as it is (no arm then), and nothing is kept.
        assert!(!g
            .step(true, Vec3::new(f32::NAN, 0.0, 0.0), 0.016)
            .is_finite());
        assert!(near(g.step(true, far, 0.016), far));
    }

    #[test]
    fn the_view_is_behind_above_and_to_the_right() {
        // Heading 0: ahead is +Y, right is +X.
        let a = anchor(0.0, 0.66, SHAPE);
        assert!(near(a, Vec3::new(0.30, -2.5, 1.01)));
        // Turned a quarter to the left: ahead is -X, right is +Y.
        let a = anchor(core::f32::consts::FRAC_PI_2, 0.66, SHAPE);
        assert!(near(a, Vec3::new(2.5, 0.30, 1.01)));
        // To the left of the character with a side under 0.
        let left = Shape {
            side: -0.4,
            ..SHAPE
        };
        assert!(near(anchor(0.0, 0.66, left), Vec3::new(-0.4, -2.5, 1.01)));
    }

    #[test]
    fn the_arm_goes_from_the_camera_to_the_view() {
        // The camera at the pivot of a character that stands: only the setting's part is left.
        let place = Vec3::new(0.0, 0.0, 0.66);
        let zero = Vec3::new(0.0, 0.0, 0.0);
        let v = arm(place, 0.0, 0.66, SHAPE, 0.0, zero).unwrap();
        assert!(near(v, Vec3::new(0.30, -2.5, 0.35)));
        // A character lying down has the camera to a side of it: the view stays over its middle.
        let lying = Vec3::new(0.66, 0.0, 0.0);
        let v = arm(lying, 0.0, 0.66, SHAPE, 0.0, zero).unwrap();
        assert!(near(lying + v, anchor(0.0, 0.66, SHAPE)));
        // The headset's movement and the eased height go on top, one to one.
        let v = arm(place, 0.0, 0.66, SHAPE, -0.2, Vec3::new(0.1, 0.2, 0.3)).unwrap();
        assert!(near(v, Vec3::new(0.40, -2.3, 0.45)));
        // A number that does not read: no arm.
        assert!(arm(place, f32::NAN, 0.66, SHAPE, 0.0, zero).is_none());
        assert!(arm(place, 0.0, 0.66, SHAPE, f32::INFINITY, zero).is_none());
    }

    #[test]
    fn the_arm_stays_level_and_as_long_round_the_character() {
        // (The head's turn is not asked for: only the heading of the view without it.)
        let place = Vec3::new(0.0, 0.0, 0.66);
        let zero = Vec3::new(0.0, 0.0, 0.0);
        let a = arm(place, 1.0, 0.66, SHAPE, 0.0, zero).unwrap();
        // Its height does not change with the heading.
        let c = arm(place, 2.5, 0.66, SHAPE, 0.0, zero).unwrap();
        assert!((a.z - c.z).abs() < 1e-6);
        // And it is as long, flat, as the settings say.
        let flat = libm::sqrtf(c.x * c.x + c.y * c.y);
        assert!((flat - libm::sqrtf(2.5 * 2.5 + 0.3 * 0.3)).abs() < 1e-4);
    }

    #[test]
    fn the_headset_moves_the_view_only_so_far() {
        let v = Vec3::new(0.3, -0.2, 0.1);
        assert_eq!(moved(v), v);
        let far = moved(Vec3::new(3.0, 0.0, 4.0));
        assert!((far.length() - MOVED_MOST_M).abs() < 1e-4);
        assert!(near(far, Vec3::new(0.9, 0.0, 1.2)));
        assert_eq!(moved(Vec3::new(f32::NAN, 0.0, 0.0)).length(), 0.0);
    }

    #[test]
    fn the_height_comes_after_the_character() {
        let mut h = Height::NEW;
        // The first call: where the character is.
        assert_eq!(h.step(10.0, 0.0), 0.0);
        // A step up: the anchor is still below, and comes up with time.
        let lift = h.step(10.5, 0.016);
        assert!(lift < -0.4 && lift > -0.5);
        let mut last = lift;
        for _ in 0..200 {
            let l = h.step(10.5, 0.016);
            assert!(l >= last - 1e-6 && l <= 1e-6);
            last = l;
        }
        assert!(last.abs() < 0.001);
        // Never further than a metre from the character (a long fall).
        assert!((h.step(8.0, 0.001) - HEIGHT_MOST_M).abs() < 1e-4);
        // Taken somewhere else: no easing across the map.
        assert_eq!(h.step(500.0, 0.016), 0.0);
        // A height that does not read changes nothing.
        assert_eq!(h.step(f32::NAN, 0.016), 0.0);
        assert_eq!(h.step(500.0, 0.016), 0.0);
    }
}
