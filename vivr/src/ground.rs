//! (`eye_ground`) On foot the eyes stay over the ground, whatever the body does and however low the
//! player ducks: "when the character gets knocked down sometimes it fell and I saw thru the floor".
//! The eye point was raised for a lying body already (lead.rs `above_ground`), but in the axes of a
//! body that tumbles, and the picture goes to it at 1.5 m/s at most (`attach_smooth`): a few tenths
//! of a second under the floor are in that, and the headset's own way down comes on top.
//!
//! The script looks for the ground (one to three rays down, [`LOOK_NEAR_US`] apart when it matters,
//! else [`LOOK_FAR_US`]); every frame the FINAL eye point is held over the plane it found. Only its
//! height is changed, and softly: from [`KNEE_M`] down the eyes go slower and slower and never get to
//! [`KEEP_M`] ([`soft`]), so nothing jumps however deep they would have been. Where no ground was
//! found (a fall from a roof, over an edge), in water, under a parachute and in a vehicle nothing is
//! held.
//!
//! (`fall_calm`) And the eyes of a character that is knocked down go down with it, but not up and down
//! with its tumbling ([`Calm`]): the eye point is 0.6 m up the axes of a ragdoll. Here too only the
//! height is changed: to a side and ahead the eyes go as the body has them, never eased. The view's
//! turn was never the body's, and the headset's own movement stays on it in full.
//!
//! No game calls here: lib.rs gives the numbers and the rays (tested below).

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

use crate::lead;

/// The eyes never come nearer to the ground than this (m), and are slowed from this on.
pub const KEEP_M: f32 = 0.15;
const KNEE_M: f32 = 0.40;
/// The most they are raised (m): the viewport moves a picture by 2 m at most.
const MOST_M: f32 = 1.5;
/// The script looks again after this (us): the eyes near the ground or the body falling, and else.
const LOOK_NEAR_US: u64 = 45_000;
const LOOK_FAR_US: u64 = 200_000;
/// Eyes lower than this over the ground (m), or a body that goes down faster than this (m/s): near.
const NEAR_M: f32 = 0.8;
const DROPS_MPS: f32 = 2.0;
/// A look older than this (us) is not trusted, nor one this far from the eyes (m, flat).
const FRESH_US: u64 = 500_000;
const SPREAD_M: f32 = 1.5;
/// The rays begin this far over the character's own place (m), upright and lying, and end this far
/// under it. (Upright its place is about 1 m over its feet, lying at the ground or a little in it:
/// 13 cm were read.) No higher: what is over a crouched character is no ground.
const TOP_UPRIGHT_M: f32 = 0.2;
const TOP_LYING_M: f32 = 0.6;
const DEEP_M: f32 = 2.5;
/// Eyes this far from over the character's place (m, flat) have a look of their own.
const ASIDE_M: f32 = 0.10;
/// Steeper than this (the normal's part along the world's up: 60 degrees) it is a wall, not ground.
const LEVEL: f32 = 0.5;
/// What a slope makes of the height beside the point that was met (m), at most.
const SLOPE_M: f32 = 0.5;
/// The hold begins and ends over this long (s), and a step of the ground (a stair, another look) is
/// gone to this smoothly, up and down (s).
const IN_S: f32 = 0.10;
const OUT_S: f32 = 0.30;
const UP_TAU_S: f32 = 0.05;
const DOWN_TAU_S: f32 = 0.20;
const STEP_MOST_M: f32 = 1.0;
/// Over the limit for this long (us): that was one time, for the log. And lines for a session.
const OVER_US: u64 = 500_000;
const MOST_LINES: u32 = 40;

fn flat(v: Vec3) -> f32 {
    libm::sqrtf(v.x * v.x + v.y * v.y)
}

/// The ground: a point of it, how it rises along the world's x and y, and its normal's part up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub at: Vec3,
    slope: [f32; 2],
    up: f32,
}

impl Floor {
    /// From what a ray down met. `None`: no ground (a steep side, met from below, no number).
    fn met(at: Vec3, normal: Vec3) -> Option<Floor> {
        if !at.is_finite() || !normal.is_finite() || !(normal.z >= LEVEL) {
            return None;
        }
        Some(Floor {
            at,
            slope: [-normal.x / normal.z, -normal.y / normal.z],
            up: normal.z.min(1.0),
        })
    }

    /// Its height (world) under `eye`.
    fn height(&self, eye: Vec3) -> f32 {
        let d = eye - self.at;
        self.at.z + (d.x * self.slope[0] + d.y * self.slope[1]).clamp(-SLOPE_M, SLOPE_M)
    }
}

/// The ground under the eyes `eye` of a character at `ped`, whose own up axis has `up_z` along the
/// world's. `cast` is a ray: where it met something and that surface's normal. First under the
/// character, which is never inside a wall; then under the eyes, if the way there is free.
pub fn look(
    ped: Vec3,
    up_z: f32,
    eye: Vec3,
    mut cast: impl FnMut(Vec3, Vec3) -> Option<(Vec3, Vec3)>,
) -> Option<Floor> {
    if !ped.is_finite() || !eye.is_finite() {
        return None;
    }
    let top = ped.z
        + if lead::lying(up_z) {
            TOP_LYING_M
        } else {
            TOP_UPRIGHT_M
        };
    let down = |p: Vec3| Vec3::new(p.x, p.y, ped.z - DEEP_M);
    let from = Vec3::new(ped.x, ped.y, top);
    let (at, normal) = cast(from, down(from))?;
    let own = Floor::met(at, normal)?;
    let over = Vec3::new(eye.x, eye.y, top);
    if !(ASIDE_M..SPREAD_M).contains(&flat(over - from)) || cast(from, over).is_some() {
        return Some(own);
    }
    // (Nothing there: over an edge the eyes are free to go lower than where the character stands.)
    let (at, normal) = cast(over, down(over))?;
    Floor::met(at, normal).or(Some(own))
}

/// The height over the ground that eyes `h` over it get (m): theirs from [`KNEE_M`] up, below that
/// ever less of the way down, and more than [`KEEP_M`] always.
pub fn soft(h: f32) -> f32 {
    if !(h < KNEE_M) {
        return h;
    }
    let room = KNEE_M - KEEP_M;
    KEEP_M + room * libm::expf((h - KNEE_M) / room)
}

/// What the character was doing, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Upright,
    Crouched,
    /// Its own axes lie: a ragdoll.
    Lying,
    /// Its skeleton does not read as upright, its axes do: an animation on the ground.
    Down,
    /// Out of a vehicle a moment ago.
    Out,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Upright => "upright",
            State::Crouched => "crouched",
            State::Lying => "lying, its axes too (knocked down)",
            State::Down => "down, its axes upright",
            State::Out => "just out of a vehicle",
        }
    }
}

/// One time that the eyes would have been too low.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Low {
    from_us: u64,
    last_us: u64,
    /// The lowest they would have been over the ground (m; under it: less than 0), and then: the
    /// state, and the character's own place over the ground.
    least: f32,
    state: State,
    ped: f32,
    /// The lowest that they were (m), and the most they were raised.
    held: f32,
    raised: f32,
}

/// The eyes held over the ground.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    floor: Option<Floor>,
    /// How much of the hold is on (0 to 1), and what is left of the ground's last step (m).
    on: f32,
    step: f32,
    lift: f32,
    low: Option<Low>,
    done: Option<Low>,
    lines: u32,
    /// For the report: how many times, and the lowest (m).
    times: u32,
    least: f32,
}

/// One frame, for [`Hold::step`].
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub floor: Option<Floor>,
    pub eye: Vec3,
    /// The height of the character's own place (world).
    pub ped_z: f32,
    pub state: State,
}

impl Hold {
    pub const NEW: Hold = Hold {
        floor: None,
        on: 0.0,
        step: 0.0,
        lift: 0.0,
        low: None,
        done: None,
        lines: 0,
        times: 0,
        least: f32::INFINITY,
    };

    /// Nothing to go on from (a menu, a vehicle, water).
    pub fn forget(&mut self, now_us: u64) {
        (self.floor, self.on, self.step, self.lift) = (None, 0.0, 0.0, 0.0);
        self.over(now_us, true);
    }

    /// How far to raise them, `dt_s` after the last time.
    pub fn step(&mut self, s: Seen, dt_s: f32, now_us: u64) -> f32 {
        if !s.eye.is_finite() || !(dt_s > 0.0) {
            return self.lift;
        }
        if let Some(f) = s.floor {
            // The ground is where it was before this look, and goes to the new place from there.
            if let Some(was) = self.floor.filter(|w| *w != f) {
                self.step = (self.step + was.height(s.eye) - f.height(s.eye))
                    .clamp(-STEP_MOST_M, STEP_MOST_M);
            }
            self.floor = Some(f);
            self.on = (self.on + dt_s / IN_S).min(1.0);
        } else {
            self.on = (self.on - dt_s / OUT_S).max(0.0);
        }
        let Some(f) = self.floor.filter(|_| self.on > 0.0) else {
            self.forget(now_us);
            return 0.0;
        };
        let tau = if self.step < 0.0 {
            UP_TAU_S
        } else {
            DOWN_TAU_S
        };
        self.step *= libm::expf(-dt_s / tau);
        let real = f.height(s.eye);
        // (Straight away from a slope, not straight up: the near clip's corners go into it.)
        let h = (s.eye.z - real - self.step) * f.up;
        let lift = (self.on * (soft(h) - h) / f.up).clamp(0.0, MOST_M);
        self.lift = if lift.is_finite() { lift } else { 0.0 };
        self.note(s, s.eye.z - real, now_us);
        self.lift
    }

    fn note(&mut self, s: Seen, over: f32, now_us: u64) {
        if s.floor.is_none() || !(over < KEEP_M) {
            self.over(now_us, false);
            return;
        }
        let low = self.low.get_or_insert(Low {
            from_us: now_us,
            last_us: now_us,
            least: f32::INFINITY,
            state: s.state,
            ped: 0.0,
            held: f32::INFINITY,
            raised: 0.0,
        });
        low.last_us = now_us;
        if over < low.least {
            low.least = over;
            low.state = s.state;
            low.ped = s.ped_z - (s.eye.z - over);
        }
        low.held = low.held.min(over + self.lift);
        low.raised = low.raised.max(self.lift);
    }

    /// The eyes are high enough by themselves: for long enough (or `now`) that time is done.
    fn over(&mut self, now_us: u64, now: bool) {
        let Some(l) = self.low else { return };
        if now || now_us.saturating_sub(l.last_us) >= OVER_US {
            self.low = None;
            self.times = self.times.wrapping_add(1);
            self.least = self.least.min(l.least);
            self.done = Some(l);
        }
    }

    /// For the script: a line for the log, once after each time that the eyes were held.
    pub fn said(&mut self) -> Option<String> {
        let l = self.done.take()?;
        self.lines += 1;
        if self.lines > MOST_LINES {
            return None;
        }
        let deep = if l.least < 0.0 { "under" } else { "over" };
        Some(format!(
            "vr ground: the eyes would have been {:.2} m {deep} the ground for {:.1} s ({}; its own place {:.2} m over it then); they were held, {:.2} m over it at least, raised {:.2} m at most{}",
            l.least.abs(),
            l.last_us.saturating_sub(l.from_us) as f32 / 1e6,
            l.state.word(),
            l.ped,
            l.held,
            l.raised,
            if self.lines == MOST_LINES {
                " (the last line of these; the report counts on)"
            } else {
                ""
            }
        ))
    }

    /// For the report.
    pub fn line(&self) -> String {
        format!(
            "eyes held over the ground {} times{}; looks for it {}, none found in {}",
            self.times,
            if self.least.is_finite() {
                format!(" (lowest without: {:.2} m)", self.least)
            } else {
                String::new()
            },
            LOOKS.load(Ordering::Relaxed),
            NONE.load(Ordering::Relaxed)
        )
    }
}

// --- A fall, calmer (`fall_calm`) -----------------------------------------------------------------

/// Lying, the eyes are this high over the character's own place (m; a guess to be tuned: the eyes of
/// one that lies with its head up, and where the ground does not slow them).
const LYING_EYES_M: f32 = 0.40;
/// They go to that height, and back to that of a body that stands, this smoothly (s) and no faster
/// than this (m/s).
const CALM_TAU_S: f32 = 0.25;
const CALM_MPS: f32 = 1.5;
/// Up again and this near to it (m): done.
const THERE_M: f32 = 0.01;

/// How high the eyes are over the character's own place while it is knocked down (m). The height and
/// nothing else: what the body does to a side or ahead is never eased, and stays the body's own. (Its
/// own place or its hips would swing less, but the eyes are 10 to 22 cm from over those, read in run
/// 66: going over to them and back would be a jump.)
#[derive(Clone, Copy, Debug)]
pub struct Calm {
    at: Option<f32>,
    /// The body's own at the last call, before it lay.
    was: Option<f32>,
    from_us: u64,
    /// The most that the body's own height was away from that of the eyes (m).
    most: f32,
    done: Option<(f32, f32)>,
}

impl Calm {
    pub const NEW: Calm = Calm {
        at: None,
        was: None,
        from_us: 0,
        most: 0.0,
        done: None,
    };

    pub fn forget(&mut self, now_us: u64) {
        if self.at.is_some() {
            self.ends(now_us);
        }
        self.was = None;
    }

    pub fn on(&self) -> bool {
        self.at.is_some()
    }

    fn ends(&mut self, now_us: u64) {
        self.at = None;
        self.done = Some((
            now_us.saturating_sub(self.from_us) as f32 / 1e6,
            core::mem::take(&mut self.most),
        ));
    }

    /// How far to raise the picture (m; less than 0: lower). `own`: how high the body's own eye
    /// point is over its place (world).
    pub fn step(&mut self, own: f32, lying: bool, dt_s: f32, now_us: u64) -> f32 {
        if !own.is_finite() || !(dt_s > 0.0) {
            self.forget(now_us);
            return 0.0;
        }
        let was = self.was.replace(own);
        let at = match self.at {
            Some(at) => at,
            None if lying => {
                self.from_us = now_us;
                was.unwrap_or(own)
            }
            None => return 0.0,
        };
        let way = if lying { LYING_EYES_M } else { own } - at;
        if !lying && way.abs() < THERE_M {
            self.ends(now_us);
            return 0.0;
        }
        let most = CALM_MPS * dt_s;
        let at = at + (way * (1.0 - libm::expf(-dt_s / CALM_TAU_S))).clamp(-most, most);
        self.at = Some(at);
        self.most = self.most.max((own - at).abs());
        at - own
    }

    /// For the script: a line for the log, once after each fall.
    pub fn said(&mut self) -> Option<String> {
        let (s, most) = self.done.take()?;
        Some(format!(
            "vr fall: fall_calm: the character lay, and the eyes' height went with its place and not with its body for {s:.1} s; the body's own was up to {most:.2} m away from it"
        ))
    }
}

// --- Between the script (the rays) and the hook (the picture) --------------------------------------

static ON: AtomicBool = AtomicBool::new(true);
static LOOKS: AtomicU32 = AtomicU32::new(0);
static NONE: AtomicU32 = AtomicU32::new(0);
/// The eyes (world) before they are held and the character's up axis along the world's; whether to
/// look often; and when that was (us; 0: nothing to look at).
static EYE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static NEAR: AtomicBool = AtomicBool::new(false);
static EYE_US: AtomicU64 = AtomicU64::new(0);
/// The ground: the point, the slope, the normal's part up, and whether there is any.
static FLOOR: [AtomicU32; 7] = [const { AtomicU32::new(0) }; 7];
static LOOK_US: AtomicU64 = AtomicU64::new(0);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Every frame: where the eyes would be (`None`: not on foot, in water, ...), the character's up
/// axis, how fast it goes up (m/s), and the ground as known.
pub fn set_eye(eye: Option<Vec3>, up_z: f32, rises: f32, floor: Option<Floor>, now_us: u64) {
    let Some(e) = eye.filter(|e| e.is_finite()) else {
        EYE_US.store(0, Ordering::Release);
        return;
    };
    for (s, v) in EYE.iter().zip([e.x, e.y, e.z, up_z]) {
        s.store(v.to_bits(), Ordering::Relaxed);
    }
    let low = floor.is_some_and(|f| e.z - f.height(e) < NEAR_M);
    NEAR.store(
        low || lead::lying(up_z) || rises < -DROPS_MPS,
        Ordering::Relaxed,
    );
    EYE_US.store(now_us.max(1), Ordering::Release);
}

/// For the script: the eyes and the up axis, if it is time to look for the ground under them.
pub fn due(now_us: u64) -> Option<(Vec3, f32)> {
    let at = EYE_US.load(Ordering::Acquire);
    if at == 0 || now_us.saturating_sub(at) > FRESH_US {
        return None;
    }
    let every = if NEAR.load(Ordering::Relaxed) {
        LOOK_NEAR_US
    } else {
        LOOK_FAR_US
    };
    if now_us.saturating_sub(LOOK_US.load(Ordering::Relaxed)) < every {
        return None;
    }
    let [x, y, z, up] = [0, 1, 2, 3].map(|k| f32::from_bits(EYE[k].load(Ordering::Relaxed)));
    Some((Vec3::new(x, y, z), up))
}

/// The script's look.
pub fn set_floor(floor: Option<Floor>, now_us: u64) {
    LOOKS.fetch_add(1, Ordering::Relaxed);
    if floor.is_none() {
        NONE.fetch_add(1, Ordering::Relaxed);
    }
    LOOK_US.store(0, Ordering::Release);
    let v = floor.map_or([0.0; 7], |f| {
        [f.at.x, f.at.y, f.at.z, f.slope[0], f.slope[1], f.up, 1.0]
    });
    for (s, v) in FLOOR.iter().zip(v) {
        s.store(v.to_bits(), Ordering::Relaxed);
    }
    LOOK_US.store(now_us.max(1), Ordering::Release);
}

/// For the hook: the ground of the last look, if fresh and near `eye`.
pub fn floor(eye: Vec3, now_us: u64) -> Option<Floor> {
    let at = LOOK_US.load(Ordering::Acquire);
    if at == 0 || now_us.saturating_sub(at) > FRESH_US {
        return None;
    }
    let v: [f32; 7] = core::array::from_fn(|k| f32::from_bits(FLOOR[k].load(Ordering::Relaxed)));
    // Written meanwhile: half of one look and half of another.
    core::sync::atomic::fence(Ordering::Acquire);
    if LOOK_US.load(Ordering::Relaxed) != at || v[6] != 1.0 {
        return None;
    }
    let f = Floor {
        at: Vec3::new(v[0], v[1], v[2]),
        slope: [v[3], v[4]],
        up: v[5],
    };
    (flat(eye - f.at) < SPREAD_M).then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.033;
    const DT_US: u64 = 33_000;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn level(z: f32) -> Option<Floor> {
        Floor::met(v(0.0, 0.0, z), v(0.0, 0.0, 1.0))
    }

    fn seen(floor: Option<Floor>, eye: Vec3, state: State) -> Seen {
        Seen {
            floor,
            eye,
            ped_z: eye.z,
            state,
        }
    }

    /// A hold that has known the ground at 0 for a while.
    fn ready() -> Hold {
        let mut h = Hold::NEW;
        for i in 0..10 {
            let s = seen(level(0.0), v(0.0, 0.0, 1.6), State::Upright);
            assert_eq!(h.step(s, DT, i * DT_US), 0.0);
        }
        h
    }

    #[test]
    fn the_soft_limit_never_lets_through_and_has_no_edge() {
        assert_eq!(soft(1.6), 1.6);
        assert_eq!(soft(KNEE_M), KNEE_M);
        let mut was = soft(0.6);
        let mut h = 0.6;
        while h > -1.5 {
            h -= 0.01;
            let s = soft(h);
            // Lower eyes are lower still, never faster than they would have gone, never too low.
            assert!(s <= was && was - s <= 0.0101 && s >= KEEP_M, "{h} {s}");
            assert!(s >= h);
            was = s;
        }
    }

    #[test]
    fn a_body_that_tumbles_into_the_floor_keeps_the_eyes_over_it() {
        let mut h = ready();
        let (mut z, mut was) = (1.6, 1.6);
        for i in 10..60 {
            // Falling at 5 m/s to 0.45 m under the floor, and there for a second.
            z = f32::max(z - 5.0 * DT, -0.45);
            let s = seen(level(0.0), v(0.0, 0.0, z), State::Lying);
            let e = z + h.step(s, DT, i * DT_US);
            assert!(e > KEEP_M, "{e}");
            assert!(was - e <= 5.0 * DT + 1e-4 && e <= was + 1e-4, "{was} {e}");
            was = e;
        }
        assert!(h.said().is_none());
        // Up again: half a second later that time is told, once.
        for i in 60..90 {
            let s = seen(level(0.0), v(0.0, 0.0, 1.6), State::Upright);
            assert!(h.step(s, DT, i * DT_US) < 1e-6);
        }
        let line = h.said().unwrap();
        assert!(line.contains("0.45 m under the ground"), "{line}");
        assert!(line.contains("lying"), "{line}");
        assert!(h.said().is_none());
        assert!(h.line().contains("1 times (lowest without: -0.45 m)"));
    }

    #[test]
    fn ground_found_late_or_lost_moves_the_eyes_by_degrees() {
        let mut h = Hold::NEW;
        let eye = v(0.0, 0.0, -0.3);
        let mut was = 0.0;
        for i in 0..12 {
            let l = h.step(seen(level(0.0), eye, State::Out), DT, i * DT_US);
            assert!(l >= was && l - was < 0.20, "{was} {l}");
            was = l;
        }
        assert!(eye.z + was > KEEP_M);
        for i in 12..30 {
            let l = h.step(seen(None, eye, State::Out), DT, i * DT_US);
            assert!(l <= was && was - l < 0.08, "{was} {l}");
            was = l;
        }
        assert_eq!(was, 0.0);
    }

    #[test]
    fn rolling_down_stairs_the_steps_are_not_felt_as_jumps() {
        let mut h = ready();
        let mut was: Option<f32> = None;
        for i in 0..90u64 {
            // 1 m/s down stairs of 0.17 m, the eyes in the steps; a look every other frame.
            let down = (i / 2 * 2) as f32 * DT;
            let step = -libm::floorf(down / 0.17) * 0.17;
            let z = -(i as f32) * DT + 0.05;
            let e = z + h.step(
                seen(level(step), v(0.0, 0.0, z), State::Lying),
                DT,
                i * DT_US,
            );
            if i > 30 {
                // (A step that goes down is gone to slowly, so the eyes are never in it.)
                assert!(e - step > KEEP_M - 0.01, "{i}: {}", e - step);
                assert!((e - was.unwrap()).abs() < 0.09, "{i}: {} {e}", was.unwrap());
            }
            was = Some(e);
        }
    }

    #[test]
    fn on_a_slope_the_hold_goes_along_with_it() {
        // 30 degrees up along x: the eyes go 1 m up it between two looks.
        let n = v(-0.5, 0.0, 0.866);
        let f = Floor::met(v(0.0, 0.0, 0.0), n).unwrap();
        let mut h = Hold::NEW;
        for i in 0..30 {
            let x = i as f32 * 0.02;
            let eye = v(x, 0.0, x * 0.577 - 0.1);
            let l = h.step(seen(Some(f), eye, State::Lying), DT, i * DT_US);
            if i > 5 {
                let over = (eye.z + l - f.height(eye)) * 0.866;
                assert!(over > KEEP_M && over < 0.25, "{over}");
            }
        }
        // Too steep, from below, or no number: no ground.
        assert!(Floor::met(v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.2)).is_none());
        assert!(Floor::met(v(0.0, 0.0, 0.0), v(0.0, 0.0, -1.0)).is_none());
        assert!(Floor::met(v(0.0, 0.0, f32::NAN), v(0.0, 0.0, 1.0)).is_none());
    }

    /// Level floors (x from, x to, height) and a wall at x (from there on solid up to 9 m).
    fn rays(
        floors: &[(f32, f32, f32)],
        wall: f32,
    ) -> impl FnMut(Vec3, Vec3) -> Option<(Vec3, Vec3)> + '_ {
        move |a, b| {
            if (a.z - b.z).abs() < 1e-6 {
                return (b.x >= wall).then(|| (v(wall, a.y, a.z), v(-1.0, 0.0, 0.0)));
            }
            floors
                .iter()
                .filter(|f| (f.0..f.1).contains(&a.x) && f.2 <= a.z && f.2 >= b.z)
                .max_by(|p, q| p.2.total_cmp(&q.2))
                .map(|f| (v(a.x, a.y, f.2), v(0.0, 0.0, 1.0)))
        }
    }

    #[test]
    fn the_ground_is_looked_for_under_the_body_and_then_under_the_eyes() {
        let z = |f: Option<Floor>| f.map(|f| f.at.z);
        let flat = [(-9.0, 9.0, 0.0), (-9.0, 9.0, 3.0)];
        // Upright, its place 1 m up; the floor above is none.
        let ped = v(0.0, 0.0, 1.0);
        assert_eq!(
            z(look(ped, 1.0, v(0.0, 0.1, 1.6), rays(&flat, 99.0))),
            Some(0.0)
        );
        // A ragdoll 13 cm in the floor.
        let sunk = v(0.0, 0.0, -0.13);
        assert_eq!(
            z(look(sunk, 0.1, v(0.4, 0.0, -0.3), rays(&flat, 99.0))),
            Some(0.0)
        );
        // The eyes over a kerb beside it, or in a wall: its own ground then.
        let kerb = [(-9.0, 0.3, 0.0), (0.3, 9.0, 0.2)];
        let lies = v(0.0, 0.0, 0.1);
        assert_eq!(
            z(look(lies, 0.0, v(0.5, 0.0, 0.1), rays(&kerb, 99.0))),
            Some(0.2)
        );
        assert_eq!(
            z(look(lies, 0.0, v(0.5, 0.0, 0.1), rays(&kerb, 0.3))),
            Some(0.0)
        );
        // Out over a roof's edge, or in the air: none.
        let roof = [(-9.0, 0.3, 10.0)];
        let edge = v(0.0, 0.0, 10.1);
        assert_eq!(look(edge, 0.0, v(0.5, 0.0, 10.0), rays(&roof, 99.0)), None);
        assert_eq!(
            look(v(0.0, 0.0, 20.0), 0.0, v(0.0, 0.0, 20.5), rays(&flat, 99.0)),
            None
        );
        assert_eq!(
            look(v(f32::NAN, 0.0, 0.0), 1.0, ped, rays(&flat, 99.0)),
            None
        );
    }

    #[test]
    fn a_fall_takes_the_eyes_down_but_not_up_and_down_with_the_body() {
        let mut c = Calm::NEW;
        let up = 0.6;
        assert_eq!(c.step(up, false, DT, 0), 0.0);
        let mut was = up;
        for i in 1..60u64 {
            // The body's own eye point goes round twice a second.
            let own = 0.6 * libm::cosf(i as f32 * DT * 12.5);
            let eye = own + c.step(own, true, DT, i * DT_US);
            // Down all the way, never fast, never up again.
            assert!(eye <= was + 1e-4 && was - eye <= CALM_MPS * DT + 1e-4);
            assert!(eye >= LYING_EYES_M - 1e-4);
            was = eye;
        }
        assert!((was - LYING_EYES_M).abs() < 0.02);
        // It gets up: back to the body's own height, and that is told once.
        for i in 60..240u64 {
            let eye = up + c.step(up, false, DT, i * DT_US);
            assert!((eye - was).abs() <= CALM_MPS * DT + 1e-4);
            was = eye;
        }
        assert!(!c.on() && was == up);
        assert!(c.said().is_some() && c.said().is_none());
        // No number: nothing is moved.
        assert_eq!(c.step(f32::NAN, true, DT, 0), 0.0);
    }

    #[test]
    fn a_look_reaches_the_hook_while_it_is_fresh_and_near() {
        let eye = v(1.0, 2.0, 3.3);
        let f = Floor::met(v(1.0, 2.1, 3.0), v(0.0, 0.6, 0.8));
        set_eye(Some(eye), 1.0, 0.0, f, 1_000_000);
        assert!(due(1_000_000).is_some_and(|(e, up)| e == eye && up == 1.0));
        set_floor(f, 1_000_000);
        // Near the ground it is looked for again soon; high over it, later.
        assert!(due(1_040_000).is_none() && due(1_050_000).is_some());
        set_eye(Some(eye + v(0.0, 0.0, 1.0)), 1.0, 0.0, f, 1_000_000);
        assert!(due(1_050_000).is_none() && due(1_200_000).is_some());
        assert_eq!(floor(eye, 1_100_000), f);
        assert_eq!(floor(eye + v(2.0, 0.0, 0.0), 1_100_000), None);
        assert_eq!(floor(eye, 1_000_001 + FRESH_US), None);
        set_eye(None, 1.0, 0.0, f, 1_100_000);
        assert!(due(1_300_000).is_none());
    }
}
