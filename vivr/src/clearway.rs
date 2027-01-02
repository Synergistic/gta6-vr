//! (`third_place`, `third_walls`) The view from behind (third.rs) stays on the player's side of a
//! wall: behind a character at a car that is backed up to a building, the view was inside the
//! building and nothing could be seen.
//!
//! Two ways, the first by default:
//!
//! * `third_place = "game"`: the view is where the game's own camera is. That camera goes on
//!   behind the character or the vehicle while the mod's is on the screen (its turn is read at
//!   every call and changes), and the game keeps it out of walls. Only its place is taken, never
//!   its turn, and only while it reads as a camera from behind ([`sane`]); it is taken in at once
//!   and let out slowly ([`Place`]).
//! * `third_place = "own"`, or when the game's does not read so: the place of the settings, with
//!   a look of the mod's own (`third_walls`). The hook says where the view hangs from (the pivot:
//!   over the character, or over the vehicle) and where it is to go from there ([`Want`]). The
//!   script looks along that way with a ray, at each of its runs ([`look`]), and says how far it
//!   is free ([`Room`]). The hook takes the view in at once and lets it out again slowly
//!   ([`Held`]). With less than [`LEAST_M`] of room behind, the ways to both sides are looked at
//!   ([`way`]: no further round than the view still shows the character from, and not from above,
//!   where the view, which looks level, would not); with none of them, the view of a getting in or out stays
//!   the player's own (lib.rs, `entry_view_now`), and the view chosen in the settings is as near
//!   as the wall lets it.
//!
//! A view from behind that is about to come (the enter button pressed by a vehicle) is checked
//! beforehand: its first picture is drawn where the check said, and is not drawn without one.
//!
//! The view looks along its own heading wherever its place is, so the game's place is taken only
//! while it is behind by that heading ([`sane`]); going from one place to the other in mid-view
//! the view glides ([`Swap`]).
//!
//! Only the view's place: never its turn. No game calls here: lib.rs gives the numbers and the
//! rays (tested below).

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

/// The view stays this far before what the ray met (m): the near plane's corners, the distance
/// between the eyes, and what the vehicle moves before the next look.
pub const KEEP_M: f32 = 0.30;
/// With less room than this along a way (m), another way is looked for.
pub const LEAST_M: f32 = 1.5;
/// A way shorter than [`LEAST_M`] itself (a view set close) needs this part of its length.
const LEAST_PART: f32 = 0.6;
/// How far a lone way ([`Want::only`]) is free that met nothing: not as far as was looked. That was the length of the wish
/// a few calls ago, and while the view goes further out that read as a wall behind it (run 54: it lagged behind its own
/// path by half a second).
const OPEN_M: f32 = 100.0;
/// A look or a wish older than this (us) does not count.
const FRESH_US: u64 = 300_000;
/// The script's last look counts this long (us): the script can stop for half a second and more
/// (the game's own hitches), and a look that is a little old is still the place's.
pub const ROOM_FRESH_US: u64 = 1_500_000;
/// How quickly the view goes back out (s to cover about two thirds of the way).
const OUT_TAU_S: f32 = 0.5;
/// The ways looked at: behind as set, to each side of that, further to each side.
pub const WAYS: u8 = 5;
/// No way has room.
pub const NONE: u8 = WAYS;
/// The turns of the ways to the sides, about the world's up (radians).
const SIDE: f32 = 0.61;
const FAR_SIDE: f32 = 0.87;
/// The game's camera counts as one from behind this far from the character's eyes (m): at the
/// start of a view, and while the view goes on (against a wall the game brings it nearer).
const GAME_START_M: f32 = 1.0;
const GAME_LEAST_M: f32 = 0.3;
const GAME_MOST_FOOT_M: f32 = 10.0;
const GAME_MOST_SEATED_M: f32 = 15.0;
/// The game's camera somewhere else by more than this in one call (m) is a cut: taken as it is.
const GAME_CUT_M: f32 = 3.0;
/// The game's camera is behind the view's own heading within this (radians) for the view to take
/// its place at the start, and within this to go on with it; and this far from over the head,
/// flat (m), for "behind" to mean anything.
const BEHIND_START: f32 = 0.61;
const BEHIND_ON: f32 = 1.05;
const BEHIND_LEAST_M: f32 = 0.1;
/// From one place to the other in this long (s); not across more than this (m).
const SWAP_S: f32 = 0.6;
const SWAP_CUT_M: f32 = 25.0;

/// `v` turned about the world's up by `a` (radians, left positive).
pub fn turned(v: Vec3, a: f32) -> Vec3 {
    let (s, c) = (libm::sinf(a), libm::cosf(a));
    Vec3::new(v.x * c - v.y * s, v.x * s + v.y * c, v.z)
}

/// Way `k` for a view that belongs `goal` from its pivot (world axes, m): as set, or turned to a
/// side round the pivot (35 and 50 degrees: the view still looks its own way from there).
pub fn way(goal: Vec3, k: u8) -> Vec3 {
    match k {
        1 => turned(goal, SIDE),
        2 => turned(goal, -SIDE),
        3 => turned(goal, FAR_SIDE),
        4 => turned(goal, -FAR_SIDE),
        _ => goal,
    }
}

/// The room a way of this length needs (m).
fn least(len: f32) -> f32 {
    LEAST_M.min(len * LEAST_PART)
}

/// What the hook wishes looked at: the pivot (world), the view's place from it, whether this
/// is the view of a vehicle (seated) or of the character on foot, and whether that one way is all there is
/// (`only`: the player turns the view round the character; no other way is looked for).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub from: Vec3,
    pub goal: Vec3,
    pub seated: bool,
    pub only: bool,
}

/// What the script found: the way to take ([`NONE`]: none has room; `free` is then what the way
/// behind has), how far it is free (m, what is kept before a wall taken off), and for which view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub way: u8,
    pub free: f32,
    pub seated: bool,
}

/// One look. `cast` is a ray from a point to another: how far from the first it met something
/// solid (`Ok(None)`: nothing), or `Err` when the game gave no answer. `kept` is the way of the
/// look before: it stays while it has room, and the way behind comes back once all of it is free.
/// `None`: no answer, or numbers that do not read (nothing is known).
pub fn look(
    want: Want,
    kept: Option<u8>,
    mut cast: impl FnMut(Vec3, Vec3) -> Result<Option<f32>, ()>,
) -> Option<Room> {
    if !want.from.is_finite() || !want.goal.is_finite() {
        return None;
    }
    let mut free_of = |k: u8| -> Option<(f32, f32)> {
        let v = way(want.goal, k);
        let len = v.length();
        if !len.is_finite() || len <= 0.05 {
            return None;
        }
        let to = want.from + v * ((len + KEEP_M) / len);
        let free = match cast(want.from, to).ok()? {
            None => len,
            Some(d) if d.is_finite() => (d - KEEP_M).clamp(0.0, len),
            Some(_) => return None,
        };
        Some((free, len))
    };
    let room = |way: u8, free: f32| Room {
        way,
        free,
        seated: want.seated,
    };
    let kept = kept.filter(|k| *k > 0 && *k < WAYS);
    let (behind, len) = free_of(0)?;
    if want.only {
        let free = if behind >= len { OPEN_M } else { behind };
        return Some(room(0, free));
    }
    if behind >= len || (behind >= least(len) && kept.is_none()) {
        return Some(room(0, behind));
    }
    // The way of the look before, while it has room: the view does not go from one to another.
    if let Some(k) = kept {
        let (free, len) = free_of(k)?;
        if free >= least(len) {
            return Some(room(k, free));
        }
    }
    if behind >= least(len) {
        return Some(room(0, behind));
    }
    for k in 1..WAYS {
        if kept == Some(k) {
            continue;
        }
        let (free, len) = free_of(k)?;
        if free >= least(len) {
            return Some(room(k, free));
        }
    }
    Some(room(NONE, behind))
}

/// One call's step of a length that comes in at once and goes out slowly.
pub fn out_slowly(was: f32, may: f32, dt: f32) -> f32 {
    if may <= was || may.is_nan() || was.is_nan() {
        return may;
    }
    let ease = if dt.is_finite() && dt > 0.0 {
        1.0 - libm::expf(-dt / OUT_TAU_S)
    } else {
        0.0
    };
    let next = was + (may - was) * ease;
    if may - next < 0.005 {
        may
    } else {
        next
    }
}

/// The view's place from its pivot as the walls leave it: in at once, out slowly.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    way: u8,
    seated: bool,
    len: Option<f32>,
    /// For the report: how many times a wall took the view in, and how many times another way
    /// than behind was taken.
    pub times: u32,
    pub ways: u32,
}

impl Held {
    pub const NEW: Held = Held {
        way: 0,
        seated: false,
        len: None,
        times: 0,
        ways: 0,
    };

    /// The view is somewhere else next time (first person meanwhile): nothing is eased from here.
    pub fn forget(&mut self) {
        self.len = None;
    }

    /// One hook call, `dt` seconds after the last: the view belongs `goal` from its pivot and the
    /// last look said `room`. Where it is from the pivot.
    pub fn step(&mut self, goal: Vec3, room: Room, dt: f32) -> Vec3 {
        let k = if room.way < WAYS { room.way } else { 0 };
        let v = way(goal, k);
        let full = v.length();
        if !full.is_finite() || full <= 0.05 || !room.free.is_finite() {
            return goal;
        }
        let may = room.free.clamp(0.0, full);
        let same = self.way == k && self.seated == room.seated;
        let was = self.len.filter(|_| same);
        let len = match was {
            Some(was) => out_slowly(was, may, dt),
            None => may,
        };
        // A wall took it in: counted when it was all the way out before, or is new.
        if may < full - 0.02 && was.is_none_or(|w| w >= full - 0.02) {
            self.times = self.times.wrapping_add(1);
        }
        if k != 0 && was.is_none() {
            self.ways = self.ways.wrapping_add(1);
        }
        self.way = k;
        self.seated = room.seated;
        self.len = Some(len);
        v * (len / full)
    }
}

/// Whether the game's camera, `v` from the character's eyes (world axes, m), reads as a camera
/// from behind for a view that looks along `heading` (radians; the view's own, without the head):
/// at the `start` of a view it must be a metre away at least and behind by that heading within
/// [`BEHIND_START`]; while the view goes on, within [`BEHIND_ON`]. (Only its place is taken: from
/// a camera at the character's side the view, which looks its own way, would not see it.)
pub fn sane(v: Vec3, seated: bool, start: bool, heading: f32) -> bool {
    let len = v.length();
    let least = if start { GAME_START_M } else { GAME_LEAST_M };
    let most = if seated {
        GAME_MOST_SEATED_M
    } else {
        GAME_MOST_FOOT_M
    };
    if !(v.is_finite() && len.is_finite() && heading.is_finite() && len >= least && len <= most) {
        return false;
    }
    // Ahead by the heading is (-sin, cos) (third.rs); the character is at -v from the camera.
    let flat = libm::hypotf(v.x, v.y);
    let cos = (v.x * libm::sinf(heading) - v.y * libm::cosf(heading)) / flat;
    let within = if start { BEHIND_START } else { BEHIND_ON };
    flat >= BEHIND_LEAST_M && cos >= libm::cosf(within)
}

/// What a getting in or out does about the settings' place (lib.rs `entry_place_ok`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The look found room (or, with the view on, one is a little late: the view is held).
    Free,
    /// No look for this place yet, or none for too long: the player's own eyes meanwhile.
    Wait,
    /// A look answered that no way has room: the player's own eyes for all of it.
    NoRoom,
}

/// `room`: the last look, if fresh; `seated`: the view looked for; `going`: the view from behind
/// is on; `waited_us`: how long it has had no look (`None`: it has one). Only a look's own answer
/// is "no room": a look that is late or missing never is.
pub fn verdict(room: Option<Room>, seated: bool, going: bool, waited_us: Option<u64>) -> Verdict {
    match room.filter(|r| r.seated == seated) {
        Some(r) if r.way < NONE => Verdict::Free,
        Some(_) => Verdict::NoRoom,
        None if going && waited_us.is_none_or(|w| w < ROOM_FRESH_US) => Verdict::Free,
        None => Verdict::Wait,
    }
}

/// The view goes from the game's camera's place to the settings' own or back in mid-view (the
/// game's left the back of the view, or came back to it): over [`SWAP_S`], slowly at both ends,
/// never in one call. Only the place.
#[derive(Clone, Copy, Debug)]
pub struct Swap {
    game: Option<bool>,
    from: Vec3,
    t: f32,
}

impl Swap {
    pub const NEW: Swap = Swap {
        game: None,
        from: Vec3::new(0.0, 0.0, 0.0),
        t: SWAP_S,
    };

    /// One hook call, `dt` seconds after the last: the view belongs at `view` (from the
    /// character's place), given by the game's camera (`game`) or by the settings; it was at
    /// `last` at the call before. Where it is.
    pub fn step(&mut self, game: bool, view: Vec3, last: Option<Vec3>, dt: f32) -> Vec3 {
        if !view.is_finite() {
            return view;
        }
        if self.game.is_some_and(|g| g != game) {
            if let Some(l) = last.filter(|l| l.is_finite() && (view - *l).length() < SWAP_CUT_M) {
                self.from = l;
                self.t = 0.0;
            }
        }
        self.game = Some(game);
        if self.t >= SWAP_S {
            return view;
        }
        if dt.is_finite() && dt > 0.0 {
            self.t = (self.t + dt).min(SWAP_S);
        }
        let x = (self.t / SWAP_S).clamp(0.0, 1.0);
        self.from + (view - self.from) * (x * x * (3.0 - 2.0 * x))
    }
}

/// The game's camera's place from the character's eyes, as the view takes it: where the game has
/// it round the character at once (the game keeps that way free), nearer at once, further away
/// slowly. A cut of the game's is taken as it is.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    last: Option<(Vec3, f32)>,
}

impl Place {
    pub const NEW: Place = Place { last: None };

    pub fn forget(&mut self) {
        self.last = None;
    }

    /// One hook call, `dt` seconds after the last, with the game's camera at `v` ([`sane`]).
    pub fn step(&mut self, v: Vec3, dt: f32) -> Vec3 {
        let full = v.length();
        if !v.is_finite() || !full.is_finite() || full <= 0.0 {
            return v;
        }
        let len = match self.last {
            Some((raw, was)) if (v - raw).length() < GAME_CUT_M => out_slowly(was, full, dt),
            _ => full,
        };
        self.last = Some((v, len));
        v * (len / full)
    }
}

// --- Between the hook (the wish) and the script (the rays) ----------------------------------------

static ON: AtomicBool = AtomicBool::new(true);
static GAME: AtomicBool = AtomicBool::new(true);
static WANT: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
static WANT_SEATED: AtomicBool = AtomicBool::new(false);
static WANT_ONLY: AtomicBool = AtomicBool::new(false);
static WANT_US: AtomicU64 = AtomicU64::new(0);
/// The look: the way, how far it is free, and for which view (1: seated).
static ROOM: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static ROOM_US: AtomicU64 = AtomicU64::new(0);
/// Looks that gave no answer, for the report.
static UNKNOWN: AtomicU32 = AtomicU32::new(0);

/// (`third_walls`) The mod's own look.
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// (`third_place`) The view is where the game's own camera is.
pub fn set_game(on: bool) {
    GAME.store(on, Ordering::Relaxed);
}

pub fn game() -> bool {
    GAME.load(Ordering::Relaxed)
}

/// The word of the settings files for `third_place`.
pub fn parse(word: &str) -> Option<bool> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["game", "juego"]) {
        Some(true)
    } else if is(&["own", "mod", "propia"]) {
        Some(false)
    } else {
        None
    }
}

/// The hook, each call with a view from behind or one about to come (`None`: neither).
pub fn set_want(want: Option<Want>, now_us: u64) {
    WANT_US.store(0, Ordering::Release);
    let Some(w) = want.filter(|w| w.from.is_finite() && w.goal.is_finite()) else {
        return;
    };
    let v = [w.from.x, w.from.y, w.from.z, w.goal.x, w.goal.y, w.goal.z];
    for (s, v) in WANT.iter().zip(v) {
        s.store(v.to_bits(), Ordering::Relaxed);
    }
    WANT_SEATED.store(w.seated, Ordering::Relaxed);
    WANT_ONLY.store(w.only, Ordering::Relaxed);
    WANT_US.store(now_us.max(1), Ordering::Release);
}

/// For the script: what is to be looked at now.
pub fn want(now_us: u64) -> Option<Want> {
    let at = WANT_US.load(Ordering::Acquire);
    if at == 0 || now_us.saturating_sub(at) > FRESH_US {
        return None;
    }
    let v = [0, 1, 2, 3, 4, 5].map(|k: usize| f32::from_bits(WANT[k].load(Ordering::Relaxed)));
    let seated = WANT_SEATED.load(Ordering::Relaxed);
    let only = WANT_ONLY.load(Ordering::Relaxed);
    // Written meanwhile: half of one wish and half of another.
    core::sync::atomic::fence(Ordering::Acquire);
    if WANT_US.load(Ordering::Relaxed) != at {
        return None;
    }
    Some(Want {
        from: Vec3::new(v[0], v[1], v[2]),
        goal: Vec3::new(v[3], v[4], v[5]),
        seated,
        only,
    })
}

/// The script's look (`None`: the game gave no answer; the look before it stays while fresh).
pub fn set_room(room: Option<Room>, now_us: u64) {
    let Some(r) = room.filter(|r| r.free.is_finite()) else {
        UNKNOWN.fetch_add(1, Ordering::Relaxed);
        return;
    };
    ROOM_US.store(0, Ordering::Release);
    ROOM[0].store(u32::from(r.way), Ordering::Relaxed);
    ROOM[1].store(r.free.to_bits(), Ordering::Relaxed);
    ROOM[2].store(u32::from(r.seated), Ordering::Relaxed);
    ROOM_US.store(now_us.max(1), Ordering::Release);
}

/// The view is somewhere else from now on: no look so far is of its place.
pub fn forget_room() {
    ROOM_US.store(0, Ordering::Release);
}

/// The last look, if fresh.
pub fn room(now_us: u64) -> Option<Room> {
    let at = ROOM_US.load(Ordering::Acquire);
    if at == 0 || now_us.saturating_sub(at) > ROOM_FRESH_US {
        return None;
    }
    let v = [0, 1, 2].map(|k: usize| ROOM[k].load(Ordering::Relaxed));
    core::sync::atomic::fence(Ordering::Acquire);
    if ROOM_US.load(Ordering::Relaxed) != at {
        return None;
    }
    Some(Room {
        way: v[0].min(u32::from(NONE)) as u8,
        free: f32::from_bits(v[1]),
        seated: v[2] != 0,
    })
}

/// For the report.
pub fn unknown() -> u32 {
    UNKNOWN.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// A ray against upright walls: each is a point of it and its normal (flat).
    fn ray(walls: &[(Vec3, Vec3)], a: Vec3, b: Vec3) -> Result<Option<f32>, ()> {
        let d = b - a;
        let mut best: Option<f32> = None;
        for (p, n) in walls {
            let (da, db) = ((a - *p).dot(*n), (b - *p).dot(*n));
            if da > 0.0 && db <= 0.0 {
                let t = da / (da - db) * d.length();
                if best.is_none_or(|x| t < x) {
                    best = Some(t);
                }
            }
        }
        Ok(best)
    }

    /// Behind a character that looks along +y: 2.5 m behind, 0.35 m up, 0.3 m to the right.
    const FOOT: Want = Want {
        from: Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.6,
        },
        goal: Vec3 {
            x: 0.3,
            y: -2.5,
            z: 0.35,
        },
        seated: false,
        only: false,
    };

    #[test]
    fn with_only_one_way_no_other_is_looked_for() {
        let want = Want { only: true, ..FOOT };
        let mut casts = 0;
        let r = look(want, Some(2), |_, _| {
            casts += 1;
            Ok(Some(0.3))
        })
        .unwrap();
        assert_eq!((r.way, casts), (0, 1));
        assert!(r.free < 0.3);
        // Nothing met: free however far off the view is by the time it is used.
        let r = look(want, None, |_, _| Ok(None)).unwrap();
        assert!(r.way == 0 && r.free > 2.0 * FOOT.goal.length());
    }

    #[test]
    fn with_nothing_behind_the_view_is_where_it_was_set() {
        let r = look(FOOT, None, |a, b| ray(&[], a, b)).unwrap();
        assert_eq!(r.way, 0);
        assert!((r.free - FOOT.goal.length()).abs() < 1e-4);
        let mut h = Held::NEW;
        assert!((h.step(FOOT.goal, r, 0.025) - FOOT.goal).length() < 1e-4);
        assert_eq!((h.times, h.ways), (0, 0));
    }

    #[test]
    fn a_wall_two_metres_behind_takes_the_view_in_before_it() {
        // The wall's face at y = -2.0, looking at the character.
        let wall = [(v(0.0, -2.0, 0.0), v(0.0, 1.0, 0.0))];
        let r = look(FOOT, None, |a, b| ray(&wall, a, b)).unwrap();
        assert_eq!(r.way, 0);
        let mut h = Held::NEW;
        let at = FOOT.from + h.step(FOOT.goal, r, 0.025);
        // On the player's side of it, by what is kept along the way at least.
        assert!(at.y > -2.0 + 0.2 && at.y < -1.5, "{at:?}");
        assert_eq!(h.times, 1);
    }

    #[test]
    fn with_too_little_room_behind_the_view_goes_to_a_side_or_above() {
        // A car backed up to a building: the wall 1 m behind the pivot, on and on to both sides.
        let wall = [(v(0.0, -1.0, 0.0), v(0.0, 1.0, 0.0))];
        let r = look(FOOT, None, |a, b| ray(&wall, a, b)).unwrap();
        assert!(r.way == 3 || r.way == 4, "{r:?}");
        let mut h = Held::NEW;
        let at = FOOT.from + h.step(FOOT.goal, r, 0.025);
        assert!(at.y > -1.0 + 0.1 && (at - FOOT.from).length() >= LEAST_M);
        assert_eq!(h.ways, 1);
        // No way is further round than the view still shows the character from.
        for k in 0..WAYS {
            let w = way(FOOT.goal, k);
            assert!(sane(w, false, false, 0.0), "{k}");
            assert!((w.length() - FOOT.goal.length()).abs() < 1e-4 && w.z == FOOT.goal.z);
        }
        // In a corner, walls on both sides too: no way, and what behind has is told.
        let corner = [
            wall[0],
            (v(-1.0, 0.0, 0.0), v(1.0, 0.0, 0.0)),
            (v(1.0, 0.0, 0.0), v(-1.0, 0.0, 0.0)),
        ];
        let r = look(FOOT, None, |a, b| ray(&corner, a, b)).unwrap();
        assert_eq!(r.way, NONE);
        let mut n = 0;
        let r = look(FOOT, None, |_, _| {
            n += 1;
            Ok(Some(0.8))
        })
        .unwrap();
        assert_eq!((r.way, n), (NONE, 5));
        assert!((r.free - 0.5).abs() < 1e-4);
    }

    #[test]
    fn the_way_taken_stays_while_it_has_room_and_behind_comes_back_when_free() {
        let wall = [(v(0.0, -1.0, 0.0), v(0.0, 1.0, 0.0))];
        let first = look(FOOT, None, |a, b| ray(&wall, a, b)).unwrap();
        let again = look(FOOT, Some(first.way), |a, b| ray(&wall, a, b)).unwrap();
        assert_eq!(again.way, first.way);
        // The wall further off, with room behind but not all of it: still the side taken.
        let far = [(v(0.0, -2.2, 0.0), v(0.0, 1.0, 0.0))];
        let r = look(FOOT, Some(first.way), |a, b| ray(&far, a, b)).unwrap();
        assert_eq!(r.way, first.way);
        // Without one taken before, that is room enough behind.
        assert_eq!(look(FOOT, None, |a, b| ray(&far, a, b)).unwrap().way, 0);
        // All of it free: behind again.
        let r = look(FOOT, Some(first.way), |a, b| ray(&[], a, b)).unwrap();
        assert_eq!(r.way, 0);
    }

    #[test]
    fn the_view_comes_in_at_once_and_goes_out_slowly() {
        let full = FOOT.goal.length();
        let room = |free: f32| Room {
            way: 0,
            free,
            seated: false,
        };
        let mut h = Held::NEW;
        assert!((h.step(FOOT.goal, room(full), 0.025).length() - full).abs() < 1e-4);
        // A wall: in, in one call.
        assert!((h.step(FOOT.goal, room(1.6), 0.025).length() - 1.6).abs() < 1e-4);
        assert_eq!(h.times, 1);
        // Gone: out again, never more than a little in a call, and all the way in the end.
        let mut was = 1.6;
        for i in 0..200 {
            let l = h.step(FOOT.goal, room(full), 0.025).length();
            assert!(l >= was - 1e-5 && l - was < 0.06, "{i}: {was} -> {l}");
            was = l;
        }
        assert!((was - full).abs() < 1e-4);
        assert_eq!(h.times, 1);
        // Another view (seated) or after first person: where the look says, at once.
        let seat = Room {
            way: 0,
            free: 5.0,
            seated: true,
        };
        let far = v(0.0, -5.0, 0.0);
        h.step(far, Room { free: 2.0, ..seat }, 0.025);
        h.forget();
        assert!((h.step(far, seat, 0.025) - far).length() < 1e-4);
    }

    #[test]
    fn no_answer_and_bad_numbers_are_nothing_known() {
        assert!(look(FOOT, None, |_, _| Err(())).is_none());
        assert!(look(FOOT, None, |_, _| Ok(Some(f32::NAN))).is_none());
        let bad = Want {
            from: v(f32::NAN, 0.0, 0.0),
            ..FOOT
        };
        assert!(look(bad, None, |_, _| panic!()).is_none());
        let none = Want {
            goal: v(0.0, 0.0, 0.0),
            ..FOOT
        };
        assert!(look(none, None, |_, _| panic!()).is_none());
        // A room that does not read leaves the view where it was set.
        let mut h = Held::NEW;
        let r = Room {
            way: 0,
            free: f32::NAN,
            seated: false,
        };
        assert_eq!(h.step(FOOT.goal, r, 0.025), FOOT.goal);
    }

    #[test]
    fn the_games_camera_counts_only_as_one_from_behind() {
        // (The view looks along +y: heading 0.)
        // Behind the character, and behind a vehicle.
        assert!(sane(v(0.4, -2.8, 0.5), false, true, 0.0));
        assert!(sane(v(0.0, -7.0, 2.0), true, true, 0.0));
        // In the character's head (the game's first-person view), far away (a cutscene's), or
        // numbers that do not read: not one.
        assert!(!sane(v(0.0, 0.1, 0.05), false, true, 0.0));
        assert!(!sane(v(0.0, -40.0, 3.0), false, true, 0.0));
        assert!(!sane(v(0.0, -12.0, 0.0), false, true, 0.0));
        assert!(sane(v(0.0, -12.0, 0.0), true, true, 0.0));
        assert!(!sane(v(f32::NAN, -2.0, 0.0), false, true, 0.0));
        assert!(!sane(v(0.0, -2.0, 0.0), false, true, f32::NAN));
        // Pushed in by a wall while the view goes on: still the game's, down to 0.3 m.
        assert!(!sane(v(0.0, -0.6, 0.1), false, true, 0.0));
        assert!(sane(v(0.0, -0.6, 0.1), false, false, 0.0));
        assert!(!sane(v(0.0, -0.2, 0.0), false, false, 0.0));
    }

    #[test]
    fn the_games_place_is_taken_only_from_behind_the_views_own_heading() {
        let at = |deg: f32, far: f32| {
            let a = deg.to_radians();
            v(far * libm::sinf(a), -far * libm::cosf(a), 0.4)
        };
        // Behind: taken. After walking up to the car from its side, the game's camera is at the
        // side of where the view looks: refused, at the start and in mid-view.
        assert!(sane(at(0.0, 3.0), false, true, 0.0));
        assert!(sane(at(-30.0, 3.0), false, true, 0.0));
        for side in [90.0, -90.0, 180.0, 70.0] {
            assert!(!sane(at(side, 3.0), false, true, 0.0), "{side}");
            assert!(!sane(at(side, 3.0), false, false, 0.0), "{side}");
        }
        // 50 degrees round: not to start with, but kept in mid-view (the place swings a little
        // as the character climbs in or out).
        assert!(!sane(at(50.0, 3.0), false, true, 0.0));
        assert!(sane(at(50.0, 3.0), false, false, 0.0));
        assert!(sane(at(-50.0, 6.0), true, false, 0.0));
        // The heading counts, not the world's axes: a view that looks along -x.
        let west = core::f32::consts::FRAC_PI_2;
        assert!(sane(v(3.0, 0.0, 0.4), false, true, west));
        assert!(!sane(v(0.0, -3.0, 0.4), false, true, west));
        // Looking back from a vehicle (the heading turned round): the game's camera, behind the
        // vehicle, is in front of that view: not taken.
        assert!(!sane(at(0.0, 6.0), true, false, core::f32::consts::PI));
        // Straight over the head there is no behind.
        assert!(!sane(v(0.0, -0.05, 2.0), false, false, 0.0));
    }

    #[test]
    fn a_late_look_is_never_an_answer_of_no_room() {
        let free = Room {
            way: 0,
            free: 2.5,
            seated: false,
        };
        let none = Room { way: NONE, ..free };
        // Before the view: only a look's own answer counts.
        assert_eq!(verdict(Some(free), false, false, None), Verdict::Free);
        assert_eq!(verdict(Some(none), false, false, None), Verdict::NoRoom);
        assert_eq!(verdict(None, false, false, None), Verdict::Wait);
        // A look for the other view (on foot, and the character is in the seat now) is none.
        assert_eq!(verdict(Some(free), true, false, None), Verdict::Wait);
        assert_eq!(verdict(Some(none), true, true, Some(0)), Verdict::Free);
        // With the view on and the script stopped: held for a while, then the player's own
        // eyes until a look comes, and never "no room".
        assert_eq!(verdict(None, false, true, None), Verdict::Free);
        assert_eq!(verdict(None, false, true, Some(700_000)), Verdict::Free);
        assert_eq!(
            verdict(None, false, true, Some(ROOM_FRESH_US)),
            Verdict::Wait
        );
        // The look itself stays for that long, and a ray with no answer does not take it away.
        set_room(Some(free), 10_000_000);
        assert_eq!(room(10_700_000), Some(free));
        set_room(None, 10_800_000);
        assert_eq!(room(10_900_000), Some(free));
        assert_eq!(room(10_000_001 + ROOM_FRESH_US), None);
    }

    #[test]
    fn from_one_place_to_the_other_the_view_glides() {
        let game = v(0.5, -3.0, 0.8);
        let own = v(0.3, -2.5, 1.0);
        let mut s = Swap::NEW;
        // The first place, and the same one going on: as it is.
        assert_eq!(s.step(true, game, None, 0.025), game);
        assert_eq!(s.step(true, game, Some(game), 0.025), game);
        // The other one: from where the view was, a little at each call, all the way.
        let mut last = game;
        let mut calls = 0;
        loop {
            let now = s.step(false, own, Some(last), 0.025);
            assert!(
                (now - last).length() < (own - game).length() * 0.1,
                "{calls}"
            );
            last = now;
            calls += 1;
            if (now - own).length() < 1e-5 {
                break;
            }
            assert!(calls < 100);
        }
        assert!((calls as f32 * 0.025 - SWAP_S).abs() < 0.06, "{calls}");
        // And back: from where it is, not at once.
        let back = s.step(true, game, Some(own), 0.025);
        assert!((back - own).length() < 0.02);
        // Across the map (taken somewhere else): no glide.
        let mut s = Swap::NEW;
        s.step(true, game, None, 0.025);
        let far = v(900.0, 0.0, 0.0);
        assert_eq!(s.step(false, far, Some(game), 0.025), far);
    }

    #[test]
    fn the_games_place_comes_in_at_once_and_goes_out_slowly() {
        let mut p = Place::NEW;
        let far = v(0.0, -3.0, 0.5);
        assert_eq!(p.step(far, 0.025), far);
        // A wall: the game has it at 1 m, and so has the view, in the same call.
        let near = v(0.0, -1.0, 0.2);
        assert!((p.step(near, 0.025) - near).length() < 1e-5);
        // Round the character (the stick) at the same distance: at once, it is the game's way.
        let side = v(1.0, 0.0, 0.2);
        assert!((p.step(side, 0.025) - side).length() < 1e-4);
        // Out again: along the game's way, slowly.
        let out = v(3.0, 0.0, 0.5);
        let mut was = side.length();
        for _ in 0..200 {
            let now = p.step(out, 0.025);
            let l = now.length();
            assert!(l >= was - 1e-5 && l - was < 0.1);
            assert!((now * (1.0 / l) - out * (1.0 / out.length())).length() < 1e-4);
            was = l;
        }
        assert!((was - out.length()).abs() < 1e-4);
        // A cut of the game's (another camera, far from the last): as it is.
        let cut = v(-6.0, 4.0, 2.0);
        p.step(near, 0.025);
        assert!((p.step(cut, 0.025) - cut).length() < 1e-4);
        // Numbers that do not read go through untouched and keep nothing.
        assert!(!p.step(v(f32::NAN, 0.0, 0.0), 0.025).is_finite());
    }

    #[test]
    fn the_words_of_the_file() {
        assert_eq!(parse("game"), Some(true));
        assert_eq!(parse(" \"Own\" "), Some(false));
        assert_eq!(parse("third"), None);
    }

    #[test]
    fn a_wish_and_a_look_cross_while_they_are_fresh() {
        set_want(Some(FOOT), 1_000);
        assert_eq!(want(2_000), Some(FOOT));
        assert_eq!(want(2_000 + FRESH_US), None);
        set_want(None, 3_000);
        assert_eq!(want(3_001), None);
    }
}
