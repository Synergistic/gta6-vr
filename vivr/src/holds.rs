//! How the left hand's fingers lie on what it holds: round the other hand under a pistol, under a
//! fore-end, round an upright handle, a magazine, a loose round, over a slide, on a bolt's handle.
//!
//! Made for this mod (1-1-2027), in place of a table of poses for each gun whose origin was not
//! clear. None of its numbers was used. What these were worked out from:
//!
//! - the left hand's bones in the game: where each finger begins in the palm and the thumb's first
//!   bone, from this mod's own log of the player's skeleton (`vr arms`, run 63). The lengths of the
//!   fingers' bones are an adult's: Buryanov and Kotiuk, "Proportions of hand segments",
//!   Int. J. Morphol. 28(3), 2010, table I (the thumb's first bone is the game's to the millimetre);
//! - the thing held as a plain shape (a box with round edges, a rod) of an ordinary size, where this
//!   mod puts it in the hand (magazine.rs, `in_hand`; twohand.rs);
//! - the way a hand shuts on a thing: the joints together until a bone touches, then those after it.
//!   The tests below do that again and must come to the same degrees; the thumb
//!   was found by trying its angles for the ones that touch the thing best without going into it or
//!   through the fingers.
//!
//! The sizes of the game's own models are not known here: how a hand looks on each gun is to be seen
//! in the game.

use crate::action::Kind;
use crate::arsenal::Fingers;

/// Round the other hand, which has the pistol's grip; the thumb along the gun.
pub const FIST: Fingers = [
    [24.0, 28.0, 6.0, 4.0],
    [3.0, 27.0, 34.0, 22.0],
    [0.0, 28.0, 36.0, 25.0],
    [-2.0, 27.0, 32.0, 20.0],
    [-5.0, 20.0, 25.0, 15.0],
];

/// A fore-end or a pump, held up from below, the palm turned to it and the fingers slanting across
/// (twohand.rs, `support_turn`).
pub const FORE_END: Fingers = [
    [40.0, 16.0, 12.0, 12.0],
    [3.0, 18.0, 40.0, 42.0],
    [0.0, 30.0, 60.0, 38.0],
    [-2.0, 41.0, 54.0, 43.0],
    [-5.0, 40.0, 48.0, 28.0],
];

/// An upright handle (twohand.rs, `HANDLES`).
pub const UPRIGHT: Fingers = [
    [44.0, 28.0, 8.0, 12.0],
    [3.0, 41.0, 50.0, 30.0],
    [0.0, 45.0, 54.0, 35.0],
    [-2.0, 42.0, 51.0, 31.0],
    [-5.0, 33.0, 40.0, 24.0],
];

/// A narrow magazine: pistols, submachine guns.
pub const NARROW: Fingers = [
    [24.0, 24.0, 12.0, 12.0],
    [3.0, 9.0, 53.0, 52.0],
    [0.0, 15.0, 79.0, 50.0],
    [-2.0, 18.0, 79.0, 50.0],
    [-5.0, 17.0, 64.0, 40.0],
];

/// A rifle's magazine, too deep for the index to come round.
pub const DEEP: Fingers = [
    [24.0, 40.0, 4.0, 12.0],
    [3.0, 6.0, 11.0, 27.0],
    [0.0, 10.0, 45.0, 47.0],
    [-2.0, 11.0, 57.0, 55.0],
    [-5.0, 10.0, 27.0, 37.0],
];

/// A machine gun's box or drum: the flat hand against its side.
pub const BOX: Fingers = [
    [52.0, 44.0, 0.0, 12.0],
    [3.0, 0.0, 3.0, 22.0],
    [0.0, 2.0, 8.0, 25.0],
    [-2.0, 2.0, 11.0, 27.0],
    [-5.0, 1.0, 5.0, 23.0],
];

/// A cartridge, a shell, a grenade: it lies on the bent fingers, pointing ahead, and the thumb is on
/// its rim.
pub const CARTRIDGE: Fingers = [
    [38.0, -2.0, 4.0, 4.0],
    [-14.0, 24.0, 28.0, 18.0],
    [0.0, 20.0, 25.0, 15.0],
    [-2.0, 26.0, 32.0, 19.0],
    [-5.0, 32.0, 38.0, 23.0],
];
pub const SHELL: Fingers = [
    [40.0, 0.0, 4.0, 2.0],
    [-14.0, 22.0, 26.0, 18.0],
    [0.0, 18.0, 22.0, 14.0],
    [-2.0, 24.0, 31.0, 19.0],
    [-5.0, 32.0, 38.0, 23.0],
];
pub const GRENADE: Fingers = [
    [44.0, 6.0, 4.0, 0.0],
    [0.0, 25.0, 32.0, 20.0],
    [0.0, 13.0, 17.0, 12.0],
    [-2.0, 16.0, 20.0, 13.0],
    [-5.0, 24.0, 28.0, 17.0],
];

/// A pistol's slide, from above: the fingers over one side of it, the thumb on the other.
const SLIDE: Fingers = [
    [52.0, 8.0, 16.0, 12.0],
    [3.0, 0.0, 90.0, 56.0],
    [0.0, 6.0, 89.0, 55.0],
    [-2.0, 6.0, 84.0, 51.0],
    [-5.0, 1.0, 74.0, 44.0],
];

/// The handle of a bolt, in the fist.
const BOLT: Fingers = [
    [12.0, 36.0, 16.0, 12.0],
    [3.0, 3.0, 100.0, 65.0],
    [0.0, 19.0, 100.0, 65.0],
    [-2.0, 18.0, 100.0, 65.0],
    [-5.0, 6.0, 94.0, 57.0],
];

/// On what is drawn back to load a gun. (A pump is held as the fore-end it is.)
pub fn working(kind: Kind) -> &'static Fingers {
    match kind {
        Kind::Slide => &SLIDE,
        Kind::Pump => &FORE_END,
        Kind::Handle => &BOLT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingers::{cross, lay_finger, unit, JOINTS};
    use crate::head::{qmul, rotate};
    use viper_rt::math::Vec3;

    const fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x, y, z }
    }

    /// Where each finger's moving bones begin in the hand (m; x along the fingers, y to the thumb's
    /// side, z out of the palm). The thumb's and the palm's bones are from the log, the knuckles at
    /// the end of those, spread as a hand's are.
    const FROM: [Vec3; 5] = [
        v(0.015, 0.018, 0.017),
        v(0.077, 0.024, 0.004),
        v(0.077, 0.004, 0.002),
        v(0.076, -0.016, 0.002),
        v(0.072, -0.034, 0.004),
    ];
    /// The bones' lengths (the last with the finger's tip) and how thick the finger is there, as a
    /// radius.
    const LONG: [[f32; 3]; 5] = [
        [0.0460, 0.0316, 0.0274],
        [0.0398, 0.0224, 0.0196],
        [0.0446, 0.0263, 0.0214],
        [0.0414, 0.0257, 0.0213],
        [0.0327, 0.0181, 0.0197],
    ];
    const THICK: [[f32; 3]; 5] = [
        [0.011, 0.010, 0.009],
        [0.009, 0.008, 0.007],
        [0.009, 0.008, 0.007],
        [0.009, 0.008, 0.007],
        [0.008, 0.007, 0.006],
    ];

    /// A box with round edges: its middle, its axis and the way its depth goes, half its sizes
    /// (depth, width, along the axis), how round.
    struct Thing(Vec3, Vec3, Vec3, [f32; 3], f32);

    impl Thing {
        /// How far `p` is from its skin (below 0: inside).
        fn far(&self, p: Vec3) -> f32 {
            let axis = unit(self.1).unwrap();
            let deep = unit(self.2 - axis * self.2.dot(axis)).unwrap();
            let d = p - self.0;
            let out = [d.dot(deep), d.dot(cross(axis, deep)), d.dot(axis)];
            let q: [f32; 3] = core::array::from_fn(|i| out[i].abs() - self.3[i] + self.4);
            let o = v(q[0].max(0.0), q[1].max(0.0), q[2].max(0.0)).length();
            o + q[0].max(q[1]).max(q[2]).min(0.0) - self.4
        }
    }

    const X: Vec3 = v(1.0, 0.0, 0.0);
    const Y: Vec3 = v(0.0, 1.0, 0.0);
    /// A magazine's axis in the hand (magazine.rs, `in_hand`), and a fore-end's (twohand.rs: the
    /// fingers 65 degrees across it).
    const MAG: Vec3 = v(0.288, 0.958, 0.0);
    const ALONG_GUN: Vec3 = v(0.423, 0.906, 0.0);
    const ON: f32 = 1.0;

    /// The things the whole hand shuts on. Two are as thick as said but begin at the palm: a fist
    /// 62 mm wide (the grip and the fingers round it), a box 60 mm wide.
    fn held() -> [(&'static str, Fingers, Thing); 8] {
        let mag = |deep: f32, wide: f32, z: f32| {
            let half = [deep / 2.0, wide / 2.0, ON];
            Thing(v(0.085, -0.005, z), MAG, X, half, 0.005)
        };
        let rod = |x: f32, z: f32, axis: Vec3, r: f32| {
            Thing(v(x, 0.0, z), axis, v(0.0, 0.0, 1.0), [r, r, ON], r)
        };
        let box_of = |z: f32, half: [f32; 3], r: f32| Thing(v(0.080, 0.0, z), Y, X, half, r);
        [
            (
                "fist",
                FIST,
                // (Its top is the web of its thumb: the left one lies over that.)
                Thing(v(0.080, -0.030, 0.065), Y, X, [0.041, 0.031, 0.065], 0.022),
            ),
            ("fore-end", FORE_END, rod(0.080, 0.0425, ALONG_GUN, 0.0225)),
            ("upright", UPRIGHT, rod(0.080, 0.050, Y, 0.017)),
            ("narrow", NARROW, mag(0.036, 0.023, 0.030)),
            ("deep", DEEP, mag(0.060, 0.024, 0.030)),
            ("box", BOX, mag(0.090, 0.060, 0.043)),
            ("slide", SLIDE, box_of(0.0425, [0.0135, 0.030, ON], 0.003)),
            ("bolt", BOLT, rod(0.080, 0.020, Y, 0.007)),
        ]
    }

    /// The ends of a finger's three moving bones, laid as the game's are (fingers.rs).
    fn bones(f: usize, deg: &[f32; 4]) -> [Vec3; 4] {
        let none = [0.0, 0.0, 0.0, 1.0];
        let palm = usize::from(f != 0);
        let mut place = [[0.0f32; 3]; JOINTS];
        for j in 1..3 + palm {
            place[j][0] = if j == palm {
                0.06
            } else {
                LONG[f][j - 1 - palm]
            };
        }
        let turns = lay_finger(
            none,
            X,
            Y,
            v(0.0, 0.0, 1.0),
            f == 0,
            3 + palm,
            &[none; JOINTS],
            &place,
            deg,
        );
        let mut q = none;
        let mut at = [FROM[f]; 4];
        for (j, t) in turns.iter().enumerate().take(3 + palm) {
            q = qmul(q, *t);
            if j >= palm {
                at[j - palm + 1] = at[j - palm] + rotate(q, X) * LONG[f][j - palm];
            }
        }
        at
    }

    fn points(a: Vec3, b: Vec3) -> impl Iterator<Item = Vec3> {
        (0..=6).map(move |i| a + (b - a) * (i as f32 / 6.0))
    }

    /// How far each bone's skin is from the thing's.
    fn gaps(t: &Thing, f: usize, deg: &[f32; 4]) -> [f32; 3] {
        let at = bones(f, deg);
        core::array::from_fn(|j| {
            points(at[j], at[j + 1])
                .map(|p| t.far(p))
                .fold(f32::MAX, f32::min)
                - THICK[f][j]
        })
    }

    /// A finger shut on a thing (see the top of this file).
    fn shut(t: &Thing, f: usize, side: f32) -> [f32; 4] {
        const MOST: [f32; 3] = [75.0, 100.0, 65.0];
        let least = |d: &[f32; 4], from: usize| {
            gaps(t, f, d)[from..]
                .iter()
                .fold(f32::MAX, |a, b| a.min(*b))
        };
        let mut d = [side, 0.0, 0.0, 0.0];
        // All three together...
        for i in 1..=MOST[0] as u32 {
            let i = i as f32;
            let to = [side, i, (1.2 * i).round(), (0.7 * i).round()];
            if least(&to, 0) < 0.0 {
                break;
            }
            d = to;
        }
        while d[1] < 10.0 && least(&[side, d[1] + 1.0, d[2], d[3]], 0) >= 0.0 {
            d[1] += 1.0;
        }
        // ...then the last two, which share a tendon...
        while d[2] < MOST[1] {
            let to = [
                side,
                d[1],
                d[2] + 1.0,
                d[3].max((0.6 * (d[2] + 1.0)).round()),
            ];
            if least(&to, 1) < 0.0 {
                break;
            }
            d = to;
        }
        // ...then the last alone, a little.
        let most = MOST[2].min(0.6 * d[2] + 20.0);
        while d[3] < most && least(&[side, d[1], d[2], d[3] + 1.0], 2) >= 0.0 {
            d[3] += 1.0;
        }
        d
    }

    #[test]
    fn the_fingers_are_where_they_shut_on_the_thing() {
        for (name, pose, thing) in held() {
            for (f, side) in [(1, 3.0), (2, 0.0), (3, -2.0), (4, -5.0)] {
                let d = shut(&thing, f, side);
                for (a, b) in d.iter().zip(&pose[f]) {
                    assert!((a - b).abs() <= 1.5, "{name} {f}: {d:?}, not {:?}", pose[f]);
                }
            }
        }
    }

    #[test]
    fn no_finger_goes_into_what_is_held_and_the_thumb_is_on_it() {
        for (name, pose, thing) in held() {
            for (f, deg) in pose.iter().enumerate() {
                let g = gaps(&thing, f, deg);
                // (Skin and a hand's own give.)
                assert!(g.iter().all(|v| *v > -0.002), "{name} {f}: {g:?}");
            }
            let g = gaps(&thing, 0, &pose[0]);
            assert!(
                g.iter().any(|v| *v < 0.004),
                "{name}: the thumb is off it: {g:?}"
            );
        }
    }

    #[test]
    fn a_round_lies_on_the_fingers_with_the_thumb_on_its_rim() {
        for (pose, r) in [(CARTRIDGE, 0.006), (SHELL, 0.010), (GRENADE, 0.020)] {
            let half = if r < 0.02 { 0.036 } else { 0.046 };
            let middle = v(0.083 + half, -0.002, 0.066);
            let far = |p: Vec3| {
                let d = p - middle;
                let (out, end) = (v(0.0, d.y, d.z).length() - r, d.x.abs() - half);
                v(out.max(0.0), end.max(0.0), 0.0).length() + out.max(end).min(0.0)
            };
            for (f, deg) in pose.iter().enumerate() {
                let at = bones(f, deg);
                let g: [f32; 3] = core::array::from_fn(|j| {
                    let near = points(at[j], at[j + 1]).map(far).fold(f32::MAX, f32::min);
                    near - THICK[f][j]
                });
                let least = g.iter().fold(f32::MAX, |a, b| a.min(*b));
                assert!(least > -0.002, "{r} finger {f} goes into it: {g:?}");
                // (The little finger is beside it.)
                assert!(f == 4 || least < 0.004, "{r} finger {f} is off it: {g:?}");
                assert_eq!(at[3].z > middle.z, f == 0, "{r} finger {f}: {at:?}");
            }
        }
    }

    #[test]
    fn a_hand_can_do_all_of_them() {
        let all = held().map(|h| h.1);
        for pose in all.iter().chain(&[CARTRIDGE, SHELL, GRENADE]) {
            let [out, side, a, b] = pose[0];
            // (What lay_finger allows the thumb.)
            assert!((8.0..=58.0).contains(&out) && (-34.0..=44.0).contains(&side));
            assert!((0.0..=32.0).contains(&a) && (0.0..=24.0).contains(&b));
            for f in &pose[1..] {
                assert!(f[0].abs() <= 15.0 && (0.0..=75.0).contains(&f[1]), "{f:?}");
                assert!((0.0..=100.0).contains(&f[2]) && (0.0..=65.0).contains(&f[3]));
                assert!(f[3] <= 0.6 * f[2] + 21.0, "{f:?}");
            }
            // Nor through each other: thumb and fingers, and neighbours.
            let at: [[Vec3; 4]; 5] = core::array::from_fn(|f| bones(f, &pose[f]));
            for (a, b) in [(0, 1), (0, 2), (1, 2), (2, 3), (3, 4)] {
                for i in usize::from(a == 0)..3 {
                    for j in usize::from(a == 0)..3 {
                        let near = points(at[a][i], at[a][i + 1])
                            .flat_map(|p| {
                                points(at[b][j], at[b][j + 1]).map(move |q| (p - q).length())
                            })
                            .fold(f32::MAX, f32::min);
                        assert!(near > 0.010, "{pose:?}: {a} {i} and {b} {j}: {near}");
                    }
                }
            }
        }
    }
}
