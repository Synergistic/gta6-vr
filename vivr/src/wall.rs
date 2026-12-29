//! 0.9.198 (`eye_walls`): the eyes stay on the player's side of a wall. The game keeps the
//! character's middle about 0.35 m from it, but crouched or leaning the head is 0.4 m ahead of
//! that and the eyes further still (read in the game: 0.39 m and 0.10 m), and the headset leans
//! on top: walking against a building the picture was inside it. 0.9.199 (`eye_doors`): doors too.
//!
//! The script looks (a ray or two, every [`EVERY_US`]) from over the character's middle to the
//! eyes and a little past them; every frame the picture is held [`KEEP_M`] before what it met,
//! sliding along it. Only the picture's place, never its turn. The rays go at the eyes' own
//! height, so that leaning over a counter or a low wall is free, and what the eyes can be led
//! round to (out past a corner) does not hold them.
//!
//! No game calls here: lib.rs gives the numbers and the rays (tested below).

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

/// The eyes stay this far from a wall (m): the near clip's corners and half the distance between
/// the eyes fit in it.
const KEEP_M: f32 = 0.15;
/// The rays go this far past the eyes (m), for what is met before the next look.
const PAST_M: f32 = 0.6;
/// Eyes nearer than this to over the middle of the body (m, flat) are the body's to keep out.
const LEAST_M: f32 = 0.05;
/// The picture is moved at most this far (m): the furthest the eyes go from the body.
const MOST_M: f32 = 1.0;
/// Time constants of the picture's move away from the wall and back (s).
const IN_TAU_S: f32 = 0.04;
const OUT_TAU_S: f32 = 0.15;
/// The script looks again after this (us).
const EVERY_US: u64 = 45_000;
/// A look older than this (us) is not trusted.
const FRESH_US: u64 = 500_000;
/// A surface this near level (its normal's part along the world's up) is a floor or a ceiling.
const LEVEL: f32 = 0.7;
/// At most this many loose things are looked past on one ray, and this far into each (m).
const PAST_LOOSE: u32 = 4;
const STEP_M: f32 = 0.05;
/// The least a door is tall and wide (m).
const DOOR_TALL_M: f32 = 1.7;
const DOOR_WIDE_M: f32 = 0.5;

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, 0.0)
}

fn unit(v: Vec3) -> Option<Vec3> {
    let l = v.length();
    (v.is_finite() && l > 1e-4).then(|| v * (1.0 / l))
}

/// A wall: a point of it and its flat direction towards the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub at: Vec3,
    pub out: Vec3,
}

impl Wall {
    /// From what a ray going `dir` met.
    fn met(at: Vec3, normal: Vec3, dir: Vec3) -> Option<Wall> {
        if !at.is_finite() || !normal.is_finite() || normal.z.abs() > LEVEL {
            return None;
        }
        let out = unit(flat(normal))?;
        // (A surface met from behind counts for the side the ray came from.)
        let out = if out.dot(dir) > 0.0 { out * -1.0 } else { out };
        Some(Wall { at, out })
    }

    /// How far `eye` has to go away from it (m).
    fn over(&self, eye: Vec3) -> f32 {
        KEEP_M - (eye - self.at).dot(self.out)
    }
}

/// The nearest thing on the way from `from` to `to` that counts as a wall. `cast` is a ray: where
/// it met something, that surface's normal, and whether it counts. What does not (the gun in the
/// hands, a bottle on a table) is looked past, a few times at most.
pub fn past_loose(
    from: Vec3,
    to: Vec3,
    mut cast: impl FnMut(Vec3, Vec3) -> Option<(Vec3, Vec3, bool)>,
) -> Option<(Vec3, Vec3)> {
    let dir = unit(to - from)?;
    let mut a = from;
    for _ in 0..PAST_LOOSE {
        let (at, normal, counts) = cast(a, to)?;
        if counts {
            return Some((at, normal));
        }
        // Always onwards, also from inside it.
        let gone = (at - a).dot(dir).max(0.0) + STEP_M;
        if !(gone < (to - a).dot(dir)) {
            return None;
        }
        a = a + dir * gone;
    }
    None
}

/// The one of two rays from `from` that met something first.
pub fn first(from: Vec3, a: Option<(Vec3, Vec3)>, b: Option<(Vec3, Vec3)>) -> Option<(Vec3, Vec3)> {
    match (a, b) {
        (Some(x), Some(y)) if (y.0 - from).length() < (x.0 - from).length() => Some(y),
        (Some(x), _) => Some(x),
        (None, y) => y,
    }
}

/// Whether an object of this box is a door or as good as a wall: as tall as a person and as wide
/// as half of one, however it opens. (The gun in the hands and loose things are far smaller.)
pub fn like_a_door(lo: Vec3, hi: Vec3) -> bool {
    let d = hi - lo;
    d.is_finite() && d.z >= DOOR_TALL_M && d.x.max(d.y) >= DOOR_WIDE_M
}

/// The walls between the character and its eyes: at most two, a corner of a room. `cast` is a
/// ray: where it met something and that surface's normal. (Eyes: before this file moves them.)
pub fn look(
    ped: Vec3,
    eye: Vec3,
    mut cast: impl FnMut(Vec3, Vec3) -> Option<(Vec3, Vec3)>,
) -> [Option<Wall>; 2] {
    let mut walls = [None; 2];
    if !ped.is_finite() || !eye.is_finite() {
        return walls;
    }
    let from = Vec3::new(ped.x, ped.y, eye.z);
    let mut goal = eye;
    for wall in walls.iter_mut() {
        let way = goal - from;
        let Some(dir) = unit(way).filter(|_| way.length() > LEAST_M && way.length() < 2.0) else {
            break;
        };
        let Some((at, normal)) = cast(from, goal + dir * PAST_M) else {
            break;
        };
        let Some(w) = Wall::met(at, normal, dir) else {
            break;
        };
        // The eyes are past it: perhaps round its end, where the way along it and then ahead is
        // free.
        if (goal - at).dot(dir) > 0.0 {
            let along = goal + w.out * (from - goal).dot(w.out);
            if cast(from, along).is_none() && cast(along, goal).is_none() {
                break;
            }
        }
        *wall = Some(w);
        goal = goal + w.out * w.over(goal).max(0.0);
    }
    walls
}

/// Where the eyes at `eye` are to be moved (world, flat, m) for `walls`.
pub fn push(walls: &[Option<Wall>; 2], eye: Vec3) -> Vec3 {
    let mut at = eye;
    // Twice: what one takes off may go against the other.
    for _ in 0..2 {
        for w in walls.iter().flatten() {
            at = at + w.out * w.over(at).max(0.0);
        }
    }
    let d = flat(at - eye);
    let l = d.length();
    if !l.is_finite() {
        Vec3::new(0.0, 0.0, 0.0)
    } else if l > MOST_M {
        d * (MOST_M / l)
    } else {
        d
    }
}

/// The picture's move, eased.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    now: Vec3,
    /// How many times a wall held the eyes, and the furthest (m), for the log.
    pub times: u32,
    pub most: f32,
}

impl Hold {
    pub const NEW: Hold = Hold {
        now: Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        times: 0,
        most: 0.0,
    };

    pub fn forget(&mut self) {
        self.now = Hold::NEW.now;
    }

    pub fn now(&self) -> Vec3 {
        self.now
    }

    /// For the report.
    pub fn line(&self) -> alloc::string::String {
        alloc::format!(
            "eyes held before a wall {} times, {:.2} m at most; doors met {}",
            self.times,
            self.most,
            MET_DOORS.load(Ordering::Relaxed)
        )
    }

    pub fn step(&mut self, goal: Vec3, dt_s: f32) -> Vec3 {
        let (was, l) = (self.now.length(), goal.length());
        if !l.is_finite() || !(dt_s > 0.0) {
            return self.now;
        }
        if was == 0.0 && l == 0.0 {
            return self.now;
        }
        let tau = if l >= was { IN_TAU_S } else { OUT_TAU_S };
        let next = self.now + (goal - self.now) * (1.0 - libm::expf(-dt_s / tau));
        if was == 0.0 {
            self.times = self.times.wrapping_add(1);
        }
        self.now = if l == 0.0 && next.length() < 0.001 {
            goal
        } else {
            next
        };
        self.most = self.most.max(self.now.length());
        self.now
    }
}

// --- Between the script (the rays) and the hook (the picture) --------------------------------------

static ON: AtomicBool = AtomicBool::new(true);
static DOORS: AtomicBool = AtomicBool::new(true);
/// How many looks met a door before a wall, for the log.
static MET_DOORS: AtomicU32 = AtomicU32::new(0);
/// The eyes (world) before they are held, and when (us; 0: not to be looked at).
static EYE: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static EYE_US: AtomicU64 = AtomicU64::new(0);
/// The walls: for each, the point, its direction (x, y), and whether there is one.
static WALLS: [[AtomicU32; 6]; 2] = [const { [const { AtomicU32::new(0) }; 6] }; 2];
static LOOK_US: AtomicU64 = AtomicU64::new(0);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Doors stop the eyes too (`eye_doors`).
pub fn set_doors(on: bool) {
    DOORS.store(on, Ordering::Relaxed);
}

pub fn doors() -> bool {
    DOORS.load(Ordering::Relaxed)
}

/// Counts one more look that met a door; the count before it.
pub fn met_door() -> u32 {
    MET_DOORS.fetch_add(1, Ordering::Relaxed)
}

/// Every frame: where the eyes are (`None`: not on foot, no headset, ...).
pub fn set_eye(eye: Option<Vec3>, now_us: u64) {
    let Some(e) = eye.filter(|e| e.is_finite()) else {
        EYE_US.store(0, Ordering::Release);
        return;
    };
    for (s, v) in EYE.iter().zip([e.x, e.y, e.z]) {
        s.store(v.to_bits(), Ordering::Relaxed);
    }
    EYE_US.store(now_us.max(1), Ordering::Release);
}

/// For the script: the eyes, if they are to be looked at now.
pub fn eye(now_us: u64) -> Option<Vec3> {
    let at = EYE_US.load(Ordering::Acquire);
    if at == 0 || now_us.saturating_sub(at) > FRESH_US {
        return None;
    }
    let [x, y, z] = [0, 1, 2].map(|k| f32::from_bits(EYE[k].load(Ordering::Relaxed)));
    Some(Vec3::new(x, y, z))
}

/// Whether it is time to look again.
pub fn due(now_us: u64) -> bool {
    now_us.saturating_sub(LOOK_US.load(Ordering::Relaxed)) >= EVERY_US
}

/// The script's look.
pub fn set_walls(walls: [Option<Wall>; 2], now_us: u64) {
    LOOK_US.store(0, Ordering::Release);
    for (s, w) in WALLS.iter().zip(walls) {
        let v = w.map_or([0.0; 6], |w| {
            [w.at.x, w.at.y, w.at.z, w.out.x, w.out.y, 1.0]
        });
        for (s, v) in s.iter().zip(v) {
            s.store(v.to_bits(), Ordering::Relaxed);
        }
    }
    LOOK_US.store(now_us.max(1), Ordering::Release);
}

/// For the hook: the walls of the last look, if fresh.
pub fn walls(now_us: u64) -> [Option<Wall>; 2] {
    let at = LOOK_US.load(Ordering::Acquire);
    if at == 0 || now_us.saturating_sub(at) > FRESH_US {
        return [None; 2];
    }
    let walls = [0, 1].map(|k: usize| {
        let v =
            [0, 1, 2, 3, 4, 5].map(|i: usize| f32::from_bits(WALLS[k][i].load(Ordering::Relaxed)));
        (v[5] == 1.0).then(|| Wall {
            at: Vec3::new(v[0], v[1], v[2]),
            out: Vec3::new(v[3], v[4], 0.0),
        })
    });
    // Written meanwhile: half of one look and half of another.
    core::sync::atomic::fence(Ordering::Acquire);
    if LOOK_US.load(Ordering::Relaxed) != at {
        return [None; 2];
    }
    walls
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    type Met = Option<(Vec3, Vec3)>;

    /// The nearest of the boxes (min, max) that the ray meets.
    fn ray(boxes: &[(Vec3, Vec3)], a: Vec3, b: Vec3) -> Met {
        let d = b - a;
        let mut best: Option<(f32, Vec3)> = None;
        for (lo, hi) in boxes {
            let (mut t0, mut t1, mut n) = (0.0f32, 1.0f32, None);
            for (s, d, lo, hi, axis) in [
                (a.x, d.x, lo.x, hi.x, v(1.0, 0.0, 0.0)),
                (a.y, d.y, lo.y, hi.y, v(0.0, 1.0, 0.0)),
                (a.z, d.z, lo.z, hi.z, v(0.0, 0.0, 1.0)),
            ] {
                if d.abs() < 1e-9 {
                    if s < lo || s > hi {
                        t1 = -1.0;
                    }
                    continue;
                }
                let (mut x, mut y) = ((lo - s) / d, (hi - s) / d);
                if x > y {
                    core::mem::swap(&mut x, &mut y);
                }
                if x > t0 {
                    t0 = x;
                    n = Some(axis * -d.signum());
                }
                t1 = t1.min(y);
            }
            if let (true, Some(n)) = (t0 <= t1, n) {
                if best.is_none_or(|(t, _)| t0 < t) {
                    best = Some((t0, n));
                }
            }
        }
        best.map(|(t, n)| (a + d * t, n))
    }

    /// A building's side 0.35 m ahead (+y) of the player's middle.
    const AHEAD: (Vec3, Vec3) = (
        Vec3 {
            x: -9.0,
            y: 0.35,
            z: 0.0,
        },
        Vec3 {
            x: 9.0,
            y: 9.0,
            z: 9.0,
        },
    );
    const PED: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    fn held(boxes: &[(Vec3, Vec3)], eye: Vec3) -> Vec3 {
        eye + push(&look(PED, eye, |a, b| ray(boxes, a, b)), eye)
    }

    #[test]
    fn leaning_ahead_against_a_wall_the_eyes_stay_out_of_it() {
        // As read in the game: crouched, the eyes 0.49 m ahead.
        let e = held(&[AHEAD], v(0.06, 0.49, 1.4));
        assert!((e - v(0.06, 0.20, 1.4)).length() < 1e-4, "{e:?}");
        // Askew: along the wall they stay where they are.
        let e = held(&[AHEAD], v(0.35, 0.35, 1.4));
        assert!((e - v(0.35, 0.20, 1.4)).length() < 1e-4, "{e:?}");
    }

    #[test]
    fn upright_or_away_from_walls_nothing_is_moved() {
        for e in [v(0.0, 0.15, 1.6), v(0.0, -0.4, 1.4), v(0.0, 0.0, 1.6)] {
            assert_eq!(held(&[AHEAD], e), e);
        }
        assert_eq!(held(&[], v(0.0, 0.5, 1.4)), v(0.0, 0.5, 1.4));
    }

    #[test]
    fn a_wall_met_beforehand_holds_the_eyes_when_they_get_there() {
        // Looked at 0.5 m away; the player goes on for 0.3 m before the next look.
        let far = (v(-9.0, 0.95, 0.0), v(9.0, 9.0, 9.0));
        let eye = v(0.0, 0.45, 1.4);
        let w = look(PED, eye, |a, b| ray(&[far], a, b));
        assert!(w[0].is_some() && push(&w, eye).length() == 0.0);
        let p = push(&w, eye + v(0.0, 0.40, 0.0));
        assert!((p.y + 0.05).abs() < 1e-4, "{p:?}");
    }

    #[test]
    fn a_corner_of_a_room_holds_on_both_sides() {
        let side = (v(0.35, -9.0, 0.0), v(9.0, 9.0, 9.0));
        let e = held(&[AHEAD, side], v(0.5, 0.45, 1.4));
        assert!(e.x < 0.201 && e.y < 0.201, "{e:?}");
    }

    #[test]
    fn leaning_out_past_the_end_of_a_wall_and_over_a_low_one_is_free() {
        // The wall ends 0.3 m to the right; the eyes are past its face, beyond its end.
        let end = (v(-9.0, 0.35, 0.0), v(0.3, 0.6, 9.0));
        let out = v(0.40, 0.50, 1.6);
        assert!(ray(&[end], v(0.0, 0.0, 1.6), out).is_some());
        assert_eq!(held(&[end], out), out);
        let counter = (v(-9.0, 0.35, 0.0), v(9.0, 1.0, 1.1));
        assert_eq!(held(&[counter], v(0.0, 0.5, 1.4)), v(0.0, 0.5, 1.4));
    }

    #[test]
    fn a_door_behind_the_gun_in_the_hands_holds_the_eyes() {
        // The gun 0.2 m ahead, a closed door at 0.35 m, a wall well behind it.
        let gun = (v(-0.03, 0.20, 1.3), v(0.03, 0.26, 1.5));
        let door = (v(-0.5, 0.35, 0.0), v(0.5, 0.40, 2.2));
        let wall = (v(-9.0, 0.80, 0.0), v(9.0, 9.0, 9.0));
        let look_at = |loose: &[(Vec3, Vec3)], eye: Vec3| {
            let w = look(PED, eye, |a, b| {
                let d = past_loose(a, b, |a, b| {
                    let (p, n) = ray(loose, a, b)?;
                    let of = |o: &&(Vec3, Vec3)| {
                        (p.x, p.y, p.z) >= (o.0.x - 1e-3, o.0.y - 1e-3, o.0.z - 1e-3)
                            && p.y <= o.1.y + 1e-3
                            && p.y >= o.0.y - 1e-3
                    };
                    let o = loose.iter().find(of)?;
                    Some((p, n, like_a_door(o.0, o.1)))
                });
                first(a, ray(&[wall], a, b), d)
            });
            eye + push(&w, eye)
        };
        let e = look_at(&[gun, door], v(0.0, 0.49, 1.4));
        assert!((e - v(0.0, 0.20, 1.4)).length() < 1e-3, "{e:?}");
        // Without the door the gun alone holds nothing.
        assert_eq!(look_at(&[gun], v(0.0, 0.49, 1.4)), v(0.0, 0.49, 1.4));
        // Standing open, edge on beside the way: free.
        let open = (v(0.45, 0.35, 0.0), v(0.50, 1.35, 2.2));
        assert_eq!(look_at(&[gun, open], v(0.0, 0.49, 1.4)), v(0.0, 0.49, 1.4));
    }

    #[test]
    fn looking_past_loose_things_ends() {
        let mut n = 0;
        let to = v(0.0, 2.0, 0.0);
        let from = v(0.0, 0.0, 0.0);
        // Always the same loose thing, met where the ray starts.
        let met = past_loose(from, to, |a, _| {
            n += 1;
            Some((a, v(0.0, -1.0, 0.0), false))
        });
        assert!(met.is_none() && n == PAST_LOOSE);
        assert!(past_loose(from, from, |_, _| panic!()).is_none());
    }

    #[test]
    fn a_door_of_any_kind_counts_and_what_a_hand_holds_does_not() {
        assert!(like_a_door(v(0.0, -0.05, -1.1), v(1.0, 0.05, 1.1)));
        // Sliding, or one of a pair: its origin in the middle.
        assert!(like_a_door(v(-0.5, -0.05, 0.0), v(0.5, 0.05, 2.2)));
        // A rifle, a chair, a lamp post's thin pole.
        assert!(!like_a_door(v(-0.4, -0.04, -0.1), v(0.5, 0.04, 0.2)));
        assert!(!like_a_door(v(-0.3, -0.3, 0.0), v(0.3, 0.3, 1.0)));
        assert!(!like_a_door(v(-0.1, -0.1, 0.0), v(0.1, 0.1, 4.0)));
        assert!(!like_a_door(v(0.0, 0.0, 0.0), v(f32::NAN, 1.0, 2.0)));
    }

    #[test]
    fn a_floor_a_ceiling_and_bad_numbers_hold_nothing() {
        let up = |_: Vec3, _: Vec3| Some((v(0.0, 0.3, 1.4), v(0.0, 0.1, 1.0)));
        assert_eq!(look(PED, v(0.0, 0.5, 1.4), up), [None; 2]);
        let bad = |_: Vec3, _: Vec3| Some((v(f32::NAN, 0.3, 1.4), v(0.0, -1.0, 0.0)));
        assert_eq!(look(PED, v(0.0, 0.5, 1.4), bad), [None; 2]);
        assert_eq!(look(PED, v(f32::NAN, 0.5, 1.4), up), [None; 2]);
    }

    #[test]
    fn the_picture_is_held_without_a_jump_and_let_go_softly() {
        let mut h = Hold::NEW;
        let goal = v(0.0, -0.29, 0.0);
        let mut was = 0.0;
        for i in 0..20 {
            let l = h.step(goal, 0.025).length();
            assert!(l >= was && l <= 0.2901);
            was = l;
            if i == 7 {
                assert!(l > 0.28, "{l}");
            }
        }
        for _ in 0..100 {
            let l = h.step(v(0.0, 0.0, 0.0), 0.025).length();
            assert!(was - l < 0.05);
            was = l;
        }
        assert_eq!(was, 0.0);
        assert_eq!(h.times, 1);
    }

    #[test]
    fn a_look_reaches_the_hook_while_it_is_fresh() {
        let w = [
            Some(Wall {
                at: v(1.0, 2.0, 3.0),
                out: v(0.0, -1.0, 0.0),
            }),
            None,
        ];
        set_walls(w, 1_000);
        assert_eq!(walls(2_000), w);
        assert_eq!(walls(2_000 + FRESH_US), [None; 2]);
    }
}
