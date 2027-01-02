//! The steering wheel found in pictures made here, as the game's depth would have them.

use super::*;

fn less(a: V3, b: V3) -> V3 {
    each(|k| a[k] - b[k])
}

fn long(a: V3) -> f32 {
    dot(a, a).sqrt()
}

/// Turned round the axis to the right: what points ahead goes up by `deg`.
fn up_by(v: V3, deg: f32) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]
}

/// A cabin: how far a place is from the nearest thing in it.
#[derive(Clone, Copy)]
struct Cabin {
    /// The top of the rim (from the eyes, m), its radius, and how far it leans from upright (degrees).
    wheel: Option<(V3, f32, f32)>,
    /// A ball (a fist) of this radius somewhere on or before the rim.
    fist: Option<(V3, f32)>,
    /// The height of the dashboard, and of a hood like an arch on it.
    dash: f32,
    hood: bool,
    roof: f32,
}

const CAR: Cabin = Cabin {
    wheel: Some(([0.0, 0.42, -0.055], 0.18, 25.0)),
    fist: None,
    dash: -0.16,
    hood: true,
    roof: 0.20,
};

impl Cabin {
    fn far(&self, p: V3) -> f32 {
        let boxed = |p: V3, c: V3, half: V3| {
            let d = each(|k| (p[k] - c[k]).abs() - half[k]);
            let out = long(each(|k| d[k].max(0.0)));
            out + d[0].max(d[1]).max(d[2]).min(0.0)
        };
        let mut far = self.roof - p[2];
        far = far.min(boxed(p, [0.3, 1.0, self.dash - 0.5], [1.0, 0.3, 0.5]));
        if self.hood {
            // A half pipe lying ahead: round at the top, like a wheel, but deep.
            let q = [p[0], 0.0, p[2] - (self.dash - 0.02)];
            far = far.min((long(q) - 0.09).max((p[1] - 0.70).abs() - 0.10));
        }
        if let Some((top, r, lean)) = self.wheel {
            // In the wheel's own axes: its plane is the one to the side and up.
            let middle = less(top, up_by([0.0, 0.0, r + TUBE], -lean));
            let q = up_by(less(p, middle), lean);
            let ring = (q[0] * q[0] + q[2] * q[2]).sqrt() - r;
            far = far.min((ring * ring + q[1] * q[1]).sqrt() - TUBE);
            far = far.min(boxed(q, [0.0; 3], [0.06, 0.03, 0.06]));
            far = far.min(boxed(q, [0.0, 0.0, -0.02], [r, 0.01, 0.015]));
        }
        if let Some((c, r)) = self.fist {
            far = far.min(long(less(p, c)) - r);
        }
        far
    }
}

/// The rim's own half thickness (m).
const TUBE: f32 = 0.016;
const W: usize = 360;
const H: usize = 224;

/// The eyes `at` (from the eye point), looking `aside` (to the right) and `down` (degrees).
fn view(eye: V3, at: V3, aside: f32, down: f32) -> View {
    let (s, c) = aside.to_radians().sin_cos();
    let round = |v: V3| [v[0] * c + v[1] * s, v[1] * c - v[0] * s, v[2]];
    let axis = |v: V3| round(up_by(v, -down));
    View {
        turn: [
            axis([1.0, 0.0, 0.0]),
            axis([0.0, 1.0, 0.0]),
            axis([0.0, 0.0, 1.0]),
        ],
        at: each(|k| eye[k] + at[k]),
        eye,
        half: [1.27, 1.0225],
        shift: [0.0, -0.212],
        near: 0.05,
        size: [W as u32, H as u32],
    }
}

fn drawn(cabin: &Cabin, v: &View) -> Vec<f32> {
    let mut out = vec![0f32; W * H];
    for (i, o) in out.iter_mut().enumerate() {
        let way = v.way((i % W) as f32, (i / W) as f32);
        let n = long(way);
        let mut z = 0.05f32;
        for _ in 0..200 {
            let p = each(|k| v.at[k] - v.eye[k] + z * way[k]);
            let far = cabin.far(p);
            if far < 0.0003 {
                *o = v.near / z;
                break;
            }
            z += far / n;
            if z > 5.0 {
                break;
            }
        }
    }
    out
}

fn seen(cabin: &Cabin, v: &View) -> (Seen, Option<f32>) {
    look(
        &Depths {
            data: &drawn(cabin, v),
            pitch: W,
        },
        v,
    )
}

/// The top found, which must be the cabin's.
fn found(cabin: &Cabin, v: &View) -> V3 {
    let (s, _) = seen(cabin, v);
    let Seen::Rim { top, .. } = s else {
        panic!("{s:?}");
    };
    let real = cabin.wheel.unwrap().0;
    let off = less(less(top, v.eye), real);
    assert!(off[2].abs() < 0.006 && off[0].abs() < 0.01, "{off:?}");
    assert!(off[1].abs() < 0.03, "{off:?}");
    top
}

const O: V3 = [0.0; 3];

#[test]
fn a_wheel_is_found_where_it_is() {
    for (up, ahead, r, lean) in [
        (-0.055, 0.42, 0.18, 25.0),
        (0.01, 0.40, 0.19, 20.0),
        (-0.15, 0.44, 0.17, 30.0),
        (-0.03, 0.39, 0.21, 45.0),
    ] {
        let car = Cabin {
            wheel: Some(([0.02, ahead, up], r, lean)),
            ..CAR
        };
        found(&car, &view(O, O, 0.0, 8.0));
    }
    // (Told in the character's axes, from wherever its eye point is.)
    let eye = [0.03, -0.07, 0.48];
    let top = found(&CAR, &view(eye, O, 0.0, 5.0));
    assert!((top[2] - (0.48 - 0.055)).abs() < 0.004, "{top:?}");
}

/// The headset's own movement and the way it looks do not change what is found.
#[test]
fn the_head_may_be_anywhere_and_look_about() {
    for at in [[0.05, 0.03, 0.04], [-0.06, -0.05, -0.05]] {
        for (aside, down) in [(0.0, 0.0), (20.0, 10.0), (-25.0, 5.0), (0.0, 25.0)] {
            found(&CAR, &view(O, at, aside, down));
        }
    }
}

#[test]
fn a_look_to_a_side_or_back_is_not_read() {
    for aside in [80.0, -85.0, 180.0] {
        let v = view(O, O, aside, 0.0);
        assert!(v.part().is_none(), "{aside}");
        assert_eq!(seen(&CAR, &v), (Seen::Aside, None));
    }
}

#[test]
fn hands_on_the_rim_do_not_raise_it() {
    let v = view(O, O, 0.0, 8.0);
    let fist = |s: f32, up: f32| Cabin {
        fist: Some(([s, 0.41, -0.055 + up], 0.045)),
        ..CAR
    };
    // At ten o'clock, and at two: the top between is the rim's.
    for s in [-0.11, 0.11] {
        found(&fist(s, -0.02), &v);
    }
    // Right on its top: what is found, if anything, is the rim's top, not the hand's.
    for s in [-0.06, -0.03, 0.0, 0.02, 0.05] {
        let car = fist(s, -0.005);
        if let (Seen::Rim { .. }, _) = seen(&car, &v) {
            found(&car, &v);
        }
    }
}

#[test]
fn nothing_else_is_a_wheel() {
    let none = Cabin { wheel: None, ..CAR };
    for (hood, dash) in [(true, -0.16), (false, -0.16), (true, -0.05), (false, 0.02)] {
        let car = Cabin { hood, dash, ..none };
        for down in [0.0, 12.0] {
            let (s, _) = seen(&car, &view(O, O, 0.0, down));
            assert!(!matches!(s, Seen::Rim { .. }), "{hood} {dash}: {s:?}");
        }
    }
    // A hand held up before the dashboard.
    for (c, r) in [([0.0, 0.40, -0.05], 0.045), ([0.03, 0.45, 0.0], 0.06)] {
        let car = Cabin {
            fist: Some((c, r)),
            ..none
        };
        let (s, _) = seen(&car, &view(O, O, 0.0, 5.0));
        assert!(!matches!(s, Seen::Rim { .. }), "{s:?}");
    }
}

/// Edges given as they are: a straight one (a mirror, a phone), a small round thing, half an arc.
#[test]
fn only_a_wheels_arc_passes() {
    let arc = |from: i32, to: i32, r: f32| -> Vec<V3> {
        let s = (from..to).map(|i| i as f32 * 0.004);
        s.map(|s| [s, 0.42, (r * r - s * s).max(0.0).sqrt() - r])
            .collect()
    };
    assert!(matches!(
        rim(&arc(-26, 27, 0.19), [0.0; 3]),
        Seen::Rim { .. }
    ));
    // One side behind a hand: its top still inside what is seen, or not.
    assert!(matches!(
        rim(&arc(-4, 27, 0.19), [0.0; 3]),
        Seen::Rim { .. }
    ));
    assert_eq!(rim(&arc(4, 27, 0.19), [0.0; 3]), Seen::NotAWheel);
    assert_eq!(rim(&arc(-26, 27, 5.0), [0.0; 3]), Seen::NotAWheel);
    assert!(!matches!(
        rim(&arc(-15, 16, 0.07), [0.0; 3]),
        Seen::Rim { .. }
    ));
    assert_eq!(rim(&arc(-5, 6, 0.19), [0.0; 3]), Seen::Nothing);
    // (With a hand's width missing in the middle.)
    let mut gap = arc(-26, 27, 0.19);
    gap.retain(|p| p[0].abs() > 0.03);
    assert_eq!(rim(&gap, [0.0; 3]), Seen::NotAWheel);
    // How far ahead a wheel can be is from the eyes, wherever the seat is.
    let eyes = |y: f32| rim(&arc(-26, 27, 0.19), [0.0, y, 0.0]);
    assert!(matches!(eyes(0.10), Seen::Rim { .. }) && matches!(eyes(-0.20), Seen::Rim { .. }));
    assert!(eyes(0.20) == Seen::NotAWheel && eyes(-0.25) == Seen::NotAWheel);
    // Not before the driver: the passenger's side.
    assert!(!matches!(
        rim(&arc(-26, 27, 0.19), [0.45, 0.0, 0.0]),
        Seen::Rim { .. }
    ));
}

#[test]
fn the_roof_is_seen_too() {
    let v = view([0.0, 0.0, 0.5], [0.0, 0.0, -0.04], 0.0, 0.0);
    let (_, roof) = seen(&CAR, &v);
    assert!((roof.unwrap() - 0.70).abs() < 0.01, "{roof:?}");
    let open = Cabin { roof: 9.0, ..CAR };
    assert_eq!(seen(&open, &v).1, None);
}

/// The camera as the mod writes it: a car on a slope that heads anywhere.
#[test]
fn the_camera_is_turned_into_the_characters_axes() {
    let car_ahead = [0.6, 0.768, 0.2235];
    let k = long(car_ahead);
    let ahead = car_ahead.map(|v| v / k);
    let side = long([ahead[1], -ahead[0], 0.0]);
    let right = [ahead[1] / side, -ahead[0] / side, 0.0];
    let up = [
        right[1] * ahead[2],
        -right[0] * ahead[2],
        right[0] * ahead[1] - right[1] * ahead[0],
    ];
    let mut m = [0f32; 16];
    for i in 0..3 {
        (m[i], m[4 + i], m[8 + i]) = (right[i], ahead[i], up[i]);
    }
    let cam = Cam {
        eye: 0,
        fov_deg: 91.27,
        near: 0.05,
        far: 10_000.0,
        pose_seq: 2,
        m,
        aspect: 1.2418,
        shift: [0.0, -0.212],
    };
    let eye = [0.01, -0.07, 0.5];
    let moved = each(|k| 0.05 * up[k] + 0.02 * right[k]);
    let v = View::of(&cam, [1440, 896], [eye, moved, ahead, up]).unwrap();
    for (i, row) in v.turn.iter().enumerate() {
        for (k, x) in row.iter().enumerate() {
            assert!(
                (x - f32::from(u8::from(i == k))).abs() < 1e-3,
                "{:?}",
                v.turn
            );
        }
    }
    assert!(long(less(v.at, [0.03, -0.07, 0.55])) < 1e-3, "{:?}", v.at);
    assert!((v.half[1] - 1.0224).abs() < 1e-3 && (v.half[0] - 1.2697).abs() < 2e-3);
    // Axes that are none: nothing.
    assert!(View::of(&cam, [1440, 896], [eye, moved, ahead, ahead]).is_none());
    assert!(View::of(&cam, [0, 896], [eye, moved, ahead, up]).is_none());
}

/// On the software card: the mod asks, the depth of a frame it told of is copied out and looked at by
/// the thread, and the answer is in the block; asked again, the same memory is used.
#[test]
fn what_the_mod_asks_is_answered() {
    use crate::render::tests::{one_software_card, run, upload};
    use windows::core::w;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_FLOAT;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
    use windows::Win32::System::LibraryLoader::LoadLibraryW;

    let _one = one_software_card();
    let block: &'static mut [u32] = Box::leak(vec![0u32; SIZE / 4].into_boxed_slice());
    let b = block.as_mut_ptr() as usize;
    set_block(b);
    // Far from the numbers other tests give the cameras' block.
    let count = 0x7000_0003;
    let eye = [0.01, 0.02, 0.48];
    let moved = [0.0, 0.01, 0.03];
    let v = view(eye, moved, 0.0, 0.0);
    let mut m = [0f32; 16];
    (m[0], m[5], m[10], m[15]) = (1.0, 1.0, 1.0, 1.0);
    let cam = Cam {
        eye: 0,
        fov_deg: 2.0 * v.half[1].atan().to_degrees(),
        near: v.near,
        far: 10_000.0,
        pose_seq: 2,
        m,
        aspect: v.half[0] / v.half[1],
        shift: v.shift,
    };
    crate::cam::tests::told(count, &cam, [0; 4]);
    let slot = HEAD + (count as usize % SLOTS) * SLOT;
    let words = [eye, moved, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for (k, x) in words.iter().flatten().enumerate() {
        wr(b, slot + 4 + 4 * k, x.to_bits());
    }
    wr(b, slot, count);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let factory: IDXGIFactory4 = CreateDXGIFactory1().unwrap();
        let adapter: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
        let device = device.unwrap();
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let data: Vec<u8> = drawn(&CAR, &v)
            .iter()
            .flat_map(|d| d.to_le_bytes())
            .collect();
        let size = (W as u32, H as u32);
        let depth = Depth {
            tex: upload(
                &device,
                &queue,
                size.0,
                size.1,
                DXGI_FORMAT_R32_FLOAT,
                &data,
            ),
            serial: 1,
            size,
            used: size,
            made: Instant::now(),
            motion: None,
            jitter: [0.0; 2],
            mv_scale: [1.0; 2],
            frame: Some(crate::shm::GameFrame {
                count,
                ..Default::default()
            }),
        };
        let mut value = 0;
        let mut present = || {
            run(&device, &queue, |list| {
                record(&device, list, Some(&depth));
            });
            value += 1;
            queue.Signal(&fence, value).unwrap();
            sent(&fence, value);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(!wanted());
        present();
        assert!(WORK.lock().unwrap().buffer.is_none());
        for ask in [7, 8] {
            wr(b, ASK, ask);
            assert!(wanted());
            let until = Instant::now() + Duration::from_secs(20);
            while rd(b, ANSWER) != ask {
                assert!(Instant::now() < until, "not answered");
                present();
            }
            assert!(!wanted());
            let at = |off: usize| f32::from_bits(rd(b, off));
            assert_eq!(rd(b, 16), 1);
            assert!((at(28) - (0.48 - 0.055)).abs() < 0.006, "{}", at(28));
            assert!((at(32) - 0.68).abs() < 0.01, "{}", at(32));
            wr(b, 16, 0);
        }
    }
    set_block(0);
}

/// For the developer: `VR_WHEELS` names folders with dumps (dump.rs), `;` between them. The character's
/// axes are not in a dump: they are taken level and as the camera faces, turned by some steps.
#[test]
#[ignore]
fn wheels_in_dumps() {
    for dir in std::env::var("VR_WHEELS").unwrap().split(';') {
        let dir = std::path::PathBuf::from(dir);
        let info = std::fs::read_to_string(dir.join("estereo_info.txt")).unwrap();
        let get = |name: &str| {
            let line = info.lines().find_map(|l| l.strip_prefix(name));
            line.unwrap().trim_start_matches([' ', '=']).to_string()
        };
        let num = |name: &str| get(name).parse::<f32>().unwrap();
        let m = info
            .split("m: [")
            .nth(1)
            .unwrap()
            .split(']')
            .next()
            .unwrap();
        let m: Vec<f32> = m.split(',').map(|v| v.trim().parse().unwrap()).collect();
        let size = [num("depth_width") as u32, num("depth_height") as u32];
        let bytes = std::fs::read(dir.join(get("depth = "))).unwrap();
        let float = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let data: Vec<f32> = bytes.chunks_exact(4).map(float).collect();
        let mut cam = Cam {
            eye: 0,
            fov_deg: num("fov_deg"),
            near: 0.05,
            far: 10_000.0,
            pose_seq: 0,
            m: m.try_into().unwrap(),
            aspect: num("aspect"),
            shift: [num("shift_x"), num("shift_y")],
        };
        (cam.m[3], cam.m[7], cam.m[11], cam.m[15]) = (0.0, 0.0, 0.0, 1.0);
        for turn in [-20f32, -10.0, 0.0, 10.0, 20.0] {
            let to = cam.m[5].atan2(cam.m[4]) + turn.to_radians();
            let ahead = [to.cos(), to.sin(), 0.0];
            let v = View::of(&cam, size, [O, O, ahead, [0.0, 0.0, 1.0]]).unwrap();
            let picture = Depths {
                data: &data,
                pitch: size[0] as usize,
            };
            let start = Instant::now();
            let out = look(&picture, &v);
            println!(
                "{} {turn:4}: {out:?} in {:?}",
                dir.display(),
                start.elapsed()
            );
        }
    }
}
