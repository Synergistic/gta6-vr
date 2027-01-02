//! (`safe_view`) At a safe, or whatever else the character kneels down to by itself: the eyes are held still
//! before its hands while it is at work there.
//!
//! Run 65, a shop robbed: "safe code entering was awkward", "the view was off at the safe". The log has no word
//! for a safe. What it has is the character going down on its own, its weapon put away by the game, three times
//! (5.7, 6.4 and about 5 s), its head bone at 0.15 m over its place and once at -0.23, with the direction pad
//! and A or X used meanwhile. The posture it was in, by the game's own word, was not the crouched one: an
//! animation took it down. The view then was over the place where the character stands, a second late in height, and
//! the last time its heading was 45 degrees beside the way the character faced.
//!
//! So that is the sign ([`Kneel`]); it may be another thing that is knelt to (the log tells which tasks,
//! scripts and things there were, toolwatch.rs). Meanwhile, with the setting on:
//! * The arms are the game's (control.rs), and both sticks and the interface's whole picture (minigame.rs).
//! * Once the body is at rest the eyes go, once, to a place near its own head, in a line with the hands and a
//!   little over them ([`place`]), and the view's heading is turned to them once. Then both stand still; the head's
//!   own movement is on top, as at a car's lock (tool.rs, whose way there and back this uses: doorway.rs `Glide`).
//! * It is over as the character gets up, walks or takes something in its hand.
//!
//! Run 66, a safe with a keypad: "the hand lines up really really nicely", "maybe move the camera a touch closer and
//! over to the right". The character goes down the same way each time ([`OWN_EYES`]), put there by the game, so the
//! keypad is at one place from its own ([`PAD`]), measured in three recordings of the depth, to a few millimetres the
//! same. Gone down like that the eyes go straight before the keypad; any other way, before the hands as before. (The
//! game's own close-up, a field of view of 18 degrees, was no help: from where it was told to be it looked 0.3 m under
//! the keypad and as far to the left of it.)

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, Ordering};

use viper_rt::math::{wrap_angle, Vec3};

use crate::doorway;

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The head bone (m over the character's place): down under the first, up again over the second. (Standing 0.45
/// to 0.66; 0.15 and less at the safe.)
const LOW_M: f32 = 0.28;
const HIGH_M: f32 = 0.40;
/// Down for so long (us) without the game's crouch: it kneels. (The crouch's own word came up to 0.13 s after the
/// head was down.) And up, or something in the way, for so long: over.
const LOW_US: u64 = 450_000;
const OVER_US: u64 = 250_000;
/// So long (us) after a fall, or out of a vehicle, it gets up and does not kneel.
pub const AFTER_FALL_US: u64 = 3_000_000;
/// It stands: no faster than this (m/s). Further than this (m) from where it knelt down it is over.
const STANDS_MPS: f32 = 0.3;
const LEFT_M: f32 = 0.6;
/// At rest: head and hands within this (m) for this long (us), looked for no longer than the third.
const REST_M: f32 = 0.03;
const REST_US: u64 = 250_000;
const WAIT_US: u64 = 1_500_000;
/// The eyes (m) this far before the hands on the level, and this far over them; and no further than the last from
/// the character's own. (Guesses: none of it was tried.)
const BEFORE_M: [f32; 2] = [0.40, 0.55];
const OVER_M: [f32; 2] = [0.05, 0.25];
const OWN_M: f32 = 0.35;
/// From the character's place (right, ahead, up; m): its own eyes as it is down at a safe with a keypad, and the keypad's
/// middle. (Run 66. The eyes as logged, twice the same. The keypad by the depth of the pictures, from where the eyes
/// were held: 0.30 to the right, 0.50 ahead, 0.02 up.)
const OWN_EYES: Vec3 = Vec3::new(-0.22, 0.26, 0.15);
const PAD: Vec3 = Vec3::new(0.11, 0.48, -0.04);
/// Its eyes this near to those (m): it went down that way.
const SAME_M: f32 = 0.12;
/// The eyes this far before the keypad (m; they were at 0.50), and this far over it. (Level with it the game's own hand,
/// which reaches in from under the eyes, would hide half of it; from there a tenth. Both by the same pictures.)
const PAD_BEFORE_M: f32 = 0.38;
const PAD_OVER_M: f32 = 0.07;
/// Hands nearer than this to the eyes (m, on the level) give no heading: the body's.
const FACE_M: f32 = 0.15;
/// Hands further than this from the eyes (m) are no reading.
const HANDS_FAR_M: f32 = 1.2;
/// The heading's turn: a quarter turn takes this long (s).
const TURN_S: f32 = 1.2;

/// What one hook call sees (places in the world).
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// On foot, nothing in the hands and nothing else of the player's going on.
    pub may: bool,
    /// The view can be held (the setting, and doorway.rs `Glide` may).
    pub set: bool,
    /// The head bone's height over the character's place (m).
    pub head: Option<f32>,
    /// The posture it is in, by the game's own word (1: crouched; `None`: not read).
    pub posture: Option<u32>,
    pub speed: f32,
    pub root: Vec3,
    pub body: f32,
    /// Its own eyes, and its hands while they are the game's.
    pub eyes: Vec3,
    pub hands: [Option<Vec3>; 2],
    /// Where the view looks without the head's turn (rad), for the log.
    pub view: f32,
}

/// Where the eyes are held, the hands then, the heading to them, and the keypad if its place is known.
#[derive(Clone, Copy, Debug)]
struct Spot {
    eye: Vec3,
    hands: Option<Vec3>,
    face: f32,
    pad: Option<Vec3>,
}

fn way(h: f32) -> Vec3 {
    Vec3::new(-libm::sinf(h), libm::cosf(h), 0.0)
}

/// A place in the world from the character's own: right, ahead, up; and back.
fn from_it(s: &Seen, p: Vec3) -> Vec3 {
    let (d, to) = (p - s.root, way(s.body));
    Vec3::new(d.x * to.y - d.y * to.x, d.x * to.x + d.y * to.y, d.z)
}

fn by_it(s: &Seen, v: Vec3) -> Vec3 {
    let to = way(s.body);
    s.root + Vec3::new(to.y, -to.x, 0.0) * v.x + to * v.y + Vec3::new(0.0, 0.0, v.z)
}

fn middle(s: &Seen) -> Option<Vec3> {
    let near = |h: &Vec3| h.is_finite() && (*h - s.eyes).length() < HANDS_FAR_M;
    match s.hands.map(|h| h.filter(near)) {
        [Some(a), Some(b)] => Some((a + b) * 0.5),
        [a, b] => a.or(b),
    }
}

/// The eyes' place for it. `None`: nothing sane to go to.
fn place(s: &Seen) -> Option<Spot> {
    at_pad(s).or_else(|| by_hands(s))
}

/// Straight before the keypad and a little over it, if the character went down as at a safe that has one. The view looks
/// the way the character faces, as it did by the hands there.
fn at_pad(s: &Seen) -> Option<Spot> {
    let same = (from_it(s, s.eyes) - OWN_EYES).length() < SAME_M;
    let eye = by_it(s, PAD + Vec3::new(0.0, -PAD_BEFORE_M, PAD_OVER_M));
    (same && eye.is_finite()).then(|| Spot {
        eye,
        hands: middle(s),
        face: s.body,
        pad: Some(by_it(s, PAD)),
    })
}

fn by_hands(s: &Seen) -> Option<Spot> {
    let own = Spot {
        eye: s.eyes,
        hands: None,
        face: s.body,
        pad: None,
    };
    let spot = match middle(s) {
        // (Behind the character they are not at work.)
        Some(m) if (m - s.root).dot(way(s.body)) > 0.0 => {
            let d = m - s.eyes;
            let far = libm::hypotf(d.x, d.y);
            let face = if far > FACE_M {
                libm::atan2f(-d.x, d.y)
            } else {
                s.body
            };
            let mut eye = m - way(face) * far.clamp(BEFORE_M[0], BEFORE_M[1]);
            eye.z = m.z + (-d.z).clamp(OVER_M[0], OVER_M[1]);
            let by = eye - s.eyes;
            let l = by.length();
            if l > OWN_M {
                eye = s.eyes + by * (OWN_M / l);
            }
            Spot {
                eye,
                hands: Some(m),
                face,
                pad: None,
            }
        }
        _ => own,
    };
    (spot.eye.is_finite() && spot.face.is_finite()).then_some(spot)
}

#[derive(Clone, Copy, Debug)]
pub struct Kneel {
    /// The head is down since; it kneels since; it is up, or something is in the way, since (us; 0: not).
    low_us: u64,
    since_us: u64,
    over_us: u64,
    from: Vec3,
    /// Head and hands at rest since when, and where.
    rest: (Vec3, Vec3, u64),
    spot: Option<Spot>,
    heading: Option<f32>,
    turn: doorway::FaceTurn,
    /// For the log: the lowest and the last head, and what there is to tell.
    lowest: f32,
    news: Option<News>,
}

#[derive(Clone, Copy, Debug)]
enum News {
    Kneels(Seen, Option<Spot>),
    Over(u64, f32, bool),
}

impl Kneel {
    pub const NEW: Kneel = Kneel {
        low_us: 0,
        since_us: 0,
        over_us: 0,
        from: Vec3::new(0.0, 0.0, 0.0),
        rest: (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), 0),
        spot: None,
        heading: None,
        turn: doorway::FaceTurn::NEW,
        lowest: 0.0,
        news: None,
    };

    /// It kneels, whatever the setting.
    pub fn kneels(&self) -> bool {
        self.since_us != 0
    }

    /// The arms, the sticks and the buttons are the game's for it.
    pub fn on(&self) -> bool {
        self.kneels() && on()
    }

    /// The eyes' place (world), without the headset's movement.
    pub fn eye(&self) -> Option<Vec3> {
        self.spot.map(|s| s.eye)
    }

    pub fn step(&mut self, s: &Seen, now_us: u64) {
        let now = now_us.max(1);
        let head = s.head.filter(|z| z.is_finite());
        let may = s.may && s.posture.is_some_and(|p| p != 1) && s.root.is_finite();
        if self.since_us == 0 {
            let down = may && head.is_some_and(|z| z < LOW_M) && s.speed < STANDS_MPS;
            if !down {
                self.low_us = 0;
            } else if self.low_us == 0 {
                self.low_us = now;
            } else if now_us.saturating_sub(self.low_us) >= LOW_US {
                *self = Kneel {
                    since_us: now,
                    from: s.root,
                    lowest: head.unwrap_or(0.0),
                    news: self.news,
                    ..Kneel::NEW
                };
            }
            return;
        }
        if let Some(z) = head {
            self.lowest = self.lowest.min(z);
        }
        let up = head.is_none_or(|z| z > HIGH_M);
        let gone = (s.root - self.from).length() > LEFT_M;
        if !may || up || gone {
            if self.over_us == 0 {
                self.over_us = now;
            }
            if gone || now_us.saturating_sub(self.over_us) >= OVER_US {
                let long = now_us.saturating_sub(self.since_us);
                let over = News::Over(long, self.lowest, self.spot.is_some());
                *self = Kneel {
                    news: Some(over),
                    ..Kneel::NEW
                };
            }
            return;
        }
        self.over_us = 0;
        if self.spot.is_some() || self.rest.2 == u64::MAX {
            return;
        }
        // (The hands are the game's some tenths of a second after it is told: their way over.)
        let hands = middle(s);
        let at = hands.unwrap_or(s.eyes);
        let moved = (s.eyes - self.rest.0)
            .length()
            .max((at - self.rest.1).length());
        if self.rest.2 == 0 || moved.is_nan() || moved > REST_M {
            self.rest = (s.eyes, at, now);
        }
        let rests = now_us.saturating_sub(self.rest.2) >= REST_US && (hands.is_some() || !s.set);
        if rests || now_us.saturating_sub(self.since_us) >= WAIT_US {
            let spot = place(s);
            self.spot = spot.filter(|_| s.set);
            // (Looked at once.)
            self.rest.2 = u64::MAX;
            self.news = Some(News::Kneels(*s, spot));
        }
    }

    /// One call after [`Kneel::step`]: the heading the view is to have, `now` the one it would have by itself
    /// (the head's own turn in neither): turned to the hands once, and kept.
    pub fn heading(&mut self, now: f32, dt_s: f32) -> Option<f32> {
        let spot = self.spot?;
        let h = match self.heading {
            Some(h) => h,
            None if now.is_finite() => {
                self.turn.begin(wrap_angle(spot.face - now), TURN_S);
                now
            }
            None => return None,
        };
        let h = wrap_angle(h + self.turn.step(dt_s));
        self.heading = Some(h);
        Some(h)
    }

    /// For the log: what there is to tell.
    pub fn line(&mut self) -> Option<String> {
        Some(match self.news.take()? {
            News::Kneels(s, spot) => {
                let deg = |h: f32| wrap_angle(h - s.body).to_degrees();
                let from = |p: Vec3| {
                    let v = from_it(&s, p);
                    format!("({:.2}, {:.2}, {:.2})", v.x, v.y, v.z)
                };
                format!(
                    "vr safe: the character went down by itself (head bone at {:.2}, the game's posture {:?}): from its place (right, ahead, up, m) its eyes are at {}, its hands at {}; the view's heading is {:.0} deg to the left of the way it faces; {}",
                    s.head.unwrap_or(f32::NAN),
                    s.posture,
                    from(s.eyes),
                    middle(&s).map_or(String::from("(not read)"), from),
                    deg(s.view),
                    match spot {
                        Some(to) if s.set => format!(
                            "safe_view: the eyes are held at {}, the heading goes to {:.0} deg, once{}",
                            from(to.eye),
                            deg(to.face),
                            match (to.pad, to.hands) {
                                (Some(pad), _) => format!(
                                    " (it went down as at a safe with a keypad: straight before that, {:.0} cm from its middle at {})",
                                    (pad - to.eye).length() * 100.0,
                                    from(pad)
                                ),
                                (None, Some(_)) => String::from(" (by the hands: it went down another way than at the keypad)"),
                                (None, None) => String::from(" (by the head alone)"),
                            }
                        ),
                        Some(to) => format!("safe_view is off; its place would be {}", from(to.eye)),
                        None => String::from("no place for the eyes was found"),
                    }
                )
            }
            News::Over(us, lowest, held) => format!(
                "vr safe: over after {:.1} s, the head bone down to {lowest:.2}; the eyes were {}",
                us as f32 * 1e-6,
                if held { "held" } else { "not held" }
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::FRAC_PI_2;

    const DT: u64 = 25_000;
    const ROOT: Vec3 = Vec3::new(10.0, 20.0, 5.0);

    /// The character at `ROOT` that faces `body`, knelt, its hands this far ahead, to the right and up.
    fn knelt(body: f32, hands: Vec3) -> Seen {
        let to = way(body);
        let right = Vec3::new(to.y, -to.x, 0.0);
        let at = |v: Vec3| ROOT + right * v.x + to * v.y + Vec3::new(0.0, 0.0, v.z);
        Seen {
            may: true,
            set: true,
            head: Some(0.15),
            posture: Some(0),
            speed: 0.0,
            root: ROOT,
            body,
            eyes: at(Vec3::new(0.0, 0.25, 0.20)),
            hands: [-0.1, 0.1].map(|x| Some(at(hands + Vec3::new(x, 0.0, 0.0)))),
            view: body + 0.8,
        }
    }

    fn run(k: &mut Kneel, s: &Seen, now: &mut u64, ms: u64) {
        for _ in 0..ms * 1000 / DT {
            *now += DT;
            k.step(s, *now);
        }
    }

    #[test]
    fn it_kneels_only_by_itself_and_stands_still() {
        let s = knelt(0.3, Vec3::new(0.0, 0.7, 0.0));
        let mut now = 1_000_000;
        // The game's own crouch, its word 0.15 s after the head is down; on the move; armed or in a menu;
        // the posture not read; standing.
        let nots = [
            Seen {
                posture: Some(1),
                ..s
            },
            Seen { speed: 1.2, ..s },
            Seen { may: false, ..s },
            Seen { posture: None, ..s },
            Seen {
                head: Some(0.55),
                ..s
            },
            Seen { head: None, ..s },
        ];
        for not in nots {
            let mut k = Kneel::NEW;
            run(&mut k, &s, &mut now, 150);
            run(&mut k, &not, &mut now, 3000);
            assert!(!k.kneels() && k.line().is_none(), "{not:?}");
        }
        let mut k = Kneel::NEW;
        run(&mut k, &s, &mut now, 1200);
        assert!(k.kneels() && k.eye().is_some());
        assert!(k.line().unwrap().contains("the eyes are held"));
        // A moment's odd reading is nothing; up again it is over, told once.
        run(&mut k, &nots[5], &mut now, 100);
        run(&mut k, &s, &mut now, 200);
        assert!(k.kneels());
        run(&mut k, &nots[4], &mut now, 400);
        assert!(!k.kneels() && k.eye().is_none());
        assert!(k.line().unwrap().contains("over after") && k.line().is_none());
    }

    #[test]
    fn the_eyes_are_before_the_hands_near_the_head_and_stay() {
        for body in [0.0, 0.3, FRAC_PI_2, -2.5] {
            // At arm's length; too near; to the right; low in the safe.
            for (hands, off) in [
                (Vec3::new(0.0, 0.75, 0.05), 0.0),
                (Vec3::new(0.0, 0.40, 0.05), 0.0),
                (Vec3::new(0.25, 0.65, 0.05), -0.56),
                (Vec3::new(0.0, 0.70, -0.35), 0.0),
            ] {
                let s = knelt(body, hands);
                let m = middle(&s).unwrap();
                let to = place(&s).unwrap();
                let d = m - to.eye;
                assert!((to.eye - s.eyes).length() < OWN_M + 1e-4, "{to:?}");
                assert!(libm::hypotf(d.x, d.y) > 0.38, "{to:?}");
                assert!(d.z < -0.04, "{to:?}");
                assert!((wrap_angle(to.face - body) - off).abs() < 0.02, "{to:?}");
                // The body breathes and the hands turn the dial: nothing of it moves the view.
                let (mut k, mut now) = (Kneel::NEW, 1_000_000);
                run(&mut k, &s, &mut now, 1200);
                let eye = k.eye().unwrap();
                let other = knelt(body, hands + Vec3::new(0.05, 0.1, 0.1));
                run(&mut k, &other, &mut now, 3000);
                assert_eq!(k.eye().map(|e| (e - eye).length()), Some(0.0));
            }
        }
    }

    /// Run 66, as logged: its eyes at (-0.22, 0.26, 0.15), its hands at (-0.18, 0.32, -0.36), the eyes held by those at
    /// (-0.19, -0.02, -0.06), and the keypad 0.30 to the right of there, 0.50 ahead and level with it.
    #[test]
    fn at_a_keypad_the_eyes_are_a_touch_nearer_and_it_is_in_the_middle() {
        for body in [0.0, 0.11, FRAC_PI_2, -2.5] {
            let hands = Vec3::new(-0.18, 0.32, -0.36);
            let mut s = knelt(body, hands);
            s.eyes = by_it(&s, OWN_EYES);
            assert!((from_it(&s, s.eyes) - OWN_EYES).length() < 1e-4);
            assert!((from_it(&s, middle(&s).unwrap()) - hands).length() < 1e-4);
            let was = from_it(&s, by_hands(&s).unwrap().eye);
            assert!(
                (was - Vec3::new(-0.19, -0.02, -0.06)).length() < 0.01,
                "{was:?}"
            );
            assert!((PAD - was - Vec3::new(0.30, 0.50, 0.02)).length() < 0.015);
            let to = place(&s).unwrap();
            let (eye, pad) = (from_it(&s, to.eye), from_it(&s, to.pad.unwrap()));
            assert!((pad - PAD).length() < 1e-4);
            // Straight ahead and a little down; 10 to 15 cm nearer, and not too near.
            let d = pad - eye;
            assert!(d.x.abs() < 1e-4 && to.face == body, "{d:?}");
            let down = libm::atan2f(-d.z, d.y).to_degrees();
            assert!(down > 5.0 && down < 15.0, "{down}");
            let nearer = (PAD - was).y - d.y;
            assert!((0.10..=0.15).contains(&nearer) && d.length() > 0.35);
            // Hands not read: the keypad is there all the same. And it is told.
            s.hands = [None; 2];
            assert!(place(&s).unwrap().pad.is_some());
            let (mut k, mut now) = (Kneel::NEW, 1_000_000);
            run(&mut k, &s, &mut now, 2500);
            let line = k.line().unwrap();
            assert!(line.contains("straight before that, 39 cm"), "{line}");
            assert!(k.eye().is_some_and(|e| (e - to.eye).length() < 1e-4));
            // Down another way, or lower by 0.2: by the hands as ever.
            s.eyes = by_it(&s, OWN_EYES - Vec3::new(0.0, 0.0, 0.2));
            assert!(place(&s).unwrap().pad.is_none());
        }
    }

    #[test]
    fn without_hands_it_is_the_head_and_off_it_is_only_told() {
        let s = Seen {
            hands: [None; 2],
            ..knelt(0.3, Vec3::new(0.0, 0.7, 0.0))
        };
        let (mut k, mut now) = (Kneel::NEW, 1_000_000);
        run(&mut k, &s, &mut now, 1500);
        assert!(k.kneels() && k.eye().is_none());
        run(&mut k, &s, &mut now, 1000);
        assert_eq!(k.eye().map(|e| (e - s.eyes).length()), Some(0.0));
        assert!(k.line().unwrap().contains("by the head alone"));
        let (off, mut k) = (Seen { set: false, ..s }, Kneel::NEW);
        run(&mut k, &off, &mut now, 3000);
        assert!(k.kneels() && k.eye().is_none() && k.heading(0.0, 0.03).is_none());
        assert!(k.line().unwrap().contains("safe_view is off"));
    }

    #[test]
    fn the_heading_turns_to_the_hands_once() {
        let s = knelt(0.3, Vec3::new(0.0, 0.7, 0.0));
        let (mut k, mut now) = (Kneel::NEW, 1_000_000);
        run(&mut k, &s, &mut now, 1200);
        let (mut h, mut most) = (s.view, 0.0f32);
        for _ in 0..80 {
            let to = k.heading(s.view, 0.025).unwrap();
            most = most.max(wrap_angle(to - h).abs() / 0.025);
            h = to;
        }
        assert!(wrap_angle(h - 0.3).abs() < 1e-3, "{h}");
        assert!(most < 2.5, "{most}");
    }
}
