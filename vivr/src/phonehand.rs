//! The right hand as the phone comes out and goes away (`phone_hand_calm`): it goes over once.
//!
//! Run 53: "the hand has multiple twitches even after the phone appeared", on foot and in a car. The log
//! had nothing on the wrist then, but the code changes all of this in the one call in which the phone is
//! first seen out (phone.rs), about 0.3 s before it is in the hand, and again as it is seen away:
//!
//! - the wrist's turn: from the controller's own to the one with the screen to the eyes, and with it the
//!   wrist's place, which is counted back from the palm along the fingers;
//! - the fingers: from the controller's to the game's, in the middle of its own movement of taking the
//!   phone out;
//! - the bone that things in the hand hang from: from where a gun goes to where the game has it.
//!
//! So the turn goes over in [`TURN_US`], from what was last shown, and follows the controller all the
//! while ([`Turn`], on the hook calls). In a car, where the hand comes off the wheel, pose.rs brings it
//! over in the same time. The fingers and that bone go after the game's with a little delay while the
//! phone comes and goes, and are exactly the game's after that ([`posed`], in the pose).
//!
//! Whether that is all of what was seen is not known. So each time, for two seconds, the greatest steps
//! of the wrist from one pose to the next are kept in memory with what changed then, and told in one
//! line ([`tell`]). In the pose nothing is allocated, logged or waited for.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::layout::game::native_mesh as nm;
use viper_rt::math::Vec3;

use crate::grab::Cell;
use crate::head::{qmul, rotate, Xform};
use crate::pose::{self, Seq};

type Q = [f32; 4];
const SAME: Q = [0.0, 0.0, 0.0, 1.0];

/// The hand's turn goes over in this long (us): the handset is in the hand 0.27 s after the phone is
/// first seen out, at the earliest.
pub const TURN_US: u64 = 300_000;
/// Calls further apart than this (us) are no movement.
const GAP_US: u64 = 300_000;

/// The setting `phone_hand_calm`.
static ON: AtomicBool = AtomicBool::new(true);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn conj(q: Q) -> Q {
    [-q[0], -q[1], -q[2], q[3]]
}

/// Slow at both ends.
fn ease(x: f32) -> f32 {
    let x = if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        1.0
    };
    x * x * (3.0 - 2.0 * x)
}

/// A hand's fingers and thumb's side as one turn, and back.
const FINGERS: Vec3 = Vec3::new(1.0, 0.0, 0.0);
const THUMB: Vec3 = Vec3::new(0.0, 1.0, 0.0);

fn turn_of((along, thumb): (Vec3, Vec3)) -> Option<Q> {
    pose::frame_turn(FINGERS, THUMB, along, thumb).filter(|q| q.iter().all(|v| v.is_finite()))
}

fn ways_of(q: Q) -> (Vec3, Vec3) {
    (rotate(q, FINGERS), rotate(q, THUMB))
}

/// How far apart two turns are (degrees).
fn apart(a: Q, b: Q) -> f32 {
    let d: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
    2.0 * libm::acosf(d.abs().min(1.0)).to_degrees()
}

// --- The turn, on the hook calls -------------------------------------------------------------------

/// What turns the right hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Controller,
    /// The phone: its screen to the eyes.
    Screen,
    /// The phone as WAiNK's viewfinder: where the controller points.
    Aim,
}

/// For the pose: what turns the hand ([`By`], and one), and when that last changed on a hand that was
/// this mod's (us).
static BY: AtomicU32 = AtomicU32::new(0);
static CHANGED_US: AtomicU64 = AtomicU64::new(0);

/// The hand began to go over within [`TURN_US`] (pose.rs: off the wheel, or back to it).
pub fn going_over(now_us: u64) -> bool {
    let at = CHANGED_US.load(Ordering::Relaxed);
    on() && at != 0 && now_us.saturating_sub(at) < TURN_US
}

/// The right hand's turn from call to call.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    by: Option<By>,
    /// The hand was the controller's in the last call.
    given: bool,
    last_us: u64,
    /// It goes over since then (0: it does not), from this turn off the one it goes to, in the hand.
    since_us: u64,
    off: Q,
    shown: Option<Q>,
}

impl Turn {
    pub const NEW: Turn = Turn {
        by: None,
        given: false,
        last_us: 0,
        since_us: 0,
        off: SAME,
        shown: None,
    };

    /// The hand was the controller's in this call, or the game's (or on the wheel).
    pub fn given(&mut self, given: bool) {
        self.given = given;
    }

    /// One call: the hand's directions to be shown, `to` being those wanted `by` something.
    pub fn step(&mut self, by: By, to: (Vec3, Vec3), now_us: u64) -> (Vec3, Vec3) {
        let gap = now_us.saturating_sub(self.last_us) > GAP_US;
        self.last_us = now_us;
        let was = self.by.replace(by);
        if was != Some(by) {
            BY.store(by as u32 + 1, Ordering::Relaxed);
            CHANGED_US.store(now_us.max(1), Ordering::Relaxed);
        }
        let Some(want) = turn_of(to) else {
            (self.shown, self.since_us) = (None, 0);
            return to;
        };
        if gap || !self.given || !on() {
            self.since_us = 0;
        } else if let (true, Some(shown)) = (was.is_some_and(|w| w != by), self.shown) {
            // (Where it is shown now, so that a second change on the way is no step either.)
            self.off = qmul(conj(want), shown);
            self.since_us = now_us.max(1);
        }
        let gone = now_us.saturating_sub(self.since_us);
        if self.since_us == 0 || gone >= TURN_US {
            self.since_us = 0;
            self.shown = Some(want);
            return to;
        }
        let left = 1.0 - ease(gone as f32 / TURN_US as f32);
        let q = qmul(want, pose::part(self.off, left));
        self.shown = Some(q);
        ways_of(q)
    }
}

/// The right controller as the hook last had it: its place from the head and its turn (the world's axes).
#[derive(Clone, Copy)]
struct Held {
    have: u32,
    at: [f32; 3],
    q: Q,
}
static HELD: Seq<Held> = Seq::new(Held {
    have: 0,
    at: [0.0; 3],
    q: SAME,
});

/// Each hook call, for the log.
pub fn controller(at: Vec3, turn: Option<(Vec3, Vec3)>) {
    let q = turn.and_then(turn_of);
    HELD.write(Held {
        have: u32::from(q.is_some()),
        at: [at.x, at.y, at.z],
        q: q.unwrap_or(SAME),
    });
}

// --- The fingers and the bone that things hang from, in the pose -----------------------------------

/// What hangs from the hand goes after the game's with this delay (s), for this long (us) as the phone
/// comes out (the whole of its coming up) and as it goes away; over the last of it the delay ends.
const DELAY_S: f32 = 0.10;
const OUT_US: u64 = 1_500_000;
const AWAY_US: u64 = 700_000;
const END_US: u64 = 400_000;

/// How much of the way to the game's is gone in a call `dt` (s) after the last, `age` (us) after the
/// phone was first seen out, or away.
fn share(out: bool, age: u64, dt: f32) -> f32 {
    let most = if out { OUT_US } else { AWAY_US };
    if age >= most || !dt.is_finite() {
        return 1.0;
    }
    let delay = DELAY_S * ((most - age) as f32 / END_US as f32).min(1.0);
    1.0 - libm::expf(-dt.max(0.0) / delay.max(1e-4))
}

/// Part `f` of the way from one place of a bone to another.
fn between(a: Xform, b: Xform, f: f32) -> Xform {
    if f >= 1.0 {
        return b;
    }
    Xform {
        q: qmul(pose::part(qmul(b.q, conj(a.q)), f), a.q),
        t: a.t + (b.t - a.t) * f,
    }
}

const MOST: usize = 96;

/// The bones that hang from the hand, each after the one it hangs from.
#[derive(Clone, Copy)]
struct Bones {
    skel: usize,
    count: u32,
    hand: u16,
    n: usize,
    bone: [u16; MOST],
    parent: [u16; MOST],
}

impl Bones {
    const NONE: Bones = Bones {
        skel: 0,
        count: 0,
        hand: 0,
        n: 0,
        bone: [0; MOST],
        parent: [0; MOST],
    };

    /// `parents`: of each of `below`, in its order (under 0: none). Those that do not hang from the hand
    /// by bones of that list are left out.
    fn sort(&mut self, hand: u16, below: &[u16], parents: &[i32]) {
        (self.hand, self.n) = (hand, 0);
        // (No chain of bones is longer than that; each time through takes at least one step of each.)
        for _ in 0..16 {
            let before = self.n;
            for (b, p) in below.iter().zip(parents) {
                let Ok(p) = u16::try_from(*p) else { continue };
                let have = &self.bone[..self.n];
                if *b == hand || have.contains(b) || self.n >= MOST {
                    continue;
                }
                if p == hand || have.contains(&p) {
                    (self.bone[self.n], self.parent[self.n]) = (*b, p);
                    self.n += 1;
                }
            }
            if self.n == before {
                break;
            }
        }
    }
}

// --- What is kept for the log ----------------------------------------------------------------------

/// So long after the phone was seen out, or away, it is watched (us).
const WATCH_US: u64 = 2_000_000;
/// Poses nearer than this (us) are one picture's.
const SAME_PICTURE_US: u64 = 4_000;

const PHONE: u32 = 1;
const TURNED_BY: u32 = 2;
const WHOSE: u32 = 4;
const FADES: u32 = 8;
const TURNS: u32 = 16;
const SHORT: u32 = 32;

/// From one pose to the next: how far the wrist, its goal and the controller went (mm, degrees).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Step {
    /// After the phone was seen out, or away, and after the pose before (us; 0: no step).
    at: u64,
    dt: u64,
    wrist: [f32; 2],
    goal: [f32; 2],
    held: [f32; 2],
    what: u32,
}

/// The three greatest, the greatest first.
#[derive(Clone, Copy, Debug, Default)]
struct Top([Step; 3]);

impl Top {
    fn add(&mut self, s: Step, size: impl Fn(&Step) -> f32) {
        let Some(i) = self.0.iter().position(|o| size(o) < size(&s)) else {
            return;
        };
        self.0.copy_within(i..2, i + 1);
        self.0[i] = s;
    }
}

/// The greatest step of anything that hangs from the hand: of the game's, as it came, and as drawn.
#[derive(Clone, Copy, Debug, Default)]
struct Bend {
    deg: f32,
    mm: f32,
    bone: u16,
    at: u64,
}

impl Bend {
    fn add(&mut self, was: Xform, now: Xform, bone: u16, at: u64) {
        let (deg, mm) = (apart(was.q, now.q), (now.t - was.t).length() * 1000.0);
        if deg > self.deg {
            (self.deg, self.bone, self.at) = (deg, bone, at);
        }
        if mm > self.mm {
            self.mm = mm;
        }
    }
}

/// The hand in one pose: the wrist as drawn, its goal (in the character's axes), and what has the say.
#[derive(Clone, Copy)]
pub struct Posed {
    pub wrist: Xform,
    pub goal: Vec3,
    pub turn: Option<(Vec3, Vec3)>,
    /// How far over to this mod's the arm is, whose its goal is (pose.rs `OWNER`), and whether the arm
    /// is long enough.
    pub fade: f32,
    pub owner: u32,
    pub reached: bool,
}

#[derive(Clone, Copy)]
struct Before {
    us: u64,
    wrist: Xform,
    goal: Vec3,
    goal_q: Option<Q>,
    held: Option<Held>,
    by: u32,
    fade: f32,
    owner: u32,
}

/// One coming out or going away.
#[derive(Clone, Copy)]
struct Watched {
    since: u64,
    out: bool,
    poses: u32,
    far: Top,
    turned: Top,
    came: Bend,
    drawn: Bend,
    gone: [u32; 3],
}

impl Watched {
    const NEW: Watched = Watched {
        since: 0,
        out: false,
        poses: 0,
        far: Top([NO_STEP; 3]),
        turned: Top([NO_STEP; 3]),
        came: NO_BEND,
        drawn: NO_BEND,
        gone: [0; 3],
    };
}
const NO_STEP: Step = Step {
    at: 0,
    dt: 0,
    wrist: [0.0; 2],
    goal: [0.0; 2],
    held: [0.0; 2],
    what: 0,
};
const NO_BEND: Bend = Bend {
    deg: 0.0,
    mm: 0.0,
    bone: 0,
    at: 0,
};

const NO_BONE: Xform = Xform {
    q: SAME,
    t: Vec3::new(0.0, 0.0, 0.0),
};

struct State {
    bones: Bones,
    /// When the bones were last seen (us), as they came from the game and as drawn.
    last_us: u64,
    came: [Xform; MOST],
    drawn: [Xform; MOST],
    /// The phone was out in the last pose, and since when it is, or is not (0: no change was seen).
    out: bool,
    since: u64,
    before: Option<Before>,
    /// What is watched now, and what is over and waits to be told.
    now: Watched,
    over: Watched,
}

static STATE: Cell<State> = Cell::new(NOTHING);
const NOTHING: State = State {
    bones: Bones::NONE,
    last_us: 0,
    came: [NO_BONE; MOST],
    drawn: [NO_BONE; MOST],
    out: false,
    since: 0,
    before: None,
    now: Watched::NEW,
    over: Watched::NEW,
};

/// The end of the right arm's part of a pose, its fingers and all written: what hangs from the hand goes
/// after the game's while the phone comes out and goes away. `below`: the hand's bone and those that hang
/// from it; `armed`: a gun is in the hand (its bone is where it has to be at once).
///
/// # Safety
/// In the pose detour: `skel` lives, `buf` is its buffer of `n` bones.
pub unsafe fn posed(
    now: u64,
    out: bool,
    armed: bool,
    (skel, buf, n): (usize, usize, u32),
    (hand, below): (u16, &[u16]),
    p: Posed,
) {
    STATE.with(|s| {
        if s.bones.skel != skel || s.bones.count != n || s.bones.hand != hand {
            let mut parents = [-1i32; MOST];
            let below = &below[..below.len().min(MOST)];
            s.bones = Bones::NONE;
            if pose::parents_of(skel, n, below, &mut parents) {
                s.bones.sort(hand, below, &parents);
            }
            (s.bones.skel, s.bones.count, s.bones.hand) = (skel, n, hand);
            s.last_us = 0;
            s.before = None;
        }
        let dt = now.saturating_sub(s.last_us);
        let fresh = s.last_us != 0 && now >= s.last_us && dt < GAP_US;
        if out != s.out {
            s.out = out;
            s.since = if fresh { now } else { 0 };
            let gone = crate::handback::phone_gone();
            let mut look = now + WATCH_US;
            if s.now.since != 0 {
                s.over = Watched { gone, ..s.now };
                look = now;
            }
            LOOK_US.store(look.max(1), Ordering::Relaxed);
            s.now = Watched {
                since: now.max(1),
                out,
                ..Watched::NEW
            };
        }
        let age = now.saturating_sub(s.since);
        let watched = s.now.since != 0 && now.saturating_sub(s.now.since) < WATCH_US;
        let calm = on() && fresh && s.since != 0 && !armed;
        let part = if calm {
            share(out, age, dt as f32 * 1e-6)
        } else {
            1.0
        };
        let local = |b: u16| buf + usize::from(b) * nm::TRANSFORM_V_SIZE;
        let object = |b: u16| buf + (n as usize + 1 + usize::from(b)) * nm::TRANSFORM_V_SIZE;
        for i in 0..s.bones.n {
            let (b, parent) = (s.bones.bone[i], s.bones.parent[i]);
            if u32::from(b) >= n || u32::from(parent) >= n {
                continue;
            }
            let came = pose::rd_x(local(b));
            let mut drawn = came;
            if part < 1.0 {
                let x = between(s.drawn[i], came, part);
                if x.t.is_finite() && x.q.iter().all(|v| v.is_finite()) {
                    drawn = x;
                    // (Its parent is done already: the list is in that order.)
                    let up = pose::rd_x(object(parent));
                    pose::wr_x(local(b), drawn);
                    pose::wr_x(
                        object(b),
                        Xform {
                            q: qmul(up.q, drawn.q),
                            t: up.t + rotate(up.q, drawn.t),
                        },
                    );
                }
            }
            if watched && fresh && dt >= SAME_PICTURE_US {
                let at = now.saturating_sub(s.now.since);
                s.now.came.add(s.came[i], came, b, at);
                s.now.drawn.add(s.drawn[i], drawn, b, at);
            }
            (s.came[i], s.drawn[i]) = (came, drawn);
        }
        s.last_us = now;
        s.note(now, p, watched);
    });
}

impl State {
    fn note(&mut self, now: u64, p: Posed, watched: bool) {
        let mine = Before {
            us: now,
            wrist: p.wrist,
            goal: p.goal,
            goal_q: p.turn.and_then(turn_of),
            held: HELD.read().filter(|h| h.have != 0),
            by: BY.load(Ordering::Relaxed),
            fade: p.fade,
            owner: p.owner,
        };
        let Some(was) = self.before else {
            self.before = Some(mine);
            return;
        };
        let dt = now.saturating_sub(was.us);
        if dt < SAME_PICTURE_US {
            return;
        }
        self.before = Some(mine);
        if !watched || dt > GAP_US {
            return;
        }
        let w = &mut self.now;
        w.poses += 1;
        let both = |a: Option<Q>, b: Option<Q>| a.zip(b).map_or(0.0, |(a, b)| apart(a, b));
        let at = now.saturating_sub(w.since);
        let held = mine.held.zip(was.held).map_or([0.0; 2], |(a, b)| {
            let d = [0, 1, 2].map(|i| a.at[i] - b.at[i]);
            [
                Vec3::new(d[0], d[1], d[2]).length() * 1000.0,
                apart(a.q, b.q),
            ]
        });
        let bit = |on: bool, bit: u32| if on { bit } else { 0 };
        let step = Step {
            at,
            dt,
            wrist: [
                (mine.wrist.t - was.wrist.t).length() * 1000.0,
                apart(mine.wrist.q, was.wrist.q),
            ],
            goal: [
                (mine.goal - was.goal).length() * 1000.0,
                both(mine.goal_q, was.goal_q),
            ],
            held,
            // (The pose before was the last without the phone, or with it.)
            what: bit(w.poses == 1, PHONE)
                | bit(mine.by != was.by, TURNED_BY)
                | bit(mine.owner != was.owner, WHOSE)
                | bit(mine.fade != was.fade, FADES)
                | bit(going_over(now), TURNS)
                | bit(!p.reached, SHORT),
        };
        w.far.add(step, |s| s.wrist[0]);
        w.turned.add(step, |s| s.wrist[1]);
    }
}

// --- The line --------------------------------------------------------------------------------------

const LINES: u32 = 60;
/// When there may be something to tell (us; 0: nothing is watched). Without it [`STATE`] would be held
/// by the home thread now and then while a pose wants it.
static LOOK_US: AtomicU64 = AtomicU64::new(0);

/// Each timer run with VR on (home thread): the line of what is over.
pub fn tell(now_us: u64) {
    static TOLD: AtomicU32 = AtomicU32::new(0);
    let look = LOOK_US.load(Ordering::Relaxed);
    if look == 0 || now_us < look {
        return;
    }
    let ready = STATE.with(|s| {
        if s.now.since != 0 && now_us.saturating_sub(s.now.since) >= WATCH_US {
            s.over = s.now;
            s.over.gone = crate::handback::phone_gone();
            s.now.since = 0;
        }
        // (Cut short by the next one, which goes on: that one is looked for when it is over.)
        let next = match s.now.since {
            0 => 0,
            since => since + WATCH_US,
        };
        LOOK_US.store(next, Ordering::Relaxed);
        let over = s.over;
        s.over.since = 0;
        (over.since != 0).then_some(over)
    });
    if let Some(w) = ready.flatten() {
        if TOLD.fetch_add(1, Ordering::Relaxed) < LINES {
            viper::log!("{}", line(&w));
        }
    }
}

fn line(w: &Watched) -> String {
    let mut line = format!(
        "vr phone hand: phone_hand_calm={}, the phone {}: {} poses; the wrist's greatest steps (its goal's, the controller's):",
        on(),
        if w.out { "came out" } else { "went away" },
        w.poses
    );
    for (name, top) in [("far", &w.far), ("turned", &w.turned)] {
        line += &format!(" {name}");
        for s in top.0.iter().filter(|s| s.dt != 0) {
            line += &format!(
                " +{} ms {:.0} mm {:.0} deg ({:.0} mm {:.0} deg, {:.0} mm {:.0} deg) in {} ms{};",
                s.at / 1000,
                s.wrist[0],
                s.wrist[1],
                s.goal[0],
                s.goal[1],
                s.held[0],
                s.held[1],
                s.dt / 1000,
                what(s.what)
            );
        }
    }
    for (name, b) in [("the game's own", &w.came), ("as drawn", &w.drawn)] {
        line += &format!(
            " | fingers and prop bone, {name}: {:.0} deg at most (bone {}, +{} ms), {:.0} mm",
            b.deg,
            b.bone,
            b.at / 1000,
            b.mm
        );
    }
    line += &match w.gone {
        [0, ..] => String::from(" | nothing of the hand was moved after the pose"),
        [n, mm, bone] => {
            format!(" | AFTER THE POSE the game moved what hangs from the hand {n} times, {mm} mm at most, bone {bone} first")
        }
    };
    line
}

fn what(bits: u32) -> String {
    let mut s = String::new();
    for (bit, name) in [
        (PHONE, "the phone seen"),
        (TURNED_BY, "what turns the hand"),
        (WHOSE, "whose hand it is"),
        (FADES, "the arm's own blend"),
        (TURNS, "going over"),
        (SHORT, "the arm too short"),
    ] {
        if bits & bit != 0 {
            s += if s.is_empty() { " [" } else { ", " };
            s += name;
        }
    }
    if !s.is_empty() {
        s.push(']');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 33_000;

    /// A hand turned this far (degrees) round the upright.
    fn at(deg: f32) -> (Vec3, Vec3) {
        let (s, c) = (libm::sinf(deg.to_radians()), libm::cosf(deg.to_radians()));
        (Vec3::new(c, s, 0.0), Vec3::new(-s, c, 0.0))
    }

    fn deg_of((along, thumb): (Vec3, Vec3)) -> f32 {
        assert!(along.dot(thumb).abs() < 1e-3 && along.z.abs() < 1e-3);
        libm::atan2f(along.y, along.x).to_degrees()
    }

    #[test]
    fn the_hand_turns_over_once_and_follows_the_controller_meanwhile() {
        let (mut t, mut now) = (Turn::NEW, 1_000_000u64);
        for _ in 0..10 {
            assert_eq!(t.step(By::Controller, at(10.0), now), at(10.0));
            t.given(true);
            now += DT;
        }
        // The phone, 90 degrees further, and the hand moves 1 degree a call.
        let (mut last, mut steps) = (10.0, [0.0f32; 20]);
        for (i, step) in steps.iter_mut().enumerate() {
            let d = deg_of(t.step(By::Screen, at(100.0 + i as f32), now));
            (*step, last) = (d - last, d);
            now += DT;
        }
        assert!((last - 119.0).abs() < 0.1, "{last}");
        assert!(steps[0].abs() < 0.1, "{steps:?}");
        // Always onwards, never more than a fifth of it at once, over in 0.3 s.
        assert!(
            steps[1..].iter().all(|d| *d > 0.5 && *d < 18.0),
            "{steps:?}"
        );
        assert!(steps[11..].iter().all(|d| (*d - 1.0).abs() < 0.1));
    }

    #[test]
    fn a_change_on_the_way_is_no_step_and_a_hand_not_ours_waits_for_nothing() {
        let (mut t, mut now) = (Turn::NEW, 1_000_000u64);
        t.step(By::Controller, at(0.0), now);
        t.given(true);
        let mut last = 0.0;
        for i in 0..30 {
            now += DT;
            // Out, and away again 0.13 s later.
            let (by, to) = if i < 4 {
                (By::Screen, 80.0)
            } else {
                (By::Controller, 0.0)
            };
            let d = deg_of(t.step(by, at(to), now));
            assert!((d - last).abs() < 16.0, "{i}: {last} to {d}");
            last = d;
        }
        assert!(last.abs() < 0.1);
        // On the wheel before: at once, pose.rs brings it over.
        t.given(false);
        now += DT;
        assert_eq!(t.step(By::Screen, at(80.0), now), at(80.0));
    }

    #[test]
    fn what_hangs_from_the_hand_ends_at_the_games_own() {
        let dt = DT as f32 * 1e-6;
        for (out, most) in [(true, OUT_US), (false, AWAY_US)] {
            // A finger that the game moves at once.
            let to = Xform {
                q: [0.0, 0.0, 0.6, 0.8],
                t: Vec3::new(0.03, 0.0, 0.0),
            };
            let (mut x, mut age, mut most_deg) = (NO_BONE, 0, 0.0f32);
            while age < most {
                let y = between(x, to, share(out, age, dt));
                most_deg = most_deg.max(apart(x.q, y.q));
                (x, age) = (y, age + DT);
            }
            assert!(most_deg < apart(SAME, to.q) * 0.4, "{most_deg}");
            assert!(apart(x.q, to.q) < 0.2 && (x.t - to.t).length() < 1e-4);
            assert_eq!(share(out, most, dt), 1.0);
            assert_eq!(between(x, to, 1.0), to);
        }
    }

    #[test]
    fn the_bones_come_after_what_they_hang_from() {
        let mut b = Bones::NONE;
        // The hand is 5; 9 hangs from 12, 12 from 7, 7 from the hand; 30 from something else.
        let below = [5, 7, 9, 12, 30, 31];
        b.sort(5, &below, &[2, 5, 12, 7, 3, -1]);
        assert_eq!(&b.bone[..b.n], &[7, 12, 9]);
        assert_eq!(&b.parent[..b.n], &[5, 7, 12]);
    }

    #[test]
    fn the_step_as_the_phone_is_seen_is_kept_and_one_after_a_pause_is_not() {
        let mut s = NOTHING;
        let pose = |mm: f32| Posed {
            wrist: Xform {
                q: SAME,
                t: Vec3::new(mm * 1e-3, 0.0, 0.0),
            },
            goal: Vec3::new(mm * 1e-3, 0.0, 0.0),
            turn: None,
            fade: 1.0,
            owner: 1,
            reached: true,
        };
        // Before the phone nothing is kept, however far the hand goes.
        s.note(1_000_000, pose(0.0), false);
        s.note(1_033_000, pose(200.0), false);
        assert_eq!(s.now.poses, 0);
        s.now.since = 1_066_000;
        s.note(1_066_000, pose(250.0), true);
        // The same picture posed again, and the next one.
        s.note(1_067_000, pose(250.0), true);
        s.note(1_099_000, pose(260.0), true);
        // And a pause.
        s.note(1_600_000, pose(900.0), true);
        let far = s.now.far.0;
        assert_eq!(s.now.poses, 2);
        assert!((far[0].wrist[0] - 50.0).abs() < 0.1 && far[0].what & PHONE != 0);
        assert!((far[1].wrist[0] - 10.0).abs() < 0.1 && far[1].what & PHONE == 0);
        assert_eq!(far[2], NO_STEP);
    }

    #[test]
    fn the_greatest_steps_are_kept_and_told_with_what_changed() {
        let mut top = Top::default();
        for (i, mm) in [3.0, 40.0, f32::NAN, 7.0, 12.0, 1.0]
            .into_iter()
            .enumerate()
        {
            let s = Step {
                at: i as u64 * 33_000,
                dt: 33_000,
                wrist: [mm, 2.0],
                what: if i == 1 { PHONE | TURNED_BY } else { 0 },
                ..NO_STEP
            };
            if mm.is_finite() {
                top.add(s, |s| s.wrist[0]);
            }
        }
        assert_eq!(top.0.map(|s| s.wrist[0]), [40.0, 12.0, 7.0]);
        let w = Watched {
            since: 1,
            out: true,
            far: top,
            ..Watched::NEW
        };
        let text = line(&w);
        assert!(
            text.contains("+33 ms 40 mm 2 deg (0 mm 0 deg, 0 mm 0 deg) in 33 ms [the phone seen, what turns the hand];"),
            "{text}"
        );
        assert!(text.contains("nothing of the hand was moved after the pose"));
        let w = Watched {
            gone: [4, 110, 378],
            ..w
        };
        assert!(line(&w).contains("4 times, 110 mm at most, bone 378"));
    }
}
