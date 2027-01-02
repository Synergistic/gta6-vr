//! WAiNK, the phone's app that scans a car, aimed with the phone in the hand (`phone_aim`).
//!
//! The app does not pick its car itself: its script asks the command
//! `_GET_PLAYER_CURRENT_FOCUS_ENTITY` ([`FOCUS_RVA`]), and the game answers with the vehicle that
//! the view looks at. In VR the view is the head's, so the car was picked by looking at it. Here,
//! only while the app's viewfinder is open ([`SCANNER`]), on foot and with the hands playing
//! (control.rs), the phone follows the controller, a line goes out of its back, and the command's
//! answer is the vehicle that the line meets, or none. Nothing of the game's view is touched, and
//! whatever is not as expected leaves the game's own answer.
//!
//! The line is the game's own probe, and it has met no vehicle farther away than about 16 m (walking
//! back from a parked bus: 15.9, 16.0 and 16.1 m, then lost; no log has one beyond that). Most likely
//! the game gives vehicles nothing to hit out there; that is a guess. So farther out the line is held
//! against the vehicles' own boxes, and the probe only tells whether a wall is before them
//! (`phone_aim_far`). Whether the app scans a car from that far is not known either: the log says
//! which of the two ways found it, and how far it is.
//!
//! What the player sees of it is in the world: a faint beam out of the phone's back and a mark where
//! it ends, green on a vehicle (guide.rs sends their places, the host's marks.rs draws them, as deep
//! as the thing they are on). Run 48: the first one was a dot in the game's interface, and the
//! interface is on a panel before the eyes, smaller than the view: the dot was neither at the thing's
//! distance nor in its direction. It is still used with a host that does not know the marks. The app's
//! own aimer is on that panel too; the host leaves the middle of it out meanwhile.
//!
//! The mark is a thing out there (`phone_aim_world`): of one size, so that it is smaller the farther it
//! is, lying on what the probe met. Before, it grew with the distance, looked the same everywhere and
//! seemed to hang at one distance from the player. A ring is on a vehicle, green once RB scans it and
//! amber before (phoneready.rs), a small dot on anything else, and nothing at all where the line meets
//! nothing within the reach.
//!
//! The command, and that the app takes the vehicle it is told: WainkScanner (MIT), which answers
//! it for cars scanned from a car, and WAiNK IT 2.0 (GPL-3.0); see THIRD_PARTY.md. The command's
//! arguments were read in the game's code. The app's script itself was not read (it is only in the
//! game's archives), so whether it asks the view for more than this is not known: the log's
//! `vr phone aim:` lines are for that.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper::query::Hits;
use viper::{EntityKind, Game, ScriptHandle, Vec3};
use viper_rt::engine::{self, plausible, Pool};
use viper_rt::script;

use crate::grab::{self, Cell};
use crate::pedask::Ask;
use crate::pose::Seq;
use crate::relay::{Moved, Relay};
use crate::whichcar::{self, Car, Veh};
use crate::{car, control, phone, phoneblack, phonehooks, phoneready};

/// `_GET_PLAYER_CURRENT_FOCUS_ENTITY(int player, Handle* out) -> bool`, its handler (command id
/// 0xC60B3730990C83E4; build 1.0.2.1, found through the command's id in the game's table).
const FOCUS_RVA: u32 = 0x0450_0AF0;
/// push rsi; push rdi; sub rsp, 0x28; cmp dword [rcx+0x10], 0; mov rsi, rcx; js +0x35
const FOCUS_CODE: [u8; 15] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35,
];
static FOCUS: Relay = Relay::new(
    FOCUS_RVA,
    &FOCUS_CODE,
    Moved::ShortJsLast,
    u64::from_le_bytes(*b"VRWAINK\0"),
);
/// In a command's call: where its arguments are, where its result goes, and how many arguments
/// (viper-rt's `command::Ctx`).
const CALL_ARGS: usize = 0;
const CALL_RESULT: usize = 8;
const CALL_COUNT: usize = 0x10;

/// `GET_PED_CONFIG_FLAG(Handle ped, int)` with 794: the app's viewfinder is open (WainkScanner; the
/// handler by its id 0x376D4AEC811ACEE7, build 1.0.2.1; push rsi, rdi; sub rsp, 0x38;
/// cmp dword [rcx+0x10], 0; mov rsi, rcx).
static SCANNER: Ask = Ask::new(
    "the command for the phone's scanner",
    0x04BC_C150,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    Some(794),
);

/// How far the line goes (m). How far the game's own goes is not known: the log tells how far the
/// vehicles it picks are.
const REACH_M: f32 = 50.0;
/// The line starts this far from the hand, past the phone.
const SKIP_M: f32 = 0.3;
/// A vehicle this far (degrees) beside the line counts as on it, if the line itself is on none.
const BESIDE_DEG: f32 = 3.0;
/// How many lines look for one there, round the phone's.
const BESIDE: usize = 6;
/// Vehicles whose middle is farther away than this are looked for by their boxes too (m), up to where
/// the line enters them at [`BOX_REACH_M`]. Nearer, the probe tells the truth and a box does not: the
/// air over a bonnet is in the box, and the line may go through it to the car behind.
const BOX_FROM_M: f32 = 12.0;
const BOX_REACH_M: f32 = 35.0;
/// Those whose middle is within this are listed (m: the longest box's half is 12.5), this often.
const LIST_M: f32 = BOX_REACH_M + 13.0;
const LIST_US: u64 = 250_000;
/// What the probe meets this much before a box hides it (m): a wall; and the ground, which a flat line
/// meets well before the wheels where the road is a little higher than where the car stands.
const WALL_M: f32 = 0.5;
const GROUND_M: f32 = 3.0;
/// It is ground when it looks up this much (its normal's z).
const GROUND_UP: f32 = 0.7;
/// The line turns in full with a hand that turned this much since the last time (degrees), and by a
/// part with less, down to [`STILL_PART`]: what trembles is held back, what aims is not.
const STEADY_DEG: f32 = 1.5;
const STILL_PART: f32 = 0.25;
/// The beam starts this far from the hand (m), past the phone, and is this wide (m).
const BEAM_FROM_M: f32 = 0.12;
const BEAM_WIDE_M: f32 = 0.012;
/// The mark's radius (m): the ring on a vehicle, the dot on anything else. Far away they are a little
/// larger, by this for each metre: enough to be seen, and too little to hide that they are far.
const RING_M: f32 = 0.15;
const DOT_M: f32 = 0.04;
const SEEN_PART: f32 = 0.002;
/// It is this much before what was hit (m).
const BEFORE_M: f32 = 0.05;
/// Without `phone_aim_world` it is as large to the eye at any distance (its radius for each metre; the
/// dot half of it), within these (m).
const MARK_PART: f32 = 0.011;
const MARK_M: [f32; 2] = [0.02, 0.45];
/// The line's end with nothing there: the host draws no mark so small, and lets the beam fade out.
const NO_MARK_M: f32 = 0.006;
/// Without the boxes the line finds no vehicle farther away than this (m, measured).
const PROBE_REACH_M: f32 = 16.0;
/// The mark follows a distance that changes by less than this part in about this time (us); any other
/// change is there at once: from a car to the street behind it nothing glides.
const EASE_PART: f32 = 0.15;
const EASE_US: f32 = 40_000.0;
/// Off a vehicle for less than this, the line is still on it: a hand trembles.
const HOLD_US: u64 = 250_000;
/// A line older than this is none.
const FRESH_US: u64 = 250_000;
/// What the line was on is known for this long: a vehicle held for [`HOLD_US`] and not yet looked
/// for anew is still it.
const MET_US: u64 = HOLD_US + FRESH_US;

/// The setting `phone_aim`.
static ON: AtomicBool = AtomicBool::new(true);
/// The setting `phone_aim_far`: by the boxes too.
static FAR_ON: AtomicBool = AtomicBool::new(true);
/// The setting `phone_aim_world`: the mark has one size and lies on what is hit.
static WORLD: AtomicBool = AtomicBool::new(true);
/// The phone's line: when, from where, which way (world).
static LINE: Seq<Line> = Seq::new(Line::NONE);
/// What it is on.
static MET: Seq<Met> = Seq::new(Met::NONE);
/// How far the line goes, and how it is on a vehicle.
static END: Seq<End> = Seq::new(End {
    time_us: 0,
    far: 0.0,
    how: OFF,
    mark: 0.0,
    face: [0.0; 3],
    ready: 0,
});
/// For the log: the longest that looking along the line took (us).
static LOOK_US: AtomicU32 = AtomicU32::new(0);
/// What the game answered last with the viewfinder open.
static GAME: Seq<Met> = Seq::new(Met::NONE);
/// The detour was tried.
static TRIED: AtomicBool = AtomicBool::new(false);
/// For the log: how often the command was asked and answered here, by which script last, and a
/// number of arguments that was not two.
static ASKED: AtomicU32 = AtomicU32::new(0);
static ANSWERED: AtomicU32 = AtomicU32::new(0);
static SCRIPT: AtomicU32 = AtomicU32::new(0);
static ODD_COUNT: AtomicU32 = AtomicU32::new(0);
/// The phone is out (the log's count of asks with the viewfinder closed).
static OUT_US: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
struct Line {
    time_us: u64,
    start: [f32; 3],
    dir: [f32; 3],
}

impl Line {
    const NONE: Line = Line {
        time_us: 0,
        start: [0.0; 3],
        dir: [0.0; 3],
    };
}

/// A vehicle by its script handle (zeros: none), and when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Met {
    time_us: u64,
    vehicle: [u64; 2],
}

impl Met {
    const NONE: Met = Met {
        time_us: 0,
        vehicle: [0; 2],
    };
}

/// The line's end, for the mark there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    time_us: u64,
    far: f32,
    how: u32,
    /// Where the mark is along the line, and the way the surface there looks (zeros: not known).
    mark: f32,
    face: [f32; 3],
    /// 1: RB scans the vehicle now (phoneready.rs).
    ready: u32,
}

/// On no vehicle; on one; one is beside the line; on one a moment ago. The last two: as the second and
/// the third, by the vehicle's box. And on nothing within the reach.
const OFF: u32 = 0;
const ON_IT: u32 = 1;
const BESIDE_IT: u32 = 2;
const HELD: u32 = 3;
const IN_BOX: u32 = 4;
const BESIDE_BOX: u32 = 5;
const NOTHING: u32 = 6;

fn on_vehicle(how: u32) -> bool {
    !matches!(how, OFF | NOTHING)
}

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// The setting itself (the VR menu's row).
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set_far(on: bool) {
    FAR_ON.store(on, Ordering::Relaxed);
}

pub fn far_on() -> bool {
    FAR_ON.load(Ordering::Relaxed)
}

pub fn set_world(on: bool) {
    WORLD.store(on, Ordering::Relaxed);
}

pub fn world() -> bool {
    WORLD.load(Ordering::Relaxed)
}

/// Whether the phone aims now: the viewfinder is open, and the hands play. `on_foot`: the app does
/// not open in a vehicle, and nothing here acts in one.
///
/// # Safety
/// Inside the hook; `ped` is the player's live ped.
pub unsafe fn aims(ped: usize, on_foot: bool, now_us: u64) -> bool {
    if !on_foot || !control::gesture(ON.load(Ordering::Relaxed)) {
        return false;
    }
    SCANNER.look(ped, now_us);
    if phone::out(now_us) {
        OUT_US.store(now_us, Ordering::Relaxed);
    }
    SCANNER.yes(now_us) && !SCANNER.just_no()
}

/// Where the phone points, from where the hand points now (`dir`) and where it pointed: small moves
/// are followed by degrees, large ones at once.
pub fn steadied(now_us: u64, dir: Vec3) -> Vec3 {
    match line(now_us) {
        Some((_, was)) => steady(was, dir),
        None => dir,
    }
}

fn steady(was: Vec3, dir: Vec3) -> Vec3 {
    let l = dir.length();
    if !l.is_finite() || l < 1e-3 {
        return dir;
    }
    let dir = dir * (1.0 / l);
    let part = (off(was, dir) / STEADY_DEG).clamp(STILL_PART, 1.0);
    let v = was + (dir - was) * part;
    let l = v.length();
    if l.is_finite() && l > 1e-3 {
        v * (1.0 / l)
    } else {
        dir
    }
}

/// What is drawn of the line, its places from where the phone is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// Where the beam starts, and the line's end with its mark's radius (m).
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
    /// On a vehicle, and RB scans it now.
    pub on: bool,
    pub ready: bool,
    /// The way the surface looks that the mark lies on; else it faces the player.
    pub face: Option<Vec3>,
}

/// `None` until the line was followed. The distance is the last one found, the direction is now's: the
/// mark stays on the beam however the hand moves.
pub fn shown(now_us: u64, dir: Vec3) -> Option<Shown> {
    END.read()
        .filter(|e| fresh(e.time_us, now_us))
        .map(|e| drawn(&e, dir, world()))
}

fn drawn(e: &End, dir: Vec3, world: bool) -> Shown {
    let on = on_vehicle(e.how);
    let (at, radius) = if e.how == NOTHING {
        (e.mark, NO_MARK_M)
    } else if world {
        let size = if on { RING_M } else { DOT_M };
        let at = (e.mark - BEFORE_M).max(SKIP_M);
        // (As it is close by, and the least that is seen far away, without a step between.)
        (at, libm::hypotf(size, SEEN_PART * at))
    } else {
        let part = if on { MARK_PART } else { MARK_PART * 0.5 };
        (e.mark, (e.mark * part).clamp(MARK_M[0], MARK_M[1]))
    };
    let [x, y, z] = e.face;
    Shown {
        from: dir * BEAM_FROM_M.min(at * 0.5),
        to: dir * at,
        radius,
        on,
        ready: on && e.ready != 0,
        face: Some(Vec3::new(x, y, z)).filter(|f| world && e.how != NOTHING && *f != Vec3::ZERO),
    }
}

/// The line's end from what was found now and what it was: the mark goes after small changes quickly
/// and smoothly (a hand trembles, and the ground far away is met at a flat angle), and to another
/// thing at once.
fn ended(was: Option<End>, far: f32, how: u32, face: Option<Vec3>, now_us: u64) -> End {
    let face = face.filter(|f| (0.9..1.1).contains(&f.length()));
    let flat = |v: Vec3| [v.x, v.y, v.z];
    let (mut mark, mut lies) = (far, face.map_or([0.0; 3], flat));
    let same = was.filter(|w| {
        fresh(w.time_us, now_us)
            && on_vehicle(w.how) == on_vehicle(how)
            && (w.how == NOTHING) == (how == NOTHING)
            && (far - w.mark).abs() <= EASE_PART * far.min(w.mark)
    });
    if let Some(w) = same {
        let part = 1.0 - libm::expf(-(now_us.saturating_sub(w.time_us) as f32) / EASE_US);
        mark = w.mark + (far - w.mark) * part;
        let old = Vec3::new(w.face[0], w.face[1], w.face[2]);
        if let Some(f) = face.filter(|_| old != Vec3::ZERO) {
            let v = old + (f - old) * part;
            let l = v.length();
            if l > 0.1 {
                lies = flat(v * (1.0 / l));
            }
        }
    }
    End {
        time_us: now_us,
        far,
        how,
        mark,
        face: lies,
        ready: 0,
    }
}

/// Half the beam's width (m).
pub const BEAM_RADIUS_M: f32 = BEAM_WIDE_M * 0.5;

/// The phone is at `start` and its back looks along `dir` (world).
pub fn point(now_us: u64, start: Vec3, dir: Vec3) {
    let l = dir.length();
    if start.is_finite() && l.is_finite() && l > 1e-3 {
        let d = dir * (1.0 / l);
        LINE.write(Line {
            time_us: now_us,
            start: [start.x, start.y, start.z],
            dir: [d.x, d.y, d.z],
        });
    }
}

fn fresh(time_us: u64, now_us: u64) -> bool {
    time_us != 0 && now_us.saturating_sub(time_us) < FRESH_US
}

/// The phone's line, while it aims: where it starts and which way it goes.
pub fn line(now_us: u64) -> Option<(Vec3, Vec3)> {
    let l = LINE.read().filter(|l| fresh(l.time_us, now_us))?;
    let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
    Some((v(l.start), v(l.dir)))
}

/// What the line is on, from what it met now and what it was on: a vehicle left for a moment is
/// still it. The time of a vehicle is when the line last met it.
fn settle(was: Met, met: Option<[u64; 2]>, now_us: u64) -> Met {
    match met {
        Some(vehicle) => Met {
            time_us: now_us,
            vehicle,
        },
        None if was.vehicle != [0; 2] && now_us.saturating_sub(was.time_us) < HOLD_US => was,
        None => Met {
            time_us: now_us,
            vehicle: [0; 2],
        },
    }
}

/// What the command answers: `None` leaves the game's own answer (the phone does not aim, or it is
/// not known what it is on); `Some` is the vehicle's handle, zeros for none.
fn answer(line_us: u64, met: Option<Met>, now_us: u64) -> Option<[u64; 2]> {
    if !fresh(line_us, now_us) {
        return None;
    }
    known(met, now_us).map(|m| m.vehicle)
}

fn known(met: Option<Met>, now_us: u64) -> Option<Met> {
    met.filter(|m| m.time_us != 0 && now_us.saturating_sub(m.time_us) < MET_US)
}

// ---- The vehicles that the probe does not meet, by their boxes ----

/// A vehicle near, and its box in its own axes (the corners, m).
struct Row {
    veh: Veh,
    lo: Vec3,
    hi: Vec3,
}

/// The vehicles near, as listed a moment ago.
struct List {
    us: u64,
    rows: Vec<Row>,
}

static LIST: Cell<List> = Cell::new(List {
    us: 0,
    rows: Vec::new(),
});

impl List {
    /// Home thread. Listing them takes memory (the pool's list; the rows keep theirs): a few times a
    /// second only.
    fn renew(&mut self, now_us: u64, start: Vec3) {
        if self.us != 0 && now_us.saturating_sub(self.us) < LIST_US {
            return;
        }
        self.us = now_us.max(1);
        self.rows.clear();
        for v in Pool::Vehicles.live() {
            let Some(slot) = Pool::Vehicles.slot_of(v).filter(|_| plausible(v)) else {
                continue;
            };
            // SAFETY: a live vehicle of the game's own pool, checked to read as an entity.
            let (at, model) = unsafe { (engine::position(v), engine::model_of(v)) };
            if (at - start).length() < LIST_M {
                let (lo, hi) = boxed(grab::model_box(model));
                self.rows.push(Row {
                    veh: (v, slot),
                    lo,
                    hi,
                });
            }
        }
    }

    /// Those that are still there and too far for the probe, where they are now.
    fn cars(&self, start: Vec3) -> impl Iterator<Item = Car> + '_ {
        self.rows.iter().filter_map(move |r| {
            let (v, slot) = r.veh;
            if Pool::Vehicles.slot_of(v) != Some(slot) {
                return None;
            }
            // SAFETY: still the live vehicle that was listed (its slot is the same).
            let (at, b) = unsafe { (engine::position(v), engine::basis(v)) };
            let c = Car {
                veh: r.veh,
                at,
                b,
                lo: r.lo,
                hi: r.hi,
            };
            by_box(&c, start).then_some(c)
        })
    }
}

/// A box that a vehicle can have, or else a car's.
fn boxed(b: Option<(Vec3, Vec3)>) -> (Vec3, Vec3) {
    // (whichcar.rs looks from above, and leaves the height unchecked.)
    whichcar::sane(
        b.filter(|(lo, hi)| (0.3..12.0).contains(&(hi.z - lo.z)) && lo.z < 0.5 && hi.z > 0.0),
    )
}

/// Whether the vehicle is one to hold the line against: too far for the probe, and its place and axes
/// read as such.
fn by_box(c: &Car, start: Vec3) -> bool {
    let far = (c.at - start).length();
    far.is_finite() && far >= BOX_FROM_M && c.b.iter().all(|a| (0.9..1.1).contains(&a.length()))
}

/// What the probe met that is no vehicle: how far along, and whether it is ground.
#[derive(Clone, Copy)]
struct Stop {
    far: f32,
    ground: bool,
}

/// Whether it hides what is `far` along the same line.
fn hides(stop: Option<Stop>, far: f32) -> bool {
    stop.is_some_and(|s| s.far + if s.ground { GROUND_M } else { WALL_M } < far)
}

/// How far along the line (`dir` of unit length) enters the vehicle's box, [`BOX_REACH_M`] at most.
fn enters(c: &Car, start: Vec3, dir: Vec3) -> Option<f32> {
    let (p, d) = (car::to_frame(c.b, start - c.at), car::to_frame(c.b, dir));
    let (mut from, mut to) = (0.0f32, BOX_REACH_M);
    for (p, d, lo, hi) in [
        (p.x, d.x, c.lo.x, c.hi.x),
        (p.y, d.y, c.lo.y, c.hi.y),
        (p.z, d.z, c.lo.z, c.hi.z),
    ] {
        if d.abs() < 1e-5 {
            if p < lo || p > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - p) / d, (hi - p) / d);
        (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
    }
    (from <= to).then_some(from)
}

/// The nearest vehicle whose box the line enters with nothing before it, and how far along.
fn on_line(
    cars: impl Iterator<Item = Car>,
    start: Vec3,
    dir: Vec3,
    stop: Option<Stop>,
) -> Option<(Veh, f32)> {
    let mut best: Option<(Veh, f32)> = None;
    for c in cars {
        if let Some(far) = enters(&c, start, dir) {
            if !hides(stop, far) && best.is_none_or(|b| far < b.1) {
                best = Some((c.veh, far));
            }
        }
    }
    best
}

/// A vehicle whose box comes within [`BESIDE_DEG`] of the line: how far away its nearest point is, and
/// where to look whether it is hidden (from the start): a little inside, off the ground and the edge.
fn passes(c: &Car, start: Vec3, dir: Vec3) -> Option<(f32, Vec3)> {
    let (p, d) = (car::to_frame(c.b, start - c.at), car::to_frame(c.b, dir));
    let mut best: Option<(f32, Vec3)> = None;
    // From the line's point beside the vehicle's middle to the box's nearest to it, and back to the
    // line: each round is nearer. Every point tried is one of the box, so none is taken wrongly.
    let mut t = -p.dot(d);
    for _ in 0..4 {
        let on = p + d * t.clamp(0.0, LIST_M);
        let q = Vec3::new(
            on.x.max(c.lo.x).min(c.hi.x),
            on.y.max(c.lo.y).min(c.hi.y),
            on.z.max(c.lo.z).min(c.hi.z),
        );
        let to = q - p;
        let a = off(d, to);
        if a <= BESIDE_DEG && to.length() <= BOX_REACH_M && best.is_none_or(|b| a < b.0) {
            best = Some((a, to));
        }
        t = to.dot(d);
    }
    let (_, to) = best?;
    let inside = to + ((c.lo + c.hi) * 0.5 - p - to) * 0.25;
    Some((
        to.length(),
        c.b[0] * inside.x + c.b[1] * inside.y + c.b[2] * inside.z,
    ))
}

/// Of two beside the line: the one it was on, or else the nearer. (Whether it is that one, how far.)
fn better(one: (bool, f32), than: Option<(bool, f32)>) -> bool {
    than.is_none_or(|than| {
        if one.0 == than.0 {
            one.1 < than.1
        } else {
            one.0
        }
    })
}

/// Of those that the line passes close by: the one it was on (its address), or else the nearest.
fn near_line(
    cars: impl Iterator<Item = Car>,
    start: Vec3,
    dir: Vec3,
    was: usize,
) -> Option<(Veh, f32, Vec3)> {
    let mut best: Option<(Veh, f32, Vec3)> = None;
    for c in cars {
        if let Some((far, look)) = passes(&c, start, dir) {
            if better((c.veh.0 == was, far), best.map(|b| (b.0 .0 == was, b.1))) {
                best = Some((c.veh, far, look));
            }
        }
    }
    best
}

/// The script handle of a vehicle that was there a moment ago.
fn handle_of(veh: Veh) -> Option<[u64; 2]> {
    if Pool::Vehicles.slot_of(veh.0) != Some(veh.1) {
        return None;
    }
    // SAFETY: a live vehicle, checked just now; home thread.
    let h = unsafe { engine::script_handle(veh.0) };
    (h[0] != 0).then_some(h)
}

/// Follows the line (home thread): how far it goes, and whether it is on a vehicle.
pub fn follow(g: &Game<'_>, now_us: u64, start: Vec3, dir: Vec3) -> (f32, bool) {
    let began = viper_rt::sys::now_us();
    let me = g.player().ok().map(|p| p.entity());
    let (from, to) = (start + dir * SKIP_M, start + dir * REACH_M);
    // (`None`: the probe did not run.)
    let cast = |hits| g.raycast(from, to, hits, me.as_ref()).ok();
    let solid = Hits::MAP | Hits::VEHICLES;
    let mut wall = cast(solid | Hits::PEDS | Hits::OBJECTS);
    let mut hit = wall.flatten();
    let vehicle = |h: &viper::query::RayHit<'_>| {
        h.entity
            .as_ref()
            .filter(|e| e.kind() == EntityKind::Vehicle)
            .and_then(|e| e.handle().ok())
            .map(|h| h.0)
    };
    // Someone who walks by or a fence does not hide a car behind them.
    if hit
        .as_ref()
        .is_some_and(|h| h.entity.is_some() && vehicle(h).is_none())
    {
        wall = cast(solid);
        if let Some(behind) = wall.flatten().filter(|h| vehicle(h).is_some()) {
            hit = Some(behind);
        }
    }
    let was = MET.read().unwrap_or(Met::NONE);
    let length = |h: &viper::query::RayHit<'_>| (h.position - start).length();
    let mut found = hit
        .as_ref()
        .and_then(|h| Some((vehicle(h)?, length(h), ON_IT)));
    let stop = |h: viper::query::RayHit<'_>| Stop {
        far: length(&h),
        ground: h.normal.z > GROUND_UP,
    };
    let boxes = far_on();
    // None that the probe meets: one farther out, by its box, unless a wall is before it.
    if let Some(wall) = wall.filter(|_| found.is_none() && boxes) {
        found = LIST
            .with(|l| {
                l.renew(now_us, start);
                on_line(l.cars(start), start, dir, wall.map(stop))
            })
            .flatten()
            .and_then(|(veh, far)| Some((handle_of(veh)?, far, IN_BOX)));
    }
    // One that the line passes close by: the one it was on, or else the nearest.
    if found.is_none() {
        for way in beside(dir) {
            let (from, to) = (start + way * SKIP_M, start + way * REACH_M);
            let near = g.raycast(from, to, solid, me.as_ref()).ok().flatten();
            let Some((v, far)) = near.and_then(|h| Some((vehicle(&h)?, length(&h)))) else {
                continue;
            };
            if better(
                (v == was.vehicle, far),
                found.map(|(w, d, _)| (w == was.vehicle, d)),
            ) {
                found = Some((v, far, BESIDE_IT));
            }
        }
        // And farther out, by the boxes: seen if no wall is before the vehicle itself.
        let held = if boxes && was.vehicle != [0; 2] {
            engine::entity_from_script_handle(was.vehicle)
        } else {
            0
        };
        let near = boxes
            .then(|| LIST.with(|l| near_line(l.cars(start), start, dir, held)))
            .flatten()
            .flatten()
            .filter(|n| {
                better(
                    (n.0 .0 == held, n.1),
                    found.map(|(w, d, _)| (w == was.vehicle, d)),
                )
            });
        if let Some((veh, far, look)) = near {
            let l = look.length();
            let from = start + look * (SKIP_M / l.max(1.0));
            let seen = g
                .raycast(from, start + look, Hits::MAP, me.as_ref())
                .is_ok_and(|h| !hides(h.map(stop), l));
            if let Some(v) = handle_of(veh).filter(|_| seen) {
                found = Some((v, far, BESIDE_BOX));
            }
        }
    }
    let met = settle(was, found.map(|f| f.0), now_us);
    MET.write(met);
    let before = END.read();
    // Farther away than a vehicle can be found nothing is marked, whatever is there.
    let reach = if boxes { BOX_REACH_M } else { PROBE_REACH_M };
    let (far, how, face) = match found {
        Some((_, far, ON_IT)) => (far, ON_IT, hit.map(|h| h.normal)),
        Some((_, far, how)) => (far, how, None),
        // Off it for a moment: the mark stays at its distance, not on what is behind it.
        None if met.vehicle != [0; 2] => before.map_or((reach, HELD, None), |e| {
            let [x, y, z] = e.face;
            (e.far, HELD, Some(Vec3::new(x, y, z)))
        }),
        None => match hit.filter(|h| length(h) <= reach) {
            Some(h) => (length(&h), OFF, Some(h.normal)),
            None => (reach, NOTHING, None),
        },
    };
    let far = if far.is_finite() { far } else { reach };
    let far = far.clamp(SKIP_M, REACH_M);
    let was_ready = before.is_some_and(|e| e.ready != 0 && fresh(e.time_us, now_us));
    let same = met.vehicle == was.vehicle;
    let ready = phoneready::ready(met.vehicle, far, was_ready && same, now_us) && on_vehicle(how);
    END.write(End {
        ready: u32::from(ready),
        ..ended(before, far, how, face, now_us)
    });
    let took = viper_rt::sys::now_us().saturating_sub(began);
    LOOK_US.fetch_max(took.min(u64::from(u32::MAX)) as u32, Ordering::Relaxed);
    (far, ready)
}

/// The lines round `dir` (unit length) that look for a vehicle beside it.
fn beside(dir: Vec3) -> [Vec3; BESIDE] {
    let cross = |a: Vec3, b: Vec3| {
        Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    };
    let up = if dir.z.abs() < 0.9 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let right = cross(dir, up);
    let right = right * (1.0 / right.length().max(1e-3));
    let up = cross(right, dir);
    let a = BESIDE_DEG.to_radians();
    core::array::from_fn(|i| {
        let t = i as f32 * core::f32::consts::TAU / BESIDE as f32;
        dir * libm::cosf(a) + (right * libm::cosf(t) + up * libm::sinf(t)) * libm::sinf(a)
    })
}

/// The command, as the game's scripts call it.
extern "C" fn focus_detour(ctx: usize) -> usize {
    let original = FOCUS.original();
    if original == 0 {
        return 0;
    }
    // SAFETY: the relay's copy of the function's start, which goes on in the function itself; a
    // command's handler takes its call.
    let back =
        unsafe { core::mem::transmute::<usize, extern "C" fn(usize) -> usize>(original)(ctx) };
    ASKED.fetch_add(1, Ordering::Relaxed);
    let now_us = viper_rt::sys::now_us();
    let aiming = LINE.read().map_or(0, |l| l.time_us);
    if !fresh(aiming, now_us) {
        // For the log: who asks with the phone out and the viewfinder closed.
        if fresh(OUT_US.load(Ordering::Relaxed), now_us) {
            // SAFETY: on a game thread that runs a script's command; it only answers.
            SCRIPT.store(unsafe { script::current() }.unwrap_or(0), Ordering::Relaxed);
        }
        return back;
    }
    if !plausible(ctx) {
        return back;
    }
    // SAFETY: the call that the handler has just answered: it read the two arguments and wrote the
    // vehicle where the second points, and the result, through these same pointers.
    unsafe {
        let count = core::ptr::read((ctx + CALL_COUNT) as *const u32);
        if count != 2 {
            ODD_COUNT.store(count.max(1), Ordering::Relaxed);
            return back;
        }
        let args = core::ptr::read((ctx + CALL_ARGS) as *const usize);
        let result = core::ptr::read((ctx + CALL_RESULT) as *const usize);
        if !plausible(args) || !plausible(result) {
            return back;
        }
        let out = core::ptr::read((args + 8) as *const usize);
        if !plausible(out) {
            return back;
        }
        SCRIPT.store(script::current().unwrap_or(0), Ordering::Relaxed);
        let yes = core::ptr::read(result as *const u64) & 0xFF != 0;
        GAME.write(Met {
            time_us: now_us,
            vehicle: if yes {
                core::ptr::read(out as *const [u64; 2])
            } else {
                [0; 2]
            },
        });
        let Some(vehicle) = answer(aiming, MET.read(), now_us) else {
            return back;
        };
        // Gone since the line met it: none.
        let there = vehicle != [0; 2] && engine::entity_from_script_handle(vehicle) != 0;
        let vehicle = if there { vehicle } else { [0; 2] };
        core::ptr::write(out as *mut [u64; 2], vehicle);
        phoneready::told(vehicle, now_us);
        core::ptr::write(result as *mut u64, u64::from(there));
    }
    ANSWERED.fetch_add(1, Ordering::Relaxed);
    back
}

/// The log of it (home thread): a line as the viewfinder opens and closes, and one a second while
/// it is open, [`LINES`] at most each time.
#[derive(Default)]
pub struct Watch {
    open_us: u64,
    next_us: u64,
    lines: u32,
    asked: u32,
    answered: u32,
    /// With the phone out and the viewfinder closed: since when, asks by then, and said.
    out_us: u64,
    out_asked: u32,
    out_said: bool,
    /// The interface's parts on screen were written: with the phone out, and with the viewfinder open.
    parts_said: [bool; 2],
    /// What the mark goes by was written; and the presses of RB and what came of them.
    rule_said: bool,
    tries: phoneready::Tries,
}

/// The phone out, or the viewfinder open, for this long: what the game's interface has on screen then
/// (once each): the app's own aimer is in what only the second has.
const PARTS_AFTER_US: u64 = 700_000;

fn parts(g: &Game<'_>) -> String {
    let mut s = String::new();
    for m in g.game_movies() {
        s.push_str(if s.is_empty() { "" } else { ", " });
        s.push_str(&m.name);
    }
    s
}

const LINES: u32 = 40;
const EVERY_US: u64 = 1_000_000;
/// The phone out for this long with the viewfinder closed: who asks the command meanwhile (once).
const OUT_FOR_US: u64 = 5_000_000;

fn script_name(id: u32) -> String {
    match script::threads().into_iter().find(|t| t.id == id) {
        Some(t) => format!("script {id} (name {:#010x})", t.name_hash),
        None => format!("script {id}"),
    }
}

/// For the log: a vehicle's distance and how far it is from the middle of the view and from where
/// the phone points.
fn place(g: &Game<'_>, met: Met, start: Vec3, dir: Vec3) -> String {
    if met.vehicle == [0; 2] {
        return "none".into();
    }
    let at = g
        .entity_from_handle(ScriptHandle(met.vehicle))
        .and_then(|e| e.position());
    let Ok(at) = at else {
        return "gone".into();
    };
    let view = g.rendered_camera();
    let look = viper_rt::math::look_direction(view.rotation);
    format!(
        "one {:.1} m away, {:.0} deg off the view, {:.0} deg off the phone",
        (at - view.position).length(),
        off(look, at - view.position),
        off(dir, at - start)
    )
}

/// For the log: which way the vehicle was found, and how far along the line that is.
fn way(end: Option<End>) -> String {
    let Some(e) = end else {
        return "not followed".into();
    };
    let how = match e.how {
        ON_IT => "found by the probe: the line is on it",
        BESIDE_IT => "found by the probe: it is beside the line",
        IN_BOX => "found by its BOX, the probe met no vehicle: the line is on it",
        BESIDE_BOX => "found by its BOX, the probe met no vehicle: it is beside the line",
        HELD => "the line has just left it",
        NOTHING => {
            return format!(
                "nothing within reach, no mark, the beam fades out to {:.0} m",
                e.far
            )
        }
        _ => return format!("no vehicle, a dot on what is {:.1} m along", e.far),
    };
    format!("{how}, {:.1} m along", e.far)
}

/// The angle between two directions (degrees).
pub fn off(a: Vec3, b: Vec3) -> f32 {
    let l = a.length() * b.length();
    if l.is_finite() && l > 1e-6 {
        libm::acosf((a.dot(b) / l).clamp(-1.0, 1.0)).to_degrees()
    } else {
        0.0
    }
}

impl Watch {
    /// Every run of the dot's task: the detour the first time, then the log.
    pub fn run(&mut self, g: &Game<'_>, now_us: u64) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        if !TRIED.swap(true, Ordering::Relaxed) {
            // SAFETY: on the home thread; patches the game's command the first time, and the
            // detour passes every call on to it.
            let how = unsafe { FOCUS.install(focus_detour as *const () as usize) };
            match how {
                Ok(how) => viper::log!("vr phone aim: the command for what is looked at: {how}"),
                Err(e) => viper::log!("vr phone aim: off, the game picks the car: {e}"),
            }
        }
        let (asked, answered) = (
            ASKED.load(Ordering::Relaxed),
            ANSWERED.load(Ordering::Relaxed),
        );
        let Some((start, dir)) = line(now_us) else {
            if self.open_us != 0 {
                self.tries.closed();
                viper::log!(
                    "vr phone aim: viewfinder closed after {:.1} s; asked {} times, answered with the phone's {}",
                    now_us.saturating_sub(self.open_us) as f32 * 1e-6,
                    asked.wrapping_sub(self.asked),
                    answered.wrapping_sub(self.answered)
                );
                *self = Watch {
                    out_said: self.out_said,
                    parts_said: self.parts_said,
                    rule_said: self.rule_said,
                    ..Watch::default()
                };
            }
            self.closed(g, now_us, asked);
            return;
        };
        if self.open_us == 0 {
            (self.open_us, self.next_us) = (now_us, now_us);
            (self.asked, self.answered) = (asked, answered);
            viper::log!(
                "vr phone aim: viewfinder open, the phone aims (its task {}), marked {}",
                if phone::out(now_us) {
                    "runs"
                } else {
                    "does NOT run: the phone does not turn with the hand"
                },
                if crate::guide::has_aim() {
                    "in the world"
                } else {
                    "in the interface (this host does not know the marks)"
                }
            );
        }
        if !self.rule_said {
            self.rule_said = true;
            phoneready::describe(phoneblack::sees_effects(), phonehooks::sees_events());
        }
        let (met, end) = (known(MET.read(), now_us), END.read());
        self.tries.run(
            met.map_or([0; 2], |m| m.vehicle),
            end.is_some_and(|e| e.ready != 0),
            self.open_us,
            now_us,
            || {
                let at = met.map_or("not known".into(), |m| place(g, m, start, dir));
                format!("{at} ({})", way(end))
            },
        );
        if !self.parts_said[1] && now_us.saturating_sub(self.open_us) > PARTS_AFTER_US {
            self.parts_said[1] = true;
            viper::log!(
                "vr phone aim: the interface's parts with the viewfinder open: {}",
                parts(g)
            );
        }
        if now_us < self.next_us || self.lines >= LINES {
            return;
        }
        self.next_us = now_us + EVERY_US;
        self.lines += 1;
        let game = known(GAME.read(), now_us);
        let mine = known(MET.read(), now_us);
        viper::log!(
            "vr phone aim: asked {}, answered {} by {}; on the phone's line: {} ({}, looked for in {} us at most); the game's own pick: {}{}{}",
            asked.wrapping_sub(self.asked),
            answered.wrapping_sub(self.answered),
            script_name(SCRIPT.load(Ordering::Relaxed)),
            mine.map_or("not known".into(), |m| place(g, m, start, dir)),
            way(END.read()),
            LOOK_US.swap(0, Ordering::Relaxed),
            game.map_or("not asked".into(), |m| place(g, m, start, dir)),
            match (game, mine) {
                (Some(a), Some(b)) if a.vehicle == b.vehicle && a.vehicle != [0; 2] =>
                    " (the same)",
                _ => "",
            },
            match ODD_COUNT.load(Ordering::Relaxed) {
                0 => String::new(),
                n => format!("; a call with {n} arguments was left alone"),
            }
        );
    }

    /// The viewfinder is closed: once, who asks the command with the phone out.
    fn closed(&mut self, g: &Game<'_>, now_us: u64, asked: u32) {
        let out = self.out_us != 0 && now_us.saturating_sub(self.out_us) > PARTS_AFTER_US;
        if out && !self.parts_said[0] {
            self.parts_said[0] = true;
            viper::log!(
                "vr phone aim: the interface's parts with the phone out: {}",
                parts(g)
            );
        }
        if self.out_said || !fresh(OUT_US.load(Ordering::Relaxed), now_us) {
            self.out_us = 0;
            return;
        }
        if self.out_us == 0 {
            (self.out_us, self.out_asked) = (now_us, asked);
        } else if now_us.saturating_sub(self.out_us) > OUT_FOR_US {
            self.out_said = true;
            viper::log!(
                "vr phone aim: the phone is out and the viewfinder's flag is not set; in 5 s the command was asked {} times, last by {}",
                asked.wrapping_sub(self.out_asked),
                script_name(SCRIPT.load(Ordering::Relaxed))
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAR: [u64; 2] = [7, 9];
    const OTHER: [u64; 2] = [8, 1];

    #[test]
    fn a_trembling_hand_keeps_its_car_and_another_takes_over_at_once() {
        let t = 10_000_000;
        let on = settle(Met::NONE, Some(CAR), t);
        assert_eq!((on.vehicle, on.time_us), (CAR, t));
        // Off it for a moment: still it, and the moment counts from when it was met.
        let held = settle(on, None, t + HOLD_US - 1);
        assert_eq!(held, on);
        assert_eq!(settle(held, None, t + HOLD_US).vehicle, [0; 2]);
        assert_eq!(settle(on, Some(OTHER), t + 1).vehicle, OTHER);
        assert_eq!(settle(Met::NONE, None, t).vehicle, [0; 2]);
    }

    #[test]
    fn the_game_answers_itself_unless_the_phone_aims() {
        let t = 10_000_000;
        let met = |vehicle| {
            Some(Met {
                time_us: t,
                vehicle,
            })
        };
        assert_eq!(answer(t, met(CAR), t), Some(CAR));
        // On no vehicle: none, whatever the view looks at.
        assert_eq!(answer(t, met([0; 2]), t), Some([0; 2]));
        // Never aimed, no longer aiming, or the line not followed: the game's own.
        assert_eq!(answer(0, met(CAR), t), None);
        assert_eq!(answer(t, met(CAR), t + FRESH_US), None);
        assert_eq!(answer(t + MET_US, met(CAR), t + MET_US), None);
        // Held to the last moment, and asked a little before it is looked for again.
        let late = t + HOLD_US + FRESH_US / 2;
        assert_eq!(answer(late, met(CAR), late), Some(CAR));
        assert_eq!(answer(t, None, t), None);
    }

    #[test]
    fn a_line_is_a_line_for_a_moment() {
        let t = 50_000_000;
        point(t, Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 4.0, 0.0));
        let (start, dir) = line(t + 1).unwrap();
        assert!((start - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-6);
        assert!((dir - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-6);
        assert!(line(t + FRESH_US).is_none());
        // No direction: nothing is taken from it.
        point(t + FRESH_US, Vec3::new(1.0, 2.0, 3.0), Vec3::ZERO);
        assert!(line(t + FRESH_US).is_none());
    }

    #[test]
    fn a_still_hand_is_steadied_and_a_quick_one_is_followed_at_once() {
        let way = |deg: f32| {
            let a = deg.to_radians();
            Vec3::new(libm::sinf(a), libm::cosf(a), 0.0)
        };
        // Trembling half a degree to either side: less than half of it is left.
        let (mut v, mut most) = (way(0.0), 0.0f32);
        for i in 0..60 {
            v = steady(v, way(if i % 2 == 0 { 0.5 } else { -0.5 }));
            assert!((v.length() - 1.0).abs() < 1e-5);
            if i > 20 {
                most = most.max(off(v, way(0.0)));
            }
        }
        assert!(most < 0.25, "{most}");
        // A large move is there at once, a slow one (15 degrees a second at 30 a second) little behind.
        assert!(off(steady(way(0.0), way(10.0)), way(10.0)) < 0.1);
        let mut v = way(0.0);
        for i in 1..=60 {
            v = steady(v, way(0.5 * i as f32));
        }
        assert!(off(v, way(30.0)) < 0.7, "{}", off(v, way(30.0)));
        // A hand that stops is met.
        for _ in 0..30 {
            v = steady(v, way(30.0));
        }
        assert!(off(v, way(30.0)) < 0.1);
    }

    #[test]
    fn the_lines_beside_go_all_round_it() {
        for dir in [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.6, 0.0, -0.8),
            Vec3::new(0.0, 0.0, -1.0),
        ] {
            let ways = beside(dir);
            let mut sum = Vec3::ZERO;
            for w in ways {
                assert!((w.length() - 1.0).abs() < 1e-5);
                assert!((off(w, dir) - BESIDE_DEG).abs() < 0.05);
                sum = sum + w;
            }
            assert!(off(sum, dir) < 0.1);
        }
    }

    const UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);

    #[test]
    fn the_mark_is_on_the_beam_and_of_one_size_out_there() {
        let t = 90_000_000;
        let see = |far, how| drawn(&ended(None, far, how, Some(UP), t), ALONG, true);
        // On a car: some 30 cm across, a little before it, lying on it.
        let near = see(5.0, ON_IT);
        assert!((near.to - ALONG * 4.95).length() < 1e-4 && near.on);
        assert!(near.from.y > 0.0 && near.from.y < 0.5);
        assert!((0.25..0.35).contains(&(2.0 * near.radius)) && near.face == Some(UP));
        // To the eye it is smaller the farther it is, and at the end of the reach still half a degree
        // across, and the dot a quarter.
        let wide = |s: Shown| (2.0 * s.radius / s.to.y).to_degrees();
        let mut last = f32::MAX;
        for far in [5.0, 10.0, 20.0, 35.0] {
            let w = wide(see(far, IN_BOX));
            assert!(w < last * 0.75, "{far}: {w}");
            last = w;
        }
        assert!(last > 0.5 && see(35.0, IN_BOX).radius < 0.2);
        assert!(wide(see(35.0, OFF)) > 0.25);
        // On a wall a small dot.
        let wall = see(5.0, OFF);
        assert!(!wall.on && wall.radius < 0.3 * near.radius && wall.face == Some(UP));
        // On nothing none that the host draws, and the beam goes to the end of the reach.
        let none = see(BOX_REACH_M, NOTHING);
        assert!(!none.on && none.radius < 0.01 && none.face.is_none());
        assert!((none.to.y - BOX_REACH_M).abs() < 1e-4);
        // (The host takes none under 0.005 m, and none of half a metre or more.)
        for how in [OFF, ON_IT, HELD, NOTHING] {
            for (far, world) in [(SKIP_M, true), (REACH_M, true), (REACH_M, false)] {
                let e = ended(None, far, how, None, t);
                assert!((0.005..0.5).contains(&drawn(&e, ALONG, world).radius));
            }
        }
        // As before: as large to the eye anywhere, and facing it.
        let old = |far| drawn(&ended(None, far, ON_IT, Some(UP), t), ALONG, false);
        assert!((old(10.0).radius - 0.11).abs() < 1e-5 && old(10.0).face.is_none());
        assert!((wide(old(10.0)) - wide(old(30.0))).abs() < 1e-3);
    }

    #[test]
    fn the_mark_goes_to_another_thing_at_once_and_calmly_along_one() {
        let t = 90_000_000;
        let side = Vec3::new(1.0, 0.0, 0.0);
        let car = ended(None, 12.0, ON_IT, Some(side), t);
        assert_eq!((car.mark, car.face), (12.0, [1.0, 0.0, 0.0]));
        // From the car to the street behind it, or to nothing: there with the next picture.
        let t = t + 33_000;
        let street = ended(Some(car), 30.0, OFF, Some(UP), t);
        assert_eq!((street.mark, street.face), (30.0, [0.0, 0.0, 1.0]));
        assert_eq!(ended(Some(car), 12.5, OFF, Some(UP), t).mark, 12.5);
        assert_eq!(ended(Some(car), 35.0, NOTHING, None, t).mark, 35.0);
        // To a car well behind it too.
        assert_eq!(ended(Some(car), 20.0, IN_BOX, None, t).mark, 20.0);
        // Along the one: most of the way with the first picture, and there within a few.
        let mut e = ended(Some(car), 13.0, ON_IT, Some(UP), t);
        assert!(e.mark > 12.4 && e.mark < 13.0 && e.far == 13.0);
        let l = Vec3::new(e.face[0], e.face[1], e.face[2]).length();
        assert!((l - 1.0).abs() < 1e-4 && e.face[0] > 0.1 && e.face[2] > 0.1);
        for i in 1..5 {
            e = ended(Some(e), 13.0, ON_IT, Some(UP), t + i * 33_000);
        }
        assert!((e.mark - 13.0).abs() < 0.03 && e.face[2] > 0.99);
        // Long ago: at once. A way that is none is not taken.
        assert_eq!(ended(Some(car), 13.0, ON_IT, None, t + FRESH_US).mark, 13.0);
        assert_eq!(ended(None, 13.0, ON_IT, Some(Vec3::ZERO), t).face, [0.0; 3]);
        let odd = Vec3::new(f32::NAN, 0.0, 1.0);
        assert_eq!(ended(None, 13.0, ON_IT, Some(odd), t).face, [0.0; 3]);
    }

    #[test]
    fn the_line_is_shown_while_it_is_followed() {
        let t = 90_000_000;
        END.write(ended(None, 10.0, ON_IT, None, t));
        assert!(shown(t, ALONG).is_some_and(|s| s.on && !s.ready));
        // Green on a vehicle only.
        let ready = |how| End {
            ready: 1,
            ..ended(None, 10.0, how, None, t)
        };
        assert!(drawn(&ready(HELD), ALONG, true).ready);
        assert!(!drawn(&ready(OFF), ALONG, true).ready);
        assert!(shown(t + FRESH_US, ALONG).is_none());
    }

    const ALONG: Vec3 = Vec3::new(0.0, 1.0, 0.0);

    /// A car on the level at `x`, `y`, turned by `deg` to the left.
    fn turned(id: usize, x: f32, y: f32, deg: f32) -> Car {
        let (s, c) = (libm::sinf(deg.to_radians()), libm::cosf(deg.to_radians()));
        Car {
            b: [
                Vec3::new(c, s, 0.0),
                Vec3::new(-s, c, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
            ..whichcar::tests::parked(id, Vec3::new(x, y, 0.0))
        }
    }

    fn found(cars: &[Car], stop: Option<Stop>) -> Option<(usize, f32)> {
        on_line(cars.iter().copied(), Vec3::ZERO, ALONG, stop).map(|(v, far)| (v.0, far))
    }

    #[test]
    fn the_line_enters_a_box_however_it_is_turned() {
        let far = |c: Car| enters(&c, Vec3::ZERO, ALONG);
        // Its tail, then its side; a car's box is 1.9 m wide and 4.8 m long.
        assert!((far(turned(1, 0.0, 25.0, 0.0)).unwrap() - 22.6).abs() < 1e-3);
        assert!((far(turned(1, 0.0, 25.0, 90.0)).unwrap() - 24.05).abs() < 1e-3);
        // 2 m aside: past it as it stands, through it when it stands across or slantwise.
        assert!(far(turned(1, 2.0, 25.0, 0.0)).is_none());
        assert!(far(turned(1, 2.0, 25.0, 90.0)).is_some());
        assert!(far(turned(1, -1.0, 25.0, 45.0)).is_some());
        // Over its roof, and behind the phone.
        let up = Vec3::new(0.0, 0.0, 1.5);
        assert!(enters(&turned(1, 0.0, 25.0, 0.0), up, ALONG).is_none());
        assert!(far(turned(1, 0.0, -25.0, 0.0)).is_none());
    }

    #[test]
    fn the_nearest_of_two_on_the_line_and_none_too_far() {
        let (near, behind) = (turned(1, 0.5, 20.0, 90.0), turned(2, 0.0, 28.0, 0.0));
        assert_eq!(found(&[behind, near], None).unwrap().0, 1);
        assert_eq!(found(&[near, behind], None).unwrap().0, 1);
        // Its tail is at 34.9 m, then at 35.1 m.
        assert!(found(&[turned(1, 0.0, 37.3, 0.0)], None).is_some());
        assert!(found(&[turned(1, 0.0, 37.5, 0.0)], None).is_none());
        assert!(passes(&turned(1, 1.5, 37.5, 0.0), Vec3::ZERO, ALONG).is_none());
    }

    #[test]
    fn a_wall_hides_it_and_the_ground_before_its_wheels_does_not() {
        let cars = [turned(1, 0.0, 25.0, 0.0)];
        let at = |far, ground| Some(Stop { far, ground });
        // (The line enters it at 22.6 m.)
        assert!(found(&cars, at(15.0, false)).is_none());
        assert!(found(&cars, at(21.9, false)).is_none());
        assert!(found(&cars, at(22.3, false)).is_some());
        assert!(found(&cars, at(30.0, false)).is_some());
        assert!(found(&cars, at(20.0, true)).is_some());
        // The top of a hill does.
        assert!(found(&cars, at(15.0, true)).is_none());
    }

    #[test]
    fn beside_the_line_is_within_three_degrees() {
        let pass = |c: Car| passes(&c, Vec3::ZERO, ALONG);
        // At 25 m three degrees are 1.3 m; its side is 0.95 m from its middle.
        let (far, look) = pass(turned(1, 1.95, 25.0, 0.0)).unwrap();
        assert!((20.0..28.0).contains(&far), "{far}");
        assert!(look.x > 1.0 && look.x < 1.95 && (off(look, ALONG) < 5.0));
        assert!(pass(turned(1, 2.6, 25.0, 0.0)).is_none());
        // Across it: the end of it, 2.4 m from its middle.
        assert!(pass(turned(1, 3.4, 25.0, 90.0)).is_some());
        assert!(pass(turned(1, 4.1, 25.0, 90.0)).is_none());
        // What is looked at is in the world's axes, toward the car.
        let (_, look) = pass(turned(1, -3.4, 25.0, 90.0)).unwrap();
        assert!(look.x < -0.9 && look.y > 20.0, "{look:?}");
        assert!(pass(turned(1, 1.0, -25.0, 0.0)).is_none());
    }

    #[test]
    fn beside_it_the_one_it_was_on_or_else_the_nearest() {
        let cars = [turned(1, 1.7, 30.0, 0.0), turned(2, -1.5, 20.0, 0.0)];
        let near = |was| near_line(cars.into_iter(), Vec3::ZERO, ALONG, was).map(|n| n.0 .0);
        assert_eq!(near(0), Some(2));
        assert_eq!(near(1), Some(1));
        assert_eq!(near(2), Some(2));
        assert!(better((false, 9.0), None) && better((true, 9.0), Some((false, 1.0))));
        assert!(
            !better((false, 1.0), Some((true, 9.0))) && !better((true, 9.0), Some((true, 1.0)))
        );
    }

    #[test]
    fn a_box_that_cannot_be_is_a_cars_and_a_place_that_cannot_be_is_none() {
        let car = (whichcar::CAR_LO, whichcar::CAR_HI);
        let bus = (Vec3::new(-1.3, -6.0, -1.4), Vec3::new(1.3, 6.0, 1.8));
        assert_eq!(boxed(Some(bus)), bus);
        assert_eq!(boxed(None), car);
        assert_eq!(boxed(Some((Vec3::ZERO, Vec3::ZERO))), car);
        assert_eq!(boxed(Some((bus.1, bus.0))), car);
        let tall = Vec3::new(1.3, 6.0, 900.0);
        assert_eq!(boxed(Some((bus.0, tall))), car);
        assert_eq!(boxed(Some((bus.0, Vec3::new(1.3, f32::NAN, 1.8)))), car);
        // Close by the probe is asked alone; nothing is made of a place or axes that are none.
        let good = turned(1, 0.0, 25.0, 30.0);
        assert!(by_box(&good, Vec3::ZERO));
        assert!(!by_box(&turned(1, 0.0, 11.0, 0.0), Vec3::ZERO));
        let (mut lost, mut flat) = (good, good);
        lost.at.x = f32::NAN;
        flat.b[1] = Vec3::ZERO;
        assert!(!by_box(&lost, Vec3::ZERO) && !by_box(&flat, Vec3::ZERO));
    }

    #[test]
    fn the_log_says_which_way_it_was_found() {
        let said = |how| way(Some(ended(None, 24.25, how, None, 1)));
        assert!(said(ON_IT).contains("the probe: ") && said(BESIDE_IT).contains("the probe: "));
        assert!(said(IN_BOX).contains("BOX") && said(BESIDE_BOX).contains("BOX"));
        assert!(said(IN_BOX).contains("24.") && said(OFF).contains("no vehicle"));
        assert!(said(NOTHING).contains("nothing within reach"));
    }

    #[test]
    fn angles_for_the_log() {
        let (x, y) = (Vec3::new(2.0, 0.0, 0.0), Vec3::new(0.0, 3.0, 0.0));
        assert!((off(x, y) - 90.0).abs() < 1e-3);
        assert!(off(x, x) < 0.1);
        assert_eq!(off(x, Vec3::ZERO), 0.0);
    }
}
