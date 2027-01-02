//! (0.5.42) Rings of light at the places where a hand has something to do: where the magazine is
//! taken and where it goes in, a door or a loose thing in reach. The mod (vivr 0.9.180, guide.rs)
//! says where they are, in the headset's space and for the head pose it drew the frame with; here
//! each is a small quad of its own that faces the head, shown with the picture of that same pose,
//! so it stays on the gun however old the picture is.
//!
//! The block `Local\VivrMarks1` ("VRK1", 160 bytes): 0 magic, 4 version, 8 sequence (odd while it
//! is written), 12 the VRP1 pose, 16 how many, then from 32 for each: x, y, z, radius (m, f32) and
//! kind (u32: 0 go there, 1 there it is).
//! (0.5.47) Kind 2 is no ring: while the player's eye is at a rifle's scope the game's picture is
//! what is seen in it (vivr 0.9.186, scope.rs), and this says where it is shown and how big.
//! (Version 3) What the phone points at (vivr, phoneaim.rs): kind 3 the end of its line, kind 4 the
//! same on a vehicle, and kind 5, with either, where the beam to it starts (its radius is half
//! the beam's width). These lie on what the picture shows, so they are put as deep as the picture
//! shows it ([`aim_quads`]); so are the rings ([`ring_quads`]). With `marks_behind` the rings and the wires are in the
//! eyes' pictures themselves, covered by what is nearer there ([`Pieces`]).
//! (Version 4) Kind 6 is the dot where the gun's shot lands (vivr, aimdot.rs), as deep as the phone's
//! marks: above the low byte how solid it is (hundredths), and its radius is for each metre that it
//! is away: as large to the eye anywhere.
//! (Version 5) Kind 7 is a wire in a hotwire (vivr, wires.rs): two marks one after the other are its two
//! ends, the radius half its width; bit 8 its colour (0 red, 1 green), bit 9 that its bare end glows, and from bit 16 on half the side (mm) of
//! the spark at the second one (0: none). It sags a little ([`wire_line`]). As deep as the hands that hold it, which
//! are in the picture: so near `stereo_max` holds things back, and that is reckoned with ([`Held`]).
//! (Version 6) Room for six marks (four before), and kind 9: where a hand is that the game does not draw (vivr,
//! wires.rs), a ring as deep as the wires.
//! (Version 7) Above the low byte of kinds 0 and 1: how much there is of a ring that comes or goes (1 to 99 hundredths;
//! 0: all of it). And bit 10 of kind 7: a hand has that wire.
//! Kind 8, with kind 3 or 4, is no place: the way the surface looks that the phone's mark lies on (length
//! 1). Without it the mark faces the eyes, as with an older host. And an end smaller than
//! [`LEAST_END_M`] says that the line meets nothing: no mark, and the beam fades out.

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::atomic::{fence, AtomicUsize, Ordering};

use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

pub(crate) const MAGIC: u32 = 0x314B_5256; // "VRK1"
pub(crate) const SIZE: usize = 160;
pub(crate) const MOST: usize = 6;
const FIRST: usize = 32;
const EACH: usize = 20;
/// Sets kept, for a picture some frames old.
const KEPT: usize = 32;
/// A set this many poses older than the picture's is no longer true.
const OLD: u32 = 40;

/// The picture: a ring of each kind side by side, then the end of the phone's line, off and on a
/// vehicle, and its beam, the gun's dots, the wires with their spark, and the end of the phone's line on a
/// vehicle that cannot be scanned yet ([`tile`]).
pub(crate) const SIDE: u32 = 128;
pub(crate) const TILES: u32 = 8;

/// Kinds 3 to 5: the end of the phone's line, the same on a vehicle, where the beam starts.
pub(crate) const AIM: u32 = 3;
pub(crate) const AIM_ON: u32 = 4;
pub(crate) const BEAM: u32 = 5;
/// The end of the phone's line on a vehicle that cannot be scanned yet (version 6).
pub(crate) const AIM_SOON: u32 = 10;
/// The gun's dot: a tile has it [`DOT_CELL`] pixels wide, [`DOT_ROW`] in a row, one for each
/// step of how solid it is (`aim_dot_alpha`, 0.2 to 1.0 by 0.05). That small, because it is shown some
/// ten pixels wide: a larger picture would be thinned out, and flicker.
pub(crate) const DOT: u32 = 6;
const DOT_CELL: u32 = 25;
const DOT_ROW: u32 = 5;
const DOT_STEPS: u32 = 17;
/// A wire's end, two of them for each: the last tile has the red one, the green one, the spark, and the bare copper as it
/// is and glowing (left, top, width, height in it).
pub(crate) const WIRE: u32 = 7;
const WIRE_RED: [i32; 4] = [0, 8, 128, 16];
const WIRE_GREEN: [i32; 4] = [0, 32, 128, 16];
const WIRE_SPARK: [i32; 4] = [0, 64, 64, 64];
const WIRE_BARE: [i32; 4] = [64, 112, 64, 16];
const WIRE_LIT: [i32; 4] = [96, 96, 32, 16];
/// So much of a wire's end is bare (m); so long it is (the mod's `LONG_M`), and what is not stretched hangs through.
const BARE_M: f32 = 0.025;
const WIRE_M: f32 = 0.60;
/// The way the surface looks at the end of the phone's line.
pub(crate) const FACE: u32 = 8;
/// A smaller end of the phone's line is none (m).
const LEAST_END_M: f32 = 0.01;
/// The phone's mark is not turned farther from the eyes than this (the least cosine): on the ground far
/// away nothing would be left of it.
const LEAST_FACE: f32 = 0.5;
/// Also in the wires' tile, where that is free: the beam that fades out, and the phone's marks again but
/// small (the last one's in the dots' tile, below them). Far away they are some ten pixels wide, and the
/// large pictures would be thinned out, and flicker. Each with its tile and its place there.
const BEAM_FADES: [i32; 4] = [0, 48, 128, 16];
const SMALL: [(u32, i32, [i32; 4]); 6] = [
    (AIM_ON, 6, [64, 64, 32, 32]),
    (AIM, 6, [96, 64, 32, 32]),
    (AIM_ON, 6, [64, 96, 16, 16]),
    (AIM, 6, [80, 96, 16, 16]),
    (AIM_SOON, 5, [64, 80, 32, 32]),
    (AIM_SOON, 5, [100, 80, 16, 16]),
];
/// About so many pixels of the headset for each radian: which of the pictures is the nearest in size.
const PX_A_RADIAN: f32 = 1300.0;
/// A part of the dots' tile with nothing in it, for a ring that is almost gone. It keeps its quad as long: the panel's
/// quad is the next, and a runtime that shows a list's place with the picture it had there before would show the ring
/// on the panel for a moment.
const CLEAR: [i32; 4] = [5 * SIDE as i32 + 51, 77, 12, 20];
/// A hand that is not drawn, with the wires.
pub(crate) const HAND: u32 = 9;
/// The hole in the middle of the game's interface while the phone aims (its radius in heights of the
/// picture): the app's own aimer is there, and lies on the panel, not on what is aimed at.
pub(crate) const AIM_HOLE: f32 = 0.12;

/// Whether it is a ring at a hand's place.
pub(crate) fn is_ring(m: &Mark) -> bool {
    m.kind & 0xff < SCOPE
}

/// Where a kind's picture is among the tiles (pixels: left, top, width, height).
pub(crate) fn tile(kind: u32) -> [i32; 4] {
    let side = SIDE as i32;
    let n = match kind {
        k if k & 0xff == DOT => {
            let step = (((k >> 8).clamp(20, 100) - 20 + 2) / 5).min(DOT_STEPS - 1);
            let cell = DOT_CELL as i32;
            let (x, y) = ((step % DOT_ROW) as i32, (step / DOT_ROW) as i32);
            return [5 * side + x * cell, y * cell, cell, cell];
        }
        k if k & 0xff == WIRE => {
            let [x, y, w, h] = if k >> 8 & 1 == 1 {
                WIRE_GREEN
            } else {
                WIRE_RED
            };
            return [6 * side + x, y, w, h];
        }
        0 => 0,
        AIM => 2,
        AIM_ON => 3,
        BEAM => 4,
        AIM_SOON => 7,
        _ => 1,
    };
    [n * side, 0, side, side]
}

/// The picture for the end of the phone's line, its quad as wide as this part of its distance.
fn end_tile(kind: u32, part: f32) -> [i32; 4] {
    let side = match part * PX_A_RADIAN {
        px if px >= 48.0 => return tile(kind),
        px if px >= 20.0 => 32,
        _ => 16,
    };
    SMALL
        .iter()
        .find(|(k, _, t)| *k == kind && t[2] == side)
        .map_or(tile(kind), |(_, n, [x, y, w, h])| {
            [n * SIDE as i32 + x, *y, *w, *h]
        })
}

static BLOCK: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_block(at: usize) {
    BLOCK.store(at, Ordering::Release);
}

pub(crate) fn has_block() -> bool {
    BLOCK.load(Ordering::Acquire) != 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Mark {
    pub at: [f32; 3],
    pub radius: f32,
    pub kind: u32,
}

#[derive(Clone, Copy, Default)]
struct Set {
    pose: u32,
    n: usize,
    marks: [Mark; MOST],
}

fn read() -> Option<Set> {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return None;
    }
    // SAFETY: our own mapping of SIZE bytes, never unmapped; every offset below is inside it.
    let rd = |off: usize| unsafe { std::ptr::read_volatile((b + off) as *const u32) };
    for _ in 0..3 {
        let seq = rd(8);
        if seq & 1 != 0 {
            continue;
        }
        fence(Ordering::SeqCst);
        let mut s = Set {
            pose: rd(12),
            n: (rd(16) as usize).min(MOST),
            ..Set::default()
        };
        for (i, m) in s.marks.iter_mut().enumerate() {
            let at = FIRST + EACH * i;
            let f = |k: usize| f32::from_bits(rd(at + 4 * k));
            *m = Mark {
                at: [f(0), f(1), f(2)],
                radius: f(3),
                kind: rd(at + 16),
            };
        }
        fence(Ordering::SeqCst);
        if rd(8) == seq {
            return Some(s);
        }
    }
    None
}

#[derive(Default)]
pub(crate) struct Marks {
    sets: Vec<Set>,
}

impl Marks {
    /// Every headset frame: what the mod says now is kept.
    pub(crate) fn look(&mut self) {
        if let Some(s) = read() {
            self.keep(s);
        }
    }

    fn keep(&mut self, s: Set) {
        if s.pose == 0 {
            self.sets.clear();
            return;
        }
        match self.sets.last_mut() {
            Some(l) if l.pose == s.pose => *l = s,
            _ => {
                if self.sets.len() >= KEPT {
                    self.sets.remove(0);
                }
                self.sets.push(s);
            }
        }
    }

    fn set(&self, pose: u32) -> Option<&Set> {
        self.sets
            .iter()
            .rev()
            .find(|s| (pose.wrapping_sub(s.pose) as i32) >= 0 && pose.wrapping_sub(s.pose) <= OLD)
    }

    /// How many poses before `pose` that set is for.
    pub(crate) fn age(&self, pose: u32) -> u32 {
        // (The numbers go up by two.)
        self.set(pose).map_or(0, |s| pose.wrapping_sub(s.pose) / 2)
    }

    /// The marks for a picture drawn with the head pose `pose`: its own, or the last before it.
    pub(crate) fn of(&self, pose: u32) -> impl Iterator<Item = Mark> + '_ {
        self.set(pose)
            .into_iter()
            .flat_map(|s| s.marks[..s.n].iter().copied())
            .filter(|m| m.at.iter().all(|v| v.is_finite()) && sized(m))
    }
}

/// Its size is one that the mod gives: a dot's is for each metre.
fn sized(m: &Mark) -> bool {
    if m.kind & 0xff == DOT {
        (0.0004..0.2).contains(&m.radius)
    } else if m.kind & 0xff == WIRE {
        (0.001..0.02).contains(&m.radius)
    } else if m.kind & 0xff == FACE {
        (0.8..1.2).contains(&m.at.iter().map(|v| v * v).sum::<f32>())
    } else {
        (0.005..0.5).contains(&m.radius)
    }
}

/// How the eyes' pictures are made from the game's one, as far as it says where a thing is seen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Depth {
    /// The distance between the eyes (m), and the part of it that is used (`stereo_strength`; 0 with
    /// one picture for both).
    pub ipd: f32,
    pub strength: f32,
    /// -1 to 1: the eye that sees the game's own picture (`clean_eye`, `aim_eye`).
    pub side: f32,
    /// What near things are held back by, for the wires and the hands at them (`None`: by nothing).
    pub held: Option<Held>,
}

/// The pictures of the two eyes are no further apart than `stereo_max` lets them, so the hands and the wheel are
/// seen some metres away. (Run 66: the wires, drawn at 0.7 m before a wheel seen at 3 m, were "on a different plane",
/// "directly in front of my face".)
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    /// The most that one eye's picture moves, as a part of its width, and `stereo_knee`.
    pub most: f32,
    pub knee: f32,
    /// The tangent of half the picture's width.
    pub th: f32,
}

impl Held {
    /// The move `x` as the pictures have it (render.rs `capped`).
    fn capped(&self, x: f32) -> f32 {
        if self.knee <= 0.0 {
            return x.min(self.most);
        }
        let from = (1.0 - self.knee) * self.most;
        if x <= from {
            return x;
        }
        let room = self.most - from;
        from + room * (1.0 - (-(x - from) / room).exp())
    }
}

/// Nothing is nearer to the picture than this (m).
const NEAREST_M: f32 = 0.05;

impl Depth {
    /// How many times as far a thing is seen that is `z` metres ahead of the picture.
    fn times(&self, z: f32) -> f32 {
        let far = 1.0 / self.strength.max(LEAST_STRENGTH);
        let Some(h) = self.held.filter(|_| self.strength >= LEAST_STRENGTH) else {
            return far;
        };
        // (math.rs `stereo_shift`: what it would move.)
        let x = self.ipd * self.strength / (4.0 * z.max(NEAREST_M) * h.th);
        let more = x / h.capped(x);
        if more.is_finite() {
            far * more.clamp(1.0, 1.0 / LEAST_STRENGTH)
        } else {
            far
        }
    }
}

/// The phone's line as quads: its turn, its middle, its width and height (m), its tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Quad {
    pub q: [f32; 4],
    pub p: [f32; 3],
    pub size: [f32; 2],
    pub tile: [i32; 4],
}

/// The least strength reckoned with: with none a thing is seen infinitely far.
const LEAST_STRENGTH: f32 = 1.0 / 40.0;
/// A beam that goes by the eyes closer than this (m) is not shown.
const BEAM_CLEAR_M: f32 = 0.03;

/// The eye in the middle of what the two eyes are shown, of a picture drawn from `head`.
fn eye_of(head: ([f32; 4], [f32; 3]), d: Depth) -> [f32; 3] {
    let aside = crate::math::rotate(head.0, [0.5 * d.ipd * d.side.clamp(-1.0, 1.0), 0.0, 0.0]);
    std::array::from_fn(|k| head.1[k] + aside[k])
}

/// Where the picture shows a thing in reach of the hands that is at `p`, and how many times as far that is.
fn seen_near(p: [f32; 3], head: ([f32; 4], [f32; 3]), d: Depth) -> ([f32; 3], f32) {
    let ahead = crate::math::rotate(head.0, [0.0, 0.0, -1.0]);
    let times = d.times((0..3).map(|k| (p[k] - head.1[k]) * ahead[k]).sum());
    let eye = eye_of(head, d);
    (
        std::array::from_fn(|k| eye[k] + (p[k] - head.1[k]) * times),
        times,
    )
}

/// The rings, as deep as the picture drawn from `head` shows the things they are at; `breath`: how large those
/// are now that a hand has still to go to. (They were at their true places: with a part of the eyes' distance
/// the ring of a car's handle hung "right in front of my face".)
pub(crate) fn ring_quads(
    marks: &[Mark],
    head: ([f32; 4], [f32; 3]),
    d: Depth,
    breath: f32,
) -> Vec<Quad> {
    let eye = eye_of(head, d);
    let rings = marks.iter().filter(|m| is_ring(m));
    rings
        .map(|m| {
            let (p, times) = seen_near(m.at, head, d);
            // (The ring takes three quarters of its picture.)
            let kind = m.kind & 0xff;
            let wide = 2.0 * m.radius / 0.75 * if kind == 0 { breath } else { 1.0 };
            Quad {
                q: facing(p, eye),
                p,
                size: [wide * times; 2],
                tile: if fade_of(m) < 0.5 { CLEAR } else { tile(kind) },
            }
        })
        .collect()
}

/// With `marks_behind` it is in the eyes' pictures, and no quad over them: a ring, a wire, a hand that is not drawn.
pub(crate) fn in_picture(m: &Mark) -> bool {
    is_ring(m) || m.kind & 0xff == WIRE || m.kind == HAND
}

/// (Version 7) How much there is of a ring that comes or goes (0 to 1).
fn fade_of(m: &Mark) -> f32 {
    match m.kind >> 8 & 0xff {
        0 => 1.0,
        part => (part as f32 / 100.0).min(1.0),
    }
}

/// What covers a piece: nothing does that is less than `by` metres nearer than it, and `lean` of the way from its
/// middle; from there on it is covered within `soft` metres, and `least` of it stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cover {
    pub by: f32,
    pub lean: f32,
    pub soft: f32,
    pub least: f32,
}

/// A ring lies on something, and that must not cover it: a surface seen up to 50 degrees aslant, as a car's door is
/// from above, is nearer than its middle on one side.
const RING_COVER: Cover = Cover {
    by: 0.015,
    lean: 0.95,
    soft: 0.015,
    least: 0.0,
};
/// A wider ring is round a whole thing (the mod's offers.rs), and its place is the middle of that (m).
const ROUND_IT_M: f32 = 0.05;
/// A wire hangs free, and a fist is round it.
const WIRE_COVER: Cover = Cover {
    by: 0.005,
    lean: 0.0,
    soft: 0.008,
    least: 0.0,
};
const SPARK_COVER: Cover = Cover {
    by: 0.01,
    lean: 0.0,
    soft: 0.015,
    least: 0.0,
};
/// So much of the bare end and its spark stays in sight behind the fist that holds it, or whatever else is before it:
/// fainter it is seen to be behind, and is still found.
const HELD_LEAST: f32 = 0.35;
/// In a wire's kind: a hand has it (the mod's `HELD`).
const WIRE_HELD: u32 = 1 << 10;

/// The looks of a piece, as `ps_mark` has them: the rings (the hand has to go there; it is there), the spark; from
/// the fourth on a wire (red, green, bare, bare and glowing).
const LOOK_GOAL: u32 = 0;
const LOOK_THERE: u32 = 1;
const LOOK_SPARK: u32 = 2;
const LOOK_RED: u32 = 3;
const LOOK_GREEN: u32 = 4;
const LOOK_BARE: u32 = 5;
const LOOK_LIT: u32 = 6;

/// (`marks_behind`) A piece of a mark as it is drawn into the eyes' pictures (render.rs, `ps_mark`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    /// Its middle from the game's camera: to the right, up, ahead (m). Of a wire the one end, and the other.
    pub at: [f32; 3],
    pub to: [f32; 3],
    /// A ring's radius, half a spark's or a wire's width (m).
    pub size: f32,
    pub look: u32,
    /// How much there is of it (0 to 1).
    pub fade: f32,
    pub cover: Cover,
}

/// Two wires with their sparks are 8, and [`MOST`] marks are no more than 15.
const PIECES: usize = 16;

/// The pieces of one picture, and the view it was drawn with: the near plane (m), the tangents of half its width and
/// height, and its shift (`Cam::shift`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pieces {
    pub pieces: [Option<Piece>; PIECES],
    pub near: f32,
    pub tan: (f32, f32),
    pub shift: [f32; 2],
}

impl Pieces {
    /// Those of `marks` for a picture drawn from `head`; `breath` as for [`ring_quads`].
    pub(crate) fn of(
        marks: impl Iterator<Item = Mark>,
        head: ([f32; 4], [f32; 3]),
        breath: f32,
        (near, tan, shift): (f32, (f32, f32), [f32; 2]),
    ) -> Pieces {
        let (mut all, mut n) = ([Mark::default(); MOST], 0);
        for m in marks.filter(in_picture).take(MOST) {
            all[n] = m;
            n += 1;
        }
        let all = &all[..n];
        let mut pieces = [None; PIECES];
        let mut free = pieces.iter_mut();
        let mut put = |p: Piece| {
            let p = Piece {
                at: ahead_of(head, p.at),
                to: ahead_of(head, p.to),
                ..p
            };
            if let (Some(p), Some(to)) = (p.ahead(), free.next()) {
                *to = Some(p);
            }
        };
        for m in all.iter().filter(|m| m.kind & 0xff != WIRE) {
            let goal = m.kind & 0xff == 0;
            put(Piece {
                at: m.at,
                to: m.at,
                size: m.radius * if goal { breath } else { 1.0 },
                look: if goal { LOOK_GOAL } else { LOOK_THERE },
                fade: fade_of(m),
                cover: Cover {
                    by: RING_COVER.by + (m.radius - ROUND_IT_M).max(0.0),
                    ..RING_COVER
                },
            });
        }
        let held = |m: &Mark, cover: Cover| {
            let least = if m.kind & WIRE_HELD != 0 {
                HELD_LEAST
            } else {
                cover.least
            };
            Cover { least, ..cover }
        };
        let mut wires = all.iter().filter(|m| m.kind & 0xff == WIRE);
        while let (Some(a), Some(b)) = (wires.next(), wires.next()) {
            let [from, low, bare, to] = wire_line(a.at, b.at);
            let look = [LOOK_RED, LOOK_GREEN][(b.kind >> 8 & 1) as usize];
            let end = [LOOK_BARE, LOOK_LIT][(b.kind >> 9 & 1) as usize];
            for (at, to, look, cover) in [
                (from, low, look, WIRE_COVER),
                (low, bare, look, WIRE_COVER),
                (bare, to, end, held(b, WIRE_COVER)),
            ] {
                put(Piece {
                    at,
                    to,
                    size: b.radius,
                    look,
                    fade: 1.0,
                    cover,
                });
            }
        }
        // (Over both wires.)
        for m in all
            .iter()
            .filter(|m| m.kind & 0xff == WIRE && m.kind >> 16 != 0)
        {
            put(Piece {
                at: m.at,
                to: m.at,
                size: 1.0e-3 * (m.kind >> 16).min(50) as f32,
                look: LOOK_SPARK,
                fade: 1.0,
                cover: held(m, SPARK_COVER),
            });
        }
        Pieces {
            pieces,
            near,
            tan,
            shift,
        }
    }
}

/// Where `p` is from `head`: to the right, up, ahead (m).
fn ahead_of(head: ([f32; 4], [f32; 3]), p: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = head.0;
    let off = std::array::from_fn(|k| p[k] - head.1[k]);
    let [right, up, back] = crate::math::rotate([-x, -y, -z, w], off);
    [right, up, -back]
}

impl Piece {
    /// What of it is ahead of the eyes, if anything.
    fn ahead(self) -> Option<Piece> {
        let (a, b) = (self.at, self.to);
        let sane = a.iter().chain(&b).all(|v| v.is_finite()) && self.size > 0.0;
        if !sane || a[2].max(b[2]) <= NEAREST_M {
            return None;
        }
        let cut = |p: [f32; 3], q: [f32; 3]| -> [f32; 3] {
            if p[2] >= NEAREST_M {
                return p;
            }
            let part = (NEAREST_M - p[2]) / (q[2] - p[2]);
            std::array::from_fn(|k| p[k] + (q[k] - p[k]) * part)
        };
        Some(Piece {
            at: cut(a, b),
            to: cut(b, a),
            ..self
        })
    }

    /// The part of an eye's picture of `size` pixels that it can be in (left, top, width, height), moved to either side
    /// by no more than `moved` widths of the picture. `None`: in none of it.
    pub(crate) fn part(&self, view: &Pieces, size: (u32, u32), moved: f32) -> Option<[i32; 4]> {
        // (A ring takes three quarters of its picture.)
        let wide = if self.look < LOOK_SPARK {
            self.size / 0.75
        } else {
            self.size
        };
        // From where to where it is to the side (0) or upright (1), as parts of the picture, and then in pixels.
        let span = |k: usize, tan: f32, sign: f32, moved: f32, n: f32| {
            let ends = [self.at, self.to].map(|p| {
                let (v, z) = (p[k], p[2]);
                // The most that a place `wide` from there is seen beside it (tangents).
                let beside = if z > 1.05 * wide {
                    wide * (z + v.abs()) / (z * (z - wide))
                } else {
                    f32::INFINITY
                };
                let mid = 0.5 + 0.5 * sign * (v / z / tan - view.shift[k]);
                let half = 0.5 * beside / tan + moved.abs();
                [mid - half, mid + half]
            });
            let (from, to) = (ends[0][0].min(ends[1][0]), ends[0][1].max(ends[1][1]));
            [
                (from * n - 1.0).floor().clamp(0.0, n) as i32,
                (to * n + 1.0).ceil().clamp(0.0, n) as i32,
            ]
        };
        let [left, right] = span(0, view.tan.0, 1.0, moved, size.0 as f32);
        let [top, bottom] = span(1, view.tan.1, -1.0, 0.0, size.1 as f32);
        (right > left && bottom > top).then_some([left, top, right - left, bottom - top])
    }
}

/// For the log: a ring as a picture had it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Told {
    pub kind: u32,
    /// From the head of that picture: to the right, up, ahead (m), and how many times as far a layer shows it.
    pub at: [f32; 3],
    pub times: f32,
    /// Near things are held back in that picture ([`Held`]); the ring is in the picture, and no layer.
    pub held: bool,
    pub inside: bool,
    /// The set it is from is for the head pose so many before the picture's.
    pub age: u32,
}

impl Told {
    pub(crate) fn of(
        m: &Mark,
        head: ([f32; 4], [f32; 3]),
        d: Depth,
        inside: bool,
        age: u32,
    ) -> Told {
        Told {
            kind: m.kind,
            at: ahead_of(head, m.at),
            times: seen_near(m.at, head, d).1,
            held: d.held.is_some(),
            inside,
            age,
        }
    }
}

impl std::fmt::Display for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [x, y, z] = self.at;
        write!(
            f,
            "kind {} at {}%, {x:.2} {y:.2} {z:.2} m, {}, held {}, set {} poses old",
            self.kind & 0xff,
            match self.kind >> 8 & 0xff {
                0 => 100,
                part => part,
            },
            if self.inside {
                "in the picture".to_string()
            } else {
                format!("a layer {:.2} times as far", self.times)
            },
            self.held,
            self.age
        )
    }
}

/// (Run 71: "I see the circle snap to my hud layer quickly before it disappears".) The last pictures of a ring, for
/// one line as it is over.
#[derive(Default)]
pub(crate) struct Ends {
    last: [Option<Told>; 4],
    lines: u32,
}

const END_LINES: u32 = 60;

impl Ends {
    /// Each headset frame, with the ring of the picture shown. As it is over, its last pictures, the oldest first.
    pub(crate) fn step(&mut self, now: Option<Told>) -> Option<[Option<Told>; 4]> {
        if now.is_some() {
            if self.last[3] != now {
                self.last.rotate_left(1);
                self.last[3] = now;
            }
            return None;
        }
        self.last[3]?;
        self.lines += 1;
        let last = std::mem::take(&mut self.last);
        (self.lines <= END_LINES).then_some(last)
    }
}

/// The beam and the end of the phone's line, and the gun's dot, as the picture drawn from `head` (its turn and place)
/// shows the places they are at.
///
/// With a part `s` of the eyes' distance, a thing is seen by the two eyes as if it were `1 / s` times
/// as far, the same way from the head. And with one eye on the game's own picture, all of it is half
/// the eyes' distance to that eye's side: each eye then sees the mark the way it sees the thing.
/// (A thing so near that `stereo_max` holds its shift is reckoned with for the wires and the hands at them alone,
/// not for the phone itself.)
pub(crate) fn aim_quads(marks: &[Mark], head: ([f32; 4], [f32; 3]), d: Depth) -> Vec<Quad> {
    let is_end = |m: &&Mark| matches!(m.kind, AIM | AIM_ON | AIM_SOON);
    let is_dot = |m: &&Mark| m.kind & 0xff == DOT;
    let is_wire = |m: &&Mark| m.kind & 0xff == WIRE;
    let is_hand = |m: &&Mark| m.kind == HAND;
    if !marks
        .iter()
        .any(|m| is_end(&m) || is_dot(&m) || is_wire(&m) || is_hand(&m))
    {
        return Vec::new();
    }
    let far = 1.0 / d.strength.max(LEAST_STRENGTH);
    let eye = eye_of(head, d);
    let seen =
        |p: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| eye[k] + (p[k] - head.1[k]) * far) };
    // The same for what is in reach of the hands: how many times as far, and where.
    let times = |p: [f32; 3]| seen_near(p, head, d).1;
    let seen_near = |p: [f32; 3]| seen_near(p, head, d).0;
    let mut out = Vec::with_capacity(3);
    for hand in marks.iter().filter(is_hand) {
        let p = seen_near(hand.at);
        // (The ring takes three quarters of its picture.)
        out.push(Quad {
            q: facing(p, eye),
            p,
            size: [2.0 * hand.radius / 0.75 * times(hand.at); 2],
            tile: tile(HAND),
        });
    }
    let wires: Vec<&Mark> = marks.iter().filter(is_wire).collect();
    for w in wires.as_chunks::<2>().0 {
        let [from, low, bare, to] = wire_line(w[0].at, w[1].at).map(seen_near);
        let wide = 2.0 * w[1].radius * times(w[1].at);
        let end = if w[1].kind >> 9 & 1 == 1 {
            WIRE_LIT
        } else {
            WIRE_BARE
        };
        let end = [6 * SIDE as i32 + end[0], end[1], end[2], end[3]];
        for (a, b, tile) in [
            (from, low, tile(w[1].kind)),
            (low, bare, tile(w[1].kind)),
            (bare, to, end),
        ] {
            out.extend(beam(a, b, eye, wide, tile));
        }
    }
    // (Over both wires.)
    for w in wires.iter().filter(|m| m.kind >> 16 != 0) {
        let p = seen_near(w.at);
        let [x, y, wide, high] = WIRE_SPARK;
        out.push(Quad {
            q: facing(p, eye),
            p,
            size: [2.0e-3 * (w.kind >> 16).min(50) as f32 * times(w.at); 2],
            tile: [6 * SIDE as i32 + x, y, wide, high],
        });
    }
    for dot in marks.iter().filter(is_dot) {
        let (to, off) = (seen(dot.at), [0, 1, 2].map(|k| dot.at[k] - head.1[k]));
        let away = off.iter().map(|v| v * v).sum::<f32>().sqrt();
        out.push(Quad {
            q: facing(to, eye),
            p: to,
            size: [2.0 * dot.radius * away * far; 2],
            tile: tile(dot.kind),
        });
    }
    let Some(end) = marks.iter().find(is_end) else {
        return out;
    };
    let to = seen(end.at);
    let none = end.radius < LEAST_END_M;
    if let Some(b) = marks.iter().find(|m| m.kind == BEAM) {
        let picture = if none {
            let [x, y, w, h] = BEAM_FADES;
            [6 * SIDE as i32 + x, y, w, h]
        } else {
            tile(BEAM)
        };
        out.extend(beam(seen(b.at), to, eye, 2.0 * b.radius * far, picture));
    }
    if none {
        return out;
    }
    // (The ring takes three quarters of its picture.)
    let wide = 2.0 * end.radius / 0.75 * far;
    let away = (0..3).map(|k| (to[k] - eye[k]).powi(2)).sum::<f32>().sqrt();
    out.push(Quad {
        q: marks
            .iter()
            .find(|m| m.kind == FACE)
            .map_or_else(|| facing(to, eye), |m| lying(m.at, to, eye)),
        p: to,
        size: [wide; 2],
        tile: end_tile(end.kind, wide / away.max(1e-3)),
    });
    out
}

/// The turn of a quad at `at` on a surface that looks along `face` (length 1), turned to `eye` as far as
/// [`LEAST_FACE`] asks.
fn lying(face: [f32; 3], at: [f32; 3], eye: [f32; 3]) -> [f32; 4] {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sum = |a: [f32; 3], k: f32, b: [f32; 3], l: f32| -> [f32; 3] {
        std::array::from_fn(|i| a[i] * k + b[i] * l)
    };
    let unit = |v: [f32; 3]| {
        let l = dot(v, v).sqrt();
        (l > 1e-3).then(|| v.map(|x| x / l))
    };
    let (Some(face), Some(to_eye)) = (unit(face), unit(sum(eye, 1.0, at, -1.0))) else {
        return facing(at, eye);
    };
    let c = dot(face, to_eye);
    let z = if c >= LEAST_FACE {
        face
    } else {
        let Some(aside) = unit(sum(face, 1.0, to_eye, -c)) else {
            return facing(at, eye);
        };
        sum(
            to_eye,
            LEAST_FACE,
            aside,
            (1.0 - LEAST_FACE * LEAST_FACE).sqrt(),
        )
    };
    // Upright on it, and on the ground away from the eyes.
    let up = if z[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        to_eye.map(|v| -v)
    };
    let Some(y) = unit(sum(up, 1.0, z, -dot(up, z))) else {
        return facing(at, eye);
    };
    let x = [
        y[1] * z[2] - y[2] * z[1],
        y[2] * z[0] - y[0] * z[2],
        y[0] * z[1] - y[1] * z[0],
    ];
    turn_of(x, y, z)
}

/// A wire from `a` to its bare end `b`, as a line of three pieces: where it comes from, its lowest place, where it is bare
/// from, its end. (The headset's space: up is y.)
fn wire_line(a: [f32; 3], b: [f32; 3]) -> [[f32; 3]; 4] {
    let far = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f32>().sqrt();
    let sag = (0.25 * (WIRE_M - far)).clamp(0.0, 0.15 * far);
    let mut low: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
    low[1] -= sag;
    let rest = (0..3).map(|k| (b[k] - low[k]).powi(2)).sum::<f32>().sqrt();
    let part = (BARE_M / rest.max(1e-3)).min(0.5);
    let bare = std::array::from_fn(|k| b[k] + (low[k] - b[k]) * part);
    [a, low, bare, b]
}

/// A band from `a` to `b`, `wide` across, turned about its own line to face `eye`.
fn beam(a: [f32; 3], b: [f32; 3], eye: [f32; 3], wide: f32, tile: [i32; 4]) -> Option<Quad> {
    let less = |a: [f32; 3], b: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| a[k] - b[k]) };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let unit = |v: [f32; 3]| {
        let l = dot(v, v).sqrt();
        (l, v.map(|x| x / l.max(1e-6)))
    };
    let (long, x) = unit(less(b, a));
    let from = less(eye, a);
    let along = dot(from, x);
    let (clear, z) = unit(std::array::from_fn(|k| from[k] - x[k] * along));
    if long < wide || clear < BEAM_CLEAR_M {
        return None;
    }
    let y = [
        z[1] * x[2] - z[2] * x[1],
        z[2] * x[0] - z[0] * x[2],
        z[0] * x[1] - z[1] * x[0],
    ];
    Some(Quad {
        q: turn_of(x, y, z),
        p: std::array::from_fn(|k| (a[k] + b[k]) * 0.5),
        size: [long, wide],
        tile,
    })
}

/// The turn that takes the axes to `x`, `y`, `z` (at right angles, right-handed).
fn turn_of(x: [f32; 3], y: [f32; 3], z: [f32; 3]) -> [f32; 4] {
    // Each part's size from the diagonal; the signs from the largest one.
    let t = [
        1.0 + x[0] - y[1] - z[2],
        1.0 - x[0] + y[1] - z[2],
        1.0 - x[0] - y[1] + z[2],
        1.0 + x[0] + y[1] + z[2],
    ];
    let (yz, zx, xy) = (y[2] - z[1], z[0] - x[2], x[1] - y[0]);
    let (syz, szx, sxy) = (y[2] + z[1], z[0] + x[2], x[1] + y[0]);
    let most = (0..4).max_by(|&a, &b| t[a].total_cmp(&t[b])).unwrap_or(3);
    let q = match most {
        0 => [t[0], sxy, szx, yz],
        1 => [sxy, t[1], syz, zx],
        2 => [szx, syz, t[2], xy],
        _ => [yz, zx, xy, t[3]],
    };
    let l = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
    q.map(|v| v / l)
}

/// The low byte of the kind; above it the zoom, in hundredths.
pub(crate) const SCOPE: u32 = 2;
/// How far from the head the mod puts it (m).
const SCOPE_AT_M: f32 = 1.0;
/// A picture with a wider field of view (degrees) is not a scope's.
pub(crate) const SCOPE_FOV_MOST: f32 = 30.0;
/// The scope's frame: black with a round hole and a cross; its side in pixels, and in radii of
/// the hole.
pub(crate) const FRAME_SIDE: u32 = 1024;
pub(crate) const FRAME_RADII: f32 = 2.12;

impl Marks {
    /// The phone aims now, and the end of its line is shown.
    pub(crate) fn aims(&self) -> bool {
        self.sets.last().is_some_and(|s| {
            s.marks[..s.n]
                .iter()
                .any(|m| matches!(m.kind, AIM | AIM_ON | AIM_SOON))
        })
    }

    /// Where a scope's picture drawn with `pose` is shown, if it is one.
    pub(crate) fn scope(&self, pose: u32, fov_deg: f32) -> Option<Mark> {
        (fov_deg > 0.5 && fov_deg < SCOPE_FOV_MOST)
            .then(|| self.of(pose).find(|m| m.kind & 0xff == SCOPE))
            .flatten()
    }
}

/// The part (0 to 1) of a scope's picture, `fov_deg` high, that fills the glass for the zoom asked.
pub(crate) fn scope_part(m: &Mark, fov_deg: f32) -> f32 {
    let zoom = (m.kind >> 8) as f32 * 0.01;
    if zoom < 1.0 {
        1.0
    } else {
        (m.radius / SCOPE_AT_M / zoom / (fov_deg.to_radians() * 0.5).tan()).clamp(0.1, 1.0)
    }
}

/// The scope's frame, its light already times its cover.
pub(crate) fn frame_pixels(bgra: bool) -> Vec<u8> {
    let n = FRAME_SIDE as f32;
    let mid = (n - 1.0) * 0.5;
    let hole = n / FRAME_RADII;
    let mut out = Vec::with_capacity((FRAME_SIDE * FRAME_SIDE * 4) as usize);
    for y in 0..FRAME_SIDE {
        for x in 0..FRAME_SIDE {
            let (dx, dy) = ((x as f32 - mid).abs(), (y as f32 - mid).abs());
            let r = dx.hypot(dy);
            // Black outside, and a soft shade on the last tenth of the glass.
            let outside = ((r - hole * 0.985) / 3.0).clamp(0.0, 1.0);
            let shade = ((r / hole - 0.88) / 0.12).clamp(0.0, 1.0).powi(2) * 0.75;
            // Thin lines that leave the middle free, thick ones towards the edge, a red dot.
            let (along, off) = if dx > dy { (dx, dy) } else { (dy, dx) };
            let half = if along > hole * 0.45 { 4.0 } else { 0.9 };
            let line = if along > hole * 0.035 {
                (half + 0.5 - off).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dot = (3.4 - r).clamp(0.0, 1.0);
            let cover = outside.max(shade).max(line).max(dot);
            let red = (235.0 * dot) as u8;
            let a = (255.0 * cover) as u8;
            out.extend_from_slice(&if bgra {
                [0, 0, red.min(a), a]
            } else {
                [red.min(a), 0, 0, a]
            });
        }
    }
    out
}

/// The turn of a quad at `at` that faces `head` (its +Z to the head, level).
pub(crate) fn facing(at: [f32; 3], head: [f32; 3]) -> [f32; 4] {
    let d = [head[0] - at[0], head[1] - at[1], head[2] - at[2]];
    let flat = d[0].hypot(d[2]);
    let (yaw, pitch) = (d[0].atan2(d[2]), -d[1].atan2(flat));
    let (sy, cy) = (yaw * 0.5).sin_cos();
    let (sp, cp) = (pitch * 0.5).sin_cos();
    crate::math::qmul([0.0, sy, 0.0, cy], [sp, 0.0, 0.0, cp])
}

/// The rings: `TILES * SIDE` by `SIDE` pixels, 4 bytes each, their light already times their cover.
/// Kind 0 amber, kind 1 green with its middle lit; round them a dark rim, to be seen on anything.
/// Then the end of the phone's line, a plain orange dot, and on a vehicle a thick green ring; and its beam,
/// from the hand (left) to there, soft across and fainter along. And the gun's dot, as solid as each
/// step says: red with a dark rim, as the mod paints it for the game's interface (`dot_pixels`).
pub(crate) fn pixels(bgra: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity((SIDE * SIDE * 4 * TILES) as usize);
    let mid = (SIDE as f32 - 1.0) * 0.5;
    let band = |r: f32, at: f32, half: f32| (half + 1.0 - (r - at).abs()).clamp(0.0, 1.0);
    for y in 0..SIDE {
        for x in 0..TILES * SIDE {
            let kind = x / SIDE;
            if kind == 4 {
                let along = (x % SIDE) as f32 / (SIDE - 1) as f32;
                let across = 1.0 - ((y as f32 - mid) / mid).abs();
                let a = (0.55 - 0.35 * along) * (across * across * (3.0 - 2.0 * across));
                let c = [205.0, 235.0, 255.0].map(|v| (v * a) as u8);
                let c = if bgra { [c[2], c[1], c[0]] } else { c };
                out.extend_from_slice(&[c[0], c[1], c[2], (255.0 * a) as u8]);
                continue;
            }
            if kind == 5 {
                if let Some(c) = small_pixel(5, (x % SIDE) as i32, y as i32) {
                    let c = if bgra { [c[2], c[1], c[0], c[3]] } else { c };
                    out.extend_from_slice(&c);
                    continue;
                }
                let (x, n) = (x % SIDE, DOT_CELL);
                let step = y / n * DOT_ROW + x / n;
                if x / n >= DOT_ROW || step >= DOT_STEPS {
                    out.extend_from_slice(&[0; 4]);
                    continue;
                }
                let mid = (n as f32 - 1.0) * 0.5;
                let r = ((x % n) as f32 - mid).hypot((y % n) as f32 - mid);
                // (Of a picture 32 wide there: 10.5 and 14.5 from the middle.)
                let k = n as f32 / 32.0;
                let (red, all) = [10.5, 14.5]
                    .map(|to| (to * k + 0.5 - r).clamp(0.0, 1.0))
                    .into();
                let solid = 0.2 + 0.05 * step as f32;
                let c = [255.0, 30.0, 20.0].map(|v| (v * red * solid) as u8);
                let c = if bgra { [c[2], c[1], c[0]] } else { c };
                let a = solid * (255.0 * red + 220.0 * (all - red));
                out.extend_from_slice(&[c[0], c[1], c[2], (a + 0.5) as u8]);
                continue;
            }
            if kind == 6 {
                let (x, y) = ((x % SIDE) as i32, y as i32);
                let c = small_pixel(6, x, y).unwrap_or_else(|| wire_pixel(x, y));
                let c = if bgra { [c[2], c[1], c[0], c[3]] } else { c };
                out.extend_from_slice(&c);
                continue;
            }
            if matches!(kind, 2 | 3 | 7) {
                let end = [AIM, AIM_ON, AIM_SOON][(kind as usize - 2).min(2)];
                let c = end_pixel(end, (x % SIDE) as f32 - mid, y as f32 - mid);
                let c = if bgra { [c[2], c[1], c[0], c[3]] } else { c };
                out.extend(c.map(|v| v as u8));
                continue;
            }
            let r = ((x % SIDE) as f32 - mid).hypot(y as f32 - mid);
            let (half, middle) = match kind {
                1 => (5.0, (30.0 - r).clamp(0.0, 1.0) * 0.45),
                _ => (5.0, (7.0 - r).clamp(0.0, 1.0)),
            };
            let ring = band(r, 48.0, half).max(middle);
            let glow =
                ((62.0 - r) / 14.0).clamp(0.0, 1.0) * (1.0 - ring) * band(r, 48.0, 13.0) * 0.45;
            let rgb = match kind {
                1 => [70.0, 255.0, 110.0],
                _ => [255.0, 176.0, 32.0],
            };
            let c = rgb.map(|v| (v * ring) as u8);
            let c = if bgra { [c[2], c[1], c[0]] } else { c };
            out.extend_from_slice(&[c[0], c[1], c[2], (255.0 * (ring + glow).min(1.0)) as u8]);
        }
    }
    out
}

/// The end of the phone's line (red, green, blue times cover, cover; 0 to 255), so far from the middle of
/// a picture [`SIDE`] wide: the ring on a vehicle, green with its middle lit, or amber and empty when it
/// cannot be scanned yet; or the dot, as wide; a dark rim round each.
fn end_pixel(kind: u32, x: f32, y: f32) -> [f32; 4] {
    let r = x.hypot(y);
    let ring = (9.0 - (r - 48.0).abs()).clamp(0.0, 1.0);
    let (lit, rgb) = match kind {
        AIM_ON => (
            ring.max((18.0 - r).clamp(0.0, 1.0)),
            [70.0f32, 255.0, 110.0],
        ),
        AIM_SOON => (ring, [255.0, 200.0, 30.0]),
        _ => ((49.0 - r).clamp(0.0, 1.0), [255.0, 110.0, 40.0]),
    };
    let rim = ((62.0 - r) / 14.0).clamp(0.0, 1.0) * (14.0 - (r - 48.0).abs()).clamp(0.0, 1.0);
    let [red, green, blue] = rgb.map(|v| v * lit);
    [
        red,
        green,
        blue,
        255.0 * (lit + (1.0 - lit) * rim * 0.45).min(1.0),
    ]
}

/// What else is in the wires' tile (6) and the dots' (5): the beam that fades out, and the phone's marks,
/// each pixel the middle of those that it stands for in the large picture.
fn small_pixel(tile: i32, x: i32, y: i32) -> Option<[u8; 4]> {
    let within = |[l, t, w, h]: [i32; 4]| {
        ((l..l + w).contains(&x) && (t..t + h).contains(&y)).then_some((x - l, y - t))
    };
    if let Some((x, y)) = within(BEAM_FADES).filter(|_| tile == 6) {
        let [_, _, w, h] = BEAM_FADES.map(|v| v as f32);
        let left = 1.0 - x as f32 / (w - 1.0);
        let across = 1.0 - ((2.0 * y as f32 + 1.0 - h) / h).abs();
        let a = 0.55 * left * left * (across * across * (3.0 - 2.0 * across));
        let [r, g, b] = [205.0, 235.0, 255.0].map(|v| (v * a) as u8);
        return Some([r, g, b, (255.0 * a) as u8]);
    }
    let (kind, side, (x, y)) = SMALL
        .iter()
        .filter(|(_, n, _)| *n == tile)
        .find_map(|(k, _, t)| Some((*k, t[2], within(*t)?)))?;
    let n = SIDE as i32 / side;
    let mid = (SIDE as f32 - 1.0) * 0.5;
    let mut sum = [0.0f32; 4];
    for j in 0..n {
        for i in 0..n {
            let p = end_pixel(kind, (x * n + i) as f32 - mid, (y * n + j) as f32 - mid);
            for (s, v) in sum.iter_mut().zip(p) {
                *s += v;
            }
        }
    }
    Some(sum.map(|v| (v / (n * n) as f32) as u8))
}

/// The wires' tile at a pixel (red, green, blue times cover, cover): each wire round, lit along its upper side, with a
/// dark rim; the spark a white star, yellow outwards.
fn wire_pixel(x: i32, y: i32) -> [u8; 4] {
    let within = |[l, t, w, h]: [i32; 4]| {
        let (x, y) = (x - l, y - t);
        ((0..w).contains(&x) && (0..h).contains(&y)).then(|| {
            // (-1 to 1.)
            [(x, w), (y, h)].map(|(v, n)| (2 * v + 1 - n) as f32 / n as f32)
        })
    };
    for (place, colour) in [
        (WIRE_RED, [235.0, 30.0, 25.0]),
        (WIRE_GREEN, [30.0, 200.0, 60.0]),
        (WIRE_BARE, [205.0, 120.0, 60.0]),
        (WIRE_LIT, [255.0, 235.0, 170.0]),
    ] {
        if let Some([_, across]) = within(place) {
            let cover = ((1.0 - across.abs()) * 4.0).min(1.0);
            let light = (1.0 - (across + 0.25).powi(2)).clamp(0.25, 1.0);
            let c = colour.map(|v: f32| (v * light * cover) as u8);
            return [c[0], c[1], c[2], (255.0 * cover) as u8];
        }
    }
    let Some([x, y]) = within(WIRE_SPARK) else {
        return [0; 4];
    };
    let r = x.hypot(y);
    // Eight rays, and a bright middle.
    let rays = (4.0 * y.atan2(x)).cos().abs().powi(6);
    let a = ((1.0 - r) * (0.25 + 0.75 * rays) + (0.45 - r).max(0.0) * 2.0).clamp(0.0, 1.0);
    let c = [255.0, 255.0 - 60.0 * r, 255.0 - 190.0 * r].map(|v| (v * a) as u8);
    [c[0], c[1], c[2], (255.0 * a + 0.5) as u8]
}

/// Puts `data` (4 bytes a pixel, `width` across: a multiple of 64) into an image of the headset's swapchain, and waits until it is there.
///
/// # Safety
/// `image` is an acquired D3D12 swapchain image of the size of `data` in `format`, made on
/// the device of `queue`.
pub(crate) unsafe fn fill(
    queue: &ID3D12CommandQueue,
    image: *mut c_void,
    format: DXGI_FORMAT,
    width: u32,
    data: &[u8],
) -> windows::core::Result<()> {
    let Some(tex) = ID3D12Resource::from_raw_borrowed(&image) else {
        return Ok(());
    };
    let mut device: Option<ID3D12Device> = None;
    queue.GetDevice(&mut device)?;
    let Some(device) = device else { return Ok(()) };
    let row = (width * 4) as usize; // a multiple of 256, as a copy wants its rows
    let height = (data.len() / row) as u32;
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: data.len() as u64,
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
    let mut staging: Option<ID3D12Resource> = None;
    device.CreateCommittedResource(
        &heap,
        D3D12_HEAP_FLAG_NONE,
        &desc,
        D3D12_RESOURCE_STATE_GENERIC_READ,
        None,
        &mut staging,
    )?;
    let Some(staging) = staging else {
        return Ok(());
    };
    let mut at: *mut c_void = std::ptr::null_mut();
    staging.Map(0, None, Some(&mut at))?;
    std::ptr::copy_nonoverlapping(data.as_ptr(), at as *mut u8, data.len());
    staging.Unmap(0, None);

    let allocator: ID3D12CommandAllocator =
        device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
    let list: ID3D12GraphicsCommandList =
        device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
    let borrowed = |r: &ID3D12Resource| {
        ManuallyDrop::new(std::mem::transmute_copy::<
            ID3D12Resource,
            Option<ID3D12Resource>,
        >(r))
    };
    let to = D3D12_TEXTURE_COPY_LOCATION {
        pResource: borrowed(tex),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: 0,
        },
    };
    let from = D3D12_TEXTURE_COPY_LOCATION {
        pResource: borrowed(&staging),
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: width,
                    Height: height,
                    Depth: 1,
                    RowPitch: row as u32,
                },
            },
        },
    };
    // The runtime hands its images over (and wants them back) as render targets.
    list.ResourceBarrier(&[crate::capture::transition(
        tex,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
        D3D12_RESOURCE_STATE_COPY_DEST,
    )]);
    list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
    list.ResourceBarrier(&[crate::capture::transition(
        tex,
        D3D12_RESOURCE_STATE_COPY_DEST,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
    )]);
    list.Close()?;
    let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
    let event = CreateEventW(None, false, false, None)?;
    queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>()?)]);
    let done = queue
        .Signal(&fence, 1)
        .and_then(|()| fence.SetEventOnCompletion(1, event));
    if done.is_err() || WaitForSingleObject(event, 2_000) != WAIT_OBJECT_0 {
        // The card may still read these: left alone for good.
        std::mem::forget((staging, allocator, list));
    }
    let _ = CloseHandle(event);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_gets_the_marks_of_its_own_pose() {
        let mut m = Marks::default();
        let set = |pose: u32, x: f32| Set {
            pose,
            n: 1,
            marks: [Mark {
                at: [x, 0.0, 0.0],
                radius: 0.03,
                kind: 0,
            }; MOST],
        };
        for k in 1..=60u32 {
            m.keep(set(2 * k, k as f32));
        }
        let x = |m: &Marks, pose| m.of(pose).next().map(|k| k.at[0]);
        assert_eq!(x(&m, 100), Some(50.0));
        assert_eq!(x(&m, 101), Some(50.0));
        assert_eq!(x(&m, 130), Some(60.0));
        assert_eq!(x(&m, 200), None);
        assert_eq!(x(&m, 40), None);
        m.keep(Set::default());
        assert_eq!(x(&m, 120), None);
        m.keep(set(122, f32::NAN));
        assert_eq!(x(&m, 122), None);
    }

    #[test]
    fn a_mark_faces_the_head() {
        for at in [[0.0, 0.0, -1.0], [0.3, -0.4, -0.3], [-1.0, 0.5, 0.2]] {
            let head = [0.0, 0.0, 0.0];
            let z = crate::math::rotate(facing(at, head), [0.0, 0.0, 1.0]);
            let n = (at[0] * at[0] + at[1] * at[1] + at[2] * at[2]).sqrt();
            for k in 0..3 {
                assert!((z[k] + at[k] / n).abs() < 1e-4, "{at:?} {z:?}");
            }
        }
    }

    #[test]
    fn a_scope_is_shown_only_with_its_own_narrow_picture() {
        let mut m = Marks::default();
        let ring = Mark {
            at: [0.0; 3],
            radius: 0.03,
            kind: 0,
        };
        let scope = Mark {
            at: [0.0, 0.0, -1.0],
            radius: 0.34,
            kind: SCOPE,
        };
        m.keep(Set {
            pose: 10,
            n: 2,
            marks: [scope, ring, ring, ring, ring, ring],
        });
        m.keep(Set {
            pose: 12,
            n: 1,
            marks: [ring; MOST],
        });
        assert_eq!(m.scope(10, 9.7), Some(scope));
        assert_eq!(m.scope(10, 100.0), None);
        assert_eq!(m.scope(12, 9.7), None);
        let zoomed = |z: u32| {
            scope_part(
                &Mark {
                    kind: SCOPE | z << 8,
                    ..scope
                },
                11.5,
            )
        };
        assert_eq!(zoomed(0), 1.0);
        assert_eq!(zoomed(200), 1.0);
        assert!((zoomed(400) - 0.844).abs() < 0.01 && (zoomed(1000) - 0.338).abs() < 0.01);
    }

    const HEAD: ([f32; 4], [f32; 3]) = ([0.0, 0.0, 0.0, 1.0], [0.1, 1.6, -0.2]);

    fn aim() -> [Mark; 2] {
        let mark = |at, radius, kind| Mark { at, radius, kind };
        [
            mark([0.3, 1.3, -0.6], 0.005, BEAM),
            mark([0.9, 1.0, -5.0], 0.05, AIM_ON),
        ]
    }

    /// Each eye sees the end of the line where its own picture shows the thing: the picture of an eye
    /// is the game's with the thing moved as if seen from a part of the eye's distance to the side.
    #[test]
    fn the_end_of_the_line_is_seen_on_the_thing_by_each_eye() {
        for (strength, side) in [(1.0, 0.0), (0.2, 0.0), (0.2, 1.0), (0.4, -1.0), (1.5, 0.3)] {
            let ipd = 0.064;
            let d = Depth {
                ipd,
                strength,
                side,
                held: None,
            };
            let end = *aim_quads(&aim(), HEAD, d).last().unwrap();
            assert_eq!(end.tile, [6 * 128 + 64, 64, 32, 32]);
            for eye in [-1.0f32, 1.0] {
                let way = |p: [f32; 3], from_x: f32| {
                    let v = [p[0] - from_x, p[1] - HEAD.1[1], p[2] - HEAD.1[2]];
                    [v[0] / -v[2], v[1] / -v[2]]
                };
                let drawn = way(
                    aim()[1].at,
                    HEAD.1[0] + eye * 0.5 * ipd * strength * (1.0 - side * eye),
                );
                let seen = way(end.p, HEAD.1[0] + eye * 0.5 * ipd);
                for k in 0..2 {
                    assert!((drawn[k] - seen[k]).abs() < 1e-4, "{strength} {side} {eye}");
                }
            }
        }
        // One picture for both eyes: far away, and as large to the eye.
        let d = Depth {
            ipd: 0.064,
            strength: 0.0,
            side: 0.0,
            held: None,
        };
        let end = *aim_quads(&aim(), HEAD, d).last().unwrap();
        assert!(end.p[2] < -150.0);
        let wide = |size: f32, p: [f32; 3]| size / -(p[2] - HEAD.1[2]);
        assert!((wide(end.size[0], end.p) - wide(0.1 / 0.75, aim()[1].at)).abs() < 1e-4);
    }

    #[test]
    fn the_beam_goes_from_the_hand_to_the_end_and_faces_the_eyes() {
        let d = Depth {
            ipd: 0.064,
            strength: 1.0,
            side: 0.0,
            held: None,
        };
        let q = aim_quads(&aim(), HEAD, d);
        assert_eq!((q.len(), q[0].tile), (2, tile(BEAM)));
        let axis = |v| crate::math::rotate(q[0].q, v);
        let half = axis([0.5 * q[0].size[0], 0.0, 0.0]);
        for (end, k) in aim().iter().zip([-1.0f32, 1.0]) {
            for i in 0..3 {
                assert!((q[0].p[i] + k * half[i] - end.at[i]).abs() < 1e-4);
            }
        }
        // Its face is to the eyes as far as its line lets it: nothing of the way to them is across it.
        let (up, face) = (axis([0.0, 1.0, 0.0]), axis([0.0, 0.0, 1.0]));
        let way: [f32; 3] = std::array::from_fn(|i| HEAD.1[i] - q[0].p[i]);
        let dot = |a: [f32; 3]| (0..3).map(|i| a[i] * way[i]).sum::<f32>();
        assert!(dot(up).abs() < 1e-3 && dot(face) > 0.0);
        // Straight at the eyes there is no beam, and without an end nothing.
        let mut at = aim();
        at[0].at = [0.1, 1.6, -0.7];
        at[1].at = [0.1, 1.6, -5.0];
        assert_eq!(aim_quads(&at, HEAD, d).len(), 1);
        assert!(aim_quads(&aim()[..1], HEAD, d).is_empty());
    }

    #[test]
    fn the_mark_lies_on_the_surface_as_far_as_it_can_be_seen() {
        let d = Depth {
            ipd: 0.064,
            strength: 0.4,
            side: 1.0,
            held: None,
        };
        let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
        let looks = |at: [f32; 3], face: [f32; 3]| {
            let mark = |at, radius, kind| Mark { at, radius, kind };
            let all = [mark(at, 0.15, AIM_ON), mark(face, 0.15, FACE)];
            assert!(all.iter().all(sized) && all.iter().all(|m| !is_ring(m)));
            let q = *aim_quads(&all, HEAD, d).last().unwrap();
            let l = q.q.iter().map(|v| v * v).sum::<f32>();
            assert!((l - 1.0).abs() < 1e-3);
            let z = crate::math::rotate(q.q, [0.0, 0.0, 1.0]);
            let eye = [HEAD.1[0] + 0.032, HEAD.1[1], HEAD.1[2]];
            let way: [f32; 3] = std::array::from_fn(|k| eye[k] - q.p[k]);
            (z, dot(z, way) / dot(way, way).sqrt())
        };
        // A wall before the player, one seen aslant, and the ground at the feet: flat on it.
        let s = 0.5f32.sqrt();
        for (at, face) in [
            ([0.1, 1.5, -8.0], [0.0, 0.0, 1.0]),
            ([0.1, 1.5, -8.0], [s, 0.0, s]),
            ([0.1, 0.0, -1.2], [0.0, 1.0, 0.0]),
        ] {
            let (z, _) = looks(at, face);
            assert!(dot(z, face) > 0.9999, "{face:?} {z:?}");
        }
        // The ground far away, and a side that looks away: turned to the eyes until it is seen, and
        // still leaning the way the surface does.
        for face in [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, s, -s]] {
            let (z, seen) = looks([0.1, 0.0, -25.0], face);
            assert!((seen - LEAST_FACE).abs() < 1e-3, "{face:?} {seen}");
            assert!(dot(z, face) > 0.0);
        }
        // Straight away from the eyes there is no such way: it faces them.
        assert!(looks([0.1, 1.6, -9.0], [0.0, 0.0, -1.0]).1 > 0.999);
        // What is no way at all is not taken.
        let odd = |at| Mark {
            at,
            radius: 0.15,
            kind: FACE,
        };
        assert!(!sized(&odd([0.0; 3])) && !sized(&odd([0.0, 9.0, 0.0])));
    }

    #[test]
    fn a_line_that_meets_nothing_fades_out_without_a_mark() {
        let d = Depth {
            ipd: 0.064,
            strength: 0.4,
            side: 0.0,
            held: None,
        };
        let [b, mut end] = aim();
        (end.radius, end.kind) = (0.006, AIM);
        // (It is still told: the app's own aimer stays hidden.)
        assert!(sized(&end));
        let q = aim_quads(&[b, end], HEAD, d);
        assert_eq!((q.len(), q[0].tile), (1, [768, 48, 128, 16]));
    }

    #[test]
    fn the_phones_marks_have_small_pictures_for_far_away() {
        let p = pixels(false);
        let px = |x: i32, y: i32| {
            let i = ((y * (TILES * SIDE) as i32 + x) * 4) as usize;
            [p[i], p[i + 1], p[i + 2], p[i + 3]]
        };
        // 30 cm at 3, 15 and 35 m: its quad is 40 cm.
        for (kind, away, side) in [(AIM_ON, 3.0, 128), (AIM_ON, 15.0, 32), (AIM_ON, 35.0, 16)]
            .into_iter()
            .chain([(AIM, 1.0, 128), (AIM, 10.0, 32), (AIM, 30.0, 16)])
            .chain([
                (AIM_SOON, 3.0, 128),
                (AIM_SOON, 15.0, 32),
                (AIM_SOON, 35.0, 16),
            ])
        {
            let wide = if kind == AIM { 0.25 } else { 0.4 };
            let [x, y, w, h] = end_tile(kind, wide / away);
            assert_eq!((w, h), (side, side), "{kind} {away}");
            let mid = px(x + w / 2, y + h / 2);
            if kind == AIM {
                assert!(mid[0] > 240 && mid[1] < 130 && mid[3] > 250, "{mid:?}");
            } else if kind == AIM_SOON {
                // Amber, and empty in the middle: told from the green one by its shape too.
                let ring = px(x + w / 8, y + h / 2);
                assert!(mid[3] < 90, "{side} {mid:?}");
                assert!(ring[0] > 150 && (90..220).contains(&ring[1]) && ring[2] < 80);
            } else {
                // The ring: clear between it and its middle, green on it.
                let (gap, ring) = (px(x + w * 11 / 16, y + h / 2), px(x + w / 8, y + h / 2));
                assert!(gap[3] < 90, "{side} {gap:?}");
                assert!(ring[1] > 150 && ring[0] < 80, "{side} {ring:?}");
            }
            for (cx, cy) in [(x, y), (x + w - 1, y), (x, y + h - 1)] {
                assert_eq!(px(cx, cy)[3], 0);
            }
        }
        // The fading beam: seen at the hand, hardly half way, and gone at its end.
        let beam = |x: i32| px(768 + x, 56)[3];
        assert!(beam(0) > 120 && beam(64) < 45 && beam(64) > 10 && beam(127) == 0);
    }

    #[test]
    fn a_hand_that_is_not_drawn_has_a_ring_as_deep_as_the_wires() {
        let d = Depth {
            ipd: 0.064,
            strength: 0.5,
            side: 0.0,
            held: None,
        };
        let hand = Mark {
            at: [0.1, 1.2, -0.4],
            radius: 0.03,
            kind: HAND,
        };
        assert!(sized(&hand) && !is_ring(&hand));
        let q = aim_quads(&[hand], HEAD, d);
        assert!(q.len() == 1 && q[0].tile == tile(1));
        for i in 0..3 {
            let to = HEAD.1[i] + (hand.at[i] - HEAD.1[i]) * 2.0;
            assert!((q[0].p[i] - to).abs() < 1e-4);
        }
        assert!((q[0].size[0] - 0.16).abs() < 1e-5);
    }

    /// A view for the pieces: its near plane, its tangents, its shift.
    const VIEW: (f32, (f32, f32), [f32; 2]) = (0.05, (1.7, 1.2), [0.05, -0.2]);
    const HEAD_STILL: ([f32; 4], [f32; 3]) = ([0.0, 0.0, 0.0, 1.0], [0.0; 3]);

    /// Whether the place `p` (right, up, ahead) is in the part `at` of a picture 2880 x 1800, for both eyes; what is
    /// outside the picture is not drawn.
    fn holds(at: [i32; 4], p: [f32; 3], moved: f32) -> bool {
        let (_, tan, shift) = VIEW;
        [-moved, moved].iter().all(|eye| {
            let u = (0.5 + 0.5 * (p[0] / p[2] / tan.0 - shift[0]) + eye) * 2880.0;
            let v = (0.5 - 0.5 * (p[1] / p[2] / tan.1 - shift[1])) * 1800.0;
            let [left, top, wide, high] = at.map(|v| v as f32);
            !(0.0..2880.0).contains(&u)
                || !(0.0..1800.0).contains(&v)
                || ((left..=left + wide).contains(&u) && (top..=top + high).contains(&v))
        })
    }

    /// Every point of a ring, and of the soft rim round it, is in the part that is drawn, for a turned head too, with a
    /// view that is shifted and for an eye whose picture moves.
    #[test]
    fn a_ring_is_within_the_part_of_the_eye_it_is_drawn_in() {
        let (s, c) = 0.3f32.sin_cos();
        let head = ([0.0, s, 0.0, c], [0.1, 1.6, -0.2]);
        let (size, moved) = ((2880, 1800), 0.008);
        for from in [[0.0, 0.0, 0.5], [0.4, -0.5, 0.6], [-0.9, 0.3, 0.7]] {
            let [x, y, z] = from;
            let off = crate::math::rotate(head.0, [x, y, -z]);
            let mark = |radius, kind| Mark {
                at: std::array::from_fn(|k| head.1[k] + off[k]),
                radius,
                kind,
            };
            let marks = [mark(0.04, AIM), mark(0.04, 0), mark(0.2, 1 | 40 << 8)];
            let all = Pieces::of(marks.into_iter(), head, 1.1, VIEW);
            let [Some(near), Some(there), None, ..] = all.pieces else {
                panic!("{all:?}");
            };
            assert!((0..3).all(|k| (near.at[k] - from[k]).abs() < 1e-5) && near.at == near.to);
            assert!((near.size - 0.044).abs() < 1e-6 && near.look == LOOK_GOAL && near.fade == 1.0);
            assert!(near.cover == RING_COVER && there.look == LOOK_THERE && there.size == 0.2);
            assert!((there.fade - 0.4).abs() < 1e-6);
            assert!((there.cover.by - RING_COVER.by - 0.15).abs() < 1e-6);
            for ring in [near, there] {
                let part = ring.part(&all, size, moved).unwrap();
                let [left, top, wide, high] = part;
                assert!(left >= 0 && top >= 0 && left + wide <= 2880 && top + high <= 1800);
                let q = facing([x, y, -z], [0.0; 3]);
                for n in 0..32 {
                    let (s, c) = (n as f32 * std::f32::consts::TAU / 32.0).sin_cos();
                    let r = ring.size / 0.75;
                    let p = crate::math::rotate(q, [r * c, r * s, 0.0]);
                    let p = [x + p[0], y + p[1], z - p[2]];
                    assert!(holds(part, p, moved), "{ring:?} {p:?} {part:?}");
                }
            }
            // Beside the view: nothing of it.
            let at = [5.0, 0.0, 0.5];
            let aside = Piece { at, to: at, ..near };
            assert_eq!(aside.part(&all, size, moved), None);
            // At the eyes it may be anywhere in the picture.
            let at = [0.0, 0.0, 0.06];
            let close = Piece {
                at,
                to: at,
                ..there
            };
            assert_eq!(close.part(&all, size, moved), Some([0, 0, 2880, 1800]));
            // Behind the head, or no number: there is none.
            for at in [[0.0, 0.0, -0.5], [0.0, f32::NAN, 0.5]] {
                assert_eq!(Piece { at, to: at, ..near }.ahead(), None);
            }
        }
    }

    /// A hotwire as the mod gives it: three pieces a wire that hang together, the spark over them, and only the end
    /// that a hand has stays in sight behind it. What is behind the head is left out.
    #[test]
    fn the_wires_are_pieces_in_the_picture() {
        let mark = |at, kind| Mark {
            at,
            radius: 0.003,
            kind,
        };
        let meet = [0.1, -0.3, -0.45];
        let w = [
            mark([-0.05, -0.2, -0.7], WIRE | 1 << 8),
            mark(meet, WIRE | 1 << 8 | 1 << 9 | WIRE_HELD),
            mark([0.05, -0.2, -0.7], WIRE),
            mark(meet, WIRE | 20 << 16),
            Mark {
                radius: 0.03,
                ..mark([0.2, -0.3, -0.4], HAND)
            },
        ];
        assert!(w.iter().all(|m| sized(m) && in_picture(m)));
        let all = Pieces::of(w.into_iter(), HEAD_STILL, 1.1, VIEW);
        let p: Vec<Piece> = all.pieces.iter().flatten().copied().collect();
        let looks: Vec<u32> = p.iter().map(|p| p.look).collect();
        assert_eq!(
            looks,
            [
                LOOK_THERE, LOOK_GREEN, LOOK_GREEN, LOOK_LIT, LOOK_RED, LOOK_RED, LOOK_BARE,
                LOOK_SPARK
            ]
        );
        assert!(p[0].size == 0.03 && (p[7].size - 0.02).abs() < 1e-6);
        assert!(p.iter().all(|p| p.fade == 1.0));
        for w in [&p[1..4], &p[4..7]] {
            assert!(w[0].to == w[1].at && w[1].to == w[2].at);
            assert!((0..3).all(|k| (w[2].to[k] - [0.1, -0.3, 0.45][k]).abs() < 1e-6));
            assert!(w[0].cover.least == 0.0 && w[1].cover.least == 0.0);
        }
        assert!(p[3].cover.least == HELD_LEAST && p[6].cover.least == 0.0);
        // (That spark is on the end that no hand has.)
        assert_eq!(p[7].cover, SPARK_COVER);
        for p in &p[1..7] {
            let part = p.part(&all, (2880, 1800), 0.008).unwrap();
            for n in 0..=16 {
                let at = |k: usize| p.at[k] + (p.to[k] - p.at[k]) * n as f32 / 16.0;
                assert!(holds(part, [at(0), at(1), at(2)], 0.008), "{p:?} {part:?}");
            }
        }
        // From before the eyes to behind them: what is ahead, and in the part it is drawn in.
        let through = Piece {
            at: [0.1, -0.2, 0.5],
            to: [0.1, -0.2, -0.5],
            ..p[1]
        };
        let cut = through.ahead().unwrap();
        assert!(cut.at == through.at && (cut.to[2] - NEAREST_M).abs() < 1e-6);
        assert!(cut.part(&all, (2880, 1800), 0.008).is_some());
        // One end alone is no wire, and the phone's line and the dot are never in the picture.
        let one = Pieces::of(w[..1].iter().copied(), HEAD_STILL, 1.0, VIEW);
        assert!(one.pieces.iter().all(Option::is_none));
        assert!([AIM, AIM_ON, AIM_SOON, BEAM, DOT, FACE, SCOPE]
            .iter()
            .all(|kind| !in_picture(&mark(meet, *kind))));
    }

    /// As a layer a ring that goes keeps its quad and its place, with nothing in it; and as it is over its last pictures
    /// are told, once.
    #[test]
    fn a_ring_goes_where_it_is() {
        let d = Depth {
            ipd: 0.064,
            strength: 1.0,
            side: 0.0,
            held: None,
        };
        let mark = |kind| Mark {
            at: [0.1, -0.2, -0.8],
            radius: 0.04,
            kind,
        };
        let quad = |kind| ring_quads(&[mark(kind)], HEAD_STILL, d, 1.1)[0];
        let (all, most, least) = (quad(0), quad(80 << 8), quad(30 << 8));
        assert_eq!(most, all);
        assert_eq!(least, Quad { tile: CLEAR, ..all });
        assert_eq!(quad(1 | 80 << 8), quad(1));
        let p = pixels(false);
        let [x, y, w, h] = CLEAR.map(|v| v as usize);
        for y in y..y + h {
            let row = (y * (TILES * SIDE) as usize + x) * 4;
            assert!(p[row..row + w * 4].iter().all(|v| *v == 0));
        }

        let (mut ends, mut lines) = (Ends::default(), 0);
        assert!(ends.step(None).is_none());
        for n in 0..6 {
            let told = Told::of(&mark(n << 8), HEAD_STILL, d, false, n);
            assert!(ends.step(Some(told)).is_none() && ends.step(Some(told)).is_none());
        }
        let last = ends.step(None).unwrap().map(|t| t.unwrap().age);
        assert_eq!(last, [2, 3, 4, 5]);
        assert!(ends.step(None).is_none());
        for _ in 0..2 * END_LINES {
            ends.step(Some(Told::of(&mark(0), HEAD_STILL, d, true, 0)));
            lines += u32::from(ends.step(None).is_some());
        }
        assert_eq!(lines, END_LINES - 1);
    }

    /// Run 70: a car's handle was taken where it is, and its ring hung before the face.
    #[test]
    fn a_ring_is_as_deep_as_the_thing_it_is_at() {
        let mut d = Depth {
            ipd: 0.063,
            strength: 0.4,
            side: 1.0,
            held: Some(Held {
                most: 0.004,
                knee: 1.0,
                th: 1.2,
            }),
        };
        let at = |kind| Mark {
            at: [0.2, 1.1, -0.6],
            radius: 0.03,
            kind,
        };
        let marks = [at(0), at(1), at(AIM)];
        let q = ring_quads(&marks, HEAD, d, 1.1);
        // (A hand that is not drawn is at its place in the picture: the test above.)
        let hand = aim_quads(&[at(HAND)], HEAD, d)[0];
        assert!(q.len() == 2 && q[1].p == hand.p && q[1].size == hand.size);
        assert!((q[0].size[0] / q[1].size[0] - 1.1).abs() < 1e-4);
        // The same way from the eye, and as large there, but further off.
        assert!(HEAD.1[2] - q[1].p[2] > 2.4 * (HEAD.1[2] - at(1).at[2]));
        // With all of the eyes' distance and nothing held back it is where the thing is.
        (d.strength, d.side, d.held) = (1.0, 0.0, None);
        let real = ring_quads(&marks[1..2], HEAD, d, 1.1)[0];
        assert!((0..3).all(|k| (real.p[k] - at(1).at[k]).abs() < 1e-5));
        assert!((real.size[0] - 0.08).abs() < 1e-5);
    }

    /// The settings of run 66: 0.8 of the eyes' distance (`stereo_far_depth`), no more than 0.004 of the picture's width,
    /// softly all the way. Each eye sees the wires and the hands at them where its picture shows things that near.
    #[test]
    fn the_wires_are_as_deep_as_the_hands_and_the_wheel_in_the_picture() {
        let (ipd, strength, th) = (0.063, 0.8, 1.2);
        for side in [0.0f32, 1.0] {
            let held = Held {
                most: 0.004,
                knee: 1.0,
                th,
            };
            let d = Depth {
                ipd,
                strength,
                side,
                held: Some(held),
            };
            // As they hung there: 0.35 m ahead and 0.45 m down; and a hand nearer than that.
            for at in [[0.1, 1.15, -0.55], [0.3, 1.3, -0.45]] {
                let hand = Mark {
                    at,
                    radius: 0.03,
                    kind: HAND,
                };
                let q = aim_quads(&[hand], HEAD, d)[0];
                let z = HEAD.1[2] - at[2];
                for eye in [-1.0f32, 1.0] {
                    let from = HEAD.1[0] + eye * 0.5 * ipd;
                    let seen = (q.p[0] - from) / (HEAD.1[2] - q.p[2]);
                    // (A part of the picture's width is twice that of its half, and a tangent.)
                    let x = ipd * strength / (4.0 * z * th);
                    let moved = held.capped(x) * 2.0 * th * (1.0 - side * eye);
                    let drawn = (at[0] - HEAD.1[0]) / z - eye * moved;
                    assert!((seen - drawn).abs() < 1e-4, "{side} {eye} {seen} {drawn}");
                }
                // Some metres away, and as large to the eye as the hand.
                let far = HEAD.1[2] - q.p[2];
                assert!((2.0..6.0).contains(&far), "{far}");
                assert!((q.size[0] / far - 0.08 / z).abs() < 1e-4);
            }
            // What is far away is held back by nothing worth it, and no number is no harm.
            assert!((d.times(100.0) - 1.25).abs() < 0.02);
            let none = Held { most: 0.0, ..held };
            let d = Depth {
                held: Some(none),
                ..d
            };
            assert_eq!(d.times(0.5), 1.25);
        }
    }

    #[test]
    fn two_wires_go_to_the_hands_and_a_spark_is_where_they_meet() {
        let d = Depth {
            ipd: 0.064,
            strength: 1.0,
            side: 0.0,
            held: None,
        };
        let mark = |at, kind| Mark {
            at,
            radius: 0.003,
            kind,
        };
        let meet = [0.1, 1.3, -0.55];
        let mut w = [
            mark([0.04, 1.1, -0.75], WIRE | 1 << 8),
            mark(meet, WIRE | 1 << 8),
            mark([0.16, 1.1, -0.75], WIRE),
            mark(meet, WIRE | 20 << 16),
        ];
        assert!(w.iter().all(sized) && w.iter().all(|m| !is_ring(m)));
        let q = aim_quads(&w, HEAD, d);
        // Each in three pieces that hang together, the last one bare.
        assert_eq!(q.len(), 7);
        assert_eq!(
            [q[0].tile, q[1].tile, q[2].tile, q[3].tile],
            [
                [768, 32, 128, 16],
                [768, 32, 128, 16],
                [832, 112, 64, 16],
                [768, 8, 128, 16]
            ]
        );
        let lines: Vec<[f32; 3]> = w
            .chunks(2)
            .flat_map(|w| {
                let [a, low, bare, b] = wire_line(w[0].at, w[1].at);
                assert!(low[1] < (a[1] + b[1]) * 0.5);
                [a, low, low, bare, bare, b]
            })
            .collect();
        for (q, ends) in q.iter().zip(lines.chunks(2)) {
            let half = crate::math::rotate(q.q, [0.5 * q.size[0], 0.0, 0.0]);
            for (end, k) in ends.iter().zip([-1.0f32, 1.0]) {
                for i in 0..3 {
                    assert!((q.p[i] + k * half[i] - end[i]).abs() < 1e-4);
                }
            }
            assert!((q.size[1] - 0.006).abs() < 1e-6);
        }
        assert!((q[6].size[0] - 0.04).abs() < 1e-6 && q[6].tile == [768, 64, 64, 64]);
        // Apart there is no spark; and one end alone is no wire.
        w[3].kind = WIRE | 1 << 9;
        let q = aim_quads(&w, HEAD, d);
        assert!(q.len() == 6 && q[3].tile[1] == 8 && q[5].tile == [864, 96, 32, 16]);
        assert_eq!(aim_quads(&w[..3], HEAD, d).len(), 3);
        // Stretched it is straight.
        let [a, low, ..] = wire_line([0.0; 3], [0.0, 0.0, -WIRE_M]);
        assert!(low[1] == a[1]);
        // Each picture's edge is clear, and the middles are what they are called.
        let p = pixels(false);
        let at = |x: usize, y: usize| {
            let i = (y * (TILES * SIDE) as usize + 768 + x) * 4;
            [p[i], p[i + 1], p[i + 2], p[i + 3]]
        };
        assert!(at(64, 16)[0] > 200 && at(64, 16)[1] < 40);
        assert!(at(64, 40)[1] > 150 && at(64, 40)[0] < 40);
        assert!(at(32, 96)[0] > 240 && at(0, 64)[3] == 0);
        assert!(at(64, 0)[3] == 0 && at(64, 28)[3] == 0);
        assert!(at(96, 120)[0] > 150 && at(112, 104)[2] > at(96, 120)[2]);
    }

    /// A shot straight ahead and one 20 degrees to the side, near and far, with the interface on its
    /// panel as a player has it: each eye sees the dot where its own picture shows the thing, and the
    /// eye with the game's own picture (`clean_eye`) exactly where the shot goes. The dot in the
    /// interface was 9 and 17 degrees from there.
    #[test]
    fn the_dot_is_where_the_shot_lands_with_the_interface_on_its_panel() {
        let head = ([0.0, 0.0, 0.0, 1.0], [0.1, 1.6, -0.2]);
        let (ipd, strength, side) = (0.064, 0.2, 1.0);
        let between = |a: [f32; 3], b: [f32; 3]| {
            let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f32>();
            (dot(a, b) / (dot(a, a) * dot(b, b)).sqrt())
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees()
        };
        let from = |p: [f32; 3], e: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| p[k] - e[k]) };
        for (deg, was) in [(0.0f32, 9.1), (20.0, 16.7)] {
            let (s, c) = deg.to_radians().sin_cos();
            for away in [3.0, 40.0] {
                let way = [s * away, 0.0, -c * away];
                let dot = Mark {
                    at: std::array::from_fn(|k| head.1[k] + way[k]),
                    radius: 0.0034,
                    kind: DOT | 100 << 8,
                };
                let d = Depth {
                    ipd,
                    strength,
                    side,
                    held: None,
                };
                let q = aim_quads(&[dot], head, d);
                assert_eq!((q.len(), q[0].tile), (1, tile(dot.kind)));
                for eye in [-1.0f32, 1.0] {
                    let at = [head.1[0] + eye * 0.5 * ipd, head.1[1], head.1[2]];
                    let moved = eye * 0.5 * ipd * strength * (1.0 - side * eye);
                    let drawn = [way[0] - moved, way[1], way[2]];
                    let seen = from(q[0].p, at);
                    assert!(between(seen, drawn) < 0.05, "{deg} {away} {eye}");
                    if eye == side {
                        assert!(between(seen, way) < 0.05);
                    }
                }
                // As large to the eye at any distance: 0.39 degrees.
                let l = from(q[0].p, head.1)
                    .iter()
                    .map(|v| v * v)
                    .sum::<f32>()
                    .sqrt();
                assert!((q[0].size[0] / l - 0.0068).abs() < 1e-4);
            }
            // The old one: on the interface's 16:9 picture of a view 91.3 degrees high, on the panel.
            let (th, _) = crate::math::fov_tangents(91.3, 16.0 / 9.0, false, 1.0);
            let x = 0.5 + 0.5 * deg.to_radians().tan() / th;
            let panel = crate::math::panel_pose(head.1, (0.0, 0.0), 1.5, -0.24);
            let (at, _) = crate::math::piece(panel, [1.54, 1.54 * 9.0 / 16.0], [x, 0.5, x, 0.5]);
            let off = between(from(at.p, head.1), [s, 0.0, -c]);
            assert!((off - was).abs() < 0.1, "{off}");
        }
    }

    #[test]
    fn the_dot_has_a_picture_of_its_own_for_each_step() {
        let p = pixels(false);
        let px = |x: i32, y: i32| {
            let i = ((y * (TILES * SIDE) as i32 + x) * 4) as usize;
            [p[i], p[i + 1], p[i + 2], p[i + 3]]
        };
        let mut had = Vec::new();
        for pct in (20..=100).step_by(5) {
            let [x, y, w, h] = tile(DOT | pct << 8);
            assert!(!had.contains(&(x, y)));
            had.push((x, y));
            assert!(x + w <= (TILES * SIDE) as i32 && y + h <= SIDE as i32);
            let mid = px(x + w / 2, y + h / 2);
            let solid = pct as f32 * 2.55;
            assert!((f32::from(mid[3]) - solid).abs() < 1.5, "{pct} {mid:?}");
            assert!(mid[0].abs_diff(mid[3]) < 2 && mid[1] < 31);
            // Dark round it, and nothing at its corners.
            let rim = px(x + 2, y + h / 2);
            assert!(rim[0] == 0 && rim[3] > 30, "{rim:?}");
            for (cx, cy) in [(x, y), (x + w - 1, y), (x, y + h - 1)] {
                assert_eq!(px(cx, cy)[3], 0);
            }
        }
        // It makes no hole in the interface, and only a dot's size is a dot's.
        let dot = |radius| Mark {
            at: [0.0, 0.0, -3.0],
            radius,
            kind: DOT | 100 << 8,
        };
        let mut m = Marks::default();
        m.keep(Set {
            pose: 5,
            n: 2,
            marks: [
                dot(0.0034),
                dot(0.3),
                dot(0.0),
                dot(0.0),
                dot(0.0),
                dot(0.0),
            ],
        });
        assert!(!m.aims() && m.of(5).count() == 1 && !is_ring(&dot(0.0034)));
    }

    #[test]
    fn a_turn_of_any_axes_gives_them_back() {
        let n = 0.5f32.sqrt();
        for q in [
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [n, 0.0, 0.0, n],
            [0.5, -0.5, 0.5, -0.5],
            [0.1, 0.7, -0.1, 0.7],
        ] {
            let l = q.iter().map(|v: &f32| v * v).sum::<f32>().sqrt();
            let q = q.map(|v| v / l);
            let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let [x, y, z] = axes.map(|a| crate::math::rotate(q, a));
            let back = turn_of(x, y, z);
            for (a, to) in axes.iter().zip([x, y, z]) {
                let got = crate::math::rotate(back, *a);
                assert!((0..3).all(|k| (got[k] - to[k]).abs() < 1e-4), "{q:?}");
            }
        }
    }

    #[test]
    fn the_phone_aims_while_its_end_is_told() {
        let mut m = Marks::default();
        let [b, e] = aim();
        let set = |n, marks| Set {
            pose: 9 + n as u32,
            n,
            marks,
        };
        assert!(!m.aims());
        m.keep(set(2, [b, e, e, e, e, e]));
        assert!(m.aims() && m.of(11).all(|k| !is_ring(&k)));
        let soon = Mark {
            kind: AIM_SOON,
            ..e
        };
        m.keep(set(3, [b, soon, e, e, e, e]));
        assert!(m.aims() && sized(&soon) && !is_ring(&soon));
        m.keep(set(0, [e; MOST]));
        assert!(!m.aims());
    }

    #[test]
    fn the_scope_is_open_in_the_middle_and_black_around() {
        let p = frame_pixels(false);
        assert_eq!(p.len(), (FRAME_SIDE * FRAME_SIDE * 4) as usize);
        assert!(p.chunks(4).all(|c| c[0].max(c[1]).max(c[2]) <= c[3]));
        let at = |x: u32, y: u32| {
            let i = ((y * FRAME_SIDE + x) * 4) as usize;
            [p[i], p[i + 3]]
        };
        assert_eq!(at(0, 0), [0, 255]);
        assert_eq!(at(512, 1), [0, 255]);
        assert_eq!(at(600, 650)[1], 0);
        assert!(at(700, 512)[1] > 200);
        assert!(at(512, 512)[0] > 200);
    }

    #[test]
    fn the_rings_are_premultiplied() {
        for bgra in [false, true] {
            let p = pixels(bgra);
            assert_eq!(p.len(), (SIDE * SIDE * 4 * TILES) as usize);
            assert!(p.chunks(4).all(|c| c[0].max(c[1]).max(c[2]) <= c[3]));
            assert_eq!(p[3], 0);
        }
    }
}
