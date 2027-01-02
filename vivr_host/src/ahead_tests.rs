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

/// The stick held to a side, as fast as the game turns (run 46: 6.6 to 9.5 degrees a picture), with the head
/// turning the same way: pictures in between all through it, and none over a snap turn.
#[test]
fn a_fast_turn_that_goes_on_is_no_jump() {
    let at =
        |n: u32, body: f32, head: f32| picture(100 + 6 * n, [5.0, 7.0, 1.7], body, head, [0.0; 3]);
    let on = |a: [f32; 3], head: f32| {
        let s = [0, 1, 2].map(|n| at(n, a[n as usize], head * n as f32));
        Pair::of(s[1], s[2]).or_else(|_| Pair::going_on(s[0], s[1], s[2]))
    };
    for steps in [[0.0, 7.0, 15.5], [0.0, -9.5, -19.0], [0.0, 13.0, 27.0]] {
        for head in [0.0, 5.0, 9.0] {
            let pair = on(steps, head).unwrap();
            // (Half a picture later: no more than 9 degrees are told.)
            let want = (steps[2] - steps[1]) * 0.5;
            let now = at(2, steps[2], 2.0 * head);
            let (_, axes) = camera(&pair, &pair.later(0.5, [0.0; 3]).unwrap());
            let next = at(3, steps[2] + want, 2.0 * head);
            assert!(
                (0..3).all(|i| same(axes[i], next.axes()[i], 1e-3)),
                "{steps:?} {head}"
            );
            assert_eq!(pair.head(), now.head.p);
            let late = pair.later(2.0, [0.0; 3]).unwrap();
            let most = at(3, steps[2] + 9f32.copysign(want), 2.0 * head);
            assert!(same(camera(&pair, &late).1[0], most.axes()[0], 1e-3));
        }
    }
    // One picture alone, one the other way, one that turned little before, and one too fast to be true.
    for steps in [
        [0.0, 0.0, 15.0],
        [0.0, 10.0, 0.0],
        [0.0, 3.0, 13.0],
        [0.0, 30.0, 60.0],
    ] {
        assert!(on(steps, 0.0).is_err(), "{steps:?}");
    }
}

/// A car at 60 m/s and more goes over 2.5 m from one picture to the next: that is no jump when it did so before.
#[test]
fn a_very_fast_car_goes_on() {
    let on = |y: [f32; 3], frames: [u32; 2]| {
        let seq = [100, 100 + 2 * frames[0], 100 + 2 * (frames[0] + frames[1])];
        let s: [Seen; 3] =
            std::array::from_fn(|n| picture(seq[n], [5.0, y[n], 1.7], 0.0, 0.0, [0.0; 3]));
        assert!(Pair::of(s[1], s[2]).is_err());
        Pair::fast(s[0], s[1], s[2]).map(|p| (p, s[2].place()))
    };
    // Steady, one headset frame more or less for a picture, and over the game's own jump of all places.
    for (y, frames) in [
        ([0.0, 2.7, 5.4], [4, 4]),
        ([0.0, 2.1, 4.9], [3, 4]),
        ([0.0, 4.0, 8.2], [4, 4]),
        ([0.0, 2.7, 37.4], [4, 4]),
    ] {
        let (pair, now) = on(y, frames).unwrap();
        let (at, _) = camera(&pair, &pair.later(0.5, [0.0; 3]).unwrap());
        let step = cam::way(&[0.0; 16], &{
            let mut m = [0.0; 16];
            m[13] = y[2] - y[1];
            m
        });
        assert!(
            same(at, [now[0], now[1] + 0.5 * step[1], now[2]], 2e-3),
            "{y:?}"
        );
    }
    // A cut to another place: from standing, the other way, and too far for anything that drives.
    for y in [[0.0, 0.0, 3.0], [0.0, 3.0, 0.0], [0.0, 6.0, 12.0]] {
        assert!(on(y, [4, 4]).is_err(), "{y:?}");
    }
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

/// How far (degrees) what stands still goes by in the eyes from each headset frame to the next, the body turning
/// by `steps` from picture to picture at 32 a second and the head by `head` a headset frame: the told picture's
/// camera, with the head where it is by then, as the headset shows it.
fn turning(steps: impl Fn(u32) -> f32, head: f32) -> Vec<f32> {
    let (mut c, mut n) = (Clock::default(), 7);
    let period = 90.0 / 32.0;
    let (mut shown, mut waiting, mut next) = (None::<(u32, Seen, Seen)>, Vec::new(), 0u32);
    let (mut body, mut last) = (0.0, None);
    let mut ways = Vec::new();
    let yaw = |m: V3| m[1].atan2(m[0]).to_degrees();
    for frame in 0..600u32 {
        if next as f32 * period <= frame as f32 {
            body += steps(next);
            let now = picture(
                1000 + 2 * frame,
                [0.0; 3],
                body,
                head * frame as f32,
                [0.0; 3],
            );
            let late = frame + 4 + u32::from(noise(&mut n) < 0.3);
            waiting.push((next, last.replace(now), now, late));
            next += 1;
        }
        let now = 1000 + 2 * frame;
        waiting.retain(|(picture, then, seen, at)| {
            if *at <= frame && shown.is_none_or(|s| s.0 < *picture) {
                c.picture(*picture, seen.seq, now);
                shown = then.map(|then| (*picture, then, *seen));
            }
            *at > frame
        });
        if let Some((_, then, seen)) = shown {
            let pair = Pair::of(then, seen).unwrap();
            let later = pair.later(c.at(now).0, [0.0; 3]).unwrap();
            // (Shown to the pose it was drawn with, the headset turns it on to the head's own.)
            let to = head * frame as f32 - (seen.seq - 1000) as f32 * 0.5 * head;
            ways.push(yaw(camera(&pair, &later).1[0]) + to);
        }
    }
    let step = |w: &[f32]| (w[1] - w[0] + 540.0).rem_euclid(360.0) - 180.0;
    ways.windows(2).skip(200).map(step).collect()
}

/// Run 46's question: the stick turns the body and the head turns too. The two add up in every headset frame,
/// the head's at once, with no step where a picture of the game comes, if the body's steps are even. (As long as
/// each step was the time of its own call, 27 to 36 ms, the same turn went by in jerks.)
#[test]
fn the_sticks_turn_and_the_heads_add_up_evenly() {
    let each = 100.0 / 90.0;
    let off = |ways: &[f32], head: f32| {
        ways.iter()
            .map(|w| (w - each - head).abs())
            .fold(0.0, f32::max)
    };
    for head in [0.0, 0.7, -0.7, -each] {
        let even = turning(|_| 100.0 / 32.0, head);
        assert!(
            off(&even, head) < 0.15 * each,
            "{head}: {}",
            off(&even, head)
        );
        let calls = [27.0, 35.5, 31.0, 29.5, 33.2];
        let uneven = turning(|n| 0.1 * calls[n as usize % 5], head);
        println!(
            "head {head}: off by {:.2} of {each:.2} degrees at most with even steps, {:.2} with the calls' own",
            off(&even, head),
            off(&uneven, head)
        );
        assert!(off(&uneven, head) > 2.0 * off(&even, head));
    }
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

/// (0.5.129) As `steps`, with a clock that waits in the headset frames that `on` says: where the car is then (in
/// headset frames of its way), the same without waiting, how long it waits, and that both show the head at one moment.
fn waited(rate: f32, pictures: u32, on: impl Fn(u32) -> bool) -> Vec<[f32; 3]> {
    let (mut c, mut plain, mut n) = (Clock::default(), Clock::default(), 7);
    let period = 90.0 / rate;
    let (mut shown, mut waiting, mut next) = (None, Vec::new(), 0);
    let mut places = Vec::new();
    for frame in 0..(pictures as f32 * period) as u32 {
        if next as f32 * period <= frame as f32 {
            waiting.push((next, frame, frame + 4 + u32::from(noise(&mut n) < 0.3)));
            next += 1;
        }
        let now = 1000 + 2 * frame;
        c.wait_for(on(frame));
        waiting.retain(|(picture, pose, at)| {
            if *at <= frame && shown.is_none_or(|s| s < *picture) {
                c.picture(*picture, 1000 + 2 * pose, now);
                plain.picture(*picture, 1000 + 2 * pose, now);
                shown = Some(*picture);
            }
            *at > frame
        });
        if let Some(s) = shown {
            let (is, was) = (c.at(now), plain.at(now));
            assert_eq!(is.1, was.1, "{rate}, {frame}: the head's moment");
            let place = |part: f32| (s as f32 + part) * period;
            places.push([place(is.0), place(was.0), c.waited()]);
        }
    }
    places
}

/// Waiting comes and goes little by little: the world never stops, steps back or jumps, and once it waits what is
/// shown is about always between two pictures. The head's moment is the same all the while.
#[test]
fn the_world_waits_and_the_head_does_not() {
    for rate in [18.0, 27.0, 33.0, 40.0, 45.0, 60.0] {
        let period = 90.0 / rate;
        let places = waited(rate, 500, |frame| (400..650).contains(&frame));
        for (i, w) in places.windows(2).enumerate().skip(300) {
            let (step, wait) = (w[1][0] - w[0][0], w[1][2] - w[0][2]);
            assert!(wait.abs() <= 0.1001, "{rate}, {i}: {wait}");
            assert!(step > 0.45 && step < 1.55, "{rate}, {i}: {step}");
        }
        let late = &places[480..600];
        let by = late.iter().map(|p| p[1] - p[0]).sum::<f32>() / late.len() as f32;
        println!("{rate} pictures a second: {by:.2} headset frames late, of {period:.2}");
        assert!((by - (period - 1.0)).abs() < 0.25, "{rate}: {by}");
        // (Before, and long after: as if it had never been.)
        for p in places[..300].iter().chain(&places[places.len() - 10..]) {
            assert_eq!(p[0], p[1]);
        }
    }
}

/// A picture that takes twice as long: what is shown runs on past the last one, and goes on from there when it comes.
#[test]
fn a_late_picture_is_told_as_without_waiting() {
    let mut c = Clock::default();
    // (Each is shown 4 headset frames after its pose; number 100 was drawn 3 later than it should be.)
    let pose = |n: u32| 1000 + 6 * (n + u32::from(n >= 100));
    let (mut n, mut last, mut most, mut least) = (0, None::<f32>, 0.0f32, 9.0f32);
    let mut ran_on = 0;
    for now in (1008..1000 + 6 * 110).step_by(2) {
        c.wait_for(true);
        while now >= pose(n + 1) + 8 {
            n += 1;
            c.picture(n, pose(n), now);
        }
        if n == 0 {
            continue;
        }
        let part = c.at(now).0;
        // (From the picture before it, or on by as much again.)
        let far = (pose(n) - pose(n - 1)) as f32 / 2.0;
        let place = (pose(n) - 1000) as f32 / 2.0 + part * far;
        if let Some(was) = last.filter(|_| n >= 60) {
            (most, least) = (most.max(place - was), least.min(place - was));
            // (A little past it a few more times: the line comes back to the pictures slowly.)
            ran_on += u32::from(part > 0.3);
        }
        last = Some(place);
    }
    println!("steps of {least:.2} to {most:.2}, {ran_on} past the newest picture");
    assert!(least > 0.5 && most < 1.9, "{least} {most}");
    assert!((2..=4).contains(&ran_on), "{ran_on}");
}

/// The head poses of pictures (headset frames) and when each came, in a fast look up and down (run 63, updown_2): the
/// game's queue grew shorter, and they came 4 headset frames sooner after their pose, from one to the next.
const SOONER: [[u32; 2]; 24] = [
    [0, 5],
    [3, 8],
    [7, 11],
    [10, 15],
    [13, 18],
    [16, 21],
    [19, 25],
    [22, 28],
    [26, 32],
    [29, 35],
    [33, 39],
    [37, 42],
    [40, 44],
    [44, 47],
    [47, 50],
    [51, 52],
    [54, 56],
    [58, 59],
    [61, 62],
    [64, 65],
    [67, 68],
    [69, 71],
    [71, 73],
    [74, 75],
];

/// What `Session` shows of pictures, each with its head pose and when it came (headset frames): how many were never shown,
/// headset frames in which the world stood or went by two or more, and all.
fn come(all: &[[u32; 2]]) -> [u32; 4] {
    let (seq, came) = (
        |n: usize| 1000 + 2 * all[n][0],
        |n: usize| 1000 + 2 * all[n][1],
    );
    let mut c = Clock {
        even: true,
        ..Default::default()
    };
    let (mut kept, mut put_off, mut next) = (None, 0, 0);
    let (mut last, mut counts) = (None::<f32>, [0; 4]);
    for now in (came(0)..came(all.len() - 1)).step_by(2) {
        c.wait_for(kept.is_some());
        let was = next;
        while next + 1 < all.len() && came(next + 1) <= now {
            next += 1;
        }
        if kept != Some(was) {
            counts[0] += (next - was) as u32;
        } else {
            counts[0] += (next - was).saturating_sub(1) as u32;
        }
        if kept != Some(next) {
            let stays = put_off < 3 && c.early(next as u32, seq(next), came(next), now);
            put_off = if stays { put_off + 1 } else { 0 };
            if !stays {
                c.picture(next as u32, seq(next), came(next));
                kept = Some(next);
            }
        }
        let Some(n) = kept.filter(|n| *n > 40) else {
            continue;
        };
        let far = (seq(n) - seq(n - 1)) as f32 / 2.0;
        let world = seq(n) as f32 / 2.0 + c.at(now).0 * far;
        if let Some(was) = last {
            counts[1] += u32::from(world - was < 0.15);
            counts[2] += u32::from(world - was > 1.85);
            counts[3] += 1;
        }
        last = Some(world);
    }
    counts
}

/// All are shown where the game's queue grows shorter, for good (`SOONER`) or now and then (5 headset frames older for
/// 14 pictures of 64, at 33 a second), and when it does so the world hardly stands or jumps.
#[test]
fn pictures_that_come_sooner_are_all_shown() {
    let first = (0..60).map(|n| [3 * n, 3 * n + 5]);
    let amid = SOONER.iter().map(|p| p.map(|f| f + 180));
    let then = (0..60).map(|n| [257 + 3 * n, 259 + 3 * n]);
    let once: Vec<[u32; 2]> = first.chain(amid).chain(then).collect();
    let uneven = |n: u32, by: u32| (n.wrapping_mul(2654435761) >> 16) % by;
    let mut last = 0;
    let often: Vec<[u32; 2]> = (0..900u32)
        .map(|n| {
            let pose = (n as f32 * 2.73).round() as u32;
            let older = if n % 64 >= 50 { 5 } else { 0 };
            last = (pose + 5 + uneven(n + 7, 2) + older).max(last + 1);
            [pose, last]
        })
        .collect();
    for (what, all, most) in [("once", once, 0), ("often", often, 7)] {
        let [lost, stood, jumped, of] = come(&all);
        println!("{what}, of {of}: stood {stood}, jumped {jumped}; {lost} never shown");
        assert_eq!(lost, 0, "{what}");
        assert!(
            (stood + jumped) * 100 <= of * most,
            "{what}: {stood} {jumped} of {of}"
        );
    }
}

/// After a cut, or a picture shown as the game drew it, there is no wait; then it comes again little by little.
#[test]
fn the_wait_is_given_up_at_once_and_comes_again() {
    let mut c = Clock::default();
    (0..100).for_each(|n| {
        c.picture(n, 1000 + 6 * n, 1008 + 6 * n);
        (0..3).for_each(|_| c.wait_for(true));
    });
    let now = 1000 + 6 * 99 + 8;
    assert!((c.waited() - 2.0).abs() < 0.1, "{}", c.waited());
    assert!((c.at(now).0 + 0.667).abs() < 0.05, "{}", c.at(now).0);
    assert!(c.at(now + 4).0.abs() < 0.05, "{}", c.at(now + 4).0);
    c.no_wait();
    assert!(c.at(now).0.abs() < 0.03);
    for k in 1..=10 {
        c.wait_for(true);
        assert!((c.waited() - 0.1 * k as f32).abs() < 1e-4);
    }
    // Pictures that do not go on from the last one, and one that is far too old.
    let mut other = c;
    c.picture(500, 5000, 5008);
    assert_eq!(c.waited(), 0.0);
    other.picture(100, 1600, 1900);
    assert_eq!((other.waited(), other.at(1900)), (0.0, (0.0, 0.0)));
    // At 9 pictures a second it is no more than 5 headset frames.
    let mut slow = Clock::default();
    for n in 0..300 {
        slow.picture(n, 1000 + 20 * n, 1008 + 20 * n);
        (0..10).for_each(|_| slow.wait_for(true));
    }
    assert_eq!(slow.waited(), 5.0);
}

/// What `Session` does with a picture that came early, and after a menu: the pictures come unevenly, the first
/// twenty 4 headset frames older. Returns headset frames in which the world stood, or went by two or more, of how
/// many; and how late it was shown on average.
fn shown_with(even: bool) -> ([u32; 3], f32) {
    let uneven = |n: u32, by: u32| (n.wrapping_mul(2654435761) >> 16) % by;
    let mut c = Clock {
        even,
        ..Default::default()
    };
    // (Head poses count by two each headset frame.)
    let seq = |n: u32| 1000 + 2 * (3 * n + uneven(n, 2));
    let came = |n: u32| seq(n) + 2 * (5 + uneven(n + 7, 3) + if n < 20 { 4 } else { 0 });
    let (mut kept, mut put_off, mut next) = (None, 0, 0);
    let (mut last, mut counts, mut late) = (None::<f32>, [0; 3], 0.0);
    for now in (came(0)..came(300)).step_by(2) {
        c.wait_for(kept.is_some());
        while came(next + 1) <= now {
            next += 1;
        }
        if kept != Some(next) && came(next) <= now {
            let stays = even && put_off < 3 && c.early(next, seq(next), came(next), now);
            put_off = if stays { put_off + 1 } else { 0 };
            if !stays {
                c.picture(next, seq(next), came(next));
                kept = Some(next);
            }
        }
        let Some(n) = kept.filter(|n| *n > 20) else {
            continue;
        };
        let far = (seq(n) - seq(n - 1)) as f32 / 2.0;
        let world = seq(n) as f32 / 2.0 + c.at(now).0 * far;
        if let Some(was) = last {
            counts[0] += u32::from(world - was < 0.15);
            counts[1] += u32::from(world - was > 1.85);
            counts[2] += 1;
            late += now as f32 / 2.0 - world;
        }
        last = Some(world);
    }
    (counts, late / counts[2] as f32)
}

/// (`wait_even`) A picture that came early waits for its time, and the first ones after a menu do not hold the world back
/// for long: it hardly ever stands or jumps, and is no later for it.
#[test]
fn early_pictures_are_kept_and_a_menu_is_soon_over() {
    let ([stood, jumped, _], late) = shown_with(false);
    let ([stands, jumps, of], now_late) = shown_with(true);
    println!("of {of}: stood {stood}, now {stands}; jumped {jumped}, now {jumps}; late {late:.2}, now {now_late:.2}");
    assert!(stood > 40 && 3 * stands < stood, "{stood} {stands}");
    assert!(2 * jumps < jumped, "{jumped} {jumps}");
    assert!(now_late < late + 0.5, "{late} {now_late}");
}

/// One that comes as they usually do is never kept for later, nor any without the wait.
#[test]
fn a_picture_in_time_is_taken() {
    let mut c = Clock::default();
    for n in 0..100 {
        let (seq, now) = (1000 + 6 * n, 1008 + 6 * n);
        assert!(!c.early(n, seq, now, now), "{n}");
        c.picture(n, seq, now);
        assert!(!c.early(n + 1, seq + 6, now + 2, now + 2), "{n}");
    }
    for n in 100..200 {
        let (seq, now) = (1000 + 6 * n, 1008 + 6 * n);
        assert!(!c.early(n, seq, now, now), "{n}");
        c.picture(n, seq, now);
        (0..3).for_each(|_| c.wait_for(true));
    }
    // Two headset frames too soon it is, until its moment lies after the one before it.
    let seq = 1000 + 6 * 200;
    assert!(c.early(200, seq, seq + 4, seq + 4));
    assert!(!c.early(200, seq, seq + 4, seq + 6));
    // And one of long after is a stop: taken at once.
    assert!(!c.early(300, seq, seq + 4, seq + 4));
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
    /// (With `CABIN`) The dashboard and the pillars, and marks on the windscreen.
    Cabin,
    Mark,
    /// (With `POST`) It stands beside the way.
    Post,
}

/// A wall 12 m ahead and the ground, a board 4 m away that goes to the right by itself, and a hand half a
/// metre from the head, which goes with it and sways. `t`: the time in pictures.
struct Scene;

thread_local! {
    /// How far the board goes in a picture, and half its width (metres, 18 points each).
    static BOARD_GOES: std::cell::Cell<f32> = const { std::cell::Cell::new(0.15) };
    static BOARD_HALF: std::cell::Cell<f32> = const { std::cell::Cell::new(0.4) };
    /// Each part of the board says it goes this many points further or less far than the next (loose hair).
    static WILD: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// The ground is plain, and the board's shadow lies on it, as does that of something that stands.
    static SHADOWS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The wall is plain and ends at this height (m), with the sky behind it.
    static WALL_ENDS: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::MAX) };
    /// A car is round the head, not a hand before it; with this, its windscreen has marks too.
    static CABIN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// A post 12 cm wide and 3 m high stands here (m to the right, ahead).
    static POST: std::cell::Cell<Option<[f32; 2]>> = const { std::cell::Cell::new(None) };
    /// A wall 1.3 m high goes along the way, this far to the left (m), and there is no hand.
    static BESIDE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// (With `SHADOWS`) The shadow of whoever looks lies before them and goes this far to the right in a picture (m).
    static MINE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}
/// How far up the car nods in a picture (m), and by what part of their way past the street the marks' motion is wrong.
const NODS: f32 = 0.012;
const MARK_WRONG: f32 = 0.15;

impl Scene {
    fn board(t: f32) -> f32 {
        -0.45 + BOARD_GOES.get() * (t - 1.0)
    }

    fn still_shadow(p: V3) -> bool {
        (2.2..2.6).contains(&p[0]) && (2.0..6.0).contains(&p[1])
    }

    /// In the head's axes (right, up).
    fn hand(t: f32) -> [f32; 2] {
        [0.16 + 0.03 * t, -0.12]
    }

    /// The car, `v` being the way looked in (right, up; 1 m ahead): how far ahead it is met, and what of it.
    fn cabin(v: [f32; 2], t: f32, marks: bool) -> Option<(f32, Thing)> {
        let up = NODS * t;
        let pillar = 0.62 / v[0].abs().max(1e-3);
        if pillar < 0.75 {
            return Some((pillar, Thing::Cabin));
        }
        let dash = (up - 0.3) / v[1].min(-1e-3);
        if (0.0..0.8).contains(&dash) {
            return Some((dash, Thing::Cabin));
        }
        // The windscreen: 0.6 m ahead, a mark every 9 cm.
        let (x, y) = (v[0] * 0.6, v[1] * 0.6 - up);
        let mid = |v: f32| v - 0.09 * (v / 0.09).round();
        let mark = marks && y > -0.1 && x.abs() > 0.1 && mid(x).hypot(mid(y)) < 0.022;
        mark.then_some((0.6, Thing::Mark))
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
        if let Some(marks) = CABIN.get() {
            if let Some((far, what)) = Self::cabin(v, t, marks) {
                return (out(far), what);
            }
        } else if BESIDE.get().is_none() && (v[0] * 0.5 - h).abs() < 0.07 && v[1] * 0.5 < hy {
            return (out(0.5), Thing::Hand);
        }
        let (o, d) = (seen.place(), less(out(1.0), seen.place()));
        if let Some(left) = BESIDE.get().filter(|_| d[0] < 0.0) {
            let p = out((-left - o[0]) / d[0]);
            if p[2] < 1.3 {
                return (p, Thing::World);
            }
        }
        if let Some([x, y]) = POST.get().filter(|_| d[1] > 0.0) {
            let p = out((y - o[1]) / d[1]);
            if (p[0] - x).abs() < 0.06 && p[2] < 3.0 {
                return (p, Thing::Post);
            }
        }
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
        let over = o[2] + wall * d[2] > WALL_ENDS.get();
        let wall = if over { 1e3 } else { wall };
        let ground = if d[2] < 0.0 { -o[2] / d[2] } else { 1e3 };
        (out(wall.min(ground)), Thing::World)
    }

    fn paint((p, what): (V3, Thing), t: f32) -> [f32; 3] {
        let wave = |v: f32| 0.5 + 0.5 * v.sin();
        match what {
            Thing::World if SHADOWS.get() && p[2] < 0.01 => {
                let board = (p[0] - Self::board(t)).abs() < BOARD_HALF.get();
                let mine = MINE
                    .get()
                    .is_some_and(|goes| (p[0] - goes * t + 0.4).abs() < 0.4);
                let dark = (board && (3.4..4.2).contains(&p[1]))
                    || (mine && (2.0..3.4).contains(&p[1]))
                    || Self::still_shadow(p);
                let grey = (0.6 + 0.04 * wave(p[0] * 5.0)) * if dark { 0.3 } else { 1.0 };
                [grey; 3]
            }
            Thing::World if WALL_ENDS.get() < f32::MAX && p[2] > 0.01 => {
                if p[1] > 100.0 {
                    [0.5, 0.7, 1.0]
                } else {
                    [0.3, 0.3, 0.1]
                }
            }
            Thing::World => [0.0, 0.2 + 0.6 * wave(p[0] * 5.0), wave((p[2] + p[1]) * 4.0)],
            Thing::Board => [0.9, 0.5 * wave((p[0] - Self::board(t)) * 12.0), 0.1],
            Thing::Hand => [0.6, 0.6, 0.0],
            Thing::Cabin => [0.1, 0.1, 0.15],
            Thing::Mark => [1.0, 1.0, 1.0],
            Thing::Post => [1.0, 0.0, 0.9],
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
                    Thing::World | Thing::Post => {}
                    Thing::Board => old[0] += Self::board(t - 1.0) - Self::board(t),
                    Thing::Hand | Thing::Cabin | Thing::Mark => {
                        // From the one head to the other.
                        let d = less(p, now.place());
                        let mut q = now.axes().map(|a| dot(a, d));
                        if what == Thing::Hand {
                            q[0] += Self::hand(t - 1.0)[0] - Self::hand(t)[0];
                        } else {
                            q[1] -= NODS;
                        }
                        let a = then.axes();
                        old = std::array::from_fn(|k| {
                            then.place()[k] + (0..3).map(|i| q[i] * a[i][k]).sum::<f32>()
                        });
                    }
                }
                let mut was = Self::place(then, old).0;
                if what == Thing::Mark {
                    let street = Self::place(then, p).0;
                    (0..2).for_each(|k| was[k] += MARK_WRONG * (street[k] - was[k]));
                }
                if what == Thing::Board {
                    let way = if (x / 2 + y / 3) % 2 == 0 { 1.0 } else { -1.0 };
                    was[0] += way * WILD.get() / UW as f32;
                }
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
    /// The picture before, if it is given too.
    older: Option<(Frame, Pair)>,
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
            older: None,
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
            .draw(
                &self.queue,
                &self.fence,
                Told { frame, pair },
                (self.older.as_ref()).map(|(frame, pair)| Told { frame, pair }),
                later,
                self.shown,
            )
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
                        Thing::Hand | Thing::Cabin | Thing::Mark | Thing::Post => continue,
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

/// A camera that goes round the board's place, `body` degrees on, always as far from it.
fn round_the_board(seq: u32, body: f32) -> Seen {
    let (s, c) = body.to_radians().sin_cos();
    let (x, far) = (Scene::board(1.0), 4.0);
    picture(
        seq,
        [x + far * s, 4.0 - far * c, 1.5 + 0.002 * body],
        body,
        0.0,
        [0.0; 3],
    )
}

/// In third person the camera goes round the player: the told one stays on that circle, before and after.
#[test]
fn a_camera_that_goes_round_stays_on_its_circle() {
    let (then, now) = (round_the_board(100, 10.0), round_the_board(106, 15.0));
    let mut pair = Pair::of(then, now).unwrap();
    for part in [-1.0, -0.4, 0.0, 0.5, 1.0, 1.5] {
        let want = round_the_board(112, 15.0 + 5.0 * part).place();
        pair.round = true;
        let (at, _) = camera(&pair, &pair.later(part, [0.0; 3]).unwrap());
        assert!(same(at, want, 2e-3), "{part}: {at:?} {want:?}");
        pair.round = false;
        let (at, _) = camera(&pair, &pair.later(part, [0.0; 3]).unwrap());
        if part >= 1.0 {
            assert!(!same(at, want, 0.02), "{part}: {at:?} {want:?}");
        }
    }
}

/// The same camera gone up over the player by `over` degrees, looking down by a part of that (the mod's `third_tilt`).
fn over_the_board(seq: u32, over: f32) -> Seen {
    let (x, far) = (Scene::board(1.0), 4.0);
    let (s, c) = over.to_radians().sin_cos();
    let mut seen = picture(seq, [x, 4.0 - far * c, 1.5 + far * s], 0.0, 0.0, [0.0; 3]);
    let (s, c) = (-0.4 * over).to_radians().sin_cos();
    seen.cam.m[4..7].copy_from_slice(&[0.0, c, s]);
    seen.cam.m[8..11].copy_from_slice(&[0.0, -s, c]);
    seen
}

/// A view that tilts as it goes up goes on tilting: the told picture's camera is the next one's, turn and place.
#[test]
fn a_camera_that_tilts_on_its_way_up_goes_on_so() {
    let pair = Pair::of(over_the_board(100, 10.0), over_the_board(106, 12.0)).unwrap();
    for part in [0.5, 1.0] {
        let want = over_the_board(112, 12.0 + 2.0 * part);
        let (at, axes) = camera(&pair, &pair.later(part, [0.0; 3]).unwrap());
        assert!(
            same(at, want.place(), 6e-3),
            "{part}: {at:?} {:?}",
            want.place()
        );
        for (is, to) in axes.iter().zip(want.axes()) {
            assert!(same(*is, to, 1e-3), "{part}: {is:?} {to:?}");
        }
    }
}

/// On the software card: what comes out from behind a thing the camera goes round is what was seen there before the
/// thing came in front of it.
#[test]
fn what_was_seen_behind_a_thing_comes_out_again() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    let at = |n: u32| round_the_board(100 + 6 * n, 5.0 * n as f32 - 20.0);
    const LAST: u32 = 8;
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let mut told = |past: bool, first: u32| {
            let mut made = Vec::new();
            for n in 1..=LAST {
                let pair = Pair::of(at(n - 1), at(n)).unwrap();
                let mut later = pair.later(1.0, [0.0; 3]).unwrap();
                (later.past, later.shadows) = (past, false);
                // (By what is kept alone.)
                later.corners = Corners::Off;
                let mut frame = card.frame(&at(n), 1.0, &at(n - 1));
                frame.stamp = first + n;
                made = card.told(&frame, &pair, &later);
            }
            made
        };
        let (without, made) = (told(false, 100), told(true, 200));
        let (now, next) = (at(LAST), at(LAST + 1));
        let want = Scene::colors(&next, 1.0);
        let (mut out, mut rest) = ([0f32; 3], [0f32; 3]);
        for y in 4..H - 4 {
            for x in 4..W - 4 {
                let part = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                let (p, what) = Scene::hit(&next, 1.0, part);
                let was = Scene::place(&now, p).0;
                if what != Thing::World || !was.iter().all(|v| (0.02..0.98).contains(v)) {
                    continue;
                }
                let sum = match Scene::hit(&now, 1.0, was).1 {
                    Thing::Board => &mut out,
                    Thing::World => &mut rest,
                    Thing::Hand | Thing::Cabin | Thing::Mark | Thing::Post => continue,
                };
                let i = y * W + x;
                sum[0] += 1.0;
                sum[1] += off(&without, &want, i);
                sum[2] += off(&made, &want, i);
            }
        }
        println!("what comes out (n, without, with): {out:?}; the rest: {rest:?}");
        let [n, old, new] = out;
        assert!(n > 200.0 && new < 0.5 * old, "{} {}", old / n, new / n);
        assert!(rest[2] < 1.05 * rest[1], "{rest:?}");
    }
}

/// On the software card: while the camera runs and turns, what comes out beside a near thing is filled with the wall
/// next to it, also where the wall itself is seen now, and not with the sky over the wall.
#[test]
fn a_gap_beside_a_corner_is_filled_with_what_is_beside_it() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    WALL_ENDS.set(1.9);
    let (mut n, mut old, mut new) = (0.0, 0.0, 0.0);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        // (Turned the one way both move on to the side the gap is on; the other way there is no such place.)
        for (i, turn) in [-7.8f32, 7.8].into_iter().enumerate() {
            let at = |k: u32| {
                let far = k as f32;
                let seq = 100 + 200 * i as u32 + 6 * k;
                picture(seq, [0.5 * far - 1.0, 0.0, 1.5], turn * far, 0.0, [0.0; 3])
            };
            let (then, now, next) = (at(0), at(1), at(2));
            let mut pair = Pair::of(then, now).unwrap();
            // (It goes straight on. Nothing was seen behind the board before.)
            pair.round = false;
            let mut later = pair.later(1.0, [0.0; 3]).unwrap();
            (later.past, later.shadows) = (true, false);
            let mut frame = card.frame(&now, 1.0, &then);
            frame.stamp = 100 + 50 * i as u32;
            let [without, with] = [Corners::Off, Corners::On].map(|corners| {
                later.corners = corners;
                card.told(&frame, &pair, &later)
            });
            let want = Scene::colors(&next, 1.0);
            for y in 4..H - 4 {
                for x in 4..W - 4 {
                    let part = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                    let (p, what) = Scene::hit(&next, 1.0, part);
                    let was = Scene::place(&now, p).0;
                    let hidden = was.iter().all(|v| (0.02..0.98).contains(v))
                        && Scene::hit(&now, 1.0, was).1 == Thing::Board;
                    // (What is at its place now: the wall too.)
                    let here = Scene::hit(&now, 1.0, part);
                    let wall = what == Thing::World && p[2] > 0.01 && p[1] < 100.0;
                    if wall && hidden && here.1 == Thing::World {
                        n += 1.0;
                        old += off(&without, &want, y * W + x);
                        new += off(&with, &want, y * W + x);
                    }
                }
            }
        }
    }
    println!(
        "beside the corner: {n} pixels, off {} without, {} with",
        old / n,
        new / n
    );
    assert!(n > 60.0 && new < 0.5 * old, "{n} {} {}", old / n, new / n);
}

/// A place that stands still is at the same place of the later camera from the picture before as from the newest.
#[test]
fn the_picture_before_leads_to_the_same_moment() {
    let at = |n: u32, x: f32, body: f32, head: f32| {
        picture(
            100 + 6 * n,
            [x, 0.3 * x, 1.6],
            body,
            head,
            [0.01 * x, 0.0, 0.0],
        )
    };
    // (Driving, turning, the head turning the other way, and the point places are counted from moving on.)
    let (one, two, mut three) = (
        at(0, 15.0, 0.0, 0.0),
        at(1, 15.8, 3.0, -4.0),
        at(2, 16.5, 6.5, -9.0),
    );
    three.cam.m[12] -= 32.0;
    let (then, pair) = (Pair::of(one, two).unwrap(), Pair::of(two, three).unwrap());
    for part in [-1.0, -0.6, -0.2] {
        let later = pair.later(part, [0.17, 0.0, 0.0]).unwrap();
        let (rows, headed, on) = pair.from_before(&then, &later);
        assert!((on - 1.0 - part).abs() < 1e-6);
        let to = |rows: &Rows, v: V3| rows.map(|r| dot([r[0], r[1], r[2]], v) + r[3]);
        for p in [[18.0, 9.0, 1.0], [12.0, 30.0, 4.0], [25.0, 15.0, 0.0]] {
            let old = times(&two.axes(), less(p, two.place()));
            let new = times(
                &three.axes(),
                less(less(p, [32.0, 0.0, 0.0]), three.place()),
            );
            let (a, b) = (to(&rows, old), to(&later.rows, new));
            assert!(same(a, b, 2e-3), "{part}: {a:?} {b:?}");
        }
        // And what is straight ahead of the older head is off to the side for the newer one, by its turn.
        let v = to(&headed, [0.0, 0.0, -1.0]);
        assert!(
            (v[0].atan2(-v[2]).to_degrees().abs() - 5.0).abs() < 0.01,
            "{v:?}"
        );
    }
}

/// On the software card: between two pictures, what the newest hides behind a thing or has lost at its rim is what
/// the one before showed there, moved on; the rest is as without it. Going past a board that stands still, and a board
/// that goes by itself while the head turns.
#[test]
fn what_the_newest_hides_is_taken_from_the_picture_before() {
    the_newest_hides([1.5, 1.5]);
}

/// And where the view has just grown wider, or narrow again.
#[test]
fn what_the_newest_hides_is_taken_from_one_of_another_width() {
    the_newest_hides([1.5, 2.1]);
    the_newest_hides([2.1, 1.5]);
}

/// (`widths`: of the view in the picture before and in the newest.)
fn the_newest_hides(widths: [f32; 2]) {
    let _one = one_software_card();
    BOARD_HALF.set(0.7);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        for (i, (goes, way, head)) in [
            (0.0, 0.5, 0.0),
            (0.6, 0.0, 0.0),
            (0.6, 0.0, 2.5),
            (0.0, -0.4, -2.5),
        ]
        .into_iter()
        .enumerate()
        {
            BOARD_GOES.set(goes);
            let at = |k: f32| {
                let seq = 1000 * (i as u32 + 1) + (6.0 * k) as u32;
                let place = [way * (k - 1.5), 0.1 * k, 1.5];
                let mut seen = picture(seq, place, 0.0, head * k, [0.0; 3]);
                seen.cam.aspect = widths[usize::from(k > 1.0)];
                seen
            };
            let (zero, one, two) = (at(0.0), at(1.0), at(2.0));
            let pair = Pair::of(one, two).unwrap();
            let mut frame = card.frame(&two, 2.0, &one);
            let mut before = card.frame(&one, 1.0, &zero);
            // (Nothing is known of what was seen longer ago.)
            (before.stamp, frame.stamp) = (100 * i as u32 + 50, 100 * i as u32 + 51);
            let mut wrong = [[0.0f32; 3]; 3];
            for part in [-0.7f32, -0.35] {
                let later = pair.later(part, [0.0; 3]).unwrap();
                card.older = None;
                let without = card.told(&frame, &pair, &later);
                card.older = Some((before.clone(), Pair::of(zero, one).unwrap()));
                let with = card.told(&frame, &pair, &later);
                let t = 2.0 + part;
                // (Turned as the newest: the headset turns it on.)
                let place = [way * (t - 1.5), 0.1 * t, 1.5];
                let mut real = picture(0, place, 0.0, 2.0 * head, [0.0; 3]);
                real.cam.aspect = widths[1];
                let want = Scene::colors(&real, t);
                for y in 4..H - 4 {
                    for x in 4..W - 4 {
                        let place = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                        let (p, what) = Scene::hit(&real, t, place);
                        if what == Thing::Hand || Scene::hit(&two, 2.0, place).1 == Thing::Hand {
                            continue;
                        }
                        // (Just beside the board is its soft edge, which goes with it in both.)
                        let edge = [(3, 0), (-3, 0), (0, 3), (0, -3)].iter().any(|(dx, dy)| {
                            let by = [*dx as f32 / W as f32, *dy as f32 / H as f32];
                            Scene::hit(&real, t, [place[0] + by[0], place[1] + by[1]]).1
                                == Thing::Board
                        });
                        if what == Thing::World && edge {
                            continue;
                        }
                        // Where it is in the newest picture, and what is seen there.
                        let mut q = p;
                        if what == Thing::Board {
                            q[0] += Scene::board(2.0) - Scene::board(t);
                        }
                        let now = Scene::place(&two, q).0;
                        let kind = if now.iter().any(|v| !(0.0..1.0).contains(v)) {
                            // (Where the head turned away from it neither of the two has it.)
                            q[0] += Scene::board(1.0) - Scene::board(2.0);
                            let q = if what == Thing::Board { q } else { p };
                            let then = Scene::place(&one, q).0;
                            if then.iter().any(|v| !(0.02..0.98).contains(v)) {
                                continue;
                            }
                            0
                        } else if what == Thing::World
                            && Scene::hit(&two, 2.0, now).1 == Thing::Board
                        {
                            1
                        } else {
                            2
                        };
                        let i = y * W + x;
                        wrong[kind][0] += 1.0;
                        wrong[kind][1] += off(&without, &want, i);
                        wrong[kind][2] += off(&with, &want, i);
                    }
                }
            }
            println!("case {i}: at the rim, hidden, the rest (n, without, with): {wrong:?}");
            let [rim, hidden, rest] = wrong;
            for (name, [n, old, new]) in [("rim", rim), ("hidden", hidden)] {
                assert!(
                    n < 50.0 || new < 0.5 * old,
                    "{i} {name}: {} {}",
                    old / n,
                    new / n
                );
            }
            // (A wider view has less of it.)
            let least = if widths[0] == widths[1] { 200.0 } else { 50.0 };
            assert!(hidden[0] > least, "{i}: {hidden:?}");
            assert!(rest[2] < 1.02 * rest[1] + 1.0, "{i}: {rest:?}");
        }
    }
}

/// On the software card: the street right beside a board, as the camera goes past it and as the board goes by itself, is
/// where it belongs, between the two last pictures and past the newest, if the picture before showed it: that tells it
/// from the board's soft edge. That is the side where the board comes over it. The rest is no worse.
#[test]
fn the_street_beside_a_thing_does_not_go_with_it() {
    let _one = one_software_card();
    BOARD_HALF.set(0.7);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        for (i, (goes, way)) in [(0.0f32, 0.5f32), (0.4, 0.0)].into_iter().enumerate() {
            BOARD_GOES.set(goes);
            let seen = |seq: u32, k: f32| {
                let place = [way * (k - 1.5), 0.1 * k, 1.5];
                picture(seq, place, 0.0, 0.0, [0.0; 3])
            };
            let at = |k: f32| seen(1000 * (i as u32 + 1) + (6.0 * k) as u32, k);
            let (zero, one, two) = (at(0.0), at(1.0), at(2.0));
            let pair = Pair::of(one, two).unwrap();
            let mut frame = card.frame(&two, 2.0, &one);
            let mut before = card.frame(&one, 1.0, &zero);
            (before.stamp, frame.stamp) = (100 * i as u32 + 50, 100 * i as u32 + 51);
            card.older = Some((before, Pair::of(zero, one).unwrap()));
            for part in [-0.5f32, 0.4] {
                let mut later = pair.later(part, [0.0; 3]).unwrap();
                let old = card.told(&frame, &pair, &later);
                later.outlines = true;
                let new = card.told(&frame, &pair, &later);
                let t = 2.0 + part;
                let real = seen(0, t);
                let want = Scene::colors(&real, t);
                // (Right beside the board and seen before, all else right round it, the board itself, all the rest: how
                // many, off by without, with.)
                let mut wrong = [[0.0f32; 3]; 4];
                for y in 4..H - 4 {
                    for x in 4..W - 4 {
                        let what = |by: [i32; 2]| {
                            let at = [x as i32 + by[0], y as i32 + by[1]].map(|v| v as f32 + 0.5);
                            Scene::hit(&real, t, [at[0] / W as f32, at[1] / H as f32]).1
                        };
                        let aside = |far: i32| [far, -far].map(|by| what([by, 0]));
                        let over = |far: i32| [far, -far].map(|by| what([0, by]));
                        let near = |far| [aside(far), over(far)].concat().contains(&Thing::Board);
                        // (A pixel by the edge is part board, part street.)
                        let k = match what([0; 2]) {
                            Thing::Hand => continue,
                            Thing::Board => 2,
                            _ if near(1) => continue,
                            _ if near(2) || near(3) => {
                                let at = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                                let then = Scene::place(&one, Scene::hit(&real, t, at).0).0;
                                let hid = [-4.0f32, 0.0, 4.0].iter().any(|by| {
                                    let at = [then[0] + by / W as f32, then[1]];
                                    Scene::hit(&one, 1.0, at).1 == Thing::Board
                                });
                                let by_side = [2, 3].map(aside).concat().contains(&Thing::Board);
                                usize::from(hid || !by_side)
                            }
                            _ => 3,
                        };
                        let i = y * W + x;
                        wrong[k][0] += 1.0;
                        wrong[k][1] += off(&old, &want, i);
                        wrong[k][2] += off(&new, &want, i);
                    }
                }
                println!("case {i}, {part}: seen, round it, the board, the rest: {wrong:?}");
                let [beside, others @ ..] = wrong;
                assert!(beside[0] > 100.0, "{i} {part}: {beside:?}");
                assert!(beside[2] < 0.5 * beside[1], "{i} {part}: {beside:?}");
                for [n, old, new] in others {
                    assert!(new < 1.05 * old + 0.4 * n, "{i} {part}: {wrong:?}");
                }
            }
        }
    }
}

/// On the software card: beside a board, going past it and as it goes by itself, less is guessed between two pictures
/// where each of them is asked twice, and nothing gets worse.
#[test]
fn what_either_picture_shows_is_no_guess() {
    let _one = one_software_card();
    BOARD_HALF.set(0.7);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let (mut all, mut changed) = ([0.0f32; 2], 0);
        for (i, (goes, way)) in [(0.0f32, 0.5f32), (0.4, 0.0), (0.2, 0.2), (0.0, -0.3)]
            .into_iter()
            .enumerate()
        {
            BOARD_GOES.set(goes);
            let seen = |seq: u32, k: f32| {
                let place = [way * (k - 1.5), 0.1 * k, 1.5];
                picture(seq, place, 0.0, 0.0, [0.0; 3])
            };
            let at = |k: f32| seen(1000 * (i as u32 + 1) + (6.0 * k) as u32, k);
            let (zero, one, two) = (at(0.0), at(1.0), at(2.0));
            let pair = Pair::of(one, two).unwrap();
            let mut frame = card.frame(&two, 2.0, &one);
            let mut before = card.frame(&one, 1.0, &zero);
            (before.stamp, frame.stamp) = (100 * i as u32 + 50, 100 * i as u32 + 51);
            card.older = Some((before, Pair::of(zero, one).unwrap()));
            for part in [-0.7f32, -0.35] {
                let mut later = pair.later(part, [0.0; 3]).unwrap();
                later.outlines = true;
                let old = card.told(&frame, &pair, &later);
                later.again = true;
                let new = card.told(&frame, &pair, &later);
                let want = Scene::colors(&seen(0, 2.0 + part), 2.0 + part);
                let mut wrong = [0.0f32; 2];
                for y in 4..H - 4 {
                    for x in 4..W - 4 {
                        let n = y * W + x;
                        wrong[0] += off(&old, &want, n);
                        wrong[1] += off(&new, &want, n);
                        changed += u32::from(off(&old, &new, n) > 4.0);
                    }
                }
                println!("case {i}, {part}: off by {wrong:?}");
                assert!(wrong[1] < 1.02 * wrong[0], "{i} {part}: {wrong:?}");
                (0..2).for_each(|k| all[k] += wrong[k]);
            }
        }
        println!("{changed} pixels others, in all {all:?}");
        assert!(changed > 50 && all[1] < all[0], "{changed} {all:?}");
    }
}

/// On the software card: a post close beside the way, which goes by 50, 100 and 140 depth points (100 to 280 pixels of a
/// picture 2880 wide) from the moment shown to the newest picture, is there, before the sky and before a busy wall.
#[test]
fn a_post_that_goes_by_fast_is_there() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    BOARD_HALF.set(0.0);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        for wall in [0.2, f32::MAX] {
            WALL_ENDS.set(wall);
            for (i, goes) in [50.0f32, 100.0, 140.0].into_iter().enumerate() {
                // (The camera goes 2.4 m to the right a picture, the post is 1.1 m away: 156 points.)
                let (part, x) = (-goes / 156.0, 2.4);
                let at = |k: f32| {
                    picture(
                        1000 + (6.0 * k) as u32,
                        [x * k, 0.0, 1.5],
                        0.0,
                        0.0,
                        [0.0; 3],
                    )
                };
                let (one, two) = (at(1.0), at(2.0));
                // (In the middle at half that way.)
                POST.set(Some([x * (2.0 + 0.5 * part), 1.1]));
                let pair = Pair::of(one, two).unwrap();
                let mut frame = card.frame(&two, 2.0, &one);
                frame.stamp = 50 + 10 * i as u32;
                let mut later = pair.later(part, [0.0; 3]).unwrap();
                let old = card.told(&frame, &pair, &later);
                later.passing = true;
                let new = card.told(&frame, &pair, &later);
                let real = at(2.0 + part);
                let (mut n, mut there) = (0, [0; 2]);
                let (mut others, mut wrong) = (0, [0.0f32; 2]);
                let want = Scene::colors(&real, 2.0 + part);
                // (What has left it is a guess, by streaks or by what is beside it turned over, and `a_wall_that_left_the_picture_goes_straight_on` looks at that.)
                let in_newest = |x: usize, y: usize| {
                    let at = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                    let ([u, v], _) = Scene::place(&two, Scene::hit(&real, 2.0 + part, at).0);
                    (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)
                };
                for y in 4..H / 2 {
                    for x in 4..W - 4 {
                        let what = |by: i32| {
                            let at = [(x as i32 + by) as f32 + 0.5, y as f32 + 0.5];
                            Scene::hit(&real, 2.0 + part, [at[0] / W as f32, at[1] / H as f32]).1
                        };
                        let i = y * W + x;
                        if [-2, 0, 2].iter().all(|by| what(*by) == Thing::Post) {
                            n += 1;
                            there[0] += i32::from(off(&old, &want, i) < 30.0);
                            there[1] += i32::from(off(&new, &want, i) < 30.0);
                        } else if [-8, 0, 8].iter().all(|by| what(*by) != Thing::Post)
                            && in_newest(x, y)
                        {
                            others += 1;
                            wrong[0] += off(&old, &want, i);
                            wrong[1] += off(&new, &want, i);
                        }
                    }
                }
                println!("wall {wall}, {goes} points: {there:?} of {n}; the rest off by {wrong:?} ({others})");
                assert!(
                    n > 300 && there[1] * 100 > n * 95,
                    "{goes}: {there:?} of {n}"
                );
                assert!(
                    goes < 120.0 || there[0] * 2 < n,
                    "{goes}: {there:?} of {n} without"
                );
                assert!(
                    wrong[1] < 1.02 * wrong[0] + 0.1 * others as f32,
                    "{goes}: {wrong:?}"
                );
            }
        }
    }
}

/// On the software card: a picture moved by parts of a pixel loses some of its fine detail, and less with `crisp`. What
/// does not move stays as it is, to the bit.
#[test]
fn a_crisper_reading_keeps_more_of_the_detail() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    BOARD_HALF.set(0.0);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let at = |k: f32| {
            picture(
                1000 + (6.0 * k) as u32,
                [0.03 * k, 0.0, 1.5],
                0.0,
                0.0,
                [0.0; 3],
            )
        };
        let (one, two) = (at(1.0), at(2.0));
        let pair = Pair::of(one, two).unwrap();
        let mut frame = card.frame(&two, 2.0, &one);
        // (Fine stripes, 5 pixels from one to the next.)
        let stripes: Vec<u8> = (0..W * H)
            .flat_map(|i| {
                let v = 128.0 + 90.0 * ((i % W) as f32 * std::f32::consts::TAU / 5.0).sin();
                [v as u8, v as u8, v as u8, 255]
            })
            .collect();
        let (w, h) = (W as u32, H as u32);
        frame.tex = upload(&card.device, &card.queue, w, h, frame.format, &stripes);
        // How much one pixel and the next differ, on the ground (what is far does not move).
        let detail = |p: &[u8]| -> f32 {
            (H * 6 / 10 * (W - 1)..H * (W - 1))
                .map(|i| i + i / (W - 1))
                .map(|i| {
                    (0..3)
                        .map(|k| f32::from(p[4 * i + k].abs_diff(p[4 * i + 4 + k])))
                        .sum::<f32>()
                })
                .sum()
        };
        let mut told = |part: f32, crisp: f32| {
            let mut later = pair.later(part, [0.0; 3]).unwrap();
            later.crisp = crisp;
            card.told(&frame, &pair, &later)
        };
        let real = detail(&stripes);
        let [usual, crisp] = [0.5, 0.75].map(|c| detail(&told(-0.5, c)) / real);
        println!("of the detail: {usual:.3} as always, {crisp:.3} crisper");
        assert!(
            usual < 0.98 && 1.0 - crisp < 0.75 * (1.0 - usual) && crisp < 1.02,
            "{usual} {crisp}"
        );
        assert!(told(0.0, 0.5) == told(0.0, 0.75));
    }
}

/// On the software card: such a post that has left the newest picture (its edge, by 40 points) and is still in the one
/// before, 100 points from where it is at the moment shown, comes from there. Whether or not that one was shown itself.
#[test]
fn a_post_that_left_the_newest_comes_from_the_one_before() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    BOARD_HALF.set(0.0);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        for (i, shown_before) in [false, true].into_iter().enumerate() {
            let (part, x) = (-0.36f32, 2.4);
            let at = |k: f32| {
                let seq = 1000 * (i as u32 + 1) + (6.0 * k) as u32;
                picture(seq, [x * k, 0.0, 1.5], 0.0, 0.0, [0.0; 3])
            };
            let (zero, one, two) = (at(0.0), at(1.0), at(2.0));
            POST.set(Some([x * (2.0 + part) - 1.15, 1.1]));
            let then = Pair::of(zero, one).unwrap();
            let pair = Pair::of(one, two).unwrap();
            let mut frame = card.frame(&two, 2.0, &one);
            let mut before = card.frame(&one, 1.0, &zero);
            (before.stamp, frame.stamp) = (100 * i as u32 + 50, 100 * i as u32 + 51);
            if shown_before {
                card.older = None;
                let mut later = then.later(0.3, [0.0; 3]).unwrap();
                later.passing = true;
                card.told(&before, &then, &later);
            }
            card.older = Some((before, then));
            let mut later = pair.later(part, [0.0; 3]).unwrap();
            let old = card.told(&frame, &pair, &later);
            later.passing = true;
            let new = card.told(&frame, &pair, &later);
            let real = at(2.0 + part);
            let want = Scene::colors(&real, 2.0 + part);
            let (mut n, mut there) = (0, [0; 2]);
            for y in 4..H / 2 {
                for x in 8..W - 8 {
                    let what = |by: i32| {
                        let at = [(x as i32 + by) as f32 + 0.5, y as f32 + 0.5];
                        Scene::hit(&real, 2.0 + part, [at[0] / W as f32, at[1] / H as f32]).1
                    };
                    let i = y * W + x;
                    if [-2, 0, 2].iter().all(|by| what(*by) == Thing::Post) {
                        n += 1;
                        there[0] += i32::from(off(&old, &want, i) < 30.0);
                        there[1] += i32::from(off(&new, &want, i) < 30.0);
                    }
                }
            }
            println!("shown before {shown_before}: {there:?} of {n}");
            assert!(n > 300 && there[1] * 100 > n * 95, "{there:?} of {n}");
            assert!(there[0] * 2 < n, "{there:?} of {n} without");
        }
    }
}

/// On the software card: a wall close beside a fast car, seen out of the side window. Each of its points goes by up to
/// two points further or less far than the one beside it, and the search for what lands where went past it: dots and holes.
#[test]
fn a_wall_close_beside_a_fast_car_is_whole() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    BOARD_HALF.set(0.0);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        // (How many in 100 may be wrong. In the last the wall stretches nearly fourfold at the edge.)
        for (i, (beside, part, most)) in [(1.3, -0.667f32, 1), (1.1, -0.8, 1), (1.1, -0.5, 8)]
            .into_iter()
            .enumerate()
        {
            BESIDE.set(Some(beside));
            let at = |k: f32| {
                let seq = 1000 * (i as u32 + 1) + (6.0 * k) as u32;
                picture(seq, [0.0, 1.9 * k, 1.5], 0.0, 45.0, [0.0; 3])
            };
            let (zero, one, two) = (at(0.0), at(1.0), at(2.0));
            let then = Pair::of(zero, one).unwrap();
            let pair = Pair::of(one, two).unwrap();
            let mut frame = card.frame(&two, 2.0, &one);
            let mut before = card.frame(&one, 1.0, &zero);
            (before.stamp, frame.stamp) = (100 * i as u32 + 50, 100 * i as u32 + 51);
            card.older = Some((before, then));
            let mut later = pair.later(part, [0.0; 3]).unwrap();
            later.passing = true;
            let told = card.told(&frame, &pair, &later);
            let real = at(2.0 + part);
            let want = Scene::colors(&real, 2.0 + part);
            let (mut n, mut wrong) = (0, 0);
            for y in 4..H - 4 {
                for x in 4..W - 4 {
                    let on = |by: i32| {
                        let at = [x as f32 + 0.5, (y as i32 + by) as f32 + 0.5];
                        let (p, what) =
                            Scene::hit(&real, 2.0 + part, [at[0] / W as f32, at[1] / H as f32]);
                        what == Thing::World && (p[0] + beside).abs() < 0.01
                    };
                    // (What neither picture shows is a guess: the newest the left of it, the one before the right.)
                    let (p, _) = Scene::hit(
                        &real,
                        2.0 + part,
                        [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32],
                    );
                    let seen_in = |s: &Seen| {
                        let ([u, v], near) = Scene::place(s, p);
                        near > 0.0 && (0.02..0.98).contains(&u) && (0.02..0.98).contains(&v)
                    };
                    // (Further on its stripes are finer than the points.)
                    let close = p[1] - real.place()[1] < 4.0;
                    if close && on(-4) && on(4) && (seen_in(&one) || seen_in(&two)) {
                        n += 1;
                        wrong += i32::from(off(&told, &want, y * W + x) > 40.0);
                    }
                }
            }
            println!("{beside} m beside, {part}: {wrong} of {n}");
            assert!(
                n > 5000 && wrong * 100 < most * n,
                "{beside} m, {part}: {wrong} of {n}"
            );
        }
    }
}

/// On the software card: what has left the newest picture, with none before it to ask, is filled along the way all goes
/// by, and the slanting top of a wall goes straight on. (Its last points were drawn out to streaks.)
#[test]
fn a_wall_that_left_the_picture_goes_straight_on() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    BOARD_HALF.set(0.0);
    BESIDE.set(Some(1.3));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let at = |k: f32| {
            let seq = 1000 + (6.0 * k) as u32;
            picture(seq, [0.0, 0.9 * k, 1.9], 0.0, 45.0, [0.0; 3])
        };
        let (one, two, part) = (at(1.0), at(2.0), -0.6f32);
        let pair = Pair::of(one, two).unwrap();
        let frame = card.frame(&two, 2.0, &one);
        let mut later = pair.later(part, [0.0; 3]).unwrap();
        let old = card.told(&frame, &pair, &later);
        later.passing = true;
        let new = card.told(&frame, &pair, &later);
        let real = at(2.0 + part);
        let wall = Scene::paint(([-1.3, 0.0, 0.0], Thing::World), 2.0)[1] * 255.0;
        let (mut n, mut wrong) = (0, [0; 2]);
        for y in 4..H - 4 {
            for x in 4..W - 4 {
                let at = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                let (p, _) = Scene::hit(&real, 2.0 + part, at);
                let ([u, _], near) = Scene::place(&two, p);
                // (The street over the wall, seen past it, that the newest no longer shows.)
                if p[0] < -1.5 && p[2] < 0.01 && (near < 0.0 || u < -0.01) {
                    n += 1;
                    // (The wall has one green all over.)
                    let i = (y * W + x) * 4 + 1;
                    for (wrong, is) in wrong.iter_mut().zip([&old, &new]) {
                        *wrong += i32::from((f32::from(is[i]) - wall).abs() < 6.0);
                    }
                }
            }
        }
        println!("wall where there is street, of {n}: {wrong:?}");
        assert!(n > 500 && wrong[1] * 2 < wrong[0], "{wrong:?} of {n}");
        assert!(wrong[0] * 3 > n, "{wrong:?} of {n}");
    }
}

/// On the software card: marks on the windscreen of the car round the head, whose motion the game tells wrong, stay on
/// the glass between two pictures. Without marks nothing is other than it was, to the bit.
#[test]
fn marks_on_the_glass_go_with_the_car() {
    let _one = one_software_card();
    BOARD_GOES.set(0.0);
    let at = |t: f32| {
        picture(
            1000 + (6.0 * t) as u32,
            [0.1 * t, 0.7 * t - 2.0, 1.2],
            0.0,
            0.0,
            [0.0; 3],
        )
    };
    let (zero, one, two) = (at(0.0), at(1.0), at(2.0));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        for marks in [true, false] {
            CABIN.set(Some(marks));
            let mut frame = card.frame(&two, 2.0, &one);
            let mut before = card.frame(&one, 1.0, &zero);
            // (Two pictures of the game: what is found in one is kept for as long as that one is shown.)
            let stamp = if marks { 50 } else { 60 };
            (before.stamp, frame.stamp) = (stamp, stamp + 1);
            let pair = Pair::of(one, two).unwrap();
            card.older = Some((before, Pair::of(zero, one).unwrap()));
            for part in [-0.7f32, -0.35] {
                let mut later = pair.later(part, [0.0; 3]).unwrap();
                later.held = false;
                let without = card.told(&frame, &pair, &later);
                later.glass = true;
                let with = card.told(&frame, &pair, &later);
                // Kept or looked for anew: the same.
                let gpu = card.ahead.gpu.as_mut().unwrap();
                let found = std::mem::take(&mut gpu.marked);
                assert!(found.contains(&Some((stamp + 1, false))), "{found:?}");
                assert!(with == card.told(&frame, &pair, &later), "{part}");
                if !marks {
                    assert!(without == with, "{part}: other without a mark");
                    continue;
                }
                let t = 2.0 + part;
                let want = Scene::colors(&at(t), t);
                // At the marks and right beside them, and elsewhere.
                let mut wrong = [[0.0f32; 3]; 2];
                for y in 4..H - 4 {
                    for x in 4..W - 4 {
                        let is = |dx: i32, dy: i32| {
                            let of =
                                |v: usize, d: i32, n: usize| (v as f32 + d as f32 + 0.5) / n as f32;
                            Scene::hit(&at(t), t, [of(x, dx, W), of(y, dy, H)]).1 == Thing::Mark
                        };
                        let near = [(0, 0), (3, 0), (-3, 0), (0, 3), (0, -3)];
                        let k = usize::from(!near.iter().any(|(dx, dy)| is(*dx, *dy)));
                        let i = y * W + x;
                        wrong[k][0] += 1.0;
                        wrong[k][1] += off(&without, &want, i);
                        wrong[k][2] += off(&with, &want, i);
                    }
                }
                let [[n, old, new], [_, old_rest, new_rest]] = wrong;
                println!("{part}: {n} at the marks, off {} without, {} with; the rest {old_rest}, {new_rest}", old / n, new / n);
                assert!(n > 1000.0 && new < 0.5 * old, "{wrong:?}");
                // (A mark that stays while the street goes uncovers more of it: a few pixels right beside are guessed.)
                let whole = [old + old_rest, new + new_rest];
                assert!(whole[1] < 0.6 * whole[0], "{wrong:?}");
            }
        }
        CABIN.set(None);
    }
}

/// On the software card: a thing whose parts say they go all ways, as loose hair, goes on as one.
#[test]
fn what_goes_all_ways_goes_on_together() {
    let _one = one_software_card();
    BOARD_HALF.set(0.8);
    WILD.set(3.0);
    let at = |seq: u32| picture(seq, [0.0, 0.0, 1.5], 0.0, 0.0, [0.0; 3]);
    let (then, now) = (at(100), at(106));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let frame = card.frame(&now, 1.0, &then);
        let pair = Pair::of(then, now).unwrap();
        let mut later = pair.later(1.0, [0.0; 3]).unwrap();
        let want = Scene::colors(&now, 2.0);
        let board: Vec<usize> = (0..W * H)
            .filter(|i| {
                let at = [
                    ((i % W) as f32 + 0.5) / W as f32,
                    ((i / W) as f32 + 0.5) / H as f32,
                ];
                Scene::hit(&now, 2.0, at).1 == Thing::Board
            })
            .collect();
        let [apart, together] = [false, true].map(|as_one| {
            (later.shadows, later.hair) = (false, as_one);
            let made = card.told(&frame, &pair, &later);
            board.iter().map(|i| off(&made, &want, *i)).sum::<f32>() / board.len() as f32
        });
        println!("the board: off by {apart:.2} each part its way, {together:.2} together");
        assert!(together < 0.6 * apart, "{apart} {together}");
    }
}

/// On the software card: the shadow of what moves goes along with it, and one that lies still beside it stays. Only
/// where the picture before was seen too: without it all is as if there were no shadows.
#[test]
fn a_shadow_goes_with_what_throws_it() {
    let _one = one_software_card();
    BOARD_GOES.set(0.5);
    BOARD_HALF.set(0.8);
    SHADOWS.set(true);
    let at = |seq: u32| picture(seq, [0.0, 0.0, 1.5], 0.0, 0.0, [0.0; 3]);
    let (then, now) = (at(100), at(106));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let pair = Pair::of(then, now).unwrap();
        let mut later = pair.later(1.0, [0.0; 3]).unwrap();
        let old = card.frame(&then, 0.0, &then);
        let mut frame = card.frame(&now, 1.0, &then);
        frame.stamp = old.stamp + 1;
        later.shadows = false;
        let without = card.told(&frame, &pair, &later);
        later.shadows = true;
        let alone = card.told(&frame, &pair, &later);
        card.told(&old, &pair, &later);
        let made = card.told(&frame, &pair, &later);
        let again = card.told(&frame, &pair, &later);
        assert!(made == again);
        let (was, want) = (Scene::colors(&now, 1.0), Scene::colors(&now, 2.0));
        // Of the ground: where the light changes until then, and where it does not.
        let (mut changes, mut stays) = ([0f32; 3], [0f32; 2]);
        for y in 4..H - 4 {
            for x in 4..W - 4 {
                let part = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                let ground = |t: f32| {
                    let (p, what) = Scene::hit(&now, t, part);
                    what == Thing::World && p[2] < 0.01
                };
                let i = y * W + x;
                // (Nothing before it lets the shadows be.)
                if ground(1.0) && ground(2.0) {
                    assert!(off(&alone, &without, i) < 1.0, "{x} {y}");
                }
                if !(ground(1.0) && ground(2.0)) {
                    continue;
                }
                if off(&was, &want, i) > 40.0 {
                    changes[0] += 1.0;
                    changes[1] += off(&without, &want, i);
                    changes[2] += off(&made, &want, i);
                } else {
                    stays[0] += 1.0;
                    stays[1] += f32::from(u8::from(off(&made, &want, i) > 20.0));
                }
            }
        }
        println!("the shadow (n, without, with): {changes:?}; the rest (n, wrong): {stays:?}");
        let [n, old, new] = changes;
        assert!(n > 200.0 && new < 0.35 * old, "{} {}", old / n, new / n);
        assert!(stays[1] < 0.01 * stays[0], "{stays:?}");
    }
}

/// Your shadow's way is yours over the ground: what goes along with you was, from the camera before, where it is now.
#[test]
fn your_shadow_goes_as_far_as_you_do() {
    let then = picture(100, [5.0, 7.0, 1.7], 30.0, 10.0, [0.10, 0.0, 0.20]);
    let now = picture(106, [5.1, 7.2, 1.7], 33.0, 14.0, [0.12, 0.0, 0.20]);
    let pair = Pair::of(then, now).unwrap();
    let way = pair.along_ground();
    let (to, from) = (now.place(), then.place());
    assert!((dot(way, way).sqrt() - (to[0] - from[0]).hypot(to[1] - from[1])).abs() < 1e-4);
    // On the ground 2 m ahead: as the shader has it (`to_before` of it less the way), and by the two cameras.
    let p = [to[0] + 0.3, to[1] + 2.0, 0.0];
    let x = now.axes().map(|a| dot(a, less(p, to)));
    let back = less(x, way);
    let was: V3 = pair.before.map(|r| dot([r[0], r[1], r[2]], back) + r[3]);
    let old = [p[0] - (to[0] - from[0]), p[1] - (to[1] - from[1]), p[2]];
    let want = then.axes().map(|a| dot(a, less(old, from)));
    assert!(same(was, want, 1e-4), "{was:?} {want:?}");
    // Up and down is no way over the ground.
    let up = picture(106, [5.0, 7.0, 1.8], 30.0, 10.0, [0.10, 0.0, 0.20]);
    let way = Pair::of(then, up).unwrap().along_ground();
    assert!(same(way, [0.0; 3], 1e-4), "{way:?}");
}

/// On the software card: half way between two pictures of somebody who walks to the right, their shadow is half way too,
/// though nothing in the picture throws it, with `on_road` and without; and a shadow
/// that lies still stays. Without `my_shadow` it stays behind.
#[test]
fn your_own_shadow_goes_with_you() {
    const GOES: f32 = 0.3;
    let _one = one_software_card();
    BOARD_HALF.set(0.0);
    SHADOWS.set(true);
    MINE.set(Some(GOES));
    let at = |t: f32| {
        let seq = 100 + (t * 6.0) as u32;
        picture(seq, [GOES * t, 0.0, 1.5], 0.0, 0.0, [0.0; 3])
    };
    let (then, now, half) = (at(0.0), at(1.0), at(0.5));
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        let mut card = Card::new();
        let pair = Pair::of(then, now).unwrap();
        let mut later = pair.later(-0.5, [0.0; 3]).unwrap();
        let old = card.frame(&then, 0.0, &then);
        let mut frame = card.frame(&now, 1.0, &then);
        frame.stamp = old.stamp + 1;
        card.told(&old, &pair, &later);
        // (With the light as it was in the newest, and as it is half way.)
        let (stayed, want) = (Scene::colors(&half, 1.0), Scene::colors(&half, 0.5));
        for on_road in [false, true] {
            (later.on_road, later.my_shadow) = (on_road, false);
            let without = card.told(&frame, &pair, &later);
            later.my_shadow = true;
            let made = card.told(&frame, &pair, &later);
            let (mut changes, mut stays) = ([0f32; 3], [0f32; 2]);
            for y in 4..H - 4 {
                for x in 12..W - 12 {
                    let part = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32];
                    // (The hand stays where the newest has it, and the ground beside it is another matter.)
                    let hand = (-12..=12).step_by(4).any(|d| {
                        let part = [part[0] + d as f32 / W as f32, part[1]];
                        let what = [0.5, 1.0].map(|t| Scene::hit(&half, t, part).1);
                        what.contains(&Thing::Hand)
                    });
                    if hand || Scene::hit(&half, 0.5, part).0[2] > 0.01 {
                        continue;
                    }
                    let i = y * W + x;
                    if off(&stayed, &want, i) > 40.0 {
                        changes[0] += 1.0;
                        changes[1] += off(&without, &want, i);
                        changes[2] += off(&made, &want, i);
                    } else {
                        stays[0] += 1.0;
                        stays[1] += f32::from(u8::from(off(&made, &want, i) > 20.0));
                    }
                }
            }
            println!("my shadow (n, without, with): {changes:?}; the rest (n, wrong): {stays:?}");
            let [n, old, new] = changes;
            assert!(n > 200.0 && new < 0.35 * old, "{} {}", old / n, new / n);
            assert!(stays[1] < 0.01 * stays[0], "{stays:?}");
        }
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
        let r = card.ahead.draw(
            &card.queue,
            &card.fence,
            Told {
                frame: &frame,
                pair: &pair,
            },
            None,
            &later,
            None,
        );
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
                        Thing::Hand | Thing::Cabin | Thing::Mark | Thing::Post => continue,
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
        let made = card.ahead.draw(
            &card.queue,
            &card.fence,
            Told {
                frame: &frame,
                pair: &pair,
            },
            None,
            &later,
            Some(2),
        );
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

/// The motion of a picture in which all stands still but what is nearer than 1.5 m, which goes with the body.
fn still_motion(
    pair: &Pair,
    depth: &[u8],
    (w, h): (u32, u32),
    used: (u32, u32),
    jitter: [f32; 2],
) -> Vec<u8> {
    let cam = &pair.now.cam;
    let half = (cam.fov_deg.to_radians() * 0.5).tan();
    let extent = [half * view_aspect(cam.aspect, used.0, used.1), half];
    let size = [used.0 as f32, used.1 as f32];
    let mut out = Vec::with_capacity(depth.len());
    for (i, z) in depth.chunks_exact(4).enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        if y >= h {
            break;
        }
        let z = f32::from_le_bytes(z.try_into().unwrap());
        let at = [x as f32 + 0.5 - jitter[0], y as f32 + 0.5 - jitter[1]];
        let v = [
            (at[0] / size[0] * 2.0 - 1.0 + cam.shift[0]) * extent[0],
            (1.0 - at[1] / size[1] * 2.0 + cam.shift[1]) * extent[1],
            -1.0,
        ];
        let rows = if z > cam.near / 1.5 {
            &pair.turned
        } else {
            &pair.before
        };
        let q = rows.map(|r| dot([r[0], r[1], r[2]], v) + r[3] * z / cam.near);
        let was = [
            (0.5 + 0.5 * (q[0] / -q[2] / extent[0] - cam.shift[0])) * size[0],
            (0.5 - 0.5 * (q[1] / -q[2] / extent[1] - cam.shift[1])) * size[1],
        ];
        for k in 0..2 {
            out.extend(half_of((was[k] - at[k]).clamp(-60_000.0, 60_000.0)).to_le_bytes());
        }
    }
    out
}

/// On this PC's card, without the game: `cargo test --release ahead_dumps -- --ignored --nocapture`, with
/// `VR_DUMPS` the folders (between `;`) of three pictures in a row (`a`, `b`, `c`: `vivr_host.dump2`) or of a
/// burst (`vivr_host.dump24`: every three in a row). The third told from the second, against the real one and
/// against the second shown again; and what the passes take. Then what `move_shadows` and `move_hair` change: how many
/// pixels, and how far off those are without and with them (`VR_ONLY`: with `shadows`, `hair`, `round` or `corners` alone; `VR_CAR`: those of the car too).
/// `VR_ALL`: as with `"all"`.
/// `VR_SKIP`: every so many pictures of a burst only, which turn by so much more from each to the next (its
/// motion is then made from the cameras, as if all but the cabin stood still).
/// `VR_OUT`: a folder for the told pictures.
#[test]
#[ignore]
fn ahead_dumps() {
    let out = std::env::var("VR_OUT").ok().map(std::path::PathBuf::from);
    let skip: usize = std::env::var("VR_SKIP").map_or(1, |v| v.parse().unwrap());
    let mut threes = Vec::new();
    for dir in std::env::var("VR_DUMPS").unwrap().split(';') {
        let dir = std::path::PathBuf::from(dir);
        let of = dir.file_name().unwrap().to_string_lossy().into_owned();
        threes.push((of.clone(), ["a", "b", "c"].map(|n| dir.join(n)), Vec::new()));
        for n in 0..crate::burst::COUNT - 2 * skip {
            let three = [0, 1, 2].map(|k| dir.join(format!("{:02}", n + k * skip)));
            let past = (n.saturating_sub(7)..n).map(|k| dir.join(format!("{k:02}")));
            let past = if skip == 1 {
                past.collect()
            } else {
                Vec::new()
            };
            threes.push((format!("{of}-{:02}", n + 2 * skip), three, past));
        }
    }
    // (Of a long recording only each `VR_EVERY`th.)
    let every = std::env::var("VR_EVERY").map_or(1, |v| v.parse().unwrap());
    // By how much each told picture is off, without and with: what changes of that from one to the next flickers.
    let mut was_off: Option<(u32, [Vec<f32>; 2])> = None;
    for (name, three, past) in threes.into_iter().step_by(every) {
        let [Some(a), Some(b), Some(c)] = three.map(Dumped::open) else {
            continue;
        };
        if a.info.contains("\nstamp = ") {
            let [x, y, z] = [&a, &b, &c].map(|d| d.number("stamp"));
            if y - x != skip as f32 || z - y != skip as f32 {
                println!("{name}: the game drew others in between");
                continue;
            }
        }
        let sa = a.seen(100, None);
        let room = sa.axes();
        let (sb, sc) = (b.seen(106, Some(&room)), c.seen(112, Some(&room)));
        // (Whatever it turned by: what it looks like is the question here.)
        let mut pair = match Pair::within(sa, sb, 60.0, true) {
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
        // SAFETY: Direct3D 12 calls on objects made here.
        unsafe {
            LoadLibraryW(w!("d3d12.dll")).unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
            let start = std::time::Instant::now();
            let mut card = Card::on(device.unwrap());
            println!("shaders made in {:.1?}", start.elapsed());
            let (device, queue) = (card.device.clone(), card.queue.clone());
            let up = |w, h, f, d: &[u8]| upload(&device, &queue, w, h, f, d);
            let last = b.file("color");
            let turned = pair;
            let frame_of = |d: &Dumped, seen: &Seen, stamp: u32| {
                let jitter = d.numbers("jitter", "[");
                let moves = if skip == 1 {
                    d.file("motion")
                } else {
                    let jitter = [jitter[0], jitter[1]];
                    still_motion(&turned, &d.file("depth"), (dw, dh), used, jitter)
                };
                let format = DXGI_FORMAT(d.number("color_format") as i32);
                Frame {
                    tex: up(w, h, format, &d.file("color")),
                    slot: 0,
                    fence_value: 0,
                    serial: 1,
                    width: w,
                    height: h,
                    format,
                    head_driven: true,
                    pose_seq: seen.seq,
                    fov_deg: seen.cam.fov_deg,
                    depth: Some(Depth {
                        tex: up(dw, dh, DXGI_FORMAT_R32_FLOAT, &d.file("depth")),
                        serial: 1,
                        size: (dw, dh),
                        used,
                        made: std::time::Instant::now(),
                        motion: Some(up(dw, dh, DXGI_FORMAT_R16G16_FLOAT, &moves)),
                        jitter: [jitter[0], jitter[1]],
                        mv_scale: [1.0, 1.0],
                        frame: None,
                    }),
                    ui: None,
                    eye: 0,
                    stamp,
                    cam: Some(seen.cam),
                    aspect: seen.cam.aspect,
                    shift: seen.cam.shift,
                }
            };
            let frame = frame_of(&b, &sb, 2);
            // (Of `round` or `corners` alone: the others are on in both.)
            let only = std::env::var("VR_ONLY").unwrap_or_default();
            let corners = only == "corners";
            let all = only == "round" || corners;
            pair.round = corners;
            let held = later.held;
            later = pair.later(1.0, sc.head.p).unwrap();
            (later.held, later.shadows, later.hair) = (held, all, all);
            later.corners = Corners::Off;
            if all {
                card.told(&frame_of(&a, &sa, 1), &pair, &later);
            }
            let mut without = card.told(&frame, &pair, &later);
            let middle = |card: &Card| {
                let mut took: Vec<[f64; 4]> = (0..16)
                    .filter_map(|n| card.ahead.timer.made().and_then(|t| t.of(n)))
                    .collect();
                took.sort_by(|a, b| a.iter().sum::<f64>().total_cmp(&b.iter().sum()));
                took.get(took.len() / 2).copied().unwrap_or_default()
            };
            for _ in 0..20 {
                card.told(&frame, &pair, &later);
            }
            let mut before = middle(&card);
            pair.round = all || only.is_empty();
            later = pair.later(1.0, sc.head.p).unwrap();
            later.held = held;
            (later.shadows, later.hair) = (all || only != "hair", all || only != "shadows");
            // (Those before, for the light and for what they saw behind things.)
            let past: Vec<Dumped> = past.into_iter().filter_map(Dumped::open).collect();
            let mut seen: Vec<Seen> = Vec::new();
            for d in &past {
                seen.push(d.seen(100, Some(&room)));
            }
            // Those before up to this one (its stamp `last`), twenty times.
            let told = |card: &mut Card, later: &Later, last: u32| {
                let first = last - past.len() as u32;
                for (n, d) in past.iter().enumerate().skip(1) {
                    if let Ok(p) = Pair::within(
                        Seen {
                            seq: 94,
                            ..seen[n - 1]
                        },
                        seen[n],
                        60.0,
                        true,
                    ) {
                        let mut l = p.later(0.5, seen[n].head.p).unwrap();
                        (l.held, l.shadows, l.hair, l.past) =
                            (later.held, later.shadows, later.hair, later.past);
                        l.corners = later.corners;
                        card.told(&frame_of(d, &seen[n], first + n as u32 - 1), &p, &l);
                    }
                }
                let (then, earlier) = (Seen { seq: 94, ..sa }, seen.last().copied());
                let p = earlier
                    .and_then(|e| Pair::within(Seen { seq: 88, ..e }, then, 60.0, true).ok());
                let a = frame_of(&a, &sa, last - 1);
                card.told(&a, p.as_ref().unwrap_or(&pair), later);
                let frame = frame_of(&b, &sb, last);
                let mut made = Vec::new();
                for _ in 0..20 {
                    made = card.told(&frame, &pair, later);
                }
                made
            };
            if corners {
                // (With what was seen behind things before, as the other has it.)
                later.corners = Corners::Off;
                without = told(&mut card, &later, 202);
                before = middle(&card);
                later.corners = if std::env::var("VR_CAR").is_ok() {
                    Corners::Car
                } else {
                    Corners::On
                };
            }
            let made = told(&mut card, &later, 102);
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
            // What the shadows change: how many pixels, off without and with them, far off without and with.
            let mut shadows = [0f64; 5];
            let mut signed = [(); 2].map(|()| vec![f32::NAN; (w * h) as usize]);
            // All, and beside edges of the depth: how many, the second again, the told one.
            let mut sums = [[0f64; 3]; 2];
            // And by where it is in the told picture, in tenths from the left.
            let mut tenths = [[0f64; 3]; 10];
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
                    let i = (p[1] as u32 * w + p[0] as u32) as usize;
                    for (so, p8) in signed.iter_mut().zip([&without, &made]) {
                        let all = |k| {
                            read(p8, p[0], p[1], k)
                                - f32::from(want[((y * w + x) * 4) as usize + k])
                        };
                        so[(y * w + x) as usize] = (0..3).map(all).sum::<f32>() / 3.0;
                    }
                    if super::tests::off(&made, &without, i) > 2.0 {
                        let old = off(&without);
                        let far = |v: f64| f64::from(u8::from(v > 25.0));
                        let add = [1.0, old, e1, far(old), far(e1)];
                        shadows.iter_mut().zip(add).for_each(|(s, v)| *s += v);
                    }
                    let (dx, dy) = (x * used.0 / w, y * used.1 / h);
                    let around = [(0, 0), (2, 0), (0, 2), (2, 2)]
                        .map(|(i, j)| z((dx + i).saturating_sub(1), (dy + j).saturating_sub(1)));
                    let (lo, hi) = around
                        .iter()
                        .fold((1f32, 0f32), |(l, h), z| (l.min(*z), h.max(*z)));
                    let tenth = &mut tenths[(p[0] / w as f32 * 10.0) as usize];
                    (tenth[0], tenth[1], tenth[2]) = (tenth[0] + 1.0, tenth[1] + e0, tenth[2] + e1);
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
                "{name} {w}x{h}: the body turned {:.1} deg: off from the real one: {}, at edges {}; card {:.3?} ms (the middle of {}); from left to right: {}",
                pair.angle.to_degrees() * pair.axis[2].signum(),
                mean(sums[0]),
                mean(sums[1]),
                took.get(took.len() / 2),
                took.len(),
                tenths.map(mean).join(", ")
            );
            let [n, old, new, far, still] = shadows;
            let stamp = if b.info.contains("\nstamp = ") {
                b.number("stamp") as u32
            } else {
                0
            };
            let mut flicker = [0f32; 3];
            if let Some((_, was)) = was_off.as_ref().filter(|(s, _)| *s + 1 == stamp) {
                for i in 0..(w * h) as usize {
                    let [a, b] = [0, 1].map(|k| (signed[k][i] - was[k][i]).abs());
                    let apart = (signed[0][i] - signed[1][i])
                        .abs()
                        .max((was[0][i] - was[1][i]).abs());
                    if apart > 2.0 && a.is_finite() && b.is_finite() {
                        flicker = [flicker[0] + 1.0, flicker[1] + a, flicker[2] + b];
                    }
                }
            }
            was_off = Some((stamp, signed));
            println!(
                "    shadows: {n} pixels changed, off {:.1} -> {:.1}, far off {far} -> {still}; card {before:.3?} ms without; flicker {} {:.1} -> {:.1}",
                old / n.max(1.0),
                new / n.max(1.0),
                flicker[0],
                flicker[1] / flicker[0].max(1.0),
                flicker[2] / flicker[0].max(1.0)
            );
            if let Some(out) = &out {
                std::fs::create_dir_all(out).unwrap();
                for (what, p) in [
                    ("last", &last),
                    ("old", &without),
                    ("told", &made),
                    ("real", &want),
                ] {
                    let path = out.join(format!("{name}_{what}.bmp"));
                    crate::render::tests::write_bmp(&path, w, h, p);
                }
            }
        }
    }
}

/// On this PC's card, without the game: `cargo test between_dumps -- --ignored --nocapture`, with `VR_DUMPS` the folders
/// (between `;`) of bursts: what the passes take for a moment between two pictures, from the newest alone and with the
/// one before (`VR_PART`: which, -0.5), and how many pixels that changes. `VR_OUT`: a folder for both. `VR_GLASS`,
/// `VR_OUTLINES`, `VR_AGAIN`, `VR_PASSING`, `VR_ON_ROAD`, `VR_OWN`: with `move_glass`, `move_outlines`, `move_again`, `move_passing`, `shadows_on_road`, `shadows_own`.
/// `VR_FLAT`: with `stereo_glass` too.
#[test]
#[ignore]
fn between_dumps() {
    let out = std::env::var("VR_OUT").ok().map(std::path::PathBuf::from);
    let part: f32 = std::env::var("VR_PART").map_or(-0.5, |v| v.parse().unwrap());
    let every = std::env::var("VR_EVERY").map_or(4, |v| v.parse().unwrap());
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
        let mut card = Card::on(device.unwrap());
        let (device, queue) = (card.device.clone(), card.queue.clone());
        for dir in std::env::var("VR_DUMPS").unwrap().split(';') {
            let dir = std::path::PathBuf::from(dir);
            for n in (2..crate::burst::COUNT).step_by(every) {
                let three = [2, 1, 0].map(|k| Dumped::open(dir.join(format!("{:02}", n - k))));
                let [Some(a), Some(b), Some(c)] = three else {
                    continue;
                };
                let [x, y, z] = [&a, &b, &c].map(|d| d.number("stamp"));
                if y - x != 1.0 || z - y != 1.0 {
                    println!("{n}: the game drew others in between");
                    continue;
                }
                let sa = a.seen(100, None);
                let room = sa.axes();
                let (sb, sc) = (b.seen(106, Some(&room)), c.seen(112, Some(&room)));
                let (Ok(then), Ok(pair)) = (Pair::of(sa, sb), Pair::of(sb, sc)) else {
                    println!("{n}: no pair");
                    continue;
                };
                let frame_of = |d: &Dumped, seen: &Seen| {
                    let of = |k: &str| d.number(k) as u32;
                    let (size, used) = (
                        (of("depth_width"), of("depth_height")),
                        (of("depth_used_width"), of("depth_used_height")),
                    );
                    let (w, h) = (of("color_width"), of("color_height"));
                    let jitter = d.numbers("jitter", "[");
                    let format = DXGI_FORMAT(d.number("color_format") as i32);
                    let small = |f, name| upload(&device, &queue, size.0, size.1, f, &d.file(name));
                    Frame {
                        tex: upload(&device, &queue, w, h, format, &d.file("color")),
                        slot: 0,
                        fence_value: 0,
                        serial: 1,
                        width: w,
                        height: h,
                        format,
                        head_driven: true,
                        pose_seq: seen.seq,
                        fov_deg: seen.cam.fov_deg,
                        depth: Some(Depth {
                            tex: small(DXGI_FORMAT_R32_FLOAT, "depth"),
                            serial: 1,
                            size,
                            used,
                            made: std::time::Instant::now(),
                            motion: Some(small(DXGI_FORMAT_R16G16_FLOAT, "motion")),
                            jitter: [jitter[0], jitter[1]],
                            mv_scale: [1.0, 1.0],
                            frame: None,
                        }),
                        ui: None,
                        eye: 0,
                        stamp: of("stamp"),
                        cam: Some(seen.cam),
                        aspect: seen.cam.aspect,
                        shift: seen.cam.shift,
                    }
                };
                let (older, frame) = (frame_of(&b, &sb), frame_of(&c, &sc));
                let mut later = pair.later(part, sc.head.p).unwrap();
                later.held = std::env::var_os("VR_ALL").is_none();
                let mut made = Vec::new();
                for before in [None, Some((older, then))] {
                    later.glass = before.is_some() && std::env::var("VR_GLASS").is_ok();
                    later.flat_marks = std::env::var("VR_FLAT").is_ok();
                    later.outlines = std::env::var("VR_OUTLINES").is_ok();
                    later.again = std::env::var("VR_AGAIN").is_ok();
                    later.passing = std::env::var("VR_PASSING").is_ok();
                    if let Some(c) = std::env::var("VR_CRISP").ok().and_then(|v| v.parse().ok()) {
                        later.crisp = c;
                    }
                    later.on_road = std::env::var("VR_ON_ROAD").is_ok();
                    later.my_shadow = std::env::var("VR_OWN").is_ok();
                    card.older = before;
                    let mut told = Vec::new();
                    let mut first = [0.0; 4];
                    // (The first shown of each of the game's pictures looks for the marks on the glass and for what goes fast.)
                    for anew in [true, false] {
                        for _ in 0..20 {
                            if let Some(gpu) = card.ahead.gpu.as_mut().filter(|_| anew) {
                                gpu.marked =
                                    gpu.marked.map(|m| m.filter(|(s, _)| *s != frame.stamp));
                                for f in &mut gpu.fasts {
                                    *f = f.filter(|s| *s != frame.stamp);
                                }
                            }
                            told = card.told(&frame, &pair, &later);
                        }
                        let mut took: Vec<[f64; 4]> = (0..16)
                            .filter_map(|n| card.ahead.timer.made().and_then(|t| t.of(n)))
                            .collect();
                        took.sort_by(|a, b| a.iter().sum::<f64>().total_cmp(&b.iter().sum()));
                        let took = took[took.len() / 2];
                        if anew {
                            first = took;
                        } else {
                            if later.glass || later.passing {
                                println!("{n}: {:.3} ms for the first", first.iter().sum::<f64>());
                            }
                            made.push((told.clone(), took));
                        }
                    }
                }
                let [(old, t0), (new, t1)] = &made[..] else {
                    panic!()
                };
                let all = old.len() / 4;
                let other = (0..all)
                    .filter(|i| super::tests::off(old, new, *i) > 4.0)
                    .count();
                println!(
                    "{n}: {t0:.3?} ms ({:.3}) from the newest alone, {t1:.3?} ({:.3}) with the one before; {:.2} % of the pixels are others",
                    t0.iter().sum::<f64>(),
                    t1.iter().sum::<f64>(),
                    100.0 * other as f64 / all as f64
                );
                if let Some(out) = &out {
                    std::fs::create_dir_all(out).unwrap();
                    for (what, p) in [("alone", old), ("both", new)] {
                        let of = dir.file_name().unwrap().to_string_lossy();
                        let path = out.join(format!("{of}-{n:02}_{what}.bmp"));
                        crate::render::tests::write_bmp(&path, frame.width, frame.height, p);
                    }
                }
            }
        }
    }
}
