//! Where the eyes look, for the box of `dlss_center` (`dlss_center_follow`).
//!
//! The headset thread (`xr.rs`) leaves here the newest direction of the gaze and the last head poses given to
//! the game; the upscaling hook (`center.rs`) takes the gaze as it is in the view being upscaled ([`look`]),
//! puts it on the picture ([`place`]) and moves the box ([`Follow`]).
//!
//! The gaze is the player's own: it stays in this module's memory, newest sample only, and is for this alone.
//! Nothing here may write it, or where the box went because of it, to the log, a dump or the shared memory.
//! (The one thing kept is how far it is off as a whole, once the player has asked for that: lineup.rs.)

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

use crate::math::rotate;

/// For the log's stats, counts alone: headset frames that asked for the gaze, those that got one, how old it
/// was at the time of the frame's display (microseconds, together), and pictures whose box moved by a step
/// or a jump.
pub(crate) static ASKED: AtomicU64 = AtomicU64::new(0);
pub(crate) static VALID: AtomicU64 = AtomicU64::new(0);
pub(crate) static TIMED: AtomicU64 = AtomicU64::new(0);
pub(crate) static OLD_US: AtomicU64 = AtomicU64::new(0);
pub(crate) static STEPS: AtomicU64 = AtomicU64::new(0);
pub(crate) static JUMPS: AtomicU64 = AtomicU64::new(0);
/// Pictures with the box that had a gaze on them, those of them with it more than 6 and more than 15 degrees
/// from straight ahead of the head (how many, never to which side), and those without, by reason (`Why`).
pub(crate) static LOOKED: AtomicU64 = AtomicU64::new(0);
pub(crate) static ASIDE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The same two, from where the gaze has been on average lately. Few here and many above: the gaze lies to one
/// side of the head's forward for good (how the headset sits, or what it calls forward); many in both: the eyes
/// do look about.
pub(crate) static ABOUT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
pub(crate) static NOT: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// Pictures made whole because there is no gaze (`dlss_center_lost`), and the changes to that and back.
pub(crate) static WHOLE: AtomicU64 = AtomicU64::new(0);
pub(crate) static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Why a picture has no gaze.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// The mod did not tell the camera it was drawn with, or told nonsense.
    NoCamera,
    /// The game's menu is open, or it is a cutscene.
    Away,
    /// The pose it was drawn with is not among those given to the game lately.
    NoPose,
    /// The headset gives none, or the last one is too old.
    TooOld,
    /// It is outside of the picture (the box still goes as near as it can), or behind.
    Off,
    /// The headset thread was writing one just then.
    Busy,
}

/// Counts a picture: how far its gaze is from straight ahead of the head and from its own average (degrees),
/// or why it has none.
pub(crate) fn count(look: Result<[f32; 2], Why>) {
    match look {
        Ok([ahead, usual]) => {
            LOOKED.fetch_add(1, Ordering::Relaxed);
            for (to, degrees) in [(&ASIDE, ahead), (&ABOUT, usual)] {
                for (n, least) in to.iter().zip([6.0, 15.0]) {
                    n.fetch_add(u64::from(degrees > least), Ordering::Relaxed);
                }
            }
        }
        Err(why) => {
            NOT[why as usize].fetch_add(1, Ordering::Relaxed);
        }
    }
}

// --- From the headset thread to the upscaling -------------------------------------------------------------

/// Head poses kept (about a second and a half of them).
const HEADS: usize = 128;
/// A gaze older than this is none.
const FRESH: Duration = Duration::from_millis(100);
/// Slower than this (degrees a second) the eye is not on its way from one thing to another: those movements
/// reach several hundred, and eyes that follow something stay well below.
const ON_ITS_WAY: f32 = 150.0;
/// The eye has just landed on something for this long after it was last on its way.
const LANDED: Duration = Duration::from_millis(200);
/// The part of each picture's gaze in the average (about ten seconds of pictures).
const USUAL: f32 = 1.0 / 300.0;

struct Seen {
    /// Sequence number and orientation of each pose given to the game.
    heads: [(u32, [f32; 4]); HEADS],
    /// Direction (the headset's local space), when it was read, and the time of the sample (ns).
    gaze: Option<([f32; 3], Instant, i64)>,
    settled: bool,
    /// When it was last on its way.
    left: Option<Instant>,
    /// Its average in the head's view, for `ABOUT` alone.
    usual: Option<[f32; 3]>,
}

const NOTHING: Seen = Seen {
    heads: [(0, [0.0; 4]); HEADS],
    gaze: None,
    settled: false,
    left: None,
    usual: None,
};

static SEEN: Mutex<Seen> = Mutex::new(NOTHING);

/// Neither side waits for the other: a turn missed is one picture without a new gaze.
fn with<T>(f: impl FnOnce(&mut Seen) -> T) -> Option<T> {
    match SEEN.try_lock() {
        Ok(mut s) => Some(f(&mut s)),
        Err(TryLockError::Poisoned(e)) => Some(f(&mut e.into_inner())),
        Err(TryLockError::WouldBlock) => None,
    }
}

impl Seen {
    fn head(&mut self, seq: u32, q: [f32; 4]) {
        self.heads[(seq >> 1) as usize % HEADS] = (seq, q);
    }

    /// `sample`: its own time (ns), which stays the same while the headset has no newer one.
    fn gaze(&mut self, dir: Option<[f32; 3]>, sample: i64, now: Instant) {
        let Some(dir) = dir else {
            (self.gaze, self.settled) = (None, false);
            return;
        };
        if let Some((_, read, _)) = self.gaze.as_mut().filter(|g| g.2 == sample) {
            *read = now;
            return;
        }
        self.settled = self.gaze.is_some_and(|(before, _, then)| {
            let seconds = (sample.saturating_sub(then) as f32 * 1e-9).clamp(0.002, 0.1);
            angle(before, dir) / seconds < ON_ITS_WAY
        });
        if !self.settled && self.gaze.is_some() {
            self.left = Some(now);
        }
        self.gaze = Some((dir, now, sample));
    }

    fn look(&mut self, seq: u32, now: Instant) -> Result<Look, Why> {
        let (at, q) = self.heads[(seq >> 1) as usize % HEADS];
        if seq == 0 || at != seq {
            return Err(Why::NoPose);
        }
        let (dir, _, _) = self
            .gaze
            .filter(|g| now.saturating_duration_since(g.1) <= FRESH)
            .ok_or(Why::TooOld)?;
        let dir = rotate([-q[0], -q[1], -q[2], q[3]], dir);
        let was = self.usual.unwrap_or(dir);
        self.usual = Some([0, 1, 2].map(|i| was[i] + (dir[i] - was[i]) * USUAL));
        let lately = |t: Instant| now.saturating_duration_since(t) < LANDED;
        Ok(Look {
            dir,
            settled: self.settled,
            landed: self.settled && self.left.is_some_and(lately),
            about: angle_of(dir, was),
        })
    }
}

/// The same where `b` is not of length 1.
fn angle_of(a: [f32; 3], b: [f32; 3]) -> f32 {
    let long = (0..3).map(|i| b[i] * b[i]).sum::<f32>().sqrt().max(1e-3);
    angle(a, b.map(|v| v / long))
}

fn angle(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dot: f32 = (0..3).map(|i| a[i] * b[i]).sum();
    dot.clamp(-1.0, 1.0).acos().to_degrees()
}

/// The gaze is read: for the box, and only while the picture can have one. The runtime is asked for it once, and
/// only if this is so then: eye tracking is not asked of a headset whose player does not use it.
pub(crate) fn wanted(c: &crate::config::Config) -> bool {
    c.dlss_center > 0.0 && c.dlss_center_follow == crate::config::CenterFollow::Eyes
}

/// The orientation of the pose given to the game as `seq`.
pub(crate) fn head(seq: u32, q: [f32; 4]) {
    with(|s| s.head(seq, q));
}

/// The newest gaze, a unit vector in the space of the head's poses. `None`: the headset has none now.
pub(crate) fn gaze(dir: Option<[f32; 3]>, sample: i64, now: Instant) {
    with(|s| s.gaze(dir, sample, now));
}

/// Nothing of before counts any more (the setting went off, the space was recentred). On the headset thread,
/// at most a few times a second: the other side holds the lock for no longer than a copy.
pub(crate) fn forget() {
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = NOTHING;
}

/// The gaze in a view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    /// Right, up, back, from the head of the view.
    pub dir: [f32; 3],
    /// It rests on something, or follows it: not on its way.
    pub settled: bool,
    /// It rests, and was on its way a moment ago: this is what the eyes went to.
    pub landed: bool,
    /// Degrees from its average.
    about: f32,
}

impl Look {
    /// The same with the player's own correction (`dlss_center_eyes_offset`, lineup.rs): degrees further right
    /// and up in the head's view, however the head is turned.
    pub(crate) fn lined_up(self, by: [f32; 2]) -> Look {
        Look {
            dir: crate::lineup::turned(self.dir, by),
            ..self
        }
    }

    /// Degrees from straight ahead of the head, and from its average (`count`).
    pub(crate) fn aside(&self) -> [f32; 2] {
        [angle(self.dir, [0.0, 0.0, -1.0]), self.about]
    }
}

/// The newest gaze as seen from the head that the picture was drawn with (pose `seq`).
pub(crate) fn look(seq: u32, now: Instant) -> Result<Look, Why> {
    with(|s| s.look(seq, now)).unwrap_or(Err(Why::Busy))
}

// --- On the picture -------------------------------------------------------------------------------------------

/// Where in the picture (0 to 1, down) the direction `dir` lies, in a view with half angles of these tangents
/// drawn off the middle by `shift` (`cam.rs`). May lie outside of it; `None`: behind, or no direction.
pub(crate) fn place(dir: [f32; 3], (th, tv): (f32, f32), shift: [f32; 2]) -> Option<[f32; 2]> {
    let ahead = -dir[2];
    if !(ahead > 0.05 && th > 0.0 && tv > 0.0) {
        return None;
    }
    let at = [
        0.5 + 0.5 * (dir[0] / ahead / th - shift[0]),
        0.5 - 0.5 * (dir[1] / ahead / tv - shift[1]),
    ];
    at.iter().all(|v| v.is_finite()).then_some(at)
}

// --- The box's own movement -----------------------------------------------------------------------------------

/// All in parts of half the box. The gaze may be this far from the box's middle before the box follows.
const REST: f32 = 0.25;
/// Then it goes on until the gaze is this close.
const DONE: f32 = 0.06;
/// The same two when the box only goes back to straight ahead.
const REST_AHEAD: f32 = 0.02;
const DONE_AHEAD: f32 = 0.001;
/// Further than this the box jumps: the eye went to something else.
const JUMP: f32 = 0.6;
/// The part of what is left that a step makes.
const STEP: f32 = 0.3;
/// Pictures with the gaze far away and not at rest after which the box jumps all the same.
const PATIENCE: u32 = 4;
/// The box stays where it is for this long without a gaze (a blink takes 0.1 to 0.3 s).
const HOLD: Duration = Duration::from_millis(400);

/// The middle of a box that follows something, in parts of the view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Follow {
    pub at: Option<[f32; 2]>,
    moving: bool,
    far: u32,
    seen: Option<Instant>,
}

impl Follow {
    pub(crate) const NEW: Follow = Follow {
        at: None,
        moving: false,
        far: 0,
        seen: None,
    };

    /// As `go`, for a gaze that is not said to have just landed.
    #[cfg(test)]
    pub(crate) fn step(
        &mut self,
        look: Option<([f32; 2], bool)>,
        ahead: [f32; 2],
        half: [f32; 2],
        most: [f32; 2],
        now: Instant,
    ) -> [f32; 2] {
        self.go(look, false, ahead, half, most, now)
    }

    /// The middle for this picture. `look`: where the gaze is, and whether it is at rest; `landed`: what the
    /// eyes have just gone to, where the box jumps as soon as it would move at all (`dlss_center_follow_fast`);
    /// `half`: half the box; `most`: the longest step (all in parts of the view, each way).
    pub(crate) fn go(
        &mut self,
        look: Option<([f32; 2], bool)>,
        landed: bool,
        ahead: [f32; 2],
        half: [f32; 2],
        most: [f32; 2],
        now: Instant,
    ) -> [f32; 2] {
        let inside =
            |p: [f32; 2]| [0, 1].map(|i| p[i].clamp(half[i].min(0.5), 1.0 - half[i].min(0.5)));
        let at = inside(self.at.unwrap_or(ahead));
        self.at = Some(at);
        let eyes = look.is_some();
        let (aim, settled) = match look {
            Some((p, settled)) => {
                self.seen = Some(now);
                (inside(p), settled)
            }
            None => {
                self.far = 0;
                if let Some(t) = self.seen {
                    if now.saturating_duration_since(t) < HOLD {
                        return at;
                    }
                    self.seen = None;
                }
                (inside(ahead), false)
            }
        };
        let (rest, done) = if eyes {
            (REST, DONE)
        } else {
            (REST_AHEAD, DONE_AHEAD)
        };
        let off = |at: [f32; 2]| {
            (0..2)
                .map(|i| ((aim[i] - at[i]) / half[i].max(1e-3)).abs())
                .fold(0.0, f32::max)
        };
        let gap = off(at);
        if eyes && landed && gap > REST {
            (self.far, self.moving) = (0, false);
            self.at = Some(aim);
            return aim;
        }
        if eyes && gap > JUMP {
            self.far += 1;
            if settled || self.far >= PATIENCE {
                (self.far, self.moving) = (0, false);
                self.at = Some(aim);
                return aim;
            }
            // (On its way: where it will stop is not known yet.)
            return at;
        }
        self.far = 0;
        let near = if self.moving { done } else { rest };
        if gap <= near {
            self.moving = false;
            return at;
        }
        self.moving = true;
        let to = [0, 1].map(|i| {
            let (left, most) = (aim[i] - at[i], most[i].abs());
            // (Not slower than a quarter of the longest step, so that it gets there.)
            let long = (left.abs() * STEP).clamp(most * 0.25, most).min(left.abs());
            at[i] + long.copysign(left)
        });
        self.at = Some(to);
        to
    }
}

// --- No gaze ------------------------------------------------------------------------------------------------

/// Without a gaze for this long the whole picture is got ready (a blink takes 0.1 to 0.3 s).
const LOST: Duration = Duration::from_millis(300);
/// Pictures in which the DLSS that is to be shown runs beside the one that is shown: it begins with nothing, and
/// that is not for the eyes to see (about a quarter of a second).
pub(crate) const WARM: u32 = 8;

/// Who makes a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shows {
    /// Shown is the game's own DLSS, for the whole picture; else the box over the edges.
    pub whole: bool,
    /// The other of the two runs too, unseen.
    pub other: bool,
}

/// The eyes are not being seen, as while another program has the headset's input (`dlss_center_lost`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Away {
    /// The last picture with a gaze. `None`: never one, as with a headset that does not see the eyes, where
    /// nothing is different for the lack of it.
    pub seen: Option<Instant>,
    pub whole: bool,
    /// Pictures that the other one has run unseen.
    pub warm: u32,
}

impl Away {
    pub(crate) const NEW: Away = Away {
        seen: None,
        whole: false,
        warm: 0,
    };

    /// For this picture. `may`: the whole picture may be made by one DLSS; `ready`: the box knows what it shows.
    pub(crate) fn step(&mut self, may: bool, ready: bool, now: Instant) -> Shows {
        if !may {
            (self.whole, self.warm) = (false, 0);
            return Shows {
                whole: false,
                other: false,
            };
        }
        let want = self
            .seen
            .is_some_and(|t| now.saturating_duration_since(t) >= LOST);
        let mut other = want != self.whole;
        if !other {
            self.warm = 0;
        } else if self.warm >= WARM && (want || ready) {
            (self.whole, self.warm, other) = (want, 0, false);
        } else {
            self.warm += 1;
        }
        Shows {
            whole: self.whole,
            other,
        }
    }
}

/// What to add to the motion inside the box (where a pixel was before, less where it is, in the game's
/// pixels) for a box that began at `before` and begins at `now`: inside it everything was further on by as
/// much as the box has moved.
pub(crate) fn carried(before: [u32; 2], now: [u32; 2]) -> [i32; 2] {
    [0, 1].map(|i| now[i] as i32 - before[i] as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{asked_shape, covers, cut_top, fov_tangents, from_yaw};

    const HALF: [f32; 2] = [0.25, 0.25];
    const MOST: [f32; 2] = [0.0125, 0.02];
    const AHEAD: [f32; 2] = [0.5, 0.45];

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The direction with these tangents to the right and up.
    fn towards(x: f32, y: f32) -> [f32; 3] {
        let n = (x * x + y * y + 1.0).sqrt();
        [x / n, y / n, -1.0 / n]
    }

    #[test]
    fn the_gaze_is_put_on_the_picture() {
        // The whole view, one without its top (`view_top`), an eye's own (`lens_view`), and wide in a turn.
        let (up, cut) = cut_top(1.24, 0.65).unwrap();
        for (shape, tv, shift) in [
            (1.24, 1.24, [0.0, 0.0]),
            (1.24, cut, [0.0, (up - 1.24) / (up + 1.24)]),
            (1.1, 1.1, [-0.21, 0.13]),
            (asked_shape(2.2), cut, [0.0, -0.21]),
        ] {
            let fov = 2.0 * f32::atan(tv).to_degrees();
            let half = fov_tangents(fov, shape, false, 1.0);
            // Its four edges are where the picture says they are.
            let [l, r, u, d] = covers(half, shift).map(f32::tan);
            for (x, y, want) in [
                (l, u, [0.0, 0.0]),
                (r, d, [1.0, 1.0]),
                ((l + r) * 0.5, u + (d - u) * 0.25, [0.5, 0.25]),
            ] {
                let got = place(towards(x, y), half, shift).unwrap();
                for i in 0..2 {
                    assert!((got[i] - want[i]).abs() < 1e-4, "{got:?} {want:?}");
                }
            }
            // Straight ahead is where `dlss_center` has always had it.
            let got = place([0.0, 0.0, -1.0], half, shift).unwrap();
            assert!((got[0] - (0.5 - 0.5 * shift[0])).abs() < 1e-6);
            assert!((got[1] - (0.5 + 0.5 * shift[1])).abs() < 1e-6);
            // Wider, the same gaze is nearer the middle.
            let wide = fov_tangents(fov, shape * 1.3, false, 1.0);
            let (a, b) = (
                place(towards(0.5, 0.0), half, [0.0; 2]).unwrap(),
                place(towards(0.5, 0.0), wide, [0.0; 2]).unwrap(),
            );
            assert!(a[0] > b[0] && b[0] > 0.5 && a[1] == b[1]);
        }
        assert!(place([0.0, 0.0, 1.0], (1.0, 1.0), [0.0; 2]).is_none());
        assert!(place([f32::NAN; 3], (1.0, 1.0), [0.0; 2]).is_none());
        assert!(place([0.0, 0.0, -1.0], (0.0, 1.0), [0.0; 2]).is_none());
    }

    #[test]
    fn the_gaze_is_seen_from_the_head_of_the_picture() {
        let t = Instant::now();
        let mut s = NOTHING;
        // The head of picture 8 is turned 20 degrees to the left, and that of 10 looks ahead.
        s.head(8, from_yaw(20f32.to_radians()));
        s.head(10, from_yaw(0.0));
        assert!(s.look(8, t).is_err());
        s.gaze(Some([0.0, 0.0, -1.0]), 1, t);
        let near = |a: [f32; 3], b: [f32; 3]| angle(a, b) < 0.05;
        assert!(near(s.look(10, t).unwrap().dir, [0.0, 0.0, -1.0]));
        // What is straight ahead in the room is to the right of a head turned left.
        let x = 20f32.to_radians().tan();
        assert!(near(s.look(8, t).unwrap().dir, towards(x, 0.0)));
        // A pose not known (or written over since), and a gaze that is too old.
        assert!(s.look(12, t).is_err() && s.look(0, t).is_err());
        assert!(s.look(8 + 2 * HEADS as u32, t).is_err());
        assert!(s.look(8, t + ms(99)).is_ok() && s.look(8, t + ms(101)).is_err());
        s.gaze(None, 2, t);
        assert!(s.look(8, t).is_err());
    }

    /// (The maths of it: lineup.rs.)
    #[test]
    fn a_gaze_lined_up_puts_the_box_where_the_eyes_look() {
        let t = Instant::now();
        let mut s = NOTHING;
        // The eyes look straight ahead of a head turned to the left; the headset says 10 degrees right of it.
        s.head(8, from_yaw(20f32.to_radians()));
        s.gaze(
            Some(rotate(from_yaw(10f32.to_radians()), [0.0, 0.0, -1.0])),
            1,
            t,
        );
        let said = s.look(8, t).unwrap();
        let on = |l: &Look| place(l.dir, (1.24, 1.0), [0.0; 2]).unwrap();
        assert!(on(&said)[0] > 0.56 && said.aside()[0] > 9.9);
        let right = said.lined_up([-10.0, 0.0]);
        assert!((0..2).all(|i| (on(&right)[i] - 0.5).abs() < 1e-3));
        assert!(right.aside()[0] < 0.05 && right.settled == said.settled);
    }

    #[test]
    fn an_eye_on_its_way_is_told_from_one_at_rest() {
        let t = Instant::now();
        let mut s = NOTHING;
        s.head(2, from_yaw(0.0));
        let mut at = |n: i64, degrees: f32| {
            let x = degrees.to_radians().tan();
            s.gaze(Some(towards(x, 0.0)), n * 11_000_000, t);
            s.look(2, t).unwrap().settled
        };
        // The first says nothing; a tremor and something followed (40 degrees a second) are rest.
        assert!(!at(1, 0.0) && at(2, 0.1) && at(3, 0.54));
        // 300 degrees a second and more.
        assert!(!at(4, 4.0) && !at(5, 9.0));
        // The same sample again says nothing new; the next one, at rest, does.
        assert!(!at(5, 9.0) && at(6, 9.2));
    }

    #[test]
    fn a_tremor_does_not_move_the_box() {
        let t = Instant::now();
        let mut f = Follow::NEW;
        for n in 0..300u64 {
            let shake = [(n as f32 * 1.7).sin(), (n as f32 * 2.9).cos()].map(|v| v * 0.04);
            let gaze = [AHEAD[0] + shake[0], AHEAD[1] + shake[1]];
            let at = f.step(Some((gaze, n % 7 != 0)), AHEAD, HALF, MOST, t + ms(n * 30));
            assert_eq!(at, AHEAD);
        }
    }

    #[test]
    fn the_box_follows_what_the_eyes_follow_in_small_steps() {
        let t = Instant::now();
        let mut f = Follow::NEW;
        let (mut last, mut moved) = (AHEAD, 0);
        for n in 0..200u64 {
            // Something that crosses a quarter of the view in three seconds, and stops.
            let gaze = [0.5 + 0.0025 * n.min(100) as f32, 0.45];
            let at = f.step(Some((gaze, true)), AHEAD, HALF, MOST, t + ms(n * 30));
            let by = at[0] - last[0];
            assert!(
                (0.0..=MOST[0] + 1e-6).contains(&by) && at[1] == last[1],
                "{by}"
            );
            assert!((gaze[0] - at[0]).abs() < HALF[0] * 0.3, "{n}");
            moved += u32::from(by != 0.0);
            last = at;
        }
        assert!(moved > 5);
        // Near enough, and then still.
        assert!((last[0] - 0.75).abs() <= HALF[0] * REST + 1e-6);
        assert_eq!(
            f.step(Some(([0.75, 0.45], true)), AHEAD, HALF, MOST, t + ms(6000)),
            last
        );
    }

    #[test]
    fn the_box_jumps_once_where_the_eye_stops() {
        let t = Instant::now();
        let mut f = Follow::NEW;
        f.step(Some((AHEAD, true)), AHEAD, HALF, MOST, t);
        // (Two pictures on the way, which are not followed.)
        for (n, x) in [(1, 0.6), (2, 0.68)] {
            let at = f.step(
                Some(([x + 0.06, 0.45], false)),
                AHEAD,
                HALF,
                MOST,
                t + ms(n * 30),
            );
            assert_eq!(at, AHEAD);
        }
        let at = f.step(Some(([0.72, 0.3], true)), AHEAD, HALF, MOST, t + ms(90));
        assert_eq!(at, [0.72, 0.3]);
        let at = f.step(Some(([0.73, 0.31], true)), AHEAD, HALF, MOST, t + ms(120));
        assert_eq!(at, [0.72, 0.3]);
        // One that never seems to rest is followed in the end.
        let all: Vec<_> = (0..PATIENCE)
            .map(|_| f.step(Some(([0.3, 0.4], false)), AHEAD, HALF, MOST, t + ms(150)))
            .collect();
        assert_eq!(all.last(), Some(&[0.3, 0.4]));
        assert_eq!(all[..all.len() - 1], [[0.72, 0.3]; PATIENCE as usize - 1]);
    }

    #[test]
    fn the_box_jumps_to_what_the_eyes_went_to_and_steps_after_what_they_follow() {
        let t = Instant::now();
        let mut s = NOTHING;
        s.head(2, from_yaw(0.0));
        let mut f = Follow::NEW;
        // (Pictures every third sample; the view is 2 x 2 in tangents.)
        let mut see = |n: u64, x: f32| {
            let now = t + ms(n * 11);
            s.gaze(Some(towards(x, 0.0)), 1 + n as i64 * 11_000_000, now);
            let l = s.look(2, now).unwrap();
            let p = place(l.dir, (1.0, 1.0), [0.0; 2]).unwrap();
            (n % 3 == 0)
                .then(|| f.go(Some((p, l.settled)), l.landed, [0.5; 2], HALF, MOST, now))
                .map(|at| (at, l.landed))
        };
        for n in 0..30 {
            assert!(see(n, 0.0).is_none_or(|(at, _)| at == [0.5; 2]));
        }
        // 11 degrees to the side, less than a jump of before: there in the picture after the eyes are.
        see(30, 0.1);
        see(31, 0.2);
        see(32, 0.2);
        let (at, landed) = see(33, 0.2).unwrap();
        assert!(landed && (at[0] - 0.6).abs() < 1e-3, "{at:?}");
        // On it they stay, and so does the box.
        for n in 34..90 {
            assert!(see(n, 0.2 + 0.01 * (n as f32).sin()).is_none_or(|(now, _)| now == at));
        }
        // Something that goes on from there is followed by steps.
        let mut last = at;
        for n in 90..300 {
            if let Some((now, landed)) = see(n, 0.2 + 0.002 * (n - 90) as f32) {
                let by = now[0] - last[0];
                assert!(!landed && (0.0..=MOST[0] + 1e-6).contains(&by), "{by}");
                last = now;
            }
        }
        assert!(last[0] > at[0] + 0.05);
    }

    #[test]
    fn a_gaze_always_to_one_side_is_near_its_average() {
        let t = Instant::now();
        let mut s = NOTHING;
        s.head(2, from_yaw(0.0));
        for n in 0..50i64 {
            s.gaze(Some(towards(0.0, -0.4)), 1 + n * 11_000_000, t);
            let [ahead, about] = s.look(2, t).unwrap().aside();
            assert!(ahead > 15.0 && about < 0.5, "{ahead} {about}");
        }
        s.gaze(Some(towards(0.0, 0.0)), 51 * 11_000_000, t);
        let [ahead, about] = s.look(2, t).unwrap().aside();
        assert!(ahead < 0.5 && about > 15.0, "{ahead} {about}");
    }

    #[test]
    fn a_blink_holds_the_box_and_lost_eyes_let_it_go_back() {
        let t = Instant::now();
        let mut f = Follow::NEW;
        f.step(Some(([0.7, 0.6], true)), AHEAD, HALF, MOST, t);
        assert_eq!(f.at, Some([0.7, 0.6]));
        for n in 1..10 {
            assert_eq!(f.step(None, AHEAD, HALF, MOST, t + ms(n * 33)), [0.7, 0.6]);
        }
        // Back from the blink, to the same place.
        assert_eq!(
            f.step(Some(([0.7, 0.6], false)), AHEAD, HALF, MOST, t + ms(333)),
            [0.7, 0.6]
        );
        let mut last = [0.7, 0.6];
        for n in 0..100u64 {
            let at = f.step(None, AHEAD, HALF, MOST, t + ms(800 + n * 33));
            assert!((0..2).all(|i| (at[i] - last[i]).abs() <= MOST[i] + 1e-6));
            last = at;
        }
        assert!(
            (0..2).all(|i| (last[i] - AHEAD[i]).abs() < 1e-3),
            "{last:?}"
        );
    }

    #[test]
    fn without_a_gaze_the_picture_is_whole_and_neither_change_begins_with_nothing() {
        let t = Instant::now();
        let shows = |whole, other| Shows { whole, other };
        // Never a gaze (a headset that does not see the eyes): as ever.
        let mut a = Away::NEW;
        assert!((0..100).all(|n| a.step(true, true, t + ms(n * 33)) == shows(false, false)));
        // A blink is nothing.
        a.seen = Some(t);
        assert!((0..9).all(|n| a.step(true, true, t + ms(n * 33)) == shows(false, false)));
        // Gone: the other runs unseen first, then it is there alone.
        let warm = |a: &mut Away, from: u64, ready| {
            (0..u64::from(WARM))
                .map(|n| a.step(true, ready, t + ms(from + n * 33)))
                .collect::<Vec<_>>()
        };
        assert!(warm(&mut a, 300, true)
            .iter()
            .all(|s| *s == shows(false, true)));
        assert!((0..50).all(|n| a.step(true, true, t + ms(600 + n * 33)) == shows(true, false)));
        // Back: the same, and on until the box is not new to its place.
        a.seen = Some(t + ms(3000));
        assert!(warm(&mut a, 3000, false)
            .iter()
            .all(|s| *s == shows(true, true)));
        assert_eq!(a.step(true, false, t + ms(3270)), shows(true, true));
        assert_eq!(a.step(true, true, t + ms(3290)), shows(false, false));
        // Gone for a moment that ends before the change: it stays as it is, and the next time begins anew.
        assert_eq!(a.step(true, true, t + ms(3400)), shows(false, true));
        a.seen = Some(t + ms(3420));
        assert_eq!(a.step(true, true, t + ms(3430)), shows(false, false));
        assert_eq!(a.warm, 0);
        // The setting is changed meanwhile.
        (a.whole, a.warm) = (true, 3);
        assert_eq!(a.step(false, true, t + ms(9000)), shows(false, false));
        assert!(!a.whole && a.warm == 0);
    }

    #[test]
    fn a_gaze_at_a_corner_has_the_box_in_that_corner() {
        let t = Instant::now();
        // (`view_top`: what is ahead is above the picture's middle.)
        for (x, y) in [(0.99, 0.01), (0.9, 0.1), (0.01, 0.01), (0.01, 0.99)] {
            let mut f = Follow::NEW;
            f.go(Some((AHEAD, true)), false, AHEAD, HALF, MOST, t);
            let at = f.go(Some(([x, y], true)), true, AHEAD, HALF, MOST, t + ms(33));
            // As far as it can go: its edges are the picture's.
            assert_eq!(at, [x, y].map(|v: f32| if v < 0.5 { 0.25 } else { 0.75 }));
        }
    }

    #[test]
    fn the_box_stays_in_the_picture() {
        let t = Instant::now();
        let mut f = Follow::NEW;
        for (n, x) in [-3.0f32, 0.0, 0.1, 0.5, 0.97, 1.0, 40.0]
            .into_iter()
            .enumerate()
        {
            let now = t + ms(n as u64 * 30);
            let at = f.step(Some(([x, 1.0 - x], true)), AHEAD, HALF, MOST, now);
            assert!(at.iter().all(|v| (0.25..=0.75).contains(v)), "{at:?}");
            // (And a gaze that stays off the view does not keep it moving.)
            assert_eq!(
                f.step(Some(([x, 1.0 - x], true)), AHEAD, HALF, MOST, now),
                at
            );
        }
    }

    #[test]
    fn what_stands_still_stands_still_in_a_box_that_moves() {
        // A point of the whole picture, which went from 300 to 310: its motion is 10 back.
        for (before, now) in [(200u32, 200u32), (200, 216), (216, 200), (40, 400)] {
            let (was, is) = (300 - before as i32, 310 - now as i32);
            let motion = -10 + carried([before, 0], [now, 0])[0];
            assert_eq!(is + motion, was);
        }
        assert_eq!(carried([8, 20], [20, 8]), [12, -12]);
    }
}
