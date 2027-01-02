//! (`veh_tool_view`) A locked car opened from outside, with a slim jim at the window or its key copied with
//! the phone at the door: the eyes go to one good place before the thing and stay there, and the view's
//! heading is turned to it once. ("There's been a couple times where I see a great angle of the slim jim
//! with no hands and it looks almost like a native VR implementation, and others where I'm looking totally
//! away.") The headset's turn and movement are on top of it in full as always. When the door opens the view
//! goes on from there into the seat; given up, it goes back to the character.
//!
//! How each is known (run 53, build 1.0.2.1: two slim jims, two keys, three times a car left locked):
//! * The slim jim is a thing of its own, [`JIM`], that hangs from the character: from 3.9 to 8.0 s after the
//!   button at one car, 2.0 to 9.3 s at the other, its door open at 7.3 and 8.6 s.
//! * The key: minigame.rs `Sign`, the phone at work at that door. At one car from the button on, for 4.1 s,
//!   and the game's task of getting in only 0.6 s after it; at the other the handle was pulled first, the
//!   phone still in the hand, and that task was over when the key was copied. So it counts only while that
//!   task does not run. (The scan before, from a distance, the player aims: that is left alone.) Such a car
//!   has its key, and no wires are wanted ([`Hold::copied`]).
//! * The task [`HANDLE`] ran where the handle was pulled and the car stayed locked (three of three), and with
//!   neither slim jim. So a character busy at the door without it has a slim jim coming: a guess, and the
//!   place is then the one where the two slim jims were on average.
//!
//! Where the eyes go is from the slim jims seen so far:
//! * Run 53, the one liked ("THAT was a good camera angle"): 0.15 to 0.16 m from the eyes on the level and
//!   0.22 to 0.28 m under them. Which way the view faced was not written down: [`ROUND`] is worked out.
//! * Run 54, the same car twice, its window higher: the thing 0.76 m over the car's place, 0.6 m over the
//!   character's. Held with [`ROUND`], 0.16 m before it and 0.06 m over it: "a little better, maybe back it
//!   up a touch". So the way and the height stay, and it is twice as far back.
//!
//! In both tries of run 54 the hold was over too soon, with the game's task of getting in still running: the
//! game itself moves the character by more than 0.35 m, to the door before the slim jim is out (at the first)
//! and as it goes to open it (at the second), and that was taken for walking off. So while that task runs
//! only the stick ends it, pushed far and for a while.
//!
//! Run 58: in a car park the eyes were put into the car being opened, as the place was reckoned from the car
//! next to it. So the way the view faces is the character's own, which stands square to the door
//! (whichcar.rs), and before the view moves all of it is looked over ([`wrong`]); otherwise it stays as it is.
//!
//! The arithmetic is tested here; lib.rs (`way_in_now`, `glide_view`) wires it into the hook calls.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use viper_rt::engine::{self, Pool};
use viper_rt::math::{wrap_angle, Vec3};

use crate::keyhand::Dial;
use crate::{car, doorway, grab, whichcar};

/// The models (hash) of the slim jim and of the phone in the hand, from the log of run 53 (toolwatch.rs).
const JIM: u64 = 0x1186_0308_621B_2B93;
const PHONE: u64 = 0xF16C_7BAD_368C_5ADE;
/// The task (pedask.rs `task_active`) that ran as the handle of a locked door was pulled, from the same
/// log: 0.2 to 1.0 s after the button.
pub const HANDLE: u16 = 280;

/// The setting: off; on, the character not drawn meanwhile; on, drawn with its arms at work.
pub const OFF: u8 = 0;
pub const BARE: u8 = 1;
pub const ARMS: u8 = 2;

/// The setting as the file has it (`None`: not known).
pub fn parse(v: &str) -> Option<u8> {
    match v.trim().trim_matches('"').to_ascii_lowercase().as_str() {
        "off" | "false" | "no" | "0" => Some(OFF),
        "on" | "true" | "yes" | "1" => Some(BARE),
        "arms" | "2" => Some(ARMS),
        _ => None,
    }
}

/// For the log.
pub const fn word(set: u8) -> &'static str {
    match set {
        OFF => "off",
        ARMS => "arms",
        _ => "on",
    }
}

/// A thing of the character's is this near it (m).
const NEAR_M: f32 = 1.2;
/// The eyes are this far before the slim jim on the level (m), and this much higher, at least and at most:
/// in between as high over the character's own place as a standing character's eyes (0.61 to 0.66 in the
/// logs; bent to the window they are 0.1 lower, so they are not asked).
const BACK_M: f32 = 0.32;
const OVER_M: [f32; 2] = [0.06, 0.20];
const STANDING_M: f32 = 0.66;
/// The same for the phone, which is held much lower (0.72 m under the eyes, run 54). Not seen in first
/// person yet: a guess.
const PHONE_BACK_M: f32 = 0.40;
const PHONE_OVER_M: [f32; 2] = [0.06, 0.35];
/// (`key_by_hand`) The eyes stand this far out from the side of the car's own box (m), no nearer to its middle line
/// and no further from it than this, at the seat's own eyes; those of a seat not known yet are about at the
/// car's middle. Run 63 had them from the character, which the game puts somewhere else each time (1.33 to 1.71 m
/// from the middle line, 0.42 behind the car's middle to 0.27 ahead of it): "on the second one I was almost at
/// the back door". Here they were 1.28 to 1.66 m out.
const OUT_M: f32 = 0.40;
const OUT_WITHIN_M: [f32; 2] = [1.20, 1.75];
const SEAT_Y_M: f32 = 0.0;
/// A box less wide than this on that side (m) is no car's. A character further than this (m) ahead of that place
/// or behind it is at another door, or at a lorry's: then the eyes go by the character, as they do where
/// the car is not known. And they are never further than this from the character's own (m).
const HALF_LEAST_M: f32 = 0.60;
const ALONG_M: f32 = 0.80;
const HAND_FAR_M: f32 = 1.20;
/// By the character: this far ahead of its own place (m; its own eyes, bent to the door, were 0.00 to 0.14 m
/// ahead in run 62).
const STAND_M: f32 = 0.05;
/// (`key_by_hand`) The eyes are as of one who crouches before the door, so that a level look meets its panel, just
/// under the window's sill (run 64: "we're looking more at the door panel rather than the window" is wanted): this
/// part of the vehicle's height over the ground, no lower and no higher than this (m); the last where its height
/// is not known. (Not by the phone: it is in the player's own hand then, and that goes where the eyes go.)
const PANEL: f32 = 0.60;
const PANEL_M: [f32; 2] = [0.80, 1.20];
const PANEL_USUAL_M: f32 = 1.00;
/// A character's own place is about this far over the ground (m): its eyes, [`STANDING_M`] over that, are 1.64 up.
const GROUND_M: f32 = 0.98;
/// The stick's circle on the door (keyhand.rs `Dial`): its middle is straight before the eyes, on the panel, and this
/// much lower (m; a guess: in reach of the whole arm, its top about level with the eyes). Not round the lock or the
/// handle: in run 65 the key was held 25 cm further back and 17 cm over the eyes, its circle half out of reach.
const DIAL_DOWN_M: f32 = 0.18;
/// The phone is the game's again for so long (us), the key copied: they stand up again, before the door swings past.
/// (It opened 1.0 s after that in run 64, twice; the eyes take a little longer than that for it. The phone is
/// held up for 0.8 s of it still: that sign is too late.)
const RISE_US: u64 = 100_000;
/// The view faces this far round from where the character faces, towards the car's rear (rad): 116 degrees from
/// the car's front. To the phone straight across: it is in the right hand, 0.25 m beside the character, so
/// the eyes are beside it too and not where its back is.
const ROUND: f32 = 0.449;
/// The thing is between the character and the car: no further ahead of it than this into the car's box, no
/// further to a side (m).
const INTO_M: f32 = 0.60;
const BESIDE_M: f32 = 0.60;
/// The eyes go no further from the character's own than this (m), nor further ahead than the car's side by
/// this; and the view faces no further from where the character does than this (rad).
const FAR_M: f32 = 0.90;
const SIDE_M: f32 = 0.10;
const TURN_MOST: f32 = 1.05;
/// Something was wrong with the place: it is looked at for this long more (us).
const AGAIN_US: u64 = 1_000_000;
/// Nothing is at work any more (the slim jim away, the key copied) and no door opened in this time (us).
const AFTER_US: u64 = 2_000_000;
/// Where the slim jim is thought to be if none is seen: from the character's own place towards the car,
/// to the car's rear, and up (m; the middle of the three cars).
const GUESS_M: [f32; 3] = [0.28, 0.05, 0.42];
/// The thing is this near (m) to what the eyes look at already: they stay where they are.
const NEAR_ENOUGH_M: f32 = 0.08;

/// The character stands: within this (m). With no slim jim seen: for this long (us), and no sooner than
/// this after the button. (They were in the hand after 0.5 to 3.9 s; at 1.5 s the character had yet to go
/// to the door, and the eyes went to a place that was not it.)
const STILL_M: f32 = 0.05;
const GUESS_US: u64 = 1_000_000;
const GUESS_LEAST_US: u64 = 5_000_000;
/// The thing is in its place: within this (m) for this long (us), or in the hand for this long.
const THING_STILL_M: f32 = 0.04;
const THING_STILL_US: u64 = 300_000;
const THING_MOST_US: u64 = 800_000;
/// The phone: no sooner than this after the button (us; it may be in the hand from before). From then on
/// the arm is the game's, and it is given this long to get there.
const KEY_LEAST_US: u64 = 1_000_000;
const KEY_ARM_US: u64 = 500_000;
/// The game's task is over at a door still shut: the key may begin to be copied for this long (us), and
/// once it is, the try goes on for this long after it (the door opened 0.7 s after it). Copied for less
/// than this it was the phone in the hand, and no key.
const KEY_COMES_US: u64 = 600_000;
const KEY_GONE_US: u64 = 2_500_000;
const KEY_TAKES_US: u64 = 1_500_000;
/// The stick pushed this far: it walks off. While the game's task of getting in runs: this far, for this
/// long (us).
const PUSHED: f32 = 0.30;
const PUSHED_FAR: f32 = 0.60;
const PUSHED_US: u64 = 700_000;
/// The character is this far (m) from where it was as the hold began: the game takes it elsewhere (0.4 to
/// 0.5 m is its way to the door). And the longest (us).
const AWAY_M: f32 = 1.5;
const MOST_US: u64 = 25_000_000;
/// The heading's turn: a quarter turn takes this long (s).
const TURN_S: f32 = 1.2;

// ---- The thing in the hand: looked for on the home thread, its place read on the hook calls ----

/// When a hook call last wanted it (us; 0: not now).
static WANT_US: AtomicU64 = AtomicU64::new(0);
/// What was found: the object, its pool slot, whether it is the phone, and when (us; 0: nothing).
static FOUND: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static FOUND_US: AtomicU64 = AtomicU64::new(0);
const FRESH_US: u64 = 400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Jim,
    Phone,
}

/// Ten times a second on the home thread; it looks only while a locked car is tried.
pub fn find(now_us: u64) {
    let want = WANT_US.load(Ordering::Relaxed);
    let ped = engine::local_ped();
    if want == 0 || now_us.saturating_sub(want) > FRESH_US || !engine::plausible(ped) {
        return;
    }
    // SAFETY: the local player's ped right now, checked to read as an entity.
    let at = unsafe { engine::position(ped) };
    let mut best: Option<(f32, usize, u32, Thing)> = None;
    for o in Pool::Objects.live() {
        let Some(slot) = Pool::Objects.slot_of(o).filter(|_| engine::plausible(o)) else {
            continue;
        };
        // SAFETY: a live object of the game's own pool, checked to read as an entity.
        let (model, p) = unsafe { (engine::model_of(o), engine::position(o)) };
        let thing = match model {
            JIM => Thing::Jim,
            PHONE => Thing::Phone,
            _ => continue,
        };
        let far = (p - at).length();
        if far < NEAR_M && best.is_none_or(|b| far < b.0) && grab::hangs(o) != Some(false) {
            best = Some((far, o, slot, thing));
        }
    }
    let Some((_, o, slot, thing)) = best else {
        FOUND_US.store(0, Ordering::SeqCst);
        return;
    };
    let words = [o, slot as usize, usize::from(thing == Thing::Phone)];
    if words != FOUND.each_ref().map(|w| w.load(Ordering::Relaxed)) {
        // (Another one: nobody takes half of it for the old one.)
        FOUND_US.store(0, Ordering::SeqCst);
        for (to, w) in FOUND.iter().zip(words) {
            to.store(w, Ordering::SeqCst);
        }
    }
    FOUND_US.store(now_us.max(1), Ordering::SeqCst);
}

/// On a hook call: the thing and its place in the world now. `want`: a locked car is tried.
pub fn thing(want: bool, now_us: u64) -> Option<(Thing, Vec3)> {
    WANT_US.store(if want { now_us.max(1) } else { 0 }, Ordering::Relaxed);
    let us = FOUND_US.load(Ordering::SeqCst);
    if !want || us == 0 || now_us.saturating_sub(us) > FRESH_US {
        return None;
    }
    let [o, slot, phone] = FOUND.each_ref().map(|w| w.load(Ordering::SeqCst));
    if FOUND_US.load(Ordering::SeqCst) == 0
        || Pool::Objects.slot_of(o).map(|s| s as usize) != Some(slot)
        || !engine::plausible(o)
    {
        return None;
    }
    // SAFETY: inside the hook; still the live object that was found (its slot is the same).
    let p = unsafe { engine::position(o) };
    let thing = if phone == 1 { Thing::Phone } else { Thing::Jim };
    p.is_finite().then_some((thing, p))
}

// ---- When, and where the eyes go ----

/// What one hook call sees. Places are the world's.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// The setting is on and the view can go its own way.
    pub set: bool,
    /// The enter button went down now; the vehicle's lock is known and shut.
    pub press: bool,
    pub shut: bool,
    /// The try goes on (locked.rs `Way`), and the character really gets in (a door opened).
    pub on: bool,
    pub really: bool,
    /// Nobody sits at the wheel, as far as is known.
    pub free: bool,
    /// The game's task of getting in runs, and [`HANDLE`]; the phone is at work at this door, still shut
    /// (minigame.rs `Door::told`).
    pub entering: bool,
    pub handle: bool,
    pub key: bool,
    /// (`key_by_hand`, keyhand.rs) The phone is in the player's own hand meanwhile.
    pub by_hand: bool,
    /// The phone's viewfinder is open; the left stick's push.
    pub aims: bool,
    pub stick: f32,
    /// The character's own place and heading, and its eyes as it stands.
    pub root: Vec3,
    pub body: f32,
    pub eyes: Vec3,
    /// The vehicle's place and axes (right, ahead, up), and the vehicles near.
    pub car: (Vec3, [Vec3; 3]),
    pub near: whichcar::Near,
    /// (`key_by_hand`) The same vehicle by its address, and how far ahead of its middle the seat's eyes are (m),
    /// if that is known.
    pub veh: usize,
    pub seat: Option<f32>,
    /// For the log: the way the player looks, the head's turn with it (heading and pitch, rad).
    pub look: [f32; 2],
    pub thing: Option<(Thing, Vec3)>,
}

/// What the eyes were put before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Door,
    /// The door, the phone in the player's own hand: the eyes stand, whatever the phone does.
    Hand,
    Thing(Thing),
}

impl What {
    fn word(self) -> &'static str {
        match self {
            What::Door => {
                "the window by the lock (the character is busy at the door, no slim jim seen yet)"
            }
            What::Hand => "the door, the phone in the player's own hand (key_by_hand)",
            What::Thing(Thing::Jim) => "the slim jim",
            What::Thing(Thing::Phone) => "the phone that copies the key",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    In,
    Over,
    Stick,
    Aims,
    Away,
    Done,
    Long,
    Off,
}

impl End {
    fn word(self) -> &'static str {
        match self {
            End::In => "the door opens, the view goes on into the car",
            End::Over => "given up at the door",
            End::Stick => "the left stick: the player walks off",
            End::Aims => "the player aims the phone",
            End::Away => "the character is far from where it stood",
            End::Done => "the small game is over and nothing came of it",
            End::Long => "it took too long",
            End::Off => "the view cannot go its own way any more",
        }
    }
}

/// Where the eyes are held, what they look at, and the heading that does.
#[derive(Clone, Copy, Debug)]
struct Spot {
    what: What,
    eye: Vec3,
    at: Vec3,
    face: f32,
    /// How much lower the eyes are while the key is copied by hand (m).
    down: f32,
}

impl Spot {
    /// The eyes' place while it is so.
    fn low(&self) -> Vec3 {
        self.eye - Vec3::new(0.0, 0.0, self.down)
    }

    /// The door as the stick's circle, the player's head `lean` (world) from that place.
    fn dial(&self, lean: Vec3) -> Dial {
        let eye = self.low();
        Dial {
            eye: eye + lean,
            middle: eye + way(self.face) * OUT_M - Vec3::new(0.0, 0.0, DIAL_DOWN_M),
            door: self.face,
        }
    }
}

/// The heading `h` as a way on the level.
fn way(h: f32) -> Vec3 {
    Vec3::new(-libm::sinf(h), libm::cosf(h), 0.0)
}

fn flat(v: Vec3) -> f32 {
    libm::hypotf(v.x, v.y)
}

/// The way to the rear of the car the character stands before.
fn rear(s: &Seen) -> Vec3 {
    whichcar::faced(&s.near, s.root, s.body).map_or(s.car.1, |(c, _)| c.b)[1] * -1.0
}

fn spot(what: What, at: Vec3, s: &Seen) -> Spot {
    let (round, back, over) = match what {
        What::Thing(Thing::Phone) => (0.0, PHONE_BACK_M, PHONE_OVER_M),
        _ => (ROUND, BACK_M, OVER_M),
    };
    // (A heading grows to the left.)
    let left = way(s.body + core::f32::consts::FRAC_PI_2);
    let face = wrap_angle(s.body + libm::copysignf(round, rear(s).dot(left)));
    let eye = at - way(face) * back;
    let z = at.z + (s.root.z + STANDING_M - at.z).clamp(over[0], over[1]);
    Spot {
        what,
        eye: Vec3::new(eye.x, eye.y, z),
        at,
        face,
        down: 0.0,
    }
}

/// How far down the eyes of one who stands go before the door of `c`.
fn crouch(c: Option<&whichcar::Car>, s: &Seen) -> f32 {
    let ground = s.root.z - GROUND_M;
    let high = c
        .map(|c| (c.at.z + c.hi.z - ground) * PANEL)
        .filter(|h| h.is_finite())
        .map_or(PANEL_USUAL_M, |h| h.clamp(PANEL_M[0], PANEL_M[1]));
    STANDING_M + GROUND_M - high
}

/// The car whose door it is: the one the character stands before, else the one that is tried. With the side the
/// character is at (1: the right one).
fn door_car(s: &Seen) -> Option<(whichcar::Car, f32)> {
    let tried = || s.near.iter().flatten().find(|c| c.veh.0 == s.veh).copied();
    let c = whichcar::faced(&s.near, s.root, s.body)
        .map(|(c, _)| c)
        .or_else(tried)?;
    let x = car::to_frame(c.b, s.root - c.at).x;
    let side = if x < 0.0 { -1.0 } else { 1.0 };
    let half = if x < 0.0 { -c.lo.x } else { c.hi.x };
    // (Beside it, and not before its bonnet.)
    (half >= HALF_LEAST_M && x.abs() >= half * 0.8).then_some((c, side))
}

/// The heading square to the side of the car the character is at, for who looks at its door; the character's
/// own where the car is not known.
pub fn door_heading(s: &Seen) -> f32 {
    door_car(s)
        .map(|(c, side)| {
            let to = c.b[0] * -side;
            libm::atan2f(-to.x, to.y)
        })
        .filter(|h| h.is_finite())
        .unwrap_or(s.body)
}

/// The phone in the player's own hand: the eyes' place before the front door, by the car alone, so that it is the
/// same each time wherever the game has the character. `None`: not to be told, or not free.
fn by_car(s: &Seen) -> Option<Spot> {
    let (c, side) = door_car(s)?;
    let half = if side < 0.0 { -c.lo.x } else { c.hi.x };
    let y = s.seat.filter(|_| c.veh.0 == s.veh).unwrap_or(SEAT_Y_M);
    let along = car::to_frame(c.b, s.root - c.at).y - y;
    let x = side * (half + OUT_M).clamp(OUT_WITHIN_M[0], OUT_WITHIN_M[1]);
    let on = |x: f32, z: f32| {
        let p = c.at + c.b[0] * x + c.b[1] * y;
        Vec3::new(p.x, p.y, z)
    };
    let to = Spot {
        what: What::Hand,
        // (As high as the player stands on the character's own ground.)
        eye: on(x, s.root.z + STANDING_M),
        at: on(side * half, s.root.z),
        face: door_heading(s),
        down: crouch(Some(&c), s),
    };
    let fits = along.abs() <= ALONG_M
        && (to.eye - s.eyes).length() <= HAND_FAR_M
        && to.face.is_finite()
        && !s.near.iter().flatten().any(|c| whichcar::covers(c, to.eye));
    fits.then_some(to)
}

/// The same by the character: the eyes as of one that stands before the door and looks at it.
fn stand(s: &Seen) -> Spot {
    let to = way(s.body);
    let up = |m| Vec3::new(0.0, 0.0, m);
    let front = whichcar::faced(&s.near, s.root, s.body).map(|(c, _)| c);
    Spot {
        what: What::Hand,
        eye: s.root + to * STAND_M + up(STANDING_M),
        at: s.root + to * GUESS_M[0],
        face: s.body,
        down: crouch(front.as_ref(), s),
    }
}

/// Why the eyes are not to go to `to`, if anything is wrong with it: it is looked over before the view moves.
fn wrong(to: &Spot, s: &Seen) -> Option<&'static str> {
    let Some((_, edge)) = whichcar::faced(&s.near, s.root, s.body) else {
        return Some("the character stands before no vehicle that is known");
    };
    let dir = way(s.body);
    let thing = to.at - s.root;
    let ahead = thing.dot(dir);
    if !(ahead > 0.0 && ahead < edge + INTO_M && flat(thing - dir * ahead) < BESIDE_M) {
        return Some("it is not between the character and the vehicle");
    }
    let goal = (to.eye - s.root).dot(dir);
    let inside = |c: &whichcar::Car| whichcar::covers(c, to.eye);
    if goal.is_nan() || goal > edge + SIDE_M || s.near.iter().flatten().any(inside) {
        return Some(
            "the place for the eyes is not on the character's side, outside of every vehicle",
        );
    }
    let far = (to.eye - s.eyes).length();
    if far.is_nan() || far > FAR_M {
        return Some("the place for the eyes is too far from the character's own");
    }
    (wrap_angle(to.face - s.body).abs() > TURN_MOST)
        .then_some("the view would face too far from where the character does")
}

/// Where the slim jim will be, as far as is known before.
fn guess(s: &Seen) -> Vec3 {
    let [to, back, up] = GUESS_M;
    s.root + way(s.body) * to + rear(s) * back + Vec3::new(0.0, 0.0, up)
}

/// The thing in the hand: where it is, since when it is there, and since when it is in the hand (us).
#[derive(Clone, Copy, Debug)]
struct Held {
    thing: Thing,
    at: Vec3,
    still: u64,
    since: u64,
}

/// A note for the log, with what was seen then.
#[derive(Clone, Copy, Debug)]
enum News {
    Goes(Spot, Seen, u64),
    There(Thing, Vec3, Seen, u64),
    /// Something is wrong with the place: the view does not move.
    Not(Spot, &'static str, Seen),
    /// With what was left of the heading's turn (rad), and how far the character was moved (m).
    Over(Spot, End, Seen, u64, [f32; 2]),
}

/// One try at a locked car.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    /// A locked car is tried since (us; 0: none).
    since: u64,
    /// The game's task of getting in was seen last (us; 0: not in this try), and [`HANDLE`] was seen.
    entering_us: u64,
    handle: bool,
    /// The character's place and since when it is there.
    root: Vec3,
    root_us: u64,
    thing: Option<Held>,
    /// A slim jim was seen in this try; the key was copied from when, and until when (us; 0: not).
    jim: bool,
    key_from: u64,
    key_us: u64,
    waits: bool,
    spot: Option<Spot>,
    /// The phone was last in the player's own hand (us), and the eyes stand up again after it.
    hand_us: u64,
    up: bool,
    began: u64,
    from: Vec3,
    /// Since when the stick is pushed far (us; 0: it is not).
    pushed_us: u64,
    /// When something was last at work; when something was first wrong with the place (us; 0: never).
    work_us: u64,
    wrong_us: u64,
    /// Held in this try already: before what, and when that was over (us).
    over: Option<(What, u64)>,
    /// The heading kept, until the character is in or has given up, where it is turned to, and its turn.
    heading: Option<f32>,
    faces: f32,
    turn: doorway::FaceTurn,
    /// For the log: the thing's place was told; what there is to tell.
    noted: bool,
    news: [Option<News>; 3],
}

impl Hold {
    pub const NEW: Hold = Hold {
        since: 0,
        entering_us: 0,
        handle: false,
        root: Vec3::new(0.0, 0.0, 0.0),
        root_us: 0,
        thing: None,
        jim: false,
        key_from: 0,
        key_us: 0,
        waits: false,
        spot: None,
        hand_us: 0,
        up: false,
        began: 0,
        from: Vec3::new(0.0, 0.0, 0.0),
        pushed_us: 0,
        work_us: 0,
        wrong_us: 0,
        over: None,
        heading: None,
        faces: 0.0,
        turn: doorway::FaceTurn::NEW,
        noted: false,
        news: [None; 3],
    };

    /// A locked car is tried: the thing in the hand is to be looked for.
    pub fn tries(&self) -> bool {
        self.since != 0
    }

    /// The character is at it, or may be in a moment, whether the game's task of getting in runs or not:
    /// it is not given up yet, and the arms are the game's.
    pub fn waits(&self) -> bool {
        self.waits
    }

    /// The key is, or was, at work in this try (not the phone still in the hand from before it).
    pub fn copies(&self) -> bool {
        self.key_from != 0
    }

    /// The thing was seen in its place, the arm that brought it there at rest.
    pub fn placed(&self) -> bool {
        self.noted
    }

    /// A slim jim was seen in this try: it is no key.
    pub fn jim(&self) -> bool {
        self.jim
    }

    /// The key of this car was copied in this try.
    pub fn copied(&self) -> bool {
        self.key_us.saturating_sub(self.key_from) >= KEY_TAKES_US && !self.jim
    }

    /// The eyes' place (world), without the headset's movement.
    pub fn eye(&self) -> Option<Vec3> {
        self.spot.map(|s| if self.up { s.eye } else { s.low() })
    }

    /// The thing is in the hand and looked at. (Not in the player's own: the character is drawn then.)
    pub fn shows(&self) -> bool {
        self.spot.is_some_and(|s| matches!(s.what, What::Thing(_)))
    }

    /// The heading the view is turned to, or stands at, with the phone in the player's own hand.
    pub fn hand_faces(&self) -> Option<f32> {
        self.spot.filter(|s| s.what == What::Hand).map(|s| s.face)
    }

    /// (keyhand.rs) The circle on the door for it: fixed to the door as the eyes' place is.
    pub fn dial(&self, lean: Vec3) -> Option<Dial> {
        let hand = self.spot.filter(|s| s.what == What::Hand)?;
        Some(hand.dial(lean))
    }

    fn note(&mut self, n: News) {
        if let Some(free) = self.news.iter_mut().find(|n| n.is_none()) {
            *free = Some(n);
        }
    }

    fn end(&mut self, end: End, s: &Seen, now_us: u64) {
        if let Some(spot) = self.spot.take() {
            self.over = Some((spot.what, now_us));
            let left = [
                self.heading.map_or(0.0, |h| wrap_angle(spot.face - h)),
                (s.root - self.from).length(),
            ];
            let us = now_us.saturating_sub(self.began);
            self.note(News::Over(spot, end, *s, us, left));
        }
        if end != End::In {
            self.heading = None;
        }
    }

    /// One hook call, after locked.rs `Way` was asked.
    pub fn step(&mut self, s: &Seen, now_us: u64) {
        if s.press {
            self.end(End::Over, s, now_us);
            *self = Hold {
                since: if s.shut { now_us.max(1) } else { 0 },
                root: s.root,
                root_us: now_us,
                news: self.news,
                ..Hold::NEW
            };
        }
        if self.since == 0 {
            return;
        }
        if !s.on {
            self.end(if s.really { End::In } else { End::Over }, s, now_us);
            *self = Hold {
                news: self.news,
                ..Hold::NEW
            };
            return;
        }
        let ago = |t: u64| now_us.saturating_sub(t);
        let since = ago(self.since);
        if (s.root - self.root).length() > STILL_M {
            (self.root, self.root_us) = (s.root, now_us);
        }
        let stands = ago(self.root_us);
        if s.entering {
            self.entering_us = now_us.max(1);
        }
        self.handle |= s.handle;
        self.thing = s.thing.map(|(thing, p)| match self.thing {
            Some(h) if h.thing == thing && (p - h.at).length() <= THING_STILL_M => h,
            was => Held {
                thing,
                at: p,
                still: now_us,
                since: was.filter(|h| h.thing == thing).map_or(now_us, |h| h.since),
            },
        });
        self.jim |= matches!(s.thing, Some((Thing::Jim, _)));
        if s.key && !s.entering && !s.really && since >= KEY_LEAST_US {
            self.key_us = now_us.max(1);
            if self.key_from == 0 {
                self.key_from = now_us.max(1);
            }
        }
        // While the game's task runs the character is the game's, which moves it to the door and about it:
        // that says nothing, nor does a stick that is only touched, nor the phone.
        if s.stick.is_nan() || s.stick < PUSHED_FAR {
            self.pushed_us = 0;
        } else if self.pushed_us == 0 {
            self.pushed_us = now_us.max(1);
        }
        let walks = if s.entering {
            self.pushed_us != 0 && ago(self.pushed_us) >= PUSHED_US
        } else {
            // (Before either has begun the stick is the walk to the door.)
            let begun = self.entering_us != 0 || self.key_us != 0;
            (s.stick.is_nan() || s.stick >= PUSHED) && begun
        };
        let aims = s.aims && !s.entering;
        let soon = self.entering_us != 0 && ago(self.entering_us) < KEY_COMES_US;
        let key = self.key_us != 0 && ago(self.key_us) < KEY_GONE_US;
        self.waits = since < MOST_US && !walks && !aims && (soon || key);
        // Where it is, once it is in its place, whether the eyes go to it or not.
        let there = self
            .thing
            .filter(|h| {
                let there = ago(h.still) >= THING_STILL_US || ago(h.since) >= THING_MOST_US;
                match h.thing {
                    Thing::Jim => there,
                    // (Not one still in the hand from before.)
                    Thing::Phone => {
                        there && self.key_us == now_us && ago(self.key_from) >= KEY_ARM_US
                    }
                }
            })
            .and_then(|h| s.thing.map(|(_, p)| (h.thing, p)));
        if let Some((t, p)) = there.filter(|_| !self.noted) {
            self.noted = true;
            self.note(News::There(t, p, *s, since));
        }
        // (Not by the vehicle's lock alone: the wrong one was watched, run 58.)
        let works = match self.spot.map(|p| p.what) {
            None => true,
            Some(What::Door) => s.entering && s.shut,
            Some(What::Thing(Thing::Jim)) => matches!(s.thing, Some((Thing::Jim, _))),
            Some(What::Thing(Thing::Phone) | What::Hand) => s.key,
        };
        if works {
            self.work_us = now_us;
        }
        if s.by_hand {
            self.hand_us = now_us;
        }
        self.up = ago(self.hand_us) > RISE_US;
        if self.spot.is_some() {
            let end = if s.really {
                Some(End::In)
            } else if !s.set {
                Some(End::Off)
            } else if walks {
                Some(End::Stick)
            } else if aims {
                Some(End::Aims)
            } else if (s.root - self.from).length() > AWAY_M {
                Some(End::Away)
            } else if ago(self.work_us) > AFTER_US {
                Some(End::Done)
            } else if since > MOST_US {
                Some(End::Long)
            } else {
                None
            };
            if let Some(end) = end {
                return self.end(end, s, now_us);
            }
        } else if !s.set || s.really || aims || walks || since > MOST_US {
            return;
        }
        // Over once in this try: anew only before a thing that came into the hand since, or that the eyes
        // were not before.
        let taken = self.thing.map_or(0, |h| h.since);
        let anew = match self.over {
            None => true,
            Some((was, _)) if s.by_hand => was != What::Hand,
            Some((was, us)) => there.is_some_and(|(t, _)| was != What::Thing(t) || taken > us),
        };
        if self.spot.is_none() && !anew {
            return;
        }
        // (What is by the car alone was looked over as it was made.)
        let by_car = s.by_hand.then(|| by_car(s)).flatten();
        let to = match (there, self.spot) {
            (_, Some(was)) if s.by_hand && was.what == What::Hand => return,
            _ if s.by_hand => by_car.unwrap_or_else(|| stand(s)),
            (Some((t, p)), None) => spot(What::Thing(t), p, s),
            (Some((t, p)), Some(was)) if was.what != What::Thing(t) => {
                let to = spot(What::Thing(t), p, s);
                if (to.eye - was.low()).length() > NEAR_ENOUGH_M {
                    to
                } else {
                    Spot {
                        eye: was.low(),
                        ..to
                    }
                }
            }
            (None, None)
                if s.entering
                    && s.free
                    && !self.handle
                    && since >= GUESS_LEAST_US
                    && stands >= GUESS_US =>
            {
                spot(What::Door, guess(s), s)
            }
            _ => return,
        };
        if !(to.eye.is_finite() && to.face.is_finite())
            || (self.wrong_us != 0 && ago(self.wrong_us) > AGAIN_US)
        {
            return;
        }
        if let Some(why) = wrong(&to, s).filter(|_| by_car.is_none()) {
            if self.wrong_us == 0 {
                self.wrong_us = now_us.max(1);
                self.note(News::Not(to, why, *s));
            }
            return;
        }
        if self.spot.is_none() {
            (self.began, self.from) = (now_us, s.root);
        }
        self.spot = Some(to);
        self.note(News::Goes(to, *s, since));
    }

    /// One call after [`Hold::step`]: the heading the view is to have, `now` the one it would have by
    /// itself (the head's own turn in neither). It is turned to the thing once and kept there, until the
    /// character is in the car. (Once more if the phone goes and a slim jim comes.)
    pub fn heading(&mut self, now: f32, dt_s: f32) -> Option<f32> {
        let h = match (self.heading, self.spot) {
            (Some(h), Some(s)) if s.face != self.faces => {
                self.faces = s.face;
                self.turn.begin(wrap_angle(s.face - h), TURN_S);
                h
            }
            (Some(h), _) => h,
            (None, Some(s)) if now.is_finite() => {
                self.faces = s.face;
                self.turn = doorway::FaceTurn::NEW;
                self.turn.begin(wrap_angle(s.face - now), TURN_S);
                now
            }
            _ => return None,
        };
        let h = wrap_angle(h + self.turn.step(dt_s));
        self.heading = Some(h);
        Some(h)
    }

    /// For the log: the next thing to tell, if any (a few in one try).
    pub fn line(&mut self) -> Option<String> {
        let n = self.news.iter_mut().find_map(Option::take)?;
        let secs = |us: u64| us as f32 / 1e6;
        Some(match n {
            News::There(t, p, s, us) => format!(
                "vr tool: {} is in its place, {:.1} s after the button: {}",
                What::Thing(t).word(),
                secs(us),
                places(p, &s)
            ),
            News::Not(to, why, s) => {
                let front = whichcar::faced(&s.near, s.root, s.body);
                format!(
                    "vr tool: veh_tool_view: the view stays as it is: {why} ({}; {} vehicles near, {}); {}",
                    to.what.word(),
                    s.near.iter().flatten().count(),
                    front.map_or(String::from("none before the character"), |(_, d)| format!(
                        "the one before the character begins {d:.2} m ahead of it"
                    )),
                    places(to.at, &s)
                )
            }
            News::Goes(to, s, us) => format!(
                "vr tool: veh_tool_view: {:.1} s after the button the eyes go before {}: {:.2} m before it and {:.2} m over it, {:.2} m from the character's own; the view's heading goes to {:.0} deg from the car's, once (the player looks {:.0} deg to the left of that now); in the car's axes the eyes will be at {}{}",
                secs(us),
                to.what.word(),
                flat(to.at - to.eye),
                to.low().z - to.at.z,
                (to.eye - s.eyes).length(),
                wrap_angle(to.face - car::heading(s.car.1)).to_degrees(),
                wrap_angle(s.look[0] - to.face).to_degrees(),
                in_car(to.low(), &s),
                if to.down == 0.0 {
                    String::new()
                } else {
                    format!(
                        ", crouched: {:.2} m over the ground, {:.2} m lower than it stands; up again once the key is copied",
                        STANDING_M + GROUND_M - to.down,
                        to.down
                    )
                }
            ),
            News::Over(was, end, s, us, [turn, moved]) => format!(
                "vr tool: veh_tool_view: over after {:.1} s: {} (the game's task of getting in {}, the left stick at {:.2}, the character {:.2} m from where it was); {:.0} deg were left of the heading's turn, the player looked {:.0} deg to the left of the heading held; the eyes were before {}{}",
                secs(us),
                end.word(),
                if s.entering { "runs" } else { "does not run" },
                s.stick,
                moved,
                turn.to_degrees().abs(),
                wrap_angle(s.look[0] - was.face).to_degrees(),
                was.what.word(),
                s.thing.map_or(String::new(), |(_, p)| {
                    let to = p - was.eye;
                    format!(
                        ", which was {:.2} m from them at the end, {:.2} m lower and itself {:.0} deg to the left of the heading held; {}",
                        flat(to),
                        -to.z,
                        wrap_angle(libm::atan2f(-to.x, to.y) - was.face).to_degrees(),
                        places(p, &s)
                    )
                })
            ),
        })
    }
}

/// For the log: a place in the car's axes (right, ahead, up, m).
fn in_car(p: Vec3, s: &Seen) -> String {
    let v = car::to_frame(s.car.1, p - s.car.0);
    format!("({:.2}, {:.2}, {:.2})", v.x, v.y, v.z)
}

/// For the log: what was not known of the view that was liked.
fn places(thing: Vec3, s: &Seen) -> String {
    let ahead = car::heading(s.car.1);
    let place = |p: Vec3| in_car(p, s);
    let off = |h: f32| wrap_angle(h - ahead).to_degrees();
    format!(
        "in the car's axes (right, ahead, up, m) it is at {}, the character at {}, its eyes as it stands at {}; headings from the car's (left positive, deg): the character {:.0}, the player's look {:.0}, and {:.0} up",
        place(thing),
        place(s.root),
        place(s.eyes),
        off(s.body),
        off(s.look[0]),
        s.look[1].to_degrees()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::whichcar::tests as park;
    use core::f32::consts::FRAC_PI_2;

    /// The view from the car's front, at a door.
    const FACE: f32 = FRAC_PI_2 + ROUND;

    const DT: u64 = 25_000;
    /// The character at the left door of a car that faces along +y: the car is to its right.
    const ROOT: Vec3 = Vec3::new(10.0, 20.0, 5.0);
    const SEEN: Seen = Seen {
        set: true,
        press: false,
        shut: true,
        on: true,
        really: false,
        free: true,
        entering: false,
        handle: false,
        key: false,
        by_hand: false,
        aims: false,
        stick: 0.0,
        root: ROOT,
        body: -FRAC_PI_2,
        eyes: Vec3::new(10.1, 20.0, 5.62),
        car: (
            Vec3::new(11.2, 20.3, 5.0),
            [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
        ),
        near: [
            Some(park::parked(1, Vec3::new(11.2, 20.3, 5.0))),
            None,
            None,
            None,
            None,
            None,
        ],
        veh: 1,
        seat: None,
        look: [-0.3, -0.5],
        thing: None,
    };

    /// Calls from the button on; `at` gives what is seen `ms` after it. The lines, and when.
    fn run(h: &mut Hold, ms: u64, at: impl Fn(u64) -> Seen) -> alloc::vec::Vec<(u64, String)> {
        let mut out = alloc::vec::Vec::new();
        for k in 0..ms * 1000 / DT {
            let t = k * DT / 1000;
            let s = Seen {
                press: k == 0,
                ..at(t)
            };
            h.step(&s, 1_000_000 + k * DT);
            h.heading(-0.3, 0.025);
            while let Some(l) = h.line() {
                out.push((t, l));
            }
        }
        out
    }

    const JIM_AT: Vec3 = Vec3::new(10.206, 19.866, 5.398);

    /// Run 53, 791 s: a slim jim; with `later` 1900 ms the one at 579 s.
    fn jim(t: u64, later: u64) -> Seen {
        Seen {
            entering: t >= 100,
            thing: (2000 + later..9300)
                .contains(&t)
                .then_some((Thing::Jim, JIM_AT)),
            really: t >= 8600,
            on: t < 10_500,
            ..SEEN
        }
    }

    #[test]
    fn the_slim_jim_is_straight_ahead_and_the_eyes_keep_still() {
        // One that comes late: first the window, then the thing.
        let mut h = Hold::NEW;
        let out = run(&mut h, 7000, |t| jim(t, 4000));
        assert_eq!(out.len(), 3, "{out:?}");
        assert!(
            out[0].0 == 5000 && out[0].1.contains("the window"),
            "{out:?}"
        );
        assert!((6200..6400).contains(&out[1].0) && out[1].1.contains("in its place"));
        assert!(out[2].1.contains("before the slim jim") && h.shows());
        // The slower of run 53: to the thing at once, and exactly before it.
        let quick = |t| jim(t, 1900);
        let mut h = Hold::NEW;
        let out = run(&mut h, 6000, quick);
        assert!(
            out.len() == 2 && (4100..4300).contains(&out[1].0),
            "{out:?}"
        );
        let eye = h.eye().unwrap();
        let to = JIM_AT - eye;
        assert!((flat(to) - BACK_M).abs() < 1e-3 && (to.z + OVER_M[1]).abs() < 1e-3);
        // Across the car and a little to its rear, whatever the game's camera does.
        let face = libm::atan2f(-to.x, to.y);
        assert!((face + FACE).abs() < 1e-2, "{face}");
        for now in [2.0, -1.0, 0.3] {
            let got = h.heading(now, 0.025).unwrap();
            assert!(wrap_angle(got + FACE).abs() < 1e-3);
        }
        // The thing moves in the window: nothing else does.
        for k in 0..40 {
            let moved = Seen {
                thing: Some((Thing::Jim, JIM_AT - Vec3::new(0.0, 0.0, 0.2))),
                ..quick(6000)
            };
            h.step(&moved, 7_000_000 + k * DT);
        }
        assert!((h.eye().unwrap() - eye).length() < 1e-6);
    }

    #[test]
    fn the_heading_stays_until_the_character_is_in_the_car() {
        let mut h = Hold::NEW;
        let out = run(&mut h, 9000, |t| jim(t, 0));
        let last = out.last().unwrap();
        assert!(
            last.0 == 8600 && last.1.contains("the door opens"),
            "{out:?}"
        );
        assert!(h.eye().is_none() && h.heading(1.0, 0.025).is_some() && !h.copied());
        run(&mut h, 11_000, |t| jim(t, 0));
        assert!(h.heading(1.0, 0.025).is_none() && !h.tries() && !h.waits());
    }

    #[test]
    fn from_the_right_door_it_is_the_other_way_round() {
        let right = Seen {
            car: (ROOT - Vec3::new(1.2, 0.0, 0.0), SEEN.car.1),
            near: whichcar::NONE,
            body: FRAC_PI_2,
            ..SEEN
        };
        let (l, r) = (guess(&SEEN) - ROOT, guess(&right) - ROOT);
        assert!((l.x + r.x).abs() < 1e-5 && (l.y - r.y).abs() < 1e-5 && l.x > 0.2 && l.y < 0.0);
        let (l, r) = (
            spot(What::Door, ROOT, &SEEN),
            spot(What::Door, ROOT, &right),
        );
        assert!((l.face + r.face).abs() < 1e-5 && l.eye.x < ROOT.x && r.eye.x > ROOT.x);
    }

    const PHONE_AT: Vec3 = Vec3::new(10.13, 19.78, 5.24);

    /// Run 53, 1017 s: the key copied from the button on.
    fn key(t: u64) -> Seen {
        Seen {
            entering: t >= 4700,
            key: (300..4800).contains(&t),
            thing: (800..4200).contains(&t).then_some((Thing::Phone, PHONE_AT)),
            really: t >= 4800,
            on: t < 6600,
            ..SEEN
        }
    }

    /// Run 53, 553 s: the handle first, with the phone still in the hand from before.
    fn handle_and_key(t: u64) -> Seen {
        Seen {
            entering: (100..3300).contains(&t) || t >= 9700,
            handle: (300..1000).contains(&t),
            key: (300..8800).contains(&t),
            thing: (t < 2100 || (3400..8800).contains(&t)).then_some((Thing::Phone, PHONE_AT)),
            really: t >= 9800,
            on: t < 10_400,
            ..SEEN
        }
    }

    #[test]
    fn with_the_phone_in_the_players_hand_the_eyes_stand_before_the_door() {
        // The phone goes about with the hand, far and fast.
        let by_hand = |t: u64| Seen {
            by_hand: (1100..4800).contains(&t),
            thing: (800..4200).contains(&t).then(|| {
                let a = t as f32 * 0.01;
                let by = Vec3::new(0.0, libm::cosf(a) * 0.2, libm::sinf(a) * 0.2);
                (Thing::Phone, PHONE_AT + by)
            }),
            ..key(t)
        };
        let mut h = Hold::NEW;
        let out = run(&mut h, 1500, by_hand);
        assert!(out.last().unwrap().1.contains("key_by_hand"), "{out:?}");
        let eye = h.eye().unwrap();
        let at = eye - SEEN.car.0;
        let car = SEEN.near[0].unwrap();
        assert!(
            (at.x - car.lo.x + OUT_M).abs() < 1e-4 && at.y.abs() < 1e-4,
            "{at:?}"
        );
        // (As one who crouches: this car's top is 1.88 m over the ground.)
        assert!(
            (eye.z - ROOT.z + GROUND_M - 1.88 * PANEL).abs() < 1e-3,
            "{eye:?}"
        );
        // (It is not hidden for it, and the view goes to face the door squarely.)
        let faces = h.hand_faces().unwrap();
        assert!(!h.shows() && wrap_angle(faces - SEEN.body).abs() < 1e-4);
        for end in [2000, 3000, 4700] {
            let mut h = Hold::NEW;
            run(&mut h, end, by_hand);
            assert!(
                (h.eye().unwrap() - eye).length() < 1e-6 && h.copies(),
                "{end}"
            );
        }
        // The door opens: on into the car from there, the key copied.
        let mut h = Hold::NEW;
        let out = run(&mut h, 5000, by_hand);
        assert!(out.last().unwrap().1.contains("the door opens"), "{out:?}");
        assert!(h.copied() && h.eye().is_none() && h.hand_faces().is_none());
        // The hand is lost half way: before the phone, as without it.
        let lost = |t: u64| Seen {
            by_hand: (1100..2000).contains(&t),
            ..key(t)
        };
        let mut h = Hold::NEW;
        run(&mut h, 3000, lost);
        assert!(h.shows() && h.hand_faces().is_none());
    }

    /// (x, y): where the character stands in the axes of a car that faces `turn` (rad), which way it faces there.
    fn beside(x: f32, y: f32, turn: f32, off: f32) -> Seen {
        let at = Vec3::new(-30.0, 12.0, 4.0);
        let (ahead, right) = (way(turn), way(turn - FRAC_PI_2));
        let b = [right, ahead, Vec3::new(0.0, 0.0, 1.0)];
        let root = at + right * x + ahead * y + Vec3::new(0.0, 0.0, 0.34);
        let car = whichcar::Car {
            b,
            ..park::parked(1, at)
        };
        Seen {
            by_hand: true,
            root,
            body: wrap_angle(turn + libm::copysignf(FRAC_PI_2, x) + off),
            eyes: root + Vec3::new(0.0, 0.0, 0.62),
            car: (at, b),
            near: [Some(car), None, None, None, None, None],
            ..SEEN
        }
    }

    /// The eyes' place in the car's axes, and the view's heading from the car's.
    fn from_car(s: &Seen, to: &Spot) -> (Vec3, f32) {
        let v = car::to_frame(s.car.1, to.eye - s.car.0);
        (v, wrap_angle(to.face - car::heading(s.car.1)))
    }

    #[test]
    fn the_eyes_stand_at_the_same_place_wherever_the_game_has_the_character() {
        // Run 63: the character's places at its four keys, and how far from square it stood.
        let places = [
            (1.33, -0.30, 4.0),
            (1.71, 0.27, 6.0),
            (1.45, -0.13, 9.0),
            (1.41, -0.42, 7.0),
        ];
        for turn in [0.0, 2.5, -1.2] {
            for side in [-1.0f32, 1.0] {
                for (x, y, off) in places {
                    let s = beside(side * x, y, turn, -side * f32::to_radians(off));
                    let (v, face) = from_car(&s, &by_car(&s).unwrap());
                    let half = s.near[0].unwrap().hi.x;
                    assert!((v.x - side * (half + OUT_M)).abs() < 1e-4, "{v:?}");
                    assert!(v.y.abs() < 1e-4 && (v.z - 0.34 - STANDING_M).abs() < 1e-4);
                    // (Crouched 0.92 m over the ground, which is 0.64 m under the car's place.)
                    let low = by_car(&s).unwrap().low().z - s.car.0.z;
                    assert!((low + 0.64 - 1.54 * PANEL).abs() < 1e-3, "{low}");
                    assert!((face - side * FRAC_PI_2).abs() < 1e-4, "{face}");
                    // The stick's circle: on the door's outside, straight before the eyes, the same at both sides.
                    let d = by_car(&s).unwrap().dial(Vec3::new(0.0, 0.0, 0.0));
                    let m = car::to_frame(s.car.1, d.middle - s.car.0);
                    assert!(
                        (m.x - side * half).abs() < 1e-3 && m.y.abs() < 1e-3,
                        "{m:?}"
                    );
                    assert!((m.z - low + DIAL_DOWN_M).abs() < 1e-3, "{m:?}");
                    assert!(wrap_angle(door_heading(&s) - s.body).abs() < 0.2);
                }
            }
        }
        // Level with the seat's eyes, if they are known.
        let s = Seen {
            seat: Some(0.21),
            ..beside(-1.5, 0.1, 0.7, 0.0)
        };
        assert!((from_car(&s, &by_car(&s).unwrap()).0.y - 0.21).abs() < 1e-4);
        // (Not by another car's seat.)
        let other = Seen { veh: 9, ..s };
        assert!(from_car(&other, &by_car(&other).unwrap()).0.y.abs() < 1e-4);
        // The character turned away from it as it still goes there: the car that is tried.
        let s = beside(-1.6, 0.3, 0.7, 1.5);
        assert!(whichcar::faced(&s.near, s.root, s.body).is_none() && by_car(&s).is_some());
    }

    #[test]
    fn the_eyes_crouch_before_the_panel_and_stand_up_before_the_door_opens() {
        // Run 64's two cars, the van before them, one higher still and one very low: the top and the
        // character's place in the car's axes, and the eyes over the ground.
        for (top, root, high) in [
            (0.98, 0.41, 0.93),
            (0.99, 0.45, 0.91),
            (1.54, 0.12, 1.20),
            (2.60, 0.30, 1.20),
            (0.62, 0.55, 0.80),
        ] {
            let mut s = beside(-1.36, -0.2, 0.0, 0.0);
            s.near[0].as_mut().unwrap().hi.z = top;
            s.root.z = s.car.0.z + root;
            s.eyes.z = s.root.z + 0.62;
            let to = by_car(&s).unwrap();
            let over = to.low().z - (s.root.z - GROUND_M);
            assert!((over - high).abs() < 0.01, "{top}: {over}");
            // (The hand is some 0.4 m under the eyes: well over the ground.)
            assert!(over - 0.45 > 0.3 && to.down > 0.3 && to.down < 0.9);
        }
        // The key copied (the game gets in, the phone still held up), the door shut for a second more: up, straight
        // over the same place.
        let by_hand = |t: u64| Seen {
            by_hand: (1100..4000).contains(&t),
            entering: t >= 4000,
            key: (300..4800).contains(&t),
            really: t >= 5000,
            ..key(t)
        };
        let eye = |ms: u64| {
            let mut h = Hold::NEW;
            run(&mut h, ms, by_hand);
            h.eye().unwrap()
        };
        let (low, high) = (eye(3900), eye(4300));
        assert!((eye(4050) - low).length() < 1e-6);
        assert!((high.z - ROOT.z - STANDING_M).abs() < 1e-4 && flat(high - low) < 1e-6);
        // A slim jim's place, and the phone's in the game's own arm, are as ever.
        assert!(spot(What::Thing(Thing::Jim), JIM_AT, &SEEN).down == 0.0);
        assert!(spot(What::Thing(Thing::Phone), PHONE_AT, &SEEN).down == 0.0);
    }

    #[test]
    fn a_door_that_is_not_known_has_the_eyes_by_the_character() {
        let none = |s: Seen| {
            assert!(by_car(&s).is_none());
            let to = stand(&s);
            let up = Vec3::new(0.0, 0.0, STANDING_M);
            assert!((to.eye - s.root - way(s.body) * STAND_M - up).length() < 1e-4);
        };
        // The rear door; no box; before the bonnet; a motorbike's box.
        none(beside(-1.4, -1.1, 0.4, 0.0));
        none(Seen {
            near: whichcar::NONE,
            ..beside(-1.4, 0.0, 0.4, 0.0)
        });
        none(beside(-0.3, 2.8, 0.4, 0.0));
        let mut bike = beside(-0.7, 0.0, 0.4, 0.0);
        let c = bike.near[0].as_mut().unwrap();
        (c.lo.x, c.hi.x) = (-0.35, 0.35);
        none(bike);
        // Another car right beside it, where the eyes would stand.
        let mut s = beside(-1.3, 0.0, 0.0, 0.0);
        let mut by = s.near[0].unwrap();
        by.veh.0 = 2;
        by.at = by.at - Vec3::new(2.1, 0.0, 0.0);
        s.near[1] = Some(by);
        none(s);
        assert!(
            door_heading(&Seen {
                near: whichcar::NONE,
                ..s
            }) == s.body
        );
    }

    #[test]
    fn a_key_that_is_copied_is_one_try_from_the_button_to_the_seat() {
        for (seen, begins, opens, waits) in [
            (key as fn(u64) -> Seen, 1500, 4800, 1000),
            (handle_and_key as fn(u64) -> Seen, 3800, 9800, 100),
        ] {
            let mut h = Hold::NEW;
            let out = run(&mut h, opens + 300, seen);
            assert_eq!(out.len(), 3, "{out:?}");
            assert!((begins..begins + 200).contains(&out[1].0), "{out:?}");
            assert!(out[1].1.contains("before the phone that copies"), "{out:?}");
            assert!(out[2].0 == opens && out[2].1.contains("the door opens"));
            assert!(h.copied() && h.eye().is_none());
            // It is waited for all the time, whether the game's own task runs or not.
            let mut h = Hold::NEW;
            for k in 0..opens * 1000 / DT {
                let t = k * DT / 1000;
                let s = Seen {
                    press: k == 0,
                    ..seen(t)
                };
                h.step(&s, 1_000_000 + k * DT);
                assert!(t < waits || h.waits(), "{t}");
            }
        }
    }

    /// Run 54, the same car twice, left door, places in the car's axes as the log has them. `first`: the
    /// one from 898.6 s on (the character stands 1.3 s, goes to the door until 2.6 s, the slim jim in its
    /// place at 2.8 s, given up at 19.9 s); else the one from 922.9 s on (unlocked at 5.2 s, the slim jim
    /// gone at 5.8 s, the character moved about the door, which opens at 6.4 s).
    fn pmp(t: u64, first: bool) -> Seen {
        let at = SEEN.car.0;
        let part = |from: u64, to: u64| (t.clamp(from, to) - from) as f32 / (to - from) as f32;
        let (root, thing, really, on) = if first {
            let x = part(1700, 2600);
            (
                Vec3::new(-1.33 + 0.21 * x, -0.53 + 0.30 * x, 0.16),
                (1900..17_700).contains(&t).then(|| {
                    let y = part(2000, 2400);
                    Vec3::new(-0.84, -0.46 + 0.30 * y, 0.75)
                }),
                false,
                t < 19_900,
            )
        } else {
            let x = part(5300, 6000);
            (
                Vec3::new(-1.12 - 0.30 * x, -0.23 - 0.35 * x, 0.16),
                (500..5800)
                    .contains(&t)
                    .then(|| Vec3::new(-0.89, -0.51 + 0.30 * part(600, 1100), 0.76)),
                t >= 6400,
                t < 8200,
            )
        };
        Seen {
            entering: (100..if first { 18_900 } else { 8200 }).contains(&t),
            root: at + root,
            eyes: at + root + Vec3::new(0.14, -0.03, 0.61),
            thing: thing.map(|p| (Thing::Jim, at + p)),
            really,
            on,
            ..SEEN
        }
    }

    #[test]
    fn the_game_moves_the_character_about_the_door_and_the_eyes_stay() {
        let mut h = Hold::NEW;
        let out = run(&mut h, 6500, |t| pmp(t, false));
        assert_eq!(out.len(), 3, "{out:?}");
        assert!((1300..1600).contains(&out[1].0), "{out:?}");
        assert!(out[2].0 == 6400 && out[2].1.contains("the door opens"));
        // One movement in the other too, until it is given up.
        let mut h = Hold::NEW;
        let out = run(&mut h, 18_000, |t| pmp(t, true));
        assert_eq!(out.len(), 2, "{out:?}");
        assert!((2600..3000).contains(&out[1].0), "{out:?}");
        // As high as it was liked, and further back; outside the car, where the character stands.
        let s = pmp(18_000, true);
        let eye = h.eye().unwrap();
        let to = s.car.0 + Vec3::new(-0.84, -0.16, 0.75) - eye;
        assert!((flat(to) - BACK_M).abs() < 1e-3 && (-0.10..-0.05).contains(&to.z));
        let head = flat(eye - (s.root + Vec3::new(0.24, 0.0, 0.0)));
        assert!(eye.x < s.root.x + 0.1 && eye.x > s.root.x - 0.2 && head > 0.25);
        let mut h = Hold::NEW;
        let out = run(&mut h, 21_000, |t| pmp(t, true));
        // (The slim jim was gone at 17.7 s.)
        assert!(
            out.len() == 3 && out[2].0 == 19_700 && out[2].1.contains("nothing came of it"),
            "{out:?}"
        );
    }

    /// Run 58, in a car park: the slim jim at 3.3 s in the hand of a character at `at`, in the axes of
    /// the car that is at 0.
    fn parked(t: u64, (root, body): (Vec3, f32), eyes: Vec3, jim: Vec3) -> Seen {
        Seen {
            entering: t >= 100,
            thing: (2500..5000).contains(&t).then_some((Thing::Jim, jim)),
            root,
            body,
            eyes,
            car: (park::ZERO, SEEN.car.1),
            near: park::PARK,
            ..SEEN
        }
    }

    #[test]
    fn the_eyes_stay_on_the_characters_side_whichever_car_it_is() {
        // 560.4 s, "camera seemed good this time": 0.32 m before it, 0.06 m over it, facing -116 degrees.
        let (eyes, jim) = (Vec3::new(-1.08, 0.52, 0.73), Vec3::new(-0.90, 0.49, 0.81));
        let good = |t| parked(t, park::AT_FIRST, eyes, jim);
        let mut h = Hold::NEW;
        let out = run(&mut h, 4900, good);
        assert!(out.len() == 2 && out[1].1.contains("0.32 m before it and 0.06 m over it"));
        let to = jim - h.eye().unwrap();
        let face = libm::atan2f(-to.x, to.y);
        assert!((face + FACE).abs() < 0.05, "{face}");
        assert!((h.eye().unwrap() - eyes).length() < 0.25);
        // 370.4 s, at the car on the other side: the eyes went to (-3.44, 0.20), which is inside that one.
        let (eyes, jim) = (Vec3::new(-2.97, 0.08, 0.79), Vec3::new(-3.15, 0.06, 0.56));
        let bad = |t| parked(t, park::AT_OTHER, eyes, jim);
        let mut h = Hold::NEW;
        let out = run(&mut h, 4900, bad);
        assert!(
            out.len() == 2 && out[1].1.contains("before the slim jim"),
            "{out:?}"
        );
        let eye = h.eye().unwrap();
        let to = jim - eye;
        assert!(eye.x > jim.x + 0.25 && (flat(to) - BACK_M).abs() < 1e-3);
        assert!((eye - eyes).length() < 0.3);
        assert!(!park::PARK
            .iter()
            .flatten()
            .any(|c| whichcar::covers(c, eye)));
        let face = libm::atan2f(-to.x, to.y);
        assert!(wrap_angle(face - park::AT_OTHER.1).abs() < 0.5, "{face}");
        // The place of run 58 is refused, whatever it was made from.
        let was = Spot {
            eye: Vec3::new(-3.44, 0.20, 0.76),
            face: -2.02,
            what: What::Thing(Thing::Jim),
            at: jim,
            down: 0.0,
        };
        assert!(wrong(&was, &bad(3000)).is_some());
        // The small game over and no door opened: 2 s later the view goes back.
        let mut h = Hold::NEW;
        let out = run(&mut h, 9000, bad);
        let last = out.last().unwrap();
        assert!(
            (6900..7100).contains(&last.0) && last.1.contains("nothing came"),
            "{out:?}"
        );
    }

    #[test]
    fn a_place_that_cannot_be_right_moves_nothing() {
        let (eyes, jim) = (Vec3::new(-2.97, 0.08, 0.79), Vec3::new(-3.15, 0.06, 0.56));
        let seen = |t| parked(t, park::AT_OTHER, eyes, jim);
        let cases: [(&str, fn(&mut Seen)); 5] = [
            // The car it is at is not known: only the one next to it.
            ("before no vehicle", |s| s.near[1] = None),
            // It has its back to the slim jim; the slim jim is beside it; a car where the eyes would go.
            ("between", |s| {
                s.thing = s.thing.map(|(t, p)| (t, p + Vec3::new(0.6, 0.0, 0.0)));
            }),
            ("between", |s| {
                s.thing = s.thing.map(|(t, p)| (t, p + Vec3::new(0.0, 0.8, 0.0)));
            }),
            ("outside of every vehicle", |s| {
                s.near[2] = Some(park::parked(3, Vec3::new(-2.2, 2.0, 0.0)));
            }),
            ("too far", |s| s.eyes = s.eyes + Vec3::new(0.0, 0.0, 1.2)),
        ];
        for (why, change) in cases {
            let mut h = Hold::NEW;
            let out = run(&mut h, 6000, |t| {
                let mut s = seen(t);
                change(&mut s);
                s
            });
            assert!(
                out.len() == 2 && out[1].1.contains("stays as it is") && out[1].1.contains(why),
                "{why}: {out:?}"
            );
            assert!(h.eye().is_none() && h.heading(0.3, 0.025).is_none());
        }
    }

    #[test]
    fn while_the_game_gets_in_only_a_long_push_of_the_stick_ends_it() {
        let hold = || {
            let mut h = Hold::NEW;
            run(&mut h, 3000, |t| pmp(t, false));
            assert!(h.shows());
            h
        };
        let step = |h: &mut Hold, ms: u64, stick: f32, aims: bool| {
            let s = Seen {
                stick,
                aims,
                ..pmp(ms, false)
            };
            h.step(&s, 1_000_000 + ms * 1000);
        };
        // Touched, pushed for a moment, or the phone: nothing.
        let mut h = hold();
        for ms in (3000..5000).step_by(25) {
            let stick = if ms % 600 < 400 { 1.0 } else { 0.4 };
            step(&mut h, ms, stick, true);
            assert!(h.shows() && h.waits(), "{ms}");
        }
        // Pushed and kept so: over, and not begun anew with the same thing.
        let mut h = hold();
        for ms in (3000..3900).step_by(25) {
            step(&mut h, ms, 0.9, false);
            assert!(h.shows() == (ms < 3700), "{ms}");
        }
        assert!(h.line().unwrap().contains("the left stick"));
        for ms in (3900..5000).step_by(25) {
            step(&mut h, ms, 0.0, false);
            assert!(h.eye().is_none(), "{ms}");
        }
    }

    #[test]
    fn over_before_the_slim_jim_was_there_it_begins_anew() {
        // Before the window, the stick pushed, and then the thing comes.
        let seen = |t: u64| Seen {
            stick: if (5200..6100).contains(&t) { 1.0 } else { 0.0 },
            ..jim(t, 4300)
        };
        let mut h = Hold::NEW;
        let out = run(&mut h, 7500, seen);
        let words = ["the window", "the left stick", "in its place", "0.32 m"];
        assert_eq!(out.len(), words.len(), "{out:?}");
        for (l, w) in out.iter().zip(words) {
            assert!(l.1.contains(w), "{w}: {out:?}");
        }
        assert!(h.shows());
    }

    #[test]
    fn the_heading_is_there_before_the_eyes_have_settled() {
        // The player looks 65 degrees to the left of it, as in run 54.
        let mut h = Hold::NEW;
        run(&mut h, 1300, |t| pmp(t, false));
        let mut h = Hold { heading: None, ..h };
        h.spot = Some(spot(What::Thing(Thing::Jim), JIM_AT, &pmp(1300, false)));
        let from = -FACE + 65.0_f32.to_radians();
        let mut took = 0;
        for k in 1..100 {
            let got = h.heading(from, 0.025).unwrap();
            if wrap_angle(got + FACE).abs() > 2.0_f32.to_radians() {
                took = k * 25;
            }
        }
        assert!((700..1000).contains(&took), "{took} ms");
    }

    #[test]
    fn the_phone_is_looked_at_from_beside_the_character() {
        // Run 54, 149.6 s: 0.22 m ahead of the character, 0.25 m to its right, 0.06 m under its place.
        let at = ROOT + Vec3::new(0.22, -0.25, -0.06);
        let to = spot(What::Thing(Thing::Phone), at, &SEEN);
        let v = at - to.eye;
        assert!((v.x - PHONE_BACK_M).abs() < 1e-3 && v.y.abs() < 1e-3);
        assert!((v.z + PHONE_OVER_M[1]).abs() < 1e-3 && flat(to.eye - ROOT) > 0.28);
    }

    #[test]
    fn the_stick_or_the_viewfinder_ends_it_for_this_try() {
        for s in [
            Seen {
                stick: 0.9,
                ..key(3000)
            },
            Seen {
                aims: true,
                ..key(3000)
            },
        ] {
            let mut h = Hold::NEW;
            run(&mut h, 3000, key);
            assert!(h.eye().is_some());
            h.step(&s, 4_000_000);
            assert!(h.eye().is_none() && !h.waits() && h.heading(1.0, 0.025).is_none());
            h.step(&key(3100), 4_100_000);
            assert!(h.eye().is_none());
        }
    }

    /// Run 53, 514.8 and 1011.5 s: a car that stays locked, and nothing done about it.
    #[test]
    fn a_car_that_stays_locked_moves_nothing() {
        for ends in [2100, 4100] {
            let seen = |t: u64| Seen {
                entering: (100..ends).contains(&t),
                handle: (300..900).contains(&t),
                on: t < ends + 650,
                ..SEEN
            };
            let mut h = Hold::NEW;
            assert!(run(&mut h, ends + 500, seen).is_empty());
            // (A little longer than the game's task: a key may be copied now.)
            assert!(h.waits() && !h.copied());
            h.step(&seen(ends + 600), 1_000_000 + (ends + 600) * 1000);
            assert!(!h.waits() && h.eye().is_none());
        }
        // Nor a car that is open, or with the setting off: but where the thing is, is told.
        let open = |t| Seen {
            shut: false,
            ..jim(t, 0)
        };
        let mut h = Hold::NEW;
        assert!(run(&mut h, 9000, open).is_empty());
        let off = |t| Seen {
            set: false,
            ..jim(t, 0)
        };
        let mut h = Hold::NEW;
        let out = run(&mut h, 9000, off);
        assert!(
            out.len() == 1 && out[0].1.contains("in the car's axes"),
            "{out:?}"
        );
    }

    #[test]
    fn the_setting_is_read() {
        assert_eq!(parse(" On "), Some(BARE));
        assert_eq!((parse("arms"), parse("false")), (Some(ARMS), Some(OFF)));
        assert_eq!(parse("?"), None);
        for v in [OFF, BARE, ARMS] {
            assert_eq!(parse(word(v)), Some(v));
        }
    }
}
