//! What the two eyes' pictures take on this PC's card, and whether `stereo_quick` makes the same
//! ones, without the game or a headset:
//!
//! `cargo test --release eyes_cost -- --ignored --nocapture`, with `VR_DUMPS` the folders of dumps
//! of the game (`dump.rs`) between `;`, and `VR_OUT` a folder for the worst places' pictures.
//! `VR_SMOOTH=3`: with `stereo_smooth`. `VR_PARTS=1`: also with parts of the work left out. `VR_BUSY=1`: also while the card is kept
//! busy on another queue, as the game does.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::System::LibraryLoader::LoadLibraryW;

use super::tests::{committed, download, info_value, tex_desc, upload, write_bmp};
use super::*;
use crate::depth::Depth;

/// As the headset's swapchains are.
const EYE: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;

#[test]
fn the_reach_holds_the_largest_move_of_either_eye() {
    let mut s = play(1.8428, 2880, 1920, 1440);
    // 0.0122 of 1440 points is 17.6, and twice that behind (stereo_fill_wide 2); blocks of 4.
    assert_eq!(quick_reach(&s, 1440), Some((5.0, 10.0)));
    // Aiming with one eye the other moves everything twice as far.
    s.aim = 1.0;
    assert_eq!(quick_reach(&s, 1440), Some((10.0, 19.0)));
    // Too far to be worth it, or not a number: as before.
    s.max_shift = 0.2;
    assert_eq!(quick_reach(&s, 1440), None);
    s.max_shift = f32::NAN;
    assert_eq!(quick_reach(&s, 1440), None);
}

/// On the software card: a made-up scene with near things, seen with several settings, comes out
/// the same with `stereo_quick` as without.
#[test]
fn quick_eyes_are_the_same_eyes() {
    let _one = super::tests::one_software_card();
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory4 =
            windows::Win32::Graphics::Dxgi::CreateDXGIFactory1().unwrap();
        let adapter: windows::Win32::Graphics::Dxgi::IDXGIAdapter =
            factory.EnumWarpAdapter().unwrap();
        let mut device: Option<ID3D12Device> = None;
        let level = windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        D3D12CreateDevice(&adapter, level, &mut device).unwrap();
        let device = device.unwrap();
        let mut b = Bench::new(&device, 1920, 1080, None);
        let queue = b.r.queue().clone();
        let (color, (w, h), depth, (dw, dh), used) = super::tests::scene(0.05);
        let depth: Vec<u8> = depth.iter().flat_map(|d| d.to_le_bytes()).collect();
        let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
        let mut frame = plain_frame(upload(&device, &queue, w, h, rgba, &color), (w, h), rgba);
        let tex = upload(&device, &queue, dw, dh, DXGI_FORMAT_R32_FLOAT, &depth);
        frame.depth = Some(plain_depth(tex, (dw, dh), used));
        let s = play(16.0 / 9.0, w, h, used.0);
        let hows = [
            s,
            // Far more depth, cut off at the most, the gaps filled the other way, side bars.
            Stereo {
                k: s.k * 5.0,
                fill_wide: 0.0,
                knee: 0.0,
                bars: 0.02,
                ..s
            },
            // Aiming with one eye, and what is far flat.
            Stereo {
                k: s.k * 3.0,
                aim: 0.7,
                flat: crate::math::flat_depths(0.05, 10.0),
                thin: 0,
                ..s
            },
        ];
        for how in hows {
            let old = b.pictures(&device, &frame, &how);
            assert!(b.r.quick.is_none());
            let new = b.pictures(&device, &frame, &Stereo { quick: true, ..how });
            assert!(b.r.quick.take().is_some());
            // The eyes are not the same as each other: something moved.
            assert!(compare(&old[0], &old[1], w as usize).0 > 100);
            for (a, q) in old.iter().zip(&new) {
                let (most, _, n, at) = compare(a, q, w as usize);
                assert!(most <= 2, "{most} at {at:?}, {n:?}: {how:?}");
            }
        }
        // (0.5.125, `move_between = "redraw"`) Drawn again after others, a picture is the same one.
        let how = Stereo { smooth: 3, ..s };
        let first = b.pictures(&device, &frame, &how);
        let other = b.pictures(&device, &frame, &hows[1]);
        assert!(compare(&first[0], &other[0], w as usize).0 > 100);
        b.n += 1;
        assert!(b.r.idle() && b.r.ready());
        b.r.draw_again([0, 0], &frame, &how, &b.fence, b.n).unwrap();
        assert!(b.r.wait_idle(20_000) && b.r.idle());
        for (eye, first) in b.eyes.iter().zip(&first) {
            let state = D3D12_RESOURCE_STATE_RENDER_TARGET;
            let again = download(&device, &queue, eye, state);
            assert_eq!(compare(&again, first, w as usize).0, 0);
        }
    }
}

/// On the software card: a slanted bar close by before a plain wall, 6 pixels to each side for the eyes.
/// Its depth is drawn with `jitter`, as the game does; its colour is not (the upscaling takes that out).
unsafe fn bar(device: &ID3D12Device, queue: &ID3D12CommandQueue, jitter: [f32; 2]) -> Frame {
    let inside = |x: f32, y: f32| (520.0 + 0.2 * y..640.0 + 0.2 * y).contains(&x);
    let mut color = Vec::new();
    for y in 0..720 {
        for x in 0..1280 {
            let n = (0..8).filter(|n| inside(x as f32 + (*n as f32 + 0.5) / 8.0, y as f32 + 0.5));
            let c = 200 - 15 * n.count() as u8;
            color.extend([c, c, c, 255]);
        }
    }
    let mut depth = Vec::new();
    for y in 0..360 {
        for x in 0..640 {
            let at = |n: i32, j: f32| (n as f32 + 0.5 - j) * 2.0;
            let d = if inside(at(x, jitter[0]), at(y, jitter[1])) {
                0.5f32
            } else {
                0.0
            };
            depth.extend(d.to_le_bytes());
        }
    }
    let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
    let mut frame = plain_frame(
        upload(device, queue, 1280, 720, rgba, &color),
        (1280, 720),
        rgba,
    );
    let tex = upload(device, queue, 640, 360, DXGI_FORMAT_R32_FLOAT, &depth);
    frame.depth = Some(Depth {
        jitter,
        ..plain_depth(tex, (640, 360), (640, 360))
    });
    frame
}

/// How far (pixels) the two edges of that bar are from where the eye should see them, in each row.
fn edges(picture: &[u8], eye: f32) -> Vec<[f32; 2]> {
    (40..680usize)
        .map(|y| {
            [0.0, 120.0].map(|side| {
                let want = 520.0 + 0.2 * (y as f32 + 0.5) + side - 6.0 * eye;
                let from = want.floor() as usize - 12;
                let dark = |x: usize| (200.0 - f32::from(picture[(y * 1280 + x) * 4])) / 120.0;
                let sum: f32 = (from..from + 25).map(dark).sum();
                let at = if side == 0.0 { 25.0 - sum } else { sum };
                from as f32 + at - want
            })
        })
        .collect()
}

unsafe fn software_card() -> ID3D12Device {
    LoadLibraryW(w!("d3d12.dll")).unwrap();
    let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory4 =
        windows::Win32::Graphics::Dxgi::CreateDXGIFactory1().unwrap();
    let adapter: windows::Win32::Graphics::Dxgi::IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
    let mut device: Option<ID3D12Device> = None;
    let level = windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    D3D12CreateDevice(&adapter, level, &mut device).unwrap();
    device.unwrap()
}

/// `stereo_smooth`: the edges of something near are where they should be, straight and sharp, and stay
/// there when the jitter changes, where the older way's jump. Off it makes the same picture as ever, and
/// nothing is made for it while nothing moves.
#[test]
fn smooth_moves_keep_an_edge_whole_and_still() {
    let _one = super::tests::one_software_card();
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let device = software_card();
        let mut b = Bench::new(&device, 1280, 720, None);
        let queue = b.r.queue().clone();
        let frames = [[-0.4, 0.3], [0.4, -0.3]].map(|j| bar(&device, &queue, j));
        let old = Stereo {
            k: 6.0 / 0.5 / 1280.0,
            max_shift: 12.0 / 1280.0,
            steps: 8,
            knee: 0.0,
            quick: true,
            ..play(16.0 / 9.0, 1280, 720, 640)
        };
        let new = Stereo { smooth: 3, ..old };
        // Nothing moves, or there is no depth: nothing is made.
        b.pictures(&device, &frames[0], &Stereo { k: 0.0, ..new });
        let flat = Frame {
            tex: frames[0].tex.clone(),
            depth: None,
            ui: None,
            ..frames[0]
        };
        b.pictures(&device, &flat, &new);
        assert!(b.r.smooth.is_none() && b.r.smooth_code.is_none() && b.r.thin.is_none());

        let before = b.pictures(&device, &frames[0], &old);
        assert!(b.r.smooth.is_none());
        // (The largest error, and how far the edges jump between the two pictures, on average.)
        let mut seen = |how: &Stereo| {
            let [a, c] = [0, 1].map(|n| b.pictures(&device, &frames[n], how));
            let (mut most, mut jumps) = (0f32, [0f32; 4]);
            for (i, eye) in [-1.0, 1.0].into_iter().enumerate() {
                let (p, q) = (edges(&a[i], eye), edges(&c[i], eye));
                for (p, q) in p.iter().zip(&q) {
                    for side in 0..2 {
                        most = most.max(p[side].abs()).max(q[side].abs());
                        jumps[i * 2 + side] += (p[side] - q[side]).abs() / 640.0;
                    }
                }
            }
            (most, jumps.into_iter().fold(0.0, f32::max))
        };
        let (was, is) = (seen(&old), seen(&new));
        println!("edges off by (most, jumps): before {was:?}, smooth {is:?}");
        assert!(is.0 < 0.6 && is.1 < 0.15, "{is:?}");
        assert!(was.1 > 5.0 * is.1, "{was:?} {is:?}");
        // The edge is no softer: few pixels of a row are neither bar nor wall.
        let soft = b.pictures(&device, &frames[0], &new);
        let row = &soft[0][360 * 1280 * 4..361 * 1280 * 4];
        let between = row.chunks_exact(4).filter(|p| (95..185).contains(&p[0]));
        assert!(between.count() <= 4);
        // Off again: as it was.
        let after = b.pictures(&device, &frames[0], &old);
        assert!(after == before);
    }
}

/// `stereo_smooth` makes the same eyes with `stereo_quick` as without.
#[test]
fn smooth_eyes_are_the_same_when_quick() {
    let _one = super::tests::one_software_card();
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let device = software_card();
        let mut b = Bench::new(&device, 1920, 1080, None);
        let queue = b.r.queue().clone();
        let (color, (w, h), depth, (dw, dh), used) = super::tests::scene(0.05);
        let depth: Vec<u8> = depth.iter().flat_map(|d| d.to_le_bytes()).collect();
        let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
        let mut frame = plain_frame(upload(&device, &queue, w, h, rgba, &color), (w, h), rgba);
        let tex = upload(&device, &queue, dw, dh, DXGI_FORMAT_R32_FLOAT, &depth);
        frame.depth = Some(Depth {
            jitter: [0.45, -0.4],
            ..plain_depth(tex, (dw, dh), used)
        });
        let s = Stereo {
            smooth: 3,
            ..play(16.0 / 9.0, w, h, used.0)
        };
        let hows = [
            s,
            Stereo {
                k: s.k * 5.0,
                knee: 0.0,
                bars: 0.02,
                thin: 0,
                smooth: 8,
                ..s
            },
            Stereo {
                k: s.k * 3.0,
                aim: 0.7,
                flat: crate::math::flat_depths(0.05, 10.0),
                smooth: 1,
                ..s
            },
        ];
        for how in hows {
            let old = b.pictures(&device, &frame, &how);
            let new = b.pictures(&device, &frame, &Stereo { quick: true, ..how });
            assert!(compare(&old[0], &old[1], w as usize).0 > 100);
            for (a, q) in old.iter().zip(&new) {
                let (most, _, n, at) = compare(a, q, w as usize);
                assert!(most <= 2, "{most} at {at:?}, {n:?}: {how:?}");
            }
        }
        assert!(b.r.quick.as_ref().is_some_and(|q| q.shift.is_none()));
    }
}

/// On the software card: a picture of a wall with stripes and a bar close by before it, `moved` pixels further
/// right than in the first one. Its depth has `jitter`, and its motion says how far all of it came (`came`,
/// pixels).
unsafe fn striped(
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    jitter: [f32; 2],
    (moved, came): (f32, f32),
    serial: u64,
) -> Frame {
    let inside = |x: f32, y: f32| (300.0 + 0.2 * y..420.0 + 0.2 * y).contains(&(x - moved));
    let mut color = Vec::new();
    for y in 0..360 {
        for x in 0..1280 {
            let at = x as f32 + 0.5;
            let bar = (0..8)
                .filter(|n| inside(x as f32 + (*n as f32 + 0.5) / 8.0, y as f32 + 0.5))
                .count() as f32;
            let wall = 130.0 + 90.0 * ((at - moved) * 0.5).sin();
            let c = (wall + (40.0 - wall) * bar / 8.0) as u8;
            color.extend([c, c, c, 255]);
        }
    }
    let mut depth = Vec::new();
    for y in 0..180 {
        for x in 0..640 {
            let at = |n: i32, j: f32| (n as f32 + 0.5 - j) * 2.0;
            let d = if inside(at(x, jitter[0]), at(y, jitter[1])) {
                0.5f32
            } else {
                0.0
            };
            depth.extend(d.to_le_bytes());
        }
    }
    // Half floats: where it was is 1 / scale away, in depth points.
    let half = |v: f32| windows_half(v).to_le_bytes();
    let motion: Vec<u8> = (0..640 * 180)
        .flat_map(|_| [half(-came / 2.0 / 4.0), half(0.0)])
        .flatten()
        .collect();
    let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
    let mut frame = plain_frame(
        upload(device, queue, 1280, 360, rgba, &color),
        (1280, 360),
        rgba,
    );
    let tex = upload(device, queue, 640, 180, DXGI_FORMAT_R32_FLOAT, &depth);
    let motion = upload(device, queue, 640, 180, DXGI_FORMAT_R16G16_FLOAT, &motion);
    frame.depth = Some(Depth {
        jitter,
        serial,
        motion: Some(motion),
        mv_scale: [4.0, 4.0],
        ..plain_depth(tex, (640, 180), (640, 180))
    });
    frame
}

/// A half float with the value `v` (small ones and 0, which is all that is asked for here; not a number too).
fn windows_half(v: f32) -> u16 {
    if v.is_nan() {
        return 0x7E00;
    }
    let bits = v.to_bits();
    let exponent = (bits >> 23 & 0xFF) as i32 - 112;
    if exponent <= 0 {
        return 0;
    }
    (bits >> 16 & 0x8000) as u16 | (exponent as u16) << 10 | (bits >> 13 & 0x3FF) as u16
}

/// How much two pictures of `striped` differ, the second seen `came` pixels further right (means of 255).
fn trembles(a: &[u8], b: &[u8], came: usize) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for y in 10..350 {
        for x in 250..560 {
            let at = |x: usize| (y * 1280 + x) * 4;
            sum += u64::from(a[at(x)].abs_diff(b[at(x + came)]));
            n += 1;
        }
    }
    sum as f64 / n as f64
}

/// `stereo_steady`: the bend beside something near keeps still from picture to picture, also while all of
/// it moves, and is where it is without it on average. A cut, a picture left out, another setting or no
/// motion: as without it at once.
#[test]
fn steadied_moves_keep_the_bend_still() {
    let _one = super::tests::one_software_card();
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let device = software_card();
        let mut b = Bench::new(&device, 1280, 360, None);
        let queue = b.r.queue().clone();
        let plain = Stereo {
            k: 6.0 / 0.5 / 1280.0,
            max_shift: 12.0 / 1280.0,
            steps: 8,
            knee: 0.0,
            smooth: 3,
            steady: 0.0,
            quick: true,
            ..play(1280.0 / 360.0, 1280, 360, 640)
        };
        let steady = Stereo {
            steady: 0.85,
            ..plain
        };
        let jitters = [[-0.4, 0.3], [0.4, -0.3], [0.1, 0.45], [-0.2, -0.1]];
        // Standing still, then 3 pixels further right in each picture (1.5 depth points).
        for came in [0usize, 3] {
            let frames: Vec<Frame> = (0..20)
                .map(|n| {
                    let moved = (n * came) as f32;
                    striped(
                        &device,
                        &queue,
                        jitters[n % 4],
                        (moved, came as f32),
                        n as u64 + 1,
                    )
                })
                .collect();
            let run = |b: &mut Bench, how: &Stereo| {
                let all: Vec<_> = frames.iter().map(|f| b.pictures(&device, f, how)).collect();
                // The last four changes: how much each eye's picture trembles beyond the game's own.
                let seen: f64 = (16..20)
                    .flat_map(|n| [0, 1].map(|e| (n, e)))
                    .map(|(n, e)| {
                        trembles(
                            &all[n - 1][e][(n * came - came) * 4..],
                            &all[n][e][(n * came - came) * 4..],
                            came,
                        )
                    })
                    .sum();
                (seen / 8.0, all)
            };
            let (was, old) = run(&mut b, &plain);
            assert!(
                came > 0
                    || b.r.smooth.as_ref().unwrap().memory.is_none() && b.r.steady_code.is_none()
            );
            let (is, new) = run(&mut b, &steady);
            println!(
                "{came} pixels a picture: trembles {was:.3} without, {is:.3} with stereo_steady"
            );
            assert!(is < 0.45 * was, "{came}: {was} {is}");
            // The first and the last are where they are without it, but for that.
            for n in [0, 19] {
                for (a, q) in new[n].iter().zip(&old[n]) {
                    let off = compare(a, q, 1280).1;
                    assert!(off < 0.5, "{came}, picture {n}: {off}");
                }
            }
        }

        let frame =
            |n: usize, serial: u64| striped(&device, &queue, jitters[n], (0.0, 0.0), serial);
        let same = |a: &[Vec<u8>; 2], q: &[Vec<u8>; 2]| {
            a.iter().zip(q).all(|(a, q)| compare(a, q, 1280).0 <= 2)
        };
        let last = frame(1, 31);
        // (As it is with nothing before it.)
        b.pictures(&device, &last, &plain);
        let want = b.pictures(&device, &last, &steady);
        let cam = |x: f32| {
            let mut m = [0.0; 16];
            (m[0], m[5], m[10], m[12]) = (1.0, 1.0, 1.0, x);
            Some(crate::cam::Cam {
                eye: 0,
                fov_deg: 100.0,
                near: 0.05,
                far: 1000.0,
                pose_seq: 0,
                m,
                aspect: 0.0,
                shift: [0.0; 2],
            })
        };
        // (What was shown before it, and whether that counts.)
        let turned = Stereo {
            knee: 0.5,
            ..steady
        };
        let mut first = frame(0, 30);
        let mut next = frame(1, 31);
        let mut shown = |a: &Frame, how: &Stereo, c: &Frame| {
            b.pictures(&device, a, how);
            b.pictures(&device, c, &steady)
        };
        assert!(!same(&shown(&first, &steady, &next), &want));
        assert!(same(&shown(&first, &turned, &next), &want));
        assert!(same(&shown(&frame(0, 29), &steady, &next), &want));
        (first.cam, next.cam) = (cam(0.0), cam(1.0));
        assert!(!same(&shown(&first, &steady, &next), &want));
        // The same picture again is the same picture, however often it is drawn.
        let once = shown(&first, &steady, &next);
        assert!(same(&shown(&next, &steady, &next), &once));
        next.cam = cam(9.0);
        assert!(same(&shown(&first, &steady, &next), &want));
        // No motion, or one that is not a number.
        next.cam = first.cam;
        let nan: Vec<u8> = (0..640 * 180 * 2)
            .flat_map(|_| windows_half(f32::NAN).to_le_bytes())
            .collect();
        let nan = upload(&device, &queue, 640, 180, DXGI_FORMAT_R16G16_FLOAT, &nan);
        next.depth.as_mut().unwrap().motion = Some(nan);
        assert!(same(&shown(&first, &steady, &next), &want));
        next.depth.as_mut().unwrap().motion = None;
        let none = shown(&first, &steady, &next);
        assert!(same(&none, &b.pictures(&device, &next, &plain)));
    }
}

/// The settings of play (stereo_strength 0.2, stereo_max 0.015...) for a picture of this shape.
fn play(aspect: f32, w: u32, h: u32, used: u32) -> Stereo {
    let num = |k: &str, d: f32| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    let (th, _) = crate::math::fov_tangents(100.779_48, aspect, false, 1.0);
    let max_shift = num("VR_MAX", 0.015) * w as f32 / (h as f32 * aspect);
    Stereo {
        k: crate::math::stereo_shift(0.064 * num("VR_STRENGTH", 0.2), 0.05, th),
        max_shift,
        steps: steps_for(max_shift, used, 48),
        inverted: true,
        show_depth: false,
        bars: 0.0,
        fill: 0.3,
        fill_margin_px: 1.5,
        fill_blur_px: 6.0,
        alternate: false,
        pure: false,
        aim: num("VR_AIM", 0.0),
        fill_wide: num("VR_WIDE", 2.0),
        knee: num("VR_KNEE", 1.0),
        flat: crate::math::flat_depths(0.05, num("VR_FAR", 0.0)),
        thin: 2,
        smooth: num("VR_SMOOTH", 0.0) as u32,
        steady: num("VR_STEADY", 0.0),
        quick: false,
        afw_baseline: 0.0,
        blurred: false,
    }
}

fn plain_depth(tex: ID3D12Resource, size: (u32, u32), used: (u32, u32)) -> Depth {
    Depth {
        frame: None,
        tex,
        serial: 1,
        size,
        used,
        made: Instant::now(),
        motion: None,
        jitter: [0.0; 2],
        mv_scale: [1.0; 2],
    }
}

fn plain_frame(tex: ID3D12Resource, size: (u32, u32), format: DXGI_FORMAT) -> Frame {
    Frame {
        tex,
        slot: 0,
        fence_value: 0,
        serial: 1,
        width: size.0,
        height: size.1,
        format,
        head_driven: true,
        pose_seq: 0,
        ui: None,
        fov_deg: 100.0,
        depth: None,
        eye: 0,
        stamp: 0,
        cam: None,
        aspect: size.0 as f32 / size.1 as f32,
        shift: [0.0; 2],
    }
}

/// A dump of the game on the card.
unsafe fn load(device: &ID3D12Device, queue: &ID3D12CommandQueue, dir: &PathBuf) -> Frame {
    let info = std::fs::read_to_string(dir.join("estereo_info.txt")).unwrap();
    let get = |k: &str| info_value(&info, k).unwrap() as u32;
    let file = |k: &str| {
        let line = info
            .lines()
            .find(|l| l.split('=').next().unwrap().trim() == k);
        std::fs::read(dir.join(line.unwrap().split('=').nth(1).unwrap().trim())).unwrap()
    };
    let (w, h) = (get("color_width"), get("color_height"));
    let (dw, dh) = (get("depth_width"), get("depth_height"));
    let format = DXGI_FORMAT(get("color_format") as i32);
    let aspect = info_value(&info, "aspect").unwrap();
    let used = (get("depth_used_width"), get("depth_used_height"));
    let depth = upload(device, queue, dw, dh, DXGI_FORMAT_R32_FLOAT, &file("depth"));
    let motion = info.contains("\nmotion = ").then(|| {
        upload(
            device,
            queue,
            dw,
            dh,
            DXGI_FORMAT_R16G16_FLOAT,
            &file("motion"),
        )
    });
    let two = |k: &str| {
        let line = info.split(k).nth(1)?.split(']').next()?;
        let mut v = line.split('[').nth(1)?.split(',').map(|v| v.trim().parse());
        Some([v.next()?.ok()?, v.next()?.ok()?])
    };
    let color = upload(device, queue, w, h, format, &file("color"));
    Frame {
        depth: Some(Depth {
            serial: get("depth_serial").into(),
            motion,
            jitter: two("\njitter").unwrap_or([0.0; 2]),
            mv_scale: two("\nmv_scale").unwrap_or([1.0; 2]),
            ..plain_depth(depth, (dw, dh), used)
        }),
        aspect,
        ..plain_frame(color, (w, h), format)
    }
}

/// A renderer with an eye target each, and how many pictures it was given.
struct Bench {
    r: Renderer,
    eyes: [ID3D12Resource; 2],
    fence: ID3D12Fence,
    n: u64,
}

// SAFETY: (for the load's thread) D3D12 objects are free-threaded, and it alone uses its own.
unsafe impl Send for Bench {}

impl Bench {
    unsafe fn new(
        device: &ID3D12Device,
        w: u32,
        h: u32,
        cfg: Option<crate::config::Config>,
    ) -> Self {
        let mut r = Renderer::new(device).unwrap();
        if let Some(cfg) = cfg {
            let source = shader_source(&cfg);
            r.ps_stereo = compile(&source, s!("ps_stereo"), s!("ps_5_0")).unwrap();
            let quick = format!("#define QUICK 1\n{source}");
            r.ps_quick = compile(&quick, s!("ps_stereo"), s!("ps_5_0")).unwrap();
        }
        let eyes = [0, 1].map(|_| {
            committed(
                device,
                D3D12_HEAP_TYPE_DEFAULT,
                &tex_desc(w, h, EYE, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET),
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )
        });
        r.set_eye_targets([&[eyes[0].as_raw()], &[eyes[1].as_raw()]], EYE, w, h)
            .unwrap();
        Bench {
            r,
            eyes,
            fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
            n: 0,
        }
    }

    unsafe fn give(&mut self, frame: &Frame, how: &Stereo) {
        self.n += 1;
        self.r
            .draw_stereo([0, 0], frame, None, how, None, &self.fence, self.n)
            .unwrap();
    }

    /// Before the eyes and the eyes (ms): the middle of `times`, one at a time.
    unsafe fn time(&mut self, frame: &Frame, how: &Stereo, times: usize) -> [f64; 2] {
        let mut all = Vec::new();
        for _ in 0..times {
            assert!(self.r.ready());
            self.give(frame, how);
            assert!(self.r.wait_idle(20_000));
            all.extend(self.r.last_time());
        }
        [0, 1].map(|k| {
            let mut v: Vec<f64> = all.iter().map(|t| t[k]).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        })
    }

    unsafe fn pictures(
        &mut self,
        device: &ID3D12Device,
        frame: &Frame,
        how: &Stereo,
    ) -> [Vec<u8>; 2] {
        assert!(self.r.ready());
        self.give(frame, how);
        assert!(self.r.wait_idle(20_000));
        [0, 1].map(|i| {
            let state = D3D12_RESOURCE_STATE_RENDER_TARGET;
            download(device, self.r.queue(), &self.eyes[i], state)
        })
    }
}

/// How two pictures differ: the largest and the mean difference (of 255), how many pixels do at
/// all, by more than 2 and by more than 8, and where the most is.
fn compare(a: &[u8], b: &[u8], w: usize) -> (u8, f64, [usize; 3], (usize, usize)) {
    let (mut most, mut sum, mut n, mut at) = (0u8, 0u64, [0usize; 3], (0, 0));
    for (i, (p, q)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        let d = [0, 1, 2].map(|k| p[k].abs_diff(q[k]));
        let m = d[0].max(d[1]).max(d[2]);
        sum += d.iter().map(|x| u64::from(*x)).sum::<u64>();
        for (n, over) in n.iter_mut().zip([0, 2, 8]) {
            *n += usize::from(m > over);
        }
        if m > most {
            (most, at) = (m, (i % w, i / w));
        }
    }
    (most, sum as f64 / (a.len() / 4 * 3) as f64, n, at)
}

/// `side` x `side` pixels of a picture around `at`, each four times as large.
fn crop(p: &[u8], w: usize, h: usize, at: (usize, usize), side: usize) -> Vec<u8> {
    let from = |c: usize, most: usize| c.saturating_sub(side / 2).min(most - side);
    let (x0, y0) = (from(at.0, w), from(at.1, h));
    (0..side * 4)
        .flat_map(|y| (0..side * 4).map(move |x| ((y0 + y / 4) * w + x0 + x / 4) * 4))
        .flat_map(|i| [p[i], p[i + 1], p[i + 2], 255])
        .collect()
}

/// `cargo test --release steady_eyes -- --ignored --nocapture`: the eyes of pictures in a row (`VR_DUMPS`: folders
/// with the folders a, b, c... of `vivr_host.dump2`), without and with `stereo_steady` (`VR_STEADY`), written to
/// `VR_OUT` as they are (4 bytes a pixel), and what each takes on the card.
#[test]
#[ignore]
fn steady_eyes() {
    let dumps = std::env::var("VR_DUMPS").unwrap();
    let out = PathBuf::from(std::env::var("VR_OUT").unwrap());
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        let device = device.unwrap();
        for (i, dir) in dumps.split(';').map(PathBuf::from).enumerate() {
            let first = Renderer::new(&device).unwrap();
            let mut frames: Vec<Frame> = ('a'..='z')
                .map(|c| dir.join(c.to_string()))
                .take_while(|d| d.join("estereo_info.txt").is_file())
                .map(|d| load(&device, first.queue(), &d))
                .collect();
            let (w, h) = (frames[0].width, frames[0].height);
            let used = frames[0].depth.as_ref().unwrap().used.0;
            let how = Stereo {
                quick: true,
                ..play(frames[0].aspect, w, h, used)
            };
            for (what, steady) in [("plain", 0.0), ("steady", how.steady)] {
                let how = Stereo { steady, ..how };
                let mut b = Bench::new(&device, w, h, None);
                // (`VR_PLAIN=1`: without sharpening, which makes the game's own trembling larger too.)
                if std::env::var("VR_PLAIN").is_ok_and(|v| v == "1") {
                    b.r.source = shader_source(&crate::config::Config {
                        sharpen: 0.0,
                        ..crate::config::Config::DEFAULT
                    });
                }
                for (n, f) in frames.iter().enumerate() {
                    for (e, p) in b.pictures(&device, f, &how).iter().enumerate() {
                        std::fs::write(out.join(format!("{i}_{what}_{n}_{e}.raw")), p).unwrap();
                    }
                }
                // Each a picture of its own again and again, for the time.
                let mut all = Vec::new();
                for n in 0..120u64 {
                    let f = n as usize % frames.len();
                    let d = frames[f].depth.as_mut().unwrap();
                    (d.serial, d.made) = (1000 + n, Instant::now());
                    b.give(&frames[f], &how);
                    assert!(b.r.wait_idle(20_000));
                    all.extend(b.r.last_time());
                }
                let mid = [0, 1].map(|k| {
                    let mut v: Vec<f64> = all[20..].iter().map(|t| t[k]).collect();
                    v.sort_by(f64::total_cmp);
                    v[v.len() / 2]
                });
                println!(
                    "{} {what}: {:.3} ms before the eyes, {:.3} ms the eyes",
                    dir.display(),
                    mid[0],
                    mid[1]
                );
            }
        }
    }
}

#[test]
#[ignore]
fn eyes_cost() {
    let on = |k: &str| std::env::var(k).is_ok_and(|v| v == "1");
    let dumps = std::env::var("VR_DUMPS").unwrap();
    let out = std::env::var("VR_OUT").ok().map(PathBuf::from);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        let device = device.unwrap();
        for dir in dumps.split(';').map(PathBuf::from) {
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            let first = Renderer::new(&device).unwrap();
            let frame = load(&device, first.queue(), &dir);
            let (w, h) = (frame.width, frame.height);
            let used = frame.depth.as_ref().unwrap().used.0;
            let old = play(frame.aspect, w, h, used);
            let new = Stereo { quick: true, ..old };
            let mut b = Bench::new(&device, w, h, None);
            b.time(&frame, &old, 40);
            let (told, tnew) = (b.time(&frame, &old, 60), b.time(&frame, &new, 60));
            println!(
                "{name} {w}x{h} steps {}: before {:.3} + {:.3} ms, quick {:.3} + {:.3} ms (before the eyes + the eyes)",
                old.steps, told[0], told[1], tnew[0], tnew[1]
            );
            let (pa, pb) = (
                b.pictures(&device, &frame, &old),
                b.pictures(&device, &frame, &new),
            );
            for (eye, (a, q)) in pa.iter().zip(&pb).enumerate() {
                let (most, mean, n, at) = compare(a, q, w as usize);
                println!("  eye {eye}: largest difference {most}, mean {mean:.6}, pixels over 0/2/8: {n:?} of {}, most at {at:?}", w * h);
                if let Some(out) = &out {
                    std::fs::create_dir_all(out).unwrap();
                    for (what, p) in [("before", a), ("quick", q)] {
                        let c = crop(p, w as usize, h as usize, at, 96);
                        write_bmp(&out.join(format!("{name}_{eye}_{what}.bmp")), 384, 384, &c);
                    }
                }
            }
            if on("VR_PARTS") {
                let d = crate::config::Config::DEFAULT;
                let all = Some(d);
                let shaders = [
                    ("all", all),
                    (
                        "no sharpening",
                        Some(crate::config::Config { sharpen: 0.0, ..d }),
                    ),
                    (
                        "bilinear, no sharpening",
                        Some(crate::config::Config {
                            sharpen: 0.0,
                            fine_filter: false,
                            ..d
                        }),
                    ),
                ];
                for (what, cfg) in shaders {
                    let mut b = Bench::new(&device, w, h, cfg);
                    b.time(&frame, &old, 10);
                    println!(
                        "  {what}: {:.3?} quick {:.3?}",
                        b.time(&frame, &old, 30),
                        b.time(&frame, &new, 30)
                    );
                }
                let hows = [
                    (
                        "no stretched fill",
                        Stereo {
                            fill_wide: 0.0,
                            ..old
                        },
                    ),
                    ("no knee", Stereo { knee: 0.0, ..old }),
                    ("no thin", Stereo { thin: 0, ..old }),
                    ("48 steps", Stereo { steps: 48, ..old }),
                    ("8 steps", Stereo { steps: 8, ..old }),
                ];
                for (what, how) in hows {
                    let q = Stereo { quick: true, ..how };
                    println!(
                        "  {what}: {:.3?} quick {:.3?}",
                        b.time(&frame, &how, 30),
                        b.time(&frame, &q, 30)
                    );
                }
            }
            if on("VR_PARTS") {
                println!(
                    "  the interface (3840x2560 to a panel of 1920x1280): {:.3} ms",
                    panel(&device, &frame, &new)
                );
            }
            if on("VR_BUSY") {
                busy(&device, &frame, &old, &new);
            }
        }
    }
}

/// The interface's part of a picture (ms): the least of 30.
unsafe fn panel(device: &ID3D12Device, frame: &Frame, how: &Stereo) -> f64 {
    let (render, read) = (
        D3D12_RESOURCE_STATE_RENDER_TARGET,
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
    );
    let make = |w, h, format, flags, state| {
        let desc = tex_desc(w, h, format, flags);
        committed(device, D3D12_HEAP_TYPE_DEFAULT, &desc, state)
    };
    let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
    let as_target = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
    let mut b = Bench::new(device, frame.width, frame.height, None);
    let to = make(1920, 1280, EYE, as_target, render);
    b.r.set_ui_targets(&[to.as_raw()], EYE, 1920, 1280, 0)
        .unwrap();
    let with = Frame {
        tex: frame.tex.clone(),
        depth: frame.depth.clone(),
        ui: Some(crate::capture::Ui {
            tex: make(3840, 2560, rgba, D3D12_RESOURCE_FLAG_NONE, read),
            width: 3840,
            height: 2560,
            format: rgba,
            shape: crate::math::UI_SHAPE,
        }),
        ..*frame
    };
    let look = UiLook {
        alpha: 0,
        brightness: 1.0,
        hide_center: 0.0,
        no_bars: false,
        markers: false,
        view: None,
    };
    let mut least = f64::MAX;
    for _ in 0..30 {
        assert!(b.r.ready());
        b.n += 1;
        let ui = Some((0, look));
        b.r.draw_stereo([0, 0], &with, None, how, ui, &b.fence, b.n)
            .unwrap();
        assert!(b.r.wait_idle(20_000));
        least = least.min(b.r.last_time().map_or(f64::MAX, |t| t[2]));
    }
    least
}

/// The card kept busy by another queue of the normal priority, and what of that work is lost for
/// each of our pictures: the true price of one, whatever the clock says between its two readings.
unsafe fn busy(device: &ID3D12Device, frame: &Frame, old: &Stereo, new: &Stereo) {
    let heavy = Stereo { steps: 160, ..*old };
    let mut load = Bench::new(device, frame.width, frame.height, None);
    load.r.queue = device
        .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
        .unwrap();
    let load_frame = Frame {
        tex: frame.tex.clone(),
        depth: frame.depth.clone(),
        ui: None,
        ..*frame
    };
    let mut ours = Bench::new(device, frame.width, frame.height, None);
    // VR_NORMAL=1: our queue at the normal priority too (`queue_high` off).
    if std::env::var("VR_NORMAL").is_ok_and(|v| v == "1") {
        ours.r.queue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap();
    }
    let (stop, done) = (AtomicBool::new(false), AtomicU64::new(0));
    struct Given(Frame);
    // SAFETY: as `Bench`.
    unsafe impl Send for Given {}
    let given = Given(load_frame);
    std::thread::scope(|s| {
        let (stop, done) = (&stop, &done);
        s.spawn(move || {
            let given = given;
            let mut load = load;
            while !stop.load(Ordering::Relaxed) {
                if load.r.ready() {
                    // SAFETY: Direct3D 12 calls on objects only this thread uses.
                    unsafe { load.give(&given.0, &heavy) };
                    done.fetch_add(1, Ordering::Relaxed);
                } else {
                    std::thread::yield_now();
                }
            }
            load.r.wait_idle(20_000);
        });
        std::thread::sleep(Duration::from_millis(500));
        for turn in 0..2 {
            let mut alone = 0.0;
            for (what, how) in [
                ("nothing", None),
                ("before", Some(old)),
                ("quick", Some(new)),
            ] {
                let (mut clock, mut read) = (0.0, 0u32);
                let (from, at, mut n) = (done.load(Ordering::Relaxed), Instant::now(), 0u32);
                while at.elapsed() < Duration::from_millis(2500) {
                    // 90 a second.
                    if at.elapsed() >= Duration::from_micros(11_111) * n && ours.r.ready() {
                        if let Some(how) = how {
                            // The one before, once the card is done with it.
                            if n > 0 && ours.r.completed() >= ours.n {
                                if let Some(t) = ours.r.last_time() {
                                    clock += t.iter().sum::<f64>();
                                    read += 1;
                                }
                            }
                            ours.give(frame, how);
                        }
                        n += 1;
                    }
                    std::thread::sleep(Duration::from_micros(300));
                }
                let secs = at.elapsed().as_secs_f64();
                let rate = (done.load(Ordering::Relaxed) - from) as f64 / secs;
                if how.is_none() {
                    alone = rate;
                }
                let took = (1.0 - rate / alone) * secs * 1000.0 / f64::from(n);
                println!("  busy card, turn {turn}, {what}: {rate:.1} pieces of the load a second; the load lost {took:.3} ms for each of our {n} pictures; by the clock {:.3} ms each", clock / f64::from(read.max(1)));
            }
        }
        stop.store(true, Ordering::Relaxed);
    });
    assert!(ours.r.wait_idle(20_000));
}
