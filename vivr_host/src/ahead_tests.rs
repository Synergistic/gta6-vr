//! The moved picture on made-up scenes: the step's clock, when nothing is moved, and the passes on the
//! software card against what the later picture really is.

use super::*;
use crate::render::tests::{download, one_software_card, upload};
use windows::core::w;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const NEAR: f32 = 0.05;
const FOV: f32 = 80.0;
/// A turn to the left by `deg` in the headset's axes.
fn left(deg: f32) -> [f32; 4] {
    let (s, c) = (deg.to_radians() * 0.5).sin_cos();
    [0.0, s, 0.0, c]
}

/// A picture with the body turned `body` degrees to the left and at `at`, and the head turned `head` degrees
/// and at `p` in the room. (The game: x right, y ahead, z up.)
fn picture(seq: u32, at: V3, body: f32, head: f32, p: V3) -> Seen {
    let (s, c) = (body + head).to_radians().sin_cos();
    let (bs, bc) = body.to_radians().sin_cos();
    // The head's place, turned with the body.
    let (x, y) = (p[0], -p[2]);
    let place = [
        at[0] + x * bc - y * bs,
        at[1] + x * bs + y * bc,
        at[2] + p[1],
    ];
    let cam = Cam {
        eye: 0,
        fov_deg: FOV,
        near: NEAR,
        far: 10_000.0,
        pose_seq: seq,
        m: [
            c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, place[0], place[1], place[2], 1.0,
        ],
        aspect: 1.5,
        shift: [0.0, -0.1],
    };
    Seen {
        cam,
        head: Pose { q: left(head), p },
        seq,
    }
}

/// Where the later camera is and its axes, back from its rows.
fn camera(pair: &Pair, later: &Later) -> (V3, M3) {
    let now = pair.now.axes();
    // (Each axis: what it is in this picture's axes, put in the world.)
    let axes: M3 = std::array::from_fn(|i| {
        std::array::from_fn(|k| (0..3).map(|j| later.rows[i][j] * now[j][k]).sum())
    });
    let back: V3 =
        std::array::from_fn(|k| (0..3).map(|i| later.rows[i][3] * axes[i][k]).sum::<f32>());
    (less(pair.now.place(), back), axes)
}

fn same(a: V3, b: V3, by: f32) -> bool {
    less(a, b).iter().all(|d| d.abs() < by)
}

#[test]
fn the_camera_goes_on_with_the_body_and_with_the_head_where_it_is() {
    // Walking, turning with the stick by 3 degrees a picture, and the head moving and turning by its own.
    let then = picture(100, [5.0, 7.0, 1.7], 30.0, 10.0, [0.10, 0.0, 0.20]);
    let now = picture(106, [5.1, 7.2, 1.7], 33.0, 14.0, [0.12, 0.01, 0.20]);
    let pair = Pair::of(then, now).unwrap();
    // Nothing later: the same camera and pose.
    let same_one = pair.later(0.0, now.head.p).unwrap();
    let (at, axes) = camera(&pair, &same_one);
    assert!(same(at, now.place(), 1e-4) && same_one.pose == now.head);
    assert!((0..3).all(|i| same(axes[i], now.axes()[i], 1e-5)));
    // All of the next picture, with the head 2 cm further forward: the picture's own turn of the head stays,
    // the body has gone on.
    let head = [0.13, 0.02, 0.18];
    let later = pair.later(1.0, head).unwrap();
    let (at, axes) = camera(&pair, &later);
    let want = picture(112, [5.2, 7.4, 1.7], 36.0, 14.0, head);
    // (The body turns round the head here, and round itself there: millimetres.)
    assert!(same(at, want.place(), 0.012), "{at:?} {:?}", want.place());
    assert!(
        (0..3).all(|i| same(axes[i], want.axes()[i], 1e-4)),
        "{axes:?}"
    );
    assert_eq!((later.pose.q, later.pose.p), (now.head.q, head));
    // Half of it is half the way.
    let half = pair.later(0.5, now.head.p).unwrap();
    assert!(same(
        camera(&pair, &half).1[0],
        picture(0, [0.0; 3], 34.5, 14.0, [0.0; 3]).axes()[0],
        1e-4
    ));
}

#[test]
fn only_the_head_turning_moves_nothing() {
    let then = picture(100, [5.0, 7.0, 1.7], 30.0, 10.0, [0.0; 3]);
    let now = picture(106, [5.0, 7.0, 1.7], 30.0, 25.0, [0.0; 3]);
    let pair = Pair::of(then, now).unwrap();
    let (at, axes) = camera(&pair, &pair.later(1.0, [0.0; 3]).unwrap());
    assert!(same(at, now.place(), 1e-4));
    assert!((0..3).all(|i| same(axes[i], now.axes()[i], 1e-5)));
    // Nor the noise of a body that stands.
    let now = picture(106, [5.0, 7.0, 1.7], 30.04, 10.0, [0.0; 3]);
    let pair = Pair::of(then, now).unwrap();
    let (_, axes) = camera(&pair, &pair.later(1.0, [0.0; 3]).unwrap());
    assert!((0..3).all(|i| same(axes[i], now.axes()[i], 1e-5)));
}

#[test]
fn nothing_is_told_over_a_jump() {
    let then = picture(100, [5.0, 7.0, 1.7], 30.0, 10.0, [0.0; 3]);
    let next = |f: &dyn Fn(&mut Seen)| {
        let mut n = picture(106, [5.1, 7.0, 1.7], 30.0, 10.0, [0.0; 3]);
        f(&mut n);
        Pair::of(then, n).err()
    };
    assert_eq!(next(&|_| {}), None);
    let snap = |n: &mut Seen| *n = picture(106, [5.1, 7.0, 1.7], 45.0, 10.0, [0.0; 3]);
    assert_eq!(next(&snap), Some("the body turned at once"));
    assert!(next(&|n| n.cam.m[12] += 3.0).is_some());
    assert!(next(&|n| n.cam.fov_deg = 60.0).is_some());
    assert!(next(&|n| n.cam.shift[1] = 0.0).is_some());
    assert!(next(&|n| n.cam.aspect = 0.0).is_some());
    assert!(next(&|n| n.cam.m[0] = f32::NAN).is_some());
    // The same picture again, one from before it, and a game that stood still.
    for seq in [100, 98, 200] {
        assert_eq!(next(&|n| n.seq = seq), Some("not two pictures in a row"));
    }
    // A head that jumped (a recentre), or no number.
    let now = picture(106, [5.1, 7.0, 1.7], 30.0, 10.0, [0.0; 3]);
    let pair = Pair::of(then, now).unwrap();
    assert!(pair.later(0.5, [0.0, 0.5, 0.0]).is_none());
    assert!(pair.later(0.5, [0.0, f32::NAN, 0.0]).is_none());
    assert!(pair.later(0.5, [0.0, 0.05, 0.0]).is_some());
}

/// Driving: the point the game counts places from moves on by 32 m, and the view grows wider as the head turns.
/// Neither is a jump.
#[test]
fn the_games_own_changes_are_no_jump() {
    let then = picture(100, [15.6, 7.0, 1.7], 30.0, 10.0, [0.0; 3]);
    let now = picture(106, [16.4, 7.5, 1.7], 30.0, 10.0, [0.0; 3]);
    let usual = Pair::of(then, now).unwrap();
    let mut far = now;
    far.cam.m[12] -= 32.0;
    let pair = Pair::of(then, far).unwrap();
    assert!((0..3).all(|k| same(
        [0, 1, 2].map(|i| pair.before[i][k]),
        [0, 1, 2].map(|i| usual.before[i][k]),
        1e-4
    )));
    assert!(same(pair.way, usual.way, 1e-4));
    // A wider view: what is seen in both is a part of another width in the one before.
    let mut wide = now;
    wide.cam.aspect = then.cam.aspect * 1.5;
    let pair = Pair::of(then, wide).unwrap();
    assert!((0..4).all(|k| (pair.before[0][k] - 1.5 * usual.before[0][k]).abs() < 1e-5));
    assert_eq!(pair.before[1..], usual.before[1..]);
}

/// Uneven numbers below 1, the same in every run.
fn noise(n: &mut u32) -> f32 {
    *n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*n >> 8) as f32 / (1 << 24) as f32
}

/// What a car that goes evenly does from one headset frame to the next, in parts of its true step (1: even), at
/// this many pictures a second, each shown 4 to 5 headset frames after it began.
fn steps(rate: f32, pictures: u32) -> Vec<f32> {
    let (mut c, mut n) = (Clock::default(), 7);
    let period = 90.0 / rate;
    let (mut shown, mut waiting, mut next) = (None, Vec::new(), 0);
    let mut places = Vec::new();
    for frame in 0..(pictures as f32 * period) as u32 {
        if next as f32 * period <= frame as f32 {
            // (The pose it is drawn with is the newest when it begins.)
            waiting.push((next, frame, frame + 4 + u32::from(noise(&mut n) < 0.3)));
            next += 1;
        }
        let now = 1000 + 2 * frame;
        waiting.retain(|(picture, pose, at)| {
            if *at <= frame && shown.is_none_or(|s| s < *picture) {
                c.picture(*picture, 1000 + 2 * pose, now);
                shown = Some(*picture);
            }
            *at > frame
        });
        if let Some(s) = shown {
            places.push((s as f32 + c.at(now).0) * period);
        }
    }
    places.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn a_car_goes_evenly_from_headset_frame_to_headset_frame() {
    for rate in [27.0, 33.0, 40.0, 42.0, 45.0, 49.5] {
        let steps = steps(rate, 400);
        let (least, most) = steps[120..]
            .iter()
            .fold((9f32, -9f32), |(a, b), s| (a.min(*s), b.max(*s)));
        println!("{rate} pictures a second: steps of {least:.2} to {most:.2}");
        // No stop, no step back, no jump.
        assert!(least > 0.6 && most < 1.4, "{rate}: {least} {most}");
    }
}

#[test]
fn a_hitch_is_taken_at_once_and_a_stop_begins_anew() {
    let mut c = Clock::default();
    assert_eq!(c.at(500), (0.0, 0.0));
    (0..100).for_each(|n| c.picture(n, 1000 + 6 * n, 1008 + 6 * n));
    let (period, lag) = c.pace();
    assert!(
        (period - 3.0).abs() < 0.05 && (lag - 4.0).abs() < 0.1,
        "{period} {lag}"
    );
    // As it is, a third and two thirds later; a picture that does not come is waited for at two pictures.
    let last = 1000 + 6 * 99;
    for (age, want) in [
        (4, 0.0),
        (5, 0.333),
        (6, 0.667),
        (30, AHEAD_MOST),
        (900, 0.0),
    ] {
        let (part, frames) = c.at(last + 2 * age);
        assert!((part - want).abs() < 0.03, "{age}: {part}");
        assert!((frames - want * 3.0).abs() < 0.1, "{age}: {frames}");
    }
    // One that took 9 headset frames, not 3: all of it is taken at once but the last one, of which 0.15 is (as
    // of any uneven count), so it stands 0.85 before its pose and is 8.15 after the one before.
    c.picture(100, last + 18, last + 26);
    let (part, _) = c.at(last + 26 + 6);
    assert!((part - (3.0 + 0.85) / 8.15).abs() < 0.03, "{part}");
    c.picture(101, last + 24, last + 32);
    let (part, _) = c.at(last + 34);
    assert!((part - (1.0 + 0.72) / 3.13).abs() < 0.03, "{part}");
    // The same one again changes nothing.
    let was = c.at(last + 36);
    c.picture(101, last + 24, last + 36);
    assert_eq!(c.at(last + 36), was);
    // One of long before, one of long after, and a game that stood still.
    for (stamp, seq, now) in [(90, 4000, 4008), (300, 9000, 9008)] {
        c.picture(stamp, seq, now);
        assert_eq!(c.at(now), (0.0, 0.0), "{stamp}");
    }
    c.picture(301, 9006, 9006 + 400);
    assert_eq!(c.at(9406), (0.0, 0.0));
}

// --- The passes ------------------------------------------------------------------------------------------

const W: usize = 360;
const H: usize = 240;
/// The depth, and what of it is in use.
const DW: usize = 200;
const DH: usize = 128;
const UW: usize = 180;
const UH: usize = 120;
const JITTER: [f32; 2] = [0.3, -0.2];

/// What is seen in a direction.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Thing {
    World,
    Board,
    Hand,
}

/// A wall 12 m ahead and the ground, a board 4 m away that goes to the right by itself, and a hand half a
/// metre from the head, which goes with it and sways. `t`: the time in pictures.
struct Scene;

thread_local! {
    /// How far the board goes in a picture, and half its width (metres, 18 points each).
    static BOARD_GOES: std::cell::Cell<f32> = const { std::cell::Cell::new(0.15) };
    static BOARD_HALF: std::cell::Cell<f32> = const { std::cell::Cell::new(0.4) };
}

impl Scene {
    fn board(t: f32) -> f32 {
        -0.45 + BOARD_GOES.get() * (t - 1.0)
    }

    /// In the head's axes (right, up).
    fn hand(t: f32) -> [f32; 2] {
        [0.16 + 0.03 * t, -0.12]
    }

    /// The point seen at `at` (parts of the picture) and what it is of.
    fn hit(seen: &Seen, t: f32, at: [f32; 2]) -> (V3, Thing) {
        let c = &seen.cam;
        let half = (FOV.to_radians() * 0.5).tan();
        let v = [
            (at[0] * 2.0 - 1.0 + c.shift[0]) * half * c.aspect,
            (1.0 - at[1] * 2.0 + c.shift[1]) * half,
        ];
        let [h, hy] = Self::hand(t);
        let axes = seen.axes();
        let out = |far: f32| -> V3 {
            std::array::from_fn(|k| {
                seen.place()[k] + far * (v[0] * axes[0][k] + v[1] * axes[1][k] - axes[2][k])
            })
        };
        if (v[0] * 0.5 - h).abs() < 0.07 && v[1] * 0.5 < hy {
            return (out(0.5), Thing::Hand);
        }
        let (o, d) = (seen.place(), less(out(1.0), seen.place()));
        if d[1] > 0.0 {
            let p = out((4.0 - o[1]) / d[1]);
            if (p[0] - Self::board(t)).abs() < BOARD_HALF.get() && (0.6..2.2).contains(&p[2]) {
                return (p, Thing::Board);
            }
        }
        let wall = if d[1] > 0.0 {
            (12.0 - o[1]) / d[1]
        } else {
            1e3
        };
        let ground = if d[2] < 0.0 { -o[2] / d[2] } else { 1e3 };
        (out(wall.min(ground)), Thing::World)
    }

    fn paint((p, what): (V3, Thing), t: f32) -> [f32; 3] {
        let wave = |v: f32| 0.5 + 0.5 * v.sin();
        match what {
            Thing::World => [0.0, 0.2 + 0.6 * wave(p[0] * 5.0), wave((p[2] + p[1]) * 4.0)],
            Thing::Board => [0.9, 0.5 * wave((p[0] - Self::board(t)) * 12.0), 0.1],
            Thing::Hand => [0.6, 0.6, 0.0],
        }
    }

    fn colors(seen: &Seen, t: f32) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..H {
            for x in 0..W {
                // (Soft edges, as DLSS leaves them.)
                let mut c = [0f32; 3];
                for i in 0..4 {
                    let part = [(i & 1) as f32 * 0.5 - 0.25, (i >> 1) as f32 * 0.5 - 0.25];
                    let at = [
                        (x as f32 + 0.5 + part[0]) / W as f32,
                        (y as f32 + 0.5 + part[1]) / H as f32,
                    ];
                    let p = Self::paint(Self::hit(seen, t, at), t);
                    (0..3).for_each(|k| c[k] += p[k] * 255.0 / 4.0);
                }
                out.extend(c.map(|v| v.round() as u8));
                out.push(255);
            }
        }
        out
    }

    fn point(x: usize, y: usize) -> [f32; 2] {
        [
            (x as f32 + 0.5 - JITTER[0]) / UW as f32,
            (y as f32 + 0.5 - JITTER[1]) / UH as f32,
        ]
    }

    /// Where a point is seen (parts of the picture) and near / distance.
    fn place(seen: &Seen, p: V3) -> ([f32; 2], f32) {
        let axes = seen.axes();
        let d = less(p, seen.place());
        let q = axes.map(|a| dot(a, d));
        let half = (FOV.to_radians() * 0.5).tan();
        let c = &seen.cam;
        (
            [
                0.5 + 0.5 * (q[0] / -q[2] / half / c.aspect - c.shift[0]),
                0.5 - 0.5 * (q[1] / -q[2] / half - c.shift[1]),
            ],
            NEAR / -q[2],
        )
    }

    /// The depth and the motion to the picture before, as DLSS gets them.
    fn depth(now: &Seen, t: f32, then: &Seen) -> (Vec<u8>, Vec<u8>) {
        let (mut depth, mut motion) = (Vec::new(), Vec::new());
        for y in 0..DH {
            for x in 0..DW {
                if x >= UW || y >= UH {
                    depth.extend([0; 4]);
                    motion.extend([0; 4]);
                    continue;
                }
                let at = Self::point(x, y);
                let (p, what) = Self::hit(now, t, at);
                depth.extend(Self::place(now, p).1.to_le_bytes());
                let mut old = p;
                match what {
                    Thing::World => {}
                    Thing::Board => old[0] += Self::board(t - 1.0) - Self::board(t),
                    Thing::Hand => {
                        // From the one head to the other.
                        let d = less(p, now.place());
                        let mut q = now.axes().map(|a| dot(a, d));
                        q[0] += Self::hand(t - 1.0)[0] - Self::hand(t)[0];
                        let a = then.axes();
                        old = std::array::from_fn(|k| {
                            then.place()[k] + (0..3).map(|i| q[i] * a[i][k]).sum::<f32>()
                        });
                    }
                }
                let was = Self::place(then, old).0;
                for (v, size) in [(was[0] - at[0], UW), (was[1] - at[1], UH)] {
                    motion.extend(half_of(v * size as f32).to_le_bytes());
                }
            }
        }
        (depth, motion)
    }
}

fn half_of(v: f32) -> u16 {
    let b = v.to_bits();
    let (sign, power, rest) = (
        (b >> 16) & 0x8000,
        (b >> 23 & 255) as i32 - 112,
        b >> 13 & 1023,
    );
    if power <= 0 {
        return sign as u16;
    }
    (sign | (power.min(30) as u32) << 10 | rest) as u16
}

struct Card {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    n: u64,
    ahead: Ahead,
    /// The number of the last picture shown as it was (`Ahead::draw`); the last moved picture's motion.
    shown: Option<u64>,
    motion: Vec<u8>,
}

impl Card {
    unsafe fn new() -> Card {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory4 =
            windows::Win32::Graphics::Dxgi::CreateDXGIFactory1().unwrap();
        let adapter: windows::Win32::Graphics::Dxgi::IDXGIAdapter =
            factory.EnumWarpAdapter().unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
        Card::on(device.unwrap())
    }

    unsafe fn on(device: ID3D12Device) -> Card {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap();
        Card {
            fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
            ahead: Ahead::now(&device, &queue),
            device,
            queue,
            n: 0,
            shown: None,
            motion: Vec::new(),
        }
    }

    unsafe fn frame(&self, seen: &Seen, t: f32, then: &Seen) -> Frame {
        let (depth, motion) = Scene::depth(seen, t, then);
        let small = |format, data: &[u8]| {
            upload(
                &self.device,
                &self.queue,
                DW as u32,
                DH as u32,
                format,
                data,
            )
        };
        let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
        Frame {
            tex: upload(
                &self.device,
                &self.queue,
                W as u32,
                H as u32,
                rgba,
                &Scene::colors(seen, t),
            ),
            slot: 0,
            fence_value: 0,
            serial: 1,
            width: W as u32,
            height: H as u32,
            format: rgba,
            head_driven: true,
            pose_seq: seen.seq,
            fov_deg: FOV,
            depth: Some(Depth {
                tex: small(DXGI_FORMAT_R32_FLOAT, &depth),
                serial: 1,
                size: (DW as u32, DH as u32),
                used: (UW as u32, UH as u32),
                made: std::time::Instant::now(),
                motion: Some(small(DXGI_FORMAT_R16G16_FLOAT, &motion)),
                jitter: JITTER,
                mv_scale: [1.0, 1.0],
                frame: None,
            }),
            ui: None,
            eye: 0,
            stamp: 1,
            cam: Some(seen.cam),
            aspect: 1.5,
            shift: seen.cam.shift,
        }
    }

    unsafe fn finish(&mut self) {
        self.n += 1;
        self.queue.Signal(&self.fence, self.n).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        self.fence.SetEventOnCompletion(self.n, event).unwrap();
        WaitForSingleObject(event, 20_000);
        assert!(self.fence.GetCompletedValue() >= self.n, "not finished");
    }

    /// The moved picture (of a dump).
    unsafe fn told(&mut self, frame: &Frame, pair: &Pair, later: &Later) -> Vec<u8> {
        self.moved(frame, pair, later).0
    }

    /// The moved picture and its depth.
    unsafe fn moved(&mut self, frame: &Frame, pair: &Pair, later: &Later) -> (Vec<u8>, Vec<f32>) {
        let made = self
            .ahead
            .draw(&self.queue, &self.fence, frame, pair, later, self.shown)
            .unwrap();
        self.finish();
        let depth = made.depth.as_ref().unwrap();
        let given = frame.depth.as_ref().unwrap();
        assert_eq!(depth.motion.is_some(), self.shown.is_some());
        assert_eq!(
            moved_from(depth.serial),
            Some(self.shown.unwrap_or(given.serial))
        );
        assert_eq!(moved_from(given.serial), None);
        assert_eq!((depth.used, depth.jitter), (given.used, given.jitter));
        let of = |t| download(&self.device, &self.queue, t, SHOWN);
        self.motion = depth.motion.as_ref().map_or(Vec::new(), of);
        let depth = of(&depth.tex);
        let (depth, _) = depth.as_chunks::<4>();
        (
            of(&made.tex),
            depth.iter().map(|b| f32::from_le_bytes(*b)).collect(),
        )
    }
}

fn off(a: &[u8], b: &[u8], i: usize) -> f32 {
    (0..3)
        .map(|k| f32::from(a[i * 4 + k].abs_diff(b[i * 4 + k])))
        .sum::<f32>()
        / 3.0
}

/// On the software card: the next picture told from the last one is much nearer to the real one than the last
/// one shown again is; what is held stays to the bit; the board is never seen twice.
#[test]
fn the_next_picture_is_told_from_the_last() {
    let _one = one_software_card();
    // Walking ahead and to the right, with the head turning.
    let at = |t: f32, head: f32| {
        picture(
            100 + (t * 6.0) as u32,
            [0.06 * t, 0.10 * t, 1.5],
            0.0,
            head,
            [0.0; 3],
        )
    };
    let (then, now) = (at(0.0, 0.0), at(1.0, 1.5));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let frame = card.frame(&now, 1.0, &then);
        let last = Scene::colors(&now, 1.0);
        let pair = Pair::of(then, now).unwrap();

        // None of it: the same picture and the same depth, to the bit.
        let (same, depth) = card.moved(&frame, &pair, &pair.later(0.0, [0.0; 3]).unwrap());
        let wrong = (0..W * H).filter(|i| off(&same, &last, *i) > 0.0).count();
        assert_eq!(wrong, 0, "{wrong} pixels moved with nothing to move them");
        let (real, _) = Scene::depth(&now, 1.0, &then);
        for y in 0..UH {
            for x in 0..UW {
                let i = y * DW + x;
                let d = f32::from_le_bytes(std::array::from_fn(|k| real[i * 4 + k]));
                assert_eq!(depth[i], d, "{x} {y}");
            }
        }

        // (Below 0: before the picture, as the clock asks for when one came early.)
        for part in [-0.5f32, 0.5, 1.0, 1.5] {
            let (made, depth) = card.moved(&frame, &pair, &pair.later(part, [0.0; 3]).unwrap());
            // (The head's turn is the headset's: the real one is that of the same turn.)
            let t = 1.0 + part;
            let real = Seen {
                cam: picture(0, [0.06 * t, 0.10 * t, 1.5], 0.0, 1.5, [0.0; 3]).cam,
                ..now
            };
            let want = Scene::colors(&real, t);
            let (mut sums, mut ghosts, mut hand) = ([[0f32; 3]; 2], 0, 0);
            for y in 4..H - 4 {
                for x in 4..W - 4 {
                    let i = y * W + x;
                    let part_of = |x: usize, y: usize| {
                        [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32]
                    };
                    let now_is = |x, y| Scene::hit(&now, 1.0, part_of(x, y)).1;
                    let around = [(x - 4, y), (x + 4, y), (x, y - 4), (x, y + 4), (x, y)];
                    let hands = around.iter().filter(|(x, y)| now_is(*x, *y) == Thing::Hand);
                    match hands.count() {
                        0 => {}
                        5 => {
                            // The hand stays as the game drew it.
                            hand += 1;
                            assert_eq!(off(&made, &last, i), 0.0, "{x} {y}");
                            continue;
                        }
                        _ => continue,
                    }
                    let will = |x, y| Scene::hit(&real, t, part_of(x, y)).1;
                    let k = match will(x, y) {
                        Thing::World => 0,
                        Thing::Board => 1,
                        Thing::Hand => continue,
                    };
                    sums[k][0] += 1.0;
                    sums[k][1] += off(&last, &want, i);
                    sums[k][2] += off(&made, &want, i);
                    // (The board is the only red there is but the hand.)
                    let none = around.iter().all(|(x, y)| will(*x, *y) == Thing::World);
                    ghosts += usize::from(none && made[i * 4] > 90);
                }
            }
            println!("part {part}: world and board (n, last, moved): {sums:?}, ghosts {ghosts}");
            assert!(hand > 500, "{hand}");
            for [n, last, moved] in sums {
                assert!(
                    n > 1000.0 && moved < last * 0.4,
                    "{} {}",
                    last / n,
                    moved / n
                );
                assert!(moved / n < 6.0, "{}", moved / n);
            }
            // (Further on than one picture a few pixels at a corner of the board's gap still are: 3 of 74000.)
            assert!(ghosts <= if part > 1.0 { 5 } else { 0 }, "{ghosts}");
            // The depth goes with the colours: the board's is where the board is.
            // (Further on than one picture its outermost point is not: the board grows as one comes nearer.)
            let mut agree = [0u32; 2];
            for y in 2..UH - 2 {
                for x in 2..UW - 2 {
                    let (p, what) = Scene::hit(&real, t, Scene::point(x, y));
                    let inner = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .iter()
                        .all(|(x, y)| Scene::hit(&real, t, Scene::point(*x, *y)).1 == Thing::Board);
                    if what == Thing::Board && (inner || part <= 1.0) {
                        let d = Scene::place(&real, p).1;
                        agree[0] += 1;
                        agree[1] += u32::from((depth[y * DW + x] - d).abs() < d * 0.1);
                    }
                }
            }
            assert!(agree[1] * 100 > agree[0] * 92, "{agree:?}");
        }
    }
}

/// On the software card: a car that passes close by goes on by nearly its own length. All of it is there,
/// at its place, its front too, and it is not seen where it was. (Of something much narrower than its way a tenth
/// can be missing: it is looked for at single points.)
#[test]
fn a_very_fast_thing_arrives_whole() {
    let _one = one_software_card();
    BOARD_GOES.set(2.2);
    BOARD_HALF.set(1.2);
    let at = |seq: u32| picture(seq, [0.0, 0.0, 1.5], 0.0, 0.0, [0.0; 3]);
    let (then, now) = (at(100), at(106));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let frame = card.frame(&now, 1.0, &then);
        let pair = Pair::of(then, now).unwrap();
        let later = pair.later(1.0, [0.0; 3]).unwrap();
        let (made, _) = card.moved(&frame, &pair, &later);
        let want = Scene::colors(&now, 2.0);
        // (The board is the only red there is but the hand.)
        let is = |x: usize, y: usize, t: f32| {
            let at = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
            Scene::hit(&now, t, at).1
        };
        let (mut there, mut arrived, mut near, mut left) = (0, 0, 0.0, 0);
        for y in 4..H - 4 {
            for x in 4..W - 4 {
                let around = [(x - 4, y), (x + 4, y), (x, y - 4), (x, y + 4), (x, y)];
                let all = |t: f32, what: Thing| around.iter().all(|(x, y)| is(*x, *y, t) == what);
                let i = y * W + x;
                let red = made[i * 4] > 150;
                if all(2.0, Thing::Board) {
                    there += 1;
                    arrived += usize::from(red);
                    near += off(&made, &want, i);
                } else if all(2.0, Thing::World) && all(1.0, Thing::Board) {
                    left += usize::from(red);
                }
            }
        }
        println!(
            "{arrived} of {there} arrived, off by {:.1}; {left} where it was",
            near / there as f32
        );
        assert!(
            there > 500 && arrived * 100 > there * 95,
            "{arrived} of {there}"
        );
        assert!(near / (there as f32) < 12.0, "{}", near / there as f32);
        assert_eq!(left, 0);
    }
}

/// On the software card: with `"all"` the hand goes on as well, and is then nearer to where it will be.
#[test]
fn with_all_the_hand_goes_on_too() {
    let _one = one_software_card();
    let at = |t: f32| {
        picture(
            100 + (t * 6.0) as u32,
            [0.06 * t, 0.1 * t, 1.5],
            0.0,
            0.0,
            [0.0; 3],
        )
    };
    let (then, now) = (at(0.0), at(1.0));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let frame = card.frame(&now, 1.0, &then);
        let pair = Pair::of(then, now).unwrap();
        let want = Scene::colors(&at(2.0), 2.0);
        let mut later = pair.later(1.0, [0.0; 3]).unwrap();
        // (Around where the hand is and will be.)
        let near_hand: Vec<usize> = (0..W * H)
            .filter(|i| {
                let p = [
                    ((i % W) as f32 + 0.5) / W as f32,
                    ((i / W) as f32 + 0.5) / H as f32,
                ];
                [1.0, 2.0]
                    .iter()
                    .any(|t| Scene::hit(&at(*t), *t, p).1 == Thing::Hand)
            })
            .collect();
        let [held, gone] = [true, false].map(|held| {
            later.held = held;
            let made = card.moved(&frame, &pair, &later).0;
            near_hand.iter().map(|i| off(&made, &want, *i)).sum::<f32>() / near_hand.len() as f32
        });
        println!("the hand: off by {held:.2} held, {gone:.2} going on");
        assert!(gone < held * 0.4, "{held} {gone}");
    }
}

/// On the software card: a motion that is not a number counts as none, and without any nothing is done.
#[test]
fn a_motion_that_is_no_number_moves_as_if_still() {
    let _one = one_software_card();
    let then = picture(100, [0.0, 0.0, 1.5], 0.0, 0.0, [0.0; 3]);
    let now = picture(106, [0.05, 0.05, 1.5], 0.0, 0.0, [0.0; 3]);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let mut frame = card.frame(&now, 1.0, &then);
        let pair = Pair::of(then, now).unwrap();
        let later = pair.later(1.0, [0.0; 3]).unwrap();
        let (_, depth) = card.moved(&frame, &pair, &later);
        // (Not a number, in both halves of every point.)
        let none = vec![0xFFu8; DW * DH * 4];
        let format = DXGI_FORMAT_R16G16_FLOAT;
        let bad = upload(
            &card.device,
            &card.queue,
            DW as u32,
            DH as u32,
            format,
            &none,
        );
        if let Some(d) = frame.depth.as_mut() {
            d.motion = Some(bad);
        }
        let (made, held) = card.moved(&frame, &pair, &later);
        assert!(held.iter().chain(&depth).all(|d| d.is_finite()));
        // The wall, which stands still, is where it was told to be without it.
        let real = Seen {
            cam: picture(0, [0.10, 0.10, 1.5], 0.0, 0.0, [0.0; 3]).cam,
            ..now
        };
        let want = Scene::colors(&real, 2.0);
        let wrong: f32 = (20..60)
            .flat_map(|y| (W - 100..W - 20).map(move |x| y * W + x))
            .map(|i| off(&made, &want, i))
            .sum();
        assert!(wrong / (40.0 * 80.0) < 4.0, "{wrong}");
        // Without motion at all nothing is given to the card.
        if let Some(d) = frame.depth.as_mut() {
            d.motion = None;
        }
        let r = card
            .ahead
            .draw(&card.queue, &card.fence, &frame, &pair, &later, None);
        assert!(r.is_err() && !card.ahead.dead);
    }
}

/// On the software card: the moved picture's own motion says where things were in the last picture, or in the
/// one before when that is the last that was shown itself. (`stereo_steady` follows it.)
#[test]
fn the_moved_picture_knows_where_it_was() {
    let _one = one_software_card();
    let at = |t: f32| {
        picture(
            100 + (t * 6.0) as u32,
            [0.06 * t, 0.1 * t, 1.5],
            0.0,
            0.0,
            [0.0; 3],
        )
    };
    let (then, now) = (at(0.0), at(1.0));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let mut frame = card.frame(&now, 1.0, &then);
        if let Some(d) = frame.depth.as_mut() {
            d.serial = 8;
        }
        let pair = Pair::of(then, now).unwrap();
        for (shown, back) in [(8, 1.0), (7, 0.0)] {
            card.shown = Some(shown);
            card.moved(&frame, &pair, &pair.later(0.5, [0.0; 3]).unwrap());
            let (real, old) = (at(1.5), at(back));
            let (mut n, mut good) = ([0; 2], [0; 2]);
            for y in 2..UH - 2 {
                for x in 2..UW - 2 {
                    let here = Scene::point(x, y);
                    let (mut p, what) = Scene::hit(&real, 1.5, here);
                    let k = match what {
                        Thing::World => 0,
                        Thing::Board => 1,
                        Thing::Hand => continue,
                    };
                    if k == 1 {
                        p[0] += Scene::board(back) - Scene::board(1.5);
                    }
                    let was = Scene::place(&old, p).0;
                    let m = [0, 2].map(|b| {
                        let i = (y * DW + x) * 4 + b;
                        of_half(u16::from_le_bytes([card.motion[i], card.motion[i + 1]]))
                    });
                    let off = [
                        (was[0] - here[0]) * UW as f32 - m[0],
                        (was[1] - here[1]) * UH as f32 - m[1],
                    ];
                    n[k] += 1;
                    good[k] += i32::from(off.iter().all(|v| v.abs() < 0.3));
                }
            }
            println!("motion to {shown}: {good:?} of {n:?} points");
            assert!((0..2).all(|k| n[k] > 300 && good[k] * 100 > n[k] * 90));
        }
        // Too long ago: none, and the steadying begins anew.
        let later = pair.later(0.5, [0.0; 3]).unwrap();
        let made = card
            .ahead
            .draw(&card.queue, &card.fence, &frame, &pair, &later, Some(2));
        assert!(made.unwrap().depth.unwrap().motion.is_none());
        card.finish();
    }
}

fn of_half(h: u16) -> f32 {
    let (power, rest) = (i32::from(h >> 10 & 31), f32::from(h & 1023) / 1024.0);
    let v = match power {
        0 => rest * 2f32.powi(-14),
        _ => (1.0 + rest) * 2f32.powi(power - 15),
    };
    if h >> 15 != 0 {
        -v
    } else {
        v
    }
}

/// A picture of a dump (`dump.rs`, `burst.rs`): its info and its files by their names in there.
struct Dumped {
    info: String,
    dir: std::path::PathBuf,
}

impl Dumped {
    fn open(dir: std::path::PathBuf) -> Option<Dumped> {
        let info = std::fs::read_to_string(dir.join("estereo_info.txt")).ok()?;
        Some(Dumped { info, dir })
    }

    fn file(&self, key: &str) -> Vec<u8> {
        let mut lines = self.info.lines().filter_map(|l| l.split_once(" = "));
        let (_, name) = lines.find(|(k, _)| *k == key).expect(key);
        std::fs::read(self.dir.join(name)).unwrap()
    }

    fn number(&self, key: &str) -> f32 {
        crate::render::tests::info_value(&self.info, key).expect(key)
    }

    /// The numbers after `key` in the line of `line`.
    fn numbers(&self, line: &str, key: &str) -> Vec<f32> {
        let l = self.info.lines().find(|l| l.starts_with(line)).expect(line);
        let from = l.find(key).expect(key) + key.len();
        let end = |c: char| !(c.is_ascii_digit() || "-+.e, Naif[".contains(c));
        l[from..]
            .split(|c| end(c) || c == ']')
            .next()
            .unwrap()
            .split([',', '[', ' '])
            .filter_map(|v| v.parse().ok())
            .collect()
    }

    /// The camera and the head pose it was made from. Where that is not told (only a burst does), a head that
    /// did all that the camera did, the body standing; `room`: how that stands in the world.
    fn seen(&self, seq: u32, room: Option<&M3>) -> Seen {
        let of = |key| self.numbers("depth_camera", key)[0];
        let mut m: [f32; 16] = self.numbers("depth_camera", " m: [").try_into().unwrap();
        // (As `cam::lookup` has them now.)
        (m[3], m[7], m[11], m[15]) = (0.0, 0.0, 0.0, 1.0);
        let shift = self.numbers("depth_camera", "shift: [");
        let cam = Cam {
            eye: 0,
            fov_deg: of("fov_deg: "),
            near: of("near: "),
            far: of("far: "),
            pose_seq: seq,
            m,
            aspect: of(" aspect: "),
            shift: [shift[0], shift[1]],
        };
        let mut seen = Seen {
            cam,
            head: Pose::IDENTITY,
            seq,
        };
        if self.info.contains("\nhead_turn = ") {
            seen.seq = self.number("pose_seq") as u32;
            seen.head = Pose {
                q: self.numbers("head_turn", "[").try_into().unwrap(),
                p: self.numbers("head_place", "[").try_into().unwrap(),
            };
            return seen;
        }
        let own = seen.axes();
        let room = |v: V3| times(room.unwrap_or(&own), v);
        let [x, y, z] = own.map(room);
        let w = (1.0 + x[0] + y[1] + z[2]).max(1e-6).sqrt() * 0.5;
        seen.head = Pose {
            q: [
                (y[2] - z[1]) / (4.0 * w),
                (z[0] - x[2]) / (4.0 * w),
                (x[1] - y[0]) / (4.0 * w),
                w,
            ],
            p: room(seen.place()),
        };
        seen
    }
}

/// On this PC's card, without the game: `cargo test --release ahead_dumps -- --ignored --nocapture`, with
/// `VR_DUMPS` the folders (between `;`) of three pictures in a row (`a`, `b`, `c`: `vivr_host.dump2`) or of a
/// burst (`vivr_host.dump24`: every three in a row). The third told from the second, against the real one and
/// against the second shown again; and what the passes take.
/// `VR_ALL`: as with `"all"`.
/// `VR_OUT`: a folder for the told pictures.
#[test]
#[ignore]
fn ahead_dumps() {
    let out = std::env::var("VR_OUT").ok().map(std::path::PathBuf::from);
    let mut threes = Vec::new();
    for dir in std::env::var("VR_DUMPS").unwrap().split(';') {
        let dir = std::path::PathBuf::from(dir);
        let of = dir.file_name().unwrap().to_string_lossy().into_owned();
        threes.push((of.clone(), ["a", "b", "c"].map(|n| dir.join(n))));
        for n in 0..crate::burst::COUNT - 2 {
            let three = [0, 1, 2].map(|k| dir.join(format!("{:02}", n + k)));
            threes.push((format!("{of}-{:02}", n + 2), three));
        }
    }
    // (Of a long recording only each `VR_EVERY`th.)
    let every = std::env::var("VR_EVERY").map_or(1, |v| v.parse().unwrap());
    for (name, three) in threes.into_iter().step_by(every) {
        let [Some(a), Some(b), Some(c)] = three.map(Dumped::open) else {
            continue;
        };
        if a.info.contains("\nstamp = ") {
            let [x, y, z] = [&a, &b, &c].map(|d| d.number("stamp"));
            if y - x != 1.0 || z - y != 1.0 {
                println!("{name}: the game drew others in between");
                continue;
            }
        }
        let sa = a.seen(100, None);
        let room = sa.axes();
        let (sb, sc) = (b.seen(106, Some(&room)), c.seen(112, Some(&room)));
        let pair = match Pair::of(sa, sb) {
            Ok(p) => p,
            Err(why) => {
                println!("{name}: {why}");
                continue;
            }
        };
        let Some(mut later) = pair.later(1.0, sc.head.p) else {
            println!("{name}: the head's place jumped");
            continue;
        };
        later.held = std::env::var_os("VR_ALL").is_none();
        let (w, h) = (
            b.number("color_width") as u32,
            b.number("color_height") as u32,
        );
        let (dw, dh) = (
            b.number("depth_width") as u32,
            b.number("depth_height") as u32,
        );
        let used = (
            b.number("depth_used_width") as u32,
            b.number("depth_used_height") as u32,
        );
        let jitter = b.numbers("jitter", "[");
        // SAFETY: Direct3D 12 calls on objects made here.
        unsafe {
            LoadLibraryW(w!("d3d12.dll")).unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
            let start = std::time::Instant::now();
            let mut card = Card::on(device.unwrap());
            println!("shaders made in {:.1?}", start.elapsed());
            let up = |w, h, f, d: &[u8]| upload(&card.device, &card.queue, w, h, f, d);
            let last = b.file("color");
            let format = DXGI_FORMAT(b.number("color_format") as i32);
            let frame = Frame {
                tex: up(w, h, format, &last),
                slot: 0,
                fence_value: 0,
                serial: 1,
                width: w,
                height: h,
                format,
                head_driven: true,
                pose_seq: 106,
                fov_deg: sb.cam.fov_deg,
                depth: Some(Depth {
                    tex: up(dw, dh, DXGI_FORMAT_R32_FLOAT, &b.file("depth")),
                    serial: 1,
                    size: (dw, dh),
                    used,
                    made: std::time::Instant::now(),
                    motion: Some(up(dw, dh, DXGI_FORMAT_R16G16_FLOAT, &b.file("motion"))),
                    jitter: [jitter[0], jitter[1]],
                    mv_scale: [1.0, 1.0],
                    frame: None,
                }),
                ui: None,
                eye: 0,
                stamp: 1,
                cam: Some(sb.cam),
                aspect: sb.cam.aspect,
                shift: sb.cam.shift,
            };
            let mut made = Vec::new();
            for _ in 0..20 {
                made = card.told(&frame, &pair, &later);
            }
            let mut took: Vec<[f64; 4]> = (0..16)
                .filter_map(|n| card.ahead.timer.made().and_then(|t| t.of(n)))
                .collect();
            took.sort_by(|a, b| a.iter().sum::<f64>().total_cmp(&b.iter().sum()));
            let want = c.file("color");
            // The real one has turned on with the head: where it shows what the told one does.
            // (Of the head alone: the told one has the body's own turn in it.)
            let back = seen_from(&sc.head_axes(), &sb.head_axes(), [0.0; 3]);
            let half = (sb.cam.fov_deg.to_radians() * 0.5).tan();
            let extent = [half * view_aspect(sb.cam.aspect, used.0, used.1), half];
            let lens = sb.cam.shift;
            let depths = c.file("depth");
            let z = |x: u32, y: u32| {
                let i = ((y.min(used.1 - 1) * dw + x.min(used.0 - 1)) * 4) as usize;
                f32::from_le_bytes(depths[i..i + 4].try_into().unwrap())
            };
            let read = |p: &[u8], x: f32, y: f32, k: usize| {
                let (fx, fy) = (x.fract(), y.fract());
                let at = |x: u32, y: u32| f32::from(p[((y * w + x) * 4) as usize + k]);
                let (x, y) = (x as u32, y as u32);
                let top = at(x, y) * (1.0 - fx) + at(x + 1, y) * fx;
                let low = at(x, y + 1) * (1.0 - fx) + at(x + 1, y + 1) * fx;
                top * (1.0 - fy) + low * fy
            };
            // All, and beside edges of the depth: how many, the second again, the told one.
            let mut sums = [[0f64; 3]; 2];
            for y in (0..h).step_by(2) {
                for x in (0..w).step_by(2) {
                    let u = [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32];
                    let v = [
                        (u[0] * 2.0 - 1.0 + lens[0]) * extent[0],
                        (1.0 - u[1] * 2.0 + lens[1]) * extent[1],
                        -1.0,
                    ];
                    let q = back.map(|r| dot([r[0], r[1], r[2]], v));
                    let p = [
                        (0.5 + 0.5 * (q[0] / -q[2] / extent[0] - lens[0])) * w as f32 - 0.5,
                        (0.5 - 0.5 * (q[1] / -q[2] / extent[1] - lens[1])) * h as f32 - 0.5,
                    ];
                    if p[0] < 4.0 || p[1] < 4.0 || p[0] > w as f32 - 6.0 || p[1] > h as f32 - 6.0 {
                        continue;
                    }
                    let off = |p8: &[u8]| {
                        (0..3)
                            .map(|k| {
                                let t = f32::from(want[((y * w + x) * 4) as usize + k]);
                                f64::from((read(p8, p[0], p[1], k) - t).abs())
                            })
                            .sum::<f64>()
                            / 3.0
                    };
                    let (e0, e1) = (off(&last), off(&made));
                    let (dx, dy) = (x * used.0 / w, y * used.1 / h);
                    let around = [(0, 0), (2, 0), (0, 2), (2, 2)]
                        .map(|(i, j)| z((dx + i).saturating_sub(1), (dy + j).saturating_sub(1)));
                    let (lo, hi) = around
                        .iter()
                        .fold((1f32, 0f32), |(l, h), z| (l.min(*z), h.max(*z)));
                    for (n, so) in [true, hi > lo * 1.1 + 1e-6].into_iter().enumerate() {
                        if so {
                            sums[n][0] += 1.0;
                            sums[n][1] += e0;
                            sums[n][2] += e1;
                        }
                    }
                }
            }
            let mean = |s: [f64; 3]| format!("{:.2} -> {:.2}", s[1] / s[0], s[2] / s[0]);
            println!(
                "{name} {w}x{h}: off from the real one: {}, at edges {}; card {:.3?} ms (the middle of {})",
                mean(sums[0]),
                mean(sums[1]),
                took.get(took.len() / 2),
                took.len()
            );
            if let Some(out) = &out {
                std::fs::create_dir_all(out).unwrap();
                for (what, p) in [("last", &last), ("told", &made), ("real", &want)] {
                    let path = out.join(format!("{name}_{what}.bmp"));
                    crate::render::tests::write_bmp(&path, w, h, p);
                }
            }
        }
    }
}
