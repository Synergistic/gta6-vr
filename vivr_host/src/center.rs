//! (0.5.112) DLSS at full quality only in the middle of each eye's view (`dlss_center`).
//!
//! A lens shows its middle sharp and its edges soft, and an eye sees finely only what it looks at. DLSS's
//! work grows with the pixels it is given and makes, so here the game's one upscaling becomes two
//! smaller ones and a pass that puts them together:
//!
//! 1. **The edges**: the whole view again, from one of every four of the game's pixels, made
//!    `dlss_center_edges` times the size the game draws at. The pixel of the four changes from picture to
//!    picture and DLSS is told where it lies (`Jitter`), so nothing is mixed: a noisy picture
//!    (Ray Reconstruction's, with raw reflections) stays one it can clean.
//! 2. **The box**: the part of the view straight ahead of the lens, `dlss_center` of its width and height, at
//!    the size it always had. No eye is followed: the Quest 3 cannot.
//! 3. **Together**: the box over the edges, faded into them.
//!
//! Both are DLSSs of the kind the game runs (Super Resolution or Ray Reconstruction), made here like
//! the second one of `eyedlss.rs`: the engine is not changed. With `dlss_per_eye` each eye has its own two;
//! without it both eyes share them and the box is where it suits both. On the flat screen, in
//! menus, and after anything unexpected the game's own DLSS makes the whole picture; also while a box that
//! follows the eyes is told nothing of them (`dlss_center_lost`, `gaze::Away`).
//!
//! The idea (DLSS on a box in the middle, a cheaper pass round it, a faded seam, a box that stays put
//! until it is well off) is from larp-vr's CheekyFoveated DLSS (GPL-3.0, github.com/egaliTechnology/larp-vr,
//! `crates/larp-gpu/src/dlss.rs` v0.9.45); the code is our own. Theirs does not run with Ray Reconstruction.
//!
//! `dlss_timing` measures on the card what the upscaling takes, with or without all this.

use std::ffi::{c_char, c_void, CStr};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use windows::core::{s, Interface};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::cam::Cam;
use crate::capture::transition;
use crate::config::{CenterFollow, CenterLost};
use crate::depth::{depth_view_format, mem_ok, method, ngx_resource};
use crate::eyedlss::{self, succeeded, EvaluateFn, READABLE, RETIRE_AFTER};
use crate::gaze::Why;
use crate::shm::GameFrame;
use crate::{cam, config, gaze, log, math, render, shm};

/// For the log: pictures made with the box, and begun anew; the box as last used, in the game's
/// picture (left, top, right, bottom, 16 bits each).
pub(crate) static MADE: AtomicU64 = AtomicU64::new(0);
pub(crate) static ANEW: AtomicU64 = AtomicU64::new(0);
/// Pictures whose camera is not known: made as if the view were not off the middle, with the box where it was.
pub(crate) static NO_CAMERA: AtomicU64 = AtomicU64::new(0);
/// (0 while it follows the eyes: that would tell where they look.)
pub(crate) static BOX: AtomicU64 = AtomicU64::new(0);
/// Upscalings measured, and their time on the card together (ns).
pub(crate) static TIMED: AtomicU64 = AtomicU64::new(0);
pub(crate) static TIME_NS: AtomicU64 = AtomicU64::new(0);
/// Ticks a second of the card's clock (`capture.rs`, from the game's queue; 0: not known).
pub(crate) static TICKS: AtomicU64 = AtomicU64::new(0);

static FAILED: AtomicBool = AtomicBool::new(false);
/// The game's last pictures were not for this (`State::refuse`).
static UNFIT: AtomicBool = AtomicBool::new(false);
/// The headset shows the picture around the head (`xr.rs`), not on the flat screen.
pub(crate) static AROUND: AtomicBool = AtomicBool::new(false);
/// Something of ours is still to be put away though the setting is off.
static BUSY: AtomicBool = AtomicBool::new(false);

/// The headset's pictures are made here, not by the game's DLSS or its twin.
pub(crate) fn wanted() -> bool {
    config::get().dlss_center > 0.0 && !FAILED.load(Ordering::Relaxed)
}

/// The same, and they are now: `eyedlss.rs` needs no second DLSS.
pub(crate) fn makes_it() -> bool {
    wanted() && AROUND.load(Ordering::Relaxed) && !UNFIT.load(Ordering::Relaxed)
}

// --- Where the box lies ----------------------------------------------------------------------------------

/// How far (parts of the view) the middle of the lens may go from the box's before the box follows: a move
/// makes its DLSS begin anew.
const LOOSE: f32 = 0.04;
/// The game's pixels searched on each side for a place where its pixel grid and the made picture's meet.
const SEARCH: i64 = 12;

/// A stretch of the view in the game's pixels and in the made picture's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Span {
    from: u32,
    len: u32,
    out_from: u32,
    out_len: u32,
}

/// The even number near `want` (0 to `most`) that comes out closest to a whole pixel of the made
/// picture: anything else would shift the box against the edges by a part of a pixel.
fn whole(want: f64, most: u32, scale: f64) -> u32 {
    let near = (want / 2.0).round() as i64 * 2;
    let cost = |n: i64| {
        let out = n as f64 * scale;
        (out - out.round()).abs() + 0.002 * (n as f64 - want).abs()
    };
    (near - SEARCH..=near + SEARCH)
        .step_by(2)
        .filter(|n| (0..=i64::from(most)).contains(n))
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
        .map_or(0, |n| n as u32)
}

/// `part` of a side of the view with its middle at `middle` (0 to 1). Its length does not depend on the
/// place, so a box that moves keeps its DLSS.
fn span(render: u32, out: u32, middle: f32, part: f32) -> Span {
    let scale = f64::from(out) / f64::from(render);
    let len = whole(f64::from(render) * f64::from(part), render, scale).max(2);
    let most = render - len;
    let from = whole(
        (f64::from(render) * f64::from(middle) - f64::from(len) / 2.0).clamp(0.0, f64::from(most)),
        most,
        scale,
    );
    let out_len = (f64::from(len) * scale).round() as u32;
    let out_from = ((f64::from(from) * scale).round() as u32).min(out - out_len.min(out));
    Span {
        from,
        len,
        out_from,
        out_len,
    }
}

/// Where in the picture (0 to 1, down) is what lies straight ahead of the lens. `alone`: the box is only for
/// this eye; the other's is in the mirror, so one for both stays in the middle.
fn ahead(shift: [f32; 2], alone: bool) -> [f32; 2] {
    let x = if alone { shift[0] } else { 0.0 };
    [0.5 - 0.5 * x, 0.5 + 0.5 * shift[1]]
}

/// The middle to use now, and whether the box moved.
fn hold(held: &mut Option<[f32; 2]>, now: [f32; 2]) -> ([f32; 2], bool) {
    match *held {
        Some(h) if (0..2).all(|i| (h[i] - now[i]).abs() <= LOOSE) => (h, false),
        before => {
            *held = Some(now);
            (now, before.is_some())
        }
    }
}

/// Pictures in which the box comes in over the edges after a jump to where it mostly was not.
const SOFT: u32 = 3;

/// The longest step of a box that follows something (the game's pixels): half of the seam, so that the
/// strip that is new to the box is always faded. `fast` (`dlss_center_follow_fast`): nearly all of the seam;
/// the strip is still inside it, its inner part less faded.
fn longest(sizes: &Sizes, fast: bool) -> [f32; 2] {
    let seam = sizes.made[0].min(sizes.made[1]) as f32 * FADE;
    let part = if fast { 0.9 } else { 0.5 };
    [0, 1].map(|i| seam * part * sizes.render[i] as f32 / sizes.out[i] as f32)
}

/// (0.5.121) The middle of a box that follows what is straight ahead, or the eyes. Without the frame's camera
/// it stays where it is; (0.5.132) also while the eyes are not seen, unless `dlss_center_lost` has it go back.
fn follow(
    side: &mut Side,
    cfg: &config::Config,
    sizes: &Sizes,
    cam: Option<&Cam>,
    alone: bool,
) -> [f32; 2] {
    if let Some(from) = side.held.take() {
        side.follow.at = Some(from);
    }
    let following = cfg.dlss_center_follow == CenterFollow::Eyes;
    let Some(c) = cam else {
        if following {
            gaze::count(Err(Why::NoCamera));
        }
        return side.follow.at.unwrap_or([0.5; 2]);
    };
    let now = std::time::Instant::now();
    let ahead = ahead(c.shift, alone);
    let look = if !following {
        None
    } else if shm::game_paused() || shm::scene() {
        gaze::count(Err(Why::Away));
        None
    } else {
        let look = gaze::look(c.pose_seq, now).and_then(|l| {
            let l = l.lined_up(cfg.dlss_center_eyes_offset);
            // As the headset shows the picture (`xr.rs`).
            let aspect = crate::capture::view_aspect(c.aspect, sizes.out[0], sizes.out[1]);
            let half = math::fov_tangents(c.fov_deg, aspect, cfg.fov_horizontal, cfg.image_scale);
            let shift = [if alone { c.shift[0] } else { 0.0 }, c.shift[1]];
            let at = gaze::place(l.dir, half, shift).ok_or(Why::Off)?;
            Ok((at, l))
        });
        gaze::count(look.and_then(|(at, l)| {
            let on = at.iter().all(|v| (0.0..=1.0).contains(v));
            on.then(|| l.aside()).ok_or(Why::Off)
        }));
        look.ok()
    };
    if look.is_some() {
        side.away.seen = Some(now);
    } else if following && cfg.dlss_center_lost != CenterLost::Ahead && side.away.seen.is_some() {
        return side.follow.at.unwrap_or(ahead);
    }
    let fast = is_fast(cfg);
    let landed = fast && look.is_some_and(|(_, l)| l.landed);
    let look = look.map(|(at, l)| (at, l.settled));
    let most = longest(sizes, fast);
    let part = |n: [f32; 2]| [0, 1].map(|i| n[i] / sizes.render[i] as f32);
    let half = part(sizes.given.map(|n| n as f32 * 0.5));
    side.follow.go(look, landed, ahead, half, part(most), now)
}

/// The box goes after the eyes with less delay.
fn is_fast(cfg: &config::Config) -> bool {
    cfg.dlss_center_follow_fast && cfg.dlss_center_follow == CenterFollow::Eyes
}

/// The camera of the frame being upscaled.
fn camera_of(count: u32) -> Option<Cam> {
    let cam = cam::lookup(count).filter(Cam::sane);
    if cam.is_none() {
        NO_CAMERA.fetch_add(1, Ordering::Relaxed);
    }
    cam
}

/// What the move of a box that follows something means for its picture, now that it begins at `from`:
/// what to add to the motion in it (the game's pixels), how strongly it goes over the edges, and whether
/// its DLSS begins anew. `anew`: it does already; `fast`: as in `longest`.
fn carry(
    side: &mut Side,
    from: [u32; 2],
    follows: bool,
    sizes: &Sizes,
    anew: bool,
    fast: bool,
) -> ([i32; 2], f32, bool) {
    let (mut by, mut moved) = ([0i32; 2], false);
    let before = side.last.replace(from);
    if !follows {
        side.soft = 0;
    } else if let Some(before) = before.filter(|_| !anew) {
        by = gaze::carried(before, from);
        let gone = by.map(|n| n.unsigned_abs() as f32);
        let most = longest(sizes, fast);
        let beyond = |part: f32| (0..2).any(|i| gone[i] > part * sizes.given[i] as f32);
        // (A step may be longer by what `whole` looks around for.)
        if (0..2).any(|i| gone[i] > most[i] + 2.0 * SEARCH as f32) {
            gaze::JUMPS.fetch_add(1, Ordering::Relaxed);
        } else if by != [0; 2] {
            gaze::STEPS.fetch_add(1, Ordering::Relaxed);
        }
        // Where the box was not, its DLSS knows nothing yet: with much of that it comes in softly.
        if beyond(0.5) {
            side.soft = SOFT;
        }
        if beyond(0.999) {
            (by, moved) = ([0; 2], true);
        }
    }
    let mut strength = 1.0;
    if side.soft > 0 {
        strength = 1.0 - side.soft as f32 / (SOFT + 1) as f32;
        side.soft -= 1;
    }
    (by, strength, moved)
}

/// All the sizes that the DLSSs and the textures depend on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sizes {
    render: [u32; 2],
    out: [u32; 2],
    /// One of four of the game's pixels, and the edges' picture made of them.
    low: [u32; 2],
    edges: [u32; 2],
    /// The box, given and made.
    given: [u32; 2],
    made: [u32; 2],
}

/// `None`: too small to be worth it.
fn sizes(render: [u32; 2], out: [u32; 2], part: f32, edges: f32) -> Option<Sizes> {
    if render[0] < 640 || render[1] < 480 || out[0] < render[0] || out[1] < render[1] {
        return None;
    }
    let low = render.map(|n| n / 2);
    let [x, y] = [0, 1].map(|i| span(render[i], out[i], 0.5, part));
    Some(Sizes {
        render,
        out,
        low,
        edges: [0, 1].map(|i| ((render[i] as f32 * edges) as u32 & !1).max(low[i])),
        given: [x.len, y.len],
        made: [x.out_len, y.out_len],
    })
}

// --- What DLSS is told ------------------------------------------------------------------------------------

/// The pixel taken of every two by two, by turns.
const PICKS: [[u32; 2]; 4] = [[0, 0], [1, 1], [1, 0], [0, 1]];

/// The one of them to take in picture number `turn`. Of those four by turns each place inside the small
/// picture's pixel comes up again and again and others never do: the engine's offsets are nearly the same again
/// after four pictures, and the dots by which the game thins out hair, leaves and cables after eight. With
/// `thin` (`dlss_center_thin`) the order shifts by one after four pictures and after eight, so that in 32 pictures
/// each pixel meets every offset and all eight patterns of dots.
fn picked(turn: usize, thin: bool) -> [u32; 2] {
    let n = if thin {
        turn + turn / 4 + turn / 8
    } else {
        turn
    };
    PICKS[n % PICKS.len()]
}

/// The offset inside the pixel for the picture made of the pixels `pick`. (A point is drawn at its
/// place plus the offset, as `eyedlss.rs` found on the game's own pictures: the pixel taken has its
/// middle half a pixel to one side of the middle of the two.)
fn low_jitter(jitter: [f32; 2], pick: [u32; 2]) -> [f32; 2] {
    [0, 1].map(|i| (jitter[i] + 0.5 - pick[i] as f32) * 0.5)
}

/// The engine's view-to-clip matrix (row vectors), of a picture without a shift and with the shape of its
/// pixels, as the frame was really drawn (`square_view`, `lens_view`), and of the part of the view from
/// `from` to `to` (0 to 1, down) alone. `None`: not a matrix as expected.
fn clip_of(m: &[f32; 16], cam: Option<&Cam>, from: [f32; 2], to: [f32; 2]) -> Option<[f32; 16]> {
    let w = m[11];
    if (w.abs() - 1.0).abs() > 1e-3 || m[15] != 0.0 || m[0] == 0.0 || m[5] == 0.0 {
        return None;
    }
    let mut o = *m;
    if let Some(c) = cam {
        let up = 1.0 / (c.fov_deg.to_radians() * 0.5).tan();
        // (Only when it is of this frame's view.)
        if (m[5].abs() / up - 1.0).abs() < 0.05 {
            if c.aspect > 0.0 {
                o[0] = m[5].abs() / c.aspect * m[0].signum();
            }
            for r in 0..4 {
                o[r * 4] -= c.shift[0] * o[r * 4 + 3];
                o[r * 4 + 1] -= c.shift[1] * o[r * 4 + 3];
            }
        }
    }
    let half = [to[0] - from[0], to[1] - from[1]];
    let middle = [from[0] + to[0] - 1.0, 1.0 - from[1] - to[1]];
    for r in 0..4 {
        for i in 0..2 {
            o[r * 4 + i] = (o[r * 4 + i] - middle[i] * o[r * 4 + 3]) / half[i];
        }
    }
    Some(o)
}

/// (0.5.119) The engine's view-to-clip matrix in place of its own while this is there: the engine makes it
/// from the angle and the picture's size, without the shift of a view that is off the middle.
pub(crate) struct Clip {
    map: Map,
    old: usize,
}

impl Drop for Clip {
    fn drop(&mut self) {
        // SAFETY: the engine's map, which outlives its call to the upscaling (`told`).
        unsafe {
            self.map.set(c"ViewToClipMatrix", Value::Pointer(self.old));
        }
    }
}

/// Tells Ray Reconstruction that the view drawn with `cam` is off the middle up or down (`view_top`).
/// `None`: it is not, or there is no such matrix, and nothing was changed.
///
/// # Safety
/// `params` is the map of an upscaling being asked for. The map points at `new` while what is given
/// lives: it goes before that call is over, and before `new`.
pub(crate) unsafe fn told(params: *const c_void, cam: &Cam, new: &mut [f32; 16]) -> Option<Clip> {
    if cam.shift[1] == 0.0 {
        return None;
    }
    let map = state().map(params)?;
    let old = map.at(POINTER, c"ViewToClipMatrix");
    // (Floats: at any place that four divides.)
    if old == 0 || old % 4 != 0 || !crate::depth::mem_ok(old & !7, 72, false) {
        return None;
    }
    let m = std::ptr::read_unaligned(old as *const [f32; 16]);
    *new = clip_of(&m, Some(cam), [0.0; 2], [1.0; 2]).filter(|n| *n != m)?;
    map.set(c"ViewToClipMatrix", Value::Pointer(new.as_ptr() as usize));
    Some(Clip { map, old })
}

/// NGX's parameter map with its methods looked up once (their slots are explained in `depth.rs`).
struct Map {
    params: *const c_void,
    get: [usize; 8],
    set: [usize; 8],
}

/// The overloads, in the header's order.
const POINTER: usize = 0;
const RESOURCE: usize = 1;
const I32: usize = 3;
const U32: usize = 4;
const F32: usize = 6;

impl Map {
    unsafe fn new(params: *const c_void, reversed: bool) -> Option<Map> {
        let mut m = Map {
            params,
            get: [0; 8],
            set: [0; 8],
        };
        for kind in [POINTER, RESOURCE, I32, U32, F32] {
            let slot = if reversed { 7 - kind } else { kind };
            m.set[kind] = method(params, slot)?;
            m.get[kind] = method(params, 8 + slot)?;
        }
        Some(m)
    }

    unsafe fn get<T: Default>(&self, kind: usize, name: &CStr) -> Option<T> {
        type Get<T> = unsafe extern "system" fn(*const c_void, *const c_char, *mut T) -> u32;
        // SAFETY (caller's): `T` is what `kind` stands for.
        let f: Get<T> = std::mem::transmute(self.get[kind]);
        let mut v = T::default();
        succeeded(f(self.params, name.as_ptr(), &mut v)).then_some(v)
    }

    unsafe fn u32(&self, name: &CStr) -> Option<u32> {
        self.get::<u32>(U32, name)
    }

    unsafe fn f32(&self, name: &CStr) -> Option<f32> {
        self.get::<f32>(F32, name).filter(|v| v.is_finite())
    }

    unsafe fn at(&self, kind: usize, name: &CStr) -> usize {
        self.get::<usize>(kind, name).unwrap_or(0)
    }

    unsafe fn texture(&self, name: &CStr) -> Option<ID3D12Resource> {
        let p = self.at(RESOURCE, name) as *mut c_void;
        windows::core::IUnknown::from_raw_borrowed(&p).and_then(|u| u.cast().ok())
    }

    unsafe fn set(&self, name: &CStr, value: Value) {
        let (o, n) = (self.params, name.as_ptr());
        type Set<T> = unsafe extern "system" fn(*const c_void, *const c_char, T);
        match value {
            Value::U32(v) => std::mem::transmute::<usize, Set<u32>>(self.set[U32])(o, n, v),
            Value::I32(v) => std::mem::transmute::<usize, Set<i32>>(self.set[I32])(o, n, v),
            Value::F32(v) => std::mem::transmute::<usize, Set<f32>>(self.set[F32])(o, n, v),
            Value::Resource(v) => {
                std::mem::transmute::<usize, Set<usize>>(self.set[RESOURCE])(o, n, v);
            }
            Value::Pointer(v) => {
                std::mem::transmute::<usize, Set<usize>>(self.set[POINTER])(o, n, v);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    U32(u32),
    I32(i32),
    F32(f32),
    Resource(usize),
    Pointer(usize),
}

/// Changes to the engine's map, taken back when this goes: it uses the same one for the next picture.
struct Edits<'a> {
    map: &'a Map,
    old: [(&'static CStr, Value); Edits::MOST],
    len: usize,
}

impl<'a> Edits<'a> {
    const MOST: usize = 48;

    fn new(map: &'a Map) -> Edits<'a> {
        Edits {
            map,
            old: [(c"", Value::U32(0)); Edits::MOST],
            len: 0,
        }
    }

    unsafe fn set(&mut self, name: &'static CStr, value: Value) {
        if self.len == Self::MOST {
            return;
        }
        // (What was never set reads as nothing: back to 0, which is what it stands for.)
        let old = match value {
            Value::U32(_) => Value::U32(self.map.u32(name).unwrap_or(0)),
            Value::I32(_) => Value::I32(self.map.get::<i32>(I32, name).unwrap_or(0)),
            Value::F32(_) => Value::F32(self.map.get::<f32>(F32, name).unwrap_or(0.0)),
            Value::Resource(_) => Value::Resource(self.map.at(RESOURCE, name)),
            Value::Pointer(_) => Value::Pointer(self.map.at(POINTER, name)),
        };
        self.old[self.len] = (name, old);
        self.len += 1;
        self.map.set(name, value);
    }
}

impl Drop for Edits<'_> {
    fn drop(&mut self) {
        // (Backwards: something changed twice ends as it was first.)
        for (name, old) in self.old[..self.len].iter().rev() {
            // SAFETY: the map given to `new`, still the engine's while it calls us.
            unsafe { self.map.set(name, *old) };
        }
    }
}

/// A texture DLSS is given: its name, and those of the place in it where the picture begins.
struct Input {
    name: &'static CStr,
    base: [&'static CStr; 2],
    format: DXGI_FORMAT,
}

macro_rules! input {
    ($name:literal, $base:literal, $format:ident) => {
        Input {
            name: $name,
            base: [
                // SAFETY: literals with one zero, at the end.
                unsafe {
                    CStr::from_bytes_with_nul_unchecked(
                        concat!($base, ".Subrect.Base.X\0").as_bytes(),
                    )
                },
                unsafe {
                    CStr::from_bytes_with_nul_unchecked(
                        concat!($base, ".Subrect.Base.Y\0").as_bytes(),
                    )
                },
            ],
            format: $format,
        }
    };
}

/// What vodka-continued 1.0.2, VODKA and larp give DLSS, picture-sized (names of NVIDIA's `nvsdk_ngx_defs.h` and
/// `nvsdk_ngx_defs_dlssd.h`). The first three it always has.
const INPUTS: [Input; 10] = [
    input!(c"Color", "DLSS.Input.Color", DXGI_FORMAT_R16G16B16A16_FLOAT),
    input!(c"Depth", "DLSS.Input.Depth", DXGI_FORMAT_R32_FLOAT),
    input!(c"MotionVectors", "DLSS.Input.MV", DXGI_FORMAT_R16G16_FLOAT),
    input!(
        c"DLSS.Input.Bias.Current.Color.Mask",
        "DLSS.Input.Bias.Current.Color",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
    input!(
        c"DLSS.Input.DiffuseAlbedo",
        "DLSS.Input.DiffuseAlbedo",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
    input!(
        c"DLSS.Input.SpecularAlbedo",
        "DLSS.Input.SpecularAlbedo",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
    input!(
        c"GBuffer.Normals",
        "DLSS.Input.Normals",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
    input!(
        c"GBuffer.Roughness",
        "DLSS.Input.Roughness",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
    input!(
        c"DLSSD.SpecularHitDistance",
        "DLSSD.SpecularHitDistance",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
    input!(
        c"DLSSD.ResponsivityMask",
        "DLSSD.ResponsivityMask",
        DXGI_FORMAT_R16G16B16A16_FLOAT
    ),
];
const ALWAYS: usize = 3;
/// The colour's and the motion's place among them.
const COLOR: usize = 0;
const MOTION: usize = 2;

/// The format to read (or write) a texture of `format` with.
fn typed(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R32G32B32A32_TYPELESS => DXGI_FORMAT_R32G32B32A32_FLOAT,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R16G16_TYPELESS => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R8G8_TYPELESS => DXGI_FORMAT_R8G8_UNORM,
        DXGI_FORMAT_R8_TYPELESS => DXGI_FORMAT_R8_UNORM,
        f => depth_view_format(f).unwrap_or(f),
    }
}

// --- One upscaling ------------------------------------------------------------------------------------------

/// The two DLSSs of one eye (or of both).
struct Two {
    game: usize,
    feature: i32,
    sizes: Sizes,
    edges: usize,
    middle: usize,
}

struct Side {
    two: Option<Two>,
    held: Option<[f32; 2]>,
    /// (0.5.121) The same for a box that follows something (`dlss_center_follow`).
    follow: gaze::Follow,
    /// (0.5.132) Whether the eyes are seen, for that one.
    away: gaze::Away,
    /// Where the box began in the last picture, in the game's pixels.
    last: Option<[u32; 2]>,
    /// Pictures left in which the box comes in over the edges (`SOFT`).
    soft: u32,
    /// Pictures made, for the pixel of the four.
    turn: usize,
    /// The game's own DLSS, or this one, has missed pictures since it last ran.
    own_stale: bool,
    stale: bool,
}

impl Side {
    /// Whose picture this was: a DLSS that did not run has missed it, and begins anew when it comes again.
    fn made(&mut self, shows: gaze::Shows) {
        self.own_stale = !shows.whole && !shows.other;
        if shows.whole && !shows.other {
            self.stale = true;
        }
    }
}

struct State {
    sides: [Side; 2],
    /// The mod's count of the frame of the last picture.
    count: u32,
    step: u32,
    /// How many times in a row the frame was the same.
    repeats: u32,
    /// Pictures left to the game's DLSS before trying again.
    wait: u32,
    /// What the last DLSSs were made for and at which step, and how many times that changed soon after.
    made_for: Option<(usize, i32, Sizes)>,
    made_at: u32,
    remade: u32,
    gpu: Option<Gpu>,
    timer: Option<Timer>,
    timer_failed: bool,
    /// How NGX's parameter map lays out its overloads, once known.
    reversed: Option<bool>,
    /// DLSSs no longer used, and the upscalings left until no list can still use them.
    retired: Vec<(usize, u32)>,
    said: Option<Sizes>,
    /// The reasons already told (`Refusal`, a bit each).
    told: u32,
    /// The same for `can_be_thin`.
    no_thin: bool,
}

// SAFETY: the Direct3D objects in it are free-threaded, and all of it is behind a mutex.
unsafe impl Send for State {}

const FRESH: State = State {
    sides: [
        Side {
            two: None,
            held: None,
            follow: gaze::Follow::NEW,
            away: gaze::Away::NEW,
            last: None,
            soft: 0,
            turn: 0,
            own_stale: false,
            stale: false,
        },
        Side {
            two: None,
            held: None,
            follow: gaze::Follow::NEW,
            away: gaze::Away::NEW,
            last: None,
            soft: 0,
            turn: 0,
            own_stale: false,
            stale: false,
        },
    ],
    count: 0,
    step: 0,
    repeats: 0,
    wait: 0,
    made_for: None,
    made_at: 0,
    remade: 0,
    gpu: None,
    timer: None,
    timer_failed: false,
    reversed: None,
    retired: Vec::new(),
    said: None,
    told: 0,
    no_thin: false,
};

static STATE: Mutex<State> = Mutex::new(FRESH);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// DLSSs remade this soon (pictures) after others, this many times: the game goes back and forth.
const SOON: u32 = 300;
const MOST_REMADE: u32 = 8;
/// The same frame this many times in a row: a menu. (Fewer: the next one was built before this one was
/// recorded.)
const MOST_REPEATS: u32 = 3;

/// Why a picture is left to the game's DLSS, though the setting is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    NotSeenMade,
    Size,
    Motion,
    Camera,
    Reflections,
    Unknown,
}

impl Refusal {
    fn text(self) -> &'static str {
        match self {
            Refusal::NotSeenMade => {
                "its DLSS was not seen being made (change the DLSS quality, or start again)"
            }
            Refusal::Size => "its pictures are too small for it, or not made larger",
            Refusal::Motion => {
                "the motion it gives is not at the size it draws at, without offsets"
            }
            Refusal::Camera => "the camera it gives Ray Reconstruction is not of the kind expected",
            Refusal::Reflections => "Ray Reconstruction would not know how reflections move",
            Refusal::Unknown => "it gives DLSS a picture this does not know",
        }
    }
}

/// The picture to make: what `eyedlss.rs` knows of it.
#[derive(Clone, Copy)]
pub(crate) struct Picture {
    /// The game's own DLSS, and its kind (none: not one we saw being made).
    pub game: usize,
    pub feature: Option<i32>,
    /// 0, or 1 for the right eye when each has its own.
    pub side: usize,
    pub alone: bool,
    pub frame: Option<GameFrame>,
}

/// The game let go of its DLSS (every list that used it has run): ours of it go too.
pub(crate) unsafe fn released(game: usize) {
    let mut st = state();
    for side in &mut st.sides {
        if let Some(two) = side.two.take_if(|t| t.game == game) {
            eyedlss::release(two.edges);
            eyedlss::release(two.middle);
        }
    }
    // (The textures were only used in those same lists. No upscaling may come to let go of them.)
    if st.sides.iter().all(|s| s.two.is_none()) {
        if let Some(gpu) = &mut st.gpu {
            gpu.textures = None;
            gpu.old.clear();
        }
    }
}

/// Runs the upscaling the engine asked for, `plan` with the parameters as they are now: with the box, or as it
/// is with `handle`. Inside the engine's own NGX lock.
pub(crate) unsafe fn evaluate(
    orig: EvaluateFn,
    list: *mut c_void,
    handle: *const c_void,
    params: *const c_void,
    callback: *const c_void,
    picture: Picture,
) -> u32 {
    let timing = config::get().dlss_timing;
    if !wanted() && !BUSY.load(Ordering::Relaxed) && !timing {
        return orig(list, handle, params, callback);
    }
    let mut started = None;
    if timing {
        crate::guarded("dlss_timing", || started = state().start(list));
    }
    let mut result = None;
    crate::guarded("the DLSS hook (dlss_center)", || {
        result = state().run(orig, list, handle, params, callback, picture);
    });
    let result = match result {
        Some(r) => r,
        None => orig(list, handle, params, callback),
    };
    if let Some(slot) = started {
        crate::guarded("dlss_timing", || state().stop(list, slot));
    }
    result
}

unsafe fn as_list(list: *mut c_void) -> Option<ID3D12GraphicsCommandList> {
    windows::core::IUnknown::from_raw_borrowed(&list).and_then(|u| u.cast().ok())
}

impl State {
    /// `None`: not made here; the parameters are as the engine left them, or tell the DLSS that comes to begin
    /// anew.
    #[allow(clippy::too_many_arguments)]
    unsafe fn run(
        &mut self,
        orig: EvaluateFn,
        list: *mut c_void,
        handle: *const c_void,
        params: *const c_void,
        callback: *const c_void,
        picture: Picture,
    ) -> Option<u32> {
        self.let_go();
        self.step = self.step.wrapping_add(1);
        let on = wanted();
        let frame = self.of_the_view(picture.frame, AROUND.load(Ordering::Relaxed));
        if !on {
            self.put_away();
        }
        let map = self.map(params)?;
        self.wait = self.wait.saturating_sub(1);
        let done = match (frame, picture.feature) {
            (Some(_), None) if on => {
                self.refuse(Refusal::NotSeenMade);
                Ok(None)
            }
            (Some(f), Some(feature)) if on && self.wait == 0 => self.make(
                &config::get(),
                orig,
                list,
                handle,
                &map,
                callback,
                picture,
                f,
                feature,
            ),
            _ => Ok(None),
        };
        let side = picture.side.min(1);
        match done {
            Ok(Some((shows, result))) => {
                UNFIT.store(false, Ordering::Relaxed);
                self.sides[side].made(shows);
                BUSY.store(true, Ordering::Relaxed);
                return Some(result);
            }
            Ok(None) => {}
            Err(why) => {
                FAILED.store(true, Ordering::Relaxed);
                self.put_away();
                self.sides[side].own_stale = true;
                log!("dlss_center: off for this run, the game's DLSS makes the whole picture again: {why}");
            }
        }
        for s in &mut self.sides {
            s.stale = true;
            s.away.warm = 0;
        }
        if !picture.alone {
            // (There is only the one DLSS of the game's now.)
            self.sides[1].own_stale = false;
        }
        let stale = std::mem::take(&mut self.sides[side].own_stale);
        BUSY.store(
            !self.retired.is_empty()
                || self.sides.iter().any(|s| s.own_stale || s.two.is_some())
                || self.gpu.is_some(),
            Ordering::Relaxed,
        );
        if !stale {
            return None;
        }
        // It has not seen the pictures made here.
        let mut e = Edits::new(&map);
        e.set(c"Reset", Value::I32(1));
        Some(orig(list, handle, params, callback))
    }

    /// The frame of the picture when it is one of the view around the head.
    fn of_the_view(&mut self, frame: Option<GameFrame>, around: bool) -> Option<GameFrame> {
        let frame = frame.filter(|f| f.count != 0)?;
        if frame.count == self.count {
            self.repeats = self.repeats.saturating_add(1);
        } else {
            self.repeats = 0;
        }
        self.count = frame.count;
        (around && self.repeats <= MOST_REPEATS).then_some(frame)
    }

    /// Leaves this picture and the next ones to the game's DLSS. (Not looked at again at once: `eyedlss.rs` makes a
    /// second one meanwhile.)
    fn refuse(&mut self, why: Refusal) {
        UNFIT.store(true, Ordering::Relaxed);
        self.wait = RETIRE_AFTER;
        let bit = 1 << why as u32;
        if self.told & bit == 0 {
            self.told |= bit;
            log!(
                "dlss_center: the game's DLSS makes the whole picture for now: {}",
                why.text()
            );
        }
    }

    unsafe fn map(&mut self, params: *const c_void) -> Option<Map> {
        if self.reversed.is_none() {
            self.reversed = [true, false]
                .into_iter()
                .find(|r| ngx_resource(params, c"MotionVectors", *r).is_some());
        }
        Map::new(params, self.reversed?)
    }

    /// The DLSSs and the textures are not wanted any more.
    fn put_away(&mut self) {
        for side in &mut self.sides {
            side.held = None;
            side.follow = gaze::Follow::NEW;
            (side.away.whole, side.away.warm) = (false, 0);
            if let Some(two) = side.two.take() {
                self.retired.push((two.edges, RETIRE_AFTER));
                self.retired.push((two.middle, RETIRE_AFTER));
            }
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.drop_textures();
        }
    }

    unsafe fn let_go(&mut self) {
        self.retired.retain_mut(|(handle, left)| {
            *left = left.saturating_sub(1);
            if *left == 0 {
                eyedlss::release(*handle);
            }
            *left > 0
        });
        if self.gpu.as_mut().is_some_and(Gpu::let_go) && !wanted() {
            self.gpu = None;
        }
    }

    /// Who made the picture, and what NGX says of it. `Ok(None)`: not for this picture. `Err`: not in this run.
    /// `handle`: the DLSS the engine asked for.
    #[allow(clippy::too_many_arguments)]
    unsafe fn make(
        &mut self,
        cfg: &config::Config,
        orig: EvaluateFn,
        list: *mut c_void,
        handle: *const c_void,
        map: &Map,
        callback: *const c_void,
        picture: Picture,
        frame: GameFrame,
        feature: i32,
    ) -> Result<Option<(gaze::Shows, u32)>, String> {
        let (Some(color), Some(output)) = (map.texture(c"Color"), map.texture(c"Output")) else {
            return Err("DLSS was given no picture or nowhere to put it".into());
        };
        let render = [
            c"DLSS.Render.Subrect.Dimensions.Width",
            c"DLSS.Render.Subrect.Dimensions.Height",
        ]
        .map(|n| map.u32(n).unwrap_or(0));
        let out = [c"OutWidth", c"OutHeight"].map(|n| map.u32(n).unwrap_or(0));
        let sizes = sizes(render, out, cfg.dlss_center, cfg.dlss_center_edges);
        let Some(sizes) = sizes else {
            self.refuse(Refusal::Size);
            return Ok(None);
        };
        let given = match self.fit(map) {
            Ok(m) => m,
            Err(why) => {
                self.refuse(why);
                return Ok(None);
            }
        };
        let od = output.GetDesc();
        if u64::from(out[0]) > od.Width || out[1] > od.Height {
            return Err(format!(
                "the made picture ({}x{}) is not as large as said ({}x{})",
                od.Width, od.Height, out[0], out[1]
            ));
        }
        for i in &INPUTS {
            if i.base.iter().any(|n| map.u32(n).unwrap_or(0) != 0) {
                return Err("the engine already gives DLSS a part of a picture".into());
            }
            let Some(t) = map.texture(i.name) else {
                continue;
            };
            let d = t.GetDesc();
            if u64::from(render[0]) > d.Width || render[1] > d.Height || d.SampleDesc.Count != 1 {
                return Err(format!(
                    "{} is of {}x{}, the picture of {}x{}",
                    i.name.to_string_lossy(),
                    d.Width,
                    d.Height,
                    render[0],
                    render[1]
                ));
            }
        }
        let glist = as_list(list).ok_or("DLSS was given no Direct3D 12 command list")?;
        if self.gpu.is_none() {
            let mut device: Option<ID3D12Device> = None;
            color
                .GetDevice(&mut device)
                .map_err(|e| format!("the picture's device: {e}"))?;
            self.gpu = Some(Gpu::new(device.ok_or("the picture has no device")?)?);
        }
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(None);
        };
        gpu.ensure(&sizes)?;

        // The two DLSSs.
        let side = picture.side.min(1);
        let same = self.sides[side]
            .two
            .as_ref()
            .is_some_and(|t| (t.game, t.feature, t.sizes) == (picture.game, feature, sizes));
        if !same {
            if let Some(t) = self.sides[side].two.take() {
                self.retired.push((t.edges, RETIRE_AFTER));
                self.retired.push((t.middle, RETIRE_AFTER));
            }
            // (Counted once for both eyes.)
            let now = Some((picture.game, feature, sizes));
            if self.made_for != now {
                let soon = self.made_for.is_some() && self.step.wrapping_sub(self.made_at) < SOON;
                self.remade = if soon { self.remade + 1 } else { 0 };
                (self.made_for, self.made_at) = (now, self.step);
                if self.remade > MOST_REMADE {
                    return Err("the game changes its DLSS or its sizes all the time".into());
                }
            }
            let edges = make_one(list, map, feature, sizes.low, sizes.edges)?;
            let middle = match make_one(list, map, feature, sizes.given, sizes.made) {
                Ok(m) => m,
                Err(e) => {
                    self.retired.push((edges, RETIRE_AFTER));
                    return Err(e);
                }
            };
            self.sides[side].two = Some(Two {
                game: picture.game,
                feature,
                sizes,
                edges,
                middle,
            });
            self.sides[side].stale = true;
            BUSY.store(true, Ordering::Relaxed);
        }
        if !picture.alone && self.sides[1].two.is_some() {
            // (One for both eyes from now on.)
            if let Some(t) = self.sides[1].two.take() {
                self.retired.push((t.edges, RETIRE_AFTER));
                self.retired.push((t.middle, RETIRE_AFTER));
            }
        }
        if self.said != Some(sizes) {
            self.said = Some(sizes);
            log!(
                "dlss_center: on ({}): the game draws {}x{} for {}x{}; box {}x{} for {}x{}, edges {}x{} for {}x{}",
                eyedlss::name(feature),
                render[0], render[1], out[0], out[1],
                sizes.given[0], sizes.given[1], sizes.made[0], sizes.made[1],
                sizes.low[0], sizes.low[1], sizes.edges[0], sizes.edges[1]
            );
        }

        let cam = camera_of(frame.count);
        let (middle, moved) = if cfg.dlss_center_follow == CenterFollow::Off {
            let s = &mut self.sides[side];
            // (From where it was left.)
            if let Some(at) = std::mem::replace(&mut s.follow, gaze::Follow::NEW).at {
                s.held = Some(at);
            }
            match &cam {
                Some(c) => hold(&mut s.held, ahead(c.shift, picture.alone)),
                None => (s.held.unwrap_or([0.5; 2]), false),
            }
        } else {
            let s = &mut self.sides[side];
            (follow(s, cfg, &sizes, cam.as_ref(), picture.alone), false)
        };
        let [x, y] = [0, 1].map(|i| span(render[i], out[i], middle[i], cfg.dlss_center));
        BOX.store(
            if cfg.dlss_center_follow == CenterFollow::Eyes {
                0
            } else {
                [x.from, y.from, x.from + x.len, y.from + y.len]
                    .iter()
                    .fold(0, |a, v| (a << 16) | u64::from(*v & 0xFFFF))
            },
            Ordering::Relaxed,
        );
        // (0.5.132) Who makes this picture. (With `dlss_per_eye` the game's one DLSS is not for both eyes: there the
        // box only stays where it was.)
        let may = cfg.dlss_center_follow == CenterFollow::Eyes
            && cfg.dlss_center_lost == CenterLost::Whole
            && !picture.alone;
        let s = &mut self.sides[side];
        let (was, ready) = (s.away.whole, s.soft == 0);
        let shows = s.away.step(may, ready, std::time::Instant::now());
        if shows.whole != was {
            gaze::CHANGES.fetch_add(1, Ordering::Relaxed);
        }
        if shows.whole {
            gaze::WHOLE.fetch_add(1, Ordering::Relaxed);
        }
        // The game's own DLSS, as the engine asked for it, but told of a view off the middle (as `told` does) and
        // to begin anew when it has missed pictures.
        let own_anew = s.own_stale;
        let own_clip = match (&given, &cam) {
            (Some(m), Some(c)) if c.shift[1] != 0.0 => clip_of(m, Some(c), [0.0; 2], [1.0; 2]),
            _ => None,
        };
        let own = || {
            let mut e = Edits::new(map);
            if let Some(m) = &own_clip {
                e.set(c"ViewToClipMatrix", Value::Pointer(m.as_ptr() as usize));
            }
            if own_anew {
                e.set(c"Reset", Value::I32(1));
            }
            orig(list, handle, map.params, callback)
        };
        if shows.whole && !shows.other {
            return Ok(Some((shows, own())));
        }
        if shows.other && !shows.whole {
            let r = own();
            if !succeeded(r) {
                return Err(format!("the game's own DLSS failed beside it ({r:#x})"));
            }
            // (What it made is written over below.)
            glist.ResourceBarrier(&[written(&output)]);
        }
        let (edges_dlss, middle_dlss) = match &self.sides[side].two {
            Some(t) => (t.edges, t.middle),
            None => return Ok(None),
        };
        let thin = cfg.dlss_center_thin && self.can_be_thin(map, feature);
        let pick = picked(self.sides[side].turn, thin);
        self.sides[side].turn = self.sides[side].turn.wrapping_add(1);
        let anew = std::mem::take(&mut self.sides[side].stale);
        // (0.5.121) A box that follows something keeps what its DLSS has: the motion inside it is told with the
        // box's own movement in it.
        let follows = cfg.dlss_center_follow != CenterFollow::Off;
        let fast = is_fast(cfg);
        let (by, strength, apart) = carry(
            &mut self.sides[side],
            [x.from, y.from],
            follows,
            &sizes,
            anew,
            fast,
        );
        let moved = moved || apart;
        if anew || moved {
            ANEW.fetch_add(1, Ordering::Relaxed);
        }
        let scale =
            [c"MV.Scale.X", c"MV.Scale.Y"].map(|n| map.f32(n).filter(|v| *v != 0.0).unwrap_or(1.0));
        let add = [0, 1].map(|i| by[i] as f32 / scale[i]);

        // The engine's camera, as each of the two pictures shows it.
        let part = |from: [u32; 2], len: [u32; 2]| {
            let at = |v: [u32; 2]| [0, 1].map(|i| v[i] as f32 / render[i] as f32);
            given.and_then(|m| {
                clip_of(
                    &m,
                    cam.as_ref(),
                    at(from),
                    at([0, 1].map(|i| from[i] + len[i])),
                )
            })
        };
        let whole_clip = part([0; 2], sizes.low.map(|n| n * 2));
        let box_clip = part([x.from, y.from], [x.len, y.len]);

        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(None);
        };
        let has = gpu.pick(&glist, map, pick, [x.from, y.from], add, thin)?;
        let run = |what: &str, handle: usize| {
            let r = orig(list, handle as *const c_void, map.params, callback);
            if succeeded(r) {
                Ok(())
            } else {
                Err(format!("the DLSS of the {what} failed ({r:#x})"))
            }
        };
        {
            let mut e = Edits::new(map);
            common(&mut e, &whole_clip, anew);
            e.set(c"Output", Value::Resource(gpu.edges.as_raw() as usize));
            for (k, i) in INPUTS.iter().enumerate() {
                let low = if has[k] {
                    gpu.low[k].as_raw() as usize
                } else {
                    0
                };
                e.set(i.name, Value::Resource(low));
            }
            dims(&mut e, sizes.low);
            let names = [
                (c"Jitter.Offset.X", c"MV.Scale.X"),
                (c"Jitter.Offset.Y", c"MV.Scale.Y"),
            ];
            let jitter = names.map(|n| map.f32(n.0).unwrap_or(0.0));
            let jitter = low_jitter(jitter, pick);
            for (i, (offset, scale)) in names.into_iter().enumerate() {
                e.set(offset, Value::F32(jitter[i]));
                let v = map.f32(scale).filter(|v| *v != 0.0).unwrap_or(1.0);
                e.set(scale, Value::F32(v * 0.5));
            }
            run("edges", edges_dlss)?;
        }
        {
            let mut e = Edits::new(map);
            common(&mut e, &box_clip, anew || moved);
            e.set(c"Output", Value::Resource(gpu.middle.as_raw() as usize));
            // (0.5.120) Cut out into textures of its own, not told as a part of the game's (the names in
            // `Input::base`): Ray Reconstruction then goes wrong past the pixels of the whole texture that
            // the part would have at its corner. A seam was there, and the box shook as the head moved.
            for (k, i) in INPUTS.iter().enumerate() {
                let near = if has[k] {
                    gpu.near[k].as_raw() as usize
                } else {
                    0
                };
                e.set(i.name, Value::Resource(near));
            }
            dims(&mut e, sizes.given);
            run("middle", middle_dlss)?;
        }
        if shows.whole {
            // (The next picture writes them again, and nothing has read them.)
            glist.ResourceBarrier(&[written(&gpu.edges), written(&gpu.middle)]);
            return Ok(Some((shows, own())));
        }
        gpu.join(
            &glist,
            &output,
            &sizes,
            [x, y],
            strength,
            cfg.dlss_center_show,
        )?;
        MADE.fetch_add(1, Ordering::Relaxed);
        Ok(Some((shows, NGX_SUCCESS)))
    }

    /// (`dlss_center_thin`) Whether the depth is the card's own with 1 at the near plane, which tells the near from
    /// the far. If not, said once, and the edges are made as without the setting.
    unsafe fn can_be_thin(&mut self, map: &Map, feature: i32) -> bool {
        const RAY_RECONSTRUCTION: i32 = 13;
        let flags = map.get::<i32>(I32, CREATE_FLAGS).unwrap_or(0);
        // (0: a depth in metres. Not asked for of the other kind of DLSS.)
        let metres = feature == RAY_RECONSTRUCTION && map.u32(c"DLSS.Use.HW.Depth") == Some(0);
        let can = flags & eyedlss::FLAG_DEPTH_INVERTED != 0 && !metres;
        if !can && !std::mem::replace(&mut self.no_thin, true) {
            log!("dlss_center_thin: not used, the depth is of another kind (DLSS made with flags {flags:#x})");
        }
        can
    }

    /// Whether what DLSS is given is what this knows how to split, and the view-to-clip matrix in it (Ray
    /// Reconstruction's).
    unsafe fn fit(&self, map: &Map) -> Result<Option<[f32; 16]>, Refusal> {
        let flags = map.get::<i32>(I32, CREATE_FLAGS).unwrap_or(0);
        if flags & (eyedlss::FLAG_MV_LOW_RES | eyedlss::FLAG_MV_JITTERED)
            != eyedlss::FLAG_MV_LOW_RES
        {
            return Err(Refusal::Motion);
        }
        if OTHERS.iter().any(|n| map.at(RESOURCE, n) != 0) {
            return Err(Refusal::Unknown);
        }
        let at = map.at(POINTER, c"ViewToClipMatrix");
        let given = if at == 0 {
            None
        } else if mem_ok(at & !7, 72, false) {
            // SAFETY: just checked; the engine keeps it for the evaluation.
            let m = (at as *const [f32; 16]).read_unaligned();
            if clip_of(&m, None, [0.0; 2], [1.0; 2]).is_none() {
                return Err(Refusal::Camera);
            }
            Some(m)
        } else {
            return Err(Refusal::Camera);
        };
        // The engine's motion of reflections is left out (`common`): there must be what it is found from.
        if map.at(RESOURCE, c"GBuffer.SpecularMvec") != 0
            && (given.is_none()
                || map.at(RESOURCE, c"DLSSD.SpecularHitDistance") == 0
                || map.at(POINTER, c"WorldToViewMatrix") == 0)
        {
            return Err(Refusal::Reflections);
        }
        Ok(given)
    }
}

const CREATE_FLAGS: &CStr = c"DLSS.Feature.Create.Flags";
/// Picture-sized things of NVIDIA's headers that no engine seen gives: they would have to be split too.
const OTHERS: [&CStr; 9] = [
    c"DLSS.TransparencyLayer",
    c"DLSS.TransparencyLayerOpacity",
    c"DLSS.DisocclusionMask",
    c"DLSS.ResponsivityMask",
    c"DLSSD.DiffuseHitDistance",
    c"DLSSD.DiffuseRayDirectionHitDistance",
    c"DLSSD.SpecularRayDirectionHitDistance",
    c"DLSSD.Alpha",
    c"DLSSD.ColorBeforeTransparency",
];

const NGX_SUCCESS: u32 = 1;

/// What changes in both: the camera of the part, begin anew, and no motion of the reflections (the engine's
/// is of the whole picture, and has no place to begin at: Ray Reconstruction finds its own from the
/// cameras and the distance of what is reflected).
unsafe fn common(e: &mut Edits, clip: &Option<[f32; 16]>, anew: bool) {
    if let Some(m) = clip {
        e.set(c"ViewToClipMatrix", Value::Pointer(m.as_ptr() as usize));
    }
    if anew {
        e.set(c"Reset", Value::I32(1));
    }
    if e.map.at(RESOURCE, c"GBuffer.SpecularMvec") != 0 {
        e.set(c"GBuffer.SpecularMvec", Value::Resource(0));
    }
}

unsafe fn dims(e: &mut Edits, size: [u32; 2]) {
    e.set(c"DLSS.Render.Subrect.Dimensions.Width", Value::U32(size[0]));
    e.set(
        c"DLSS.Render.Subrect.Dimensions.Height",
        Value::U32(size[1]),
    );
}

/// `NVSDK_NGX_PerfQuality_Value`: quality, and no upscaling.
const QUALITY: i32 = 2;
const DLAA: i32 = 5;

/// A DLSS like the game's (the map its own was made with, `eyedlss.rs`) of another size.
unsafe fn make_one(
    list: *mut c_void,
    map: &Map,
    feature: i32,
    from: [u32; 2],
    to: [u32; 2],
) -> Result<usize, String> {
    let mut e = Edits::new(map);
    e.set(c"Width", Value::U32(from[0]));
    e.set(c"Height", Value::U32(from[1]));
    e.set(c"OutWidth", Value::U32(to[0]));
    e.set(c"OutHeight", Value::U32(to[1]));
    dims(&mut e, from);
    // (The game's own mode where it can be, so the same model is taken.)
    let mode = map.get::<i32>(I32, c"PerfQualityValue").unwrap_or(QUALITY);
    let mode = match (from == to, mode) {
        (true, _) => DLAA,
        (false, DLAA) => QUALITY,
        (false, m) => m,
    };
    e.set(c"PerfQualityValue", Value::I32(mode));
    eyedlss::make_twin(list, feature, map.params).map_err(|r| {
        format!(
            "a DLSS of {}x{} for {}x{} could not be made (NGX answers {r:#x})",
            from[0], from[1], to[0], to[1]
        )
    })
}

// --- On the card ----------------------------------------------------------------------------------------------

const PICK: &str = r#"
cbuffer C : register(b0) { uint2 size; uint2 pick; uint step; float2 add; };
Texture2D<float4> from : register(t0);
RWTexture2D<float4> to : register(u0);
[numthreads(8, 8, 1)]
void cs(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    float4 o = from.Load(int3(id.xy * step + pick, 0));
    // (The motion, for a box that has moved.)
    if (any(add != 0.0)) o.xy += add;
    to[id.xy] = o;
}
"#;

/// (`dlss_center_thin`) Which of the game's pixels the edges get, once for each of the small picture's pixels: in the low
/// four bits 0 for the one at `pick`, else 1 to 9 for one of the nine around and with it; and 16 if the colour is
/// the mean of those.
///
/// A wire a pixel wide is missed by one pixel in four half of the time, and with the background's motion there
/// DLSS lets go of what it had of it. So where one of the nine is of something thin the colour is the mean, and where it
/// is one of the small pixel's own four, depth, motion and all else but the colour are that one's, all of them. (Of the
/// own four only: with the nine the motion would reach a pixel farther into the background beside it.)
/// Thin: along the row or the column something farther away lies on BOTH sides of it, with at most two pixels of it
/// in between. The outline of a hand, the wheel or a wall has that on one side only. And not where anything else
/// as near or nearer is among the nine: nothing is taken, or mixed, across the outline of a big thing.
///
/// Farther: nine tenths of the depth, which goes by one over the distance, so about a tenth farther away.
const CHOOSE: &str = r#"
cbuffer C : register(b0) { uint2 size; uint2 pick; uint2 whole; };
Texture2D<float4> depth : register(t0);
RWTexture2D<uint> choice : register(u0);
static const float FAR = 0.9;
static float d[49];
bool thin(uint i, uint by) {
    float far = d[i] * FAR;
    bool a = d[i - by] < far, b = d[i + by] < far;
    return (a && b) || (a && d[i + 2 * by] < far) || (b && d[i - 2 * by] < far);
}
[numthreads(8, 8, 1)]
void cs(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    int2 p = int2(id.xy * 2 + pick), last = int2(whole) - 1;
    uint x, y, k;
    float least = 1e9, most = 0.0;
    [unroll] for (k = 0; k < 9; k++) {
        int2 o = int2(k % 3, k / 3) - 1;
        float v = depth.Load(int3(clamp(p + o, 0, last), 0)).x;
        d[(o.y + 3) * 7 + o.x + 3] = v;
        least = min(least, v);
        most = max(most, v);
    }
    uint found = 0;
    // (Most of the picture: one surface.)
    [branch] if (least < most * FAR) {
        [unroll] for (y = 0; y < 7; y++) [unroll] for (x = 0; x < 7; x++) {
            bool known = x >= 2 && x <= 4 && y >= 2 && y <= 4;
            if (!known) d[y * 7 + x] = depth.Load(int3(clamp(p + int2(x, y) - 3, 0, last), 0)).x;
        }
        float best = 0.0, own = 0.0, big = 0.0;
        // (From the middle one on, so that of equals it stays the one.)
        static const uint ORDER[9] = { 4, 1, 3, 5, 7, 0, 2, 6, 8 };
        [unroll] for (k = 0; k < 9; k++) {
            uint n = ORDER[k], i = (n / 3 + 2) * 7 + n % 3 + 2;
            if (thin(i, 1) || thin(i, 7)) {
                best = max(best, d[i]);
                int2 o = int2(n % 3, n / 3) - 1 + int2(pick);
                if (all(o >= 0) && all(o <= 1) && d[i] > own) { own = d[i]; found = n + 1; }
            } else {
                big = max(big, d[i]);
            }
        }
        found = big >= best * FAR ? 0 : found + 16;
    }
    choice[id.xy] = found;
}
"#;

/// One of every four pixels, as `CHOOSE` has it. The mean is of the nine around the pixel at `pick`, by 1, 2, 1 in
/// each direction: its middle is that pixel's own, so the offset DLSS is told (`low_jitter`) is right for it, and
/// a wire gives the small picture as much as it gives the game's, wherever between its rows it lies.
const PICK_THIN: &str = r#"
cbuffer C : register(b0) { uint2 size; uint2 pick; uint2 whole; uint mean; };
Texture2D<float4> from : register(t0);
Texture2D<uint> choice : register(t1);
RWTexture2D<float4> to : register(u0);
[numthreads(8, 8, 1)]
void cs(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    int2 p = int2(id.xy * 2 + pick), last = int2(whole) - 1;
    uint found = choice.Load(int3(id.xy, 0));
    float4 o = 0;
    [branch] if (found >= 16 && mean != 0) {
        [unroll] for (int y = -1; y <= 1; y++) [unroll] for (int x = -1; x <= 1; x++) {
            o += from.Load(int3(clamp(p + int2(x, y), 0, last), 0)) * ((2 - abs(x)) * (2 - abs(y)) / 16.0);
        }
    } else {
        int n = int(found & 15) - 1;
        if (mean == 0 && n >= 0) p = clamp(p + int2(n % 3, n / 3) - 1, 0, last);
        o = from.Load(int3(p, 0));
    }
    to[id.xy] = o;
}
"#;

const JOIN: &str = r#"
cbuffer C : register(b0) {
    uint2 size;        // the made picture
    uint2 box_from;
    uint2 box_size;
    float2 to_edges;   // its pixels to those of the edges' picture
    float4 fade;       // pixels of the box faded in: left, top, right, bottom (0: at the picture's edge)
    float2 edges_size;
    uint show;
    float strength;    // of the box over the edges (1: as it is)
};
Texture2D<float4> edges : register(t0);
Texture2D<float4> middle : register(t1);
RWTexture2D<float4> made : register(u0);
SamplerState smooth : register(s0);

// Catmull-Rom in nine bilinear reads, never past the four pixels around (bright points would ring).
float4 enlarged(float2 p) {
    float2 inv = 1.0 / edges_size;
    float2 c = floor(p - 0.5) + 0.5;
    float2 f = p - c;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 a = (c - 1.0) * inv, b = (c + w2 / w12) * inv, d = (c + 2.0) * inv;
    float4 o = edges.SampleLevel(smooth, float2(a.x, a.y), 0) * w0.x * w0.y
        + edges.SampleLevel(smooth, float2(b.x, a.y), 0) * w12.x * w0.y
        + edges.SampleLevel(smooth, float2(d.x, a.y), 0) * w3.x * w0.y
        + edges.SampleLevel(smooth, float2(a.x, b.y), 0) * w0.x * w12.y
        + edges.SampleLevel(smooth, float2(b.x, b.y), 0) * w12.x * w12.y
        + edges.SampleLevel(smooth, float2(d.x, b.y), 0) * w3.x * w12.y
        + edges.SampleLevel(smooth, float2(a.x, d.y), 0) * w0.x * w3.y
        + edges.SampleLevel(smooth, float2(b.x, d.y), 0) * w12.x * w3.y
        + edges.SampleLevel(smooth, float2(d.x, d.y), 0) * w3.x * w3.y;
    int2 last = int2(edges_size) - 1;
    int2 q = int2(c - 0.5);
    float4 k0 = edges.Load(int3(clamp(q, 0, last), 0));
    float4 k1 = edges.Load(int3(clamp(q + int2(1, 0), 0, last), 0));
    float4 k2 = edges.Load(int3(clamp(q + int2(0, 1), 0, last), 0));
    float4 k3 = edges.Load(int3(clamp(q + int2(1, 1), 0, last), 0));
    return clamp(o, min(min(k0, k1), min(k2, k3)), max(max(k0, k1), max(k2, k3)));
}

[numthreads(8, 8, 1)]
void cs(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    int2 in_box = int2(id.xy) - int2(box_from);
    float w = 0.0;
    if (all(in_box >= 0) && all(in_box < int2(box_size))) {
        float4 far = float4(float2(in_box) + 0.5, float2(box_size) - float2(in_box) - 0.5);
        float4 s = smoothstep(0.0, 1.0, saturate(far / max(fade, 1e-3)));
        w = s.x * s.y * s.z * s.w * strength;
    }
    float4 o = 0;
    [branch] if (w < 1.0) o = enlarged((float2(id.xy) + 0.5) * to_edges) * (1.0 - w);
    [branch] if (w > 0.0) o += middle.Load(int3(in_box, 0)) * w;
    if (show != 0 && w < 0.5) o.rgb *= float3(1.6, 0.6, 0.6);
    made[id.xy] = o;
}
"#;

/// What was written to a texture is there before anything else is done with it.
unsafe fn written(texture: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                // SAFETY: as in `capture::transition`.
                pResource: std::mem::transmute_copy(texture),
            }),
        },
    }
}

/// The part of the box's shorter side that is faded into the edges.
const FADE: f32 = 0.08;

/// Pictures whose descriptors are kept apart (lists recorded and not yet run).
const SLOTS: usize = 8;
/// Per picture: two pairs for each input (the edges' and the box's), then the edges, the middle and the made picture.
/// Then, for `dlss_center_thin`, the depth and the choice, and for each input itself, the choice and where it goes.
const DESCS: usize = THIN + 2 + INPUTS.len() * 3;
const THIN: usize = INPUTS.len() * 4 + 3;
const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

#[repr(C)]
#[derive(Clone, Copy)]
struct JoinConstants {
    size: [u32; 2],
    box_from: [u32; 2],
    box_size: [u32; 2],
    to_edges: [f32; 2],
    fade: [f32; 4],
    edges_size: [f32; 2],
    show: u32,
    strength: f32,
}
const CONSTANTS: u32 = (size_of::<JoinConstants>() / 4) as u32;

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

impl Pass {
    /// Constants at b0, `reads` textures and one written, a smooth sampler.
    unsafe fn new(device: &ID3D12Device, source: &str, reads: u32) -> Result<Pass, String> {
        let range = |kind, count, at| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: count,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: at,
        };
        let ranges = [
            range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, reads, 0),
            range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1, reads),
        ];
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Num32BitValues: CONSTANTS,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let root = render::serialize_root(device, &desc)?;
        let code = render::compile(source, s!("cs"), s!("cs_5_0"))?;
        let pso = device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a copy of the pointer without a reference of its own, never dropped.
                pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(&root)),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            })
            .map_err(|e| format!("CreateComputePipelineState (dlss_center): {e}"))?;
        Ok(Pass { root, pso })
    }
}

/// The textures of one set of sizes: they rest readable (`low`, `near`) or written (the other two).
struct Textures {
    low: Vec<ID3D12Resource>,
    /// What DLSS is given, in the box alone.
    near: Vec<ID3D12Resource>,
    /// (`dlss_center_thin`) What `CHOOSE` found; it rests readable too.
    choice: ID3D12Resource,
    edges: ID3D12Resource,
    middle: ID3D12Resource,
    sizes: Sizes,
}

impl std::ops::Deref for Gpu {
    type Target = Textures;
    fn deref(&self) -> &Textures {
        // (Only used after `ensure` in the same picture.)
        self.textures.as_ref().expect("the textures are made")
    }
}

struct Gpu {
    device: ID3D12Device,
    pick: Pass,
    join: Pass,
    /// (`dlss_center_thin`) `CHOOSE` and `PICK_THIN`, made when first wanted.
    thin: Option<[Pass; 2]>,
    heap: ID3D12DescriptorHeap,
    increment: usize,
    textures: Option<Textures>,
    /// Textures of before, and the upscalings left until no list can still use them.
    old: Vec<(Textures, u32)>,
    next: usize,
}

impl Gpu {
    unsafe fn new(device: ID3D12Device) -> Result<Gpu, String> {
        let pick = Pass::new(&device, PICK, 1)?;
        let join = Pass::new(&device, JOIN, 2)?;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let heap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: (SLOTS * DESCS) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .map_err(|e| format!("CreateDescriptorHeap (dlss_center): {e}"))?;
        let increment = device.GetDescriptorHandleIncrementSize(kind) as usize;
        Ok(Gpu {
            device,
            pick,
            join,
            thin: None,
            heap,
            increment,
            textures: None,
            old: Vec::new(),
            next: 0,
        })
    }

    fn drop_textures(&mut self) {
        if let Some(t) = self.textures.take() {
            self.old.push((t, RETIRE_AFTER));
        }
    }

    /// Whether nothing is left.
    fn let_go(&mut self) -> bool {
        self.old.retain_mut(|(_, left)| {
            *left = left.saturating_sub(1);
            *left > 0
        });
        self.old.is_empty() && self.textures.is_none()
    }

    unsafe fn ensure(&mut self, sizes: &Sizes) -> Result<(), String> {
        if self.textures.as_ref().is_some_and(|t| t.sizes == *sizes) {
            return Ok(());
        }
        self.drop_textures();
        let make = |size: [u32; 2], format, state| -> Result<ID3D12Resource, String> {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(size[0]),
                Height: size[1],
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let mut tex: Option<ID3D12Resource> = None;
            self.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut tex)
                .map_err(|e| format!("CreateCommittedResource (dlss_center): {e}"))?;
            tex.ok_or_else(|| "CreateCommittedResource gave no texture".to_string())
        };
        self.textures = Some(Textures {
            low: INPUTS
                .iter()
                .map(|i| make(sizes.low, i.format, READABLE))
                .collect::<Result<Vec<_>, _>>()?,
            near: INPUTS
                .iter()
                .map(|i| make(sizes.given, i.format, READABLE))
                .collect::<Result<Vec<_>, _>>()?,
            choice: make(sizes.low, DXGI_FORMAT_R8_UINT, READABLE)?,
            edges: make(sizes.edges, DXGI_FORMAT_R16G16B16A16_FLOAT, UAV)?,
            middle: make(sizes.made, DXGI_FORMAT_R16G16B16A16_FLOAT, UAV)?,
            sizes: *sizes,
        });
        Ok(())
    }

    fn cpu(&self, i: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: our own heap.
        let start = unsafe { self.heap.GetCPUDescriptorHandleForHeapStart() }.ptr;
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: start + (self.next % SLOTS * DESCS + i) * self.increment,
        }
    }

    fn table(&self, i: usize) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        // SAFETY: our own heap.
        let start = unsafe { self.heap.GetGPUDescriptorHandleForHeapStart() }.ptr;
        D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: start + ((self.next % SLOTS * DESCS + i) * self.increment) as u64,
        }
    }

    unsafe fn read(&self, i: usize, tex: &ID3D12Resource, format: DXGI_FORMAT) {
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        self.device
            .CreateShaderResourceView(tex, Some(&desc), self.cpu(i));
    }

    unsafe fn write(&self, i: usize, tex: &ID3D12Resource, format: DXGI_FORMAT) {
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV::default(),
            },
        };
        self.device
            .CreateUnorderedAccessView(tex, None, Some(&desc), self.cpu(i));
    }

    unsafe fn bind(&self, list: &ID3D12GraphicsCommandList, pass: &Pass) {
        list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
        list.SetComputeRootSignature(&pass.root);
        list.SetPipelineState(&pass.pso);
    }

    /// One of every four pixels of each thing DLSS is given, and all those of the box (from `at`), into
    /// textures of ours; `add` to the motion in the box. Which there were. `thin`: `dlss_center_thin`, for the edges.
    unsafe fn pick(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        map: &Map,
        pick: [u32; 2],
        at: [u32; 2],
        add: [f32; 2],
        thin: bool,
    ) -> Result<[bool; INPUTS.len()], String> {
        self.next = self.next.wrapping_add(1);
        if thin {
            self.choose(list, map, pick)?;
        }
        let mut has = [false; INPUTS.len()];
        self.bind(list, &self.pick);
        for (k, i) in INPUTS.iter().enumerate() {
            let Some(from) = map.texture(i.name) else {
                if k < ALWAYS {
                    return Err(format!("DLSS was given no {}", i.name.to_string_lossy()));
                }
                continue;
            };
            has[k] = true;
            let format = typed(from.GetDesc().Format);
            for (n, (to, size, pick, step)) in [
                (&self.low[k], self.sizes.low, pick, 2),
                (&self.near[k], self.sizes.given, at, 1),
            ]
            .into_iter()
            .enumerate()
            .skip(usize::from(thin))
            {
                let d = k * 4 + n * 2;
                self.read(d, &from, format);
                self.write(d + 1, to, i.format);
                // (What DLSS is given is readable here, as it is about to read it.)
                list.ResourceBarrier(&[transition(to, READABLE, UAV)]);
                let add = if (k, n) == (MOTION, 1) {
                    add.map(f32::to_bits)
                } else {
                    [0; 2]
                };
                let consts = [size[0], size[1], pick[0], pick[1], step, add[0], add[1]];
                list.SetComputeRoot32BitConstants(1, 7, consts.as_ptr().cast(), 0);
                list.SetComputeRootDescriptorTable(0, self.table(d));
                list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
            }
        }
        if thin {
            self.pick_thin(list, map, &has, pick);
        }
        // (All at once at the end: the passes may run side by side.)
        for (k, _) in has.iter().enumerate().filter(|(_, h)| **h) {
            list.ResourceBarrier(&[
                transition(&self.low[k], UAV, READABLE),
                transition(&self.near[k], UAV, READABLE),
            ]);
        }
        Ok(has)
    }

    /// (`dlss_center_thin`) Which pixels the edges get (`CHOOSE`).
    unsafe fn choose(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        map: &Map,
        pick: [u32; 2],
    ) -> Result<(), String> {
        if self.thin.is_none() {
            let choose = Pass::new(&self.device, CHOOSE, 1)?;
            self.thin = Some([choose, Pass::new(&self.device, PICK_THIN, 2)?]);
        }
        let depth = map.texture(c"Depth").ok_or("DLSS was given no depth")?;
        self.read(THIN, &depth, typed(depth.GetDesc().Format));
        self.write(THIN + 1, &self.choice, DXGI_FORMAT_R8_UINT);
        if let Some([choose, _]) = &self.thin {
            self.bind(list, choose);
        }
        list.ResourceBarrier(&[transition(&self.choice, READABLE, UAV)]);
        self.thin_dispatch(list, THIN, pick, false);
        list.ResourceBarrier(&[transition(&self.choice, UAV, READABLE)]);
        Ok(())
    }

    /// The edges' pixels of every thing there is, by that choice. (They are left to be written to.)
    unsafe fn pick_thin(
        &self,
        list: &ID3D12GraphicsCommandList,
        map: &Map,
        has: &[bool; INPUTS.len()],
        pick: [u32; 2],
    ) {
        if let Some([_, pass]) = &self.thin {
            self.bind(list, pass);
        }
        for (k, i) in INPUTS.iter().enumerate().filter(|(k, _)| has[*k]) {
            let Some(from) = map.texture(i.name) else {
                continue;
            };
            let d = THIN + 2 + k * 3;
            self.read(d, &from, typed(from.GetDesc().Format));
            self.read(d + 1, &self.choice, DXGI_FORMAT_R8_UINT);
            self.write(d + 2, &self.low[k], i.format);
            list.ResourceBarrier(&[transition(&self.low[k], READABLE, UAV)]);
            self.thin_dispatch(list, d, pick, k == COLOR);
        }
    }

    unsafe fn thin_dispatch(
        &self,
        list: &ID3D12GraphicsCommandList,
        table: usize,
        pick: [u32; 2],
        mean: bool,
    ) {
        let (size, whole) = (self.sizes.low, self.sizes.render);
        let consts = [
            size[0],
            size[1],
            pick[0],
            pick[1],
            whole[0],
            whole[1],
            u32::from(mean),
        ];
        list.SetComputeRoot32BitConstants(1, 7, consts.as_ptr().cast(), 0);
        list.SetComputeRootDescriptorTable(0, self.table(table));
        list.Dispatch(size[0].div_ceil(8), size[1].div_ceil(8), 1);
    }

    /// The box over the edges, into the picture DLSS was to make (it can be written, as DLSS writes it).
    unsafe fn join(
        &self,
        list: &ID3D12GraphicsCommandList,
        output: &ID3D12Resource,
        sizes: &Sizes,
        [x, y]: [Span; 2],
        strength: f32,
        show: bool,
    ) -> Result<(), String> {
        let fade = x.out_len.min(y.out_len) as f32 * FADE;
        let side = |touches: bool| if touches { 0.0 } else { fade };
        let consts = JoinConstants {
            size: sizes.out,
            box_from: [x.out_from, y.out_from],
            box_size: [x.out_len, y.out_len],
            // (With an odd size the last of the game's pixels is not in the edges' picture.)
            to_edges: [0, 1].map(|i| {
                sizes.render[i] as f32 / sizes.out[i] as f32 * sizes.edges[i] as f32
                    / (sizes.low[i] * 2) as f32
            }),
            fade: [
                side(x.out_from == 0),
                side(y.out_from == 0),
                side(x.out_from + x.out_len >= sizes.out[0]),
                side(y.out_from + y.out_len >= sizes.out[1]),
            ],
            edges_size: sizes.edges.map(|n| n as f32),
            show: u32::from(show),
            strength,
        };
        let at = INPUTS.len() * 4;
        self.read(at, &self.edges, DXGI_FORMAT_R16G16B16A16_FLOAT);
        self.read(at + 1, &self.middle, DXGI_FORMAT_R16G16B16A16_FLOAT);
        self.write(at + 2, output, typed(output.GetDesc().Format));
        list.ResourceBarrier(&[
            transition(&self.edges, UAV, READABLE),
            transition(&self.middle, UAV, READABLE),
        ]);
        self.bind(list, &self.join);
        list.SetComputeRootDescriptorTable(0, self.table(at));
        list.SetComputeRoot32BitConstants(1, CONSTANTS, std::ptr::from_ref(&consts).cast(), 0);
        list.Dispatch(sizes.out[0].div_ceil(8), sizes.out[1].div_ceil(8), 1);
        list.ResourceBarrier(&[
            transition(&self.edges, READABLE, UAV),
            transition(&self.middle, READABLE, UAV),
            written(output),
        ]);
        Ok(())
    }
}

// --- What it takes ----------------------------------------------------------------------------------------------

/// The card's clock before and after each upscaling, read some upscalings later.
struct Timer {
    heap: ID3D12QueryHeap,
    buffer: ID3D12Resource,
    /// `buffer`, mapped for as long as it lives.
    ticks: usize,
    next: usize,
    /// The slot has been written by a list (so many upscalings ago that it has run).
    used: [bool; Timer::SLOTS],
}

impl Timer {
    const SLOTS: usize = 16;

    unsafe fn new(list: &ID3D12GraphicsCommandList) -> Result<Timer, String> {
        let e = |e: windows::core::Error| e.to_string();
        let mut device: Option<ID3D12Device> = None;
        list.GetDevice(&mut device).map_err(e)?;
        let device = device.ok_or("the list has no device")?;
        let count = Self::SLOTS as u32 * 2;
        let mut heap: Option<ID3D12QueryHeap> = None;
        device
            .CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC {
                    Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                    Count: count,
                    NodeMask: 0,
                },
                &mut heap,
            )
            .map_err(e)?;
        let mut buffer: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_READBACK,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: u64::from(count) * 8,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
            .map_err(e)?;
        let buffer = buffer.ok_or("no buffer")?;
        let mut at: *mut c_void = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut at)).map_err(e)?;
        Ok(Timer {
            heap: heap.ok_or("no query heap")?,
            buffer,
            ticks: at as usize,
            next: 0,
            used: [false; Self::SLOTS],
        })
    }
}

/// The time between two readings of the card's clock (ns), when it can be one.
fn nanoseconds(from: u64, to: u64, ticks: u64) -> Option<u64> {
    let n = u128::from(to.checked_sub(from)?) * 1_000_000_000 / u128::from(ticks.max(1));
    (ticks != 0 && from != 0 && (1..200_000_000).contains(&n)).then_some(n as u64)
}

impl State {
    unsafe fn start(&mut self, list: *mut c_void) -> Option<usize> {
        let ticks = TICKS.load(Ordering::Relaxed);
        if self.timer_failed || ticks == 0 {
            return None;
        }
        let list = as_list(list)?;
        if self.timer.is_none() {
            match Timer::new(&list) {
                Ok(t) => self.timer = Some(t),
                Err(why) => {
                    self.timer_failed = true;
                    log!("dlss_timing: not in this run: {why}");
                }
            }
        }
        let t = self.timer.as_mut()?;
        let slot = t.next % Timer::SLOTS;
        t.next = t.next.wrapping_add(1);
        if std::mem::take(&mut t.used[slot]) {
            let at = (t.ticks as *const u64).add(slot * 2);
            if let Some(n) = nanoseconds(at.read_volatile(), at.add(1).read_volatile(), ticks) {
                TIMED.fetch_add(1, Ordering::Relaxed);
                TIME_NS.fetch_add(n, Ordering::Relaxed);
            }
        }
        list.EndQuery(&t.heap, D3D12_QUERY_TYPE_TIMESTAMP, slot as u32 * 2);
        Some(slot)
    }

    unsafe fn stop(&mut self, list: *mut c_void, slot: usize) {
        let (Some(list), Some(t)) = (as_list(list), self.timer.as_mut()) else {
            return;
        };
        let first = slot as u32 * 2;
        list.EndQuery(&t.heap, D3D12_QUERY_TYPE_TIMESTAMP, first + 1);
        list.ResolveQueryData(
            &t.heap,
            D3D12_QUERY_TYPE_TIMESTAMP,
            first,
            2,
            &t.buffer,
            slot as u64 * 16,
        );
        t.used[slot] = true;
    }
}

#[cfg(test)]
#[path = "center_tests.rs"]
mod tests;
