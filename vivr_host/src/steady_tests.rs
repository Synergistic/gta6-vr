//! `steady.rs` against made-up hands: what the runtime would say of them, at 90 headset frames a second,
//! the game taking every third.

use super::*;

const DT: f32 = 1.0 / 90.0;
/// The runtime predicts by this much by itself: from now until the frame is shown (s). A guess.
const SHOWN_S: f32 = 0.025;
const DEG: f32 = std::f32::consts::PI / 180.0;
const AXIS: V3 = [0.0, 1.0, 0.0];

/// Even random numbers from -1 to 1.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }

    /// About a bell curve of size `by`.
    fn bell(&mut self, by: f32) -> f32 {
        (0..3).map(|_| self.roll()).sum::<f32>() * by
    }
}

/// A hand's shake: eight waves from 6 to 12 Hz, `by` in size (rms), and its speed.
struct Tremor([[f32; 2]; 8], f32);

impl Tremor {
    fn new(dice: &mut Dice, by: f32) -> Tremor {
        Tremor(
            std::array::from_fn(|i| {
                let hz = 6.0 + 6.0 * (i as f32 + 0.5 + 0.4 * dice.roll()) / 8.0;
                [
                    hz * std::f32::consts::TAU,
                    dice.roll() * std::f32::consts::PI,
                ]
            }),
            by / 2.0,
        )
    }

    fn at(&self, t: f32) -> [f32; 2] {
        let sum = |f: &dyn Fn(&[f32; 2]) -> f32| self.1 * self.0.iter().map(f).sum::<f32>();
        [
            sum(&|[w, p]| (w * t + p).sin()),
            sum(&|[w, p]| w * (w * t + p).cos()),
        ]
    }
}

/// A made-up hand: `go` says how far along it is (m along x, degrees round y) and how fast, at a time.
struct Trial<'a> {
    go: &'a dyn Fn(f32) -> [[f32; 2]; 2],
    /// Its shake, and the tracking's errors: of the place and of the speed (rms; m, degrees).
    shake: [f32; 2],
    errors: [[f32; 2]; 2],
    predict_s: f32,
    much: f32,
    seconds: f32,
}

/// At each headset frame: the time it is shown, the real hand then, as the runtime says it, as given.
type Look = (f32, [f32; 2], [f32; 2], [f32; 2]);
type Seen = Vec<Look>;

fn run(trial: &Trial) -> Seen {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let tremor = [0, 1].map(|k| Tremor::new(&mut dice, trial.shake[k]));
    let mut hand = Steady::default();
    let mut errs = [0.0f32; 2];
    (0..(trial.seconds / DT) as usize)
        .map(|i| {
            let t = i as f32 * DT;
            let real = (trial.go)(t);
            let (mut at, mut speed) = ([0.0; 2], [0.0; 2]);
            for k in 0..2 {
                let [x, v] = tremor[k].at(t);
                // (The speed's errors hang together for some frames, as a sensor's do.)
                errs[k] = 0.5 * errs[k] + 0.87 * dice.bell(trial.errors[1][k]);
                at[k] = real[k][0] + x + dice.bell(trial.errors[0][k]);
                speed[k] = real[k][1] + v + errs[k];
            }
            let pose = |later: f32| {
                let v = [0, 1].map(|k| at[k] + speed[k] * (SHOWN_S + later));
                Pose {
                    p: [v[0], 1.2, -0.5],
                    q: turned([0.0, 0.0, 0.0, 1.0], times(AXIS, v[1] * DEG)),
                }
            };
            let probe_s = trial.predict_s.max(PROBE_S);
            let told = Told {
                shown: pose(0.0),
                probe: pose(probe_s),
                probe_s,
                ahead: pose(trial.predict_s),
                ahead_s: trial.predict_s,
                tracked: true,
            };
            let flat = |p: Pose| {
                let turn = turn_between([0.0, 0.0, 0.0, 1.0], p.q);
                [p.p[0], turn[1] / DEG]
            };
            let out = hand.step(&told, trial.much, DT);
            let real = (trial.go)(t + SHOWN_S).map(|v| v[0]);
            (t + SHOWN_S, real, flat(told.ahead), flat(out))
        })
        .collect()
}

fn rms(v: impl Iterator<Item = f32>) -> f32 {
    let (n, sum) = v.fold((0, 0.0), |(n, s), x| (n + 1, s + x * x));
    (sum / n.max(1) as f32).sqrt()
}

/// A hand held out: (place mm, turn degrees) as told and as given, of what the game takes.
fn still(predict_ms: f32, much: f32, worse: f32) -> [[f32; 2]; 2] {
    let seen = run(&Trial {
        go: &|_| [[0.0; 2]; 2],
        shake: [0.0005, 0.12],
        errors: [[0.0002 * worse, 0.02 * worse], [0.01 * worse, 1.2 * worse]],
        predict_s: predict_ms * 1e-3,
        much,
        seconds: 60.0,
    });
    let of = |f: fn(&Look) -> [f32; 2]| {
        [0, 1].map(|k| rms(seen.iter().skip(90).step_by(3).map(|s| f(s)[k])))
    };
    [of(|s| s.2), of(|s| s.3)].map(|v| [v[0] * 1000.0, v[1]])
}

/// By how much (ms) `got` is behind the real hand between two times: the delay with the least error.
fn behind(
    seen: &Seen,
    go: &dyn Fn(f32) -> [[f32; 2]; 2],
    k: usize,
    span: [f32; 2],
    given: bool,
) -> f32 {
    let error = |ms: f32| {
        rms(seen
            .iter()
            .filter(|s| (span[0]..span[1]).contains(&s.0))
            .map(|s| (if given { s.3 } else { s.2 })[k] - go(s.0 - ms * 1e-3)[k][0]))
    };
    (-100..150)
        .map(|ms| ms as f32)
        .min_by(|a, b| error(*a).total_cmp(&error(*b)))
        .unwrap()
}

/// From 0 to 1 and back to a stop in `t` of `long` as an arm does it, and its speed.
fn reach(t: f32, long: f32) -> [f32; 2] {
    let u = (t / long).clamp(0.0, 1.0);
    [
        u * u * u * (10.0 - 15.0 * u + 6.0 * u * u),
        30.0 * u * u * (1.0 - u) * (1.0 - u) / long,
    ]
}

/// A quick reach (0.5 m and 60 degrees in 0.45 s, from 1 s on).
fn quick(t: f32) -> [[f32; 2]; 2] {
    let [x, v] = reach(t - 1.0, 0.45);
    [[0.5 * x, 0.5 * v], [60.0 * x, 60.0 * v]]
}

/// A slow even aim from 1 s to 2.5 s: 5 cm/s and 10 degrees/s, 0.1 s to get going and to stop.
fn slow(t: f32) -> [[f32; 2]; 2] {
    let way = |t: f32| {
        let t = t.max(0.0);
        if t < 0.1 {
            [5.0 * t * t, 10.0 * t]
        } else {
            [t - 0.05, 1.0]
        }
    };
    let ([a, va], [b, vb]) = (way(t - 1.0), way(t - 2.5));
    [
        [0.05 * (a - b), 0.05 * (va - vb)],
        [10.0 * (a - b), 10.0 * (va - vb)],
    ]
}

/// 1.5 m/s and 300 degrees/s, then still within 60 ms (at 1.36 s).
fn stop(t: f32) -> [[f32; 2]; 2] {
    let up = |t: f32, long: f32| {
        let t = t.max(0.0);
        if t < long {
            [0.5 * t * t / long, t / long]
        } else {
            [t - 0.5 * long, 1.0]
        }
    };
    let ([a, va], [b, vb]) = (up(t - 0.8, 0.15), up(t - 1.3, 0.06));
    [
        [1.5 * (a - b), 1.5 * (va - vb)],
        [300.0 * (a - b), 300.0 * (va - vb)],
    ]
}

fn clean(go: &dyn Fn(f32) -> [[f32; 2]; 2], predict_ms: f32, much: f32) -> Seen {
    run(&Trial {
        go,
        shake: [0.0; 2],
        errors: [[0.0; 2]; 2],
        predict_s: predict_ms * 1e-3,
        much,
        seconds: 4.0,
    })
}

const PREDICTED: [f32; 3] = [0.0, 25.0, 50.0];

/// `cargo test steady -- --nocapture` prints the numbers.
#[test]
fn a_hand_held_out_is_steady_whatever_is_predicted() {
    for ms in PREDICTED {
        for worse in [1.0, 3.0] {
            let [told, given] = still(ms, 0.5, worse);
            println!("held out, predict_ms {ms}, tracking errors x{worse}: {:.2} mm {:.2} deg -> {:.2} mm {:.2} deg", told[0], told[1], given[0], given[1]);
            for k in 0..2 {
                assert!(
                    given[k] * if worse > 1.0 { 1.7 } else { 2.8 } < told[k],
                    "{ms} {worse} {told:?} {given:?}"
                );
            }
            if worse == 1.0 {
                assert!(given[0] < 0.45 && given[1] < 0.12, "{ms} {given:?}");
            }
        }
    }
    // More of the setting is steadier, and none of it is what the runtime says.
    let [told, none] = still(25.0, 0.0, 1.0);
    assert_eq!(told, none);
    let (some, more) = (still(25.0, 0.25, 1.0)[1], still(25.0, 1.0, 1.0)[1]);
    assert!(
        some[0] < told[0] && more[0] < some[0] && more[1] < some[1],
        "{some:?} {more:?}"
    );
}

#[test]
fn a_quick_move_is_not_held_back() {
    for ms in PREDICTED {
        let seen = clean(&quick, ms, 0.5);
        for k in 0..2 {
            let [told, given] = [false, true].map(|g| behind(&seen, &quick, k, [1.0, 1.45], g));
            println!(
                "quick reach, predict_ms {ms}, {}: behind {told} -> {given} ms",
                ["place", "turn"][k]
            );
            assert!((given - told).abs() <= 2.0, "{ms} {k} {told} {given}");
        }
    }
}

#[test]
fn a_slow_aim_is_where_the_eye_has_it() {
    for ms in PREDICTED {
        let seen = clean(&slow, ms, 0.5);
        for k in 0..2 {
            let [told, given] = [false, true].map(|g| behind(&seen, &slow, k, [1.1, 2.4], g));
            let most = seen
                .iter()
                .map(|s| (s.1[k] - s.3[k]).abs())
                .fold(0.0, f32::max);
            println!("slow aim, predict_ms {ms}, {}: behind {told} -> {given} ms, most {:.2} from the hand", ["place (m/100)", "turn (deg)"][k], most * [100.0, 1.0][k]);
            assert!(
                given < 45.0 && most < [0.003, 0.6][k],
                "{ms} {k} {given} {most}"
            );
        }
    }
}

#[test]
fn a_sudden_stop_goes_no_further_past_it_than_before_and_is_still_soon() {
    for ms in PREDICTED {
        let seen = clean(&stop, ms, 0.5);
        let end = stop(3.0).map(|v| v[0]);
        for k in 0..2 {
            let past = |given: bool| {
                let it = seen
                    .iter()
                    .map(|s| if given { s.3 } else { s.2 }[k] - end[k]);
                it.fold(0.0, f32::max)
            };
            let left = seen
                .iter()
                .filter(|s| s.0 > 1.56)
                .map(|s| (s.3[k] - end[k]).abs())
                .fold(0.0, f32::max);
            println!(
                "sudden stop, predict_ms {ms}, {}: past it {:.3} -> {:.3}, 0.2 s later {left:.4}",
                ["m", "deg"][k],
                past(false),
                past(true)
            );
            assert!(past(true) <= past(false) * 1.02, "{ms} {k}");
            assert!(left < [0.002, 0.3][k], "{ms} {k} {left}");
        }
    }
}

/// From rest to quick the hand given goes up by degrees: no step that the runtime's own pose has not.
#[test]
fn there_is_no_step_between_still_and_quick() {
    let go = |t: f32| {
        // Ever faster: 0 to 1 m/s and 80 degrees/s in 4 s.
        let t = t.max(0.0);
        [[0.125 * t * t, 0.25 * t], [10.0 * t * t, 20.0 * t]]
    };
    let seen = clean(&go, 25.0, 0.5);
    for k in 0..2 {
        for s in seen.windows(2) {
            let step = s[1].3[k] - s[0].3[k];
            let real = go(s[1].0)[k][1] * DT;
            assert!(
                step > -1e-4 && step < real * 1.6 + [0.0006, 0.12][k],
                "{} {k} {step} {real}",
                s[0].0
            );
        }
    }
}

fn still_told(p: V3, tracked: bool) -> Told {
    let at = |x: f32| Pose {
        q: [0.0, 0.0, 0.0, 1.0],
        p: [p[0] + x, p[1], p[2]],
    };
    Told {
        shown: at(0.0),
        probe: at(0.01),
        probe_s: 0.025,
        ahead: at(0.01),
        ahead_s: 0.025,
        tracked,
    }
}

#[test]
fn a_hand_out_of_sight_is_not_predicted_and_one_never_seen_is() {
    // 0.4 m/s: all of it is predicted, 1 cm.
    for (ever, wants) in [(true, 0.0), (false, 0.01)] {
        let mut hand = Steady::default();
        let mut x = 0.0;
        for i in 0..90 {
            x = i as f32 * 0.4 * DT;
            hand.step(&still_told([x, 1.0, 0.0], ever && i < 30), 0.5, DT);
        }
        let ahead = hand.given.unwrap().p[0] - x;
        assert!((ahead - wants).abs() < 0.002, "{ever} {ahead}");
    }
}

/// A hand found again elsewhere, or a new middle of the room, is taken at once; a turn told with the other sign is
/// the same turn.
#[test]
fn a_jump_is_taken_at_once() {
    let mut hand = Steady::default();
    hand.step(&still_told([0.0, 1.0, 0.0], true), 0.5, DT);
    let far = still_told([1.0, 1.0, 0.0], true);
    assert!(size(less(hand.step(&far, 0.5, DT).p, far.ahead.p)) < 1e-3);
    let mut other = far;
    for p in [&mut other.shown, &mut other.probe, &mut other.ahead] {
        p.q = p.q.map(|v| -v);
    }
    let q = hand.step(&other, 0.5, DT).q;
    assert!(size(turn_between(q, far.ahead.q)) < 1e-4);
    assert!(crate::math::is_unit(q));
}

#[test]
fn the_log_says_how_much_a_hand_shakes() {
    let mut hands = Hands::default();
    assert!(hands.note().is_none());
    let mut dice = Dice(7);
    for i in 0..900 {
        let dt = hands.next(i * 11_111_111);
        let mut told = still_told([dice.bell(0.001), 1.0, 0.0], i % 2 == 0);
        (told.probe, told.ahead) = (told.shown, told.shown);
        hands.step(1, &told, 0.5, dt);
    }
    let [told, given] = [hands.told[1], hands.given[1]].map(|mut s| s.take(900));
    assert!(
        (0.8..1.3).contains(&told[0]) && given[0] < 0.5 * told[0],
        "{told:?} {given:?}"
    );
    let note = hands.note().unwrap();
    assert!(
        note.contains("right held still or moved slowly 99 %")
            && note.contains("not seen by the cameras 50 %"),
        "{note}"
    );
    assert!(hands.note().is_none());
}
