//! Hands that touch people (`touch_people`, off as it comes): the drawn hand stops at somebody who stands near
//! by instead of going through, a slow push moves that person back, and a fast open hand is a slap or a shove.
//! Every number marked "guess" is for the log and the player to settle.
//!
//! A person is a few plain capsules round the bones of head, trunk (neck to waist), shoulders and arms. There is
//! nothing under the waist: a hand goes through there as it always did. Every part is treated alike.
//!
//! * WHO: the nearest one within reach, standing, alive, human and grown up. How tall somebody is comes from the
//!   lengths of the bones, so it is the same sitting and standing (but for the trunk, measured straight from neck
//!   to chest to hip: somebody bent comes out shorter, never taller); who is shorter than [`GROWN_M`], or cannot be
//!   measured, is not touched at all: no stop, no push, no slap. Whoever a mission owns only stops the hand.
//! * THE HAND: only where it is drawn, never the view. The drawn one goes after the real one by small steps and is
//!   put out of whatever it gets into, so it stays on the side it came from and slides along the body, however deep
//!   the real one goes, until they are [`MOST_M`] apart; then it goes to it and nothing holds until it is out
//!   again. (Run 71: the real hand was let through at the middle of the trunk, 16 cm in, which every reach passes
//!   in a moment: the player saw it go right through.)
//! * A PUSH moves the person back by their place ([`People::slide`]), as roomstep.rs does with the player, with a
//!   look for walls and ground first. A speed given to them is gone at once (run 71: 0.00 m in every push and slap):
//!   the game moves people by their animation.
//! * A SLAP: once, with a wait after it and a buzz: the same jolt back, and something the game itself does
//!   ([`Act`]). With `true` the game is not told of any attack. With "attack" they also lose one point of health by
//!   the player's bare hand, through the game's own damage command: who runs, fights back or calls the police is
//!   then the game's word (seen so in the log of run 71). A closed hand (the trigger) is the punch of `fists`, as
//!   before, and none of this.
//!
//! Which of these the game obeys is not known yet, so the pushes and the slaps take [`PUSHES`], [`SLAPS`] and
//! [`HITS`] in turn, and the log tells of each what came of it.
//!
//! The commands' ids are from ViceHook's list of names (THIRD_PARTY.md), which has them from where they stand in
//! the game's order, not from a run; VIper's own for health, damage and tasks; the flinch and the words as VISE's
//! notes have them from their runs ([`MORE`]). Nobody is made to fall. The bones' names are VIper's `native_mesh` ids.
//!
//! [`tick`] (the home thread) finds the person and does what the game is asked; [`Touch`] (the hook) holds the
//! hands. Between them two small cells, never waited for.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use viper::query::Hits;
use viper::{DeathState, Entity, Gait, Game, Ped, Task};
use viper_rt::command::{self as raw, Args, Handle};
use viper_rt::engine::{self, Pool};
use viper_rt::layout::game as g;
use viper_rt::layout::game::native_mesh as nm;
use viper_rt::math::Vec3;

use crate::grab::Cell;
use crate::holster::{GAME_HOLSTER_L, GAME_HOLSTER_R};

const OFF: u32 = 0;
const SOFT: u32 = 1;
const ATTACK: u32 = 2;
static MODE: AtomicU32 = AtomicU32::new(OFF);

/// What the word of the settings files says, as a number ([`set`]).
pub fn parse(word: &str) -> Option<f32> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["on", "true", "1", "yes", "si", "sí"]) {
        Some(1.0)
    } else if is(&["attack", "2"]) {
        Some(2.0)
    } else if is(&["off", "false", "0", "no"]) {
        Some(0.0)
    } else {
        None
    }
}

pub fn set(v: f32) {
    let mode = match v {
        v if v > 1.5 => ATTACK,
        v if v > 0.5 => SOFT,
        _ => OFF,
    };
    MODE.store(mode, Ordering::Relaxed);
}

pub fn value() -> f32 {
    MODE.load(Ordering::Relaxed) as f32
}

/// (Off in Gamepad mode and in third person, control.rs.)
pub fn on() -> bool {
    crate::control::gesture(MODE.load(Ordering::Relaxed) != OFF)
}

/// Ids of commands, all `(Handle ped, ...)`: GET_ENTITY_BONE_INDEX_BY_NAME (u32 name) -> int,
/// GET_WORLD_POSITION_OF_ENTITY_BONE (int) -> vec3 (both as in carhandle.rs), IS_PED_HUMAN -> bool,
/// IS_PED_IN_ANY_VEHICLE (bool, bool, bool; what they pick is not known: all false) -> bool, IS_PED_RAGDOLL
/// -> bool, IS_PED_FLEEING -> bool, IS_PED_IN_COMBAT (Handle with) -> bool.
const IDS: [u64; 7] = [
    0x3893_EDB1_4535_7016,
    0xCB97_E35A_7D30_5AF1,
    0x566D_8862_467F_F9E2,
    0xE2DA_35F4_6685_4298,
    0xA7E3_A4AA_B81B_1688,
    0xC7E0_7B7D_4433_1FF4,
    0x9959_D871_B7A6_0E03,
];
const BONE: usize = 0;
const BONE_AT: usize = 1;
const HUMAN: usize = 2;
const RIDES: usize = 3;
const LIMP: usize = 4;
const FLEES: usize = 5;
const FIGHTS: usize = 6;
/// More ids; without one of them only its own part is left out. TASK_EVASIVE_ANIM (Handle ped, Handle from, i32
/// flags): with [`FLINCH`] "makes the ped flinch in place" (VISE's notes on tasks, from a run).
/// PLAY_PED_AMBIENT_SPEECH_NATIVE (Handle ped, *request) -> bool and _GET_PLAYING_SPEECH_CONTEXT (Handle ped) ->
/// u32, 0 when silent (VISE's notes on speech, from runs). IS_PED_USING_ANY_SCENARIO (Handle ped, bool) -> bool.
const MORE: [u64; 4] = [
    0xE431_64F7_A0DD_6D91,
    0xD72B_DB9D_71FB_0122,
    0x56C9_2433_B567_1DD7,
    0x7F07_AEBC_A854_B5CF,
];
const EVADE: usize = 0;
const SPEAK: usize = 1;
const SAYS: usize = 2;
const SCENE: usize = 3;
const FLINCH: i32 = 0x2081;
/// What is asked for after a slap: the context "insult". (Heard there by another way than this command, which
/// takes only some contexts: whether this one is a guess.)
const INSULT: u64 = 0xA2BF_3AD2;

/// A request for words as the game's scripts fill it, by VISE's notes: @0x10 the context, @0x18 variation -1 and
/// the parameters, the rest as it stands there; spoken to nobody.
#[repr(C, align(16))]
struct Words([u64; 16]);

fn words_of(context: u64) -> Words {
    let mut w = [0; 16];
    w[2] = context;
    w[3] = 0xA7D9_38A5_FFFF_FFFF;
    w[4] = 0x4_0000_0000;
    w[5] = 2;
    w[8] = 0x0001_0101_0000_0002;
    Words(w)
}

/// WEAPON_UNARMED: bare hands.
const BARE: u32 = 0xA271_9263;

/// The bones asked for, and their places in the list.
const BONES: [u32; 13] = [
    nm::BONE_HEAD,
    nm::BONE_NECK0,
    nm::BONE_SPINE3,
    nm::BONE_PELVIS,
    nm::BONE_L_UPPER_ARM,
    nm::BONE_L_FOREARM,
    nm::BONE_L_HAND,
    nm::BONE_R_UPPER_ARM,
    nm::BONE_R_FOREARM,
    nm::BONE_R_HAND,
    nm::BONE_L_THIGH,
    nm::BONE_L_CALF,
    nm::BONE_L_FOOT,
];
/// Only the first ones are read at every run; the leg is for the height.
const SHAPE: usize = 10;

/// Who is looked at: middle to middle, flat (m); kept until a little further. Every so often (us), and so many.
const NEAR_M: f32 = 1.25;
const KEEP_M: f32 = 1.5;
const LOOK_US: u64 = 200_000;
const ASKED: usize = 4;
/// The bones from the ankle to the base of the skull add up to this at least (m): a guess. They are about nine
/// tenths of the height (the test's figure), so this leaves out whoever is shorter than some 1.56 m, grown up or
/// not. Somebody young but as tall as that is not told apart: the game's list has no command for an age.
const GROWN_M: f32 = 1.42;
const GIANT_M: f32 = 2.2;
/// No word from the hook, or none of the person, for this long: over (us).
const FRESH_US: u64 = 300_000;

/// How thick the parts are, clothes and all (radius, m): guesses. The trunk is two side by side, this far to each
/// side of the spine.
const HEAD_R: f32 = 0.105;
const TRUNK_R: f32 = 0.145;
const TRUNK_SIDE_M: f32 = 0.05;
const SHOULDER_R: f32 = 0.10;
const UPPER_R: f32 = 0.065;
const FORE_R: f32 = 0.05;

/// So far (m) the real hand may be from the drawn one before that is let through: an arm's reach into somebody.
const MOST_M: f32 = 0.45;
/// The drawn hand follows along a body this much faster than the real one moves (m/s), in steps of this (m), so
/// many at most in a call.
const CATCH_MPS: f32 = 1.0;
const STEP_M: f32 = 0.02;
const STEPS: u32 = 24;
/// It is still at the body within this (m).
const SKIN_M: f32 = 0.005;
/// Further in one call is a jump of the tracking (m).
const JUMP_M: f32 = 0.6;
/// Time constant of the drawn hand going back to the real one (s).
const OUT_TAU_S: f32 = 0.10;
/// A push begins this deep (m), grows with the depth (m/s for each m) and is never faster than this.
const PUSH_FROM_M: f32 = 0.05;
const PUSH_GAIN: f32 = 4.0;
const PUSH_MPS: f32 = 0.6;
/// Nobody is moved further than this by hand (m) until they were left alone for so long (us).
const SLIDE_M: f32 = 0.45;
const REST_US: u64 = 2_500_000;
/// Half a person, for the look at what is behind them, and how far under their middle there must be ground (m).
const HALF_M: f32 = 0.3;
const GROUND_M: f32 = 1.5;
/// A step on their own feet (m).
const AWAY_M: f32 = 0.9;
/// An open hand this fast at the touch is a slap (m/s, guess), if this much of it goes into the person; faster
/// than the last is a jump of the tracking.
const SLAP_MPS: f32 = 2.0;
const SLAP_IN_MPS: f32 = 1.0;
const JUMP_MPS: f32 = 15.0;
/// The trigger from here on makes a fist (the host's fist.rs).
const FIST: f32 = 0.45;
/// The next slap not before (us); how far it jolts them back (m: least, for each m/s of the hand, most), and the
/// time constant of that (s).
const AGAIN_US: u64 = 900_000;
const SHOVE: [f32; 3] = [0.08, 0.03, 0.25];
const SHOVE_TAU_S: f32 = 0.08;
/// The second thing that is done comes so long after the first (us), and the next push not before this.
const THEN_US: u64 = 700_000;
const QUIET_US: u64 = 1_200_000;
/// Nobody this weak loses a point of health by a slap.
const WEAK: i32 = 30;
/// What came of a slap is told after these times (us).
const TELL_US: [u64; 3] = [500_000, 2_500_000, 8_000_000];
const LINES: u32 = 240;

fn unit(v: Vec3) -> Option<Vec3> {
    let l = v.length();
    (v.is_finite() && l > 1.0e-4).then(|| v * (1.0 / l))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Capsule {
    a: Vec3,
    b: Vec3,
    r: f32,
}

const NONE: Vec3 = Vec3::new(0.0, 0.0, 0.0);
const PARTS: usize = 8;
const WORDS: [&str; PARTS] = [
    "head",
    "trunk",
    "trunk",
    "shoulders",
    "left upper arm",
    "left forearm",
    "right upper arm",
    "right forearm",
];

/// The bones (from the person's own place) as capsules. `None`: these are not the bones of somebody there.
fn shape(b: &[Vec3; SHAPE]) -> Option<[Capsule; PARTS]> {
    if b.iter().any(|p| !p.is_finite() || p.length() > 1.6) {
        return None;
    }
    let [head, neck, chest, pelvis, lu, lf, lh, ru, rf, rh] = *b;
    let up = unit(head - neck)?;
    let side = unit(ru - lu)? * TRUNK_SIDE_M;
    let waist = (chest + pelvis) * 0.5;
    let c = |a, b, r| Capsule { a, b, r };
    Some([
        c(head, head + up * 0.10, HEAD_R),
        // (To the waist and no further.)
        c(neck - side, waist - side, TRUNK_R),
        c(neck + side, waist + side, TRUNK_R),
        c(lu, ru, SHOULDER_R),
        c(lu, lf, UPPER_R),
        c(lf, lh, FORE_R),
        c(ru, rf, UPPER_R),
        c(rf, rh, FORE_R),
    ])
}

/// From the ankle to the base of the skull along the bones (m): the same in every pose.
fn tall(b: &[Vec3; BONES.len()]) -> Option<f32> {
    let way = [b[0], b[1], b[2], b[3], b[10], b[11], b[12]];
    let t: f32 = way.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    t.is_finite().then_some(t)
}

/// Whether somebody is on their feet: hip over ankle nearly as far as the leg is long.
fn stands(hip: Vec3, knee: Vec3, foot: Vec3) -> bool {
    let leg = (hip - knee).length() + (knee - foot).length();
    leg.is_finite() && leg > 0.3 && hip.z - foot.z > 0.85 * leg
}

/// Whether somebody of these bones, drawn at `size` of them, is surely grown up.
fn grown(tall: Option<f32>, size: Option<f32>) -> bool {
    match (tall, size) {
        (Some(t), Some(s)) => (GROWN_M..=GIANT_M).contains(&(t * s.min(1.0))),
        _ => false,
    }
}

/// How deep a ball at `p` is in a capsule (m), and the way out.
fn depth(c: &Capsule, p: Vec3, r: f32, side: Vec3) -> (f32, Vec3) {
    let ab = c.b - c.a;
    let l = ab.dot(ab);
    let t = if l > 1.0e-8 {
        ((p - c.a).dot(ab) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = p - (c.a + ab * t);
    (c.r + r - d.length(), unit(d).unwrap_or(side))
}

/// The points of a hand and how thick it is there.
type Points = [(Vec3, f32); 3];

fn deepest(caps: &[Capsule], pts: &Points, off: Vec3, side: Vec3) -> Option<(f32, Vec3, usize)> {
    let mut best: Option<(f32, Vec3, usize)> = None;
    for (i, c) in caps.iter().enumerate() {
        for (p, r) in pts {
            let (d, out) = depth(c, *p + off, *r, side);
            if d > 5.0e-4 && best.is_none_or(|b| d > b.0) {
                best = Some((d, out, i));
            }
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Free,
    /// At a part, on this side of it.
    On(usize, Vec3),
    /// Let through: nothing holds until it is out.
    Through,
}

/// One drawn hand.
#[derive(Clone, Copy, Debug)]
struct Held {
    way: Way,
    off: Vec3,
    last: Option<Vec3>,
    at_us: u64,
}

impl Held {
    const NEW: Held = Held {
        way: Way::Free,
        off: NONE,
        last: None,
        at_us: 0,
    };

    /// One call: how far the drawn hand is moved, how far it is held back in all (0: not), and the part and side
    /// of a touch that began now. `pts`: `None`: this hand touches nobody now.
    fn step(
        &mut self,
        now: u64,
        caps: &[Capsule],
        pts: Option<&Points>,
    ) -> (Vec3, f32, Option<(usize, Vec3)>) {
        let dt = now.saturating_sub(self.at_us);
        self.at_us = now;
        if dt > FRESH_US {
            *self = Held {
                at_us: now,
                ..Held::NEW
            };
        }
        let s = dt.min(FRESH_US) as f32 * 1.0e-6;
        let ease = 1.0 - libm::expf(-s / OUT_TAU_S);
        let Some(pts) = pts.filter(|p| p.iter().all(|q| q.0.is_finite())) else {
            (self.way, self.last) = (Way::Free, None);
            self.off = settle(self.off * (1.0 - ease));
            return (self.off, 0.0, None);
        };
        let moved = self
            .last
            .replace(pts[0].0)
            .map(|l| pts[0].0 - l)
            .filter(|m| m.length() < JUMP_M);
        let inside = || deepest(caps, pts, NONE, NONE).is_some();
        match (moved, self.way) {
            // (Was not looked at before: what it is in already never throws it out.)
            (None, _) => self.way = if inside() { Way::Through } else { Way::Free },
            (_, Way::Through) if self.off == NONE && !inside() => self.way = Way::Free,
            _ => {}
        }
        if self.way == Way::Through {
            self.off = settle(self.off * (1.0 - ease));
            return (self.off, 0.0, None);
        }
        // The drawn hand is where it was; from there it goes after the real one, all of the way (a fast hand is
        // past an arm in one call), and is put out of what it gets into.
        let m = moved.unwrap_or(NONE);
        let (was_on, side) = match self.way {
            Way::On(_, side) => (true, side),
            _ => (false, unit(m * -1.0).unwrap_or(NONE)),
        };
        let mut off = self.off - m;
        let travel = m.length()
            + if was_on {
                CATCH_MPS * s
            } else {
                self.off.length() * ease
            };
        let n = (libm::ceilf(travel / STEP_M) as u32).clamp(1, STEPS);
        let one = travel / n as f32;
        let (mut first, mut contact) = (None, None);
        for _ in 0..n {
            let far = off.length();
            off = if far <= one {
                NONE
            } else {
                off * (1.0 - one / far)
            };
            for _ in 0..4 {
                let Some((d, out, part)) =
                    deepest(caps, pts, off, side).filter(|hit| hit.1 != NONE)
                else {
                    break;
                };
                off = off + out * d;
                contact = Some((part, out));
                first = first.or(contact);
            }
        }
        if was_on && contact.is_none() {
            // (Two calls a moment apart: too small a step to get into anything.)
            let wide = pts.map(|(p, r)| (p, r + SKIN_M));
            contact = deepest(caps, &wide, off, side)
                .filter(|hit| hit.1 != NONE)
                .map(|(_, out, part)| (part, out));
        }
        if !off.is_finite() {
            *self = Held {
                at_us: now,
                ..Held::NEW
            };
            return (NONE, 0.0, None);
        }
        self.off = settle(off);
        if self.off.length() > MOST_M {
            self.way = Way::Through;
            return (self.off, 0.0, None);
        }
        let Some((part, out)) = contact else {
            self.way = Way::Free;
            return (self.off, 0.0, None);
        };
        self.way = Way::On(part, out);
        (self.off, self.off.length(), first.filter(|_| !was_on))
    }
}

/// Too little to see is nothing.
fn settle(off: Vec3) -> Vec3 {
    if off.length() < 1.0e-3 {
        NONE
    } else {
        off
    }
}

/// The person near by, for the hook: the capsules from their own place (they move on between two looks).
#[derive(Clone, Copy)]
struct Person {
    ptr: usize,
    slot: u32,
    at_us: u64,
    caps: [Capsule; PARTS],
}

static PERSON: Cell<Option<Person>> = Cell::new(None);
/// The last call in which a hand was free for this (us).
static WANTED_US: AtomicU64 = AtomicU64::new(0);
/// A buzz of each controller from then on (us).
static BUZZ_US: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// On, off and on again after that (us): a slap has both, a touch the first.
const BUZZ_ON_US: u64 = 70_000;
const SLAP_BIT: u64 = 1 << 63;
const BUZZ_AGAIN_US: u64 = 400_000;

/// VRG1 flags: the host buzzes that controller as at a holster (and keeps a grip that closes in that very
/// moment from the game).
pub fn flags(now: u64) -> u32 {
    let on = |k: usize| {
        let v = BUZZ_US[k].load(Ordering::Relaxed);
        let t = now.saturating_sub(v & !SLAP_BIT);
        v != 0
            && (t < BUZZ_ON_US
                || v & SLAP_BIT != 0 && (2 * BUZZ_ON_US..3 * BUZZ_ON_US).contains(&t))
    };
    (if on(0) { GAME_HOLSTER_L } else { 0 }) | (if on(1) { GAME_HOLSTER_R } else { 0 })
}

/// What a hand does, for the home thread.
#[derive(Clone, Copy)]
struct Now {
    at_us: u64,
    /// The person (pool slot), the part, how far it is held back (m), its side, and whether it was let through.
    who: u32,
    part: usize,
    held: f32,
    side: Vec3,
    way: Way,
}

#[derive(Clone, Copy)]
struct Slap {
    at_us: u64,
    who: u32,
    hand: usize,
    part: usize,
    speed: f32,
    into: f32,
    /// The way the person is shoved, flat.
    dir: Vec3,
}

struct Told {
    hand: [Option<Now>; 2],
    slap: Option<Slap>,
}

static TOLD: Cell<Told> = Cell::new(Told {
    hand: [None; 2],
    slap: None,
});

/// The way a push from this side goes, flat (`None`: a hand laid on from above pushes nobody).
fn push_way(side: Vec3) -> Option<Vec3> {
    let flat = Vec3::new(-side.x, -side.y, 0.0);
    unit(flat).filter(|_| flat.length() > 0.35)
}

/// What a touch that begins with this velocity is: a slap, with its speed and how much of it goes in.
fn slaps(v: Vec3, side: Vec3, trigger: f32) -> Option<(f32, f32)> {
    let (s, into) = (v.length(), -v.dot(side));
    (v.is_finite() && trigger < FIST && (SLAP_MPS..JUMP_MPS).contains(&s) && into >= SLAP_IN_MPS)
        .then_some((s, into))
}

/// The hook's side.
pub struct Touch {
    seen: Option<Person>,
    /// Whose place the hands' last ones are from.
    who: Option<u32>,
    held: [Held; 2],
    /// Each hand's last places from the head (the headset's axes, m), for its speed.
    path: [[(u64, [f32; 3]); 8]; 2],
    n: [usize; 2],
    slapped_us: u64,
    /// Not taken by the cell yet.
    slap: Option<Slap>,
}

/// A hand that is free to touch: its velocity (world, m/s) and its trigger.
pub type Free = Option<(Vec3, f32)>;
/// A hand as it is to be drawn, in the world: the wrist, and the way of the fingers if known.
pub type Wrist = (Vec3, Option<Vec3>);

impl Touch {
    pub const NEW: Touch = Touch {
        seen: None,
        who: None,
        held: [Held::NEW; 2],
        path: [[(0, [0.0; 3]); 8]; 2],
        n: [0; 2],
        slapped_us: 0,
        slap: None,
    };

    /// A hand's speed now, from where it is from the head (the headset's axes: the stick's turns are not in it).
    pub fn speed(&mut self, now: u64, k: usize, at: [f32; 3]) -> [f32; 3] {
        let path = &mut self.path[k];
        // The place nearest to 50 ms ago.
        let before = path
            .iter()
            .filter(|p| p.0 != 0 && (25_000..=110_000).contains(&now.saturating_sub(p.0)))
            .min_by_key(|p| now.saturating_sub(p.0).abs_diff(50_000))
            .copied();
        path[self.n[k] % path.len()] = (now.max(1), at);
        self.n[k] = self.n[k].wrapping_add(1);
        before.map_or([0.0; 3], |(t, b)| {
            [0, 1, 2].map(|i| (at[i] - b[i]) * (1.0e6 / (now - t) as f32))
        })
    }

    /// One call, with both hands: how far each is moved (world, m).
    ///
    /// # Safety
    /// Inside the hook.
    pub unsafe fn step(
        &mut self,
        now: u64,
        wrists: [Option<Wrist>; 2],
        free: [Free; 2],
    ) -> [Vec3; 2] {
        if free.iter().any(Option::is_some) {
            WANTED_US.store(now, Ordering::Relaxed);
        }
        // (Not had this time: the one of the last call.)
        if let Some(p) = PERSON.with(|p| *p) {
            self.seen = p;
        }
        let person = self.seen.filter(|p| {
            now.saturating_sub(p.at_us) < FRESH_US && Pool::Peds.slot_of(p.ptr) == Some(p.slot)
        });
        let origin = person.map_or(NONE, |p| engine::position(p.ptr));
        self.held_at(now, person.map(|p| (p.slot, p.caps, origin)), wrists, free)
    }

    fn held_at(
        &mut self,
        now: u64,
        person: Option<(u32, [Capsule; PARTS], Vec3)>,
        wrists: [Option<Wrist>; 2],
        free: [Free; 2],
    ) -> [Vec3; 2] {
        let (who, caps, origin) = match &person {
            Some((who, caps, origin)) => (*who, &caps[..], *origin),
            None => (0, &[][..], NONE),
        };
        let now_who = person.as_ref().map(|p| p.0);
        if now_who != self.who {
            self.who = now_who;
            for h in &mut self.held {
                h.last = None;
            }
        }
        let mut told = [None; 2];
        let moved = [0, 1].map(|k: usize| {
            let pts = wrists[k].zip(free[k]).map(|((w, along), (_, trigger))| {
                let w = w - origin;
                let along = along.and_then(unit).unwrap_or(NONE);
                // The wrist, the palm, and the fingers of an open hand.
                let tip = if trigger < FIST { 0.16 } else { 0.10 };
                [
                    (w + along * 0.08, 0.035),
                    (w, 0.03),
                    (w + along * tip, 0.015),
                ]
            });
            let (off, held, began) = self.held[k].step(now, caps, pts.as_ref());
            if let (Some((part, side)), Some((v, trigger))) = (began, free[k]) {
                let slap = slaps(v, side, trigger)
                    .filter(|_| now.saturating_sub(self.slapped_us) > AGAIN_US);
                if let Some((speed, into)) = slap {
                    self.slapped_us = now;
                    self.slap = Some(Slap {
                        at_us: now,
                        who,
                        hand: k,
                        part,
                        speed,
                        into,
                        dir: push_way(side)
                            .or_else(|| push_way(v * -1.0))
                            .unwrap_or(NONE),
                    });
                }
                // (Not again and again for a hand that hovers at the surface.)
                let before = BUZZ_US[k].load(Ordering::Relaxed) & !SLAP_BIT;
                if slap.is_some() {
                    BUZZ_US[k].store(now | SLAP_BIT, Ordering::Relaxed);
                } else if now.saturating_sub(before) > BUZZ_AGAIN_US {
                    BUZZ_US[k].store(now, Ordering::Relaxed);
                }
            }
            told[k] = match self.held[k].way {
                Way::Free => None,
                way => Some(Now {
                    at_us: now,
                    who,
                    part: if let Way::On(part, _) = way {
                        part
                    } else {
                        PARTS
                    },
                    held,
                    side: if let Way::On(_, side) = way {
                        side
                    } else {
                        NONE
                    },
                    way,
                }),
            };
            off
        });
        let slap = self.slap;
        let taken = TOLD.with(|t| {
            t.hand = told;
            if slap.is_some() {
                t.slap = slap;
            }
        });
        if taken.is_some() {
            self.slap = None;
        }
        moved
    }
}

/// What may be done with somebody.
#[derive(Clone, Copy, PartialEq, Debug)]
enum May {
    Nothing(&'static str),
    /// A mission's, or not of the street: the hand stops, no more.
    Stop,
    Push,
}

#[derive(Clone, Copy)]
struct Near {
    ptr: usize,
    slot: u32,
    model: u64,
    bones: [i32; BONES.len()],
    may: May,
}

/// Something the game itself has for what happens to somebody.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Nothing,
    /// The game's own flinch ([`EVADE`]).
    Flinch,
    /// What they were at is dropped and they turn to the player.
    Turn,
    /// What they were at is dropped and they walk a step away.
    Away,
    /// They run from the player.
    Run,
}

/// What is tried at a push or a slap: whether they are moved back by hand, what is done at once, and after
/// [`THEN_US`].
struct Plan {
    words: &'static str,
    slide: bool,
    now: Act,
    then: Act,
}

const fn plan(words: &'static str, slide: bool, now: Act, then: Act) -> Plan {
    Plan {
        words,
        slide,
        now,
        then,
    }
}

/// In turn: pushes, slaps, and slaps that are attacks (the rest is then the game's own word).
const PUSHES: [Plan; 3] = [
    plan("moved back", true, Act::Nothing, Act::Nothing),
    plan("flinch, moved back", true, Act::Flinch, Act::Nothing),
    plan(
        "a step away on their own feet",
        false,
        Act::Away,
        Act::Nothing,
    ),
];
const SLAPS: [Plan; 3] = [
    plan(
        "flinch, moved back, then turn to you",
        true,
        Act::Flinch,
        Act::Turn,
    ),
    plan("turn to you, moved back", true, Act::Turn, Act::Nothing),
    plan("flinch, moved back, then run", true, Act::Flinch, Act::Run),
];
const HITS: [Plan; 2] = [
    plan("flinch, moved back", true, Act::Flinch, Act::Nothing),
    plan("moved back", true, Act::Nothing, Act::Nothing),
];
/// Who runs or fights already is only moved; who sits, lies or leans far over only flinches.
const BUSY: Plan = plan(
    "moved back only (they run or fight already)",
    true,
    Act::Nothing,
    Act::Nothing,
);
const SEATED: Plan = plan(
    "flinch only (not on their feet)",
    false,
    Act::Flinch,
    Act::Nothing,
);

/// A touch that goes on.
#[derive(Clone, Copy)]
struct Going {
    who: u32,
    part: usize,
    since_us: u64,
    last_us: u64,
    most: f32,
    through: bool,
    /// Its push was told, and it moves them back.
    begun: bool,
    slides: bool,
    /// How deep in the body the palm was at most where the arm was last written (m; under 0: outside).
    drawn: Option<f32>,
}

/// A push or a slap, until what came of it is told.
struct Tried {
    name: &'static str,
    n: u32,
    at_us: u64,
    told: usize,
    ptr: usize,
    slot: u32,
    from: Vec3,
    heading: f32,
    /// The head from their own place as it began, and the most it was away from there (m).
    head: Option<Vec3>,
    sway: f32,
    dir: Vec3,
    /// Still to be moved back by this (m), when that was last done (us), and how far they were in all.
    left: f32,
    last_us: u64,
    slid: f32,
    then: Act,
    task: Option<Task>,
    health: Option<i32>,
    wanted: Option<u32>,
}

/// How far somebody was moved by hand, and how far there is room for it.
#[derive(Clone, Copy)]
struct Slid {
    who: u32,
    used: f32,
    at_us: u64,
}

/// How much of `step` (m) is left for somebody who was moved by `used` already, with `room` behind them.
fn part_of(step: f32, used: f32, room: f32) -> f32 {
    if step.is_finite() {
        step.min(SLIDE_M - used).min(room).max(0.0)
    } else {
        0.0
    }
}

/// The plan of the `n`th (from 1) of these.
fn nth(plans: &'static [Plan], n: u32) -> &'static Plan {
    &plans[n.saturating_sub(1) as usize % plans.len()]
}

struct People {
    known: Option<Option<[usize; IDS.len()]>>,
    near: Option<Near>,
    next_us: u64,
    /// Who was measured: pool place and slot, bones, whether grown up.
    measured: Vec<(usize, u32, [i32; BONES.len()], bool)>,
    models: Vec<(u64, u32, May)>,
    /// The handlers of [`MORE`], 0: not there.
    more: [usize; MORE.len()],
    /// The parts of who is near, from their own place.
    caps: Option<[Capsule; PARTS]>,
    going: [Option<Going>; 2],
    tried: Option<Tried>,
    slid: Slid,
    /// The room behind the one who is pushed or was slapped (m).
    room: f32,
    pushes: u32,
    slaps: u32,
    lines: u32,
}

static PEOPLE: Cell<People> = Cell::new(People {
    known: None,
    near: None,
    next_us: 0,
    measured: Vec::new(),
    models: Vec::new(),
    more: [0; MORE.len()],
    caps: None,
    going: [None; 2],
    tried: None,
    slid: Slid {
        who: 0,
        used: 0.0,
        at_us: 0,
    },
    room: 0.0,
    pushes: 0,
    slaps: 0,
    lines: 0,
});

/// The home thread, each run of grab.rs' `tick`.
pub fn tick(game: &Game<'_>, now: u64) {
    PEOPLE.with(|p| {
        let wanted = on() && now.saturating_sub(WANTED_US.load(Ordering::Relaxed)) < FRESH_US;
        if !wanted {
            if p.near.take().is_some() {
                PERSON.with(|s| *s = None);
            }
            // (What came of a push or a slap is still told.)
            if p.tried.is_some() || p.going.iter().any(Option::is_some) {
                p.follow(game, now);
            }
            return;
        }
        if now >= p.next_us {
            p.next_us = now + LOOK_US;
            p.look(game);
        }
        p.publish(now);
        p.follow(game, now);
    });
}

/// `(Handle ped) -> bool`.
///
/// # Safety
/// On the home thread; `at` is such a command's handler, `h` a ped's handle.
unsafe fn yes(at: usize, h: Handle) -> bool {
    raw::invoke(at, Args::new().handle(h), 1).bool()
}

/// A bone's place from the ped's own.
///
/// # Safety
/// As [`yes`], with a live ped.
unsafe fn bone_at(at: usize, ptr: usize, h: Handle, n: i32) -> Vec3 {
    raw::invoke(at, Args::new().handle(h).i32(n), 2).vec3() - engine::position(ptr)
}

impl People {
    fn say(&mut self, words: impl FnOnce() -> String) {
        if self.lines < LINES {
            self.lines += 1;
            viper::log!("vr touch: {}", words());
        }
    }

    /// Who is near.
    fn look(&mut self, game: &Game<'_>) {
        let was = self.near.take();
        let known = *self.known.get_or_insert_with(|| {
            let c = IDS.map(|id| game.command_handler(id).unwrap_or(0));
            let all = !c.contains(&0);
            if !all {
                viper::log!(
                    "vr touch: the game does not have every command this needs ({c:x?}): off"
                );
            }
            self.more = MORE.map(|id| game.command_handler(id).unwrap_or(0));
            viper::log!(
                "vr touch: the game has the flinch: {}, the words: {}, what is said: {}, scenes: {}",
                self.more[EVADE] != 0,
                self.more[SPEAK] != 0,
                self.more[SAYS] != 0,
                self.more[SCENE] != 0
            );
            all.then_some(c)
        });
        let (Some(c), Ok(me)) = (known, game.player()) else {
            return;
        };
        let Ok(here) = me.position() else { return };
        let mut all = Vec::new();
        for ped in game.nearby_peds(KEEP_M + 0.7).unwrap_or_default() {
            let same = was
                .is_some_and(|w| w.ptr == ped.entity().address() && w.slot == ped.entity().slot());
            let Ok(at) = ped.position() else { continue };
            let d = at - here;
            let flat = Vec3::new(d.x, d.y, 0.0).length();
            if flat < if same { KEEP_M } else { NEAR_M } && d.z.abs() < 1.2 {
                // (Of two as near, the one it was.)
                all.push((if same { flat - (KEEP_M - NEAR_M) } else { flat }, ped));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, ped) in all.iter().take(ASKED) {
            let (ptr, slot) = (ped.entity().address(), ped.entity().slot());
            let Ok(h) = ped.entity().handle() else {
                continue;
            };
            let (bones, may) = self.ask(&c, ped, ptr, slot, h);
            if may == May::Nothing("") {
                continue;
            }
            // SAFETY: a live ped, just told.
            let model = unsafe { engine::model_of(ptr) };
            if !matches!(may, May::Nothing(_)) {
                self.near = Some(Near {
                    ptr,
                    slot,
                    model,
                    bones,
                    may,
                });
            }
            if self.models.len() < 48 && !self.models.contains(&(model, slot, may)) {
                self.models.push((model, slot, may));
                let t = self.height(&c, ptr, h, &bones);
                self.say(|| {
                    // SAFETY: a live ped, just told.
                    let size = unsafe { crate::bodysize::of(ptr) };
                    format!(
                        "near {model:#018x}, person {slot:#x}: {:.2?} m of bones from ankle to skull now ({:.2?} of it the trunk, shorter when bent), drawn at {size:.3?}: {}",
                        t.map(|t| t.0),
                        t.map(|t| t.1),
                        match may {
                            May::Nothing(why) => format!("left alone ({why})"),
                            May::Stop => String::from("stops the hand, is not pushed (not one of the street's)"),
                            May::Push => String::from("stops the hand, can be pushed"),
                        }
                    )
                });
            }
            if self.near.is_some() {
                break;
            }
        }
        if self.near.is_none() && was.is_some() {
            PERSON.with(|s| *s = None);
        }
    }

    /// From ankle to skull ([`tall`]), and how much of it is the trunk (m).
    fn height(
        &self,
        c: &[usize],
        ptr: usize,
        h: Handle,
        bones: &[i32; BONES.len()],
    ) -> Option<(f32, f32)> {
        // (0 is the ped itself, under 0 none.)
        if bones.iter().any(|b| *b <= 0) {
            return None;
        }
        // SAFETY: a live ped and its own bones.
        let b = bones.map(|n| unsafe { bone_at(c[BONE_AT], ptr, h, n) });
        Some((tall(&b)?, (b[1] - b[2]).length() + (b[2] - b[3]).length()))
    }

    /// Somebody's bones, and what may be done with them. `Nothing("")`: not now, and not worth a line.
    fn ask(
        &mut self,
        c: &[usize; IDS.len()],
        ped: &Ped<'_>,
        ptr: usize,
        slot: u32,
        h: Handle,
    ) -> ([i32; BONES.len()], May) {
        let none = [-1; BONES.len()];
        // SAFETY: a live ped; each command takes what it is given here.
        let (human, rides, limp) = unsafe {
            (
                yes(c[HUMAN], h),
                raw::invoke(
                    c[RIDES],
                    Args::new().handle(h).bool(false).bool(false).bool(false),
                    1,
                )
                .bool(),
                yes(c[LIMP], h),
            )
        };
        if !human {
            return (none, May::Nothing("not human"));
        }
        if rides || limp || !matches!(ped.death_state(), Ok(DeathState::Alive)) {
            return (none, May::Nothing(""));
        }
        let had = self.measured.iter().find(|m| m.0 == ptr && m.1 == slot);
        let (bones, adult) = match had {
            Some(m) => (m.2, m.3),
            None => {
                // SAFETY: as above.
                let bones = BONES.map(|name| unsafe {
                    raw::invoke(c[BONE], Args::new().handle(h).u32(name), 1).i32()
                });
                // SAFETY: as above.
                let size = unsafe { crate::bodysize::of(ptr) };
                let adult = grown(self.height(c, ptr, h, &bones).map(|t| t.0), size);
                if self.measured.len() >= 32 {
                    self.measured.remove(0);
                }
                self.measured.push((ptr, slot, bones, adult));
                (bones, adult)
            }
        };
        if !adult {
            return (bones, May::Nothing("too short, or not measured"));
        }
        match ped.entity().is_ambient() {
            Ok(true) => (bones, May::Push),
            _ => (bones, May::Stop),
        }
    }

    /// Where the person is now, for the hook.
    fn publish(&mut self, now: u64) {
        let (Some(n), Some(Some(c))) = (self.near, self.known) else {
            return;
        };
        let person = (Pool::Peds.slot_of(n.ptr) == Some(n.slot))
            .then(|| {
                let h = crate::grab::handle(n.ptr);
                let mut b = [NONE; SHAPE];
                for (b, i) in b.iter_mut().zip(n.bones) {
                    // SAFETY: a live ped and its own bones.
                    *b = unsafe { bone_at(c[BONE_AT], n.ptr, h, i) };
                }
                shape(&b)
            })
            .flatten()
            .map(|caps| Person {
                ptr: n.ptr,
                slot: n.slot,
                at_us: now,
                caps,
            });
        self.caps = person.map(|p| p.caps);
        if person.is_none() {
            self.near = None;
        }
        PERSON.with(|s| *s = person);
    }

    /// How far somebody can go back that way: nothing behind them, and ground there (m).
    fn room(game: &Game<'_>, ped: &Ped<'_>, dir: Vec3) -> f32 {
        let Ok(at) = ped.position() else { return 0.0 };
        let it = ped.entity();
        let far = SLIDE_M + HALF_M;
        let all = Hits::MAP | Hits::VEHICLES | Hits::OBJECTS | Hits::PEDS;
        let free = match game.raycast(at, at + dir * far, all, Some(&it)) {
            Ok(None) => SLIDE_M,
            Ok(Some(hit)) => ((hit.position - at).length() - HALF_M).clamp(0.0, SLIDE_M),
            Err(_) => return 0.0,
        };
        let to = at + dir * free;
        let down = to - Vec3::new(0.0, 0.0, GROUND_M);
        match game.raycast(to, down, Hits::MAP | Hits::OBJECTS, Some(&it)) {
            Ok(Some(_)) => free,
            _ => 0.0,
        }
    }

    /// Moves somebody by `step` (m) along `dir`, as far as there is room. What it was.
    fn slide(&mut self, now: u64, ptr: usize, who: u32, dir: Vec3, step: f32) -> f32 {
        if self.slid.who != who || now.saturating_sub(self.slid.at_us) > REST_US {
            self.slid = Slid {
                who,
                used: 0.0,
                at_us: 0,
            };
        }
        let step = part_of(step, self.slid.used, self.room);
        if step <= 0.0 || !dir.is_finite() {
            return 0.0;
        }
        self.slid.used += step;
        self.slid.at_us = now;
        self.room -= step;
        // SAFETY: a live ped (the caller's), moved by its own setter a little, as roomstep.rs' player.
        unsafe {
            let at = engine::position(ptr);
            engine::set_ped_position(
                ptr,
                Vec3::new(at.x + dir.x * step, at.y + dir.y * step, at.z),
                false,
            );
        }
        step
    }

    /// Has the game do this with somebody. Whether it was asked, and its task if it has one to ask about.
    fn act(&self, ped: &Ped<'_>, me: &Entity<'_>, act: Act, dir: Vec3) -> (bool, Option<Task>) {
        let of = |t: viper::Result<Task>| (t.is_ok(), t.ok());
        match act {
            Act::Nothing => (true, None),
            Act::Flinch => {
                let (Ok(h), Ok(from)) = (ped.entity().handle(), me.handle()) else {
                    return (false, None);
                };
                if self.more[EVADE] == 0 {
                    return (false, None);
                }
                let mut a = Args::new();
                a.handle(h).handle(from).i32(FLINCH);
                // SAFETY: the command's own arguments ([`MORE`]), both peds live.
                unsafe { raw::invoke(self.more[EVADE], &a, 0) };
                (true, None)
            }
            Act::Turn => {
                let _ = ped.clear_tasks();
                of(ped.face(me, Some(2500)))
            }
            Act::Away => {
                let Ok(at) = ped.position() else {
                    return (false, None);
                };
                let _ = ped.clear_tasks();
                of(ped.go_to(at + dir * AWAY_M, Gait::Walk))
            }
            Act::Run => of(ped.flee_from(me)),
        }
    }

    /// Asks for a few words of somebody. What the command says to it (`None`: not there).
    fn speak(&self, h: Handle) -> Option<bool> {
        let at = self.more[SPEAK];
        let words = words_of(INSULT);
        let mut a = Args::new();
        a.handle(h).ptr(words.0.as_ptr());
        // SAFETY: the command's own arguments ([`MORE`]); `words` outlives the call.
        (at != 0).then(|| unsafe { raw::invoke(at, &a, 1) }.bool())
    }

    /// Whether somebody is on their feet now.
    fn upright(&self, n: &Near) -> bool {
        let Some(Some(c)) = self.known else {
            return false;
        };
        let h = crate::grab::handle(n.ptr);
        // SAFETY: a live ped (the caller's) and its own bones.
        let [hip, knee, foot] =
            [10, 11, 12].map(|i: usize| unsafe { bone_at(c[BONE_AT], n.ptr, h, n.bones[i]) });
        stands(hip, knee, foot)
    }

    /// Pushes, slaps, and what came of them.
    fn follow(&mut self, game: &Game<'_>, now: u64) {
        let Some((hands, slap)) = TOLD.with(|t| (t.hand, t.slap.take())) else {
            return;
        };
        let near = self
            .near
            .filter(|n| Pool::Peds.slot_of(n.ptr) == Some(n.slot));
        for (k, hand) in hands.iter().enumerate() {
            let hand = hand.filter(|h| now.saturating_sub(h.at_us) < FRESH_US);
            let person = near.filter(|n| hand.is_some_and(|h| h.who == n.slot));
            if let (Some(h), Some(n)) = (hand, person) {
                self.touching(game, now, k, h, n);
            } else if self.going[k].is_some_and(|g| now.saturating_sub(g.last_us) > 150_000) {
                self.end(k);
            }
        }
        if let (Some(s), Some(n)) = (slap, near) {
            if s.who == n.slot && now.saturating_sub(s.at_us) < FRESH_US {
                self.slap(game, now, s, n);
            }
        }
        self.after(game, now);
    }

    fn touching(&mut self, game: &Game<'_>, now: u64, k: usize, h: Now, n: Near) {
        if self.going[k].is_some_and(|g| g.who != n.slot) {
            self.end(k);
        }
        if self.going[k].is_none() && h.way == Way::Through {
            return;
        }
        let mut go = self.going[k].unwrap_or(Going {
            who: n.slot,
            part: h.part,
            since_us: now,
            last_us: now,
            most: 0.0,
            through: false,
            begun: false,
            slides: false,
            drawn: None,
        });
        let dt = now.saturating_sub(go.last_us).min(100_000) as f32 * 1.0e-6;
        go.last_us = now;
        go.through |= h.way == Way::Through;
        go.most = go.most.max(h.held);
        if matches!(h.way, Way::On(..)) && h.held > 0.02 {
            if let Some(d) = self.drawn_in(game, now, k, n.ptr) {
                go.drawn = Some(go.drawn.map_or(d, |m| m.max(d)));
            }
        }
        let want = ((h.held - PUSH_FROM_M) * PUSH_GAIN).min(PUSH_MPS);
        if let Some(dir) = push_way(h.side).filter(|_| want > 0.0 && n.may == May::Push) {
            // (Not while a slap or the push before is still at work.)
            let quiet = self
                .tried
                .as_ref()
                .is_none_or(|t| now.saturating_sub(t.at_us) > QUIET_US);
            if !go.begun && quiet {
                go.begun = true;
                go.slides = self.push(game, now, k, n, dir);
            }
            // (The look behind them was along the push as it began.)
            let same = self
                .tried
                .as_ref()
                .is_some_and(|t| t.slot == n.slot && t.dir.dot(dir) > 0.8);
            if go.slides && same {
                let by = self.slide(now, n.ptr, n.slot, dir, want * dt);
                if let Some(t) = self.tried.as_mut() {
                    t.slid += by;
                }
            }
        }
        self.going[k] = Some(go);
    }

    /// How deep in the person the palm is where the arm was last written (m; under 0: outside).
    fn drawn_in(&self, game: &Game<'_>, now: u64, k: usize, ptr: usize) -> Option<f32> {
        let me = game.player().ok()?.entity().address();
        let palm = crate::grab::palms(me, now)[k]?;
        // SAFETY: a live ped (the caller's).
        let p = palm - unsafe { engine::position(ptr) };
        self.caps?
            .iter()
            .map(|c| depth(c, p, 0.0, NONE).0)
            .reduce(f32::max)
    }

    /// A touch is over: one line.
    fn end(&mut self, k: usize) {
        let Some(go) = self.going[k].take() else {
            return;
        };
        self.say(|| {
            format!(
                "{} hand at the {} for {:.1} s, held back {:.2} m at most{}; {}; {}",
                ["left", "right"][k],
                WORDS.get(go.part).unwrap_or(&"inside"),
                go.last_us.saturating_sub(go.since_us) as f32 * 1.0e-6,
                go.most,
                if go.through { ", then let through" } else { "" },
                match go.drawn {
                    Some(d) => format!("the drawn palm's middle {d:.2} m inside the body at most"),
                    None => String::from("where the palm was drawn is not known"),
                },
                if go.begun { "a push" } else { "no push" }
            )
        });
    }

    /// What is done with somebody by `plans`, now: whether they are moved by hand.
    fn begin(
        &mut self,
        game: &Game<'_>,
        now: u64,
        n: Near,
        (name, count): (&'static str, u32),
        plans: &'static [Plan],
        (dir, jolt): (Vec3, f32),
    ) -> Option<(&'static Plan, String)> {
        let me = game.player().ok()?;
        let h = crate::grab::handle(n.ptr);
        let ped = game.ped_from_handle(h)?;
        let old = self
            .tried
            .take()
            .filter(|t| Pool::Peds.slot_of(t.ptr) == Some(t.slot));
        if let Some(t) = old.and_then(|t| t.task) {
            t.cancel(game);
        }
        let busy = self
            .does(n.ptr, me.entity().address())
            .is_none_or(|d| d.0 || d.1 || d.2);
        let plan = match (busy, self.upright(&n)) {
            (true, _) => &BUSY,
            (_, false) => &SEATED,
            _ => nth(plans, count),
        };
        self.room = if plan.slide && dir != NONE {
            Self::room(game, &ped, dir)
        } else {
            0.0
        };
        // SAFETY: a live ped; the command takes what it is given ([`MORE`]).
        let scene = (self.more[SCENE] != 0).then(|| unsafe {
            raw::invoke(self.more[SCENE], Args::new().handle(h).bool(false), 1).bool()
        });
        let health = ped.health().ok();
        let (asked, task) = self.act(&ped, &me.entity(), plan.now, dir);
        self.tried = Some(Tried {
            name,
            n: count,
            at_us: now,
            told: 0,
            ptr: n.ptr,
            slot: n.slot,
            // SAFETY: a live ped.
            from: unsafe { engine::position(n.ptr) },
            // SAFETY: as above.
            heading: unsafe { engine::heading(n.ptr) },
            head: self.caps.map(|c| c[0].a),
            sway: 0.0,
            dir,
            left: if plan.slide { jolt } else { 0.0 },
            last_us: now,
            slid: 0.0,
            then: plan.then,
            task,
            health,
            wanted: me.wanted_level().ok(),
        });
        let words = format!(
            "{}{}; room behind them {:.2} m; in a scene of the game {scene:?}",
            plan.words,
            if asked {
                ""
            } else {
                " (the game was not asked: refused or not there)"
            },
            self.room
        );
        Some((plan, words))
    }

    /// A push begins. Whether it moves them by hand.
    fn push(&mut self, game: &Game<'_>, now: u64, k: usize, n: Near, dir: Vec3) -> bool {
        self.pushes += 1;
        let count = self.pushes;
        let Some((plan, words)) = self.begin(game, now, n, ("push", count), &PUSHES, (dir, 0.0))
        else {
            return false;
        };
        self.say(|| {
            format!(
                "push {count}: {} hand, person {:#x}: {words}",
                ["left", "right"][k],
                n.slot
            )
        });
        plan.slide
    }

    fn slap(&mut self, game: &Game<'_>, now: u64, s: Slap, n: Near) {
        self.slaps += 1;
        let (count, attack) = (self.slaps, MODE.load(Ordering::Relaxed) == ATTACK);
        let words = |what: &str| {
            format!(
                "slap {count}: {} hand, {:.1} m/s ({:.1} into them), on the {} of {:#018x}, person {:#x}: {what}",
                ["left", "right"][s.hand],
                s.speed,
                s.into,
                WORDS[s.part.min(PARTS - 1)],
                n.model,
                n.slot
            )
        };
        if n.may != May::Push {
            self.say(|| words("only felt (not one of the street's)"));
            return;
        }
        let jolt = (SHOVE[0] + SHOVE[1] * s.speed).min(SHOVE[2]);
        let plans: &'static [Plan] = if attack { &HITS } else { &SLAPS };
        let Some((_, done)) = self.begin(game, now, n, ("slap", count), plans, (s.dir, jolt))
        else {
            return;
        };
        let h = crate::grab::handle(n.ptr);
        let told = if !attack {
            "no attack for the game"
        } else if self
            .tried
            .as_ref()
            .and_then(|t| t.health)
            .is_some_and(|h| h > WEAK)
        {
            if let Ok(me) = game.player() {
                let mut a = Args::new();
                a.handle(h)
                    .i32(1)
                    .i32(-1)
                    .handle(crate::grab::handle(me.entity().address()))
                    .bool(false)
                    .u32(BARE);
                // SAFETY: the command's own arguments (as VIper's `Ped::damage`), both peds live.
                unsafe { raw::call(&g::APPLY_DAMAGE_TO_PED, &a, 0) };
            }
            "an attack for the game, one point of health"
        } else {
            "too weak to be hit, no attack"
        };
        let spoke = self.speak(h);
        self.say(|| words(&format!("{told}; {done}; asked for words: {spoke:?}")));
    }

    /// Whether somebody lies limp, flees, fights the player.
    fn does(&self, ptr: usize, me: usize) -> Option<(bool, bool, bool)> {
        let c = self.known??;
        let (h, me) = (crate::grab::handle(ptr), crate::grab::handle(me));
        // SAFETY: live peds (the caller's); each command takes what it is given.
        Some(unsafe {
            (
                yes(c[LIMP], h),
                yes(c[FLEES], h),
                raw::invoke(c[FIGHTS], Args::new().handle(h).handle(me), 1).bool(),
            )
        })
    }

    /// What is still to be done of a push or a slap, and what came of it.
    fn after(&mut self, game: &Game<'_>, now: u64) {
        let Some(mut a) = self.tried.take() else {
            return;
        };
        let h = crate::grab::handle(a.ptr);
        let alive = Pool::Peds.slot_of(a.ptr) == Some(a.slot);
        let me = game.player().ok();
        let t = now.saturating_sub(a.at_us);
        let tell = TELL_US.get(a.told).is_some_and(|at| t >= *at);
        let then = a.then != Act::Nothing && t >= THEN_US;
        // (Asked only when it is needed.)
        let does = me
            .as_ref()
            .filter(|_| alive && (tell || then))
            .and_then(|m| self.does(a.ptr, m.entity().address()));
        if alive {
            let dt = now.saturating_sub(a.last_us) as f32 * 1.0e-6;
            a.last_us = now;
            let step = a.left * (1.0 - libm::expf(-dt / SHOVE_TAU_S));
            a.left -= step;
            if step > 1.0e-4 {
                a.slid += self.slide(now, a.ptr, a.slot, a.dir, step);
            }
            if let (Some(was), Some(c)) = (
                a.head,
                self.caps
                    .filter(|_| self.near.is_some_and(|n| n.slot == a.slot)),
            ) {
                a.sway = a.sway.max((c[0].a - was).length());
            }
            if then {
                let act = core::mem::replace(&mut a.then, Act::Nothing);
                // (Who runs or fights by now has their own mind.)
                let free = does.is_some_and(|d| !(d.0 || d.1 || d.2));
                let ped = game.ped_from_handle(h).filter(|_| free);
                if let (Some(ped), Some(m)) = (ped, &me) {
                    a.task = self.act(&ped, &m.entity(), act, a.dir).1;
                }
            }
        }
        if !tell {
            self.tried = Some(a);
            return;
        }
        a.told += 1;
        let stars = me.as_ref().and_then(|m| m.wanted_level().ok());
        // SAFETY: a live ped; the command takes what it is given ([`MORE`]).
        let says = (alive && self.more[SAYS] != 0)
            .then(|| unsafe { raw::invoke(self.more[SAYS], Args::new().handle(h), 1) }.u32());
        self.say(|| {
            let what = format!("{} {}, {:.1} s after", a.name, a.n, t as f32 * 1.0e-6);
            let Some((limp, flees, fights)) = does else {
                return format!("{what}: they are gone; wanted {:?}, now {stars:?}", a.wanted);
            };
            // SAFETY: a live ped.
            let (d, turned) = unsafe {
                (
                    engine::position(a.ptr) - a.from,
                    engine::heading(a.ptr) - a.heading,
                )
            };
            let turned = libm::atan2f(libm::sinf(turned), libm::cosf(turned)).to_degrees();
            let health = game.ped_from_handle(h).and_then(|p| p.health().ok());
            format!(
                "{what}: they went {:.2} m that way ({:.2} m in all), {:.2} m of it asked for by hand; turned {turned:.0} degrees; the head swung {:.2} m; task {:?}; says {:x?}; limp {limp}, flee {flees}, fight you {fights}; health {:?}, now {health:?}; wanted {:?}, now {stars:?}",
                d.dot(a.dir),
                d.length(),
                a.slid,
                a.sway,
                a.task.map(|t| t.status(game)),
                says,
                a.health,
                a.wanted
            )
        });
        if a.told < TELL_US.len() {
            self.tried = Some(a);
        } else if let Some(t) = a.task.filter(|_| alive) {
            // (Nobody is kept at what the mod gave them.)
            t.cancel(game);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    /// Somebody of 1.78 m who stands with the arms down: from the middle of the body, x to their right.
    fn bones(k: f32) -> [Vec3; BONES.len()] {
        [
            v(0.0, 0.0, 0.65),
            v(0.0, -0.02, 0.50),
            v(0.0, -0.02, 0.28),
            v(0.0, 0.0, -0.03),
            v(-0.18, 0.0, 0.45),
            v(-0.22, 0.0, 0.17),
            v(-0.24, 0.05, -0.08),
            v(0.18, 0.0, 0.45),
            v(0.22, 0.0, 0.17),
            v(0.24, 0.05, -0.08),
            v(-0.09, 0.0, -0.07),
            v(-0.10, 0.02, -0.49),
            v(-0.10, -0.02, -0.91),
        ]
        .map(|p| p * k)
    }

    fn person() -> [Capsule; PARTS] {
        shape(bones(1.0)[..SHAPE].try_into().unwrap()).unwrap()
    }

    /// A hand whose palm is at `p`, the fingers up.
    fn palm(p: Vec3) -> Wrist {
        (p - v(0.0, 0.0, 0.08), Some(v(0.0, 0.0, 1.0)))
    }

    const CALL: u64 = 33_000;

    /// The palm goes from `a` by `step` at every call; what each call gave.
    fn go(t: &mut Touch, a: Vec3, step: Vec3, calls: u64, trigger: f32) -> Vec<(Vec3, Vec3)> {
        let vel = step * (1.0e6 / CALL as f32);
        (0..calls)
            .map(|i| {
                let p = a + step * i as f32;
                let moved = t.held_at(
                    1_000_000 + i * CALL,
                    Some((7, person(), NONE)),
                    [None, Some(palm(p))],
                    [None, Some((vel, trigger))],
                );
                (p, moved[1])
            })
            .collect()
    }

    #[test]
    fn a_child_or_somebody_not_measured_is_left_alone() {
        let t = |k: f32| tall(&bones(k));
        assert!(grown(t(1.0), Some(1.0)) && grown(t(0.92), Some(1.0)));
        // 1.50 m and 1.35 m, and a grown one's bones drawn smaller.
        assert!(!grown(t(0.845), Some(1.0)));
        assert!(!grown(t(0.76), Some(1.0)) && !grown(t(1.0), Some(0.8)));
        // (A size over 1 makes nobody older.)
        assert!(!grown(t(0.82), Some(1.15)));
        assert!(
            !grown(None, Some(1.0)) && !grown(t(1.0), None) && !grown(Some(f32::NAN), Some(1.0))
        );
        // The same sitting: the legs bent at hip and knee.
        let mut b = bones(1.0);
        b[11] = b[10] + v(0.0, (b[11] - b[10]).length(), 0.0);
        b[12] = b[11] - v(0.0, 0.0, (bones(1.0)[12] - bones(1.0)[11]).length());
        assert!((tall(&b).unwrap() - t(1.0).unwrap()).abs() < 1.0e-3);
    }

    #[test]
    fn there_is_nothing_under_the_waist() {
        let caps = person();
        for c in &caps[1..3] {
            let low = c.a.z.min(c.b.z) - c.r;
            assert!(low > bones(1.0)[3].z, "{low}");
        }
        let mut b: [Vec3; SHAPE] = bones(1.0)[..SHAPE].try_into().unwrap();
        b[4].x = f32::NAN;
        assert!(shape(&b).is_none());
        b[4].x = 9.0;
        assert!(shape(&b).is_none());
    }

    /// How deep a palm drawn there is in the body (m).
    fn deep(p: Vec3) -> f32 {
        person()
            .iter()
            .map(|c| depth(c, p, 0.035, NONE).0)
            .fold(f32::MIN, f32::max)
    }

    #[test]
    fn a_slow_hand_stops_at_the_chest_and_stays_before_it() {
        let mut t = Touch::NEW;
        // From before the chest, 1 cm a call, straight on and out of the back (run 71: let through in the middle).
        let all = go(&mut t, v(0.0, 0.40, 0.35), v(0.0, -0.01, 0.0), 60, 0.0);
        for (p, off) in &all {
            let drawn = *p + *off;
            if p.y > 0.20 {
                assert_eq!(*off, NONE, "{p:?}");
            }
            assert!(deep(drawn) < 0.005, "{p:?} {off:?}");
            assert!(drawn.y > 0.10, "{p:?} {off:?}");
        }
        assert!(all[59].0.y < -0.15 && all[59].1.length() > 0.25);
        // It comes back with the real one, and is free before the body.
        let all = go(&mut t, all[59].0, v(0.0, 0.01, 0.0), 60, 0.0);
        assert!(all.iter().all(|(p, o)| deep(*p + *o) < 0.005));
        assert_eq!(all[59].1, NONE);
    }

    #[test]
    fn a_hand_too_far_behind_is_let_through_by_degrees() {
        let mut t = Touch::NEW;
        let all = go(&mut t, v(0.0, 0.40, 0.35), v(0.0, -0.01, 0.0), 120, 0.0);
        assert!(all.iter().all(|(_, o)| o.length() <= MOST_M + 0.02));
        assert!(all.iter().any(|(_, o)| o.length() > MOST_M - 0.03));
        assert!(all[119].1.length() < 0.02, "{:?}", all[119]);
        for w in all.windows(2) {
            let d = (w[1].0 + w[1].1) - (w[0].0 + w[0].1);
            assert!(d.length() < 0.2, "{w:?}");
        }
    }

    #[test]
    fn a_hand_at_rest_in_a_body_stays_at_it_call_by_call() {
        let mut t = Touch::NEW;
        let all = go(&mut t, v(0.0, 0.30, 0.35), v(0.0, -0.01, 0.0), 25, 0.0);
        let (p, off) = all[24];
        assert!(off.length() > 0.05);
        // Several calls a picture, a moment apart, and a pause between.
        let mut now = 1_000_000 + 24 * CALL;
        for i in 0..40 {
            now += if i % 4 == 0 { 30_000 } else { 3 };
            let m = t.held_at(
                now,
                Some((7, person(), NONE)),
                [None, Some(palm(p))],
                [None, Some((NONE, 0.0))],
            )[1];
            assert!(matches!(t.held[1].way, Way::On(..)), "{i}");
            assert!((m - off).length() < 0.03, "{i} {m:?} {off:?}");
        }
    }

    #[test]
    fn another_person_near_does_not_throw_the_hand() {
        let mut t = Touch::NEW;
        let all = go(&mut t, v(0.0, 0.60, 0.35), NONE, 3, 0.0);
        // The next nearest stands so that the hand is in them already.
        let m = t.held_at(
            1_000_000 + 3 * CALL,
            Some((8, person(), v(0.0, 0.55, 0.0))),
            [None, Some(palm(all[2].0))],
            [None, Some((NONE, 0.0))],
        )[1];
        assert_eq!(m, NONE);
        assert_eq!(t.held[1].way, Way::Through);
    }

    #[test]
    fn pushes_and_slaps_take_their_ways_in_turn() {
        let of = |n| nth(&PUSHES, n).words;
        assert!(of(1) != of(2) && of(2) != of(3) && of(1) == of(4));
        // The first of each moves them by hand: what is seen does not hang on the game.
        assert!(PUSHES[0].slide && SLAPS[0].slide && HITS[0].slide);
        assert!(!SEATED.slide && SEATED.now == Act::Flinch);
    }

    #[test]
    fn nobody_is_moved_far_nor_into_a_wall() {
        assert_eq!(part_of(0.02, 0.0, SLIDE_M), 0.02);
        assert_eq!(part_of(0.02, SLIDE_M, SLIDE_M), 0.0);
        assert_eq!(part_of(0.02, 0.0, 0.0), 0.0);
        assert_eq!(part_of(f32::NAN, 0.0, 1.0), 0.0);
        assert_eq!(part_of(-1.0, 0.0, 1.0), 0.0);
    }

    #[test]
    fn who_sits_is_not_on_their_feet() {
        let b = bones(1.0);
        assert!(stands(b[10], b[11], b[12]));
        let knee = b[10] + v(0.0, 0.42, 0.0);
        assert!(!stands(b[10], knee, knee - v(0.0, 0.0, 0.42)));
        assert!(!stands(NONE, NONE, NONE));
    }

    #[test]
    fn the_request_for_words_is_as_the_games_scripts_fill_it() {
        let w = words_of(INSULT);
        // SAFETY: plain numbers.
        let b: [u8; 128] = unsafe { core::mem::transmute(w.0) };
        let at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        assert_eq!(
            (at(0x10), at(0x18), at(0x1C)),
            (0xA2BF_3AD2, u32::MAX, 0xA7D9_38A5)
        );
        assert_eq!((at(0x24), at(0x28), at(0x2C)), (4, 2, 0));
        assert_eq!((at(0x40), at(0x44)), (2, 0x0001_0101));
    }

    #[test]
    fn a_hand_that_was_inside_already_is_not_thrown_out() {
        let mut t = Touch::NEW;
        let all = go(&mut t, v(0.0, 0.05, 0.35), NONE, 5, 0.0);
        assert!(all.iter().all(|a| a.1 == NONE));
        // Out and in again: now it holds.
        let all = go(&mut t, v(0.0, 0.30, 0.35), v(0.0, -0.01, 0.0), 20, 0.0);
        assert!(all[19].1.length() > 0.02);
    }

    #[test]
    fn a_hand_that_is_busy_goes_back_by_degrees() {
        let mut t = Touch::NEW;
        let all = go(&mut t, v(0.0, 0.30, 0.35), v(0.0, -0.01, 0.0), 24, 0.0);
        let held = all[23].1.length();
        let at = 1_000_000 + 24 * CALL;
        let w = [None, Some(palm(all[23].0))];
        let one = t.held_at(at, Some((7, person(), NONE)), w, [None; 2])[1].length();
        assert!(one > 0.0 && one < held);
        let mut last = one;
        for i in 1..30 {
            last = t.held_at(at + i * CALL, None, w, [None; 2])[1].length();
        }
        assert_eq!(last, 0.0);
    }

    #[test]
    fn a_fast_open_hand_slaps_once_and_a_fist_or_a_slow_one_does_not() {
        let side = v(0.0, 1.0, 0.0);
        assert!(slaps(v(0.0, -2.5, 0.0), side, 0.0).is_some());
        assert!(slaps(v(0.0, -1.5, 0.0), side, 0.0).is_none());
        assert!(slaps(v(0.0, -2.5, 0.0), side, 0.9).is_none());
        // Along the cheek and not into it; a jump of the tracking.
        assert!(slaps(v(3.0, -0.3, 0.0), side, 0.0).is_none());
        assert!(slaps(v(0.0, -40.0, 0.0), side, 0.0).is_none());
        // A swing of 4 m/s goes 13 cm in a call and is not lost at a forearm (x 0.23), nor told twice.
        let mut t = Touch::NEW;
        let step = v(-0.132, 0.0, 0.0);
        let all = go(&mut t, v(0.75, 0.03, 0.05), step, 5, 0.0);
        assert_eq!(t.slapped_us > 0, true, "{all:?}");
        let first = t.slapped_us;
        go(&mut t, v(0.75, 0.03, 0.05), step, 5, 0.0);
        assert_eq!(t.slapped_us, first);
    }

    #[test]
    fn a_push_is_level_and_a_hand_laid_on_a_head_pushes_nobody() {
        assert!(push_way(v(0.0, 0.1, 0.99)).is_none());
        let d = push_way(v(0.0, 0.8, 0.6)).unwrap();
        assert!((d - v(0.0, -1.0, 0.0)).length() < 1.0e-5);
    }

    #[test]
    fn the_speed_is_the_hands_own() {
        let mut t = Touch::NEW;
        assert_eq!(t.speed(1_000_000, 0, [0.0; 3]), [0.0; 3]);
        let v = t.speed(1_050_000, 0, [0.1, 0.0, 0.0]);
        assert!((v[0] - 2.0).abs() < 1.0e-3);
        // After a pause nothing is known.
        assert_eq!(t.speed(9_000_000, 0, [0.5, 0.0, 0.0]), [0.0; 3]);
    }

    #[test]
    fn a_touch_buzzes_once_and_a_slap_twice() {
        let on = |t: u64| flags(5_000_000 + t) != 0;
        BUZZ_US[1].store(5_000_000, Ordering::Relaxed);
        assert!(on(0) && on(60_000) && !on(80_000) && !on(150_000));
        BUZZ_US[1].store(5_000_000 | SLAP_BIT, Ordering::Relaxed);
        assert!(on(0) && !on(80_000) && on(150_000) && !on(220_000));
        BUZZ_US[1].store(0, Ordering::Relaxed);
        assert!(!on(0));
    }

    #[test]
    fn the_settings_words_are_read_and_kept() {
        for (word, v) in [("true", 1.0), ("\"attack\"", 2.0), ("Off", 0.0)] {
            assert_eq!(parse(word), Some(v));
            set(v);
            assert_eq!(value(), v);
        }
        assert_eq!(parse("maybe"), None);
        set(0.0);
    }
}
