//! (0.5.136) "Line up the sharp spot": the headset's idea of where the eyes look may be some degrees beside where
//! they do look (it sits otherwise than when it was calibrated), and the box of `dlss_center` with it.
//!
//! The mod's VR menu asks for it ([`vivr_host_line_up`]). The headset thread (`xr.rs`) then shows a dot straight
//! ahead, fixed to the head, and reads the gaze in the head's own space while the player looks at it ([`Run`]).
//! The middle of what was read is how far the gaze is off; the mod fetches the turn that undoes it
//! ([`vivr_host_lined_up`]) and writes it into `vivr_host.toml` (`dlss_center_eyes_offset`), and the box alone
//! uses it ([`turned`], `center.rs`).
//!
//! The gaze is the player's own (gaze.rs): what is read here is forgotten as soon as the two numbers are made of
//! it, and neither goes to the log.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::log;

/// The eyes get this long to find the dot.
const FIND: Duration = Duration::from_millis(700);
/// Then they are read for this long, and once more up to so many times in all as long as they do not rest on the dot.
const READ: Duration = Duration::from_millis(1400);
const TRIES: u32 = 4;
/// Asked longer ago than this, and no headset thread took it up: it is not begun any more.
const STALE: Duration = Duration::from_secs(1);
/// The dot: how far away (m; straight ahead of the head) and how wide (a part of that: about a degree).
pub(crate) const DOT_AWAY: f32 = 2.0;
pub(crate) const DOT_WIDE: f32 = 0.018;

/// The longest offset (degrees). (12 until run 71: after the headset's own overlay the gaze was so far off that it
/// was taken for one beside the dot, four times.)
pub(crate) const MOST: f32 = 30.0;
/// A gaze this far off (degrees) was not on the dot.
const ELSEWHERE: f32 = 32.0;
/// Fewer readings than this say nothing; more are not kept.
const FEWEST: usize = 20;
const KEPT: usize = 256;
/// Steady: this part of the readings is within so many degrees of their middle (a blink is not).
const NEAR: f32 = 2.5;
const STEADY: f32 = 0.75;

// --- The maths --------------------------------------------------------------------------------------------

/// How far right and up of straight ahead (degrees) a direction in the head's space lies. `None`: behind.
fn angles(dir: [f32; 3]) -> Option<[f32; 2]> {
    let [x, y, z] = dir;
    (z < -0.05 && dir.iter().all(|v| v.is_finite()))
        .then(|| [x.atan2(-z), y.atan2(x.hypot(z))].map(f32::to_degrees))
}

/// A direction in the head's space, `by` degrees further right and up.
pub(crate) fn turned(dir: [f32; 3], by: [f32; 2]) -> [f32; 3] {
    if by == [0.0; 2] {
        return dir;
    }
    let Some(at) = angles(dir) else { return dir };
    let (sr, cr) = (at[0] + by[0]).to_radians().sin_cos();
    let (su, cu) = (at[1] + by[1]).clamp(-89.0, 89.0).to_radians().sin_cos();
    [sr * cu, su, -cr * cu]
}

/// No longer than [`MOST`], and whether it was.
pub(crate) fn limited(by: [f32; 2]) -> ([f32; 2], bool) {
    let long = by[0].hypot(by[1]);
    if long <= MOST {
        (by, false)
    } else {
        (by.map(|v| v * MOST / long), true)
    }
}

fn median(mut of: Vec<f32>) -> f32 {
    of.sort_by(f32::total_cmp);
    of.get(of.len() / 2).copied().unwrap_or(0.0)
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum End {
    /// Degrees right and up to add to the gaze; `short`: it is further off than that.
    Done { by: [f32; 2], short: bool },
    /// The gaze did not rest.
    Unsteady,
    /// It did, but too far from the dot.
    Elsewhere,
    /// The headset did not say where the eyes look.
    Unseen,
    /// There is no dot to look at.
    NoDot,
}

/// What the readings (degrees right and up) say. `seen`, `frames`: headset frames with a gaze, and all.
fn judge(read: &[[f32; 2]], seen: u32, frames: u32) -> End {
    if read.len() < FEWEST || seen * 2 < frames {
        return End::Unseen;
    }
    let middle = [0, 1].map(|i| median(read.iter().map(|r| r[i]).collect()));
    let off = |r: &[f32; 2]| (r[0] - middle[0]).hypot(r[1] - middle[1]);
    let near = read.iter().filter(|r| off(r) <= NEAR).count();
    if (near as f32) < STEADY * read.len() as f32 {
        return End::Unsteady;
    }
    if middle[0].hypot(middle[1]) > ELSEWHERE {
        return End::Elsewhere;
    }
    let (by, short) = limited(middle.map(|v| -v));
    End::Done { by, short }
}

// --- While the dot is there (the headset thread) ------------------------------------------------------------

pub(crate) struct Run {
    begun: Instant,
    /// How often the eyes were read to the end without an answer.
    tries: u32,
    frames: u32,
    seen: u32,
    /// The time of the last reading (ns).
    last: i64,
    read: Vec<[f32; 2]>,
}

impl Run {
    pub(crate) fn new(now: Instant) -> Run {
        Run {
            begun: now,
            tries: 0,
            frames: 0,
            seen: 0,
            last: 0,
            read: Vec::with_capacity(KEPT),
        }
    }

    /// One headset frame. `gaze`: its direction in the head's space, and the reading's own time (ns, 0: the
    /// runtime does not say, and each is a new one).
    pub(crate) fn step(&mut self, gaze: Option<([f32; 3], i64)>, now: Instant) -> Option<End> {
        let since = now.saturating_duration_since(self.begun);
        if since >= FIND + READ * (self.tries + 1) {
            let end = judge(&self.read, self.seen, self.frames);
            self.tries += 1;
            if matches!(end, End::Done { .. }) || self.tries >= TRIES {
                return Some(end);
            }
            self.read.clear();
            (self.seen, self.frames) = (0, 0);
        }
        if since < FIND {
            return None;
        }
        self.frames += 1;
        if let Some((at, time)) = gaze.and_then(|(dir, time)| Some((angles(dir)?, time))) {
            self.seen += 1;
            if (time == 0 || time != self.last) && self.read.len() < KEPT {
                self.read.push(at);
            }
            self.last = time;
        }
        None
    }
}

// --- Between the mod and the headset thread -----------------------------------------------------------------

enum State {
    Idle,
    Asked(Instant),
    Running,
    Ended(End),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);
/// Asked or running: all that the headset thread looks at in every other frame.
static BUSY: AtomicBool = AtomicBool::new(false);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

/// On the headset thread while [`busy`]: whether it was asked for since the last call.
pub(crate) fn begins(now: Instant) -> bool {
    let mut s = state();
    let State::Asked(at) = *s else { return false };
    let fresh = now.saturating_duration_since(at) < STALE;
    *s = if fresh { State::Running } else { State::Idle };
    BUSY.store(fresh, Ordering::Relaxed);
    fresh
}

/// It ended, for the mod to fetch. (Asked for again meanwhile: that one counts.)
pub(crate) fn ends(end: End) {
    let mut s = state();
    if !matches!(*s, State::Asked(_)) {
        *s = State::Ended(end);
        BUSY.store(false, Ordering::Relaxed);
    }
    drop(s);
    log!(
        "headset: dlss_center: lining up the sharp spot: {}",
        match end {
            End::Done { short: false, .. } => "done",
            End::Done { short: true, .. } =>
                "done, but the gaze is further off than may be made up for",
            End::Unsteady => "the gaze did not rest: nothing changed",
            End::Elsewhere => "the gaze rested, but too far from the dot: nothing changed",
            End::Unseen => "the headset did not say where the eyes look: nothing changed",
            End::NoDot => "the dot could not be shown: nothing changed",
        }
    );
}

/// Asked by the mod's menu: shows the dot and reads the eyes. 1: it will; 0: the box does not follow them.
#[no_mangle]
pub extern "system" fn vivr_host_line_up() -> u32 {
    if !crate::gaze::wanted(&crate::config::get()) {
        return 0;
    }
    *state() = State::Asked(Instant::now());
    BUSY.store(true, Ordering::Relaxed);
    1
}

/// How that went, once: 0 nothing (more) to tell, 1 not ended yet, 2 done, 3 done and further off than may be made
/// up for, 4 the gaze did not rest, 5 no gaze, 6 no dot. With 2 and 3 the degrees right and up are in `by`.
///
/// # Safety
/// `by` is null or has room for two numbers.
#[no_mangle]
pub unsafe extern "system" fn vivr_host_lined_up(by: *mut f32) -> u32 {
    let mut s = state();
    let end = match *s {
        State::Idle => return 0,
        State::Asked(_) | State::Running => return 1,
        State::Ended(end) => end,
    };
    *s = State::Idle;
    match end {
        End::Done { by: made, short } => {
            if !by.is_null() {
                by.write_unaligned(made[0]);
                by.add(1).write_unaligned(made[1]);
            }
            2 + u32::from(short)
        }
        End::Unsteady | End::Elsewhere => 4,
        End::Unseen => 5,
        End::NoDot => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{from_yaw, rotate};

    fn towards(right: f32, up: f32) -> [f32; 3] {
        turned([0.0, 0.0, -1.0], [right, up])
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (0..2).all(|i| (a[i] - b[i]).abs() < 0.02)
    }

    /// Readings 11 ms apart, from `read` (`None`: no gaze).
    fn run(read: impl Fn(u32) -> Option<[f32; 2]>) -> End {
        let start = Instant::now();
        let mut r = Run::new(start);
        for n in 0..700 {
            let gaze = read(n).map(|a| (towards(a[0], a[1]), 1 + i64::from(n)));
            if let Some(end) = r.step(gaze, start + Duration::from_millis(u64::from(n) * 11)) {
                return end;
            }
        }
        panic!("it never ended");
    }

    #[test]
    fn a_turn_to_the_side_and_up_and_back() {
        assert!(towards(10.0, 0.0)[0] > 0.17 && towards(0.0, 10.0)[1] > 0.17);
        for (right, up) in [(0.0, 0.0), (11.0, -4.0), (-35.0, 20.0), (3.0, -40.0)] {
            let dir = towards(right, up);
            let long = dir.iter().map(|v| v * v).sum::<f32>();
            assert!((long - 1.0).abs() < 1e-5);
            assert!(close(angles(dir).unwrap(), [right, up]));
            let there = turned(dir, [5.0, -7.0]);
            assert!(close(angles(there).unwrap(), [right + 5.0, up - 7.0]));
        }
        // Nothing at all without one; and nothing is made of what lies behind.
        let any = [0.1, 0.2, -0.97];
        assert_eq!(turned(any, [0.0; 2]), any);
        assert_eq!(turned([0.0, 0.0, 1.0], [3.0, 3.0]), [0.0, 0.0, 1.0]);
        assert!(angles([f32::NAN, 0.0, -1.0]).is_none());
    }

    #[test]
    fn the_offset_goes_with_the_head() {
        // The headset says 8 degrees right and 5 up of where the eyes look. Whichever way the head is turned,
        // the offset found with the dot puts what it says of the room back in place.
        let wrong = [8.0, 5.0];
        let End::Done { by, short: false } = run(|_| Some(wrong)) else {
            panic!()
        };
        assert!(close(by, [-8.0, -5.0]), "{by:?}");
        let looks = [-12.0, -9.0];
        for yaw in [0.0f32, 1.2, -2.9] {
            // (And tilted to the side by 30 degrees.)
            let (s, c) = 15f32.to_radians().sin_cos();
            let (yaw, tilt) = (from_yaw(yaw), [0.0, 0.0, s, c]);
            let in_room = |v| rotate(yaw, rotate(tilt, v));
            let back = |v| {
                let other = |q: [f32; 4]| [-q[0], -q[1], -q[2], q[3]];
                rotate(other(tilt), rotate(other(yaw), v))
            };
            let said = in_room(towards(looks[0] + wrong[0], looks[1] + wrong[1]));
            let got = angles(turned(back(said), by)).unwrap();
            assert!(close(got, looks), "{got:?}");
        }
    }

    #[test]
    fn the_time_to_find_the_dot_does_not_count() {
        // The eyes come from the menu's row, and blink once.
        let end = run(|n| match n {
            0..=50 => Some([-15.0, -20.0]),
            100..=115 => None,
            _ => Some([3.0 + 0.5 * (n % 3) as f32, -2.0]),
        });
        assert_eq!(
            end,
            End::Done {
                by: match end {
                    End::Done { by, .. } if close(by, [-3.5, 2.0]) => by,
                    _ => panic!("{end:?}"),
                },
                short: false
            }
        );
    }

    #[test]
    fn a_gaze_that_wanders_is_refused() {
        // Slowly across, between two things, and resting on something that is not the dot.
        assert_eq!(run(|n| Some([n as f32 * 0.1, 0.0])), End::Unsteady);
        let two = |n: u32| Some([if n % 40 < 20 { 0.0 } else { 9.0 }, 0.0]);
        assert_eq!(run(two), End::Unsteady);
        assert_eq!(run(|_| Some([0.0, -40.0])), End::Elsewhere);
        // It may take a while: about the menu for 3 s, then on the dot, 24 degrees beside where the headset has it.
        let late = run(|n| {
            Some(if n < 270 {
                [n as f32 * 0.1, 0.0]
            } else {
                [24.0, 0.0]
            })
        });
        assert!(matches!(late, End::Done { by, short: false } if close(by, [-24.0, 0.0])));
    }

    #[test]
    fn without_eyes_nothing_is_made() {
        assert_eq!(run(|_| None), End::Unseen);
        assert_eq!(run(|n| (n % 3 == 0).then_some([1.0, 1.0])), End::Unseen);
        // The same reading again and again is one.
        let start = Instant::now();
        let mut r = Run::new(start);
        let end = (0..700).find_map(|n| {
            let now = start + Duration::from_millis(n * 11);
            r.step(Some((towards(2.0, 0.0), 77)), now)
        });
        assert_eq!(end, Some(End::Unseen));
    }

    #[test]
    fn the_offset_has_its_limit() {
        assert_eq!(limited([3.0, -4.0]), ([3.0, -4.0], false));
        let (by, short) = limited([30.0, -40.0]);
        assert!(short && close(by, [0.6 * MOST, -0.8 * MOST]));
        let End::Done { by, short } = run(|_| Some([0.0, 31.0])) else {
            panic!()
        };
        assert!(short && close(by, [0.0, -MOST]));
    }

    #[test]
    fn it_is_asked_for_and_fetched_once() {
        let now = Instant::now();
        let fetch = || {
            let mut by = [0.0f32; 2];
            // SAFETY: room for two.
            (unsafe { vivr_host_lined_up(by.as_mut_ptr()) }, by)
        };
        assert_eq!(fetch().0, 0);
        // (Without the box after the eyes, as the settings come, it is refused.)
        assert_eq!(vivr_host_line_up(), 0);
        assert!(!busy() && !begins(now));
        let ask = |at| {
            *state() = State::Asked(at);
            BUSY.store(true, Ordering::Relaxed);
        };
        ask(now);
        assert!(busy() && fetch().0 == 1 && begins(now) && !begins(now) && fetch().0 == 1);
        let by = [-2.0, 3.5];
        ends(End::Done { by, short: false });
        assert!(!busy());
        assert_eq!(fetch(), (2, by));
        assert_eq!(fetch().0, 0);
        // No headset took it up in time.
        ask(now);
        assert!(!begins(now + Duration::from_secs(5)) && !busy() && fetch().0 == 0);
    }
}
