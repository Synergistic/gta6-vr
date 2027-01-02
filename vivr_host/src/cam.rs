//! (0.5.19) The camera each game frame was drawn with, from the mod (`Local\VivrCam1`, "VRC1").
//!
//! vivr 0.9.143 or later writes, for every frame its viewport hook builds, the camera as drawn
//! (after the headset's offset and the eye's swing). The host makes the block; the mod opens it.
//! Layout (vivr `viewport.rs`, `publish_cam`): header 16 bytes (0 magic "VRC1", 4 version, 8 the
//! newest count); then 8 slots of 96 bytes at 16 + (count % 8) * 96: 0 count (written last, 0
//! while the slot is written), 4 eye (0 none, 1 left, 2 right), 8 vertical fov (degrees), 12 near,
//! 16 far, 20 the VRP1 pose seq, 24..88 the frame's matrix (rows right, forward, up, place; world,
//! Z up), 88 (version 2, vivr 0.9.190) the aspect the frame was drawn with when it is not the
//! picture's own (f32, width over height; 0: the picture's), 92 (version 3, vivr 0.9.203) how far off the middle
//! it was drawn (`shift_of`; 0: a mod that does not say). The count is the same as the frame's stamp in VRG1 (`shm::game_frame`).
//!
//! The other eye's picture is made from this camera (PureDark AFW, `afw.rs`).

use std::sync::atomic::{fence, AtomicBool, AtomicUsize, Ordering};

use windows::core::w;
use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, FILE_MAP_ALL_ACCESS, PAGE_READWRITE,
};

pub(crate) const MAGIC: u32 = 0x3143_5256; // "VRC1"
const HEAD: usize = 16;
const SLOT: usize = 96;
const SLOTS: usize = 8;
pub(crate) const SIZE: usize = HEAD + SLOT * SLOTS;

static BLOCK: AtomicUsize = AtomicUsize::new(0);

/// One frame's camera.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cam {
    /// 0 none, 1 left, 2 right.
    pub eye: u32,
    pub fov_deg: f32,
    pub near: f32,
    pub far: f32,
    #[allow(dead_code)]
    pub pose_seq: u32,
    /// Rows right, forward, up, place (world, Z up), as the game keeps them.
    pub m: [f32; 16],
    /// (0.5.51) The aspect (width over height, as tangents) the frame was drawn with when it is
    /// narrower than the picture (`square_view`); 0: the picture's own.
    pub aspect: f32,
    /// (0.5.107) How far off the middle the view is drawn (`lens_view`): the parts of half the picture
    /// that its edges are further right, and further up, than the same to all sides.
    pub shift: [f32; 2],
}

/// The mod can draw views with a shift: it said so with a frame (0: not yet).
static KNOWS_SHIFT: AtomicBool = AtomicBool::new(false);

pub(crate) fn knows_shift() -> bool {
    KNOWS_SHIFT.load(Ordering::Relaxed)
}

/// A shift as the mod writes it (vivr `lens.rs`, `packed`): signed 16-bit parts of 1/32767, to a side in
/// the high half; the lowest bit says that the mod knows of it.
fn shift_of(v: u32) -> [f32; 2] {
    [(v >> 16) as i16, (v & 0xFFFE) as i16].map(|n| f32::from(n) / 32767.0)
}

impl Cam {
    /// The shift of the other eye's view: the same in the mirror.
    pub(crate) fn others_shift(&self) -> [f32; 2] {
        [-self.shift[0], self.shift[1]]
    }

    /// The camera as a view-to-world matrix in the Direct3D right-handed convention the
    /// PureDark plugin takes (rows right, up, back, place; the fourth column 0, 0, 0, 1), as
    /// larp-vr gives it (the game's viewport record, rows right, up, back, position).
    pub(crate) fn view_to_world(&self) -> [f32; 16] {
        let m = &self.m;
        [
            m[0], m[1], m[2], 0.0, //
            m[8], m[9], m[10], 0.0, //
            -m[4], -m[5], -m[6], 0.0, //
            m[12], m[13], m[14], 1.0,
        ]
    }

    /// The matrix is a rotation (rows of length 1 at right angles) and a place.
    pub(crate) fn sane(&self) -> bool {
        let r = |i: usize| [self.m[i * 4], self.m[i * 4 + 1], self.m[i * 4 + 2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (a, b, c) = (r(0), r(1), r(2));
        self.m.iter().all(|v| v.is_finite())
            && (dot(a, a) - 1.0).abs() < 0.02
            && (dot(b, b) - 1.0).abs() < 0.02
            && (dot(c, c) - 1.0).abs() < 0.02
            && dot(a, b).abs() < 0.02
            && dot(a, c).abs() < 0.02
            && dot(b, c).abs() < 0.02
            && self.near > 0.0
            && self.far > self.near
            && self.far.is_finite()
            && (5.0..170.0).contains(&self.fov_deg)
    }
}

/// (0.5.104) Two frames one after the other of a cutscene are of the same shot: the camera did not
/// jump in between. (30 m/s at 20 frames a second are 1.5 m, a fast turn of the head 15 degrees.)
pub(crate) fn same_shot(a: &Cam, b: &Cam) -> bool {
    let dot: f32 = (4..7).map(|k| a.m[k] * b.m[k]).sum();
    let way: f32 = way(&a.m, &b.m).iter().map(|v| v * v).sum();
    dot > 0.95 && way < 2.5 * 2.5
}

/// The game counts places from a point it keeps near the player: when that moves, every place jumps by this much
/// (m) east or north from one picture to the next. Seen in recordings of driving (build 1.0.2.1): 31 m one way
/// where about 1 m the other was driven, five times in 64 m, and the game's motion knows nothing of it.
const PLACES_JUMP_M: f32 = 32.0;

/// The way from the camera `a` to the camera `b` (`Cam::m`), one picture later, in the world's directions.
pub(crate) fn way(a: &[f32; 16], b: &[f32; 16]) -> [f32; 3] {
    std::array::from_fn(|k| {
        let way = b[12 + k] - a[12 + k];
        if k < 2 && (way.abs() - PLACES_JUMP_M).abs() < 5.0 {
            way - PLACES_JUMP_M.copysign(way)
        } else {
            way
        }
    })
}

/// Makes the block (once; a fresh mapping is zero-filled). Returns whether it is there.
pub(crate) fn create() -> bool {
    if BLOCK.load(Ordering::Acquire) != 0 {
        return true;
    }
    // SAFETY: a named page-file mapping of SIZE bytes; the handle is kept for the process's life.
    unsafe {
        let Ok(h) = CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            None,
            PAGE_READWRITE,
            0,
            SIZE as u32,
            w!("Local\\VivrCam1"),
        ) else {
            return false;
        };
        let base = MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, SIZE).Value as usize;
        if base == 0 {
            return false;
        }
        std::ptr::write_volatile((base + 4) as *mut u32, 3);
        fence(Ordering::SeqCst);
        std::ptr::write_volatile(base as *mut u32, MAGIC);
        BLOCK.store(base, Ordering::Release);
    }
    true
}

/// The block is there.
pub(crate) fn ready() -> bool {
    BLOCK.load(Ordering::Acquire) != 0
}

/// The camera of the frame with stamp `count`, if the mod wrote it and it is still in the ring.
pub(crate) fn lookup(count: u32) -> Option<Cam> {
    let base = BLOCK.load(Ordering::Acquire);
    if base == 0 || count == 0 {
        return None;
    }
    let slot = base + HEAD + (count as usize % SLOTS) * SLOT;
    let rd = |off: usize| unsafe { std::ptr::read_volatile((slot + off) as *const u32) };
    // SAFETY: our own mapping of SIZE bytes; the slot is inside it.
    for _ in 0..3 {
        if rd(0) != count {
            return None;
        }
        fence(Ordering::Acquire);
        let mut m = [0f32; 16];
        for (k, v) in m.iter_mut().enumerate() {
            *v = f32::from_bits(rd(24 + k * 4));
        }
        // (0.5.122) The last of each row is not the camera's: the game leaves there what was in its memory, in
        // some runs something that is no number (0xFFE1FFDF after the place), and `sane` then refused
        // every camera of the run.
        (m[3], m[7], m[11], m[15]) = (0.0, 0.0, 0.0, 1.0);
        let cam = Cam {
            eye: rd(4),
            fov_deg: f32::from_bits(rd(8)),
            near: f32::from_bits(rd(12)),
            far: f32::from_bits(rd(16)),
            pose_seq: rd(20),
            m,
            aspect: f32::from_bits(rd(88)),
            shift: shift_of(rd(92)),
        };
        fence(Ordering::Acquire);
        let told = rd(92) & 1 != 0;
        if rd(0) == count {
            if told {
                KNOWS_SHIFT.store(true, Ordering::Relaxed);
            }
            return Some(cam);
        }
    }
    None
}

// --- Which frame an upscaling is of ------------------------------------------------------------------

/// The frames' places are counted from a point that moves in whole tiles of this (m; the mod's
/// `viewport.rs`, `TILE_M`), the matrix the engine gives from the world's own.
const TILE_M: f64 = 32.0;
/// A view this near a frame's camera (metres, and the turn in radians, together) is that frame's. The
/// eyes are some 0.06 m apart; far from the world's middle the engine's floats are 0.0005 m coarse.
const SAME_VIEW: f64 = 0.015;
/// Two frames this alike cannot be told apart: the newer one is taken.
const ALIKE: f64 = 0.002;
/// Frames back from the newest one built that are looked at (the ring has `SLOTS`).
const BACK: u32 = 5;

/// (0.5.113) How far the engine's `view` is from the camera `m`: in its turn and in its place. `view`: world to
/// view as DLSS gets it ("WorldToViewMatrix": a point is a row, the view's x is right, y up).
///
/// Its z goes forward or back: larp turns it to go forward only where it makes the reflections from its own rays,
/// and gives the game's own (right, up, back) elsewhere. Which of the two is in the matrix itself: with back the
/// three are right-handed.
fn apart(view: &[f32; 16], m: &[f32; 16]) -> [f64; 2] {
    let v = |i: usize| f64::from(view[i]);
    let hand = v(0) * (v(5) * v(10) - v(6) * v(9)) - v(1) * (v(4) * v(10) - v(6) * v(8))
        + v(2) * (v(4) * v(9) - v(5) * v(8));
    let sign = [1.0, 1.0, if hand > 0.0 { -1.0 } else { 1.0 }];
    // The rows of `m` for the view's x, y and z: right, up, forward.
    let row = |axis: usize| [0, 8, 4][axis];
    let mut turned = 0.0;
    let mut place = [0.0; 3];
    for axis in 0..3 {
        for (k, p) in place.iter_mut().enumerate() {
            turned += (sign[axis] * v(k * 4 + axis) - f64::from(m[row(axis) + k])).powi(2);
            *p -= v(12 + axis) * v(k * 4 + axis);
        }
    }
    let mut off = 0.0;
    for (k, p) in place.iter().enumerate() {
        let d = p - f64::from(m[12 + k]);
        let d = if k < 2 {
            d - (d / TILE_M).round() * TILE_M
        } else {
            d
        };
        off += d * d;
    }
    [turned.sqrt(), off.sqrt()]
}

/// (0.5.113) The frame drawn with the engine's `view`, among the newest ones the mod told of (`newest`:
/// its count). In a cutscene the game has often built the next frame, which is the other eye's, before
/// the card gets the upscaling of this one, so the newest frame is not always the one being drawn.
/// `Err`: none of them; how far off the nearest is (its turn and its place), if there is any.
pub(crate) fn drawn_with(view: &[f32; 16], newest: u32) -> Result<(u32, Cam), Option<[f64; 2]>> {
    pick(
        view,
        (0..BACK).filter_map(|back| {
            let count = newest.wrapping_sub(back);
            lookup(count).filter(|c| c.sane()).map(|c| (count, c))
        }),
    )
}

/// The first of `frames` (newest first) that is as near `view` as any.
fn pick(
    view: &[f32; 16],
    frames: impl Iterator<Item = (u32, Cam)>,
) -> Result<(u32, Cam), Option<[f64; 2]>> {
    let mut best: Option<([f64; 2], u32, Cam)> = None;
    let sum = |[turn, place]: [f64; 2]| turn + place;
    for (count, cam) in frames {
        let far = apart(view, &cam.m);
        if best.is_none_or(|(b, ..)| sum(far) + ALIKE < sum(b)) {
            best = Some((far, count, cam));
        }
    }
    match best {
        Some((far, count, cam)) if sum(far) < SAME_VIEW => Ok((count, cam)),
        other => Err(other.map(|(far, ..)| far)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A block of our own in place of the mod's (not the named one: a game may be running), with one
    /// frame's camera in it, and after its rows `rest`, as the game leaves it.
    pub(crate) fn told(count: u32, c: &Cam, rest: [u32; 4]) {
        static MADE: std::sync::Once = std::sync::Once::new();
        MADE.call_once(|| {
            let block: &'static mut [u32; SIZE / 4] = Box::leak(Box::new([0; SIZE / 4]));
            BLOCK.store(block.as_mut_ptr() as usize, Ordering::Release);
        });
        let slot = BLOCK.load(Ordering::Acquire) + HEAD + (count as usize % SLOTS) * SLOT;
        // SAFETY: the block just made, which lives for ever; the slot is inside it.
        let w =
            |off: usize, v: u32| unsafe { std::ptr::write_volatile((slot + off) as *mut u32, v) };
        w(4, c.eye);
        for (off, v) in [(8, c.fov_deg), (12, c.near), (16, c.far), (88, c.aspect)] {
            w(off, v.to_bits());
        }
        w(20, c.pose_seq);
        for (k, v) in c.m.iter().enumerate() {
            w(
                24 + k * 4,
                if k % 4 == 3 { rest[k / 4] } else { v.to_bits() },
            );
        }
        let [x, y] = c.shift.map(|v| (v * 32767.0).round() as i16 as u16 as u32);
        w(92, x << 16 | y & 0xFFFE | 1);
        w(0, count);
    }

    /// Numbers of the game, 30-12-2026: the view DLSS got for a frame of the right eye, and the cameras
    /// the mod wrote for it and for the left eye's.
    #[test]
    fn the_frame_drawn_is_found_by_its_view() {
        let view = [
            -0.70790845,
            0.0,
            0.7063042,
            0.0,
            -0.7063042,
            0.0,
            -0.70790845,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            -1237.7532,
            -65.54982,
            6266.398,
            1.0,
        ];
        let cam = |eye: u32, x: f32, y: f32| Cam {
            eye,
            fov_deg: 99.0,
            near: 0.05,
            far: 10000.0,
            pose_seq: 7,
            m: [
                -0.70790845,
                -0.7063042,
                0.0,
                0.0,
                0.7063042,
                -0.70790845,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                x,
                y,
                65.54982,
                0.0,
            ],
            aspect: 0.0,
            shift: Default::default(),
        };
        let right = cam(2, -22.199085, 9.805847);
        let left = cam(1, -22.155407, 9.849426);
        let far = |c: &Cam| apart(&view, &c.m).iter().sum::<f64>();
        assert!(far(&right) < 0.004, "{}", far(&right));
        assert!(far(&left) > 0.05);
        let found = |frames: &[(u32, Cam)]| {
            pick(&view, frames.iter().copied())
                .ok()
                .map(|(count, c)| (count, c.eye))
        };
        // The newest frame, the one before it (the game is ahead), and with the head still the newer
        // of two that are the same.
        assert_eq!(found(&[(9, right), (8, left)]), Some((9, 2)));
        assert_eq!(found(&[(9, left), (8, right)]), Some((8, 2)));
        assert_eq!(
            found(&[(9, left), (8, right), (7, left), (6, right)]),
            Some((8, 2))
        );
        // None of them, a view turned elsewhere, and nothing written.
        assert_eq!(found(&[(9, left)]), None);
        let mut turned = right;
        turned.m[..3].copy_from_slice(&[0.0, 1.0, 0.0]);
        assert_eq!(found(&[(9, turned)]), None);
        assert_eq!(found(&[]), None);
    }

    /// Three frames of a recording in which the head turned after a truck (1-1-2027), as the mod told of them,
    /// with their counts.
    pub(crate) fn turning() -> [(u32, Cam); 3] {
        let cam = |count: u32, m: [f32; 9], at: [f32; 3]| {
            let c = Cam {
                eye: 0,
                fov_deg: 91.274666,
                near: 0.05,
                far: 10000.0,
                pose_seq: 498444 + (count - 107919) * 6,
                m: std::array::from_fn(|i| match (i / 4, i % 4) {
                    (3, 3) => 1.0,
                    (_, 3) => 0.0,
                    (3, k) => at[k],
                    (r, k) => m[r * 3 + k],
                }),
                aspect: 2.454901,
                shift: [0.0, -0.21216469],
            };
            (count, c)
        };
        [
            cam(
                107921,
                [
                    -0.8005301,
                    0.58955276,
                    -0.10760646,
                    -0.5985835,
                    -0.79531986,
                    0.09572919,
                    -0.029144153,
                    0.14104556,
                    0.9895741,
                ],
                [-27.728838, -12.701607, 3.6821675],
            ),
            cam(
                107923,
                [
                    -0.72017866,
                    0.6831989,
                    -0.12075555,
                    -0.69328755,
                    -0.7152879,
                    0.08783795,
                    -0.026364194,
                    0.14697735,
                    0.9887884,
                ],
                [-27.73906, -12.699611, 3.6818662],
            ),
            cam(
                107924,
                [
                    -0.678533,
                    0.7235729,
                    -0.12663037,
                    -0.7341354,
                    -0.67390835,
                    0.08302303,
                    -0.025264047,
                    0.1492977,
                    0.98846954,
                ],
                [-27.74383, -12.698864, 3.6816223],
            ),
        ]
    }

    /// The view larp gives for a frame: places counted from the world's middle, and z back (the game's own
    /// camera) or forward (with reflections from larp's own rays).
    pub(crate) fn given(c: &Cam, forward: bool) -> [f32; 16] {
        let m = c.m.map(f64::from);
        // (Whole tiles, as in the game.)
        let at = [m[12] - 2336.0, m[13] - 5504.0, m[14]];
        let axes = [(0, 1.0), (8, 1.0), (4, if forward { 1.0 } else { -1.0 })];
        std::array::from_fn(|i| match (i / 4, i % 4) {
            (3, 3) => 1.0,
            (_, 3) => 0.0,
            (3, axis) => {
                let (row, by) = axes[axis];
                -(0..3).map(|k| at[k] * by * m[row + k]).sum::<f64>() as f32
            }
            (k, axis) => (axes[axis].1 * m[axes[axis].0 + k]) as f32,
        })
    }

    /// In play every view was "not known": its z goes back there.
    #[test]
    fn the_frame_drawn_is_found_with_z_back_or_forward() {
        let all = turning();
        let newest_first = || all.iter().rev().copied();
        for forward in [false, true] {
            for (count, c) in &all {
                let view = given(c, forward);
                let [turn, place] = apart(&view, &c.m);
                assert!(turn < 1e-5 && place < 0.004, "{turn} {place}");
                let found = pick(&view, newest_first()).map(|(n, c)| (n, c.pose_seq));
                assert_eq!(found, Ok((*count, c.pose_seq)), "forward {forward}");
                // Not told of: how far off the nearest is, here by the head's turn.
                let others = newest_first().filter(|(n, _)| n != count);
                let Err(Some([turn, place])) = pick(&view, others).map(|(n, _)| n) else {
                    panic!("{count} is another's");
                };
                assert!(turn > 0.05 && place < 0.03, "{turn} {place}");
            }
        }
    }

    #[test]
    fn the_shift_is_read_as_the_mod_writes_it() {
        // (vivr, lens.rs: a Quest 3's left eye; no shift, by a mod that knows of it.)
        let [x, y] = shift_of(0xE540_E74D);
        assert!(
            (x + 0.209).abs() < 1e-3 && (y + 0.193).abs() < 1e-3,
            "{x} {y}"
        );
        assert_eq!(shift_of(1), [0.0; 2]);
    }

    #[test]
    fn view_basis() {
        // Looking along +Y (north), Z up: right is +X.
        let c = Cam {
            eye: 1,
            fov_deg: 60.0,
            near: 0.05,
            far: 1000.0,
            pose_seq: 0,
            m: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 6.0, 7.0, 1.0,
            ],
            aspect: 0.0,
            shift: [0.0; 2],
        };
        assert!(c.sane());
        let v = c.view_to_world();
        // View -Z (forward) maps to world +Y; view +Y (up) to world +Z.
        assert_eq!(&v[8..11], &[0.0, -1.0, 0.0]);
        assert_eq!(&v[4..7], &[0.0, 0.0, 1.0]);
        assert_eq!(&v[12..15], &[5.0, 6.0, 7.0]);
        // Right-handed: right x up = back.
        let (r, u, b) = ([v[0], v[1], v[2]], [v[4], v[5], v[6]], [v[8], v[9], v[10]]);
        let cross = [
            r[1] * u[2] - r[2] * u[1],
            r[2] * u[0] - r[0] * u[2],
            r[0] * u[1] - r[1] * u[0],
        ];
        assert_eq!(cross, b);
        // The other eye, a step on, is the same shot; the face opposite is another, and so is the
        // same view from further off, and one that is no number.
        let moved = |by: [f32; 3], turned: bool| {
            let mut o = c;
            (0..3).for_each(|k| o.m[12 + k] += by[k]);
            if turned {
                (0..2).for_each(|r| (0..3).for_each(|k| o.m[r * 4 + k] = -o.m[r * 4 + k]));
            }
            o
        };
        assert!(same_shot(&c, &moved([0.064, 1.5, 0.0], false)));
        assert!(!same_shot(&c, &moved([0.064, 0.0, 0.0], true)));
        assert!(!same_shot(&c, &moved([0.0, 4.0, 0.0], false)));
        // The point the game counts from moved on, in a car at 1 m a picture.
        assert!(same_shot(&c, &moved([-31.1, 0.5, 0.0], false)));
        assert!(same_shot(&c, &moved([0.4, 32.9, 0.0], false)));
        assert!(!same_shot(&c, &moved([0.0, 27.5, 0.0], false)));
        assert!(!same_shot(&c, &moved([0.0, 0.0, 32.0], false)));
        assert!(!same_shot(&c, &moved([f32::NAN; 3], false)));
    }
}
