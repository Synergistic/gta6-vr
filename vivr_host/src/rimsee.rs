//! (`veh_eye_wheel`) Where the steering wheel is in the cabin, seen in the game's own depth: the
//! highest point of its rim, and how high the roof is over it. The mod (its `eyewheel.rs`) sets the
//! driver's eyes by it, so that every car feels like the one the player has tuned by hand.
//!
//! The mod asks for one look at a time, by a number. The host then has the card copy the part of the
//! newest depth picture where a wheel can be into memory the processor reads (a few MB, once or so a
//! second while a car's wheel is not known yet), and a thread of its own looks for the rim in it
//! ([`look`]). Nothing waits for it. Depth is copied anyway while the stereo picture is on.
//!
//! What counts as a rim (checked on pictures of the game, 1-1-2027: five cars, hands on the wheel, the
//! wheel turned, looks to a side; nothing outside a car passed): going down the columns of the picture,
//! the upper edges of something 1 to 7.5 cm thick with room behind it. Such edges that lie on the top of
//! a circle as a car's wheel has: highest in the middle, falling to both sides, at one distance. Hands,
//! the dashboard, its hood, the mirror and the sun visor are not that.
//!
//! The block `Local\VivrRim1` ("VRR1", 576 bytes, made here; also in docs/PROTOCOLO_POSE.md):
//! 0 magic, 4 version (1); the mod writes 8, the number of the look it asks for (0 none), and a ring of
//! 8 slots of 64 bytes from 64 on, one for each frame it builds while it asks (slot count % 8: 0 count,
//! written last, 4 the eye point the camera is attached at (the character's axes, m), 16 what the
//! picture's place was moved by from there (world, m), 28 the character's ahead and 40 its up (world,
//! unit)). The host answers: 16 [`Seen::word`], 20 the rim's top (the character's axes, m), 32 the
//! roof's height (the same; [`NO_ROOF`]: not seen), 36 how wide the arc seen was (m), 40 how far off an
//! arc its points were (rms, m), and last, at 12, the number that was asked.

use std::sync::atomic::{fence, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

use crate::cam::Cam;
use crate::capture::transition;
use crate::depth::Depth;
use crate::dump;
use crate::log;

pub(crate) const MAGIC: u32 = 0x3152_5256; // "VRR1"
pub(crate) const VERSION: u32 = 1;
pub(crate) const SIZE: usize = HEAD + SLOT * SLOTS;
const HEAD: usize = 64;
const SLOT: usize = 64;
const SLOTS: usize = 8;
const ASK: usize = 8;
const ANSWER: usize = 12;
/// The roof's height when none was seen.
pub(crate) const NO_ROOF: f32 = 1000.0;

static BLOCK: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_block(at: usize) {
    BLOCK.store(at, Ordering::Release);
}

pub(crate) fn has_block() -> bool {
    BLOCK.load(Ordering::Acquire) != 0
}

// ---- The rim in a picture ----------------------------------------------------------------------------

type V3 = [f32; 3];

/// What a look gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Seen {
    /// The top of the rim (the character's axes, m), how wide the arc seen of it was and how far its
    /// points were off an arc (m).
    Rim { top: V3, wide: f32, rms: f32 },
    /// The place of a wheel is not in the picture (a look to a side, or up).
    Aside,
    /// Nothing there with an edge of a rim's thickness (or the picture could not be read).
    Nothing,
    /// Edges there, but not on one arc.
    NoArc,
    /// On an arc that is no wheel's: too flat, too round, too short, with a gap, or cut off.
    NotAWheel,
}

impl Seen {
    fn word(self) -> u32 {
        match self {
            Seen::Rim { .. } => 1,
            Seen::Aside => 2,
            Seen::Nothing => 3,
            Seen::NoArc => 4,
            Seen::NotAWheel => 5,
        }
    }
}

/// How a picture was taken. Places are in the character's axes: to the right, ahead, up (m).
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    /// The camera's right, ahead and up in the character's axes, and its place.
    pub turn: [V3; 3],
    pub at: V3,
    /// The eye point of the seat, without the headset's own movement: where a wheel can be is
    /// counted from it.
    pub eye: V3,
    /// Half the picture's width and height as tangents, and how far off the middle it is drawn
    /// (parts of half the picture, `Cam::shift`).
    pub half: [f32; 2],
    pub shift: [f32; 2],
    /// A point's depth is this over its distance ahead (the engine's depth is 1 at the near plane
    /// and 0 far away; the far plane, 10 km, makes no difference here).
    pub near: f32,
    /// The part of the texture that is the picture.
    pub size: [u32; 2],
}

/// Where a rim can be, from the eye point: this far to each side; the nearest and furthest ahead; the
/// lowest and highest.
const SIDE_M: f32 = 0.25;
const AHEAD_M: [f32; 2] = [0.24, 0.70];
const UP_M: [f32; 2] = [-0.55, 0.30];
/// The box whose place in the picture says which part of it is looked at.
const BOX_AHEAD_M: [f32; 2] = [0.30, 0.60];
const BOX_UP_M: [f32; 2] = [-0.34, 0.12];
const COLUMNS: usize = 128;
/// One thing ends and a further one begins: this much (m) from one row to the next.
const JUMP_M: f32 = 0.04;
/// The rim from its upper edge down to what is behind it (m).
const THICK_M: [f32; 2] = [0.010, 0.075];
/// What is further than this (m) is not looked at.
const FAR_M: f32 = 1.0;
/// The part of the rim looked at, to each side of its top (m): further round it falls steeply.
const REACH_M: f32 = 0.11;
/// Points this far (m) off an arc are not on it.
const OFF_M: f32 = 0.003;
/// An arc's points are at one distance: this far (m) from their middle one at most.
const SAME_AHEAD_M: f32 = 0.035;
/// Columns an arc must have at least.
const LEAST: usize = 16;
/// How round it may be: 1 / m, the cosine of the wheel's lean over its radius. (Seen: 4.2 to 6.8.)
const ROUND: [f32; 2] = [2.2, 9.0];
/// The arc's middle stands this high (m) over its ends at least: a straight edge does not.
const BOW_M: f32 = 0.006;
/// A gap between two of its points (a hand on the rim) at most (m).
const GAP_M: f32 = 0.045;
/// The roof: this far ahead at most and to each side, and this far over the eyes at least (m).
const ROOF_AHEAD_M: f32 = 0.45;
const ROOF_SIDE_M: f32 = 0.10;
const ROOF_UP_M: f32 = 0.03;
/// Columns that must see it.
const ROOF_LEAST: usize = 24;

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn each(f: impl FnMut(usize) -> f32) -> V3 {
    std::array::from_fn(f)
}

impl View {
    /// The camera `cam` in the axes of a character whose ahead and up are `ahead` and `up` (world),
    /// with its eye point at `eye` and the picture moved from there by `moved` (world). `None`: one
    /// of them is not what it should be.
    fn of(cam: &Cam, size: [u32; 2], [eye, moved, ahead, up]: [V3; 4]) -> Option<View> {
        let unit = |v: V3| (dot(v, v) - 1.0).abs() < 0.02;
        let sane = cam.sane()
            && unit(ahead)
            && unit(up)
            && dot(ahead, up).abs() < 0.02
            && eye.iter().chain(&moved).all(|v| v.abs() < 3.0)
            && size.iter().all(|n| *n >= 64)
            && cam.shift.iter().all(|v| v.abs() < 1.0);
        if !sane {
            return None;
        }
        let right = [
            ahead[1] * up[2] - ahead[2] * up[1],
            ahead[2] * up[0] - ahead[0] * up[2],
            ahead[0] * up[1] - ahead[1] * up[0],
        ];
        let own = |v: V3| [dot(v, right), dot(v, ahead), dot(v, up)];
        let row = |i: usize| own([cam.m[i * 4], cam.m[i * 4 + 1], cam.m[i * 4 + 2]]);
        let by = own(moved);
        // (The angle is the one up and down: the road is flat in the pictures only with that.)
        let tall = (cam.fov_deg.to_radians() * 0.5).tan();
        let aspect = if cam.aspect > 0.0 {
            cam.aspect
        } else {
            size[0] as f32 / size[1] as f32
        };
        Some(View {
            turn: [row(0), row(1), row(2)],
            at: each(|k| eye[k] + by[k]),
            eye,
            half: [tall * aspect, tall],
            shift: cam.shift,
            near: cam.near,
            size,
        })
    }

    /// The way through the middle of a pixel, one metre along the camera's own ahead.
    fn way(&self, x: f32, y: f32) -> V3 {
        let [w, h] = self.size.map(|n| n as f32);
        let side = (2.0 * (x + 0.5) / w - 1.0 + self.shift[0]) * self.half[0];
        let up = (1.0 - 2.0 * (y + 0.5) / h + self.shift[1]) * self.half[1];
        each(|k| self.turn[1][k] + side * self.turn[0][k] + up * self.turn[2][k])
    }

    /// The first and last column, and the row below the last one, of the part of the picture in
    /// which a wheel can be (`None`: it is not in it).
    fn part(&self) -> Option<([u32; 2], u32)> {
        let [w, h] = self.size.map(|n| n as f32);
        let (mut x, mut low) = ([f32::MAX, f32::MIN], 0f32);
        for i in 0..8usize {
            let side = [-SIDE_M, SIDE_M][i & 1];
            let p = [side, BOX_AHEAD_M[(i >> 1) & 1], BOX_UP_M[i >> 2]];
            let d = each(|k| self.eye[k] + p[k] - self.at[k]);
            let along = dot(d, self.turn[1]);
            if along < 0.05 {
                return None;
            }
            let px = (dot(d, self.turn[0]) / along / self.half[0] - self.shift[0] + 1.0) * 0.5 * w;
            let py = (1.0 + self.shift[1] - dot(d, self.turn[2]) / along / self.half[1]) * 0.5 * h;
            x = [x[0].min(px), x[1].max(px)];
            low = low.max(py);
        }
        let x = x.map(|v| v.clamp(0.0, w - 1.0) as u32);
        let low = low.clamp(0.0, h) as u32;
        // (Too little of it in sight: a look to a side, or up.)
        (x[1] >= x[0] + self.size[0] * 15 / 100 && low >= self.size[1] / 4).then_some((x, low))
    }
}

/// A picture's depth as rows of `pitch` floats.
pub(crate) struct Depths<'a> {
    pub data: &'a [f32],
    pub pitch: usize,
}

/// Looks for the steering wheel. Also the roof's height (the character's axes, m), if it is seen.
pub(crate) fn look(picture: &Depths, v: &View) -> (Seen, Option<f32>) {
    let Some((x, low)) = v.part() else {
        return (Seen::Aside, None);
    };
    let (w, rows) = (v.size[0] as usize, low as usize);
    if rows == 0 || w > picture.pitch || (rows - 1) * picture.pitch + w > picture.data.len() {
        return (Seen::Nothing, None);
    }
    let (edges, roof) = edges(picture, v, x, rows);
    (rim(&edges, v.eye), roof)
}

/// An edge whose thickness is not known yet: its place, its row and its distance.
type Open = (V3, usize, f32);

/// The upper edges of thin things where a wheel can be, and the roof over the driver.
fn edges(picture: &Depths, v: &View, x: [u32; 2], rows: usize) -> (Vec<V3>, Option<f32>) {
    let (mut edges, mut roofs) = (Vec::with_capacity(4 * COLUMNS), Vec::new());
    let across = (x[1] - x[0]) as f32 / COLUMNS as f32;
    // A row's height one metre away.
    let row_m = 2.0 * v.half[1] / v.size[1] as f32;
    let can_be = |e: V3| {
        e[0].abs() < SIDE_M
            && (AHEAD_M[0]..AHEAD_M[1]).contains(&e[1])
            && (UP_M[0]..UP_M[1]).contains(&e[2])
    };
    for c in 0..COLUMNS {
        let x = x[0] as usize + ((c as f32 + 0.5) * across) as usize;
        // (The way at a row is the one at the first row and so many steps of this.)
        let (first, next) = (v.way(x as f32, 0.0), v.way(x as f32, 1.0));
        let (mut roof, mut before, mut open) = (f32::MAX, None, None::<Open>);
        for y in 0..rows {
            let d = picture.data[y * picture.pitch + x];
            let z = if d > v.near / 100.0 {
                v.near / d
            } else {
                100.0
            };
            let was = before.replace(z).unwrap_or(z);
            if let Some((edge, row, far)) = open {
                let thick = (y - row) as f32 * row_m * far;
                if z - was > JUMP_M {
                    if (THICK_M[0]..THICK_M[1]).contains(&thick) {
                        edges.push(edge);
                    }
                    open = None;
                } else if thick > THICK_M[1] || was - z > JUMP_M {
                    open = None;
                }
            }
            if z >= FAR_M {
                continue;
            }
            let p = each(|k| v.at[k] + z * (first[k] + y as f32 * (next[k] - first[k])));
            let e = each(|k| p[k] - v.eye[k]);
            if e[2] > ROOF_UP_M && (0.0..ROOF_AHEAD_M).contains(&e[1]) && e[0].abs() < ROOF_SIDE_M {
                roof = roof.min(p[2]);
            }
            if was - z > JUMP_M && can_be(e) {
                open = Some((p, y, z));
            }
        }
        if roof < f32::MAX {
            roofs.push(roof);
        }
    }
    roofs.sort_by(f32::total_cmp);
    let roof = (roofs.len() >= ROOF_LEAST).then(|| roofs[roofs.len() / 2]);
    (edges, roof)
}

/// How far under the top of a circle of a car's wheel (0.19 m) a point `s` to the side of it is, made
/// as round at the top as `round` says.
fn fall(s: f32, round: f32) -> f32 {
    const R: f32 = 0.19;
    round * R * (R - (R * R - s * s).max(0.0).sqrt())
}

/// The arc `up = a + b s + c s^2` (`s` from `mid`) nearest to points, and how far they are off it.
struct Arc {
    a: f64,
    b: f64,
    c: f64,
    mid: f64,
    rms: f64,
}

impl Arc {
    fn of(points: &[V3]) -> Option<Arc> {
        let n = points.len() as f64;
        let mid = points.iter().map(|p| f64::from(p[0])).sum::<f64>() / n;
        let (mut s, mut t) = ([0f64; 5], [0f64; 3]);
        for p in points {
            let (d, mut q) = (f64::from(p[0]) - mid, 1.0);
            for (i, s) in s.iter_mut().enumerate() {
                *s += q;
                if let Some(t) = t.get_mut(i) {
                    *t += q * f64::from(p[2]);
                }
                q *= d;
            }
        }
        // (`s[1]` is 0: `s` counts from the middle of the points.)
        let det = s[2] * (s[0] * s[4] - s[2] * s[2]) - s[0] * s[3] * s[3];
        if det.is_nan() || det.abs() < 1e-18 {
            return None;
        }
        let c = (s[2] * (s[0] * t[2] - s[2] * t[0]) - s[0] * s[3] * t[1]) / det;
        let b = (t[1] - c * s[3]) / s[2];
        let a = (t[0] - c * s[2]) / s[0];
        let mut arc = Arc {
            a,
            b,
            c,
            mid,
            rms: 0.0,
        };
        arc.rms = (points.iter().map(|p| arc.off(*p).powi(2)).sum::<f64>() / n).sqrt();
        Some(arc)
    }

    fn off(&self, p: V3) -> f64 {
        let s = f64::from(p[0]) - self.mid;
        f64::from(p[2]) - (self.a + s * (self.b + s * self.c))
    }
}

/// The wheel's rim among the edges, its top not far to a side of the eyes and as far ahead of them as
/// a wheel is (`eye`: where they are, without the headset's own movement).
fn rim(edges: &[V3], [eye, back, _]: V3) -> Seen {
    if edges.len() < LEAST {
        return Seen::Nothing;
    }
    // The arc with the most of them on it, of all that a wheel's can be: the side its top is at, how
    // round it is, its height.
    let (mut best, mut near) = ((0, 0.0, Vec::new()), Vec::with_capacity(edges.len()));
    for i in -15..=15 {
        let mid = eye + i as f32 * 0.01;
        for round in [3.0, 4.0, 5.0, 6.0, 7.5] {
            near.clear();
            let on = edges.iter().filter(|p| (p[0] - mid).abs() <= REACH_M);
            near.extend(on.map(|p| (p[2] + fall(p[0] - mid, round), *p)));
            near.sort_by(|a: &(f32, V3), b| a.0.total_cmp(&b.0));
            let mut from = 0;
            for to in 0..near.len() {
                while near[to].0 - near[from].0 > 2.0 * OFF_M {
                    from += 1;
                }
                if to - from + 1 > best.0 {
                    let all = near[from..=to].iter().map(|p| p.1).collect::<Vec<V3>>();
                    best = (to - from + 1, mid, all);
                }
            }
        }
    }
    let (many, mid, mut on) = best;
    if many < LEAST {
        return Seen::NoArc;
    }
    // At one distance; and then the arc itself, from all that is on it.
    on.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let ahead = on[on.len() / 2][1];
    on.retain(|p| (p[1] - ahead).abs() < SAME_AHEAD_M);
    let mut arc = Arc::of(&on);
    for _ in 0..2 {
        let Some(was) = arc else { return Seen::NoArc };
        on.clear();
        on.extend(edges.iter().filter(|p| {
            (p[0] - mid).abs() <= REACH_M
                && (p[1] - ahead).abs() < SAME_AHEAD_M
                && was.off(**p).abs() < f64::from(OFF_M)
        }));
        if on.len() < LEAST {
            return Seen::NoArc;
        }
        arc = Arc::of(&on);
    }
    let Some(arc) = arc else { return Seen::NoArc };
    on.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (left, right) = (on[0][0], on[on.len() - 1][0]);
    let wide = right - left;
    let round = -2.0 * arc.c as f32;
    let gap = on.windows(2).map(|p| p[1][0] - p[0][0]).fold(0.0, f32::max);
    if !(ROUND[0]..ROUND[1]).contains(&round)
        || round * wide * wide / 8.0 < BOW_M
        || gap > GAP_M
        || !(0.25..0.65).contains(&(ahead - back))
    {
        return Seen::NotAWheel;
    }
    let top = -arc.b / (2.0 * arc.c);
    let up = (arc.a + top * (arc.b + top * arc.c)) as f32;
    let (side, rms) = ((arc.mid + top) as f32, arc.rms as f32);
    // Its top is among what was seen of it: well inside, or, where a hand hides one side, just inside
    // a longer and cleaner arc.
    let inside = (side - left).min(right - side);
    let whole = inside > 0.035 && wide > 0.095 && rms < 0.0012;
    let half = inside > 0.010 && wide > 0.110 && rms < 0.0008;
    if !(whole || half) || (side - eye).abs() > 0.20 {
        return Seen::NotAWheel;
    }
    Seen::Rim {
        top: [side, ahead, up],
        wide,
        rms,
    }
}

// ---- The mod's asking, and the answer ----------------------------------------------------------------

fn rd(base: usize, off: usize) -> u32 {
    // SAFETY: our own mapping of SIZE bytes, never unmapped; `off` is inside it.
    unsafe { std::ptr::read_volatile((base + off) as *const u32) }
}

fn wr(base: usize, off: usize, v: u32) {
    // SAFETY: as above.
    unsafe { std::ptr::write_volatile((base + off) as *mut u32, v) }
}

/// The last look that was answered or is being worked on.
static TAKEN: AtomicU32 = AtomicU32::new(0);

/// The look the mod asks for and nobody works on yet (0: none).
fn asked() -> u32 {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return 0;
    }
    let ask = rd(b, ASK);
    if ask == TAKEN.load(Ordering::Relaxed) {
        0
    } else {
        ask
    }
}

/// The mod wants the wheel looked for: depth copies are wanted for it too.
pub(crate) fn wanted() -> bool {
    asked() != 0
}

fn answer(ask: u32, seen: Seen, roof: Option<f32>) {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return;
    }
    let (top, wide, rms) = match seen {
        Seen::Rim { top, wide, rms } => (top, wide, rms),
        _ => ([0.0; 3], 0.0, 0.0),
    };
    wr(b, 16, seen.word());
    let all = [top[0], top[1], top[2], roof.unwrap_or(NO_ROOF), wide, rms];
    for (k, v) in all.iter().enumerate() {
        wr(b, 20 + 4 * k, v.to_bits());
    }
    fence(Ordering::SeqCst);
    wr(b, ANSWER, ask);
}

/// What the mod wrote of the frame `count`: the eye point, what the picture was moved by, and the
/// character's ahead and up.
fn frame(count: u32) -> Option<[V3; 4]> {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 || count == 0 {
        return None;
    }
    let slot = HEAD + (count as usize % SLOTS) * SLOT;
    if rd(b, slot) != count {
        return None;
    }
    fence(Ordering::Acquire);
    let v = [0, 1, 2, 3].map(|i| each(|k| f32::from_bits(rd(b, slot + 4 + 12 * i + 4 * k))));
    fence(Ordering::Acquire);
    (rd(b, slot) == count && v.iter().flatten().all(|v| v.is_finite())).then_some(v)
}

// ---- The copy to the processor -----------------------------------------------------------------------

/// Memory the card copies a depth picture into and the processor reads.
struct Buffer {
    res: ID3D12Resource,
    fp: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
}

struct Job {
    ask: u32,
    view: View,
}

enum Stage {
    /// No memory yet: made once a picture's size is known.
    Empty,
    /// Memory for pictures of this size is to be made, by the thread.
    Make(ID3D12Device, D3D12_RESOURCE_DESC),
    Ready,
    /// The copy is in the list that is being recorded.
    Recorded(Job),
    /// It was given to the card: done when the fence is at the value.
    Sent(Job, ID3D12Fence, u64),
    /// The thread is at it.
    Working,
    /// It cannot be done in this run.
    Failed,
}

struct Work {
    stage: Stage,
    buffer: Option<Buffer>,
    thread: bool,
}

static WORK: Mutex<Work> = Mutex::new(Work {
    stage: Stage::Empty,
    buffer: None,
    thread: false,
});
static WAKE: Condvar = Condvar::new();
/// A copy is in the open list (so that [`sent`], at every present, need not look).
static OPEN: AtomicU32 = AtomicU32::new(0);

/// At a present, with the list of the copies open: the part of this picture's depth in which a wheel
/// can be is copied out, if the mod asks for a look and the thread is free.
pub(crate) unsafe fn record(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    depth: Option<&Depth>,
) {
    let ask = asked();
    if ask == 0 {
        return;
    }
    let (Some(depth), Ok(mut work)) = (depth, WORK.try_lock()) else {
        return;
    };
    if !matches!(work.stage, Stage::Empty | Stage::Ready) {
        return;
    }
    let desc = depth.tex.GetDesc();
    let fits = |b: &&Buffer| {
        u64::from(b.fp.Footprint.Width) == desc.Width && b.fp.Footprint.Height == desc.Height
    };
    let Some(buffer) = work.buffer.as_ref().filter(fits) else {
        // (The first time, and when the game's picture gets another size.)
        work.stage = Stage::Make(device.clone(), desc);
        if !work.thread {
            work.thread = true;
            let made = std::thread::Builder::new()
                .name("vivr_host wheel".into())
                .spawn(|| crate::guarded("the look for the steering wheel", thread));
            if let Err(e) = made {
                work.stage = Stage::Failed;
                log!("veh_eye_wheel: no thread for it: {e}");
            }
        }
        WAKE.notify_one();
        return;
    };
    // The frame the depth is of: its camera, and what the mod said of the character then.
    let count = depth.frame.map_or(0, |f| f.count);
    let (Some(cam), Some(told)) = (crate::cam::lookup(count), frame(count)) else {
        return;
    };
    let Some(view) = View::of(&cam, [depth.used.0, depth.used.1], told) else {
        return;
    };
    TAKEN.store(ask, Ordering::Relaxed);
    let Some((x, rows)) = view.part() else {
        answer(ask, Seen::Aside, None);
        return;
    };
    let part = D3D12_BOX {
        left: x[0],
        top: 0,
        front: 0,
        right: x[1] + 1,
        bottom: rows,
        back: 1,
    };
    let (shown, copied) = (
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        D3D12_RESOURCE_STATE_COPY_SOURCE,
    );
    list.ResourceBarrier(&[transition(&depth.tex, shown, copied)]);
    dump::copy_part(list, &depth.tex, &buffer.res, buffer.fp, Some(&part));
    list.ResourceBarrier(&[transition(&depth.tex, copied, shown)]);
    work.stage = Stage::Recorded(Job { ask, view });
    OPEN.store(1, Ordering::Relaxed);
}

/// That list was given to the card: done once `fence` is at `value`.
pub(crate) fn sent(fence: &ID3D12Fence, value: u64) {
    if OPEN.load(Ordering::Relaxed) == 0 {
        return;
    }
    // (The thread sleeps in this stage: it holds the lock for a moment at most.)
    let mut work = WORK.lock().unwrap_or_else(|e| e.into_inner());
    OPEN.store(0, Ordering::Relaxed);
    work.stage = match std::mem::replace(&mut work.stage, Stage::Working) {
        Stage::Recorded(job) => Stage::Sent(job, fence.clone(), value),
        other => other,
    };
    WAKE.notify_one();
}

/// The thread that makes the memory, waits for the card and looks for the wheel: asleep but for a few
/// milliseconds after each copy.
fn thread() {
    // SAFETY: this thread's own handle.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let lock = || WORK.lock().unwrap_or_else(|e| e.into_inner());
    let mut work = lock();
    loop {
        match std::mem::replace(&mut work.stage, Stage::Working) {
            Stage::Make(device, desc) => {
                // (No copy into the old memory is under way in this stage.)
                work.buffer = None;
                drop(work);
                // SAFETY: plain calls on a live device.
                let made = unsafe { dump::readback(&device, &desc) };
                work = lock();
                let Some((res, fp)) = made else {
                    work.stage = Stage::Failed;
                    log!("veh_eye_wheel: no memory to read the depth with: the wheel is not looked for in this run");
                    return;
                };
                work.buffer = Some(Buffer { res, fp });
                work.stage = Stage::Ready;
            }
            Stage::Sent(job, fence, value) => {
                let Some(buffer) = work.buffer.take() else {
                    work.stage = Stage::Empty;
                    continue;
                };
                drop(work);
                let start = Instant::now();
                // SAFETY: a live fence, and memory the card is done with once it is at the value.
                let (seen, roof) = unsafe {
                    while fence.GetCompletedValue() < value
                        && start.elapsed() < Duration::from_secs(2)
                    {
                        std::thread::sleep(Duration::from_millis(3));
                    }
                    if fence.GetCompletedValue() >= value {
                        read(&buffer, &job.view)
                    } else {
                        (Seen::Nothing, None)
                    }
                };
                answer(job.ask, seen, roof);
                work = lock();
                work.buffer = Some(buffer);
                work.stage = Stage::Ready;
            }
            other => {
                work.stage = other;
                work = WAKE.wait(work).unwrap_or_else(|e| e.into_inner());
            }
        }
    }
}

unsafe fn read(buffer: &Buffer, view: &View) -> (Seen, Option<f32>) {
    let mut at: *mut std::ffi::c_void = std::ptr::null_mut();
    if buffer.res.Map(0, None, Some(&mut at)).is_err() || at.is_null() {
        return (Seen::Nothing, None);
    }
    let f = &buffer.fp.Footprint;
    // (Rows are a multiple of 256 bytes apart; the last one may end with its last float.)
    let (pitch, rows) = (f.RowPitch as usize / 4, f.Height as usize);
    // SAFETY: the whole buffer is mapped, and the picture's rows are inside it.
    let data = std::slice::from_raw_parts(
        at.cast::<u8>().add(buffer.fp.Offset as usize).cast::<f32>(),
        pitch * rows.saturating_sub(1) + f.Width as usize,
    );
    let out = look(&Depths { data, pitch }, view);
    buffer.res.Unmap(0, None);
    out
}

#[cfg(test)]
#[path = "rimsee_tests.rs"]
mod tests;
