//! VR inside a vehicle (0.9.88, "coche2"): the cockpit as a native VR game does it.
//!
//! - **The view is the vehicle's** (`veh_cockpit`): seated, the view's heading is the vehicle's
//!   heading plus the headset, not the game's chase camera (that one lags behind the turns, swings
//!   back behind the car on its own and follows the right stick). With `veh_tilt` (0 to 1) the
//!   vehicle's pitch and roll go on the view too: 1 = the cabin holds still round the player, as
//!   in a car; 0 = the horizon stays level.
//! - **A fixed seat eye point**: the camera no longer rides the driver's animated head (braking,
//!   turning and bumps throw it about); it sits where the eyes were once seated, like on foot
//!   (lead.rs), and only the headset moves it.
//! - **The headset's position in the cabin** (`veh_lean`): leaning towards the window or the
//!   windscreen moves the picture (on the game's viewport, never by attaching anew), measured
//!   from where the headset was once seated (or recentred) and kept inside the cabin.
//! - **Getting in and out** (`veh_follow`): for a moment after the ped gets in or out (and while
//!   the game says a seat change is pending), the picture follows the head bone smoothly, every
//!   frame, on the viewport: no more jump from the seat to the pavement.
//!
//! This file holds the arithmetic (tested); lib.rs wires it into the hook calls.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::engine::{plausible, rd};
use viper_rt::layout::game as g;
use viper_rt::link::game_addr;
use viper_rt::math::{basis, heading_of, rotation_of, Rotation, Vec3};

/// The headset may move the picture this far in the cabin (vehicle axes, m): to each side,
/// back, ahead, down, up.
pub const CABIN_SIDE_M: f32 = 0.30;
pub const CABIN_BACK_M: f32 = 0.20;
pub const CABIN_AHEAD_M: f32 = 0.35;
pub const CABIN_DOWN_M: f32 = 0.35;
pub const CABIN_UP_M: f32 = 0.12;
/// After getting in or out, the picture follows the head bone this long (us).
pub const FOLLOW_US: u64 = 2_500_000;
/// ... smoothed this much (s): enough to take out a jolt, not to lag the move.
pub const FOLLOW_TAU_S: f32 = 0.06;
/// Getting in, it goes on following after that while the head bone still moves (a bus: up the
/// steps and down on the seat takes longer than a car's door), `FOLLOW_MOST_US` at most: the
/// seat's eye point is taken from a head that sits. Still: within `STILL_M` of where it was for
/// `STILL_US`. (Seen 31-12-2026: a bus's eye point taken 2.5 s after getting in was 11 cm under
/// where the head then sat, and the view came up at once 27 s later.)
pub const FOLLOW_MOST_US: u64 = 6_000_000;
const STILL_M: f32 = 0.025;
const STILL_US: u64 = 500_000;
/// A trunk not drawn is drawn again this long (us) after the last word for it.
const TRUNK_HOLD_US: u64 = 400_000;

/// The hook's word to the timer that the character's trunk is not to be drawn: until when (us; 0:
/// it is drawn), and how many times it went. A word not said again runs out by itself.
struct Told {
    until: AtomicU64,
    times: AtomicU32,
}

impl Told {
    const fn new() -> Told {
        Told {
            until: AtomicU64::new(0),
            times: AtomicU32::new(0),
        }
    }

    fn tell(&self, on: bool, now_us: u64) {
        if on {
            if self.until.swap(now_us + TRUNK_HOLD_US, Ordering::Relaxed) == 0 {
                self.times.fetch_add(1, Ordering::Relaxed);
            }
        } else if now_us >= self.until.load(Ordering::Relaxed) {
            self.until.store(0, Ordering::Relaxed);
        }
    }

    fn holds(&self, now_us: u64) -> bool {
        let until = self.until.load(Ordering::Relaxed);
        until != 0 && now_us < until + TRUNK_HOLD_US
    }
}

/// (`veh_entry_hide`) For getting in.
static ENTRY_HIDE: Told = Told::new();

/// (`veh_entry_hide`) Getting in, the view goes to the seat by itself (`Entry`) while the
/// character still climbs in, sits down or bends to the wires: the view is then behind, above or
/// inside its back and neck. The trunk is not drawn from the call the head bone is more than
/// `HIDE_ON_M` from where the view's eye point is taken from, until it is within `HIDE_OFF_M`
/// again (and, by `Told`, a moment longer: no blinking).
const HIDE_ON_M: f32 = 0.08;
const HIDE_OFF_M: f32 = 0.04;
/// After the getting in is over the trunk stays away this long at most with the engine off (a
/// hotwire that outlasts `Entry`), or with it running (a seat learnt a little off the head): then
/// it is drawn, and not put away again before the head has been back at the eye.
const HIDE_OFF_ENGINE_US: u64 = 10_000_000;
const HIDE_ENGINE_US: u64 = 3_000_000;

/// Whether the character's trunk is in the view's way while getting in, or seated with the
/// engine off.
#[derive(Clone, Copy, Debug)]
pub struct EntryHide {
    on: bool,
    /// Since when (us) it is on outside a getting in (0: it is not).
    since: u64,
    /// It ran out of time: not again until the head has been back.
    spent: bool,
}

impl EntryHide {
    pub const NEW: EntryHide = EntryHide {
        on: false,
        since: 0,
        spent: false,
    };

    /// One call at `now_us`: the head bone is at `off` (m, the character's axes) from where the
    /// view's eye point is taken from (`None`: not seated in first person, on a bike, ducked, or
    /// not read); `entering`: the view is on its way to the seat; `engine`: it runs. Whether the
    /// trunk is not to be drawn.
    pub fn step(&mut self, off: Option<Vec3>, entering: bool, engine: bool, now_us: u64) -> bool {
        let Some(far) = off.map(|o| o.length()).filter(|f| f.is_finite()) else {
            *self = EntryHide::NEW;
            return false;
        };
        if far <= HIDE_OFF_M {
            *self = EntryHide::NEW;
            return false;
        }
        if entering {
            // (As long as `Entry` lasts, which has its own longest time.)
            self.since = 0;
            self.spent = false;
            self.on |= far > HIDE_ON_M;
            return self.on;
        }
        if self.on {
            if self.since == 0 {
                self.since = now_us.max(1);
            }
            let most = if engine {
                HIDE_ENGINE_US
            } else {
                HIDE_OFF_ENGINE_US
            };
            if now_us.saturating_sub(self.since) >= most {
                self.on = false;
                self.spent = true;
            }
        } else if !engine && !self.spent && far > HIDE_ON_M {
            self.on = true;
            self.since = now_us.max(1);
        }
        self.on
    }
}

/// Every call in a vehicle in first person: the trunk is in the view's way or not.
pub fn set_entry_hide(on: bool, now_us: u64) {
    ENTRY_HIDE.tell(on, now_us);
}

/// For the timer: the trunk is not to be drawn now. (Not told for a while: drawn again.)
pub fn entry_hides(now_us: u64) -> bool {
    ENTRY_HIDE.holds(now_us)
}

/// For the report.
pub fn entry_hide_times() -> u32 {
    ENTRY_HIDE.times.load(Ordering::Relaxed)
}

/// When (us) the timer last saw the engine of the player's vehicle go from off to on (0: taken).
static ENGINE_US: AtomicU64 = AtomicU64::new(0);
/// The engine's start counts for the seat this long (us) after it was seen.
const ENGINE_FRESH_US: u64 = 1_000_000;

/// The engine of one vehicle, as the timer sees it run after run: whether it has just started
/// (off at the last run in the same vehicle, on now) for the first time since the player got in.
/// Only then does the character sit up from the wires or the key. One that stalls in a crash and
/// starts again is not that: the view went with the thrown body (the player, 31-12-2026).
#[derive(Clone, Copy, Debug)]
pub struct Engine {
    last: Option<(usize, bool)>,
    /// The vehicle whose engine has run since the player got in (0: none).
    ran: usize,
}

impl Engine {
    pub const NEW: Engine = Engine { last: None, ran: 0 };

    /// One run: the player's vehicle (0: none) and whether its engine is on (`None`: not read).
    pub fn step(&mut self, vehicle: usize, on: Option<bool>) -> bool {
        let now = on.filter(|_| vehicle != 0).map(|on| (vehicle, on));
        let started = matches!(
            (self.last, now),
            (Some((was, false)), Some((veh, true))) if was == veh && self.ran != veh
        );
        self.last = now;
        if self.ran != vehicle {
            self.ran = 0;
        }
        if let Some((veh, true)) = now {
            self.ran = veh;
        }
        started
    }
}

/// From the timer: the engine has just started with the player seated.
pub fn engine_started(now_us: u64) {
    ENGINE_US.store(now_us.max(1), Ordering::Relaxed);
}

/// For the per-call update, once: the engine started a moment ago.
pub fn take_engine_start(now_us: u64) -> bool {
    let at = ENGINE_US.load(Ordering::Relaxed);
    at != 0
        && ENGINE_US.swap(0, Ordering::Relaxed) != 0
        && now_us.saturating_sub(at) < ENGINE_FRESH_US
}

/// Getting in: the view goes to the seat in one calm movement and does not follow the animated
/// head (the way in, the bend down to the wires and the sitting up after were three moves of
/// the picture and more, seen 31-12-2026). All places here are the eyes' in the vehicle's axes
/// (the ped's own place moves while it gets in).
///
/// It goes to the seat's usual place (learnt from an earlier ride in the same model, or a
/// typical one) and waits there: a wrong height for a few seconds is better than several moves.
/// Once the engine has run for a moment and the head is still (or after [`ENTRY_MOST_US`]) it is
/// let go: if the head is then away from where the view came to rest, the view goes over to it
/// in the same calm way, and that place is learnt. Only the place moves, never the rotation.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    at: Vec3,
    vel: Vec3,
    began: u64,
    /// The vehicle it is for, and when it was last stepped (us).
    veh: usize,
    last: u64,
    /// The usual place is a learnt one.
    learnt: bool,
    /// Let go (us; 0: not yet), and whether it goes to the head since.
    released: u64,
    to_head: bool,
    /// Where the head sat still as it was let go: the view goes there, and not after a head that the
    /// road shakes (run 46: 13 movements and 10.8 m in 23 s of driving, and 3 in another ride).
    end: Option<Vec3>,
    head: Option<Vec3>,
    /// Since when (us) the engine is seen running (0: it is not), and whether it was seen off.
    engine_since: u64,
    engine_off: bool,
    /// Down at the wires: where the view is held meanwhile, since when (us) the head is low
    /// (0: it is not) and, down there, since when it is up again.
    dip: Option<Vec3>,
    low_since: u64,
    up_since: u64,
    /// Let go with the engine running long enough and not down at the wires: where the head
    /// sits then is the seat's.
    upright: bool,
    moving: bool,
    /// (`veh_entry_path`) The character is not drawn meanwhile (`veh_entry_unseen`), so the way
    /// is the view's own and not the head's; and it has begun the slow part of it.
    own: bool,
    slow: bool,
    /// The character still climbs in: its own place, and its head, are not the seat's yet.
    pub climbs: bool,
    /// The car has its key (tool.rs: copied at its door): a low head is not bent to any wires.
    pub keyed: bool,
    /// (`wires_by_hand`) The player's own hands hotwire it: the view stays in the seat, whatever the character does, and
    /// goes from there as slowly as from the wires.
    pub holds: bool,
    /// (doorway.rs) The view's place and its speed when it goes through the door by itself: then
    /// only where it is to go is decided here ([`Entry::goal`]), and nothing is moved.
    pub carried: Option<(Vec3, Vec3)>,
    goal: Vec3,
    /// A model not ridden yet: where the head first sat still with the engine running.
    sat: Option<Vec3>,
    /// The seat's usual place at the last call, and whether it was ended at once ([`Entry::finish`]).
    usual: Vec3,
    finished: bool,
    /// For the log: how many times it went down to the wires.
    pub dips: u32,
    /// For the log: separate movements, the longest step of one call (m), the way gone (m).
    pub moves: u32,
    pub most_step: f32,
    pub path: f32,
}

/// The view moves no faster than this (m/s) and its speed changes no faster than this (m/s2).
pub const ENTRY_SPEED: f32 = 1.2;
pub const ENTRY_ACCEL: f32 = 3.0;
/// How it eases in at the end: its speed is this (1/s) times what is left.
const ENTRY_RATE: f32 = 3.0;
/// It is held at the usual place at least this long (us), and at most this long.
const ENTRY_LEAST_US: u64 = FOLLOW_US;
pub const ENTRY_MOST_US: u64 = 15_000_000;
/// With no engine running by then (a parked car, a seat beside the driver's) a still head is
/// let go after this long (us): the wires took 3.3 to 4.5 s in the rides seen.
const ENTRY_OFF_US: u64 = 8_000_000;
/// The engine has to run this long (us) before a still head counts as sitting; this long if it
/// was seen off (the character sits up from the wires, or from turning the key).
const ENTRY_ENGINE_US: u64 = 1_000_000;
const ENTRY_STARTED_US: u64 = 2_500_000;
/// Down at the wires: the head this far (m) under the seat's place, or this far ahead of it and
/// 0.4 of the first under it, for this long (us). Up again: half of that, for this long.
const ENTRY_LOW_M: f32 = 0.10;
const ENTRY_AHEAD_M: f32 = 0.20;
const ENTRY_DIP_US: u64 = 600_000;
const ENTRY_UP_US: u64 = 400_000;
/// Let go, a head nearer than this (m) to where the view rests moves nothing.
pub const ENTRY_NEAR_M: f32 = 0.04;
/// ... and from a learnt seat, only a head further than this (m), or this much (m) in height.
const ENTRY_FAR_M: f32 = 0.20;
const ENTRY_FAR_UP_M: f32 = 0.06;
/// Ended at once as the character sits: a head that rests further than this (m) from a learnt seat has
/// the seat learnt wrong.
const SEAT_WRONG_M: f32 = 0.08;
/// There: this near (m) and this slow (m/s), this long (us) after it was let go.
const ENTRY_THERE_M: f32 = 0.03;
const ENTRY_SLOW: f32 = 0.02;
const ENTRY_AFTER_US: u64 = 300_000;
/// Over whatever it does, this long (us) after it was let go.
const ENTRY_LATE_US: u64 = 5_000_000;
/// Not stepped for this long (us), it is over ([`Entry::goes_on`]).
const ENTRY_STALE_US: u64 = 1_000_000;
/// The head it goes to is smoothed over this (s): a bumpy road does not shake the way there.
const ENTRY_HEAD_TAU_S: f32 = 0.4;
/// Faster than this (m/s) is a movement, for the count.
const ENTRY_MOVING: f32 = 0.03;

/// (`veh_entry_path`, run 39: "the camera should gradually move down to the dash like we're
/// hotwiring, and gradually move up to the ultimate player seat position like we 'lean up'";
/// the view had gone to the seat "in 4 movements ... 137 cm in all".) With the character not
/// drawn the view need not go where its head goes. To the seat as ever. Only when the character
/// itself bends to the wires (run 41: "it makes the camera do the hotwire dip even when the
/// hotwire doesn't need to happen": the engine off was the wrong sign; its own head low for
/// [`OWN_DIP_US`] is the sign now), one slow sink by [`OWN_DIP`] from the seat's place (vehicle
/// axes: ahead and down, towards the dash and well inside the cabin), held there whatever the
/// head does down there; when the engine starts or the head is up again, one slow rise to where
/// the view ends: the learnt seat, or for a model not ridden yet the head itself as it sits up,
/// so that nothing is left to correct. A car with its key, or one left off, has no dip.
/// It begins only once the view is in the seat's place and the character climbs no more. (A locked car had
/// it "in" half a second after the door opened and still outside, its head low for the climb: the sink
/// went to a place reckoned from there, and the view was held 71 cm beside the seat for the 12 s of
/// the hotwire, run 50.)
/// The sink and the rise go no faster than [`OWN_SPEED`] (m/s), their speed changing by
/// [`OWN_ACCEL`] (m/s2) at most, eased at both ends. Only the place: never the head's turn.
const OWN_DIP_US: u64 = 300_000;
const OWN_DIP: Vec3 = Vec3::new(0.0, 0.10, -0.16);
pub const OWN_SPEED: f32 = 0.25;
/// The car goes faster than this (m/s, a walk): getting in is over, whatever else is still waited for.
pub const ENTRY_DRIVES_MPS: f32 = 2.0;
pub const OWN_ACCEL: f32 = 0.5;
/// In the seat's place, for the sink to begin: this near it (m) and this slow (m/s).
const OWN_THERE_M: f32 = 0.03;
const OWN_THERE_MPS: f32 = 0.10;

/// The character climbs in no longer than this (us) after the game has it in the vehicle.
pub const CLIMB_US: u64 = 4_000_000;
/// A car's seat is this far (m) from its middle line (-0.35 to -0.39 in the rides seen), and the
/// character's own place so much higher (m) beside the car than in the seat (one getting in, run 50).
const SEAT_SIDE_M: f32 = 0.40;
const SEAT_DOWN_M: f32 = 0.16;

/// Where the character's own place will be once it sits, while it still climbs in from `root` (both the
/// vehicle's axes). `known`: where it was in the seat in an earlier ride in this model, if that is the
/// seat it climbs to (the same side, beside it). Else a car's usual seat on its side, as far ahead as it
/// is now. Nearer the middle than that it is its own place.
pub fn seat_ahead(root: Vec3, known: Option<Vec3>) -> Vec3 {
    let beside = |k: &Vec3| {
        let d = *k - root;
        k.x * root.x > 0.0 && d.y.abs() < 0.6 && d.z.abs() < 0.8 && libm::hypotf(d.x, d.y) < 1.4
    };
    if let Some(k) = known.filter(|k| k.is_finite()).filter(beside) {
        return k;
    }
    let out = (root.x.abs() - SEAT_SIDE_M).max(0.0);
    Vec3::new(
        root.x.clamp(-SEAT_SIDE_M, SEAT_SIDE_M),
        root.y,
        root.z - SEAT_DOWN_M * (out / 0.5).min(1.0),
    )
}

/// A typical seated head from the ped's own place (its axes, m), for a model not ridden yet: a
/// car's or a van's seat (settled eye points of the rides of 30 and 31-12-2026: y -0.27 to 0.04,
/// z 0.54 to 0.62).
pub const SEAT_USUAL: Vec3 = Vec3::new(0.0, -0.12, 0.58);

impl Entry {
    /// Getting in to `veh` begins: the view is at `from`.
    pub fn begin(from: Vec3, learnt: bool, now_us: u64, veh: usize) -> Entry {
        Entry {
            at: from,
            vel: Vec3::new(0.0, 0.0, 0.0),
            began: now_us,
            veh,
            last: now_us,
            learnt,
            released: 0,
            to_head: false,
            end: None,
            head: None,
            engine_since: 0,
            engine_off: false,
            dip: None,
            low_since: 0,
            up_since: 0,
            upright: false,
            moving: false,
            own: false,
            slow: false,
            climbs: false,
            keyed: false,
            holds: false,
            carried: None,
            goal: from,
            sat: None,
            usual: from,
            finished: false,
            dips: 0,
            moves: 0,
            most_step: 0.0,
            path: 0.0,
        }
    }

    /// (selfdrive.rs) The character does not sit as a driver does: the seat's place is the one that is given at
    /// each call, whatever the head does (which is not to be given meanwhile).
    pub fn hold(&mut self) {
        self.learnt = true;
        self.to_head = false;
        (self.head, self.end, self.sat, self.dip) = (None, None, None, None);
    }

    /// The view is in the seat's place, as of the last call.
    pub fn there(&self) -> bool {
        !self.climbs && (self.at - self.goal).length() < ENTRY_THERE_M
    }

    /// Where the view is to go, as of the last call.
    pub fn goal(&self) -> Vec3 {
        self.goal
    }

    /// (`veh_entry_path`) The way is the view's own: said once, as it begins.
    pub fn with_own(mut self, own: bool) -> Entry {
        self.own = own;
        self
    }

    /// One call of `dt` seconds. `usual`: the seat's usual place now; `head`: where the head
    /// bone has the eyes (`None`: not read); `engine`: it runs; `still`: the head has been still
    /// for a moment. Gives where the view is.
    pub fn step(
        &mut self,
        now_us: u64,
        dt: f32,
        usual: Vec3,
        head: Option<Vec3>,
        engine: bool,
        still: bool,
    ) -> Vec3 {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        let head = head.filter(|h| h.is_finite());
        self.head = match (self.head, head) {
            (Some(s), Some(h)) => Some(s + (h - s) * (1.0 - libm::expf(-dt / ENTRY_HEAD_TAU_S))),
            (s, h) => h.or(s),
        };
        self.last = now_us;
        self.usual = usual;
        let since = now_us.saturating_sub(self.began);
        if !engine {
            self.engine_since = 0;
            self.engine_off = true;
        } else if self.engine_since == 0 {
            self.engine_since = now_us.max(1);
        }
        // Bent down to the wires (the engine off, the head well under the seat's place, or
        // ahead of it and lower, and staying there): the view goes down with it once, to where
        // the head is then, and stays: looking at the character's own back from the upright
        // seat was worse (seen 31-12-2026). It does not go after every nod. Up again as soon as
        // the engine runs or the head is up. The dip of the head under the roof on the way in
        // is over sooner than [`ENTRY_DIP_US`].
        let low = |h: Vec3, k: f32| {
            let (down, ahead) = (usual.z - h.z, h.y - usual.y);
            down > ENTRY_LOW_M * k || (ahead > ENTRY_AHEAD_M * k && down > ENTRY_LOW_M * 0.4 * k)
        };
        // (To a side of the seat it turns the key, or looks at something: no seat's place.)
        let aside = |h: Vec3| (h.x - usual.x).abs() > SEAT_ASIDE_M;
        self.slow |= self.holds && self.own && (self.at - usual).length() < OWN_THERE_M;
        match (self.dip, self.head) {
            // (Carried: down once and up once, whatever the head does after.)
            (None, Some(h))
                if self.released == 0
                    && !engine
                    && !self.climbs
                    && !self.keyed
                    && !self.holds
                    && low(h, 1.0)
                    && !(self.carried.is_some() && self.dips > 0) =>
            {
                // (`veh_entry_path`) The view's own way: sooner, to a place beside the seat's, not
                // where the head is, and from the seat's place only.
                let after = if self.own { OWN_DIP_US } else { ENTRY_DIP_US };
                let (at, vel) = self.carried.unwrap_or((self.at, self.vel));
                let there = !self.own
                    || ((at - usual).length() < OWN_THERE_M && vel.length() < OWN_THERE_MPS);
                if self.low_since == 0 {
                    self.low_since = now_us.max(1);
                } else if there && now_us.saturating_sub(self.low_since) >= after {
                    self.dip = Some(h);
                    self.slow = self.own;
                    self.dips += 1;
                    self.up_since = 0;
                }
            }
            (None, _) => self.low_since = 0,
            (Some(_), h) => {
                let up = h.is_none_or(|h| !low(h, 0.5));
                if !up {
                    self.up_since = 0;
                } else if self.up_since == 0 {
                    self.up_since = now_us.max(1);
                }
                if engine
                    || (up && now_us.saturating_sub(self.up_since) >= ENTRY_UP_US)
                    || since >= ENTRY_MOST_US
                {
                    self.dip = None;
                    self.low_since = 0;
                }
            }
        }
        // (Still only counts with the engine running a moment: bent down to the wires the head
        // is still too, and sits up as the engine starts. Longer if the engine was seen off: a
        // seat was learnt 5 s in from a head still on its way up, 5 to 10 cm low.)
        let runs = self.runs(now_us);
        if self.released == 0
            && self.dip.is_none()
            && ((runs && still && !self.climbs && since >= ENTRY_LEAST_US)
                || (still && since >= ENTRY_OFF_US)
                || since >= ENTRY_MOST_US)
        {
            self.released = now_us.max(1);
            self.upright = runs;
            // (A learnt place is kept as it is, and nothing moves, unless the head is far from
            // it: from one ride to the next the same model's settled head was 11 cm to a side
            // and 1 cm in height from the learnt one, and going over to it was a second
            // movement, seen 31-12-2026.)
            self.to_head = self.head.is_some_and(|h| {
                (!self.learnt && (self.carried.is_none() || (h - usual).length() > ENTRY_NEAR_M))
                    || (h - usual).length() > ENTRY_FAR_M
                    || (h.z - usual.z).abs() > ENTRY_FAR_UP_M
            });
            // (Let go by the time alone, the head not still: it is no place to go to. Nor is one
            // still bent to the wires, for a view that goes its own way.)
            self.end = head
                .or(self.head)
                .filter(|h| self.to_head && still && !(self.own && (low(*h, 0.5) || aside(*h))));
            self.to_head = self.end.is_some();
        }
        if still && engine && !self.climbs && !self.learnt && self.sat.is_none() {
            // (The head itself: the smoothed one is still up to 6 cm behind it, on its way in.)
            self.sat = head.filter(|h| !low(*h, 0.5) && !(self.own && aside(*h)));
        }
        let to = match (self.dip, self.head) {
            // (From the seat's place as it is now.)
            (Some(_), _) if self.own => usual + OWN_DIP,
            (Some(d), _) => d,
            (None, _) if self.to_head => self.end.unwrap_or(usual),
            // (Carried: not after every move of a head that sits down yet.)
            (None, _) if self.carried.is_some() => self
                .sat
                .filter(|s| !self.learnt && (*s - usual).length() > ENTRY_NEAR_M)
                .unwrap_or(usual),
            // (`veh_entry_path`) A seat not learnt yet: with the engine running the view goes
            // to the head as it sits up, in the one movement, and is there when it is let go.
            (None, Some(h))
                if self.own && engine && !self.climbs && !self.learnt && !low(h, 0.5) =>
            {
                h
            }
            _ => usual,
        };
        if !to.is_finite() || !self.at.is_finite() {
            return self.at;
        }
        // The speed it should have from here: no more than the limit, than what still stops in
        // time at well under the limit of its change, and than what eases in at the end. The
        // speed it has goes to that one no faster than the limit.
        self.goal = to;
        if let Some((at, vel)) = self.carried.filter(|c| c.0.is_finite() && c.1.is_finite()) {
            let step = at - self.at;
            self.at = at;
            self.vel = vel;
            self.went(step);
            return self.at;
        }
        let left = to - self.at;
        let far = left.length();
        let (speed, accel) = if self.own && self.slow {
            (OWN_SPEED, OWN_ACCEL)
        } else {
            (ENTRY_SPEED, ENTRY_ACCEL)
        };
        let want = if far > 1e-5 {
            let v = speed
                .min(ENTRY_RATE * far)
                .min(libm::sqrtf(2.0 * 0.6 * accel * far));
            left * (v / far)
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        if dt > 0.0 {
            let change = want - self.vel;
            // (Going over to the slow part it may still be fast: it slows down as gently.)
            let most = accel.max(if self.vel.length() > speed {
                ENTRY_ACCEL
            } else {
                0.0
            }) * dt;
            let c = change.length();
            self.vel = self.vel
                + if c > most {
                    change * (most / c)
                } else {
                    change
                };
        }
        let step = self.vel * dt;
        self.at = self.at + step;
        self.went(step);
        self.at
    }

    /// The engine has run long enough for a still head to count as sitting.
    fn runs(&self, now_us: u64) -> bool {
        self.engine_since != 0
            && now_us.saturating_sub(self.engine_since.max(self.began))
                >= if self.engine_off {
                    ENTRY_STARTED_US
                } else {
                    ENTRY_ENGINE_US
                }
    }

    /// The character sits (`head`: where that has the eyes as it came to rest in the seat; never the
    /// head of this one call, which may turn the key: run 52), or the car drives: it is over now, and
    /// what is left of the way goes away by degrees, in the car's own axes (doorway.rs). Only for a
    /// view that goes by itself: else the picture would be at the seat in one step.
    pub fn finish(&mut self, now_us: u64, head: Option<Vec3>) {
        if self.finished || self.carried.is_none() {
            return;
        }
        self.finished = true;
        self.dip = None;
        if self.released == 0 {
            self.released = now_us.max(1);
            self.upright = self.runs(now_us);
        }
        // (As when it is let go by itself: a learnt seat stays unless the head is far from it.)
        let (usual, learnt) = (self.usual, self.learnt);
        self.goal = head
            .or(self.end)
            .or(self.sat)
            .filter(|h| h.is_finite())
            .filter(|h| {
                let far = (*h - usual).length();
                far > SEAT_WRONG_M
                    || (h.z - usual.z).abs() > ENTRY_FAR_UP_M
                    || (!learnt && far > ENTRY_NEAR_M)
            })
            .unwrap_or(usual);
    }

    /// Whether it was ended at once.
    pub fn was_finished(&self) -> bool {
        self.finished
    }

    /// For the log: one call's step.
    fn went(&mut self, step: Vec3) {
        let moving = self.vel.length()
            > if self.moving {
                ENTRY_MOVING * 0.5
            } else {
                ENTRY_MOVING
            };
        if moving && !self.moving {
            self.moves += 1;
        }
        self.moving = moving;
        self.most_step = self.most_step.max(step.length());
        self.path += step.length();
    }

    /// It still goes on at `now_us` for the vehicle `veh`: the same vehicle, and stepped a
    /// moment ago. One left without its steps (the view from behind, VR off, a cutscene, another
    /// vehicle) is not gone on with later: where it had the view is nowhere by then.
    pub fn goes_on(&self, veh: usize, now_us: u64) -> bool {
        self.veh == veh && now_us.saturating_sub(self.last) <= ENTRY_STALE_US
    }

    /// The game stood still (its menu, the crash's shot) for `us`: that time does not count.
    pub fn paused(&mut self, us: u64) {
        self.began += us;
        self.last += us;
        if self.engine_since != 0 {
            self.engine_since += us;
        }
        if self.released != 0 {
            self.released += us;
        }
    }

    /// Where the view is.
    #[cfg(test)]
    pub fn at(&self) -> Vec3 {
        self.at
    }

    /// Where the eye point is to be once it is over. Carried: where it was going, also if it was not
    /// there when the time was up (what is left goes away by degrees, doorway.rs). So once the head
    /// was seen to sit, the seat is never further from it than the limits above.
    pub fn rest(&self) -> Vec3 {
        if self.carried.is_some() && self.goal.is_finite() {
            self.goal
        } else {
            self.at
        }
    }

    /// Over: let go and at rest where it goes. The seat's own rules take it from here.
    pub fn over(&self, now_us: u64) -> bool {
        if self.finished {
            return true;
        }
        let since = now_us.saturating_sub(self.released);
        if self.released != 0 && since >= ENTRY_LATE_US {
            return true;
        }
        self.released != 0
            && since >= ENTRY_AFTER_US
            && self.vel.length() < ENTRY_SLOW
            // (Carried: once it is there. It goes by itself, and may have yet to begin.)
            && (self.carried.is_none() || (self.goal - self.at).length() < ENTRY_THERE_M)
            && (!self.to_head
                || self
                    .end
                    .is_none_or(|h| (h - self.at).length() < ENTRY_THERE_M))
    }

    /// The head it ended at sat upright: the engine had run long enough when it was let go, and
    /// the place is no lower than a seat can be. Only such a place is learnt for the model.
    pub fn may_learn(&self) -> bool {
        self.upright && self.at_head()
    }

    /// Whether the place it ended at is the head's own.
    pub fn at_head(&self) -> bool {
        self.released != 0
            && self
                .head
                .is_some_and(|h| (h - self.rest()).length() < ENTRY_NEAR_M)
    }
}

/// Where the view is when getting in begins (the ped's axes): where the picture already is if
/// the head was being followed (a seat pending while still on foot), else where the camera is
/// attached, else the head's eye point, else the fixed one.
pub fn entry_from(
    followed: Option<Vec3>,
    attached: Option<Vec3>,
    head: Option<Vec3>,
    base: Vec3,
) -> Vec3 {
    let ok = |p: &Vec3| p.is_finite();
    followed
        .filter(ok)
        .or(attached.filter(ok))
        .or(head.filter(ok))
        .unwrap_or(base)
}

/// A settled head this far (m) from the learnt seat does not improve it.
const SEAT_IMPROVE_M: f32 = 0.15;
/// A seat is learnt no lower than this much (m) under the typical one, nor this much higher.
pub const SEAT_SANE_M: f32 = 0.12;

/// Whether a place (the ped's axes) can be a seat's settled head: finite and near the typical
/// height ([`SEAT_USUAL`]; a bus sits 12 cm higher).
pub fn seat_sane(place: Vec3) -> bool {
    place.is_finite()
        && place.z > SEAT_USUAL.z - SEAT_SANE_M
        && place.z < SEAT_USUAL.z + SEAT_SANE_M * 2.0
}

/// (`veh_seat_steady`) A head further than this (m) to a side of the seat's middle is bent over, and
/// no seat is learnt from it (run 45: 7 cm to the side and 8 cm ahead of where it sat later, and the
/// next getting in went there). Seen at rest: -0.02 to 0.02, once 0.05.
pub const SEAT_ASIDE_M: f32 = 0.055;
/// Looks at the head at rest (one every two seconds) whose middle counts, and how well the middle half of
/// them must agree (m).
pub const SEAT_LOOKS: usize = 7;
const SEAT_ALIKE_M: f32 = 0.025;

/// (`veh_seat_steady`) Where the head rests in this ride: the middle of the looks at it, axis by axis,
/// so that neither a look down at the wires nor a lean into a bend counts.
#[derive(Clone, Copy, Debug)]
pub struct Rests {
    got: [Vec3; SEAT_LOOKS],
    many: usize,
}

impl Rests {
    pub const NEW: Rests = Rests {
        got: [Vec3::new(0.0, 0.0, 0.0); SEAT_LOOKS],
        many: 0,
    };

    /// One more look; the middle of the last [`SEAT_LOOKS`] when they agree.
    pub fn look(&mut self, place: Vec3) -> Option<Vec3> {
        if !seat_sane(place) || place.x.abs() > SEAT_ASIDE_M {
            return None;
        }
        self.got[self.many % SEAT_LOOKS] = place;
        self.many += 1;
        if self.many < SEAT_LOOKS {
            return None;
        }
        let middle = |of: fn(&Vec3) -> f32| {
            let mut v = [0f32; SEAT_LOOKS];
            for (v, p) in v.iter_mut().zip(&self.got) {
                *v = of(p);
            }
            v.sort_unstable_by(f32::total_cmp);
            let wide = v[SEAT_LOOKS * 3 / 4] - v[SEAT_LOOKS / 4];
            (wide <= SEAT_ALIKE_M).then_some(v[SEAT_LOOKS / 2])
        };
        Some(Vec3::new(
            middle(|p| p.x)?,
            middle(|p| p.y)?,
            middle(|p| p.z)?,
        ))
    }
}

/// The seats learnt: where the settled head has the eye point (the ped's axes) by vehicle model.
#[derive(Clone, Copy, Debug)]
pub struct Seats {
    known: [(usize, Vec3); Seats::N],
    next: usize,
}

impl Seats {
    const N: usize = 16;
    pub const NEW: Seats = Seats {
        known: [(0, Vec3::new(0.0, 0.0, 0.0)); Seats::N],
        next: 0,
    };

    pub fn of(&self, model: usize) -> Option<Vec3> {
        self.known
            .iter()
            .find(|(m, _)| *m == model && model != 0)
            .map(|(_, p)| *p)
    }

    /// Later in the ride, from a head that sits still with the engine running: the learnt place
    /// goes a tenth of the way to it (for the next time of getting in; the view is not moved).
    /// Not from one far from it (a look back, a lean out of the window).
    pub fn improve(&mut self, model: usize, place: Vec3) {
        if model == 0 || !place.is_finite() {
            return;
        }
        if let Some(k) = self.known.iter_mut().find(|(m, _)| *m == model) {
            if (place - k.1).length() < SEAT_IMPROVE_M {
                k.1 = k.1 + (place - k.1) * 0.1;
            }
        }
    }

    /// (`veh_seat_steady`) As `improve`, for the seat's height; where it is ahead and to a side is the
    /// middle of this ride's looks (`middle`), half of the way each time.
    pub fn steady(&mut self, model: usize, place: Vec3, middle: Option<Vec3>) {
        if model == 0 || !place.is_finite() {
            return;
        }
        match (self.known.iter_mut().find(|(m, _)| *m == model), middle) {
            (Some(k), middle) => {
                if (place - k.1).length() < SEAT_IMPROVE_M {
                    k.1.z += (place.z - k.1.z) * 0.1;
                }
                if let Some(m) = middle {
                    k.1.x += (m.x - k.1.x) * 0.5;
                    k.1.y += (m.y - k.1.y) * 0.5;
                }
            }
            (None, Some(m)) => self.learn(model, m),
            (None, None) => {}
        }
    }

    /// (`veh_seat_steady`) The head where a getting in ended: a new model is learnt from it if it
    /// sits in the middle of the seat; of one known only the height is (the rest is `steady`'s).
    pub fn sat(&mut self, model: usize, place: Vec3) -> bool {
        let known = self.of(model);
        let aside = place.x.abs() > SEAT_ASIDE_M;
        match known {
            None if aside => return false,
            None => self.learn(model, place),
            Some(k) => self.learn(model, Vec3::new(k.x, k.y, place.z)),
        }
        true
    }

    /// (Not the model's but one vehicle's place.) Not known any more.
    pub fn forget(&mut self, key: usize) {
        for k in self.known.iter_mut().filter(|(m, _)| *m == key) {
            k.0 = 0;
        }
    }

    /// The newest sixteen models are kept.
    pub fn learn(&mut self, model: usize, place: Vec3) {
        if model == 0 || !place.is_finite() {
            return;
        }
        if let Some(k) = self.known.iter_mut().find(|(m, _)| *m == model) {
            k.1 = place;
        } else {
            self.known[self.next] = (model, place);
            self.next = (self.next + 1) % Seats::N;
        }
    }
}

/// The engine runs (the timer's word), for the per-call update.
static ENGINE_ON: AtomicBool = AtomicBool::new(false);

pub fn set_engine_on(on: bool) {
    ENGINE_ON.store(on, Ordering::Relaxed);
}

pub fn engine_on() -> bool {
    ENGINE_ON.load(Ordering::Relaxed)
}

/// Seated this long (us) with no seat change pending before the headset's place is taken as
/// the seat's zero.
pub const SEAT_SETTLE_US: u64 = 600_000;
/// A camera moving this far (m) between two frames counts as a jump (for the log).
pub const JUMP_M: f32 = 0.25;

/// When the cockpit view goes on or off the view's heading jumps (often by more than 100
/// degrees): the host fades to black for this long (us), and the old view is held for the first
/// part of it, while the picture darkens (`veh_fade`, host 0.5.5).
pub const FADE_US: u64 = 320_000;
pub const HOLD_US: u64 = 120_000;
static FADE_UNTIL: AtomicU64 = AtomicU64::new(0);

/// A fade to black starts now.
pub fn start_fade(now_us: u64) {
    FADE_UNTIL.store(now_us + FADE_US, Ordering::Relaxed);
}

/// The host is to keep the picture dark now.
pub fn fading(now_us: u64) -> bool {
    now_us < FADE_UNTIL.load(Ordering::Relaxed)
}

/// (`veh_entry_arms`, run 38: "we should hide the IK hands/arms temporarily since they're busy
/// starting the car") Getting into a vehicle the arms are the character's own, whatever the view:
/// from the first sign after a press of the enter button on foot (the game's task of getting in
/// runs, pedask.rs `ENTERING`: from the walk to the door on; run 38: it is over as the character
/// is in, a theft's too) until the character sits upright in the seat ([`SeatSign`]; before run
/// 41: as it drives for 1 s, which waited for the engine) (lib.rs
/// says when: the engine runs, or it is a passenger). Given up at the door (the task ends) it is
/// over at once. In the seat no task tells the wires of a hotwire from sitting there (46, 153
/// and 156 run with the engine on too; that hotwire took 5.3 s): with the engine still off it
/// ends after [`ARMS_SEAT_US`] ([`ARMS_WIRES_US`] while the head is seen bent to them), and whatever happens after [`ARMS_MOST_US`] at the door or in
/// the seat. If the task cannot be asked, it begins in the seat.
const ARMS_PRESS_US: u64 = 8_000_000;
const ARMS_SEAT_US: u64 = 10_000_000;
/// Still bent to the wires by then, it goes on until this long (us) in the seat.
const ARMS_WIRES_US: u64 = 15_000_000;
/// A bend to the wires this long (us) after it sat is the same getting in, while the engine has
/// not run since (the player says when the car is started), and this many times in a ride.
const ARMS_BEND_US: u64 = 30_000_000;
const ARMS_BENDS: u8 = 3;
const ARMS_MOST_US: u64 = 25_000_000;
/// (Run 43, a car taken from its driver: "I was driving for a second or two before they showed
/// up".) The player drives ([`driving_now`]) with the character not bent, for this long (us): it
/// is over, whatever the game's task says.
const ARMS_DRIVE_US: u64 = 100_000;
/// Driving: the gas, the brake or the steering pushed this far, or the vehicle this fast (m/s).
const DRIVE_PEDAL: f32 = 0.15;
const DRIVE_STICK: f32 = 0.30;
const DRIVE_MPS: f32 = 1.5;

/// Whether the player drives: one of the inputs is given, or the vehicle moves under them.
pub fn driving_now(gas: f32, brake: f32, steer: f32, speed: f32) -> bool {
    gas >= DRIVE_PEDAL || brake >= DRIVE_PEDAL || steer.abs() >= DRIVE_STICK || speed >= DRIVE_MPS
}
/// Calls further apart than this (us) are not one getting in.
const ARMS_GAP_US: u64 = 1_000_000;

/// How it ended ([`EntryArms::take`]).
pub const ARMS_SEATED: u8 = 1;
pub const ARMS_GIVEN_UP: u8 = 2;
pub const ARMS_ENGINE_OFF: u8 = 3;
pub const ARMS_LONG: u8 = 4;
pub const ARMS_OUT: u8 = 5;
pub const ARMS_DRIVES: u8 = 6;

pub fn arms_end_word(end: u8) -> &'static str {
    match end {
        ARMS_SEATED => "until the character sat as it drives",
        ARMS_GIVEN_UP => "until getting in was given up at the door",
        ARMS_ENGINE_OFF => {
            "until 10 s (15 s bent to the wires) in the seat without sitting upright"
        }
        ARMS_LONG => "until it took too long (25 s)",
        ARMS_OUT => "until the character was out again",
        ARMS_DRIVES => "until the player drove off",
        _ => "-",
    }
}

/// (Run 41: "the hands show up way too late, they should show up as soon as I'm seated. I get
/// in my personal car and don't hit start yet ... I should see my hands at this point".) The
/// engine was the wrong sign of sitting. This is the character's own: its head (the ped's axes,
/// read though it is not drawn) upright at the seat's place for [`SIT_US`]. The seat's place is
/// the one learnt for the model; for a model not ridden yet, where the head first stays still
/// for [`SIT_US`]. Bent: the head down or ahead and down from that place for [`BEND_US`] (the
/// wires), until it is up again.
///
/// (Run 42, a hotwire in a model not ridden yet: the character was drawn again 1.9 s after it was
/// in, and not put away for the wires, though the view's own way (`Entry`) did see it bend. Such
/// a head, still down at the wires, had been taken for the seat's place.) For a model not ridden
/// yet a head that is bent seen from a typical seat ([`SEAT_USUAL`]) is at the wires, not in the
/// seat: in a car, until the engine has run for [`RISE_US`] (then it is a low seat).
pub const SIT_US: u64 = 400_000;
/// (Run 44, the own car: "still a little too much delay for the hands appearing": drawn 1.0 to
/// 1.1 s after the character was in, of which the game's task took 0.7 to 0.9 s.) Where no hotwire
/// can come ([`SeatSign::quick`]) and the seat's place is known it sits after this long, and
/// within this (m) of it.
const SIT_QUICK_US: u64 = 120_000;
const SIT_QUICK_M: f32 = 0.15;
const BEND_US: u64 = 150_000;
const RISE_US: u64 = 2_500_000;
/// Upright is no further than this (m) from the seat's place; still is within this (m).
const SIT_NEAR_M: f32 = 0.25;
const SIT_STILL_M: f32 = 0.03;
/// Further than this (m) from the seat's place the character is still on its way in, also when
/// the player drives already ([`SeatSign::clear`]).
const SIT_CLEAR_M: f32 = 0.40;

#[derive(Clone, Copy, Debug)]
pub struct SeatSign {
    place: Option<Vec3>,
    still_at: Vec3,
    still_us: u64,
    up_us: u64,
    low_us: u64,
    low: bool,
    /// Since when (us) the engine is seen running (0: it is not).
    engine_us: u64,
    last_us: u64,
    clear: bool,
    /// Where the head last came to rest upright, and when it was last seen there (us).
    rest: Option<(Vec3, u64)>,
    /// No hotwire can come: this very vehicle was sat in before with its engine off and nothing
    /// bent to its wires, or its engine ran when the character got in (lib.rs says it at each
    /// call).
    pub quick: bool,
}

impl SeatSign {
    pub const NEW: SeatSign = SeatSign {
        place: None,
        still_at: Vec3::new(0.0, 0.0, 0.0),
        still_us: 0,
        up_us: 0,
        low_us: 0,
        low: false,
        engine_us: 0,
        last_us: 0,
        clear: false,
        rest: None,
        quick: false,
    };

    /// In the seat and not bent at all at the last call, still or not: nothing of a body bent to
    /// the wires, or half way through the door, would be seen.
    pub fn clear(&self) -> bool {
        self.clear
    }

    /// For the log: where the head last stayed (within [`SIT_STILL_M`]), and the seat's place.
    pub fn told(&self) -> (Vec3, Option<Vec3>) {
        (self.still_at, self.place)
    }

    /// Where the head last came to rest upright, if it still was there after `since` (us) and that can be
    /// a seat's place: not one to a side. (At the end of a getting in the head itself may be anywhere. Run
    /// 52: the engine had just started, the head was 9 cm to the right, 9 ahead and 3 down, which still
    /// counts as upright, and the eyes were put there.)
    pub fn rested(&self, since: u64) -> Option<Vec3> {
        self.rest
            .filter(|(p, at)| *at > since && seat_sane(*p) && p.x.abs() <= SEAT_ASIDE_M)
            .map(|(p, _)| p)
    }

    fn bent(h: Vec3, p: Vec3, k: f32) -> bool {
        let (down, ahead) = (p.z - h.z, h.y - p.y);
        down > ENTRY_LOW_M * k || (ahead > ENTRY_AHEAD_M * k && down > ENTRY_LOW_M * 0.4 * k)
    }

    /// One call in a vehicle: the head (`None`: not in one, or not read) and the model's learnt
    /// seat; `car`: it is one (not a bike, whose rider leans ahead anyway); `engine`: it runs.
    /// Gives (sits upright, bent to the wires).
    pub fn step(
        &mut self,
        now_us: u64,
        head: Option<Vec3>,
        learnt: Option<Vec3>,
        car: bool,
        engine: bool,
    ) -> (bool, bool) {
        let gap = self.last_us != 0 && now_us.saturating_sub(self.last_us) > ARMS_GAP_US;
        let Some(h) = head.filter(|h| h.is_finite() && !gap) else {
            *self = SeatSign::NEW;
            self.last_us = if head.is_some() { now_us.max(1) } else { 0 };
            return (false, false);
        };
        self.last_us = now_us.max(1);
        if self.still_us == 0 || (h - self.still_at).length() > SIT_STILL_M {
            self.still_at = h;
            self.still_us = now_us.max(1);
        }
        if !engine {
            self.engine_us = 0;
        } else if self.engine_us == 0 {
            self.engine_us = now_us.max(1);
        }
        let learnt = learnt.filter(|p| p.is_finite());
        let wires = car
            && learnt.is_none()
            && (self.engine_us == 0 || now_us.saturating_sub(self.engine_us) < RISE_US)
            && Self::bent(h, SEAT_USUAL, 1.0);
        if learnt.is_some() {
            self.place = learnt;
        } else if self.place.is_none() && !wires && now_us.saturating_sub(self.still_us) >= SIT_US {
            // (It has sat there that long already.)
            self.place = Some(h);
            self.up_us = self.still_us;
        }
        let bent = |k: f32| self.place.is_some_and(|p| Self::bent(h, p, k));
        let (low, half) = (wires || bent(1.0), wires || bent(0.5));
        if !low {
            self.low_us = 0;
        } else if self.low_us == 0 {
            self.low_us = now_us.max(1);
        } else if now_us.saturating_sub(self.low_us) >= BEND_US {
            self.low = true;
        }
        let seat = self.place.or(car.then_some(SEAT_USUAL));
        self.clear = !half && !self.low && seat.is_none_or(|p| (h - p).length() <= SIT_CLEAR_M);
        let (near, long) = if self.quick && learnt.is_some() {
            (SIT_QUICK_M, SIT_QUICK_US)
        } else {
            (SIT_NEAR_M, SIT_US)
        };
        let up = !half && self.place.is_some_and(|p| (h - p).length() <= near);
        if !up {
            self.up_us = 0;
        } else if self.up_us == 0 {
            self.up_us = now_us.max(1);
        }
        let sat = self.up_us != 0 && now_us.saturating_sub(self.up_us) >= long;
        if sat {
            self.low = false;
        }
        if !half && !self.low && now_us.saturating_sub(self.still_us) >= SIT_US {
            self.rest = Some((self.still_at, now_us));
        }
        (sat, self.low)
    }
}

/// What [`EntryArms::step`] is told at each call.
#[derive(Clone, Copy, Debug)]
pub struct ArmsSeen {
    /// The enter button is down (asked on foot only).
    pub pressed: bool,
    /// In a vehicle (the game's word).
    pub inside: bool,
    /// The game's task of getting into a vehicle runs (false: not, or it cannot be asked).
    pub task: bool,
    /// The character sits upright in the seat ([`SeatSign`]) with the task over.
    pub settled: bool,
    /// The character is bent to the wires ([`SeatSign`]) with the engine off.
    pub low: bool,
    /// The engine runs.
    pub engine: bool,
    /// The head is upright in the seat, whatever the task says (for the log).
    pub upright: bool,
    /// The player drives ([`driving_now`]), the engine on and the character not bent
    /// ([`SeatSign::clear`]).
    pub drives: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct EntryArms {
    /// 0: nothing, 1: pressed (waiting for a sign), 2: getting in (the arms are the game's).
    state: u8,
    was_pressed: bool,
    press_us: u64,
    since_us: u64,
    in_us: u64,
    last_us: u64,
    /// When it last ended seated (us; 0: not in this ride, or the engine has run since): a bend
    /// to the wires within [`ARMS_BEND_US`] of that is the same getting in, and it goes on until
    /// it sits up. And how many of those there were in this ride.
    sat_us: u64,
    bends: u8,
    /// Since when the player drives (us; 0: not now).
    drive_us: u64,
    /// For the log: when in this getting in the head was first upright, the task first over and
    /// the player first drove (us; 0: not yet).
    first: [u64; 3],
    done: Option<(u64, u8)>,
}

impl EntryArms {
    pub const NEW: EntryArms = EntryArms {
        state: 0,
        was_pressed: false,
        press_us: 0,
        since_us: 0,
        in_us: 0,
        last_us: 0,
        sat_us: 0,
        bends: 0,
        drive_us: 0,
        first: [0; 3],
        done: None,
    };

    /// The game's task is to be asked (only after a press).
    pub fn asks(&self) -> bool {
        self.state != 0
    }

    /// For the log: how long after the character was in (us) its head was upright, the game's
    /// task was over and the player drove (`None`: not by the end).
    pub fn waits(&self) -> [Option<u64>; 3] {
        self.first
            .map(|t| (t != 0).then(|| t.saturating_sub(self.in_us)))
    }

    /// It bends to the wires after it had sat.
    pub fn bent_again(&self) -> bool {
        self.state == 2 && self.bends > 0
    }

    /// One that ended, once: how long the arms were the game's (us), and how it ended.
    pub fn take(&mut self) -> Option<(u64, u8)> {
        self.done.take()
    }

    fn end(&mut self, end: u8, now_us: u64) {
        self.done = Some((now_us.saturating_sub(self.since_us), end));
        self.state = 0;
    }

    /// One call at `now_us`: whether the arms are the game's now.
    pub fn step(&mut self, s: ArmsSeen, now_us: u64) -> bool {
        let gap = self.last_us != 0 && now_us.saturating_sub(self.last_us) > ARMS_GAP_US;
        self.last_us = now_us.max(1);
        if gap {
            self.state = 0;
        }
        if gap || !s.inside {
            self.sat_us = 0;
            self.bends = 0;
        } else if s.engine {
            self.sat_us = 0;
        }
        // (Out of a vehicle with the button still down is no press.)
        let edge = s.pressed && !self.was_pressed && !s.inside;
        self.was_pressed = s.pressed || s.inside;
        let since = |t: u64| now_us.saturating_sub(t);
        if !(s.inside && s.drives) {
            self.drive_us = 0;
        } else if self.drive_us == 0 {
            self.drive_us = now_us.max(1);
        }
        let seat_us = if s.low { ARMS_WIRES_US } else { ARMS_SEAT_US };
        match self.state {
            0 => {
                if edge {
                    self.state = 1;
                    self.press_us = now_us;
                } else if s.low
                    && self.sat_us != 0
                    && since(self.sat_us) < ARMS_BEND_US
                    && self.bends < ARMS_BENDS
                {
                    // It sat for a moment and bends to the wires now: still getting in.
                    self.state = 2;
                    self.first = [0; 3];
                    self.bends += 1;
                    self.sat_us = 0;
                    self.since_us = now_us;
                    self.in_us = now_us.max(1);
                }
            }
            1 => {
                if s.task || s.inside {
                    self.state = 2;
                    self.first = [0; 3];
                    self.since_us = now_us;
                    self.in_us = if s.inside { now_us.max(1) } else { 0 };
                } else if since(self.press_us) > ARMS_PRESS_US {
                    self.state = 0;
                }
            }
            _ => {
                if !s.inside {
                    if self.in_us != 0 {
                        self.end(ARMS_OUT, now_us);
                    } else if !s.task {
                        self.end(ARMS_GIVEN_UP, now_us);
                    } else if since(self.since_us) > ARMS_MOST_US {
                        self.end(ARMS_LONG, now_us);
                    }
                } else {
                    if self.in_us == 0 {
                        self.in_us = now_us.max(1);
                    }
                    let signs = [s.upright, !s.task, s.drives];
                    for (t, _) in self
                        .first
                        .iter_mut()
                        .zip(signs)
                        .filter(|(t, on)| *on && **t == 0)
                    {
                        *t = now_us.max(1);
                    }
                    if s.settled {
                        self.end(ARMS_SEATED, now_us);
                        self.sat_us = now_us.max(1);
                    } else if self.drive_us != 0 && since(self.drive_us) >= ARMS_DRIVE_US {
                        self.end(ARMS_DRIVES, now_us);
                    } else if !s.task && since(self.in_us) > seat_us {
                        self.end(ARMS_ENGINE_OFF, now_us);
                    } else if since(self.in_us) > ARMS_MOST_US {
                        self.end(ARMS_LONG, now_us);
                    }
                }
            }
        }
        self.state == 2
    }
}

/// (`veh_entry_unseen`) The hook says at each call whether the character is getting into a
/// vehicle seen with the player's own eyes ([`EntryArms`]); the timer, which may change the
/// character's alpha, reads it. It counts only while the hook's calls go on: a scene, VR off or
/// a mod that is gone leave it to lapse, and the character is drawn again.
static UNSEEN_US: AtomicU64 = AtomicU64::new(0);
const UNSEEN_FRESH_US: u64 = 400_000;

pub fn set_entry_unseen(on: bool, now_us: u64) {
    UNSEEN_US.store(if on { now_us.max(1) } else { 0 }, Ordering::Relaxed);
}

pub fn entry_unseen(now_us: u64) -> bool {
    let t = UNSEEN_US.load(Ordering::Relaxed);
    t != 0 && now_us.saturating_sub(t) < UNSEEN_FRESH_US
}

/// (`arms_in_vehicle`, run 39: "maybe we make the hands toggle grip with the grip buttons ...
/// Proximity is annoying") One hand's grip in a vehicle: a short press (closed and open again
/// within [`TAP_US`]) lets the hand go to its controller, the next one puts it back on the wheel,
/// wherever the hand is. A grip that stays closed does neither (the host's wheel held to steer by
/// hand); no gun comes of it (run 43: the game's own button has the weapons). A grip already closed when the ride begins, or pressed where it may not
/// count (the VR menu, the hand with the gun), changes nothing.
pub const TAP_US: u64 = 350_000;
const TAP_ON: f32 = 0.6;
const TAP_OFF: f32 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct HandTap {
    free: bool,
    /// The grip was seen open in this ride; since when it is closed (0: it is not), and whether
    /// that press may count.
    seen_open: bool,
    closed_us: u64,
    counts: bool,
}

impl HandTap {
    /// A ride begins: the hand is on the wheel.
    pub const NEW: HandTap = HandTap {
        free: false,
        seen_open: false,
        closed_us: 0,
        counts: false,
    };

    /// The hand follows its controller.
    pub fn free(&self) -> bool {
        self.free
    }

    /// One call in a vehicle: the grip (0 to 1; `None`: not told), and whether a press may
    /// count now. Whether the hand is free.
    pub fn step(&mut self, grip: Option<f32>, may: bool, now_us: u64) -> bool {
        let Some(g) = grip.filter(|g| g.is_finite()) else {
            // (A controller that is gone presses nothing.)
            self.closed_us = 0;
            return self.free;
        };
        if self.closed_us == 0 {
            if g >= TAP_ON {
                self.closed_us = now_us.max(1);
                self.counts = may && self.seen_open;
            } else if g <= TAP_OFF {
                self.seen_open = true;
            }
        } else if g <= TAP_OFF {
            if self.counts && may && now_us.saturating_sub(self.closed_us) <= TAP_US {
                self.free = !self.free;
            }
            self.closed_us = 0;
            self.seen_open = true;
        } else if !may {
            self.counts = false;
        }
        self.free
    }
}

/// (0.9.192, host 0.5.63 `wheel_two_hands`) VRG1 flag: the player drives a car and the left
/// controller is where the steering wheel is: its grip closed there takes the wheel, not the gun.
pub const GAME_AT_WHEEL: u32 = 1 << 30;
/// Where that is, from the seat's eye point (vehicle axes, m): to each side, how far ahead, and
/// how far below the eyes. The window (the gun's place) and the lap are out of it.
const WHEEL_SIDE_M: f32 = 0.37;
const WHEEL_AHEAD_M: [f32; 2] = [0.18, 0.80];
const WHEEL_UP_M: [f32; 2] = [-0.60, -0.08];
/// Once in it, this much further out still counts (m).
const WHEEL_KEEP_M: f32 = 0.04;
/// (0.9.193) This high (m from the eyes) a hand is on the rim only near the middle and well ahead:
/// to the side or nearer it aims from the window (on a real Quest the grip took the wheel).
const RAISED_M: f32 = -0.22;
const RAISED_SIDE_M: f32 = 0.28;
const RAISED_AHEAD_M: f32 = 0.26;
/// A lorry's wheel is wider, lower and flatter than a car's: the place grows to hold the game's
/// own hands with this much round them (m: to the side, nearer, below) ...
const WHEEL_ROUND_M: [f32; 3] = [0.08, 0.08, 0.14];
/// ... and never further than this (m), so that the window and the lap stay out of it. A hand of
/// the game's that is itself beyond [`OWN_SIDE_M`] or [`OWN_LOW_M`] (on the door, on the lap or
/// the gear lever) does not count.
const WHEEL_MOST_M: [f32; 3] = [0.42, 0.10, -0.74];
const OWN_SIDE_M: f32 = 0.40;
const OWN_LOW_M: f32 = -0.60;
/// The word counts while the hook calls go on (us).
const WHEEL_FRESH_US: u64 = 350_000;
static AT_WHEEL_US: AtomicU64 = AtomicU64::new(0);

/// How far the wheel's place goes in this vehicle: to each side, the nearest, the lowest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    side: f32,
    near: f32,
    low: f32,
}

impl Place {
    pub const CAR: Self = Self {
        side: WHEEL_SIDE_M,
        near: WHEEL_AHEAD_M[0],
        low: WHEEL_UP_M[0],
    };

    /// Grown to hold the game's own hands (from the seat's eye point, vehicle axes), which are on
    /// the wheel while they are the game's.
    pub fn with(mut self, own: [Vec3; 2]) -> Self {
        for h in own {
            if own_on_wheel(h) {
                let [side, near, low] = WHEEL_ROUND_M;
                let [side_most, near_most, low_most] = WHEEL_MOST_M;
                self.side = self.side.max((h.x.abs() + side).min(side_most));
                self.near = self.near.min((h.y - near).max(near_most));
                self.low = self.low.min((h.z - low).max(low_most));
            }
        }
        self
    }
}

/// Whether a hand of the game's own (from the seat's eye point, vehicle axes) is on the wheel:
/// not on the door, on the lap or on the gear lever.
pub fn own_on_wheel(h: Vec3) -> bool {
    h.is_finite()
        && h.x.abs() <= OWN_SIDE_M
        && (0.0..=WHEEL_AHEAD_M[1]).contains(&h.y)
        && (OWN_LOW_M..=WHEEL_UP_M[1]).contains(&h.z)
}

/// (`veh_hand_idles`, run 42: "hands definitely came off the wheel for game animations") For the
/// log only: one of the game's own hands that goes away from where it usually is at the wheel,
/// with what the steering did meanwhile. The wrist's place alone does not say which it is:
/// [`own_on_wheel`] has the top of the rim at its upper edge (-0.08 m), where steering most likely
/// takes the left hand (that would be most of run 42's lines), and a hand on the lap inside its box. A hand that goes
/// away with no steering before or during it is a gesture; until that is seen in a log no hand is
/// held here against the game's.
///
/// Away from this far (m) from its usual place, back within this; shorter than this (us) is
/// nothing; told as it is after this long (us), and its usual place is then the new one.
const RIM_AWAY_M: f32 = 0.10;
const RIM_BACK_M: f32 = 0.06;
const RIM_LEAST_US: u64 = 300_000;
const RIM_MOST_US: u64 = 8_000_000;
/// Its usual place goes to where it is over this (s), while nothing steers.
const RIM_TAU_S: f32 = 2.0;
/// Steering: the stick this far over, or the vehicle turning this fast (radians a second); and
/// it counts for this long (us) after (the wheel comes back by itself).
const RIM_STICK: f32 = 0.15;
const RIM_TURN: f32 = 0.10;
const RIM_AFTER_US: u64 = 1_500_000;

/// What the steering does at one call.
#[derive(Clone, Copy, Debug)]
pub struct Steering {
    /// The stick to the sides (-1 to 1), as the game's own movement input reads it.
    pub stick: f32,
    /// The vehicle turns this fast (radians a second, left positive).
    pub turn: f32,
}

/// One time away from the usual place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimAway {
    pub usual: Vec3,
    pub far: Vec3,
    pub us: u64,
    /// It came back (else: still away after [`RIM_MOST_US`]).
    pub back: bool,
    /// Something steered shortly before or meanwhile; the most of each, with its sign.
    pub steered: bool,
    pub stick: f32,
    pub turn: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct RimWatch {
    usual: Option<Vec3>,
    last_us: u64,
    /// When something last steered (us; 0: not seen).
    push_us: u64,
    /// Away since (us; 0: it is not).
    since: u64,
    far: Vec3,
    steered: bool,
    stick: f32,
    turn: f32,
}

impl RimWatch {
    pub const NEW: RimWatch = RimWatch {
        usual: None,
        last_us: 0,
        push_us: 0,
        since: 0,
        far: Vec3::new(0.0, 0.0, 0.0),
        steered: false,
        stick: 0.0,
        turn: 0.0,
    };

    /// One call with the hand the game's own, at `hand` (the ped's axes). One time away, once,
    /// when it is over.
    pub fn step(&mut self, now_us: u64, hand: Vec3, s: Steering) -> Option<RimAway> {
        let dt = now_us.saturating_sub(self.last_us);
        if !hand.is_finite() || (self.last_us != 0 && dt > ARMS_GAP_US) {
            *self = RimWatch::NEW;
            return None;
        }
        self.last_us = now_us.max(1);
        let ok = |v: f32| if v.is_finite() { v } else { 0.0 };
        let (stick, turn) = (ok(s.stick), ok(s.turn));
        if stick.abs() >= RIM_STICK || turn.abs() >= RIM_TURN {
            self.push_us = now_us.max(1);
        }
        let steers = self.push_us != 0 && now_us.saturating_sub(self.push_us) < RIM_AFTER_US;
        let usual = *self.usual.get_or_insert(hand);
        let off = (hand - usual).length();
        if self.since == 0 {
            if off <= RIM_AWAY_M {
                if !steers {
                    let k = 1.0 - libm::expf(-(dt as f32 / 1e6).min(0.1) / RIM_TAU_S);
                    self.usual = Some(usual + (hand - usual) * k);
                }
                return None;
            }
            self.since = now_us.max(1);
            self.far = hand;
            (self.steered, self.stick, self.turn) = (false, 0.0, 0.0);
        }
        self.steered |= steers;
        if stick.abs() > self.stick.abs() {
            self.stick = stick;
        }
        if turn.abs() > self.turn.abs() {
            self.turn = turn;
        }
        if off > (self.far - usual).length() {
            self.far = hand;
        }
        let us = now_us.saturating_sub(self.since);
        let back = off < RIM_BACK_M;
        if !back && us < RIM_MOST_US {
            return None;
        }
        self.since = 0;
        if !back {
            self.usual = Some(hand);
        }
        (us >= RIM_LEAST_US).then_some(RimAway {
            usual,
            far: self.far,
            us,
            back,
            steered: self.steered,
            stick: self.stick,
            turn: self.turn,
        })
    }
}

/// How many of those lines are written: so many in one ride, further apart than this (us) and so
/// many in a session, for the ones without steering (first) and with it, so that neither the
/// first car nor the steering uses up the lines of the rest.
const RIM_LINES: [u32; 2] = [12, 4];
const RIM_APART_US: u64 = 5_000_000;
const RIM_SESSION: [u32; 2] = [96, 32];

#[derive(Clone, Copy, Debug)]
pub struct RimLines {
    ride: [u32; 2],
    session: [u32; 2],
    last_us: [u64; 2],
    seen: [u32; 2],
}

impl RimLines {
    pub const NEW: RimLines = RimLines {
        ride: [0; 2],
        session: [0; 2],
        last_us: [0; 2],
        seen: [0; 2],
    };

    /// One more: whether it is written.
    pub fn take(&mut self, steered: bool, now_us: u64) -> bool {
        let k = usize::from(steered);
        self.seen[k] += 1;
        let ok = self.ride[k] < RIM_LINES[k]
            && self.session[k] < RIM_SESSION[k]
            && (self.last_us[k] == 0 || now_us.saturating_sub(self.last_us[k]) >= RIM_APART_US);
        if ok {
            self.ride[k] += 1;
            self.session[k] += 1;
            self.last_us[k] = now_us.max(1);
        }
        ok
    }

    /// The ride is over: how many there were without and with steering (`None`: none), once.
    pub fn end_ride(&mut self) -> Option<[u32; 2]> {
        self.ride = [0; 2];
        let seen = core::mem::take(&mut self.seen);
        (seen != [0; 2]).then_some(seen)
    }
}

/// Whether a hand at `at` (from the seat's eye point, vehicle axes) is at the wheel; `was`: it was.
pub fn by_the_wheel(was: bool, place: Place, at: Vec3) -> bool {
    let k = if was { WHEEL_KEEP_M } else { 0.0 };
    let raised = at.z > RAISED_M + k;
    at.is_finite()
        && (!raised || at.x.abs() <= RAISED_SIDE_M + k && at.y >= RAISED_AHEAD_M - k)
        && at.x.abs() <= place.side + k
        && at.y >= place.near - k
        && at.y <= WHEEL_AHEAD_M[1] + k
        && at.z >= place.low - k
        && at.z <= WHEEL_UP_M[1] + k
}

/// Each call in a vehicle: where the left hand is (`None`: not driving a car, or not known), and
/// how far the wheel's place goes. Whether it has just come to the wheel.
pub fn left_hand(at: Option<Vec3>, place: Place, now_us: u64) -> bool {
    let was = at_wheel(now_us);
    let is = at.is_some_and(|at| by_the_wheel(was, place, at));
    AT_WHEEL_US.store(if is { now_us } else { 0 }, Ordering::Relaxed);
    is && !was
}

/// With the gun out in that hand (`gun`; `quiet`: not just fired) it takes the wheel only low on it:
/// raised, it aims.
pub fn may_take(gun: bool, quiet: bool, at: Vec3) -> bool {
    !gun || (quiet && at.z <= RAISED_M)
}

fn at_wheel(now_us: u64) -> bool {
    let t = AT_WHEEL_US.load(Ordering::Relaxed);
    t != 0 && now_us.saturating_sub(t) < WHEEL_FRESH_US
}

/// The flag of this module for the host.
pub fn flags(now_us: u64) -> u32 {
    if at_wheel(now_us) {
        GAME_AT_WHEEL
    } else {
        0
    }
}

/// Native turning (0.9.91): the view never turns by itself. Getting in or out, the jump between
/// the vehicle's heading and the game camera's is kept as an offset (the view keeps looking where
/// it looked); then, while the player turns the head, the view turns a little more or a little
/// less than the head (this part of the turn, below what can be noticed), always towards the
/// vehicle's front (or the game camera's), until the offset is gone. Turns of the head larger
/// than this in one call (radians) are a glitch, not a turn.
pub const GAIN_MAX_STEP: f32 = 0.3;
/// On foot after getting out, the game's camera is turned under the view (its right stick, as
/// snap turn does) until the offset is below this (radians), or for at most this long (us).
pub const ALIGN_DONE: f32 = 0.03;
pub const ALIGN_MAX_US: u64 = 6_000_000;
/// The stick's push while turning it, at least this part of a full push (0.9.197: with 0.35 the
/// camera was seen to stop some 12 degrees short, with 0.55 below 2); full from this offset
/// (radians).
const ALIGN_MIN_PUSH: f32 = 0.55;
const ALIGN_FULL: f32 = 0.6;

/// The offset after the head turned by `dh` (radians, this call), with the gain `k`.
pub fn gain(off: f32, dh: f32, k: f32) -> f32 {
    if off == 0.0 || !dh.is_finite() || dh.abs() > GAIN_MAX_STEP || k <= 0.0 {
        return off;
    }
    let take = (k * dh.abs()).min(off.abs());
    off - off.signum() * take
}

/// Sitting down: the offset kept no further from the vehicle's front than the body is (`room`,
/// radians), coming down by at most `step` (radians) this call.
pub fn sit_turn(off: f32, room: f32, step: f32) -> f32 {
    if !room.is_finite() || !step.is_finite() || off.abs() <= room {
        return off;
    }
    off.signum() * (off.abs() - step.max(0.0)).max(room)
}

/// The right stick's push (XInput) that turns the game's camera to take away `off` (heading,
/// left positive): a push to the right turns the camera right.
pub fn align_push(off: f32) -> i16 {
    let mag = (off.abs() / ALIGN_FULL).clamp(ALIGN_MIN_PUSH, 1.0);
    let dir = if off > 0.0 { -1.0 } else { 1.0 };
    (32767.0 * mag * dir) as i16
}

/// The frame `b` turned about the world's up by `yaw` (radians, left positive).
pub fn turn_frame(b: [Vec3; 3], yaw: f32) -> [Vec3; 3] {
    let [r, f, u] = basis(yaw);
    b.map(|v| r * v.x + f * v.y + u * v.z)
}

/// The frame `b` turned about its own up: in an aircraft, whose up may be anywhere.
pub fn turn_in_frame(b: [Vec3; 3], yaw: f32) -> [Vec3; 3] {
    basis(yaw).map(|v| in_frame(b, v))
}

/// `v` (in the frame `b`: right, forward, up) in world axes.
pub fn in_frame(b: [Vec3; 3], v: Vec3) -> Vec3 {
    b[0] * v.x + b[1] * v.y + b[2] * v.z
}

/// `v` in the view's frame `b`, in the axes of the ped in the seat (`ped`): what the view was turned
/// from the vehicle's front (getting in) or leans less than it (`veh_tilt`) does not count there.
pub fn on_seat(b: [Vec3; 3], ped: [Vec3; 3], v: Vec3) -> Vec3 {
    to_frame(ped, in_frame(b, v))
}

/// World `v` in the frame `b`'s axes.
pub fn to_frame(b: [Vec3; 3], v: Vec3) -> Vec3 {
    Vec3::new(v.dot(b[0]), v.dot(b[1]), v.dot(b[2]))
}

/// Right, forward, up of an orientation (the inverse of `rotation_of`): rolled about forward
/// (right side down), then pitched about right (nose up), then turned to the heading.
pub fn basis_of(r: Rotation) -> [Vec3; 3] {
    let (sr, cr) = (libm::sinf(r.roll), libm::cosf(r.roll));
    let (sp, cp) = (libm::sinf(r.pitch), libm::cosf(r.pitch));
    let pitch = |v: Vec3| Vec3::new(v.x, v.y * cp - v.z * sp, v.y * sp + v.z * cp);
    let right = pitch(Vec3::new(cr, 0.0, -sr));
    let forward = pitch(Vec3::new(0.0, 1.0, 0.0));
    let up = pitch(Vec3::new(sr, 0.0, cr));
    let [hr, hf, hu] = basis(r.yaw);
    let turn = |v: Vec3| hr * v.x + hf * v.y + hu * v.z;
    [turn(right), turn(forward), turn(up)]
}

/// The view's frame in a vehicle facing `veh` (its right, forward, up): its heading, with `tilt`
/// (0 to 1) of its pitch and roll. `None` for a frame that does not read as a rotation, and for a
/// vehicle on its roof, unless it `flies` (0.9.177: a loop or a steep bank threw the view out).
pub fn cockpit(veh: [Vec3; 3], tilt: f32, flies: bool) -> Option<[Vec3; 3]> {
    let ok = veh
        .iter()
        .all(|v| v.is_finite() && (v.length() - 1.0).abs() < 0.05)
        && veh[0].dot(veh[1]).abs() < 0.05
        && (flies || veh[2].z > 0.0);
    if !ok {
        return None;
    }
    let k = tilt.clamp(0.0, 1.0);
    if flies && k == 1.0 {
        return Some(veh);
    }
    let r = rotation_of(veh);
    Some(basis_of(Rotation {
        pitch: r.pitch * k,
        roll: r.roll * k,
        yaw: r.yaw,
    }))
}

/// The camera's rotation: the head (game axes, recentred by `center_yaw`) inside the frame `b`.
pub fn compose_in(b: [Vec3; 3], head: [Vec3; 3], center_yaw: f32, invert_roll: bool) -> Rotation {
    let [hr, hf, hu] = basis(-center_yaw);
    let recentre = |v: Vec3| hr * v.x + hf * v.y + hu * v.z;
    let mut rot = rotation_of(head.map(|v| in_frame(b, recentre(v))));
    if invert_roll {
        rot.roll = -rot.roll;
    }
    rot
}

/// The head's turn from the frame `b`'s front to the view `rot`: (yaw, pitch), radians.
pub fn turn_in(b: [Vec3; 3], rot: Rotation) -> (f32, f32) {
    let local = rotation_of(basis_of(rot).map(|v| to_frame(b, v)));
    (local.yaw, local.pitch)
}

/// The headset's movement in the cabin (vehicle axes, m), kept inside it.
pub fn clamp_cabin(v: Vec3) -> Vec3 {
    if !v.is_finite() {
        return Vec3::new(0.0, 0.0, 0.0);
    }
    Vec3::new(
        v.x.clamp(-CABIN_SIDE_M, CABIN_SIDE_M),
        v.y.clamp(-CABIN_BACK_M, CABIN_AHEAD_M),
        v.z.clamp(-CABIN_DOWN_M, CABIN_UP_M),
    )
}

/// The seat change the game has pending for `ped` (`u32::MAX`: none), or `None` when it has no
/// vehicle component.
///
/// # Safety
/// Inside the hook; `ped` is the local player's ped.
pub unsafe fn pending_seat(ped: usize) -> Option<u32> {
    if !plausible(ped) {
        return None;
    }
    type Comp = extern "C" fn(u32) -> usize;
    // SAFETY: a verified site of the layout; signature as documented there.
    let get: Comp = core::mem::transmute::<usize, Comp>(game_addr(g::PED_COMPONENT_71.rva));
    let c = get(viper_rt::engine::entity_id(ped));
    if c == 0 {
        return None;
    }
    Some(rd::<u32>(c + g::PED_VEHCOMP_PENDING_SEAT))
}

/// Getting in and out: when the ped last went in or out, what the game says of the seat, and
/// what the log should hear about it.
#[derive(Clone, Copy, Debug)]
pub struct Track {
    /// In a vehicle at the last call (`None`: not seen yet).
    pub inside: Option<bool>,
    /// When the ped last went in or out (us; 0 never).
    pub changed_us: u64,
    /// The pending seat at the last call.
    pub pending: Option<u32>,
    /// Since when (us) seated with nothing pending (0: not).
    pub settled_since: u64,
    /// The head bone followed (smoothed, the ped's axes) while following.
    pub follow: Option<Vec3>,
    /// Where the head bone was when it last moved (see [`STILL_M`]), and when (us; 0: not seen).
    still_at: Option<Vec3>,
    still_since: u64,
    /// Where the camera was last drawn from (world) and the largest jump while following and
    /// outside it, since the last report.
    pub last_eye: Option<Vec3>,
    pub jump_follow: f32,
    pub jump_other: f32,
    /// Steps of the eyes longer than [`JUMP_M`] since the last report.
    pub jumps: u32,
    /// Counts since the session began: in, out, seat changes seen pending.
    pub ins: u32,
    pub outs: u32,
    pub pendings: u32,
}

impl Track {
    pub const NEW: Track = Track {
        inside: None,
        changed_us: 0,
        pending: None,
        settled_since: 0,
        follow: None,
        still_at: None,
        still_since: 0,
        last_eye: None,
        jump_follow: 0.0,
        jump_other: 0.0,
        jumps: 0,
        ins: 0,
        outs: 0,
        pendings: 0,
    };

    /// One hook call: in a vehicle or not, and the game's pending seat. Returns a line for the
    /// log when something changed.
    pub fn step(&mut self, inside: bool, pending: Option<u32>, now_us: u64) -> Option<String> {
        let mut line = None;
        let first = self.inside.is_none();
        if let Some(was) = self.inside {
            if was != inside {
                self.changed_us = now_us.max(1);
                self.follow = None;
                self.still_at = None;
                self.still_since = 0;
                if inside {
                    self.ins += 1;
                } else {
                    self.outs += 1;
                }
                line = Some(format!(
                    "vr car: {} (pending seat {})",
                    if inside { "got in" } else { "got out" },
                    seat_name(pending)
                ));
            }
        }
        self.inside = Some(inside);
        if pending != self.pending {
            if is_pending(pending) && !is_pending(self.pending) {
                self.pendings += 1;
            }
            if line.is_none() && !first {
                line = Some(format!(
                    "vr car: pending seat {} -> {} ({})",
                    seat_name(self.pending),
                    seat_name(pending),
                    if inside { "inside" } else { "on foot" }
                ));
            }
            self.pending = pending;
        }
        if inside && !is_pending(pending) {
            if self.settled_since == 0 {
                self.settled_since = now_us.max(1);
            }
        } else {
            self.settled_since = 0;
        }
        line
    }

    /// The game stood still (its menu) for `us` while the ped was getting in or out: that time does
    /// not count, and the head is followed for as long as was left. (Taken sooner or later in the
    /// ped's moves than usual, the seat's eye point is another one.)
    pub fn stood_still(&mut self, us: u64) {
        if self.changed_us != 0 {
            self.changed_us += us;
        }
        self.follow = None;
        self.still_at = None;
        self.still_since = 0;
    }

    /// The picture follows the head bone now (a moment after getting in or out, or while a seat
    /// change is pending). Getting in, also while the head bone is seen to move still.
    pub fn following(&self, now_us: u64) -> bool {
        if is_pending(self.pending) {
            return true;
        }
        if self.changed_us == 0 {
            return false;
        }
        let since = now_us.saturating_sub(self.changed_us);
        since < FOLLOW_US
            || (self.inside == Some(true)
                && since < FOLLOW_MOST_US
                && self.still_since != 0
                && now_us.saturating_sub(self.still_since) < STILL_US)
    }

    /// How many times the ped got in, and whether it is in a vehicle now.
    pub fn ins(&self) -> u32 {
        self.ins
    }

    pub fn is_inside(&self) -> bool {
        self.inside == Some(true)
    }

    /// The head bone has been still for a moment ([`STILL_M`], [`STILL_US`]; as
    /// [`Track::follow_head`] saw it).
    pub fn head_still(&self, now_us: u64) -> bool {
        self.still_since != 0 && now_us.saturating_sub(self.still_since) >= STILL_US
    }

    /// The game has a seat for the ped to change to.
    pub fn seat_pending(&self) -> bool {
        is_pending(self.pending)
    }

    /// Seated long enough, nothing pending: the headset's place can be the seat's zero.
    pub fn settled(&self, now_us: u64) -> bool {
        self.settled_since != 0 && now_us.saturating_sub(self.settled_since) >= SEAT_SETTLE_US
    }

    /// The head bone (the ped's axes) at `now_us`, smoothed for following.
    pub fn follow_head(&mut self, head: Vec3, dt_s: f32, now_us: u64) -> Vec3 {
        if head.is_finite() {
            match self.still_at {
                Some(at) if (head - at).length() <= STILL_M => {}
                _ => {
                    self.still_at = Some(head);
                    self.still_since = now_us.max(1);
                }
            }
        }
        let s = match self.follow {
            Some(s) if dt_s > 0.0 => s + (head - s) * (1.0 - libm::expf(-dt_s / FOLLOW_TAU_S)),
            Some(s) => s,
            None => head,
        };
        self.follow = Some(s);
        s
    }

    /// Where the picture is drawn from this call (world), for the jumps in the log.
    pub fn note_eye(&mut self, eye: Vec3, following: bool) {
        if let Some(l) = self.last_eye {
            let d = (eye - l).length();
            if d.is_finite() {
                if d > JUMP_M {
                    self.jumps += 1;
                }
                if following {
                    self.jump_follow = self.jump_follow.max(d);
                } else {
                    self.jump_other = self.jump_other.max(d);
                }
            }
        }
        self.last_eye = Some(eye);
    }

    pub fn describe(&mut self) -> String {
        let s = format!(
            "car: in {} out {} pending {} now {}; biggest step of the eyes {:.2} m following, {:.2} m else, {} over {JUMP_M} m",
            self.ins,
            self.outs,
            self.pendings,
            seat_name(self.pending),
            self.jump_follow,
            self.jump_other,
            self.jumps
        );
        self.jumps = 0;
        self.jump_follow = 0.0;
        self.jump_other = 0.0;
        s
    }
}

fn is_pending(p: Option<u32>) -> bool {
    p.is_some_and(|p| p != u32::MAX)
}

/// Ducking in the seat (B held): the seat's eye point only goes to a head that has kept still at
/// a new place, which took close to 4 s, and then the picture jumped there (22 cm, 27-12-2026). While the
/// head is this far below the eye point (m), for this long (us), the picture goes with it.
const DUCK_FROM_M: f32 = 0.14;
const DUCK_AFTER_US: u64 = 80_000;
/// ... until it is this near again (m).
const DUCK_BACK_M: f32 = 0.08;
/// The picture's time constant on the way down and back (s), and how far the head sways under it
/// without moving it (m): the car's bumps shake the head bone.
const DUCK_TAU_S: f32 = 0.10;
const DUCK_SLACK_M: f32 = 0.03;
/// Back at the eye point (m).
const DUCK_DONE_M: f32 = 0.005;
/// Low for this long (us), it is how the ped sits: the eye point is taken there as before (and
/// from there the picture goes up with the head too, if it was a long duck after all).
const DUCK_MOST_US: u64 = 60_000_000;

/// (`veh_calm_view`) A head that is thrown about (a hit, a lean, a vehicle that tips over) does not take
/// the picture along at all: in run 65 it did, by up to 51 cm in a moment. One that the player has duck (B
/// held) takes it straight down, this far (m) and this fast (m/s) at most, with this time constant (s).
const DUCK_CALM_M: f32 = 0.15;
const DUCK_CALM_MPS: f32 = 0.25;
const DUCK_CALM_TAU_S: f32 = 0.25;
/// For the log: a head further than this (m) from the eye point was thrown about; its end is when it is
/// this near again (m), or after this long (us). No sooner than that after the last line, and so many lines.
const THROWN_M: f32 = 0.15;
const THROWN_BACK_M: f32 = 0.10;
const THROWN_MOST_US: u64 = 5_000_000;
const THROWN_AGAIN_US: u64 = 5_000_000;
const THROWN_LINES: u32 = 60;

/// (`veh_calm_view`) The character's head away from the eye point while the picture stays: for the log.
#[derive(Clone, Copy, Debug)]
pub struct Thrown {
    since: u64,
    /// The furthest, in the character's axes (m), and the vehicle's speed then (m/s).
    worst: (Vec3, f32),
    told_us: u64,
    lines: u32,
}

impl Thrown {
    pub const NEW: Thrown = Thrown {
        since: 0,
        worst: (Vec3::new(0.0, 0.0, 0.0), 0.0),
        told_us: 0,
        lines: 0,
    };

    /// One call: the head `off` the eye point, at `speed`; `None`: not looked at. Once it is over: how far it
    /// was and at what speed, and for how long (us).
    pub fn step(&mut self, off: Option<Vec3>, speed: f32, now_us: u64) -> Option<(Vec3, f32, u64)> {
        let Some(off) = off.filter(|o| o.is_finite()) else {
            self.since = 0;
            return None;
        };
        let far = off.length();
        if self.since == 0 {
            let soon = self.told_us != 0 && now_us.saturating_sub(self.told_us) < THROWN_AGAIN_US;
            if far > THROWN_M && !soon && self.lines < THROWN_LINES {
                self.since = now_us.max(1);
                self.worst = (off, speed);
            }
            return None;
        }
        if far > self.worst.0.length() {
            self.worst = (off, speed);
        }
        let us = now_us.saturating_sub(self.since);
        if far > THROWN_BACK_M && us < THROWN_MOST_US {
            return None;
        }
        self.since = 0;
        self.told_us = now_us.max(1);
        self.lines += 1;
        Some((self.worst.0, self.worst.1, us))
    }
}

/// The picture going with a ducking driver's or passenger's head (the ped's axes).
#[derive(Clone, Copy, Debug)]
pub struct Duck {
    /// Where the picture's head is while it is away from the eye point's.
    at: Option<Vec3>,
    /// Since when (us) the head is low (0: it is not), and whether it counts as ducked.
    low_since: u64,
    down: bool,
    /// The height of the eye point before a long duck, which had it taken anew low.
    long: Option<f32>,
    /// How many times, for the log.
    pub times: u32,
}

impl Duck {
    pub const NEW: Duck = Duck {
        at: None,
        low_since: 0,
        down: false,
        long: None,
        times: 0,
    };

    /// Nothing followed any more (the count kept).
    pub fn forget(&mut self) {
        *self = Duck {
            times: self.times,
            ..Duck::NEW
        };
    }

    /// The eye point is to stay where it is now.
    pub fn holds(&self) -> bool {
        self.low_since != 0 && self.long.is_none()
    }

    /// The head is down, whether the picture goes with it or not.
    pub fn is_down(&self) -> bool {
        self.down
    }

    /// (`veh_calm_view`) As [`Self::step`], for a picture that does not follow the head: it stays at `rest`,
    /// and only for a duck the player `asked` for goes straight down a little, slowly.
    pub fn calm(
        &mut self,
        head: Option<Vec3>,
        anchor: Vec3,
        rest: Vec3,
        asked: bool,
        dt_s: f32,
        now_us: u64,
    ) -> Option<Vec3> {
        let was = self.at;
        // (Whether it is down, for how long, and the eye point's hold: the same rules.)
        self.step(head, anchor, rest, 0.0, now_us);
        let below = head
            .filter(|h| self.down && asked && h.is_finite())
            .map_or(0.0, |h| (anchor.z - h.z).clamp(0.0, DUCK_CALM_M));
        let goal = rest - Vec3::new(0.0, 0.0, below);
        if was.is_none() && below == 0.0 {
            self.at = None;
            return None;
        }
        let at = was.unwrap_or(rest);
        let d = goal - at;
        let far = d.length();
        let at = if dt_s > 0.0 && far > 0.0 {
            let by = (far * (1.0 - libm::expf(-dt_s / DUCK_CALM_TAU_S))).min(DUCK_CALM_MPS * dt_s);
            at + d * (by / far)
        } else {
            at
        };
        self.at = (below > 0.0 || (goal - at).length() > DUCK_DONE_M).then_some(at);
        self.at
    }

    /// One reading of the head bone against the eye point's `anchor`: where the picture's head
    /// goes now (`None`: the picture is the camera's own). `rest`: where the camera has it (the
    /// `anchor`, but for the little that the camera is not attached anew for).
    pub fn step(
        &mut self,
        head: Option<Vec3>,
        anchor: Vec3,
        rest: Vec3,
        dt_s: f32,
        now_us: u64,
    ) -> Option<Vec3> {
        let head = head.filter(|h| h.is_finite());
        if let Some(h) = head {
            let below = anchor.z - h.z;
            // Taken up there again.
            self.long = self.long.filter(|z| anchor.z < z - DUCK_BACK_M);
            let from = if self.down { DUCK_BACK_M } else { DUCK_FROM_M };
            if below > from || (self.long.is_some() && -below > from) {
                if self.low_since == 0 {
                    self.low_since = now_us.max(1);
                }
                let been = now_us.saturating_sub(self.low_since);
                if !self.down && been >= DUCK_AFTER_US {
                    self.down = true;
                    self.times += 1;
                }
                if been >= DUCK_MOST_US {
                    self.long.get_or_insert(anchor.z);
                }
            } else {
                self.low_since = 0;
                self.down = false;
            }
        }
        let goal = head.filter(|_| self.down).unwrap_or(rest);
        let slack = if self.down { DUCK_SLACK_M } else { 0.0 };
        let at = match self.at {
            Some(a) => a,
            None if self.down => rest,
            None => return None,
        };
        let (d, far) = (goal - at, (goal - at).length());
        let at = if dt_s > 0.0 && far > slack {
            at + d * ((far - slack) / far * (1.0 - libm::expf(-dt_s / DUCK_TAU_S)))
        } else {
            at
        };
        self.at = (self.down || (goal - at).length() > DUCK_DONE_M).then_some(at);
        self.at
    }
}

fn seat_name(p: Option<u32>) -> String {
    match p {
        None => String::from("-"),
        Some(u32::MAX) => String::from("none"),
        Some(n) => format!("{n}"),
    }
}

/// (`veh_entry_view = "third"`) Getting in is seen from behind the vehicle, and getting out from
/// behind the character: from the call the character is in the vehicle (the game's word; what
/// it does at the door before that is still on foot) until the vehicle drives off or its engine
/// has run for a moment, and from the call it is out until it stands. The idea is from TRUE VR
/// (GPL-3.0); the code is this mod's own.
///
/// Driving off: this fast (m/s). Or the engine running this long (us), no sooner than
/// `VIEW_IN_LEAST_US` after getting in (the door is still closing). Never longer than
/// `VIEW_IN_MOST_US` (a hotwire given up), nor out than `VIEW_OUT_MOST_US`.
const VIEW_DRIVE_MPS: f32 = 1.5;
const VIEW_ENGINE_US: u64 = 1_000_000;
const VIEW_IN_LEAST_US: u64 = 2_500_000;
const VIEW_IN_MOST_US: u64 = 30_000_000;
const VIEW_OUT_MOST_US: u64 = 5_000_000;
/// Sooner (run 29: "a little slow"): the engine runs and the head bone has been still in the seat
/// for `VIEW_STILL_US` (within `VIEW_STILL_M` of where it was), no sooner than `VIEW_SOON_US`
/// after getting in. With the engine off the head must be still for `VIEW_STILL_OFF_US` (run 31:
/// "stuck in third person, sitting in the driver seat ... until I started the car"): at the
/// wires the character's head moves, and no surer sign of a hotwire is known, so a hotwire in
/// which it holds still that long is seen with the player's own eyes from then on.
const VIEW_STILL_M: f32 = 0.025;
const VIEW_STILL_US: u64 = 350_000;
const VIEW_STILL_OFF_US: u64 = 1_500_000;
const VIEW_SOON_US: u64 = 400_000;
/// A change of the view waits while a trigger is held, but no longer than this (us).
const VIEW_BUSY_US: u64 = 4_000_000;
/// Calls further apart than this (us) are not one getting in (a scene, VR off): first person.
const VIEW_GAP_US: u64 = 1_000_000;

/// (`veh_entry_view = "third"`, run 29: "it should trigger as you're opening the door") Getting
/// in is seen from behind from the door on. The game has no word for "is getting in" that this
/// mod knows, so it is told from several things that are certain each by itself: the enter
/// button goes down on foot with a vehicle within `DOOR_NEAR_M`, and within `DOOR_WAIT_US` one
/// of these follows: a door of that vehicle opens (`DOOR_OPENS` more than it was), or with the
/// stick at rest the character walks `DOOR_WALK_M` nearer to it by itself, or with the stick at
/// rest the game's on-foot task (pedask.rs, 14) is gone for `DOOR_TASK_US`. The press alone starts
/// nothing. The view is the player's own again when the stick is pushed for `DOOR_CANCEL_US`
/// with nothing going on, after `DOOR_IDLE_US` without progress, after `DOOR_MOST_US` in all, or
/// when the vehicle is gone; in the vehicle, [`EntryView`] goes on with it.
/// (From the vehicle's middle: a bus's door is 5 m from it.)
pub const DOOR_NEAR_M: f32 = 8.0;
const DOOR_WAIT_US: u64 = 2_000_000;
const DOOR_IDLE_US: u64 = 2_000_000;
const DOOR_MOST_US: u64 = 8_000_000;
/// (Run 31) The game's task 157 (pedask.rs `ENTERING`) ran at the door in every getting in that
/// was looked at, a locked car's too, and never on foot before: after the press it is a sign at
/// once, and while it runs the part at the door goes on (a break-in took 7.8 s there), this long
/// at most (us).
const DOOR_MOST_SURE_US: u64 = 25_000_000;
const DOOR_CANCEL_US: u64 = 300_000;
const DOOR_OPENS: f32 = 0.05;
const DOOR_STICK_REST: f32 = 0.25;
const DOOR_STICK_PUSH: f32 = 0.5;
const DOOR_WALK_MPS: f32 = 0.6;
const DOOR_WALK_M: f32 = 0.15;
const DOOR_WALK_US: u64 = 200_000;
const DOOR_TASK_US: u64 = 150_000;
/// Progress at the door: this much nearer or farther (m), a door moved this much.
const DOOR_STEP_M: f32 = 0.10;
const DOOR_MOVES: f32 = 0.03;

/// What [`EntryDoor::step`] is told at each call.
#[derive(Clone, Copy, Debug)]
pub struct DoorSeen {
    /// The enter button is down now.
    pub pressed: bool,
    /// In a vehicle (the game's word).
    pub inside: bool,
    /// How far the vehicle nearest at the press is (m); `None`: there was none, or it is gone.
    pub near: Option<f32>,
    /// How far its most open door stands open (0 to 1).
    pub door: f32,
    /// The movement stick (0 to 1) and how fast the character goes over the ground (m/s).
    pub stick: f32,
    pub speed: f32,
    /// The game's on-foot task is not running (known, and the last answer was no).
    pub task_gone: bool,
    /// The game's task of getting into a vehicle runs (pedask.rs `ENTERING`; false: not, or it
    /// cannot be asked).
    pub entering: bool,
    /// A trigger is held: nothing starts under it.
    pub busy: bool,
}

/// The first sign of getting in ([`DoorTimes::why`]).
pub const SIGN_DOOR: u8 = 1;
pub const SIGN_WALK: u8 = 2;
pub const SIGN_TASK: u8 = 3;
pub const SIGN_ENTER: u8 = 4;
/// How the part at the door ended ([`DoorTimes::end`]).
pub const END_IN: u8 = 1;
pub const END_STICK: u8 = 2;
pub const END_IDLE: u8 = 3;
pub const END_LONG: u8 = 4;
pub const END_GONE: u8 = 5;

/// One getting in at the door, for the log (us).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorTimes {
    pub press_us: u64,
    pub first_us: u64,
    pub why: u8,
    pub end_us: u64,
    pub end: u8,
}

pub fn sign_word(why: u8) -> &'static str {
    match why {
        SIGN_DOOR => "a door opens",
        SIGN_WALK => "walks to it by itself",
        SIGN_TASK => "the on-foot task is gone",
        SIGN_ENTER => "the task of getting in runs",
        _ => "-",
    }
}

pub fn end_word(end: u8) -> &'static str {
    match end {
        END_IN => "in the vehicle",
        END_STICK => "given up: the stick",
        END_IDLE => "given up: nothing went on for 2 s",
        END_LONG => "given up: too long without being in",
        END_GONE => "given up: the vehicle is gone",
        _ => "-",
    }
}

/// Whether the character is getting in at the door now.
#[derive(Clone, Copy, Debug)]
pub struct EntryDoor {
    was_pressed: bool,
    /// 0: nothing, 1: pressed (waiting for a sign), 2: getting in.
    state: u8,
    press_us: u64,
    door0: f32,
    dist0: f32,
    walk_since: u64,
    task_since: u64,
    first_us: u64,
    why: u8,
    /// The last progress: when, and the distance and the door then.
    mark_us: u64,
    mark_dist: f32,
    mark_door: f32,
    push_since: u64,
    last_us: u64,
    done: Option<DoorTimes>,
}

impl EntryDoor {
    pub const NEW: EntryDoor = EntryDoor {
        was_pressed: false,
        state: 0,
        press_us: 0,
        door0: 0.0,
        dist0: 0.0,
        walk_since: 0,
        task_since: 0,
        first_us: 0,
        why: 0,
        mark_us: 0,
        mark_dist: 0.0,
        mark_door: 0.0,
        push_since: 0,
        last_us: 0,
        done: None,
    };

    /// A vehicle is wanted for the press of this call (the caller then finds the nearest).
    pub fn press_now(&self, pressed: bool, inside: bool) -> bool {
        pressed && !self.was_pressed && !inside && self.state == 0
    }

    /// Pressed or getting in: the vehicle's doors and distance are looked at.
    pub fn watches(&self) -> bool {
        self.state != 0
    }

    /// The last getting in that ended, once.
    pub fn take(&mut self) -> Option<DoorTimes> {
        self.done.take()
    }

    fn end(&mut self, end: u8, now_us: u64) {
        if self.state == 2 {
            self.done = Some(DoorTimes {
                press_us: self.press_us,
                first_us: self.first_us,
                why: self.why,
                end_us: now_us,
                end,
            });
        }
        self.state = 0;
    }

    /// One call at `now_us` (`set`: the setting is "third" and the view may be from behind).
    pub fn step(&mut self, set: bool, s: DoorSeen, now_us: u64) -> bool {
        let gap = self.last_us != 0 && now_us.saturating_sub(self.last_us) > VIEW_GAP_US;
        if !set || gap {
            let done = self.done.take();
            *self = EntryDoor::NEW;
            // (What ended before is still told.)
            self.done = done;
            self.was_pressed = s.pressed;
            self.last_us = if set { now_us.max(1) } else { 0 };
            return false;
        }
        self.last_us = now_us.max(1);
        let edge = self.press_now(s.pressed, s.inside);
        self.was_pressed = s.pressed;
        let rest = s.stick.is_finite() && s.stick < DOOR_STICK_REST;
        let push = s.stick.is_finite() && s.stick >= DOOR_STICK_PUSH;
        match self.state {
            0 => {
                if let Some(d) = s
                    .near
                    .filter(|d| edge && d.is_finite() && *d <= DOOR_NEAR_M)
                {
                    self.state = 1;
                    self.press_us = now_us;
                    self.door0 = s.door;
                    self.dist0 = d;
                    self.walk_since = 0;
                    self.task_since = 0;
                }
            }
            1 => {
                let Some(d) = s.near.filter(|d| d.is_finite()) else {
                    self.state = 0;
                    return false;
                };
                if s.inside || now_us.saturating_sub(self.press_us) > DOOR_WAIT_US {
                    // (In already: `EntryView` has it. Or nothing came of the press.)
                    self.state = 0;
                    return false;
                }
                let walks = rest && s.speed > DOOR_WALK_MPS && d < self.dist0;
                self.walk_since = match (walks, self.walk_since) {
                    (false, _) => 0,
                    (true, 0) => now_us.max(1),
                    (true, t) => t,
                };
                let no_task = rest && s.task_gone;
                self.task_since = match (no_task, self.task_since) {
                    (false, _) => 0,
                    (true, 0) => now_us.max(1),
                    (true, t) => t,
                };
                let held = |since: u64, us: u64| since != 0 && now_us.saturating_sub(since) >= us;
                let why = if s.entering {
                    SIGN_ENTER
                } else if s.door > self.door0 + DOOR_OPENS {
                    SIGN_DOOR
                } else if held(self.walk_since, DOOR_WALK_US) && self.dist0 - d >= DOOR_WALK_M {
                    SIGN_WALK
                } else if held(self.task_since, DOOR_TASK_US) {
                    SIGN_TASK
                } else {
                    0
                };
                if why != 0 && !s.busy {
                    self.state = 2;
                    self.first_us = now_us;
                    self.why = why;
                    self.mark_us = now_us;
                    self.mark_dist = d;
                    self.mark_door = s.door;
                    self.push_since = 0;
                }
            }
            _ => {
                if s.inside {
                    self.end(END_IN, now_us);
                    // (This call is still from behind: `EntryView` takes it from here.)
                    return true;
                }
                let Some(d) = s.near.filter(|d| d.is_finite()) else {
                    self.end(END_GONE, now_us);
                    return false;
                };
                let moved = (d - self.mark_dist).abs() >= DOOR_STEP_M
                    || (s.door - self.mark_door).abs() >= DOOR_MOVES;
                if moved {
                    self.mark_dist = d;
                    self.mark_door = s.door;
                }
                let goes_on = moved || s.task_gone || s.entering;
                if goes_on {
                    self.mark_us = now_us;
                }
                // The stick takes the character away from the door: pushed, and nothing goes on.
                self.push_since = match (push && !goes_on, self.push_since) {
                    (false, _) => 0,
                    (true, 0) => now_us.max(1),
                    (true, t) => t,
                };
                if self.push_since != 0 && now_us.saturating_sub(self.push_since) >= DOOR_CANCEL_US
                {
                    self.end(END_STICK, now_us);
                } else if now_us.saturating_sub(self.first_us)
                    >= if s.entering {
                        DOOR_MOST_SURE_US
                    } else {
                        DOOR_MOST_US
                    }
                {
                    self.end(END_LONG, now_us);
                } else if now_us.saturating_sub(self.mark_us) >= DOOR_IDLE_US {
                    self.end(END_IDLE, now_us);
                }
            }
        }
        self.state == 2
    }
}

/// (`veh_exit_out`) Getting out of a car by the player's own button, the view's heading is put
/// facing away from the vehicle on the side the character gets out of, and left there (the
/// head's own turn goes on top of it as always). What the caller found of the vehicle just left.
#[derive(Clone, Copy, Debug)]
pub struct ExitSeen {
    /// A car, a van, a lorry (not a bike, not an aircraft), with this many wheels.
    pub car: bool,
    pub wheels: i32,
    /// The vehicle's place, its axes (right, forward, up) and speed (m/s), and the character's.
    pub at: Vec3,
    pub axes: [Vec3; 3],
    pub speed: f32,
    pub ped: Vec3,
    /// The player pressed the button for getting out a moment ago.
    pub asked: bool,
    /// The character has fallen (thrown out, knocked over).
    pub fallen: bool,
}

/// Faster than this (m/s) the character jumps or falls out: as it was.
const EXIT_SPEED_MPS: f32 = 3.0;
/// Nearer the vehicle's middle line than this (m) the side is not known: as it was.
const EXIT_SIDE_M: f32 = 0.12;
/// The vehicle's up less upright than this (on its side, on its roof): as it was.
const EXIT_UPRIGHT: f32 = 0.6;

/// The heading that faces away from the vehicle on the character's side, or why the view is
/// left as it was.
pub fn exit_outward(s: ExitSeen) -> Result<f32, &'static str> {
    if !s.car {
        return Err("a bike or an aircraft");
    }
    if s.wheels <= 0 {
        return Err("a boat, or its wheels were not told");
    }
    if !s.asked {
        return Err("the button for getting out was not pressed: pulled or thrown out");
    }
    if s.fallen {
        return Err("the character fell");
    }
    let [right, _, up] = s.axes;
    if !(s.at.is_finite() && s.ped.is_finite() && right.is_finite() && up.is_finite()) {
        return Err("the vehicle did not read");
    }
    if s.speed.is_nan() || s.speed >= EXIT_SPEED_MPS {
        return Err("the vehicle was moving");
    }
    if up.z <= EXIT_UPRIGHT {
        return Err("the vehicle is not upright");
    }
    let side = (s.ped - s.at).dot(right);
    if side.abs() < EXIT_SIDE_M {
        return Err("the character is in the middle of the vehicle");
    }
    let out = if side < 0.0 { right * -1.0 } else { right };
    let flat = Vec3::new(out.x, out.y, 0.0);
    if flat.length() <= 0.5 {
        return Err("the vehicle is not upright");
    }
    Ok(heading_of(flat))
}

/// What [`EntryView::step`] is told at each call.
#[derive(Clone, Copy, Debug)]
pub struct EntrySeen {
    /// In a vehicle (the game's word).
    pub inside: bool,
    /// Its engine runs, and how fast it goes (m/s).
    pub engine: bool,
    pub speed: f32,
    /// Out of it: the character stands (its head is no longer followed).
    pub stands: bool,
    /// A trigger is held (aiming, shooting): the view is not changed under it.
    pub busy: bool,
    /// The head bone (the ped's axes), when it was read: for whether the character sits still.
    pub head: Option<Vec3>,
    /// (`veh_exit_out`) Getting out is seen with the player's own eyes.
    pub out_first: bool,
    /// The game's task of a hotwire runs (`None`: its number is not known, or it cannot be
    /// asked): the view stays behind for all of it, and comes back at once without it.
    pub hotwire: Option<bool>,
}

/// Whether getting in or out is seen from behind now.
#[derive(Clone, Copy, Debug)]
pub struct EntryView {
    inside: Option<bool>,
    /// Getting in (1) or out (2) since `since` (us), or neither (0).
    phase: u8,
    since: u64,
    engine_since: u64,
    last_us: u64,
    on: bool,
    waits_since: u64,
    /// Where the head bone last moved from, and when (us; 0: not seen).
    still_at: Option<Vec3>,
    still_since: u64,
}

impl EntryView {
    pub const NEW: EntryView = EntryView {
        inside: None,
        phase: 0,
        since: 0,
        engine_since: 0,
        last_us: 0,
        on: false,
        waits_since: 0,
        still_at: None,
        still_since: 0,
    };

    /// Getting in is under way (the game has the character in the vehicle, and the view has not
    /// been given back yet).
    pub fn getting_in(&self) -> bool {
        self.phase == 1
    }

    /// One call at `now_us` (`set`: the setting is "third", and the vehicle's own view is not).
    pub fn step(&mut self, set: bool, s: EntrySeen, now_us: u64) -> bool {
        let gap = self.last_us != 0 && now_us.saturating_sub(self.last_us) > VIEW_GAP_US;
        if !set || gap {
            // (After a gap: as it is now, with no getting in or out under way.)
            *self = EntryView::NEW;
            self.inside = set.then_some(s.inside);
            self.last_us = if set { now_us.max(1) } else { 0 };
            return false;
        }
        self.last_us = now_us.max(1);
        match self.inside.replace(s.inside) {
            Some(was) if was != s.inside => {
                self.phase = if s.inside { 1 } else { 2 };
                self.since = now_us;
                self.engine_since = 0;
                self.still_at = None;
                self.still_since = 0;
            }
            _ => {}
        }
        if let Some(h) = s.head.filter(|h| h.is_finite()) {
            match self.still_at {
                Some(at) if (h - at).length() <= VIEW_STILL_M => {}
                _ => {
                    self.still_at = Some(h);
                    self.still_since = now_us.max(1);
                }
            }
        }
        let still_for = match self.still_since {
            0 => 0,
            since => now_us.saturating_sub(since),
        };
        let still = still_for
            >= if s.engine || s.hotwire == Some(false) {
                VIEW_STILL_US
            } else {
                VIEW_STILL_OFF_US
            };
        if !s.engine {
            self.engine_since = 0;
        } else if self.engine_since == 0 {
            self.engine_since = now_us.max(1);
        }
        let been = now_us.saturating_sub(self.since);
        let over = match self.phase {
            1 => {
                s.speed > VIEW_DRIVE_MPS
                    || been >= VIEW_IN_MOST_US
                    || (been >= VIEW_IN_LEAST_US
                        && self.engine_since != 0
                        && now_us.saturating_sub(self.engine_since) >= VIEW_ENGINE_US)
                    || (still && been >= VIEW_SOON_US && s.hotwire != Some(true))
            }
            2 => s.out_first || s.stands || been >= VIEW_OUT_MOST_US,
            _ => true,
        };
        if over {
            self.phase = 0;
        }
        let want = self.phase != 0;
        if want == self.on {
            self.waits_since = 0;
        } else if s.busy
            && (self.waits_since == 0 || now_us.saturating_sub(self.waits_since) < VIEW_BUSY_US)
        {
            // Not in the middle of a shot.
            if self.waits_since == 0 {
                self.waits_since = now_us.max(1);
            }
        } else {
            self.on = want;
            self.waits_since = 0;
        }
        self.on
    }
}

/// (`veh_ride`, bumps.rs) The pitch and roll of a frame (rad).
pub fn tilt_of(b: [Vec3; 3]) -> (f32, f32) {
    let r = rotation_of(b);
    (r.pitch, r.roll)
}

/// (`veh_ride`) The frame `b` with another pitch and roll: its heading is not touched.
pub fn with_tilt(b: [Vec3; 3], pitch: f32, roll: f32) -> [Vec3; 3] {
    basis_of(Rotation {
        pitch,
        roll,
        yaw: rotation_of(b).yaw,
    })
}

/// The heading of a frame (radians).
pub fn heading(b: [Vec3; 3]) -> f32 {
    heading_of(Vec3::new(b[1].x, b[1].y, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn the_engine_starting_is_seen_once_and_only_in_the_same_vehicle() {
        let mut e = Engine::NEW;
        // Got into a car that is off, the wires, then it runs: once.
        assert!(!e.step(0x1000, Some(false)));
        assert!(!e.step(0x1000, Some(false)));
        assert!(e.step(0x1000, Some(true)));
        assert!(!e.step(0x1000, Some(true)));
        // Got into one that runs already, or from a stopped one to a running one: not a start.
        let mut e = Engine::NEW;
        assert!(!e.step(0x1000, Some(true)));
        assert!(!e.step(0x1000, Some(false)));
        assert!(!e.step(0x2000, Some(true)));
        // On foot in between, or the engine not read: nothing is carried over.
        assert!(!e.step(0x2000, Some(false)));
        assert!(!e.step(0, None));
        assert!(!e.step(0x2000, Some(true)));
        assert!(!e.step(0x2000, None));
        // Stalled in a crash and running again in the same ride: not a start, hot-wired before or
        // got into with the engine running. Out and in again: counted anew.
        for first in [false, true] {
            let mut e = Engine::NEW;
            assert!(!e.step(0x1000, Some(first)));
            assert_eq!(e.step(0x1000, Some(true)), !first);
            for _ in 0..2 {
                assert!(!e.step(0x1000, Some(false)));
                assert!(!e.step(0x1000, None));
                assert!(!e.step(0x1000, Some(false)));
                assert!(!e.step(0x1000, Some(true)));
            }
            assert!(!e.step(0, None));
            assert!(!e.step(0x1000, Some(false)));
            assert!(e.step(0x1000, Some(true)));
        }
        // (The only test that uses this static.) Told to the per-call update once, and not late.
        assert!(!take_engine_start(1_000_000));
        engine_started(1_000_000);
        assert!(take_engine_start(1_200_000));
        assert!(!take_engine_start(1_200_001));
        engine_started(2_000_000);
        assert!(!take_engine_start(2_000_000 + ENGINE_FRESH_US));
        assert!(!take_engine_start(2_000_000 + ENGINE_FRESH_US));
    }

    #[test]
    fn the_trunk_is_drawn_again_a_moment_after_the_last_word() {
        // (The only test that uses these statics.)
        assert!(!entry_hides(1_000_000));
        set_entry_hide(true, 1_000_000);
        set_entry_hide(true, 1_025_000);
        assert!(entry_hides(1_030_000));
        assert_eq!(entry_hide_times(), 1);
        // Over: still not drawn for the hold, then drawn.
        set_entry_hide(false, 1_050_000);
        assert!(entry_hides(1_050_000));
        set_entry_hide(false, 1_025_000 + TRUNK_HOLD_US);
        assert!(!entry_hides(1_025_000 + TRUNK_HOLD_US));
        // Told nothing more (the view given up): drawn.
        set_entry_hide(true, 5_000_000);
        assert_eq!(entry_hide_times(), 2);
        assert!(!entry_hides(5_000_000 + 2 * TRUNK_HOLD_US));
    }

    /// What the entry's view is told: (inside, engine, speed, stands, busy).
    fn seen(inside: bool, engine: bool, speed: f32, stands: bool, busy: bool) -> EntrySeen {
        EntrySeen {
            inside,
            engine,
            speed,
            stands,
            busy,
            head: None,
            out_first: false,
            hotwire: None,
        }
    }

    #[test]
    fn the_view_comes_back_as_soon_as_the_character_sits_still() {
        let head = |z: f32| Some(Vec3::new(0.0, 0.1, z));
        let sits = |engine: bool, z: f32| EntrySeen {
            head: head(z),
            ..seen(true, engine, 0.0, false, false)
        };
        let foot = seen(false, false, 0.0, true, false);
        let (mut v, mut now) = (EntryView::NEW, 1_000_000u64);
        view(&mut v, true, foot, &mut now, 1.0);
        // Sitting down, the engine on already: the head still moves, from behind.
        let mut z = 0.2;
        for _ in 0..30 {
            now += 33_000;
            z += 0.03;
            assert!(v.step(true, sits(true, z), now));
        }
        // Still: the player's own view within half a second (it was 2.5 s and more).
        now += 33_000;
        assert!(v.step(true, sits(true, z), now));
        assert!(!view(&mut v, true, sits(true, z), &mut now, 0.45));
        // The wires: the head moves with the engine off, from behind until it runs.
        let mut v = EntryView::NEW;
        view(&mut v, true, foot, &mut now, 1.0);
        for i in 0..180 {
            now += 33_000;
            let z = 0.5 + 0.05 * ((i / 10) % 2) as f32;
            assert!(v.step(true, sits(false, z), now), "{i}");
        }
        assert!(!view(&mut v, true, sits(true, 0.5), &mut now, 0.5));
        // Sitting still with the engine off (a car that does not start by itself): the
        // player's own view after 1.5 s, not before.
        let mut v = EntryView::NEW;
        view(&mut v, true, foot, &mut now, 1.0);
        assert!(view(&mut v, true, sits(false, 0.6), &mut now, 1.3));
        assert!(!view(&mut v, true, sits(false, 0.6), &mut now, 0.4));
        // A head that cannot be read: as before (2.5 s, the engine on for 1 s).
        let mut v = EntryView::NEW;
        view(&mut v, true, foot, &mut now, 1.0);
        let blind = seen(true, true, 0.0, false, false);
        assert!(view(&mut v, true, blind, &mut now, 2.3));
        assert!(!view(&mut v, true, blind, &mut now, 0.4));
    }

    #[test]
    fn a_hotwire_that_is_known_keeps_the_view_behind_for_all_of_it() {
        let sits = |hotwire: bool| EntrySeen {
            head: Some(Vec3::new(0.0, 0.1, 0.6)),
            hotwire: Some(hotwire),
            ..seen(true, false, 0.0, false, false)
        };
        let foot = seen(false, false, 0.0, true, false);
        let (mut v, mut now) = (EntryView::NEW, 1_000_000u64);
        view(&mut v, true, foot, &mut now, 1.0);
        // At the wires with the head still: from behind all the same.
        assert!(view(&mut v, true, sits(true), &mut now, 8.0));
        // Over, the engine still off for a moment: the own view within half a second.
        assert!(!view(&mut v, true, sits(false), &mut now, 0.45));
        // No hotwire at all, the engine off: as soon as the head is still, not after 1.5 s.
        let mut v = EntryView::NEW;
        view(&mut v, true, foot, &mut now, 1.0);
        assert!(!view(&mut v, true, sits(false), &mut now, 0.5));
    }

    #[test]
    fn getting_out_with_the_own_eyes_is_never_from_behind() {
        let (mut v, mut now) = (EntryView::NEW, 1_000_000u64);
        let sits = seen(true, true, 0.0, false, false);
        let foot = seen(false, false, 0.0, true, false);
        view(&mut v, true, foot, &mut now, 1.0);
        view(&mut v, true, sits, &mut now, 5.0);
        let out = EntrySeen {
            out_first: true,
            ..seen(false, false, 0.0, false, false)
        };
        assert!(!view(&mut v, true, out, &mut now, 0.034));
        assert!(!view(&mut v, true, out, &mut now, 3.0));
        // Without it: from behind, as before.
        view(&mut v, true, sits, &mut now, 5.0);
        let climbs = seen(false, false, 0.0, false, false);
        assert!(view(&mut v, true, climbs, &mut now, 1.0));
    }

    /// What the door is told: on foot `d` m from the vehicle, its door `door` open.
    fn at_door(pressed: bool, d: f32, door: f32) -> DoorSeen {
        DoorSeen {
            pressed,
            inside: false,
            near: Some(d),
            door,
            stick: 0.0,
            speed: 0.0,
            task_gone: false,
            entering: false,
            busy: false,
        }
    }

    #[test]
    fn the_task_of_getting_in_is_a_sign_at_once_and_keeps_it_going() {
        let (mut v, mut now) = (EntryDoor::NEW, 1_000_000u64);
        let task = |stick: f32| DoorSeen {
            entering: true,
            stick,
            ..at_door(false, 1.5, 0.0)
        };
        // Not without the press.
        assert!(!door(&mut v, task(0.0), &mut now, 0.5));
        // After it: at the first call, the stick pushed or not.
        let mut v = EntryDoor::NEW;
        door(&mut v, at_door(true, 1.5, 0.0), &mut now, 0.034);
        assert!(door(&mut v, task(0.9), &mut now, 0.034));
        // A break-in: 12 s at the door with nothing else going on, the stick held: still on.
        assert!(door(&mut v, task(0.9), &mut now, 12.0));
        // The task ends without the character in (given up): the own view within 2 s.
        assert!(!door(&mut v, at_door(false, 1.5, 0.0), &mut now, 2.1));
        assert_eq!(v.take().map(|t| t.why), Some(SIGN_ENTER));
        // It never ends: 25 s at most.
        let mut v = EntryDoor::NEW;
        door(&mut v, at_door(true, 1.5, 0.0), &mut now, 0.034);
        assert!(door(&mut v, task(0.0), &mut now, 24.5));
        assert!(!door(&mut v, task(0.0), &mut now, 1.0));
        assert_eq!(v.take().map(|t| t.end), Some(END_LONG));
    }

    fn door(v: &mut EntryDoor, s: DoorSeen, now: &mut u64, secs: f32) -> bool {
        let mut on = false;
        for _ in 0..(secs / 0.033) as u32 {
            *now += 33_000;
            on = v.step(true, s, *now);
        }
        on
    }

    #[test]
    fn the_press_alone_starts_nothing() {
        let (mut v, mut now) = (EntryDoor::NEW, 1_000_000u64);
        assert!(!door(&mut v, at_door(false, 3.0, 0.0), &mut now, 1.0));
        // Pressed by a car, and nothing follows (the button did something else).
        assert!(!door(&mut v, at_door(true, 3.0, 0.0), &mut now, 0.2));
        assert!(v.watches());
        assert!(!door(&mut v, at_door(false, 3.0, 0.0), &mut now, 2.5));
        assert!(!v.watches() && v.take().is_none());
        // A door that opens with no press (someone else gets in): nothing.
        assert!(!door(&mut v, at_door(false, 3.0, 0.6), &mut now, 2.0));
        // No vehicle near at the press: nothing, whatever follows.
        let far = DoorSeen {
            near: None,
            ..at_door(true, 0.0, 0.0)
        };
        assert!(!door(&mut v, far, &mut now, 0.2));
        assert!(!v.watches());
        let mut v = EntryDoor::NEW;
        assert!(!door(&mut v, at_door(true, 9.0, 0.0), &mut now, 0.2));
        assert!(!v.watches());
        // Walking to the car with the stick after the press: the player's own doing.
        let mut v = EntryDoor::NEW;
        door(&mut v, at_door(true, 4.0, 0.0), &mut now, 0.1);
        let mut d = 4.0;
        for _ in 0..40 {
            now += 33_000;
            d -= 0.05;
            let s = DoorSeen {
                stick: 0.9,
                speed: 1.5,
                ..at_door(false, d, 0.0)
            };
            assert!(!v.step(true, s, now));
        }
        // The setting off: nothing.
        let mut v = EntryDoor::NEW;
        v.step(false, at_door(true, 2.0, 0.0), now + 33_000);
        assert!(!v.step(false, at_door(false, 2.0, 0.5), now + 66_000));
    }

    #[test]
    fn the_door_opening_after_the_press_starts_it() {
        let (mut v, mut now) = (EntryDoor::NEW, 1_000_000u64);
        door(&mut v, at_door(false, 1.5, 0.0), &mut now, 0.5);
        now += 33_000;
        let press = now;
        v.step(true, at_door(true, 1.5, 0.0), now);
        assert!(!door(&mut v, at_door(false, 1.5, 0.03), &mut now, 0.3));
        assert!(door(&mut v, at_door(false, 1.5, 0.2), &mut now, 0.034));
        let first = now;
        // The door goes on opening, the character climbs in: from behind all along.
        let mut open = 0.2;
        for _ in 0..30 {
            now += 33_000;
            open = (open + 0.04f32).min(1.0);
            assert!(v.step(true, at_door(false, 1.5, open), now));
        }
        // In: this call is still from behind, and the times are told once.
        now += 33_000;
        let inside = DoorSeen {
            inside: true,
            ..at_door(false, 0.3, 1.0)
        };
        assert!(v.step(true, inside, now));
        assert_eq!(
            v.take(),
            Some(DoorTimes {
                press_us: press,
                first_us: first,
                why: SIGN_DOOR,
                end_us: now,
                end: END_IN
            })
        );
        assert!(v.take().is_none());
        assert!(!door(&mut v, inside, &mut now, 1.0));
    }

    #[test]
    fn walking_to_the_door_by_itself_starts_it() {
        let (mut v, mut now) = (EntryDoor::NEW, 1_000_000u64);
        door(&mut v, at_door(true, 4.0, 0.0), &mut now, 0.1);
        let mut d = 4.0;
        let mut on_at = None;
        for i in 0..30 {
            now += 33_000;
            d -= 0.05;
            let s = DoorSeen {
                speed: 1.5,
                ..at_door(false, d, 0.0)
            };
            if v.step(true, s, now) && on_at.is_none() {
                on_at = Some(i);
            }
        }
        // After 0.2 s of it and 15 cm, not at the first step.
        assert!(on_at.is_some_and(|i| (5..12).contains(&i)), "{on_at:?}");
        // The on-foot task gone with the stick at rest (a slim jim at the door): the same.
        let mut v = EntryDoor::NEW;
        door(&mut v, at_door(true, 1.0, 0.0), &mut now, 0.1);
        let jim = DoorSeen {
            task_gone: true,
            ..at_door(false, 1.0, 0.0)
        };
        assert!(!door(&mut v, jim, &mut now, 0.1));
        assert!(door(&mut v, jim, &mut now, 0.2));
        // And it goes on for as long as the task is gone, up to 8 s in all.
        assert!(door(&mut v, jim, &mut now, 7.0));
        assert!(!door(&mut v, jim, &mut now, 1.0));
        assert_eq!(
            v.take().map(|t| (t.why, t.end)),
            Some((SIGN_TASK, END_LONG))
        );
    }

    #[test]
    fn the_door_gives_the_own_view_back() {
        let begun = |now: &mut u64| {
            let mut v = EntryDoor::NEW;
            door(&mut v, at_door(true, 1.5, 0.0), now, 0.1);
            assert!(door(&mut v, at_door(false, 1.5, 0.3), now, 0.1));
            v
        };
        let mut now = 1_000_000u64;
        // The stick: within a third of a second.
        let mut v = begun(&mut now);
        let away = DoorSeen {
            stick: 0.9,
            ..at_door(false, 1.5, 0.3)
        };
        assert!(door(&mut v, away, &mut now, 0.2));
        assert!(!door(&mut v, away, &mut now, 0.2));
        assert_eq!(v.take().map(|t| t.end), Some(END_STICK));
        // Nothing goes on: 2 s.
        let mut v = begun(&mut now);
        assert!(door(&mut v, at_door(false, 1.5, 0.3), &mut now, 1.7));
        assert!(!door(&mut v, at_door(false, 1.5, 0.3), &mut now, 0.4));
        assert_eq!(v.take().map(|t| t.end), Some(END_IDLE));
        // The vehicle gone: at once.
        let mut v = begun(&mut now);
        let gone = DoorSeen {
            near: None,
            ..at_door(false, 0.0, 0.0)
        };
        assert!(!door(&mut v, gone, &mut now, 0.034));
        assert_eq!(v.take().map(|t| t.end), Some(END_GONE));
        // A trigger held: it does not start under it.
        let mut v = EntryDoor::NEW;
        door(&mut v, at_door(true, 1.5, 0.0), &mut now, 0.1);
        let shot = DoorSeen {
            busy: true,
            ..at_door(false, 1.5, 0.3)
        };
        assert!(!door(&mut v, shot, &mut now, 0.5));
        assert!(door(&mut v, at_door(false, 1.5, 0.3), &mut now, 0.034));
        // Calls that stopped for a while (a scene): nothing goes on after them.
        now += 5_000_000;
        assert!(!door(&mut v, at_door(false, 1.5, 0.5), &mut now, 1.0));
    }

    #[test]
    fn getting_out_faces_away_from_the_vehicle() {
        // A car that faces north (forward +y, right +x), the driver on its left.
        let car = |ped: Vec3| ExitSeen {
            car: true,
            wheels: 4,
            at: Vec3::new(10.0, 20.0, 0.5),
            axes: [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ],
            speed: 0.2,
            ped,
            asked: true,
            fallen: false,
        };
        let left = car(Vec3::new(9.6, 20.2, 0.6));
        let right = car(Vec3::new(10.4, 20.2, 0.6));
        let back_left = car(Vec3::new(9.6, 19.2, 0.6));
        let west = heading_of(Vec3::new(-1.0, 0.0, 0.0));
        let east = heading_of(Vec3::new(1.0, 0.0, 0.0));
        assert!((exit_outward(left).unwrap() - west).abs() < 1e-4);
        assert!((exit_outward(right).unwrap() - east).abs() < 1e-4);
        assert!((exit_outward(back_left).unwrap() - west).abs() < 1e-4);
        assert!((west - east).abs() > 3.0);
        // Left as it was: a bike, a boat, pulled out, fallen, at speed, on its roof, the middle.
        assert!(exit_outward(ExitSeen { car: false, ..left }).is_err());
        assert!(exit_outward(ExitSeen { wheels: 0, ..left }).is_err());
        assert!(exit_outward(ExitSeen {
            asked: false,
            ..left
        })
        .is_err());
        assert!(exit_outward(ExitSeen {
            fallen: true,
            ..left
        })
        .is_err());
        assert!(exit_outward(ExitSeen { speed: 9.0, ..left }).is_err());
        assert!(exit_outward(ExitSeen {
            speed: f32::NAN,
            ..left
        })
        .is_err());
        let mut roof = left;
        roof.axes[2] = Vec3::new(0.0, 0.0, -1.0);
        assert!(exit_outward(roof).is_err());
        assert!(exit_outward(car(Vec3::new(10.05, 20.0, 0.6))).is_err());
        assert!(exit_outward(car(Vec3::new(f32::NAN, 20.0, 0.6))).is_err());
    }

    /// `secs` of calls 33 ms apart from `*now`; what the view was at the last one.
    fn view(v: &mut EntryView, set: bool, s: EntrySeen, now: &mut u64, secs: f32) -> bool {
        let mut on = false;
        for _ in 0..(secs / 0.033) as u32 {
            *now += 33_000;
            on = v.step(set, s, *now);
        }
        on
    }

    #[test]
    fn getting_in_is_seen_from_behind_until_the_vehicle_is_ready() {
        let (mut v, mut now) = (EntryView::NEW, 1_000_000u64);
        // On foot: first person. Seated when VR came on: first person too.
        assert!(!view(
            &mut v,
            true,
            seen(false, false, 0.0, true, false),
            &mut now,
            2.0
        ));
        let mut seated = EntryView::NEW;
        assert!(!view(
            &mut seated,
            true,
            seen(true, true, 0.0, false, false),
            &mut 1_000_000,
            5.0
        ));
        // In, the engine off (the wires): from behind, for as long as it takes.
        assert!(v.step(true, seen(true, false, 0.0, false, false), now + 33_000));
        assert!(view(
            &mut v,
            true,
            seen(true, false, 0.0, false, false),
            &mut now,
            9.0
        ));
        // The engine starts: a second more, then the seat.
        assert!(view(
            &mut v,
            true,
            seen(true, true, 0.0, false, false),
            &mut now,
            0.9
        ));
        assert!(!view(
            &mut v,
            true,
            seen(true, true, 0.0, false, false),
            &mut now,
            0.3
        ));
        // And it stays the seat's, driving and standing still.
        assert!(!view(
            &mut v,
            true,
            seen(true, true, 20.0, false, false),
            &mut now,
            5.0
        ));
        assert!(!view(
            &mut v,
            true,
            seen(true, false, 0.0, false, false),
            &mut now,
            5.0
        ));
        // Out: from behind until the character stands.
        assert!(view(
            &mut v,
            true,
            seen(false, false, 0.0, false, false),
            &mut now,
            1.0
        ));
        assert!(!view(
            &mut v,
            true,
            seen(false, false, 0.0, true, false),
            &mut now,
            0.1
        ));
        // Into one whose engine runs already: not before the door is shut (2.5 s), unless it
        // drives off.
        assert!(view(
            &mut v,
            true,
            seen(true, true, 0.0, false, false),
            &mut now,
            2.3
        ));
        assert!(!view(
            &mut v,
            true,
            seen(true, true, 0.0, false, false),
            &mut now,
            0.4
        ));
        view(
            &mut v,
            true,
            seen(false, false, 0.0, true, false),
            &mut now,
            1.0,
        );
        assert!(view(
            &mut v,
            true,
            seen(true, true, 0.0, false, false),
            &mut now,
            0.5
        ));
        assert!(!view(
            &mut v,
            true,
            seen(true, true, 3.0, false, false),
            &mut now,
            0.1
        ));
    }

    #[test]
    fn the_entrys_view_always_gives_the_players_own_back() {
        let (mut v, mut now) = (EntryView::NEW, 1_000_000u64);
        let foot = seen(false, false, 0.0, true, false);
        let wires = seen(true, false, 0.0, false, false);
        view(&mut v, true, foot, &mut now, 1.0);
        // A hotwire never finished: 30 s at most.
        assert!(view(&mut v, true, wires, &mut now, 29.0));
        assert!(!view(&mut v, true, wires, &mut now, 1.5));
        // Pulled out again in the middle (an interrupted entry), and never seen to stand (dead
        // on the road): 5 s at most.
        let mut v = EntryView::NEW;
        view(&mut v, true, foot, &mut now, 1.0);
        assert!(view(&mut v, true, wires, &mut now, 2.0));
        let down = seen(false, false, 0.0, false, false);
        assert!(view(&mut v, true, down, &mut now, 4.5));
        assert!(!view(&mut v, true, down, &mut now, 1.0));
        // The setting switched off in the middle: at once.
        view(&mut v, true, wires, &mut now, 1.0);
        assert!(!v.step(false, wires, now + 33_000));
        // A scene or VR off in the middle (no calls for a while): first person after it, and
        // no getting in is made up from what changed meanwhile.
        let mut v = EntryView::NEW;
        view(&mut v, true, foot, &mut now, 1.0);
        assert!(view(&mut v, true, wires, &mut now, 2.0));
        now += 8_000_000;
        assert!(!view(&mut v, true, wires, &mut now, 3.0));
        now += 8_000_000;
        assert!(!view(&mut v, true, foot, &mut now, 3.0));
    }

    #[test]
    fn the_view_does_not_change_in_the_middle_of_a_shot() {
        let (mut v, mut now) = (EntryView::NEW, 1_000_000u64);
        view(
            &mut v,
            true,
            seen(false, false, 0.0, true, false),
            &mut now,
            1.0,
        );
        // Shooting while getting in: the view stays the eyes' until the trigger is let go.
        assert!(!view(
            &mut v,
            true,
            seen(true, false, 0.0, false, true),
            &mut now,
            2.0
        ));
        assert!(view(
            &mut v,
            true,
            seen(true, false, 0.0, false, false),
            &mut now,
            0.1
        ));
        // And back the same way; but a trigger held for good does not keep it for ever (4 s).
        assert!(view(
            &mut v,
            true,
            seen(true, true, 5.0, false, true),
            &mut now,
            3.5
        ));
        assert!(!view(
            &mut v,
            true,
            seen(true, true, 5.0, false, true),
            &mut now,
            1.0
        ));
    }

    /// The trunk's word over calls 30 ms apart from `t0`: (`off`, `entering`, `engine`) each.
    fn hides(h: &mut EntryHide, t0: u64, calls: &[(Option<Vec3>, bool, bool)]) -> Vec<bool> {
        calls
            .iter()
            .enumerate()
            .map(|(k, c)| h.step(c.0, c.1, c.2, t0 + k as u64 * 30_000))
            .collect()
    }

    #[test]
    fn getting_in_the_trunk_goes_at_once_and_comes_back_with_the_head() {
        let mut h = EntryHide::NEW;
        let at = |x: f32, y: f32, z: f32| Some(Vec3::new(x, y, z));
        // The head at the eye: drawn. Ahead, below, beside or above by more than the margin: not,
        // from that very call (no 0.6 s as for the dip).
        assert!(!h.step(at(0.0, 0.03, 0.0), true, false, 1_000_000));
        assert!(h.step(at(0.0, 0.10, 0.0), true, false, 1_030_000));
        for off in [
            at(0.0, 0.0, -0.10),
            at(0.3, 0.0, 0.0),
            at(0.0, 0.0, 0.2),
            at(0.0, -0.3, -0.3),
        ] {
            let mut h = EntryHide::NEW;
            assert!(h.step(off, true, true, 1_000_000));
        }
        // Between the two margins it stays as it is, and it is drawn again only with the head
        // back at the eye.
        assert!(h.step(at(0.0, 0.06, 0.0), true, false, 1_060_000));
        assert!(!h.step(at(0.0, 0.03, 0.0), true, false, 1_090_000));
        assert!(!h.step(at(0.0, 0.06, 0.0), true, false, 1_120_000));
        // Not read (third person, a scene, out again): drawn.
        assert!(h.step(at(0.0, 0.3, 0.0), true, false, 1_150_000));
        assert!(!h.step(None, true, false, 1_180_000));
        assert!(!h.step(at(f32::NAN, 0.0, 0.0), true, false, 1_210_000));
    }

    #[test]
    fn a_head_that_shakes_about_the_margin_does_not_make_the_trunk_blink() {
        // 6 s of a head 6.5 cm +- 2 cm from the eye (across the margin to go, never back to the one
        // to come back): it goes once and stays away.
        let mut h = EntryHide::NEW;
        let calls: Vec<_> = (0..200)
            .map(|k| {
                let far = 0.065 + 0.02 * libm::sinf(k as f32 * 1.3);
                (Some(Vec3::new(0.0, far, 0.0)), true, false)
            })
            .collect();
        let said = hides(&mut h, 1_000_000, &calls);
        assert!(said.windows(2).filter(|w| w[0] != w[1]).count() <= 1);
        assert!(said[199]);
        // And a head back for one call only is bridged by the word's own hold (`Told`).
        let t = Told::new();
        t.tell(true, 1_000_000);
        t.tell(false, 1_030_000);
        assert!(t.holds(1_030_000));
        t.tell(true, 1_060_000);
        assert!(t.holds(1_060_000));
        assert_eq!(t.times.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn the_trunk_always_comes_back_after_getting_in() {
        let away = Some(Vec3::new(0.0, 0.15, -0.12));
        // The getting in over with the head still away and the engine running (a seat learnt a
        // little off): 3 s more at most, and then not again while the head stays there.
        let mut h = EntryHide::NEW;
        assert!(h.step(away, true, true, 1_000_000));
        let said = hides(&mut h, 1_030_000, &[(away, false, true); 400]);
        assert!(said[0] && said[95]);
        assert!(said[101..].iter().all(|s| !s));
        // The same with the engine off (a hotwire that outlasts the entry): 10 s more at most.
        let mut h = EntryHide::NEW;
        assert!(h.step(away, true, false, 1_000_000));
        let said = hides(&mut h, 1_030_000, &[(away, false, false); 600]);
        assert!(said[330] && said[340..].iter().all(|s| !s));
        // Back at the eye once, it may go again: bent to the wires with the engine off, but not
        // for a lean with it running.
        let near = Some(Vec3::new(0.0, 0.01, 0.0));
        assert!(!h.step(near, false, false, 30_000_000));
        assert!(h.step(away, false, false, 30_030_000));
        assert!(!h.step(near, false, true, 30_060_000));
        assert!(!h.step(away, false, true, 30_090_000));
        // A new getting in after one that ran out hides again.
        let mut h = EntryHide::NEW;
        h.step(away, true, true, 1_000_000);
        hides(&mut h, 1_030_000, &[(away, false, true); 200]);
        assert!(!h.step(away, false, true, 8_000_000));
        assert!(h.step(away, true, true, 8_030_000));
        // The word to the timer runs out by itself when the hook says no more (a scene, VR off,
        // out of the vehicle, dead): two holds after the last one.
        let t = Told::new();
        t.tell(true, 1_000_000);
        assert!(t.holds(1_000_000 + TRUNK_HOLD_US));
        assert!(!t.holds(1_000_000 + 2 * TRUNK_HOLD_US));
    }

    #[test]
    fn getting_in_the_head_is_followed_until_it_sits() {
        let seat = Vec3::new(0.0, 0.05, 0.6);
        let low = Vec3::new(0.0, 0.0, 0.3);
        let got_in = || {
            let mut t = Track::NEW;
            t.step(false, None, 500_000);
            t.step(true, Some(u32::MAX), 1_000_000);
            t
        };
        // The head sits after `rise_us`, shaken by `shake` m: how long it was followed (us).
        let followed = |mut t: Track, rise_us: f32, shake: f32| {
            let mut now = 1_000_000u64;
            while t.following(now) {
                now += 25_000;
                let k = ((now - 1_000_000) as f32 / rise_us).min(1.0);
                let s = shake * libm::sinf(now as f32 * 1e-5);
                t.follow_head(seat - low * (1.0 - k) + Vec3::new(0.0, s, s), 0.025, now);
                assert!(now < 20_000_000);
            }
            now - 1_000_000
        };
        // A car: seated before the usual time is over. Followed for that time and no more.
        assert!(followed(got_in(), 1.5e6, 0.0).abs_diff(FOLLOW_US) <= 25_000);
        // A bus: still on its way up then. Followed until it has all but sat for half a second.
        let bus = followed(got_in(), 4.0e6, 0.0);
        assert!((4_200_000..4_700_000).contains(&bus), "{bus}");
        // A head that never sits still (the road): not for ever.
        assert!(followed(got_in(), 1.5e6, 0.05).abs_diff(FOLLOW_MOST_US) <= 25_000);
        // Getting out it is the usual time, whatever the head does (it walks away).
        let mut t = Track::NEW;
        t.step(true, Some(u32::MAX), 500_000);
        t.step(false, None, 1_000_000);
        assert!(followed(t, 9.0e6, 0.05).abs_diff(FOLLOW_US) <= 25_000);
        // No head read at all: the usual time.
        let t = got_in();
        assert!(t.following(1_000_000 + FOLLOW_US - 1));
        assert!(!t.following(1_000_000 + FOLLOW_US));
    }

    #[test]
    fn the_left_hand_at_the_wheel() {
        // On the rim: at the left, at the top, at the bottom.
        for at in [(-0.19, 0.45, -0.35), (0.0, 0.50, -0.17), (0.0, 0.38, -0.52)] {
            assert!(
                by_the_wheel(false, Place::CAR, Vec3::new(at.0, at.1, at.2)),
                "{at:?}"
            );
        }
        // Out of the window, up before the eyes, in the lap, at the chest, behind.
        for at in [
            (-0.55, 0.35, -0.20),
            (-0.10, 0.55, 0.0),
            (-0.15, 0.25, -0.70),
            (-0.15, 0.08, -0.35),
            (-0.2, -0.3, -0.3),
        ] {
            assert!(
                !by_the_wheel(false, Place::CAR, Vec3::new(at.0, at.1, at.2)),
                "{at:?}"
            );
        }
        // Raised to aim from the window or beside the face; with the gun out, also over the rim.
        for at in [(-0.35, 0.33, -0.15), (-0.20, 0.20, -0.15)] {
            assert!(
                !by_the_wheel(false, Place::CAR, Vec3::new(at.0, at.1, at.2)),
                "{at:?}"
            );
        }
        let (over, low) = (Vec3::new(0.0, 0.50, -0.17), Vec3::new(-0.19, 0.45, -0.35));
        assert!(may_take(false, false, over) && !may_take(true, true, over));
        assert!(may_take(true, true, low) && !may_take(true, false, low));
        // It does not flicker at the edge.
        let edge = Vec3::new(-0.39, 0.45, -0.35);
        assert!(!by_the_wheel(false, Place::CAR, edge) && by_the_wheel(true, Place::CAR, edge));
        assert!(!by_the_wheel(
            true,
            Place::CAR,
            Vec3::new(f32::NAN, 0.4, -0.3)
        ));
        // The word for the host, and that it goes stale.
        let rim = Some(Vec3::new(-0.19, 0.45, -0.35));
        assert!(left_hand(rim, Place::CAR, 1_000_000) && !left_hand(rim, Place::CAR, 1_020_000));
        assert_eq!(flags(1_100_000), GAME_AT_WHEEL);
        assert_eq!(flags(1_500_000), 0);
        left_hand(rim, Place::CAR, 1_600_000);
        left_hand(None, Place::CAR, 1_620_000);
        assert_eq!(flags(1_620_000), 0);
    }

    #[test]
    fn a_menu_while_getting_in_does_not_use_up_the_following() {
        let mut t = Track::NEW;
        t.step(false, None, 1_000_000);
        t.step(true, None, 2_000_000);
        assert!(t.following(2_900_000) && !t.following(8_000_000));
        // The menu from 2.9 s to 8 s.
        t.stood_still(5_100_000);
        t.step(true, None, 8_020_000);
        let left = FOLLOW_US - 900_000;
        assert!(t.following(8_000_000 + left - 1) && !t.following(8_000_000 + left));
    }

    #[test]
    fn the_place_grows_with_the_games_own_hands() {
        let v = Vec3::new;
        // A lorry (measured in the game): the hand where the game has its own, and lower on the rim.
        let lorry = Place::CAR.with([v(-0.34, 0.20, -0.58), v(0.24, 0.17, -0.58)]);
        for at in [
            v(-0.40, 0.20, -0.58),
            v(-0.34, 0.12, -0.62),
            v(0.0, 0.12, -0.70),
        ] {
            assert!(
                !by_the_wheel(false, Place::CAR, at) && by_the_wheel(false, lorry, at),
                "{at:?}"
            );
        }
        // The window and the lap stay out of it.
        for at in [
            v(-0.55, 0.35, -0.20),
            v(-0.15, 0.20, -0.80),
            v(-0.15, 0.03, -0.40),
        ] {
            assert!(!by_the_wheel(true, lorry, at), "{at:?}");
        }
        // A car's hands (measured too): only nearer, where its rim is; the lap is out of it.
        let car = Place::CAR.with([v(-0.13, 0.34, -0.13), v(0.16, 0.08, -0.48)]);
        assert!(car.side == Place::CAR.side && car.near == 0.10 && car.low > -0.63);
        assert!(!by_the_wheel(true, car, v(-0.15, 0.25, -0.70)));
        // A hand on the door, on the lap or unknown does not count.
        let off = [
            v(-0.50, 0.20, -0.30),
            v(0.20, 0.20, -0.70),
            v(f32::NAN, 0.2, -0.3),
        ];
        assert_eq!(Place::CAR.with([off[0], off[1]]), Place::CAR);
        assert_eq!(Place::CAR.with([off[2], v(0.0, 0.0, 0.0)]), Place::CAR);
    }

    #[test]
    fn the_wheel_is_where_it_is_on_a_slope_and_with_the_view_turned() {
        let rim = Vec3::new(0.0, 0.50, -0.17);
        for pitch in [-0.45, 0.0, 0.45] {
            let r = Rotation {
                pitch,
                roll: 0.2,
                yaw: 1.0,
            };
            let ped = basis_of(r);
            // The view as the vehicle: what the player sees there is there.
            assert!(near(on_seat(ped, ped, rim), rim));
            // The view still turned from the front by 0.6: the wheel is that much to a side of it.
            let view = turn_in_frame(ped, 0.6);
            let seen = to_frame(view, in_frame(ped, rim));
            assert!(!near(seen, rim) && near(on_seat(view, ped, seen), rim));
        }
    }

    #[test]
    fn basis_of_undoes_rotation_of() {
        for &(p, r, y) in &[
            (0.0, 0.0, 0.0),
            (0.3, 0.0, 1.0),
            (0.0, -0.4, -2.5),
            (-0.2, 0.25, 3.0),
            (0.6, -0.7, 0.4),
        ] {
            let rot = Rotation {
                pitch: p,
                roll: r,
                yaw: y,
            };
            let back = rotation_of(basis_of(rot));
            assert!((back.pitch - p).abs() < 1e-4, "{back:?}");
            assert!((back.roll - r).abs() < 1e-4, "{back:?}");
            assert!(
                viper_rt::math::wrap_angle(back.yaw - y).abs() < 1e-4,
                "{back:?}"
            );
        }
    }

    #[test]
    fn full_tilt_is_the_vehicle_and_none_is_level() {
        let veh = basis_of(Rotation {
            pitch: 0.2,
            roll: -0.3,
            yaw: 1.2,
        });
        let full = cockpit(veh, 1.0, false).unwrap();
        for k in 0..3 {
            assert!(near(full[k], veh[k]));
        }
        let level = cockpit(veh, 0.0, false).unwrap();
        let flat = basis(1.2);
        for k in 0..3 {
            assert!(near(level[k], flat[k]));
        }
        // On its roof or broken: no frame.
        let over = [
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
        ];
        assert!(cockpit(over, 1.0, false).is_none());
        // Its own up stays when the view is turned in it; level, it is the same turn.
        assert!(near(turn_in_frame(over, 0.4)[2], over[2]));
        let level = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::UP];
        assert!(turn_in_frame(level, 0.4)
            .iter()
            .zip(turn_frame(level, 0.4))
            .all(|(a, b)| near(*a, b)));
        // An aircraft may fly on its back.
        assert!(cockpit(over, 1.0, true)
            .unwrap()
            .iter()
            .zip(over)
            .all(|(a, b)| near(*a, b)));
        assert!(cockpit(
            [
                Vec3::new(f32::NAN, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::UP
            ],
            1.0,
            true
        )
        .is_none());
    }

    #[test]
    fn looking_straight_ahead_in_a_car_looks_along_it() {
        let veh = basis_of(Rotation {
            pitch: 0.1,
            roll: 0.05,
            yaw: -0.8,
        });
        let head = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::UP];
        let rot = compose_in(veh, head, 0.0, false);
        assert!(near(basis_of(rot)[1], veh[1]));
        // The head turned 90 degrees left (heading +): the view looks along the car's left.
        let left = basis(core::f32::consts::FRAC_PI_2);
        let rot = compose_in(cockpit(veh, 0.0, false).unwrap(), left, 0.0, false);
        assert!(
            (viper_rt::math::wrap_angle(rot.yaw - (-0.8 + core::f32::consts::FRAC_PI_2))).abs()
                < 1e-4
        );
        let (y, p) = turn_in(cockpit(veh, 0.0, false).unwrap(), rot);
        assert!(
            (y - core::f32::consts::FRAC_PI_2).abs() < 1e-3 && p.abs() < 1e-3,
            "{y} {p}"
        );
    }

    #[test]
    fn compose_in_a_level_frame_is_the_old_compose() {
        // Old compose: pitched about x by body_pitch, then turned by body_yaw.
        let (yaw, pitch) = (0.7f32, 0.2f32);
        let head = basis_of(Rotation {
            pitch: -0.3,
            roll: 0.1,
            yaw: 0.4,
        });
        let frame = basis_of(Rotation {
            pitch,
            roll: 0.0,
            yaw,
        });
        let a = compose_in(frame, head, 0.25, false);
        let (s, c) = (libm::sinf(pitch), libm::cosf(pitch));
        let old = head.map(|v| {
            let [r, f, u] = basis(-0.25);
            let v = r * v.x + f * v.y + u * v.z;
            let v = Vec3::new(v.x, v.y * c - v.z * s, v.y * s + v.z * c);
            let [r, f, u] = basis(yaw);
            r * v.x + f * v.y + u * v.z
        });
        let b = rotation_of(old);
        assert!((a.pitch - b.pitch).abs() < 1e-4 && (a.roll - b.roll).abs() < 1e-4);
        assert!(viper_rt::math::wrap_angle(a.yaw - b.yaw).abs() < 1e-4);
    }

    #[test]
    fn the_head_turn_eats_the_offset_slowly_and_never_past_zero() {
        // Turning the head 0.1 rad (either way) takes 15% of it off the offset.
        assert!((gain(1.0, 0.1, 0.15) - 0.985).abs() < 1e-6);
        assert!((gain(1.0, -0.1, 0.15) - 0.985).abs() < 1e-6);
        assert!((gain(-1.0, 0.1, 0.15) + 0.985).abs() < 1e-6);
        assert_eq!(gain(0.01, 0.2, 0.15), 0.0);
        // A glitch, no gain, nothing to take.
        assert_eq!(gain(1.0, 0.5, 0.15), 1.0);
        assert_eq!(gain(1.0, f32::NAN, 0.15), 1.0);
        assert_eq!(gain(0.0, 0.1, 0.15), 0.0);
        assert_eq!(gain(1.0, 0.1, 0.0), 1.0);
        // Looking round from the door to the wheel and back a few times (2.2 rad, 125 degrees):
        let mut off = 2.2f32;
        let mut sweeps = 0;
        while off > 0.0 && sweeps < 40 {
            for _ in 0..30 {
                off = gain(off, 0.05, 0.15);
            }
            sweeps += 1;
        }
        assert!(off == 0.0 && sweeps <= 10, "{off} after {sweeps}");
    }

    #[test]
    fn sitting_down_the_view_comes_round_with_the_body_and_no_faster() {
        // The body still faces the door (1.5 rad off the car): the view waits.
        assert_eq!(sit_turn(1.2, 1.5, 0.02), 1.2);
        // The body has turned to 0.5: the view follows, 0.02 a call.
        assert!((sit_turn(1.2, 0.5, 0.02) - 1.18).abs() < 1e-6);
        assert!((sit_turn(-1.2, 0.5, 0.02) + 1.18).abs() < 1e-6);
        // Never past the body, never past zero.
        assert!((sit_turn(0.51, 0.5, 0.02) - 0.5).abs() < 1e-6);
        assert_eq!(sit_turn(0.01, 0.0, 0.02), 0.0);
        assert_eq!(sit_turn(1.0, f32::NAN, 0.02), 1.0);
    }

    #[test]
    fn the_game_camera_is_pushed_towards_the_view() {
        // The view is left of the game's camera (offset +): push left (negative).
        assert!(align_push(1.0) == -32767);
        assert!(align_push(-1.0) == 32767);
        let small = align_push(0.05);
        assert!(small < 0 && small > -20000, "{small}");
    }

    #[test]
    fn turning_a_frame_turns_its_view() {
        let veh = basis_of(Rotation {
            pitch: 0.1,
            roll: -0.2,
            yaw: 0.5,
        });
        let head = basis(0.3);
        let a = compose_in(veh, head, 0.0, false);
        let b = compose_in(turn_frame(veh, 0.4), head, 0.0, false);
        assert!(viper_rt::math::wrap_angle(b.yaw - a.yaw - 0.4).abs() < 1e-4);
        assert!((b.pitch - a.pitch).abs() < 1e-4 && (b.roll - a.roll).abs() < 1e-4);
    }

    #[test]
    fn a_fade_lasts_its_time() {
        assert!(!fading(5));
        start_fade(1_000);
        assert!(fading(1_000) && fading(1_000 + FADE_US - 1) && !fading(1_000 + FADE_US));
        assert!(HOLD_US < FADE_US);
    }

    #[test]
    fn the_cabin_keeps_the_headset_inside() {
        let v = clamp_cabin(Vec3::new(0.9, -0.5, 0.4));
        assert!(near(v, Vec3::new(CABIN_SIDE_M, -CABIN_BACK_M, CABIN_UP_M)));
        assert!(near(
            clamp_cabin(Vec3::new(f32::NAN, 0.0, 0.0)),
            Vec3::new(0.0, 0.0, 0.0)
        ));
    }

    #[test]
    fn getting_in_follows_for_a_moment_and_then_settles() {
        let mut t = Track::NEW;
        assert!(t.step(false, Some(u32::MAX), 1_000).is_none());
        assert!(!t.following(1_000));
        // A seat change pending: following, not settled.
        assert!(t.step(false, Some(0), 2_000).is_some());
        assert!(t.following(2_000));
        // In: still following for FOLLOW_US.
        let line = t.step(true, Some(u32::MAX), 3_000_000).unwrap();
        assert!(line.contains("got in"), "{line}");
        assert!(t.following(3_000_000 + FOLLOW_US - 1));
        assert!(!t.following(3_000_000 + FOLLOW_US));
        assert!(!t.settled(3_000_000 + SEAT_SETTLE_US - 1));
        t.step(true, Some(u32::MAX), 3_000_000 + SEAT_SETTLE_US);
        assert!(t.settled(3_000_000 + SEAT_SETTLE_US));
        assert_eq!((t.ins, t.outs, t.pendings), (1, 0, 1));
        // Out.
        assert!(t
            .step(false, Some(u32::MAX), 9_000_000)
            .unwrap()
            .contains("got out"));
        assert!(t.following(9_000_001));
        assert!(!t.settled(9_000_001));
    }

    #[test]
    fn a_head_thrown_about_leaves_the_calm_picture_where_it_is() {
        // Run 65, 2010 s: 31 cm to the right, 42 ahead and 15 down for 0.4 s, and again and again.
        let seat = Vec3::new(0.0, -0.16, 0.60);
        let off = Vec3::new(0.31, 0.42, -0.15);
        let (mut d, mut w, mut told) = (Duck::NEW, Thrown::NEW, Vec::new());
        let mut held = 0;
        for k in 0..400u64 {
            let t = 1_000_000 + k * 33_000;
            let h = if k % 40 < 12 { seat + off } else { seat };
            assert_eq!(d.calm(Some(h), seat, seat, false, 0.033, t), None);
            held += u32::from(d.holds());
            told.extend(w.step(Some(h - seat), 2.9, t));
        }
        // The eye point waits meanwhile, and the log has the first of it, and one every 5 s.
        assert!(held > 100 && d.times == 10);
        assert!((2..=3).contains(&told.len()), "{}", told.len());
        assert!((told[0].0 - off).length() < 1e-4 && (told[0].2 as i64 - 400_000).abs() < 40_000);
        assert!(d
            .calm(
                Some(Vec3::new(f32::NAN, 0.0, 0.0)),
                seat,
                seat,
                true,
                0.033,
                1
            )
            .is_none());
    }

    #[test]
    fn a_duck_the_player_asks_for_is_small_slow_and_straight_down() {
        let seat = Vec3::new(0.0, -0.16, 0.60);
        let low = seat + Vec3::new(0.10, 0.38, -0.45);
        let (mut d, mut last, mut deep) = (Duck::NEW, seat, 0.0f32);
        for k in 0..240u64 {
            let down = (30..150).contains(&k);
            let h = if down { low } else { seat };
            let at = d.calm(Some(h), seat, seat, down, 0.033, 1_000_000 + k * 33_000);
            let at = at.unwrap_or(seat);
            assert!(
                (at - last).length() <= DUCK_CALM_MPS * 0.033 + DUCK_DONE_M,
                "{k}"
            );
            assert!(at.x == seat.x && at.y == seat.y);
            deep = deep.max(seat.z - at.z);
            last = at;
        }
        assert!(
            deep > DUCK_CALM_M - 0.01 && deep <= DUCK_CALM_M + 1e-4,
            "{deep}"
        );
        assert_eq!(last, seat);
    }

    #[test]
    fn ducking_in_the_seat_takes_the_picture_down_and_back_without_a_jump() {
        let seat = Vec3::new(0.0, 0.05, 0.60);
        let low = Vec3::new(0.10, 0.25, 0.20);
        let mut d = Duck::NEW;
        let (mut t, mut was, mut most) = (1_000_000u64, seat, 0.0f32);
        // Seated for a second, the road shaking the head: the picture is the eye point's.
        for i in 0..40u32 {
            t += 25_000;
            let shake = 0.05 * libm::sinf(i as f32 * 1.7);
            assert!(d
                .step(
                    Some(seat + Vec3::new(0.0, shake, shake)),
                    seat,
                    seat,
                    0.025,
                    t
                )
                .is_none());
        }
        // Down in 0.3 s and kept there, the car shaking the head: there within a second.
        for i in 0..120u32 {
            t += 25_000;
            let k = (i as f32 / 12.0).min(1.0);
            let shake = 0.02 * libm::sinf(i as f32 * 1.7);
            let h = seat + (low - seat) * k + Vec3::new(0.0, 0.0, shake);
            let now = d.step(Some(h), seat, seat, 0.025, t).unwrap_or(seat);
            most = most.max((now - was).length());
            was = now;
            if i == 40 {
                assert!((now - low).length() < 0.06, "{now:?}");
            }
        }
        assert!(d.holds() && d.times == 1);
        // One reading lost: the picture does not go anywhere with it.
        let kept = d.step(None, seat, seat, 0.0, t).unwrap();
        assert!((kept - was).length() < 1e-6);
        // And up again: at the eye point itself in the end.
        let mut last = Some(was);
        for i in 0..80u32 {
            t += 25_000;
            let k = (i as f32 / 12.0).min(1.0);
            last = d.step(Some(low + (seat - low) * k), seat, seat, 0.025, t);
            let now = last.unwrap_or(seat);
            most = most.max((now - was).length());
            was = now;
        }
        assert!(last.is_none() && !d.holds());
        assert!(most < 0.12, "{most}");
    }

    #[test]
    fn a_seat_that_is_low_for_good_is_let_be_taken_anew() {
        let (seat, low) = (Vec3::new(0.0, 0.0, 0.6), Vec3::new(0.0, 0.0, 0.3));
        let mut d = Duck::NEW;
        let mut t = 1_000_000u64;
        for _ in 0..2_390 {
            t += 25_000;
            d.step(Some(low), seat, seat, 0.025, t);
        }
        assert!(d.holds());
        t += 1_000_000;
        d.step(Some(low), seat, seat, 0.025, t);
        assert!(!d.holds());
        // Taken there: the picture ends at the new eye point.
        let mut was = low;
        for _ in 0..80 {
            t += 25_000;
            was = d.step(Some(low), low, low, 0.025, t).unwrap_or(low);
        }
        assert!((was - low).length() < 0.04);
        // A long duck after all: up again with the head, and at rest once the eye point is.
        let (mut most, mut last) = (0.0f32, None);
        for i in 0..80u32 {
            t += 25_000;
            let h = low + (seat - low) * (i as f32 / 12.0).min(1.0);
            let anchor = if i < 60 { low } else { seat };
            last = d.step(Some(h), anchor, anchor, 0.025, t);
            let now = last.unwrap_or(anchor);
            most = most.max((now - was).length());
            was = now;
            if i == 40 {
                assert!((now - seat).length() < 0.05, "{now:?}");
            }
        }
        assert!(last.is_none() && most < 0.08, "{most}");
    }

    /// One ride for the tests: the head's path in the vehicle's axes (m) at `t` seconds after
    /// getting in, as the logs of 31-12-2026 have it. `wires`: bent to the wires from 2 s until
    /// the engine starts at `engine_s`; `seat`: the settled head.
    fn head_at(t: f32, seat: Vec3, wires: bool, engine_s: f32) -> Vec3 {
        let door = seat + Vec3::new(-0.9, 0.1, 0.25);
        let bent = seat + Vec3::new(0.2, 0.33, -0.22);
        let mix = |a: Vec3, b: Vec3, k: f32| a + (b - a) * k.clamp(0.0, 1.0);
        // In through the door, with the dip of the head under the roof.
        let k = t / 2.0;
        let mut h = mix(door, if wires { bent } else { seat }, k);
        h.z -= 0.12 * libm::sinf(k.clamp(0.0, 1.0) * core::f32::consts::PI);
        if wires && t > engine_s {
            h = mix(bent, seat, (t - engine_s) / 0.8);
        }
        // Driving off: a bumpy road.
        if t > engine_s + 1.0 {
            h.z += 0.012 * libm::sinf(t * 23.0);
            h.y += 0.008 * libm::sinf(t * 17.0);
        }
        h
    }

    /// Replays a ride and gives the entry at its end and how long it took (s); checks the
    /// view's speed and how fast it changes on the way.
    fn replay(seat: Vec3, usual: Vec3, learnt: bool, wires: bool, engine_s: f32) -> (Entry, f32) {
        let dt = 0.035f32;
        let mut e = Entry::begin(head_at(0.0, seat, wires, engine_s), learnt, 1_000_000, 1);
        let mut t = 0.0f32;
        let (mut was, mut vel) = (e.at(), Vec3::new(0.0, 0.0, 0.0));
        let mut still_since = 0.0f32;
        let mut last_head = head_at(0.0, seat, wires, engine_s);
        let mut lowest = f32::INFINITY;
        while t < 30.0 {
            t += dt;
            let now = 1_000_000 + (t * 1e6) as u64;
            let head = head_at(t, seat, wires, engine_s);
            if (head - last_head).length() > STILL_M {
                last_head = head;
                still_since = t;
            }
            let at = e.step(
                now,
                dt,
                usual,
                Some(head),
                t >= engine_s,
                t - still_since >= 0.5,
            );
            let v = (at - was) * (1.0 / dt);
            assert!(
                v.length() <= ENTRY_SPEED + 1e-3,
                "speed {} at {t}",
                v.length()
            );
            let a = (v - vel) * (1.0 / dt);
            assert!(
                a.length() <= ENTRY_ACCEL + 1e-2,
                "change {} at {t}",
                a.length()
            );
            (was, vel) = (at, v);
            lowest = lowest.min(at.z);
            if e.over(now) {
                break;
            }
        }
        // Down only for the wires, and then no lower than they are.
        let floor = seat.z.min(usual.z) - if wires { 0.24 } else { 0.02 };
        assert!(lowest > floor, "{lowest}");
        assert_eq!(e.dips, u32::from(wires), "{e:?}");
        if wires {
            assert!(lowest < seat.z - 0.12, "{lowest}");
        }
        (e, t)
    }

    #[test]
    fn getting_in_is_one_calm_movement_to_a_seat_ridden_before() {
        let seat = Vec3::new(0.01, -0.19, 0.56);
        // A van hotwired: the engine starts 4 s in. One movement, over once the head is up.
        let (e, t) = replay(seat, seat, true, true, 4.0);
        // (In, down to the wires, up: the last two may run into the first.)
        assert!(e.moves <= 3, "{e:?}");
        assert!(
            (e.at() - seat).length() < 0.03 && t > 4.0 && t < 8.5,
            "{t} {e:?}"
        );
        assert!(e.most_step < ENTRY_SPEED * 0.035 + 1e-4);
        // The same with its engine running already: one movement, over a little after 2.5 s.
        let (e, t) = replay(seat, seat, true, false, 0.0);
        assert_eq!(e.moves, 1, "{e:?}");
        assert!((e.at() - seat).length() < 0.03 && t < 4.5, "{t}");
        // The same seat with the head 11 cm from where it was learnt, as it was seen to sit
        // from one ride to the next: still one movement, to the learnt place.
        let learnt = Vec3::new(0.018, -0.045, 0.541);
        let (e, _) = replay(Vec3::new(-0.076, 0.020, 0.532), learnt, true, false, 0.0);
        assert_eq!(e.moves, 1, "{e:?}");
        assert!((e.at() - learnt).length() < 0.01 && !e.at_head());
        // But a seat that sits 9 cm higher now (another seat of it) is gone over to.
        let (e, _) = replay(learnt + Vec3::new(0.0, 0.0, 0.09), learnt, true, false, 0.0);
        assert!(e.moves == 2 && e.at_head(), "{e:?}");
        // A bus (a tall seat, a long way in): the same.
        let bus = Vec3::new(-0.01, 0.04, 0.70);
        let (e, _) = replay(bus, bus, true, false, 0.0);
        assert_eq!(e.moves, 1, "{e:?}");
        assert!((e.at() - bus).length() < 0.03);
    }

    /// Run 46 at 291 s: a model not ridden yet, driven off at once over a road that shakes the head by
    /// 8 cm and more. The view does not go after it.
    #[test]
    fn a_head_the_road_shakes_is_not_gone_after() {
        let usual = SEAT_USUAL;
        let seat = usual + Vec3::new(0.0, 0.20, -0.08);
        for (still_s, moves) in [(5.0f32, 2), (99.0, 1)] {
            let mut e = Entry::begin(usual + Vec3::new(-0.8, 0.0, 0.2), false, 0, 1);
            let (mut now, mut t) = (0u64, 0.0f32);
            while t < 40.0 && !e.over(now) {
                now += 33_000;
                t += 0.033;
                let shake = Vec3::new(0.0, libm::sinf(t * 1.9), libm::sinf(t * 2.7)) * 0.09;
                let still = (still_s..still_s + 0.1).contains(&t);
                let head = seat
                    + if still {
                        Vec3::new(0.0, 0.0, 0.0)
                    } else {
                        shake
                    };
                e.step(now, 0.033, usual, Some(head), true, still);
            }
            assert!(e.moves <= moves && e.path < 1.4, "{still_s}: {e:?}");
            assert!(t < if moves == 2 { 8.0 } else { 16.0 }, "{t}");
        }
    }

    #[test]
    fn a_model_not_ridden_yet_gets_one_movement_and_one_small_correction() {
        // The typical seat is 11 cm off this one's.
        let seat = Vec3::new(0.02, -0.24, 0.58);
        let usual = SEAT_USUAL;
        let (e, t) = replay(seat, usual, false, true, 4.0);
        assert!(e.moves <= 4 && e.may_learn(), "{e:?}");
        assert!(e.at_head() && (e.at() - seat).length() < 0.04, "{e:?}");
        assert!(t < 9.5, "{t}");
        // A bus not ridden yet: 12 cm low at first, then up, no more than that.
        let bus = Vec3::new(-0.01, 0.04, 0.70);
        let (e, _) = replay(bus, usual, false, false, 0.0);
        assert!(e.moves <= 2 && e.at_head(), "{e:?}");
    }

    #[test]
    fn an_engine_that_never_starts_lets_go_in_the_end_and_a_bad_head_moves_nothing() {
        let seat = Vec3::new(0.0, -0.1, 0.6);
        let mut e = Entry::begin(seat + Vec3::new(-0.8, 0.0, 0.2), true, 0, 1);
        let mut now = 0u64;
        while now < ENTRY_MOST_US + 2_000_000 && !e.over(now) {
            now += 35_000;
            e.step(now, 0.035, seat, None, false, false);
        }
        assert!(now > ENTRY_MOST_US && now < ENTRY_MOST_US + 1_000_000);
        assert!((e.at() - seat).length() < 0.01 && e.moves == 1 && !e.at_head());
        // A still head with no engine (a parked car): let go sooner, and nothing moves for it.
        let mut e = Entry::begin(seat + Vec3::new(-0.8, 0.0, 0.2), true, 0, 1);
        let mut at = 0u64;
        while at < ENTRY_MOST_US && !e.over(at) {
            at += 35_000;
            e.step(at, 0.035, seat, Some(seat), false, true);
        }
        assert!(at >= ENTRY_OFF_US && at < ENTRY_OFF_US + 500_000 && e.moves == 1);
        // Numbers that are none: the view stays.
        let at = e.at();
        let nan = Vec3::new(f32::NAN, 0.0, 0.0);
        assert!(near(
            e.step(now + 35_000, 0.035, nan, Some(nan), true, true),
            at
        ));
        assert!(near(
            e.step(now + 70_000, f32::NAN, seat, None, true, true),
            at
        ));
    }

    #[test]
    fn an_entry_left_without_its_steps_is_not_gone_on_with() {
        let seat = Vec3::new(0.0, -0.1, 0.6);
        let begin = || Entry::begin(seat + Vec3::new(-0.8, 0.0, 0.2), true, 1_000_000, 7);
        let run = |e: &mut Entry, from: u64, calls: u64| {
            for i in 1..=calls {
                e.step(from + i * 35_000, 0.035, seat, Some(seat), true, true);
            }
            from + calls * 35_000
        };
        // The view from behind, VR off or a cutscene: no steps for a while. Over, whenever the
        // first person comes back, in this vehicle or another.
        let mut e = begin();
        let now = run(&mut e, 1_000_000, 20);
        assert!(e.goes_on(7, now + 35_000) && e.goes_on(7, now + 900_000));
        assert!(!e.goes_on(7, now + 1_100_000) && !e.goes_on(7, now + 60_000_000));
        // Another vehicle at the very next call (out of one and into the next): over.
        assert!(!e.goes_on(8, now + 35_000) && !e.goes_on(0, now + 35_000));
        // The game's menu for 20 s, 0.7 s in: that time does not count. It goes on, it is not
        // let go at once (the 15 s are not over, nor the 2.5 s), and it ends as without the menu.
        let mut e = begin();
        let now = run(&mut e, 1_000_000, 20);
        e.paused(20_000_000);
        let now = now + 20_000_000;
        assert!(e.goes_on(7, now + 35_000));
        let now = run(&mut e, now, 10);
        assert!(!e.over(now + 1_000_000) && e.released == 0, "{e:?}");
        let mut now = now;
        while !e.over(now) {
            now = run(&mut e, now, 1);
            assert!(now < 30_000_000);
        }
        let took = now - 20_000_000 - 1_000_000;
        assert!((2_500_000..4_500_000).contains(&took), "{took}");
        assert!(e.moves == 1 && (e.at() - seat).length() < 0.03);
        // Without the pause told, the same gap is the end of it.
        let mut e = begin();
        let now = run(&mut e, 1_000_000, 20);
        assert!(!e.goes_on(7, now + 20_000_000));
    }

    #[test]
    fn getting_in_begins_where_the_picture_is() {
        let (followed, attached, head, base) = (
            Vec3::new(0.3, 0.2, 0.5),
            Vec3::new(0.0, 0.1, 0.7),
            Vec3::new(0.1, 0.1, 0.6),
            Vec3::new(0.0, 0.0, 0.66),
        );
        // A seat pending while still on foot: the head is followed already, the picture is there.
        assert!(near(
            entry_from(Some(followed), Some(attached), Some(head), base),
            followed
        ));
        assert!(near(
            entry_from(None, Some(attached), Some(head), base),
            attached
        ));
        assert!(near(entry_from(None, None, Some(head), base), head));
        assert!(near(entry_from(None, None, None, base), base));
        let nan = Vec3::new(f32::NAN, 0.0, 0.0);
        assert!(near(
            entry_from(Some(nan), Some(attached), None, base),
            attached
        ));
        // From there the first call's step is a small one, not a jump.
        let mut e = Entry::begin(followed, false, 0, 1);
        let at = e.step(35_000, 0.035, attached, Some(head), false, false);
        assert!((at - followed).length() < ENTRY_ACCEL * 0.035 * 0.035 + 1e-6);
    }

    #[test]
    fn the_same_car_ends_at_the_same_height_with_and_without_the_wires() {
        let seat = Vec3::new(0.0, 0.0, 0.608);
        // Ridden before, and not: hotwired, with the engine started by the key 3.5 s in, and
        // with it running already.
        for (usual, learnt) in [(seat, true), (SEAT_USUAL, false)] {
            let (a, _) = replay(seat, usual, learnt, true, 4.0);
            let (b, _) = replay(seat, usual, learnt, false, 3.5);
            let (c, _) = replay(seat, usual, learnt, false, 0.0);
            for e in [a, b, c] {
                assert!((e.at().z - seat.z).abs() < 0.02, "{learnt} {e:?}");
                // What is learnt from it is the upright head, never the one at the wires.
                assert!(!e.at_head() || e.may_learn(), "{e:?}");
            }
        }
        // Let go by the clock with the head still down (the engine never ran): nothing is
        // learnt from that.
        let low = seat + Vec3::new(0.2, 0.33, -0.22);
        let mut e = Entry::begin(seat, false, 0, 1);
        let mut now = 0u64;
        while now < ENTRY_MOST_US + 3_000_000 && !e.over(now) {
            now += 35_000;
            e.step(now, 0.035, seat, Some(low), false, true);
        }
        assert!(e.over(now) && e.dips == 1 && !e.may_learn(), "{e:?}");
        assert!(!seat_sane(low - Vec3::new(0.0, 0.0, 0.3)) && seat_sane(seat));
        assert!(seat_sane(Vec3::new(0.0, 0.04, 0.70)) && !seat_sane(Vec3::new(0.0, 0.1, 0.44)));
        // Later in the ride the learnt place goes towards a settled head by degrees, and not
        // towards one far from it.
        let mut s = Seats::NEW;
        s.learn(5, Vec3::new(0.0, -0.13, 0.52));
        for _ in 0..30 {
            s.improve(5, Vec3::new(0.0, -0.13, 0.58));
        }
        assert!((s.of(5).unwrap().z - 0.58).abs() < 0.01);
        s.improve(5, Vec3::new(0.0, 0.4, 0.3));
        assert!((s.of(5).unwrap().z - 0.58).abs() < 0.01);
        s.improve(9, Vec3::new(0.0, 0.0, 0.6));
        assert!(s.of(9).is_none());
    }

    #[test]
    fn a_steady_seat_is_the_middle_of_the_looks() {
        let mut s = Seats::NEW;
        let p = Vec3::new;
        // Run 45 at 251 s: bent to the side, and then run 46's three places for one model.
        assert!(!s.sat(7, p(0.067, 0.013, 0.479)) && s.of(7).is_none());
        assert!(s.sat(7, p(-0.022, 0.146, 0.501)));
        // The next time only the height is the new head's.
        assert!(s.sat(7, p(-0.008, 0.081, 0.499)));
        assert_eq!(s.of(7), Some(p(-0.022, 0.146, 0.499)));
        // Looks at rest, two of them a lean: nothing of the place before there are enough.
        let mut r = Rests::NEW;
        let looks = [0.100, 0.104, 0.020, 0.098, 0.101, 0.160, 0.103];
        for (i, y) in looks.into_iter().enumerate() {
            let m = r.look(p(-0.01, y, 0.50));
            assert_eq!(m.is_some(), i + 1 == SEAT_LOOKS);
            s.steady(7, p(-0.01, y, 0.50), m);
        }
        let at = s.of(7).unwrap();
        assert!((at.y - (0.146 + 0.101) * 0.5).abs() < 1e-4, "{at:?}");
        for _ in 0..10 {
            let m = r.look(p(-0.01, 0.101, 0.50));
            s.steady(7, p(-0.01, 0.101, 0.50), m);
        }
        assert!((s.of(7).unwrap() - p(-0.01, 0.101, 0.50)).length() < 0.002);
        // Looks that do not agree, or to a side: none.
        let mut r = Rests::NEW;
        for i in 0..20 {
            assert!(r.look(p(0.0, 0.03 * (i % 7) as f32, 0.50)).is_none());
            assert!(r.look(p(0.09, 0.1, 0.50)).is_none());
        }
        // A model not known is learnt from the middle.
        s.steady(9, p(0.0, 0.1, 0.5), None);
        assert!(s.of(9).is_none());
        s.steady(9, p(0.0, 0.1, 0.5), Some(p(0.01, 0.09, 0.5)));
        assert_eq!(s.of(9), Some(p(0.01, 0.09, 0.5)));
    }

    #[test]
    fn seats_are_learnt_by_model() {
        let mut s = Seats::NEW;
        assert!(s.of(7).is_none() && s.of(0).is_none());
        s.learn(7, Vec3::new(0.0, -0.2, 0.6));
        s.learn(0, Vec3::new(1.0, 1.0, 1.0));
        s.learn(8, Vec3::new(f32::NAN, 0.0, 0.0));
        assert!(near(s.of(7).unwrap(), Vec3::new(0.0, -0.2, 0.6)));
        assert!(s.of(0).is_none() && s.of(8).is_none());
        s.learn(7, Vec3::new(0.0, -0.1, 0.6));
        assert!(near(s.of(7).unwrap(), Vec3::new(0.0, -0.1, 0.6)));
        for m in 100..116 {
            s.learn(m, Vec3::new(0.0, 0.0, 0.5));
        }
        assert!(s.of(7).is_none() && s.of(115).is_some());
    }

    #[test]
    fn following_smooths_and_jumps_are_kept_apart() {
        let mut t = Track::NEW;
        let a = t.follow_head(Vec3::new(0.0, 0.0, 0.6), 0.0, 1);
        assert!(near(a, Vec3::new(0.0, 0.0, 0.6)));
        let b = t.follow_head(Vec3::new(0.0, 0.0, 0.0), 0.011, 11_001);
        assert!(b.z < 0.6 && b.z > 0.0);
        t.note_eye(Vec3::new(0.0, 0.0, 0.0), false);
        t.note_eye(Vec3::new(0.1, 0.0, 0.0), true);
        t.note_eye(Vec3::new(0.6, 0.0, 0.0), false);
        assert!((t.jump_follow - 0.1).abs() < 1e-5 && (t.jump_other - 0.5).abs() < 1e-5);
        let line = t.describe();
        assert!(line.contains("0.10 m following"), "{line}");
        assert_eq!(t.jump_other, 0.0);
    }
}

#[cfg(test)]
mod arms_tests {
    use super::*;

    const DT: u64 = 25_000;

    /// `n` calls of the same thing; the answer of the last.
    fn run(a: &mut EntryArms, now: &mut u64, n: u32, s: ArmsSeen) -> bool {
        let mut on = false;
        for _ in 0..n {
            *now += DT;
            on = a.step(s, *now);
        }
        on
    }

    fn seen(pressed: bool, inside: bool, task: bool, settled: bool) -> ArmsSeen {
        ArmsSeen {
            pressed,
            inside,
            task,
            settled,
            low: false,
            engine: false,
            upright: settled,
            drives: false,
        }
    }

    #[test]
    fn a_player_who_drives_has_the_arms_back_though_the_task_runs() {
        let (mut a, mut now) = (EntryArms::NEW, 1_000_000u64);
        run(&mut a, &mut now, 2, seen(true, false, false, false));
        let way = ArmsSeen {
            engine: true,
            ..seen(false, true, true, false)
        };
        assert!(run(&mut a, &mut now, 40, way));
        let drives = ArmsSeen {
            drives: true,
            ..way
        };
        // A moment of it is not enough; 0.1 s is.
        assert!(run(&mut a, &mut now, 2, drives));
        assert!(run(&mut a, &mut now, 1, way));
        assert!(run(&mut a, &mut now, 4, drives));
        assert!(!run(&mut a, &mut now, 1, drives));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_DRIVES));
        let [up, task, drove] = a.waits();
        assert!(up.is_none() && task.is_none() && drove.is_some());
        // The task goes on: not begun again.
        assert!(!run(&mut a, &mut now, 200, way));
        // What is driving: any input, or the vehicle moving.
        assert!(!driving_now(0.0, 0.05, 0.1, 0.4));
        assert!(driving_now(1.0, 0.0, 0.0, 0.0) && driving_now(0.0, 0.5, 0.0, 0.0));
        assert!(driving_now(0.0, 0.0, -0.6, 0.0) && driving_now(0.0, 0.0, 0.0, 3.0));
        assert!(!driving_now(f32::NAN, f32::NAN, f32::NAN, f32::NAN));
    }

    #[test]
    fn a_bend_to_the_wires_after_sitting_is_the_same_getting_in() {
        let (mut a, mut now) = (EntryArms::NEW, 1_000_000u64);
        run(&mut a, &mut now, 2, seen(true, false, false, false));
        assert!(run(&mut a, &mut now, 80, seen(false, false, true, false)));
        assert!(run(&mut a, &mut now, 20, seen(false, true, true, false)));
        // It sits: the arms and the body are back at once.
        assert!(!run(&mut a, &mut now, 1, seen(false, true, false, true)));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_SEATED));
        // 1 s later it bends to the wires, for 6 s: unseen again until it sits up.
        assert!(!run(&mut a, &mut now, 40, seen(false, true, false, true)));
        let low = ArmsSeen {
            low: true,
            ..seen(false, true, false, false)
        };
        assert!(run(&mut a, &mut now, 240, low));
        assert!(!run(&mut a, &mut now, 1, seen(false, true, false, true)));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_SEATED));
        // Once the engine has run a lean is nothing, also with it off again.
        let drives = ArmsSeen {
            engine: true,
            ..seen(false, true, false, true)
        };
        run(&mut a, &mut now, 2, drives);
        assert!(!run(&mut a, &mut now, 40, low));
        // Thrown out while bent: over at once.
        let (mut a, mut now) = (EntryArms::NEW, 1_000_000u64);
        run(&mut a, &mut now, 2, seen(true, false, false, false));
        run(&mut a, &mut now, 20, seen(false, true, true, false));
        run(&mut a, &mut now, 1, seen(false, true, false, true));
        assert!(run(&mut a, &mut now, 40, low));
        assert!(!run(&mut a, &mut now, 1, seen(false, false, false, false)));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_OUT));
    }

    #[test]
    fn a_bend_to_the_wires_never_hides_it_for_good() {
        let low = ArmsSeen {
            low: true,
            ..seen(false, true, false, false)
        };
        let sits = seen(false, true, false, true);
        let begin = || {
            let (mut a, mut now) = (EntryArms::NEW, 1_000_000u64);
            run(&mut a, &mut now, 2, seen(true, false, false, false));
            run(&mut a, &mut now, 20, seen(false, true, true, false));
            assert!(!run(&mut a, &mut now, 1, sits));
            (a, now)
        };
        // The own car left off for 20 s, then the wires, bent for ever: 15 s and no more.
        let (mut a, mut now) = begin();
        assert!(!run(&mut a, &mut now, 800, sits));
        assert!(run(&mut a, &mut now, 590, low));
        assert!(!run(&mut a, &mut now, 20, low));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_ENGINE_OFF));
        assert!(!run(&mut a, &mut now, 400, low));
        // A head that goes up and down: three times in a ride.
        let (mut a, mut now) = begin();
        for i in 0..6 {
            assert_eq!(run(&mut a, &mut now, 20, low), i < 3, "{i}");
            assert!(!run(&mut a, &mut now, 20, sits));
        }
        // A minute after it sat it is no getting in.
        let (mut a, mut now) = begin();
        run(&mut a, &mut now, 2400, sits);
        assert!(!run(&mut a, &mut now, 40, low));
    }

    #[test]
    fn the_arms_are_the_games_from_the_first_sign_until_it_sits_as_it_drives() {
        let (mut a, mut now) = (EntryArms::NEW, 1_000_000u64);
        // On foot nothing is asked; the press alone changes nothing, but the task is asked.
        assert!(!run(&mut a, &mut now, 40, seen(false, false, false, false)));
        assert!(!a.asks());
        assert!(!run(&mut a, &mut now, 4, seen(true, false, false, false)));
        assert!(a.asks());
        // The task runs: at the door, into the seat, at the wires with the engine off (10 s).
        assert!(run(&mut a, &mut now, 80, seen(false, false, true, false)));
        assert!(run(&mut a, &mut now, 400, seen(false, true, true, false)));
        assert_eq!(a.take(), None);
        // It sits as it drives: over, told once.
        assert!(!run(&mut a, &mut now, 1, seen(false, true, false, true)));
        let (us, end) = a.take().unwrap();
        assert_eq!(end, ARMS_SEATED);
        assert!((12_000_000..12_200_000).contains(&us), "{us}");
        assert_eq!(a.take(), None);
        assert!(!run(&mut a, &mut now, 400, seen(false, true, false, true)));
        // Getting out with the button down, and held on foot, starts nothing.
        assert!(!run(&mut a, &mut now, 10, seen(true, true, false, true)));
        assert!(!run(&mut a, &mut now, 40, seen(true, false, false, false)));
        assert!(!a.asks());
    }

    #[test]
    fn a_getting_in_that_comes_to_nothing_gives_the_arms_back() {
        let press = |a: &mut EntryArms, now: &mut u64| {
            run(a, now, 2, seen(false, false, false, false));
            run(a, now, 2, seen(true, false, false, false));
        };
        // A press far from any vehicle: asked for 8 s, then not.
        let (mut a, mut now) = (EntryArms::NEW, 1_000_000u64);
        press(&mut a, &mut now);
        assert!(!run(
            &mut a,
            &mut now,
            300,
            seen(false, false, false, false)
        ));
        assert!(a.asks());
        assert!(!run(&mut a, &mut now, 40, seen(false, false, false, false)));
        assert!(!a.asks());
        // Given up at the door: at once.
        press(&mut a, &mut now);
        assert!(run(&mut a, &mut now, 40, seen(false, false, true, false)));
        assert!(!run(&mut a, &mut now, 1, seen(false, false, false, false)));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_GIVEN_UP));
        // In the seat with the engine off and no task: 10 s. With the task: 25 s.
        for (task, calls, end) in [(false, 400, ARMS_ENGINE_OFF), (true, 1000, ARMS_LONG)] {
            press(&mut a, &mut now);
            assert!(run(&mut a, &mut now, 40, seen(false, false, true, false)));
            assert!(run(&mut a, &mut now, calls, seen(false, true, task, false)));
            assert!(!run(&mut a, &mut now, 4, seen(false, true, task, false)));
            assert_eq!(a.take().map(|d| d.1), Some(end));
        }
        // Thrown out again before it sat.
        press(&mut a, &mut now);
        assert!(run(&mut a, &mut now, 40, seen(false, true, true, false)));
        assert!(!run(&mut a, &mut now, 1, seen(false, false, true, false)));
        assert_eq!(a.take().map(|d| d.1), Some(ARMS_OUT));
        // The task cannot be asked: the arms are the game's from the seat on.
        press(&mut a, &mut now);
        assert!(!run(&mut a, &mut now, 90, seen(false, false, false, false)));
        assert!(run(&mut a, &mut now, 40, seen(false, true, false, false)));
        assert!(!run(&mut a, &mut now, 1, seen(false, true, false, true)));
        // A long pause (a scene) ends it.
        press(&mut a, &mut now);
        assert!(run(&mut a, &mut now, 40, seen(false, false, true, false)));
        now += 3_000_000;
        assert!(!run(&mut a, &mut now, 1, seen(false, false, true, false)));
    }
}

#[cfg(test)]
mod own_path_tests {
    use super::*;

    const DT_US: u64 = 12_500;
    const USUAL: Vec3 = Vec3::new(-0.35, 0.10, 0.60);

    /// `secs` of calls; the fastest the view went (m/s) and the most its speed changed (m/s2).
    fn run(
        e: &mut Entry,
        now: &mut u64,
        secs: f32,
        head: Option<Vec3>,
        engine: bool,
        still: bool,
    ) -> (f32, f32) {
        let (mut fastest, mut hardest) = (0.0f32, 0.0f32);
        let dt = DT_US as f32 / 1e6;
        let (mut at, mut v) = (e.at(), None::<Vec3>);
        for _ in 0..(secs * 1e6 / DT_US as f32) as u32 {
            *now += DT_US;
            let next = e.step(*now, dt, USUAL, head, engine, still);
            let vel = (next - at) * (1.0 / dt);
            fastest = fastest.max(vel.length());
            if let Some(v) = v {
                hardest = hardest.max((vel - v).length() / dt);
            }
            (at, v) = (next, Some(vel));
        }
        (fastest, hardest)
    }

    fn door() -> Vec3 {
        USUAL + Vec3::new(-0.45, 0.05, 0.10)
    }

    #[test]
    fn a_car_with_its_key_goes_straight_to_the_seat() {
        let mut now = 1_000_000u64;
        let mut e = Entry::begin(door(), true, now, 7).with_own(true);
        // The engine runs within the moment: no dip, one movement, at the seat.
        run(&mut e, &mut now, 1.0, Some(USUAL), false, false);
        run(&mut e, &mut now, 5.0, Some(USUAL), true, true);
        assert_eq!((e.dips, e.moves), (0, 1));
        assert!((e.at() - USUAL).length() < 0.005);
        assert!(e.over(now));
    }

    #[test]
    fn ended_at_once_it_is_at_the_seat_or_where_the_head_sits() {
        let near = USUAL + Vec3::new(0.02, -0.07, 0.01);
        let far = USUAL + Vec3::new(0.0, -0.30, 0.0);
        for (learnt, head, to) in [
            (true, Some(near), USUAL),
            (true, Some(far), far),
            (true, None, USUAL),
            (false, Some(near), near),
            (false, None, USUAL),
        ] {
            let mut now = 1_000_000u64;
            let mut e = Entry::begin(door(), learnt, now, 7).with_own(true);
            // (Not carried by doorway.rs: nothing happens, the picture would jump.)
            e.finish(now, head);
            assert!(!e.over(now));
            e.carried = Some((door(), Vec3::new(0.0, 0.0, 0.0)));
            run(&mut e, &mut now, 0.5, None, false, false);
            e.finish(now, head);
            assert!(e.over(now) && e.was_finished());
            assert!((e.rest() - to).length() < 1e-5, "{learnt} {head:?}");
        }
    }

    #[test]
    fn the_players_own_car_left_off_has_no_dip() {
        // (Run 41: "I get in my personal car and don't hit start yet ... it makes the camera do
        // the hotwire dip even when the hotwire doesn't need to happen".) The head sits
        // upright, nodding a little; the engine stays off for 20 s.
        let mut now = 1_000_000u64;
        let mut e = Entry::begin(door(), true, now, 7).with_own(true);
        let nod = USUAL + Vec3::new(0.01, 0.04, -0.03);
        for _ in 0..10 {
            run(&mut e, &mut now, 1.0, Some(USUAL), false, true);
            run(&mut e, &mut now, 1.0, Some(nod), false, false);
        }
        assert_eq!((e.dips, e.moves), (0, 1));
        assert!((e.at() - USUAL).length() < 0.005);
    }

    #[test]
    fn a_hotwire_sinks_once_slowly_and_rises_once_to_where_it_ends() {
        // A model not ridden yet: the head ends 6 cm from the usual place. It sits for a
        // moment, bends to the wires for 6 s and nods there (none of that is followed).
        let sits = USUAL + Vec3::new(0.03, -0.04, 0.03);
        let wires = USUAL + Vec3::new(0.10, 0.30, -0.25);
        let mut now = 1_000_000u64;
        let mut e = Entry::begin(door(), false, now, 7).with_own(true);
        // To the seat first, as fast as ever, while the character is on its way.
        let (fast, _) = run(&mut e, &mut now, 2.5, Some(USUAL), false, false);
        assert!(fast > OWN_SPEED && fast <= ENTRY_SPEED + 0.01);
        assert!((e.at() - USUAL).length() < 0.01 && e.dips == 0);
        // It bends: the view's sink begins 0.3 s after, slowly, ahead and down, and is held.
        assert!(run(&mut e, &mut now, 0.25, Some(wires), false, false).0 < 0.02);
        let (fast, hard) = run(&mut e, &mut now, 4.0, Some(wires), false, true);
        assert!(fast <= OWN_SPEED + 0.005, "{fast}");
        assert!(hard <= OWN_ACCEL + 0.05, "{hard}");
        let down = e.at() - USUAL;
        assert!((down - OWN_DIP).length() < 0.005, "{down:?}");
        assert!(down.y < CABIN_AHEAD_M && -down.z < CABIN_DOWN_M);
        let nod = wires + Vec3::new(0.0, 0.05, -0.08);
        assert!(run(&mut e, &mut now, 3.0, Some(nod), false, false).0 < 0.01);
        // The engine starts and the character sits up: one slow rise, to the head itself.
        let (fast, hard) = run(&mut e, &mut now, 4.0, Some(sits), true, true);
        assert!(
            fast <= OWN_SPEED + 0.005 && hard <= OWN_ACCEL + 0.05,
            "{fast} {hard}"
        );
        assert!((e.at() - sits).length() < 0.01, "{:?}", e.at() - sits);
        assert!(e.over(now) && e.at_head());
        // Three movements in all (in, down, up) and nothing after.
        assert_eq!((e.dips, e.moves), (1, 3));
        assert!(run(&mut e, &mut now, 2.0, Some(sits), true, true).0 < 0.01);
        assert_eq!(e.moves, 3);
    }

    #[test]
    fn hotwired_by_the_players_hands_the_view_stays_in_the_seat() {
        // (Run 65: a van not ridden before, the head at (0.04, 0.34, 0.46) at its wires.)
        let wires = USUAL + Vec3::new(0.04, 0.46, -0.12);
        let sits = USUAL + Vec3::new(-0.01, 0.06, -0.02);
        for bent in [5.0, 20.0] {
            let mut now = 1_000_000u64;
            let mut e = Entry::begin(door(), false, now, 7).with_own(true);
            e.holds = true;
            run(&mut e, &mut now, 2.5, Some(USUAL), false, false);
            assert!(e.there());
            assert!(run(&mut e, &mut now, bent, Some(wires), false, true).0 < 0.01);
            assert!(e.dips == 0 && (e.at() - USUAL).length() < 0.005);
            // It runs: once to where the head sits, no faster than from the wires.
            if !e.over(now) {
                let (fast, _) = run(&mut e, &mut now, 4.0, Some(sits), true, true);
                assert!(fast <= OWN_SPEED + 0.005, "{fast}");
                assert!((e.at() - sits).length() < 0.01);
            }
        }
    }

    #[test]
    fn a_hotwire_given_up_brings_the_view_up_with_the_head() {
        let wires = USUAL + Vec3::new(0.10, 0.30, -0.25);
        let mut now = 1_000_000u64;
        let mut e = Entry::begin(door(), true, now, 7).with_own(true);
        run(&mut e, &mut now, 2.5, Some(USUAL), false, false);
        run(&mut e, &mut now, 5.0, Some(wires), false, true);
        assert!(((e.at() - USUAL) - OWN_DIP).length() < 0.005);
        // The head is up again with the engine still off: up, once.
        run(&mut e, &mut now, 6.0, Some(USUAL), false, true);
        assert!((e.at() - USUAL).length() < 0.01);
        assert_eq!((e.dips, e.moves), (1, 3));
    }

    #[test]
    fn the_sink_waits_for_the_climb_and_has_an_end() {
        let wires = USUAL + Vec3::new(0.10, 0.30, -0.25);
        for learnt in [true, false] {
            let mut now = 1_000_000u64;
            let mut e = Entry::begin(door(), learnt, now, 7).with_own(true);
            // Low for the climb: to the seat's place, and no sink.
            e.climbs = true;
            run(&mut e, &mut now, 2.5, Some(wires), false, false);
            assert!((e.at() - USUAL).length() < 0.01 && e.dips == 0);
            e.climbs = false;
            run(&mut e, &mut now, 4.0, Some(wires), false, true);
            assert!(((e.at() - USUAL) - OWN_DIP).length() < 0.005 && e.dips == 1);
            // Bent longer than a getting in may last: up again, and not to the bent head.
            run(&mut e, &mut now, 14.0, Some(wires), false, true);
            assert!((e.at() - USUAL).length() < 0.01);
            assert!(e.over(now) && e.dips == 1);
        }
    }

    #[test]
    fn a_seat_not_known_is_where_the_head_sits_and_not_where_it_came_from() {
        let sits = USUAL + Vec3::new(0.02, -0.06, 0.02);
        let mut now = 1_000_000u64;
        let mut e = Entry::begin(door(), false, now, 7).with_own(true);
        let dt = DT_US as f32 / 1e6;
        // In from the door in 0.9 s, still from 1.4 s, the engine from 1.5 s.
        for k in 0..240 {
            now += DT_US;
            let t = k as f32 * dt;
            let head = door() + (sits - door()) * (t / 0.9).min(1.0);
            e.carried = Some((USUAL, Vec3::new(0.0, 0.0, 0.0)));
            e.climbs = t < 1.2;
            e.step(now, dt, USUAL, Some(head), t >= 1.5, t > 1.4);
            let to = if t < 1.5 { USUAL } else { sits };
            assert!((e.goal() - to).length() < 1e-4, "{t}: {:?}", e.goal() - to);
        }
    }

    #[test]
    fn a_character_still_outside_is_told_its_seat() {
        let near = |a: Vec3, b: Vec3| (a - b).length() < 1e-4;
        let (seat, door) = (Vec3::new(-0.39, 0.13, 0.02), Vec3::new(-1.10, 0.21, 0.18));
        assert!(near(seat_ahead(door, Some(seat)), seat));
        let guess = Vec3::new(-0.40, 0.21, 0.02);
        assert!(near(seat_ahead(door, None), guess));
        // Another seat's place is not this one's: the other side, the row behind, one not read.
        for other in [
            Vec3::new(0.39, 0.13, 0.02),
            Vec3::new(-0.39, -0.75, 0.02),
            Vec3::new(f32::NAN, 0.0, 0.0),
        ] {
            assert!(near(seat_ahead(door, Some(other)), guess), "{other:?}");
        }
        // In its seat it is where it is, and on the way there nothing jumps or goes back.
        assert!(near(seat_ahead(seat, None), seat));
        let mut was = seat_ahead(door, None);
        for k in 1..=100 {
            let at = seat_ahead(door + (seat - door) * (k as f32 / 100.0), None);
            assert!((at - was).length() < 0.01 && at.x.abs() < 0.401, "{k}");
            was = at;
        }
    }
}

#[cfg(test)]
mod sign_tests {
    use super::*;

    const DT: u64 = 25_000;
    const SEAT: Vec3 = Vec3::new(0.01, -0.17, 0.61);

    fn run(
        g: &mut SeatSign,
        now: &mut u64,
        secs: f32,
        h: Vec3,
        learnt: Option<Vec3>,
    ) -> (bool, bool) {
        let mut out = (false, false);
        for _ in 0..(secs * 1e6 / DT as f32) as u32 {
            *now += DT;
            out = g.step(*now, Some(h), learnt, true, false);
        }
        out
    }

    #[test]
    fn the_own_car_left_off_sits_after_four_tenths_of_a_second() {
        // (Run 41, the rides at 43.6 and 65.8 s: the seat at (0.011, -0.171, 0.606).)
        let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
        // On the way in the head is low and to a side: nothing.
        let way = SEAT + Vec3::new(-0.30, 0.05, -0.20);
        assert_eq!(run(&mut g, &mut now, 1.0, way, Some(SEAT)), (false, true));
        // Upright, 2 cm off the learnt place: sat after 0.4 s, no engine asked.
        let h = SEAT + Vec3::new(0.01, 0.01, -0.01);
        assert_eq!(run(&mut g, &mut now, 0.3, h, Some(SEAT)), (false, true));
        assert_eq!(run(&mut g, &mut now, 0.2, h, Some(SEAT)), (true, false));
        // A nod of 4 cm is not a bend.
        let nod = SEAT + Vec3::new(0.0, 0.05, -0.04);
        assert_eq!(run(&mut g, &mut now, 2.0, nod, Some(SEAT)), (true, false));
    }

    #[test]
    fn a_head_at_the_key_is_not_the_seat() {
        // (Run 52, the ride at 358 s: a model not known, the engine started 0.9 s after it sat.)
        let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
        let sits = Vec3::new(0.01, -0.16, 0.60);
        let key = Vec3::new(0.095, -0.076, 0.577);
        // Standing at the door for a moment: that is no seat once it has climbed in.
        let door = Vec3::new(0.04, 0.01, 0.60);
        run(&mut g, &mut now, 0.6, door, None);
        let climbed = now;
        assert!(g.rested(0).is_some() && g.rested(climbed).is_none());
        run(&mut g, &mut now, 0.3, sits, None);
        assert!(g.rested(climbed).is_none());
        run(&mut g, &mut now, 0.3, sits, None);
        assert!((g.rested(climbed).unwrap() - sits).length() < 1e-4);
        // At the key it still counts as upright; the seat is where the head came to rest.
        for _ in 0..3 {
            assert!(run(&mut g, &mut now, 0.1, key, None).0);
            assert!((g.rested(climbed).unwrap() - sits).length() < 1e-4);
        }
        // Resting at the key it is no seat either.
        run(&mut g, &mut now, 0.6, key, None);
        assert!(g.rested(climbed).is_none());
        for learnt in [true, false] {
            // So the getting in ends at the seat, learnt or not.
            let still = Vec3::new(0.0, 0.0, 0.0);
            let mut e = Entry::begin(sits, learnt, now, 7).with_own(true);
            e.carried = Some((sits, still));
            e.step(now + DT, 0.025, sits, Some(key), true, true);
            assert!((e.goal() - sits).length() < 1e-4);
            e.finish(now + DT, None);
            assert!((e.rest() - sits).length() < 1e-4);
            // And one learnt 12 cm off is not kept against a head that came to rest.
            let mut e = Entry::begin(key, learnt, now, 7).with_own(true);
            e.carried = Some((key, still));
            e.step(now + DT, 0.025, key, Some(sits), true, false);
            e.finish(now + DT, Some(sits));
            assert!((e.rest() - sits).length() < 1e-4);
        }
    }

    #[test]
    fn a_car_known_to_need_no_wires_is_sat_in_sooner() {
        // (Run 44.) The head comes down into the seat; then it sits after 0.12 s.
        for quick in [true, false] {
            let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
            g.quick = quick;
            let way = SEAT + Vec3::new(-0.30, 0.05, -0.20);
            assert!(!run(&mut g, &mut now, 0.5, way, Some(SEAT)).0);
            // Close to it but not there, or bent: not.
            let close = SEAT + Vec3::new(-0.20, 0.0, 0.0);
            assert!(!run(&mut g, &mut now, 0.3, close, Some(SEAT)).0);
            let wires = SEAT + Vec3::new(0.08, 0.28, -0.22);
            assert!(!run(&mut g, &mut now, 1.0, wires, Some(SEAT)).0);
            assert_eq!(run(&mut g, &mut now, 0.2, SEAT, Some(SEAT)).0, quick);
            // A seat not known: the careful way.
            let mut g = SeatSign::NEW;
            g.quick = quick;
            assert!(!run(&mut g, &mut now, 0.3, SEAT, None).0);
        }
        let mut s = Seats::NEW;
        s.learn(5, SEAT);
        s.learn(6, SEAT);
        s.forget(5);
        assert!(s.of(5).is_none() && s.of(6).is_some() && s.of(0).is_none());
    }

    #[test]
    fn a_body_bent_or_on_its_way_in_is_not_clear() {
        let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
        // Learnt or not: at the seat it is clear at once, at the wires never, also with the
        // engine running already; nor half way through the door.
        for learnt in [Some(SEAT), None] {
            g.step(now + DT, Some(SEAT), learnt, true, true);
            assert!(g.clear(), "{learnt:?}");
            for off in [Vec3::new(0.08, 0.28, -0.22), Vec3::new(-0.45, 0.0, 0.0)] {
                now += 2 * DT;
                g = SeatSign::NEW;
                g.step(now, Some(SEAT + off), learnt, true, true);
                assert!(!g.clear(), "{off:?} {learnt:?}");
            }
            g = SeatSign::NEW;
        }
        assert!(!g.clear());
    }

    #[test]
    fn a_hotwire_is_bent_until_the_head_is_up_again() {
        let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
        assert!(run(&mut g, &mut now, 0.6, SEAT, Some(SEAT)).0);
        // Down and ahead to the wires for 7 s, nodding there.
        let wires = SEAT + Vec3::new(0.08, 0.28, -0.22);
        assert_eq!(
            run(&mut g, &mut now, 0.1, wires, Some(SEAT)),
            (false, false)
        );
        assert_eq!(
            run(&mut g, &mut now, 0.15, wires, Some(SEAT)),
            (false, true)
        );
        let nod = wires + Vec3::new(0.0, 0.03, -0.05);
        assert_eq!(run(&mut g, &mut now, 7.0, nod, Some(SEAT)), (false, true));
        // Up again: bent until it has sat for 0.4 s.
        assert_eq!(run(&mut g, &mut now, 0.3, SEAT, Some(SEAT)), (false, true));
        assert_eq!(run(&mut g, &mut now, 0.2, SEAT, Some(SEAT)), (true, false));
    }

    #[test]
    fn a_model_not_ridden_yet_sits_where_the_head_first_stays_still() {
        let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
        // Moving in: no place yet.
        for i in 0..20 {
            now += DT;
            let h = SEAT + Vec3::new(-0.4 + 0.02 * i as f32, 0.0, -0.1);
            assert_eq!(g.step(now, Some(h), None, true, false), (false, false));
        }
        assert!(!run(&mut g, &mut now, 0.3, SEAT, None).0);
        assert!(run(&mut g, &mut now, 0.2, SEAT, None).0);
        let wires = SEAT + Vec3::new(0.08, 0.28, -0.22);
        assert_eq!(run(&mut g, &mut now, 1.0, wires, None), (false, true));
        // The head not read, or calls that stopped: nothing is known any more.
        assert_eq!(g.step(now + DT, None, None, true, false), (false, false));
        assert!(!run(&mut g, &mut now, 0.2, SEAT, None).0);
    }

    #[test]
    fn in_a_model_not_ridden_yet_the_wires_are_not_the_seat() {
        // (Run 42: straight down to the wires, and still there.)
        let wires = SEAT + Vec3::new(0.08, 0.28, -0.22);
        let (mut g, mut now) = (SeatSign::NEW, 1_000_000u64);
        assert_eq!(run(&mut g, &mut now, 6.0, wires, None), (false, true));
        // The engine starts and the head is not up yet: not sitting.
        for _ in 0..30 {
            now += DT;
            assert!(!g.step(now, Some(wires), None, true, true).0);
        }
        // Up: it sits after 0.4 s, and that is the seat's place.
        assert!(!run(&mut g, &mut now, 0.3, SEAT, None).0);
        assert_eq!(run(&mut g, &mut now, 0.2, SEAT, None), (true, false));
        assert!((g.told().1.unwrap() - SEAT).length() < 1e-4);
        // A low seat with the engine running all along is taken for one after 2.5 s; on a bike
        // at once.
        let low = Vec3::new(0.0, -0.1, 0.47);
        for (car, calls) in [(true, 110), (false, 20)] {
            let (mut g, mut now, mut sat) = (SeatSign::NEW, 1_000_000u64, false);
            for _ in 0..calls {
                now += DT;
                sat = g.step(now, Some(low), None, car, true).0;
            }
            assert!(sat, "{car}");
        }
    }
}

#[cfg(test)]
mod rim_tests {
    use super::*;

    const DT: u64 = 36_000;
    const HOLD: Vec3 = Vec3::new(-0.15, 0.28, 0.45);
    const TOP: Vec3 = Vec3::new(-0.01, 0.40, 0.52);
    const LAP: Vec3 = Vec3::new(-0.10, 0.25, 0.10);

    fn run(w: &mut RimWatch, now: &mut u64, secs: f32, h: Vec3, stick: f32) -> Option<RimAway> {
        let mut out = None;
        for _ in 0..(secs * 1e6 / DT as f32) as u32 {
            *now += DT;
            out = out.or(w.step(*now, h, Steering { stick, turn: 0.0 }));
        }
        out
    }

    #[test]
    fn a_hand_that_leaves_is_told_with_the_steering_or_without() {
        let (mut w, mut now) = (RimWatch::NEW, 1_000_000u64);
        assert_eq!(run(&mut w, &mut now, 3.0, HOLD, 0.0), None);
        // Steering takes it over the top of the rim, and the wheel comes back after the stick.
        assert_eq!(run(&mut w, &mut now, 1.0, TOP, -0.6), None);
        assert_eq!(run(&mut w, &mut now, 0.5, TOP, 0.0), None);
        let a = run(&mut w, &mut now, 0.2, HOLD, 0.0).unwrap();
        assert!(a.steered && a.back && a.stick == -0.6, "{a:?}");
        // To the lap with nothing steering, 2 s after: a gesture, told once as it is back.
        assert_eq!(run(&mut w, &mut now, 2.0, HOLD, 0.0), None);
        assert_eq!(run(&mut w, &mut now, 2.0, LAP, 0.0), None);
        let a = run(&mut w, &mut now, 1.0, HOLD, 0.0).unwrap();
        assert!(!a.steered && a.back && (a.far - LAP).length() < 1e-4);
        assert!((1_900_000..2_200_000).contains(&a.us), "{a:?}");
        // It stays there: told once after 8 s, and that is its place from then on.
        let a = run(&mut w, &mut now, 9.0, LAP, 0.0).unwrap();
        assert!(!a.back && !a.steered);
        assert_eq!(run(&mut w, &mut now, 20.0, LAP, 0.0), None);
        // A twitch is nothing; a hand not read, or a gap in the calls, begins anew.
        assert_eq!(run(&mut w, &mut now, 0.2, HOLD, 0.0), None);
        assert_eq!(run(&mut w, &mut now, 1.0, LAP, 0.0), None);
        let s = Steering {
            stick: f32::NAN,
            turn: f32::NAN,
        };
        assert_eq!(w.step(now + DT, Vec3::new(f32::NAN, 0.0, 0.0), s), None);
        assert_eq!(w.step(now + 2 * DT, HOLD, s), None);
        assert_eq!(w.step(now + 5_000_000, TOP, s), None);
        assert!(w.since == 0);
    }

    #[test]
    fn the_lines_last_for_the_next_car_too() {
        let (mut l, mut now, mut n) = (RimLines::NEW, 1_000_000u64, [0u32; 2]);
        for _ in 0..200 {
            now += 1_000_000;
            n[0] += u32::from(l.take(false, now));
            n[1] += u32::from(l.take(true, now));
        }
        assert_eq!(n, [12, 4]);
        assert_eq!((l.end_ride(), l.end_ride()), (Some([200, 200]), None));
        now += RIM_APART_US;
        assert!(l.take(false, now) && l.take(true, now) && !l.take(false, now + 1));
    }
}

#[cfg(test)]
mod unseen_tests {
    use super::*;

    #[test]
    fn the_character_is_unseen_only_while_the_hook_says_so() {
        set_entry_unseen(true, 5_000_000);
        assert!(entry_unseen(5_000_000) && entry_unseen(5_300_000));
        // The calls stop (a scene, VR off): it lapses by itself.
        assert!(!entry_unseen(5_000_000 + UNSEEN_FRESH_US));
        set_entry_unseen(true, 6_000_000);
        set_entry_unseen(false, 6_010_000);
        assert!(!entry_unseen(6_010_001));
    }
}

#[cfg(test)]
mod tap_tests {
    use super::*;

    const DT: u64 = 12_000;

    /// The grip at `g` for `ms`; the answer of the last call.
    fn hold(t: &mut HandTap, now: &mut u64, g: f32, ms: u64, may: bool) -> bool {
        let mut free = t.free();
        for _ in 0..(ms * 1000 / DT).max(1) {
            *now += DT;
            free = t.step(Some(g), may, *now);
        }
        free
    }

    #[test]
    fn a_short_press_of_the_grip_frees_the_hand_and_the_next_puts_it_back() {
        let (mut t, mut now) = (HandTap::NEW, 1_000_000u64);
        // The ride begins with the hand on the wheel, wherever it is.
        assert!(!hold(&mut t, &mut now, 0.0, 500, true));
        // A short press: free when the grip opens again, not before.
        assert!(!hold(&mut t, &mut now, 1.0, 150, true));
        assert!(hold(&mut t, &mut now, 0.0, 400, true));
        // It stays free; half closed is no press.
        assert!(hold(&mut t, &mut now, 0.5, 2000, true));
        // The next short press puts it back, and so on.
        hold(&mut t, &mut now, 0.9, 200, true);
        assert!(!hold(&mut t, &mut now, 0.1, 400, true));
        hold(&mut t, &mut now, 0.9, 100, true);
        assert!(hold(&mut t, &mut now, 0.1, 100, true));
        // Each hand by itself: another one knows nothing of this.
        assert!(!HandTap::NEW.free());
    }

    #[test]
    fn a_grip_that_stays_closed_is_what_it_always_was() {
        let (mut t, mut now) = (HandTap::NEW, 1_000_000u64);
        hold(&mut t, &mut now, 0.0, 300, true);
        // Held for the gun or the wheel: held from 0.35 s on, and no change when it opens.
        hold(&mut t, &mut now, 1.0, 300, true);
        hold(&mut t, &mut now, 1.0, 100, true);
        assert!(!hold(&mut t, &mut now, 0.0, 300, true));
        // Free, then a long hold: still free.
        hold(&mut t, &mut now, 1.0, 100, true);
        assert!(hold(&mut t, &mut now, 0.0, 100, true));
        hold(&mut t, &mut now, 1.0, 900, true);
        assert!(hold(&mut t, &mut now, 0.0, 100, true));
    }

    #[test]
    fn a_press_that_may_not_count_changes_nothing() {
        // Closed already as the ride begins (it opened a door, it held the gun).
        let (mut t, mut now) = (HandTap::NEW, 1_000_000u64);
        hold(&mut t, &mut now, 1.0, 100, true);
        assert!(!hold(&mut t, &mut now, 0.0, 100, true));
        // In the VR menu, or the hand with the gun: at the press, at the release, or between.
        for (down, mid, up) in [
            (false, true, true),
            (true, true, false),
            (true, false, true),
        ] {
            let mut t = HandTap::NEW;
            hold(&mut t, &mut now, 0.0, 100, true);
            hold(&mut t, &mut now, 1.0, 50, down);
            hold(&mut t, &mut now, 1.0, 50, mid);
            hold(&mut t, &mut now, 1.0, 50, up);
            assert!(!hold(&mut t, &mut now, 0.0, 100, up), "{down} {mid} {up}");
        }
        // A controller that is not told presses nothing, and the hand stays as it was.
        let mut t = HandTap::NEW;
        hold(&mut t, &mut now, 0.0, 100, true);
        hold(&mut t, &mut now, 1.0, 100, true);
        assert!(hold(&mut t, &mut now, 0.0, 100, true));
        hold(&mut t, &mut now, 1.0, 100, true);
        now += DT;
        assert!(t.step(None, true, now));
        assert!(hold(&mut t, &mut now, 0.0, 100, true));
        // A new ride: on the wheel again.
        t = HandTap::NEW;
        assert!(!t.free());
    }
}
