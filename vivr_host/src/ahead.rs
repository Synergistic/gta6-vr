//! (0.5.125) `move_between = true`: the game's last picture as it would look a part of a picture later, for the
//! headset frames the game gives nothing new for (`xr_between.rs`).
//!
//! Made from that one picture, its depth, and the game's motion to the one before; never from two pictures
//! blended, so nothing is seen twice:
//!
//! * What stands still (its motion is what the two cameras say) goes where the later camera sees it. That
//!   camera is this picture's, moved on as the body or the car moved it, and with the place the head has
//!   really been at since. The turn of the head is left alone: the headset does that, to the picture's own pose.
//! * What moves by itself goes on as it went.
//! * What is near and moves by itself (arms, gun, the car round the player) stays as it is, but with `"all"`
//!   ([`Later::held`]). In recordings of driving the cabin nods by up to 10 depth points a picture against the
//!   street: moved on it is nearer to the next picture, but small faults show along its edges.
//! * Where a near thing went from, what is beside the gap shows.
//! * The shadow of what moves by itself lies on the ground, which does not: it goes along where the two last
//!   pictures show that it did ([`Later::shadows`]). For that a small copy of each picture is kept until the next.
//! * Or, where it is known, what was seen there before the near thing came ([`Later::past`]): the one place where a
//!   part of the picture is older than the last one.
//! * (0.5.131) With `"wait"` the later picture lies between the two last ones: what the newest does not show of it, as it
//!   is behind something there or has left it at its rim, is taken from the one before, moved on to the same
//!   moment ([`Pair::from_before`]; `wait_older`). Each point still is of one picture.
//! * (0.5.131) Bullet holes and cracks in a window of the car round the player go with that car ([`Later::glass`];
//!   `move_glass`): the game's motion is wrong for them.
//! * (0.5.133) The street right beside somebody does not go along with them ([`Later::outlines`]; `move_outlines`): the
//!   picture before tells it from their soft edge.
//! * (0.5.134) What both pictures have too near to somebody's outline is taken all the same where it is not right beside
//!   it, before it is guessed ([`Later::again`]; `move_again`).
//! * (0.5.134) Near things that go by faster than is looked for (a lamp post beside a car: 170 depth points) are told for
//!   each tile they come to lie on ([`Later::passing`]; `move_passing`).
//! * The strands of loose hair each say another way: they go on together ([`Later::hair`]), or the hair breaks up.
//!
//! [`Pair`] is two pictures in a row and what may be done with them, [`Clock`] which moment a headset
//! frame shows. The work on the card is in `ahead.hlsl`, passes into textures of our own; the eyes' pictures are
//! then drawn from those as from the game's. Any doubt: nothing is moved, and the last picture stays.

use std::mem::ManuallyDrop;
use std::sync::mpsc::{Receiver, TryRecvError};

use windows::core::{s, Interface, PCSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::cam::{self, same_shot, Cam};
use crate::capture::{transition, view_aspect, Frame};
use crate::depth::{motion_view_format, Depth};
use crate::math::{rotate, Pose};
use crate::{log, render};

type V3 = [f32; 3];
type M3 = [V3; 3];

/// A body (or car) that turned more than this from one picture to the next did not turn so: a snap turn.
const TURN_MOST_DEG: f32 = 8.0;
/// But one that turned the same way in the picture before, by about as much, is turning fast: the game's own
/// turn with the stick goes by up to 9.5 degrees a picture at 32 a second (run 46).
const TURN_GOES_ON_DEG: f32 = 15.0;
/// By no less than this part of what it turned now, and round no other axis than this (cosine).
const GOES_ON_LEAST: f32 = 0.5;
const GOES_ON_AXIS: f32 = 0.95;
/// The whole view, the head's own turn with it, goes no further then (cosine: 30 degrees), nor its place (m).
const GOES_ON_VIEW: f32 = 0.866;
const GOES_ON_WAY_M: f32 = 1.0;
/// A car at over 55 m/s goes further in a picture (m) than `same_shot` takes for anything but a jump. One that
/// went so in the picture before too, by about as much for each headset frame (this part more or less) and the
/// same way, is fast: 400 km/h at 25 pictures a second. (`cam::way` tells no more than 5 m from the game's own
/// jump of all places.)
const FAST_WAY_M: f32 = 4.5;
const FAST_OTHER: f32 = 0.5;
/// A turn of the body smaller than this (degrees, from none of it to all of it) is the numbers' own noise.
const TURN_LEAST_DEG: [f32; 2] = [0.05, 0.15];
/// The head does not go further than this (m) between a picture and the next.
const HEAD_MOST_M: f32 = 0.3;
/// With `true`, things nearer than this (m) that move by themselves stay as they are.
const HELD_M: f32 = 1.0;
/// Pictures: what stands still is moved on by no more than this (the cameras tell it well), and what moves by
/// itself by no more than that (it may turn or brake).
const AHEAD_MOST: f32 = 2.0;
/// A turn of the body is moved on by no more than this (degrees): the strip it brings into view is not in the
/// picture, and in recordings things beside edges begin to tear between 9 and 12.
const TURN_AHEAD_DEG: f32 = 9.0;
const OWN_AHEAD_MOST: f32 = 1.5;
/// And back by no more than one: until there its motion says where all was.
const BACK_MOST: f32 = 1.0;
/// Headset frames between two pictures of the game: more is no steady game.
const FRAMES_MOST: u32 = 12;

/// Why nothing is told over a snap turn.
const AT_ONCE: &str = "the body turned at once";

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn less(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

/// `m` (rows) times `v`.
fn times(m: &M3, v: V3) -> V3 {
    m.map(|r| dot(r, v))
}

/// A picture of the game: the camera it was drawn with and the head pose that camera was made from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub cam: Cam,
    pub head: Pose,
    /// The head pose's number: two more for each headset frame.
    pub seq: u32,
}

impl Seen {
    /// The camera's axes in the world: right, up, back.
    fn axes(&self) -> M3 {
        let m = &self.cam.m;
        [
            [m[0], m[1], m[2]],
            [m[8], m[9], m[10]],
            [-m[4], -m[5], -m[6]],
        ]
    }

    #[cfg(test)]
    fn place(&self) -> V3 {
        [self.cam.m[12], self.cam.m[13], self.cam.m[14]]
    }

    /// The head's axes in the room.
    fn head_axes(&self) -> M3 {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| rotate(self.head.q, e))
    }

    /// How the room stands in the world (rows): what the body or the car turns.
    fn body(&self) -> M3 {
        let (c, h) = (self.axes(), self.head_axes());
        std::array::from_fn(|r| std::array::from_fn(|k| (0..3).map(|i| c[i][r] * h[i][k]).sum()))
    }
}

/// A camera seen from another (rows right, up, back, with the way between them in the last column).
type Rows = [[f32; 4]; 3];

/// What is at a place seen from the axes `from` is, seen from `to`, at the rows times that place; `way`: from
/// `to`'s place to `from`'s.
fn seen_from(from: &M3, to: &M3, way: V3) -> Rows {
    std::array::from_fn(|i| {
        let r = |j: usize| dot(from[j], to[i]);
        [r(0), r(1), r(2), dot(way, to[i])]
    })
}

/// A turn by `angle` (radians) round `axis` (of length 1), as rows.
fn turn(axis: V3, angle: f32) -> M3 {
    let (s, c) = angle.sin_cos();
    let [x, y, z] = axis;
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// Two pictures in a row of the same view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pair {
    now: Seen,
    before: Rows,
    turned: Rows,
    /// From one to the next: the body's turn (round, and by how much) and its way in the world.
    axis: V3,
    angle: f32,
    way: V3,
    /// The camera's way in the world, the head's own in it: yours.
    went: V3,
    /// (0.5.135) How wide the view is beside that of the picture before (1: alike; `turnwide.rs`).
    grown: f32,
    /// The camera goes on round what it turns about, not straight on (and [`Later::past`]).
    pub round: bool,
}

/// `move_corners`: where what fills a gap is told by what lands at both its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Corners {
    Off = 0,
    /// Beside what is a metre away or farther: cars, people, walls.
    On = 1,
    /// Beside the pillars and the mirror of the car you drive too.
    Car = 2,
}

/// The later picture's camera, and the pose it is shown with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Later {
    rows: Rows,
    part: f32,
    pub pose: Pose,
    /// What is near and moves by itself stays as it is.
    pub held: bool,
    /// Shadows go with what throws them, and a wheel that turns with its car.
    pub shadows: bool,
    /// With `shadows`, they go as far over the ground as what throws them does, in metres.
    pub on_road: bool,
    /// With `shadows`, your own shadow goes as you do, though nothing that throws it is in the picture.
    pub my_shadow: bool,
    /// Where the points of a thing go all ways, as in loose hair, they go on together.
    pub hair: bool,
    /// What comes out from behind a near thing is what was seen there in pictures before.
    pub past: bool,
    /// What fills a gap beside a near thing is told by what lands at both ends of the gap, not by what was seen
    /// there; and with `past`, what lies well behind a thing that moves by itself is what was seen there before.
    pub corners: Corners,
    /// (0.5.131) Marks on the windows of the car you drive go with it, where the picture before is there too.
    pub glass: bool,
    /// (0.5.136) And in the picture's depth they lie on the street behind them (`stereo_glass`).
    pub flat_marks: bool,
    /// (0.5.133) The street beside a near thing goes its own way right up to it, where the picture before is there.
    pub outlines: bool,
    /// (0.5.134) What neither picture would give, as something nearer is close by there, is asked for once more, more
    /// kindly, before it is guessed. Where the picture before is there.
    pub again: bool,
    /// (0.5.134) Near things that go by very fast are there too.
    pub passing: bool,
    /// (0.5.135) How sharply the colours are read between pixels: 0.5 as always, up to 1 (`move_crisp`).
    pub crisp: f32,
}

impl Pair {
    /// `Err`: why nothing can be told of what comes after them.
    pub(crate) fn of(then: Seen, now: Seen) -> Result<Pair, &'static str> {
        Self::within(then, now, TURN_MOST_DEG, false)
    }

    /// The same where `of` tells nothing as the camera went too far, `earlier` being the picture before `then`:
    /// what goes on as fast as before is no jump.
    pub(crate) fn fast(earlier: Seen, then: Seen, now: Seen) -> Result<Pair, &'static str> {
        let pair = Self::within(then, now, TURN_MOST_DEG, true)?;
        Self::within(earlier, then, TURN_MOST_DEG, true)?;
        let a_frame = |a: &Seen, b: &Seen| {
            let frames = (b.seq.wrapping_sub(a.seq) / 2) as f32;
            cam::way(&a.cam.m, &b.cam.m).map(|v| v / frames)
        };
        let (was, is) = (a_frame(&earlier, &then), a_frame(&then, &now));
        let other = less(is, was);
        if dot(other, other) > FAST_OTHER * FAST_OTHER * dot(was, was) {
            return Err("the camera jumped");
        }
        Ok(pair)
    }

    /// The same where `of` tells nothing, `earlier` being the picture before `then`: a turn that goes on is no
    /// jump.
    pub(crate) fn going_on(earlier: Seen, then: Seen, now: Seen) -> Result<Pair, &'static str> {
        let pair = Self::within(then, now, TURN_GOES_ON_DEG, false)?;
        let last = Self::within(earlier, then, TURN_GOES_ON_DEG, false)?;
        if last.angle < GOES_ON_LEAST * pair.angle || dot(last.axis, pair.axis) < GOES_ON_AXIS {
            return Err(AT_ONCE);
        }
        Ok(pair)
    }

    fn within(then: Seen, now: Seen, most_deg: f32, fast: bool) -> Result<Pair, &'static str> {
        let (a, b) = (&then.cam, &now.cam);
        if !(a.sane() && b.sane()) {
            return Err("no camera of the picture or of the one before");
        }
        if (a.fov_deg - b.fov_deg).abs() > 0.1
            || !(a.aspect > 0.1 && b.aspect > 0.1)
            || (0..2).any(|k| (a.shift[k] - b.shift[k]).abs() > 0.001)
            || (a.near - b.near).abs() > 1e-4
        {
            return Err("the view changed its shape");
        }
        let step = cam::way(&a.m, &b.m);
        // (`same_shot` has room for the head's turn or a fast one of the body, not for both.)
        let both = most_deg > TURN_MOST_DEG
            && dot(then.axes()[2], now.axes()[2]) > GOES_ON_VIEW
            && dot(step, step) < GOES_ON_WAY_M * GOES_ON_WAY_M;
        let fast = fast
            && dot(then.axes()[2], now.axes()[2]) > 0.95
            && dot(step, step) < FAST_WAY_M * FAST_WAY_M;
        if !(both || fast || same_shot(a, b)) {
            return Err("the camera jumped");
        }
        let frames = now.seq.wrapping_sub(then.seq) / 2;
        if !(1..=FRAMES_MOST).contains(&frames) {
            return Err("not two pictures in a row");
        }
        let (body_then, body) = (then.body(), now.body());
        // From one body to the other: `body` times `body_then` turned back.
        let d: M3 = std::array::from_fn(|r| std::array::from_fn(|k| dot(body[r], body_then[k])));
        let w = [d[2][1] - d[1][2], d[0][2] - d[2][0], d[1][0] - d[0][1]];
        let sine = dot(w, w).sqrt() * 0.5;
        let angle = sine.atan2((d[0][0] + d[1][1] + d[2][2] - 1.0) * 0.5);
        if !angle.is_finite() || angle.to_degrees() > most_deg {
            return Err(AT_ONCE);
        }
        let [none, all] = TURN_LEAST_DEG;
        let counts = ((angle.to_degrees() - none) / (all - none)).clamp(0.0, 1.0);
        let axis = if sine > 1e-7 {
            w.map(|v| v * 0.5 / sine)
        } else {
            [0.0, 0.0, 1.0]
        };
        let head = times(&body, less(now.head.p, then.head.p));
        // The view grows wider while the head turns fast (`turnwide.rs`): a place in the one before is then a
        // part of another width.
        let wider = |mut rows: Rows| {
            rows[0] = rows[0].map(|v| v * b.aspect / a.aspect);
            rows
        };
        Ok(Pair {
            now,
            before: wider(seen_from(&now.axes(), &then.axes(), step)),
            turned: wider(seen_from(&now.head_axes(), &then.head_axes(), [0.0; 3])),
            axis,
            angle: angle * counts,
            way: less(step, head),
            went: step,
            grown: b.aspect / a.aspect,
            round: true,
        })
    }

    /// How far you went along the ground from the one to the other, in the newer camera's axes: so far goes your shadow.
    fn along_ground(&self) -> V3 {
        let [x, y, _] = self.went;
        self.now.axes().map(|a| dot(a, [x, y, 0.0]))
    }

    /// How far the camera goes in `part` of a picture. One that turns goes round in a circle, as the last way
    /// was a part of: straight on it came out of it by 2 cm a picture (third person, 5 degrees a picture, 2.5 m
    /// off), and the ground near by jumped back by 5 pixels and more with each new picture.
    fn way_on(&self, part: f32) -> V3 {
        let half = self.angle * 0.5;
        if !self.round || half < 1e-4 {
            return self.way.map(|w| w * part);
        }
        let up = self.axis.map(|a| a * dot(self.axis, self.way));
        let round = turn(self.axis, half * (part + 1.0));
        let flat = times(&round, less(self.way, up));
        let far = (half * part).sin() / half.sin();
        std::array::from_fn(|i| up[i] * part + flat[i] * far)
    }

    /// The camera `part` of a picture later, the head then being at `head`.
    pub(crate) fn later(&self, part: f32, head: V3) -> Option<Later> {
        let went = less(head, self.now.head.p);
        if dot(went, went) > HEAD_MOST_M * HEAD_MOST_M
            || !(head.iter().all(|v| v.is_finite()) && part.is_finite())
        {
            return None;
        }
        let most = TURN_AHEAD_DEG.to_radians() / self.angle.max(1e-3);
        let part = part.clamp(-most, most);
        let turn = turn(self.axis, self.angle * part);
        let axes = self.now.axes();
        let to = axes.map(|a| times(&turn, a));
        let by_head = times(&turn, times(&self.now.body(), went));
        // (From the later camera's place back to this one's.)
        let on = self.way_on(part);
        let way: V3 = std::array::from_fn(|i| -(on[i] + by_head[i]));
        Some(Later {
            rows: seen_from(&axes, &to, way),
            part,
            held: true,
            shadows: true,
            on_road: false,
            my_shadow: false,
            hair: true,
            past: self.round,
            corners: Corners::On,
            glass: false,
            flat_marks: false,
            outlines: false,
            again: false,
            passing: false,
            crisp: 0.5,
            pose: Pose {
                q: self.now.head.q,
                p: head,
            },
        })
    }

    /// (0.5.131) The same later moment from the picture before, `then` being that one's pair: what its camera's rows
    /// are (as `Later::rows`), how its head has turned until this picture (the later one is turned as this one), and
    /// how much later than it the moment is. Straight from camera to camera: exact for what stands still.
    fn from_before(&self, then: &Pair, later: &Later) -> (Rows, Rows, f32) {
        let (a, b) = (&then.now, &self.now);
        let back = cam::way(&a.cam.m, &b.cam.m).map(|v| -v);
        let to_this = seen_from(&a.axes(), &b.axes(), back);
        let rows = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let r = &later.rows[i];
                let sum: f32 = (0..3).map(|k| r[k] * to_this[k][j]).sum();
                sum + if j == 3 { r[3] } else { 0.0 }
            })
        });
        let headed = seen_from(&a.head_axes(), &b.head_axes(), [0.0; 3]);
        (rows, headed, 1.0 + later.part)
    }

    pub(crate) fn head(&self) -> V3 {
        self.now.head.p
    }
}

/// Which moment of the game a headset frame shows, so that all goes on by the same step in each.
///
/// The game's pictures come unevenly (at 40 a second 2, 2 and 3 headset frames apart), and so do the numbers of
/// their head poses; but what moves in them goes on by nearly the same step from each to the next (a taxi in a
/// recording at 33 a second: 0.212, 0.214, 0.215, 0.217 m, with 3, 3, 3 and 2 headset frames between). So the
/// pictures are laid on an even line of time, which follows their numbers slowly, and a headset frame shows the
/// moment that is always the same while before its own (`lag`): a little before the picture it has, or after it.
/// Any other step is seen twice by an eye that follows the thing.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Clock {
    /// The newest picture, and the number of its head pose.
    stamp: u32,
    seq: u32,
    /// Pictures since the line began (0: there is none).
    count: u32,
    /// Where the picture is on the line: headset frames after its head pose.
    off: f32,
    /// Headset frames from one picture to the next, and from the one before to this one.
    period: f32,
    step: f32,
    lag: f32,
    /// How much later than that the world is shown (headset frames; `wait_for`).
    wait: f32,
    /// How old the last pictures were when they came, from their places on the line.
    ages: [f32; Clock::KEPT],
    /// (0.5.131, `wait_even`) The lag comes back fast from far off.
    pub even: bool,
}

impl Clock {
    const KEPT: usize = 32;
    /// How much of a picture's distance from where it was to be moves the line, and its period.
    const FOLLOW: [f32; 2] = [0.15, 0.01];
    /// The same for the first pictures (the period: until it is about known).
    const AT_FIRST: (u32, f32) = (20, 0.05);
    /// Nearer than this (headset frames) it is the uneven count; what is over is a picture that took longer.
    const UNEVEN: f32 = 1.0;
    /// The lag changes by no more than this a picture, which nobody sees.
    const LAG_STEP: f32 = 0.03;
    /// But where the last few pictures (this many) say that it is off by more than this (headset frames), it goes there
    /// as the wait does. After a menu the first pictures come 4 headset frames older than the later ones (run 58): for
    /// 5 to 20 s then the moment to show lay before both pictures there were, and each was shown as one that stands.
    /// (0.5.135) In a fast look up and down (run 63) the game's queue grew by a picture and shrank again every second or
    /// so, and pictures came 3 to 5 headset frames later for a few of them. The lag had gone there by the time they came
    /// sooner again: now it was the moment that lay before both pictures, for up to a second, and a tenth of the pictures
    /// was never shown. So it goes later only where most of the last `LATELY[1]` say so too, and comes back after `LATELY[0]`,
    /// twice as fast.
    const LATELY: [usize; 2] = [5, 31];
    const LAG_FAR: f32 = 1.0;
    /// The wait changes by no more than this each headset frame: the world goes by a tenth slower or faster.
    const WAIT_STEP: f32 = 0.1;
    /// And it is never longer (under 15 pictures a second some of what comes next is told again).
    const WAIT_MOST: f32 = 5.0;
    /// Older pictures, or more of them left out, are a stop: the line begins anew.
    const AGE_MOST: u32 = 63;
    const LEFT_OUT_MOST: u32 = 8;
    /// A picture that came early by less than this (headset frames) is shown.
    const EARLY: f32 = 0.15;

    /// The picture `stamp` of the game, drawn with the head pose `seq`, is first shown in the headset frame of the
    /// head pose `now`.
    pub(crate) fn picture(&mut self, stamp: u32, seq: u32, now: u32) {
        let age = now.wrapping_sub(seq) / 2;
        let (on, frames) = (
            stamp.wrapping_sub(self.stamp),
            seq.wrapping_sub(self.seq) / 2,
        );
        if age > Self::AGE_MOST {
            (self.count, self.wait) = (0, 0.0);
            return;
        }
        if self.count > 0 && on == 0 {
            return; // (Told twice: the line has it.)
        }
        let goes_on = (1..=Self::LEFT_OUT_MOST).contains(&on) && frames <= Self::AGE_MOST;
        if self.count == 0 || !goes_on {
            let period = if self.count == 0 { 3.0 } else { self.period };
            *self = Clock {
                period,
                step: period,
                even: self.even,
                ..Default::default()
            };
        } else {
            let to_be = self.off + self.period * on as f32 - frames as f32;
            let near = (-to_be).clamp(-Self::UNEVEN, Self::UNEVEN);
            let moved = Self::FOLLOW[0] * near + (-to_be - near);
            let (first, fast) = Self::AT_FIRST;
            let follow = if self.count < first {
                fast
            } else {
                Self::FOLLOW[1]
            };
            self.off = to_be + moved;
            self.period = (self.period + follow * near).clamp(0.9, 12.0);
            self.step = (self.period + moved).max(0.5 * self.period);
        }
        (self.stamp, self.seq) = (stamp, seq);
        self.ages[self.count as usize % Self::KEPT] = age as f32 - self.off;
        self.count = self.count.wrapping_add(1).max(1);
        let n = (self.count as usize).min(Self::KEPT);
        let mut ages = self.ages;
        ages[..n].sort_unstable_by(f32::total_cmp);
        let middle = ages[n / 2];
        self.lag = if self.count <= 16 {
            middle
        } else {
            let [few, many] = Self::LATELY.map(|n| self.lately(n) - self.lag);
            let most = Self::WAIT_STEP * self.period;
            if self.even && few < -Self::LAG_FAR {
                self.lag + few.max(-2.0 * most)
            } else if self.even && few.min(many) > Self::LAG_FAR {
                self.lag + few.min(many).min(most)
            } else {
                self.lag + (middle - self.lag).clamp(-Self::LAG_STEP, Self::LAG_STEP)
            }
        };
    }

    /// How old the last `n` pictures were (the middle one). Those from before the line began count as 0.
    fn lately(&self, n: usize) -> f32 {
        let last = self.count as usize + Self::KEPT - 1;
        let mut ages: [f32; Self::KEPT] =
            std::array::from_fn(|k| self.ages[(last - k) % Self::KEPT]);
        ages[..n].sort_unstable_by(f32::total_cmp);
        ages[n / 2]
    }

    /// (0.5.131) The picture `stamp` of the head pose `seq`, which came in the headset frame of the head pose `came`, is
    /// not wanted yet in that of `now`: what is shown there lies before the picture before it, which can still show it.
    /// (Taken now it could only show that picture's own moment, now and in the next headset frame once more: the world
    /// jumps ahead and then stands.)
    pub(crate) fn early(&self, stamp: u32, seq: u32, came: u32, now: u32) -> bool {
        let mut with = *self;
        with.picture(stamp, seq, came);
        // (The line began anew: nothing is known of it.)
        if self.wait <= 0.0 || with.count < 2 {
            return false;
        }
        self.later(now) < 0.0 && with.later(now) < -BACK_MOST - Self::EARLY / with.step
    }

    /// How much later than the newest picture the headset frame of the head pose `now` shows the world (parts of a
    /// picture), whether it can be shown or not.
    fn later(&self, now: u32) -> f32 {
        let age = now.wrapping_sub(self.seq) / 2;
        (age as f32 - self.off - self.lag - self.wait) / self.step
    }

    /// Once each headset frame (0.5.129, `move_between = "wait"`): with `on` the world is shown later by all that a
    /// picture stays the newest but its last headset frame, which then shows it as it is, and those before lie between
    /// the last picture and this one. Nothing has to be told of what comes next. It comes and goes little by little.
    pub(crate) fn wait_for(&mut self, on: bool) {
        let all = if on && self.count > 0 {
            (self.period - 1.0).clamp(0.0, Self::WAIT_MOST)
        } else {
            0.0
        };
        self.wait += (all - self.wait).clamp(-Self::WAIT_STEP, Self::WAIT_STEP);
    }

    /// The world was shown without the wait (a cut, a picture as the game drew it): it begins anew from there, and
    /// does not step back.
    pub(crate) fn no_wait(&mut self) {
        self.wait = 0.0;
    }

    /// The wait now, in headset frames.
    pub(crate) fn waited(&self) -> f32 {
        self.wait
    }

    /// What the headset frame of the head pose `now` shows: how much later than the newest picture (parts of a
    /// picture; below 0: before it), and the moment its head is of in headset frames after that picture's head pose.
    /// The two are the same moment, but for the wait: the head never waits.
    pub(crate) fn at(&self, now: u32) -> (f32, f32) {
        let age = now.wrapping_sub(self.seq) / 2;
        if self.count == 0 || age > 2 * Self::AGE_MOST {
            return (0.0, 0.0);
        }
        let later = (age as f32 - self.off - self.lag) / self.step;
        let most = |part: f32| part.clamp(-BACK_MOST, AHEAD_MOST);
        (
            most(later - self.wait / self.step),
            most(later) * self.step + self.off,
        )
    }

    /// Headset frames between two pictures on the line, and how old what is shown is.
    pub(crate) fn pace(&self) -> (f32, f32) {
        (self.period, self.lag)
    }

    /// `part` of a picture, in headset frames.
    pub(crate) fn frames(&self, part: f32) -> f32 {
        part * self.step
    }
}

// --- On the card ---------------------------------------------------------------------------------------

const SHADER: &str = include_str!("ahead.hlsl");

/// The shader's constants, in its order.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Constants {
    before: Rows,
    turned: Rows,
    later: Rows,
    extent: [f32; 2],
    lens: [f32; 2],
    used: [f32; 2],
    size: [f32; 2],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    near: f32,
    part: f32,
    leads: f32,
    held: f32,
    /// (In one of the shader's rows of four, with the next.)
    up: V3,
    lit: f32,
    whole: f32,
    hair: f32,
    jitter_before: [f32; 2],
    past: f32,
    both_ends: f32,
    jitter_older: [f32; 2],
    headed: Rows,
    older: f32,
    glass: f32,
    outlines: f32,
    again: f32,
    passing: f32,
    crisp: f32,
    shape: f32,
    grown: f32,
    on_road: f32,
    flat_marks: f32,
    spare: [f32; 2],
    my_way: V3,
    my_shadow: f32,
}
/// (0.5.131) They lie in a buffer, twice: for the newest picture and for the moves of the one before. Each at a
/// multiple of 256 bytes.
const CONSTANTS_ROOM: usize = 512;
const _: () = assert!(size_of::<Constants>() <= CONSTANTS_ROOM);

/// Textures read (t0 to t38).
const READ: usize = 39;
/// Ours: the moves, what lands, the places, the later picture's depth and its motion;
const WHOLE: [DXGI_FORMAT; 5] = [
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R32_FLOAT,
    DXGI_FORMAT_R16G16_FLOAT,
];
/// its colours (those of the picture's format);
const COLORS: usize = WHOLE.len();
/// and small ones: what moves by itself in each tile of this many points, the same of all around, the light of two
/// pictures in turns at a quarter of their size. About 3 MB, at 2880x1800.
const TILES: usize = COLORS + 1;
const MOVERS: usize = TILES + 1;
const LIGHT: usize = MOVERS + 1;
const TILE: u32 = 16;
/// What lies behind near things, of two pictures in turns: its colours (in the picture's format), its depth and age.
/// As large as the depth: about 21 MB at 1440x896.
const HIDDEN: usize = LIGHT + 2;
/// (0.5.131) How the car you drive went: two points (`ps_cabin`).
const CABIN: usize = HIDDEN + 4;
const CABIN_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
/// (0.5.133) The points that go by a mark on its windows (`ps_marks`), as large as the depth; (0.5.136) of two pictures in
/// turns. And the depth of those two with the marks on the street behind them, each with the motion that goes with it
/// (`ps_flat`).
const MARKS: usize = CABIN + 1;
const MARKS_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8_UNORM;
/// Marks of so many pictures ago still tell where they are while the car stands (`kept_on_glass`).
const MARKS_KEPT: u32 = 3;
const FLAT: usize = MARKS + 2;
const FLAT_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;
/// (0.5.134) In tiles: what goes fast, of two pictures in turns (`ps_fast`); how that goes until the moment shown, of the
/// newest and of the one before, two each (`ps_quick`), and in boxes of `BOX` tiles each way (`ps_boxes`); and what comes
/// to lie there, two each (`ps_arrive`). Under 1 MB.
const FAST: usize = FLAT + 4;
const QUICK: usize = FAST + 2;
const BOXES: usize = QUICK + 4;
const BOX: u32 = 4;
/// What lands is told for so many tiles each way together.
const LANDING: u32 = 2;
const ARRIVE: usize = BOXES + 2;
/// What moves by itself, in metres over the ground: three of sums in each tile (`ps_ground`), and its way, told by those
/// of all around (`ps_around`). Under 1 MB.
const GROUND: usize = ARRIVE + 4;
const GROUND_FORMATS: [DXGI_FORMAT; 4] = [CABIN_FORMAT, CABIN_FORMAT, CABIN_FORMAT, MOVERS_FORMAT];
const WAY: usize = GROUND + 3;
/// (0.5.136) For each box, which boxes may come to lie on it, of the two pictures (`ps_reach`).
const REACH: usize = WAY + 1;
const OURS: usize = REACH + 2;
const HIDDEN_AT_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16_FLOAT;
const MOVERS_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const LIGHT_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;

/// The sizes and formats of ours.
fn ours_of(((width, height), (w, h), format): MadeFor) -> [((u32, u32), DXGI_FORMAT); OURS] {
    let tiles = ((width.div_ceil(TILE), height.div_ceil(TILE)), MOVERS_FORMAT);
    let light = (((w / 4).max(1), (h / 4).max(1)), LIGHT_FORMAT);
    std::array::from_fn(|n| match n {
        TILES | MOVERS => tiles,
        GROUND..=WAY => (tiles.0, GROUND_FORMATS[n - GROUND]),
        CABIN => ((2, 1), CABIN_FORMAT),
        MARKS..FLAT => ((width, height), MARKS_FORMAT),
        FLAT..FAST if (n - FLAT) % 2 == 0 => ((width, height), FLAT_FORMAT),
        FLAT..FAST => ((width, height), HIDDEN_AT_FORMAT),
        BOXES..ARRIVE | REACH.. => {
            let (w, h) = tiles.0;
            ((w.div_ceil(BOX), h.div_ceil(BOX)), MOVERS_FORMAT)
        }
        FAST.. => tiles,
        HIDDEN.. if (n - HIDDEN) % 2 == 0 => ((width, height), format),
        HIDDEN.. => ((width, height), HIDDEN_AT_FORMAT),
        LIGHT.. => light,
        COLORS => ((w, h), format),
        _ => ((width, height), WHOLE[n]),
    })
}
const SHOWN: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
const DRAWN: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_RENDER_TARGET;

/// In the number of a moved picture's depth, which no copy of the game's has. The rest of it is the number of
/// the copy its motion leads to.
pub(crate) const MOVED: u64 = 1 << 63;
/// Its motion leads over no more pictures than this.
const LEADS_MOST: u64 = 3;

/// For a moved picture's depth (`Depth::serial`): the number of the one its motion leads to.
pub(crate) fn moved_from(serial: u64) -> Option<u64> {
    (serial & MOVED != 0).then_some(serial & !MOVED)
}

/// What our textures are made for: the depth's size, the picture's and its format.
type MadeFor = ((u32, u32), (u32, u32), DXGI_FORMAT);

/// (0.5.131) A picture of the game and what is known of it, as `Ahead::draw` takes them.
#[derive(Clone, Copy)]
pub(crate) struct Told<'a> {
    pub frame: &'a Frame,
    pub pair: &'a Pair,
}

/// (0.5.131) What the moves of the picture before are made from.
struct Older<'a> {
    constants: Constants,
    frame: &'a Frame,
    depth: &'a ID3D12Resource,
    motion: &'a ID3D12Resource,
    motion_format: DXGI_FORMAT,
}

struct Gpu {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    code: [Vec<u8>; 21],
    moves: ID3D12PipelineState,
    lands: ID3D12PipelineState,
    places: ID3D12PipelineState,
    tiles: ID3D12PipelineState,
    movers: ID3D12PipelineState,
    light: ID3D12PipelineState,
    cabin: ID3D12PipelineState,
    marks: ID3D12PipelineState,
    flat: ID3D12PipelineState,
    fast: ID3D12PipelineState,
    quick: ID3D12PipelineState,
    boxes: ID3D12PipelineState,
    reach: ID3D12PipelineState,
    arrive: ID3D12PipelineState,
    ground: ID3D12PipelineState,
    ground_again: ID3D12PipelineState,
    around: ID3D12PipelineState,
    own: ID3D12PipelineState,
    /// The pictures whose marks on the glass are kept, and whether their depth with those flat is (`FLAT`).
    marked: [Option<(u32, bool)>; 2],
    /// (0.5.134) The pictures whose fast things are kept (`FAST`).
    fasts: [Option<u32>; 2],
    /// The pictures (`Frame::stamp`) whose light is kept.
    lights: [Option<u32>; 2],
    /// And those whose hidden things are, with each its jitter.
    past: [Option<(u32, [f32; 2])>; 2],
    /// (For the pictures' format.)
    colors: Option<ID3D12PipelineState>,
    hidden: Option<ID3D12PipelineState>,
    views: ID3D12DescriptorHeap,
    view_size: usize,
    targets: ID3D12DescriptorHeap,
    target_size: usize,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    ours: Vec<ID3D12Resource>,
    made_for: Option<MadeFor>,
    /// (0.5.131) The moves of the picture before, made when they are first wanted (about 10 MB at 1440x896), and
    /// whether that failed.
    older: Option<ID3D12Resource>,
    older_failed: bool,
    /// The constants' buffer, and where this program sees it.
    constants: ID3D12Resource,
    constants_at: usize,
    /// What the last list reads, kept until the next one.
    reads: [Option<ID3D12Resource>; 6],
    ticks: u64,
}

/// The later picture's makers. Used from the headset thread alone.
#[derive(Default)]
pub(crate) struct Ahead {
    gpu: Option<Gpu>,
    coming: Option<Receiver<Result<Gpu, String>>>,
    dead: bool,
    timer: crate::cardtime::Lazy,
}

impl Ahead {
    /// Whether the passes are there. They are made on a thread of their own, asked for the first time.
    pub(crate) fn ready(&mut self, device: &ID3D12Device, queue: &ID3D12CommandQueue) -> bool {
        if self.dead || self.gpu.is_some() {
            return !self.dead;
        }
        let made = match &self.coming {
            None => {
                let (send, coming) = std::sync::mpsc::channel();
                let (device, queue) = (device.clone(), queue.clone());
                let spawned = std::thread::Builder::new()
                    .name("vivr_host move_between".into())
                    .spawn(move || {
                        crate::guarded("move_between", || {
                            let start = std::time::Instant::now();
                            // SAFETY: plain calls on a live device and queue, which any thread may use.
                            let made = unsafe { Gpu::new(device, &queue) };
                            log!("move_between: shaders made in {:.1?}", start.elapsed());
                            let _ = send.send(made);
                        });
                    });
                self.coming = Some(coming);
                match spawned {
                    Ok(_) => return false,
                    Err(e) => Err(format!("no thread for the shaders: {e}")),
                }
            }
            Some(coming) => match coming.try_recv() {
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Err("the shaders were not made".into()),
                Ok(made) => made,
            },
        };
        self.coming = None;
        match made {
            Ok(gpu) => {
                log!("move_between: ready");
                self.gpu = Some(gpu);
            }
            Err(why) => self.give_up(&why),
        }
        !self.dead
    }

    /// (Tests: the passes at once.)
    #[cfg(test)]
    unsafe fn now(device: &ID3D12Device, queue: &ID3D12CommandQueue) -> Ahead {
        Ahead {
            gpu: Some(Gpu::new(device.clone(), queue).expect("the passes")),
            ..Default::default()
        }
    }

    fn give_up(&mut self, why: &str) {
        self.dead = true;
        self.gpu = None;
        log!("move_between: off for this run, the last picture stays: {why}");
    }

    /// It has textures.
    pub(crate) fn at_work(&self) -> bool {
        self.gpu.as_ref().is_some_and(|g| g.made_for.is_some())
    }

    /// (0.5.136) The game's picture `frame` with the marks on the glass flat in its depth too, when they are in what was
    /// made of it last (`Later::flat_marks`). Good until the next of the game's pictures is moved.
    pub(crate) fn flattened(&self, frame: &Frame) -> Frame {
        let mut frame = frame.clone();
        let flat = self.gpu.as_ref().and_then(|g| {
            let is = |m: &Option<(u32, bool)>| *m == Some((frame.stamp, true));
            let at = FLAT + 2 * g.marked.iter().position(is)?;
            g.ours.get(at).zip(g.ours.get(at + 1))
        });
        if let (Some((tex, motion)), Some(depth)) = (flat, &mut frame.depth) {
            depth.tex = tex.clone();
            depth.motion = Some(motion.clone());
        }
        frame
    }

    /// Lets go of the textures. Only when the card has finished everything given to it here.
    pub(crate) fn rest(&mut self) {
        if let Some(g) = &mut self.gpu {
            g.ours.clear();
            g.made_for = None;
            g.lights = [None; 2];
            g.past = [None; 2];
            g.marked = [None; 2];
            g.fasts = [None; 2];
            g.older = None;
            g.reads = [const { None }; 6];
        }
    }

    /// Gives `queue` the work for `frame` as `later` sees it, and returns it as a picture to draw the eyes
    /// from. Only when the card has finished everything given to it here before; `copied`: the fence the
    /// picture's copy is done by; `shown`: the depth's number of the last picture shown as it was, this one or
    /// one before: the new picture's motion leads to that. `older`: the picture before, copied by the same fence,
    /// for what the newest does not show of a moment between the two. `Err`: nothing was given to the card.
    pub(crate) unsafe fn draw(
        &mut self,
        queue: &ID3D12CommandQueue,
        copied: &ID3D12Fence,
        Told { frame, pair }: Told,
        older: Option<Told>,
        later: &Later,
        shown: Option<u64>,
    ) -> Result<Frame, &'static str> {
        let Some(depth) = &frame.depth else {
            return Err("it has no depth");
        };
        let Some(motion) = &depth.motion else {
            return Err("it has no motion (DLSS was given none)");
        };
        let (dd, md) = (depth.tex.GetDesc(), motion.GetDesc());
        let Some(motion_format) = motion_view_format(md.Format) else {
            return Err("its motion has a format not read here");
        };
        let used = depth.used;
        if used.0 < 16
            || used.1 < 16
            || u64::from(used.0) > dd.Width.min(md.Width)
            || used.1 > dd.Height.min(md.Height)
        {
            return Err("its depth or its motion does not cover the picture");
        }
        let Some(gpu) = self.gpu.as_mut() else {
            return Err("the shaders are not there yet");
        };
        let leads = shown.map(|s| depth.serial.wrapping_sub(s));
        let known = leads.is_some_and(|n| n <= LEADS_MOST);
        let leads = leads.filter(|_| known).unwrap_or(0);
        let cam = &pair.now.cam;
        let half = (cam.fov_deg.to_radians() * 0.5).tan();
        let size = (dd.Width as u32, dd.Height);
        let made_for = (size, (frame.width, frame.height), frame.format);
        let lit = later.shadows && gpu.light_before(frame.stamp, made_for);
        let jitter = depth.jitter.map(|j| j.clamp(-1.0, 1.0));
        let before = gpu.past_before(frame.stamp, made_for);
        let constants = Constants {
            before: pair.before,
            turned: pair.turned,
            later: later.rows,
            extent: [half * view_aspect(cam.aspect, used.0, used.1), half],
            lens: cam.shift,
            used: [used.0 as f32, used.1 as f32],
            size: [frame.width as f32, frame.height as f32],
            jitter,
            motion_scale: depth.mv_scale,
            near: cam.near,
            part: later.part.min(OWN_AHEAD_MOST),
            leads: leads as f32,
            held: if later.held { HELD_M } else { 0.0 },
            up: pair.now.axes().map(|a| a[2]),
            lit: f32::from(u8::from(lit)),
            whole: f32::from(u8::from(later.shadows)),
            hair: f32::from(u8::from(later.hair)),
            jitter_before: before.unwrap_or_default(),
            past: match (later.past, before) {
                (false, _) => 0.0,
                (true, None) => 1.0,
                (true, Some(_)) => 2.0,
            },
            both_ends: f32::from(later.corners as u8),
            jitter_older: [0.0; 2],
            headed: [[0.0; 4]; 3],
            older: 0.0,
            glass: 0.0,
            outlines: f32::from(u8::from(later.outlines)),
            again: f32::from(u8::from(later.again)),
            passing: f32::from(u8::from(later.passing)),
            crisp: later.crisp.clamp(0.5, 1.0),
            shape: 1.0,
            grown: pair.grown,
            on_road: f32::from(u8::from(lit && later.on_road)),
            flat_marks: 0.0,
            spare: [0.0; 2],
            my_way: pair.along_ground(),
            my_shadow: f32::from(u8::from(lit && later.my_shadow)),
        };
        // (Its colours also for a moment past the newest, where its moves are not wanted: else the outlines would
        // change each time the moment gets there.)
        let last = older.filter(|o| alike(frame, pair, o)).map(|o| o.frame);
        let older = older
            .filter(|_| later.part < 0.0 && !gpu.older_failed)
            .and_then(|o| older_of(frame, pair, o, later, &constants));
        let mut constants = constants;
        if last.is_none() {
            constants.outlines = 0.0;
        }
        if let Some(o) = &older {
            (constants.older, constants.jitter_older) = (1.0, o.constants.jitter);
            // (0.5.135) The view may have grown wider since, or narrow again (`turnwide.rs`).
            let [now, then] = [constants.extent[0], o.constants.extent[0]];
            if (now / then - 1.0).abs() > 0.001 {
                constants.shape = now / then;
            }
        }
        let done = gpu.ensure(made_for).and_then(|()| {
            // (Without it the picture is made as from the newest alone.)
            let older = older.filter(|_| gpu.ensure_older(size));
            if older.is_none() {
                constants.older = 0.0;
            }
            // (Its colours say what is on the glass. Their depth is wanted also for a moment past the newest, 0.5.136:
            // else it would come and go.)
            let there = older.is_some() || later.flat_marks && last.is_some();
            // (Also where the view has grown wider or narrower since the one before, `Constants::grown`: left out there,
            // all marks jumped for one picture each time a fast turn of the head began or ended.)
            let glass = later.glass && there;
            constants.glass = f32::from(u8::from(glass));
            constants.flat_marks = f32::from(u8::from(glass && later.flat_marks));
            let timer = self.timer.get(
                &gpu.device,
                gpu.ticks,
                &crate::cardtime::MOVES,
                "move_between",
            );
            gpu.give(
                queue,
                copied,
                frame,
                (&depth.tex, motion, motion_format),
                &constants,
                older.as_ref(),
                last,
                later.shadows,
                timer,
            )
        });
        if let Err(why) = done {
            self.give_up(&why);
            return Err("the card's work failed");
        }
        Ok(Frame {
            tex: gpu.ours[COLORS].clone(),
            depth: Some(Depth {
                tex: gpu.ours[3].clone(),
                serial: MOVED | (depth.serial - leads),
                size,
                motion: known.then(|| gpu.ours[4].clone()),
                mv_scale: [1.0; 2],
                ..depth.clone()
            }),
            ..frame.clone()
        })
    }
}

/// Whether `older`, the picture before `frame`, is of the same size, format and shape.
fn alike(frame: &Frame, pair: &Pair, older: &Told) -> bool {
    let (Some(now), Some(then)) = (&frame.depth, &older.frame.depth) else {
        return false;
    };
    // (Of whatever width the two views are.)
    let (a, b) = (&older.pair.now.cam, &pair.now.cam);
    (then.size, then.used) == (now.size, now.used)
        && (older.frame.width, older.frame.height, older.frame.format)
            == (frame.width, frame.height, frame.format)
        && (a.fov_deg - b.fov_deg).abs() < 0.1
        && a.shift == b.shift
}

/// (0.5.131) The constants for the moves of `older`, the picture before `frame`, until the moment of `later`, which
/// lies between the two (`constants`: those of `frame`). `None`: the two are not alike, or it has no depth or motion.
fn older_of<'a>(
    frame: &Frame,
    pair: &Pair,
    older: Told<'a>,
    later: &Later,
    constants: &Constants,
) -> Option<Older<'a>> {
    let then = older.frame.depth.as_ref()?;
    let motion = then.motion.as_ref()?;
    if !alike(frame, pair, &older) {
        return None;
    }
    // SAFETY: a plain call on a live texture.
    let md = unsafe { motion.GetDesc() };
    let motion_format = motion_view_format(md.Format)?;
    if u64::from(then.used.0) > md.Width || then.used.1 > md.Height {
        return None;
    }
    let (rows, headed, part) = pair.from_before(older.pair, later);
    let cam = &older.pair.now.cam;
    let half = (cam.fov_deg.to_radians() * 0.5).tan();
    Some(Older {
        constants: Constants {
            before: older.pair.before,
            turned: older.pair.turned,
            grown: older.pair.grown,
            later: rows,
            extent: [
                half * view_aspect(cam.aspect, then.used.0, then.used.1),
                half,
            ],
            jitter: then.jitter.map(|j| j.clamp(-1.0, 1.0)),
            motion_scale: then.mv_scale,
            part,
            headed,
            older: 2.0,
            ..*constants
        },
        frame: older.frame,
        depth: &then.tex,
        motion,
        motion_format,
    })
}

/// A texture to draw into and read from.
unsafe fn texture(
    device: &ID3D12Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
) -> Result<ID3D12Resource, String> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: u64::from(width),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut tex: Option<ID3D12Resource> = None;
    device
        .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, SHOWN, None, &mut tex)
        .map_err(|e| format!("CreateCommittedResource (move_between): {e}"))?;
    tex.ok_or_else(|| "CreateCommittedResource gave no texture".into())
}

/// The buffer of the constants, and where this program writes them (for as long as it lives).
unsafe fn constants_buffer(device: &ID3D12Device) -> Result<(ID3D12Resource, usize), String> {
    let e = |e: windows::core::Error| format!("the constants' buffer (move_between): {e}");
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: 2 * CONSTANTS_ROOM as u64,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    device
        .CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
            &mut buffer,
        )
        .map_err(e)?;
    let buffer = buffer.ok_or("no buffer for the constants")?;
    let mut at: *mut core::ffi::c_void = std::ptr::null_mut();
    buffer.Map(0, None, Some(&mut at)).map_err(e)?;
    if at.is_null() {
        return Err("the constants' buffer was not mapped".into());
    }
    Ok((buffer, at as usize))
}

impl Gpu {
    unsafe fn new(device: ID3D12Device, queue: &ID3D12CommandQueue) -> Result<Gpu, String> {
        let e = |what: &'static str| {
            move |e: windows::core::Error| format!("{what} (move_between): {e}")
        };
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: READ as u32,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: 0,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: 1,
                        pDescriptorRanges: &range,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let clamp = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: clamp,
            AddressV: clamp,
            AddressW: clamp,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let root = render::serialize_root(
            &device,
            &D3D12_ROOT_SIGNATURE_DESC {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            },
        )?;
        let shader = |entry: PCSTR, target: PCSTR| render::compile(SHADER, entry, target);
        let code = [
            shader(s!("vs"), s!("vs_5_0"))?,
            shader(s!("ps_moves"), s!("ps_5_0"))?,
            shader(s!("ps_lands"), s!("ps_5_0"))?,
            shader(s!("ps_places"), s!("ps_5_0"))?,
            shader(s!("ps_colors"), s!("ps_5_0"))?,
            shader(s!("ps_tiles"), s!("ps_5_0"))?,
            shader(s!("ps_movers"), s!("ps_5_0"))?,
            shader(s!("ps_light"), s!("ps_5_0"))?,
            shader(s!("ps_hidden"), s!("ps_5_0"))?,
            shader(s!("ps_cabin"), s!("ps_5_0"))?,
            shader(s!("ps_marks"), s!("ps_5_0"))?,
            shader(s!("ps_fast"), s!("ps_5_0"))?,
            shader(s!("ps_arrive"), s!("ps_5_0"))?,
            shader(s!("ps_quick"), s!("ps_5_0"))?,
            shader(s!("ps_boxes"), s!("ps_5_0"))?,
            shader(s!("ps_ground"), s!("ps_5_0"))?,
            shader(s!("ps_ground_again"), s!("ps_5_0"))?,
            shader(s!("ps_around"), s!("ps_5_0"))?,
            shader(s!("ps_reach"), s!("ps_5_0"))?,
            shader(s!("ps_flat"), s!("ps_5_0"))?,
            shader(s!("ps_own"), s!("ps_5_0"))?,
        ];
        let pass =
            |n: usize, into: &[DXGI_FORMAT]| pipeline(&device, &root, &code[0], &code[n], into);
        let moves = pass(1, &WHOLE[..1])?;
        let lands = pass(2, &WHOLE[1..2])?;
        let places = pass(3, &WHOLE[2..])?;
        let tiles = pass(5, &[MOVERS_FORMAT])?;
        let movers = pass(6, &[MOVERS_FORMAT])?;
        let light = pass(7, &[LIGHT_FORMAT])?;
        let cabin = pass(9, &[CABIN_FORMAT])?;
        let marks = pass(10, &[MARKS_FORMAT])?;
        let flat = pass(19, &[FLAT_FORMAT, HIDDEN_AT_FORMAT])?;
        let fast = pass(11, &[MOVERS_FORMAT])?;
        let arrive = pass(12, &[MOVERS_FORMAT; 4])?;
        let quick = pass(13, &[MOVERS_FORMAT; 4])?;
        let boxes = pass(14, &[MOVERS_FORMAT; 2])?;
        let ground = pass(15, &GROUND_FORMATS[..3])?;
        let ground_again = pass(16, &GROUND_FORMATS[..3])?;
        let around = pass(17, &GROUND_FORMATS[3..])?;
        let own = pass(20, &GROUND_FORMATS[3..])?;
        let reach = pass(18, &[MOVERS_FORMAT; 2])?;
        let heap = |kind, count: usize, flags| {
            device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: count as u32,
                Flags: flags,
                NodeMask: 0,
            })
        };
        let views = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            2 * READ,
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        )
        .map_err(e("CreateDescriptorHeap"))?;
        let targets = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            OURS + 1,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(e("CreateDescriptorHeap"))?;
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .map_err(e("CreateCommandAllocator"))?;
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .map_err(e("CreateCommandList"))?;
        list.Close().map_err(e("Close"))?;
        let (constants, constants_at) = constants_buffer(&device)?;
        Ok(Gpu {
            root,
            code,
            moves,
            lands,
            places,
            tiles,
            movers,
            light,
            cabin,
            marks,
            flat,
            fast,
            quick,
            boxes,
            reach,
            arrive,
            ground,
            ground_again,
            around,
            own,
            marked: [None; 2],
            fasts: [None; 2],
            lights: [None; 2],
            past: [None; 2],
            colors: None,
            hidden: None,
            view_size: device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                as usize,
            target_size: device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV)
                as usize,
            views,
            targets,
            allocator,
            list,
            ours: Vec::new(),
            made_for: None,
            older: None,
            older_failed: false,
            constants,
            constants_at,
            reads: [const { None }; 6],
            ticks: queue.GetTimestampFrequency().unwrap_or(0),
            device,
        })
    }

    fn target(&self, n: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: a plain call on a live heap.
        let start = unsafe { self.targets.GetCPUDescriptorHandleForHeapStart() };
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: start.ptr + n * self.target_size,
        }
    }

    /// Whether the light of the picture before `stamp` is there, in textures that stay.
    fn light_before(&self, stamp: u32, want: MadeFor) -> bool {
        self.made_for == Some(want) && self.lights.contains(&Some(stamp.wrapping_sub(1)))
    }

    /// The jitter of the picture before `stamp`, if what it hid is there.
    fn past_before(&self, stamp: u32, want: MadeFor) -> Option<[f32; 2]> {
        let old = stamp.wrapping_sub(1);
        let of = self.past.iter().flatten().find(|(s, _)| *s == old);
        of.filter(|_| self.made_for == Some(want)).map(|(_, j)| *j)
    }

    /// Our textures for these sizes (the card does not use the old ones any more).
    unsafe fn ensure(&mut self, want: MadeFor) -> Result<(), String> {
        if self.made_for == Some(want) {
            return Ok(());
        }
        let (depth, color, format) = want;
        self.lights = [None; 2];
        self.past = [None; 2];
        self.marked = [None; 2];
        self.fasts = [None; 2];
        if self.made_for.is_none_or(|m| m.2 != format)
            || self.colors.is_none()
            || self.hidden.is_none()
        {
            let pass = |n: usize, into: &[DXGI_FORMAT]| {
                pipeline(&self.device, &self.root, &self.code[0], &self.code[n], into)
            };
            self.colors = Some(pass(4, &[format])?);
            self.hidden = Some(pass(8, &[format, HIDDEN_AT_FORMAT])?);
        }
        self.made_for = None;
        self.ours.clear();
        self.older = None;
        for (n, (size, format)) in ours_of(want).into_iter().enumerate() {
            let tex = texture(&self.device, size, format)?;
            self.device
                .CreateRenderTargetView(&tex, None, self.target(n));
            self.ours.push(tex);
        }
        self.made_for = Some(want);
        log!(
            "move_between: pictures of {}x{} moved by depth of {}x{}",
            color.0,
            color.1,
            depth.0,
            depth.1
        );
        Ok(())
    }

    /// (0.5.131) The texture for the moves of the picture before, as large as the depth; whether it is there.
    unsafe fn ensure_older(&mut self, size: (u32, u32)) -> bool {
        if self.older.is_some() || self.older_failed {
            return self.older.is_some();
        }
        match texture(&self.device, size, WHOLE[0]) {
            Ok(tex) => {
                self.device
                    .CreateRenderTargetView(&tex, None, self.target(OURS));
                self.older = Some(tex);
                log!("move_between: what the newest picture hides comes from the one before");
                true
            }
            Err(why) => {
                self.older_failed = true;
                log!("move_between: wait_older is not used: {why}");
                false
            }
        }
    }

    unsafe fn give(
        &mut self,
        queue: &ID3D12CommandQueue,
        copied: &ID3D12Fence,
        frame: &Frame,
        (depth, motion, motion_format): (&ID3D12Resource, &ID3D12Resource, DXGI_FORMAT),
        constants: &Constants,
        older: Option<&Older>,
        last: Option<&Frame>,
        shadows: bool,
        timer: Option<&mut crate::cardtime::Timer>,
    ) -> Result<(), String> {
        let e = |what: &'static str| {
            move |e: windows::core::Error| format!("{what} (move_between): {e}")
        };
        let (Some(colors), Some(hidden)) = (&self.colors, &self.hidden) else {
            return Err("no pipeline".into());
        };
        // Which of the two has, or gets, this picture's light: never the one with that of the one before.
        let there = self.lights.iter().position(|l| *l == Some(frame.stamp));
        let old = Some(frame.stamp.wrapping_sub(1));
        let now = there.unwrap_or(usize::from(self.lights[0] == old));
        let past = constants.past > 0.0;
        let kept = (self.past.iter()).position(|l| l.is_some_and(|(s, _)| s == frame.stamp));
        let before = |l: Option<(u32, [f32; 2])>| l.map(|(s, _)| s) == old;
        let keep = kept.unwrap_or(usize::from(before(self.past[0])));
        // The same for what goes fast.
        let passing = constants.passing > 0.0;
        let told = self.fasts.iter().position(|l| *l == Some(frame.stamp));
        let of_older = older.map_or(old, |o| Some(o.frame.stamp));
        let latest = told.unwrap_or(usize::from(self.fasts[0] == of_older));
        let older_told = self.fasts[1 - latest] == of_older;
        // And for the marks on the glass.
        let glass = constants.glass > 0.0;
        let flat = constants.flat_marks > 0.0;
        let marked = (self.marked.iter()).position(|m| *m == Some((frame.stamp, flat)));
        // (How many pictures ago, where they can still say something of this one.)
        let ago = |m: Option<(u32, bool)>| {
            m.filter(|(_, flat)| *flat)
                .map(|(stamp, _)| frame.stamp.wrapping_sub(stamp))
                .filter(|n| (1..=MARKS_KEPT).contains(n))
        };
        // (Never into the newest there are.)
        let first_is_newest = match (ago(self.marked[0]), ago(self.marked[1])) {
            (Some(a), Some(b)) => a < b,
            (a, _) => a.is_some(),
        };
        let mark = marked.unwrap_or(usize::from(first_is_newest));
        let mut given = *constants;
        if let Some(n) = ago(self.marked[1 - mark]).filter(|_| flat) {
            given.flat_marks = (1 + n) as f32;
        }
        let constants = &given;
        self.allocator.Reset().map_err(e("Reset"))?;
        let list = &self.list;
        list.Reset(&self.allocator, &self.moves)
            .map_err(e("Reset"))?;
        let reads = [
            (depth, DXGI_FORMAT_R32_FLOAT),
            (motion, motion_format),
            (&frame.tex, frame.format),
            (&self.ours[0], WHOLE[0]),
            (&self.ours[2], WHOLE[2]),
            (&self.ours[1], WHOLE[1]),
            (&self.ours[TILES], MOVERS_FORMAT),
            (&self.ours[MOVERS], MOVERS_FORMAT),
            (&self.ours[LIGHT + now], LIGHT_FORMAT),
            (&self.ours[LIGHT + 1 - now], LIGHT_FORMAT),
            (&self.ours[HIDDEN + 2 * keep], frame.format),
            (&self.ours[HIDDEN + 2 * keep + 1], HIDDEN_AT_FORMAT),
            (&self.ours[HIDDEN + 2 * (1 - keep)], frame.format),
            (&self.ours[HIDDEN + 2 * (1 - keep) + 1], HIDDEN_AT_FORMAT),
            // (Without the picture before they are not read.)
            (self.older.as_ref().unwrap_or(&self.ours[0]), WHOLE[0]),
            (last.map_or(&frame.tex, |f| &f.tex), frame.format),
            (&self.ours[CABIN], CABIN_FORMAT),
            (&self.ours[MARKS + mark], MARKS_FORMAT),
            (&self.ours[FAST + latest], MOVERS_FORMAT),
            (&self.ours[FAST + 1 - latest], MOVERS_FORMAT),
            (&self.ours[QUICK], MOVERS_FORMAT),
            (&self.ours[QUICK + 1], MOVERS_FORMAT),
            (&self.ours[QUICK + 2], MOVERS_FORMAT),
            (&self.ours[QUICK + 3], MOVERS_FORMAT),
            (&self.ours[BOXES], MOVERS_FORMAT),
            (&self.ours[BOXES + 1], MOVERS_FORMAT),
            (&self.ours[ARRIVE], MOVERS_FORMAT),
            (&self.ours[ARRIVE + 1], MOVERS_FORMAT),
            (&self.ours[ARRIVE + 2], MOVERS_FORMAT),
            (&self.ours[ARRIVE + 3], MOVERS_FORMAT),
            (&self.ours[GROUND], GROUND_FORMATS[0]),
            (&self.ours[GROUND + 1], GROUND_FORMATS[1]),
            (&self.ours[GROUND + 2], GROUND_FORMATS[2]),
            (&self.ours[WAY], GROUND_FORMATS[3]),
            (&self.ours[REACH], MOVERS_FORMAT),
            (&self.ours[REACH + 1], MOVERS_FORMAT),
            (&self.ours[MARKS + 1 - mark], MARKS_FORMAT),
            (&self.ours[FLAT + 2 * mark], FLAT_FORMAT),
            (&self.ours[FLAT + 2 * (1 - mark)], FLAT_FORMAT),
        ];
        // And the same for the picture before, whose moves read its depth, its motion and its colours.
        let mut before = reads;
        if let Some(o) = older {
            before[0].0 = o.depth;
            before[1] = (o.motion, o.motion_format);
            before[2].0 = &o.frame.tex;
            // (It is drawn into then.)
            before[14].0 = &self.ours[0];
        }
        let start = self.views.GetCPUDescriptorHandleForHeapStart();
        let all = reads
            .into_iter()
            .chain(before.into_iter().filter(|_| older.is_some()));
        for (n, (tex, format)) in all.enumerate() {
            self.device.CreateShaderResourceView(
                tex,
                Some(&render::srv_desc(format)),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: start.ptr + n * self.view_size,
                },
            );
        }
        // (The card has finished the list before, which read them.)
        for (n, c) in [Some(constants), older.map(|o| &o.constants)]
            .into_iter()
            .enumerate()
        {
            if let Some(c) = c {
                let to = (self.constants_at + n * CONSTANTS_ROOM) as *mut Constants;
                to.write(*c);
            }
        }
        let constants_of =
            |n: usize| self.constants.GetGPUVirtualAddress() + (n * CONSTANTS_ROOM) as u64;
        let mut timed = timer.map(|t| {
            let running = t.start(list);
            (t, running)
        });
        list.SetGraphicsRootSignature(&self.root);
        list.SetDescriptorHeaps(&[Some(self.views.clone())]);
        let table = self.views.GetGPUDescriptorHandleForHeapStart();
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        // A pass over this much of these, whose first target is this one.
        let pass_over = |pass: &ID3D12PipelineState,
                         into: &[ID3D12Resource],
                         first: usize,
                         [width, height]: [f32; 2]| {
            for tex in into {
                list.ResourceBarrier(&[transition(tex, SHOWN, DRAWN)]);
            }
            list.SetPipelineState(pass);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width,
                Height: height,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            }]);
            // (One after the other in the heap.)
            list.OMSetRenderTargets(into.len() as u32, Some(&self.target(first)), true, None);
            list.DrawInstanced(3, 1, 0, 0);
            for tex in into {
                list.ResourceBarrier(&[transition(tex, DRAWN, SHOWN)]);
            }
        };
        let tiles = constants.used.map(|n| (n / TILE as f32).ceil());
        let boxes = tiles.map(|n| (n / BOX as f32).ceil());
        let landing = tiles.map(|n| (n / LANDING as f32).ceil());
        if let (Some(_), Some(tex)) = (older, &self.older) {
            list.SetGraphicsRootDescriptorTable(
                0,
                D3D12_GPU_DESCRIPTOR_HANDLE {
                    ptr: table.ptr + (READ * self.view_size) as u64,
                },
            );
            list.SetGraphicsRootConstantBufferView(1, constants_of(1));
            pass_over(&self.moves, std::slice::from_ref(tex), OURS, constants.used);
            // (As a rule they were kept when it was the newest.)
            if passing && !older_told {
                let n = FAST + 1 - latest;
                pass_over(&self.fast, &self.ours[n..n + 1], n, tiles);
            }
        }
        list.SetGraphicsRootDescriptorTable(0, table);
        list.SetGraphicsRootConstantBufferView(1, constants_of(0));
        let ((width, height), _) = ours_of((
            constants.used.map(|n| n as u32).into(),
            (frame.width, frame.height),
            frame.format,
        ))[LIGHT];

        // (Once for each of the game's pictures.)
        let marks = glass && marked.is_none();
        let new = passing && told.is_none();
        let road = constants.on_road > 0.0;
        let mine = constants.my_shadow > 0.0;
        let around_again = if mine { &self.own } else { &self.around };
        // (Each, whether it is wanted, what it draws into and how much of that; then whether a part of the time ends.)
        let passes = [
            (
                &self.light,
                shadows && there.is_none(),
                LIGHT + now..LIGHT + now + 1,
                [width as f32, height as f32],
                false,
            ),
            (&self.cabin, marks, CABIN..CABIN + 1, [2.0, 1.0], false),
            (
                &self.marks,
                marks,
                MARKS + mark..MARKS + mark + 1,
                constants.used,
                false,
            ),
            (
                &self.flat,
                marks && flat,
                FLAT + 2 * mark..FLAT + 2 * mark + 2,
                constants.used,
                false,
            ),
            (&self.moves, true, 0..1, constants.used, !shadows && !past),
            (
                hidden,
                past && kept.is_none(),
                HIDDEN + 2 * keep..HIDDEN + 2 * keep + 2,
                constants.used,
                false,
            ),
            (
                &self.fast,
                new,
                FAST + latest..FAST + latest + 1,
                tiles,
                false,
            ),
            (&self.quick, passing, QUICK..QUICK + 4, tiles, false),
            (&self.boxes, passing, BOXES..BOXES + 2, boxes, false),
            (&self.reach, passing, REACH..REACH + 2, boxes, false),
            (&self.arrive, passing, ARRIVE..ARRIVE + 4, landing, false),
            (&self.ground, road, GROUND..WAY, tiles, false),
            (&self.around, road, WAY..WAY + 1, tiles, false),
            (&self.ground_again, road, GROUND..WAY, tiles, false),
            (around_again, road || mine, WAY..WAY + 1, tiles, false),
            (&self.tiles, shadows, TILES..TILES + 1, tiles, false),
            (&self.movers, shadows, MOVERS..MOVERS + 1, tiles, true),
            (&self.lands, true, 1..2, constants.used, true),
            (&self.places, true, 2..5, constants.used, true),
            (colors, true, COLORS..COLORS + 1, constants.size, true),
        ];
        for (pass, wanted, into, over, ends) in passes {
            if !wanted {
                continue;
            }
            pass_over(pass, &self.ours[into.clone()], into.start, over);
            if let Some((t, running)) = timed.as_mut().filter(|_| ends) {
                t.mark(list, running);
            }
        }
        let timed = timed.map(|(t, running)| {
            let slot = t.stop(list, running);
            (t, slot)
        });
        list.Close().map_err(e("Close"))?;
        let given: ID3D12CommandList = list.cast().map_err(e("the command list"))?;
        queue
            .Wait(copied, frame.fence_value)
            .map_err(e("ID3D12CommandQueue::Wait"))?;
        // (Kept until the next list, which comes only when the card has finished this one.)
        let (d, m) = older.map(|o| (o.depth, o.motion)).unzip();
        let t = last.map(|f| &f.tex);
        self.reads = [Some(depth), Some(motion), Some(&frame.tex), d, m, t].map(|t| t.cloned());
        queue.ExecuteCommandLists(&[Some(given)]);
        if shadows {
            self.lights[now] = Some(frame.stamp);
        }
        if past {
            self.past[keep] = Some((frame.stamp, constants.jitter));
        }
        if glass {
            self.marked[mark] = Some((frame.stamp, flat));
        }
        if passing {
            self.fasts[latest] = Some(frame.stamp);
            if let Some(o) = older {
                self.fasts[1 - latest] = Some(o.frame.stamp);
            }
        }
        if let Some((t, slot)) = timed {
            t.sent(slot);
        }
        Ok(())
    }
}

/// The pipeline of a pass over the whole of its targets.
unsafe fn pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    vs: &[u8],
    ps: &[u8],
    formats: &[DXGI_FORMAT],
) -> Result<ID3D12PipelineState, String> {
    let code = |c: &[u8]| D3D12_SHADER_BYTECODE {
        pShaderBytecode: c.as_ptr().cast(),
        BytecodeLength: c.len(),
    };
    let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        // SAFETY: a copy of the pointer without a reference of its own, never dropped.
        pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(root)),
        VS: code(vs),
        PS: code(ps),
        SampleMask: u32::MAX,
        RasterizerState: D3D12_RASTERIZER_DESC {
            FillMode: D3D12_FILL_MODE_SOLID,
            CullMode: D3D12_CULL_MODE_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: formats.len() as u32,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    for (n, format) in formats.iter().enumerate() {
        desc.BlendState.RenderTarget[n].RenderTargetWriteMask =
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        desc.RTVFormats[n] = *format;
    }
    device
        .CreateGraphicsPipelineState(&desc)
        .map_err(|e| format!("CreateGraphicsPipelineState (move_between): {e}"))
}

#[cfg(test)]
#[path = "ahead_tests.rs"]
mod tests;
