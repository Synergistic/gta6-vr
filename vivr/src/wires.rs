//! (`wires_by_hand`) A hotwire with the player's own hands: a green and a red wire hang from under the steering
//! wheel, a grip closed at a bare end takes it ([`Ends`]), and the car starts as both are held together.
//!
//! What the game does, from its pad as logged in run 63 (`minigame: over after`, three hotwires):
//! * It is played with BOTH sticks, each the way of one wire's end, and none of them alone: the three that
//!   succeeded had (left, right; degrees clockwise from up) about (98, 257), (74, 283) and (117, 227): the left
//!   stick to the right and the right one to the left, towards each other, and both by about as much above or
//!   below level (10 below, 14 above, 35 below).
//! * That height is another one each time, and the sticks towards each other elsewhere do nothing: no rumble
//!   tells it beforehand. At the right one the rumble begins within 0.1 s, grows for half a second and the engine runs
//!   0.7 to 0.9 s after it began, wherever the sticks are by then. No button. A wrong way costs nothing.
//! * All of them were pushed the whole way: whether less counts is not known.
//!
//! So the mod says nothing while the ends are apart, and held together ([`TOUCH`]) both sticks are pushed the whole way
//! towards each other. The height is the hands' own, moved up or down from where they met, and round it the mod
//! looks by itself ([`sway`]): it goes up and down, wider each time, until the game has found its spot. So
//! holding them together is enough, and a hand that searches is sooner there. Success is the game's own.
//!
//! When: the game's sign of a hotwire (pedask.rs `WIRES`) comes 1.9 to 3.1 s after the character is in, and in
//! one of the three it did not come at all: it was hotwired within 2.3 s. So a car opened with a slim
//! jim needs no sign (it always wants its wires). A character bent down with the engine off is none: it also sits
//! down like that in its own car, where the wires were seen for 0.9 s (run 70; run 65 the same, and never a hotwire).
//!
//! What is drawn: in first person the character is not drawn at all from the door until it sits upright, all
//! of a hotwire with it. So no arm has to vanish: only the hands come, with the wires (lib.rs `bare_now`),
//! and the arms after it. Where the character is drawn already, its arms stay as they are.
//!
//! Only the driver's seat, the motion controllers and first person; else, and with anything not known, the game's
//! own way. The host (VRG1 version 12, [`TAG`]) lets a real stick win that is pushed.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

use crate::holster::{GAME_HOLSTER_L, GAME_HOLSTER_R};

/// VRG1 version 12: with this at offset 48 and the room step's flag clear, offset 44 is the right stick's push (as
/// keyhand.rs has it), and the left stick's is the same with its x turned round.
pub const TAG: u32 = 0x4552_4957; // "WIRE"
/// The first version of the block whose host knows it.
pub const HOST: u32 = 12;

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// How far apart two things are (m): the hands, from grip to grip, and the wires' bare ends, which stand out of the
/// fists at the thumbs.
type Gap = [f32; 2];
/// The ends are together as soon as either is this near, and until both are this far. (Run 66: a wire was taken 5 times
/// and the ends met 0 times, at 0.13 from grip to grip alone. Two fists side by side are about 0.10 apart
/// without a controller in them, and with the thumbs towards each other the ends meet long before.)
const TOUCH: Gap = [0.17, 0.13];
const APART: Gap = [0.22, 0.18];
/// From this much further on (m) they glow, and sparks grow on them.
const HINT_M: f32 = 0.12;

/// How near the ends are to touching: 0 not at all, 1 they touch.
fn close(gap: Gap) -> f32 {
    (0..2)
        .map(|i| (1.0 - (gap[i] - TOUCH[i]) / HINT_M).clamp(0.0, 1.0))
        .fold(0.0, f32::max)
}

/// The game's sign of a hotwire is there for this long (us) without our wires: it is told why.
const WHY_US: u64 = 500_000;

/// (Run 66, twice: the game's sign came, for 6 s and for 1.6 s, and no wires, and the log did not say why.) Says so
/// once in each ride.
#[derive(Clone, Copy, Debug)]
pub struct Why {
    veh: usize,
    since_us: u64,
    told: bool,
}

impl Why {
    pub const NEW: Why = Why {
        veh: 0,
        since_us: 0,
        told: false,
    };

    /// One hook call. `sign`: the game's own, and our wires are not there. `has`: what they need, and whether it is so.
    pub fn step(
        &mut self,
        veh: usize,
        sign: bool,
        has: impl IntoIterator<Item = (bool, &'static str)>,
        now_us: u64,
    ) -> Option<String> {
        if veh != self.veh {
            *self = Why { veh, ..Why::NEW };
        }
        if !sign {
            self.since_us = 0;
            return None;
        }
        if self.since_us == 0 {
            self.since_us = now_us.max(1);
        }
        if self.told || now_us.saturating_sub(self.since_us) < WHY_US {
            return None;
        }
        self.told = true;
        let mut line = String::from(
            "vr wires: wires_by_hand: the game's sign of a hotwire is there, but no wires: missing:",
        );
        let mut all = true;
        for (_, what) in has.into_iter().filter(|(is, _)| !is) {
            line.push_str(if all { " " } else { ", " });
            line.push_str(what);
            all = false;
        }
        if all {
            line.push_str(" nothing that is known");
        }
        Some(line)
    }
}

/// The hands this much higher than where they met are 45 degrees more (m).
const RISE_M: f32 = 0.10;
/// The mod looks for the spot this fast (deg a second; the player's own sweep that found one did 90) ...
const SWAY_DPS: f32 = 60.0;
/// ... and this far to each side (deg), one after the other; the last one again and again.
const SWAYS: [f32; 3] = [45.0, 90.0, 180.0];

/// Without the game's own sign it is none after this long (us).
const UNSIGNED_US: u64 = 12_000_000;
/// A sign may miss a moment (us).
const GAP_US: u64 = 600_000;

/// How far from level (deg, up positive) the mod itself points after `t_s` seconds together: down first.
fn sway(t_s: f32) -> f32 {
    let mut way = t_s.max(0.0) * SWAY_DPS;
    let mut k = 0;
    loop {
        let most = SWAYS[k];
        if way >= 4.0 * most {
            way -= 4.0 * most;
            if k + 1 < SWAYS.len() {
                k += 1;
            } else {
                way = libm::fmodf(way, 4.0 * most);
            }
            continue;
        }
        return if way < most {
            -way
        } else if way < 3.0 * most {
            way - 2.0 * most
        } else {
            4.0 * most - way
        };
    }
}

/// The right stick's push (XInput axes) for both ends `up` degrees above level: towards the other one.
fn push_of(up: f32) -> [i16; 2] {
    let a = up.to_radians();
    [-libm::cosf(a), libm::sinf(a)].map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16)
}

/// What one call sees. The hands are in the room, as the headset has them (y up, m).
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// The vehicle the player is in (0: none).
    pub veh: usize,
    /// The setting, the driver's seat of a car, motion controllers, first person, free hands.
    pub may: bool,
    /// The signs of a hotwire: the game's own; its lock was opened with a slim jim.
    pub game: bool,
    pub jim: bool,
    /// The game still takes the character in.
    pub task: bool,
    pub engine: bool,
    pub hands: Option<[[f32; 3]; 2]>,
    /// Each hand has a wire; and how far apart their bare ends are then (m).
    pub held: bool,
    pub ends: Option<f32>,
}

/// From hook call to hook call.
#[derive(Clone, Copy, Debug)]
pub struct Wires {
    veh: usize,
    /// Since when they are there for the hands (us; 0: not now), when there last was a sign, whether the game's came.
    since_us: u64,
    sign_us: u64,
    signed: bool,
    /// The engine has run, or it was over, in this ride: only the game's own sign counts.
    spent: bool,
    /// The ends are together: the hands' height then, and since when (us).
    met: Option<(f32, u64)>,
    last_us: u64,
    /// For the log: how often they met, for how long (us), and how far from level they pointed last (deg).
    times: u32,
    held_us: u64,
    up: f32,
    /// How near the ends are to touching now ([`close`]), and the nearest they came ([`Gap`]).
    close: f32,
    nearest: Gap,
}

impl Wires {
    pub const NEW: Wires = Wires {
        veh: 0,
        since_us: 0,
        sign_us: 0,
        signed: false,
        spent: false,
        met: None,
        last_us: 0,
        times: 0,
        held_us: 0,
        up: 0.0,
        close: 0.0,
        nearest: [f32::INFINITY; 2],
    };

    /// The wires are there for the hands.
    pub fn on(&self) -> bool {
        self.since_us != 0
    }

    /// How long they are there (us).
    pub fn since(&self, now_us: u64) -> u64 {
        if self.on() {
            now_us.saturating_sub(self.since_us)
        } else {
            0
        }
    }

    /// The bare ends are together.
    pub fn touch(&self) -> bool {
        self.met.is_some()
    }

    /// How near they are to that: 0 not at all, 1 together.
    pub fn close(&self) -> f32 {
        if self.touch() {
            1.0
        } else {
            self.close
        }
    }

    /// One hook call: the right stick's push for the game while the ends are together (the left one's is its
    /// mirror), and a line for the log as it begins and as it is over.
    pub fn step(&mut self, s: &Seen, now_us: u64) -> (Option<[i16; 2]>, Option<String>) {
        if s.veh != self.veh {
            let line = self.on().then(|| self.told("out of the car", now_us));
            *self = Wires {
                veh: s.veh,
                ..Wires::NEW
            };
            return (None, line);
        }
        if s.veh == 0 {
            return (None, None);
        }
        let ago = |t: u64| now_us.saturating_sub(t);
        let dt_us = ago(self.last_us).min(200_000);
        self.last_us = now_us;
        if s.engine {
            self.spent = true;
            return (None, self.end("the engine runs", now_us));
        }
        let guess = !self.spent && !self.signed && !s.task && s.jim;
        if s.may && (s.game || guess) {
            self.sign_us = now_us;
        }
        if !self.on() {
            if self.sign_us != now_us || s.hands.is_none() {
                return (None, None);
            }
            self.since_us = now_us.max(1);
            self.signed = s.game;
            return (
                None,
                Some(format!(
                    "vr wires: wires_by_hand: the two wires hang under the wheel now, for the hands to take ({})",
                    if s.game {
                        "the game's own sign of a hotwire"
                    } else {
                        "the lock was opened with a slim jim, the engine is off"
                    }
                )),
            );
        }
        self.signed |= s.game;
        if ago(self.sign_us) > GAP_US {
            self.spent = true;
            return (None, self.end("no sign of a hotwire any more", now_us));
        }
        if !self.signed && ago(self.since_us) > UNSIGNED_US {
            self.spent = true;
            return (None, self.end("the game never had a hotwire", now_us));
        }
        let hands = s
            .hands
            .filter(|h| h.iter().flatten().all(|v| v.is_finite()));
        self.close = 0.0;
        let Some([l, r]) = hands.filter(|_| s.may && s.held) else {
            self.met = None;
            return (None, None);
        };
        let grips = libm::sqrtf((0..3).map(|i| (l[i] - r[i]) * (l[i] - r[i])).sum());
        let ends = s.ends.filter(|v| v.is_finite()).unwrap_or(f32::INFINITY);
        let gap = [grips, ends];
        self.close = close(gap);
        self.nearest = [0, 1].map(|i| self.nearest[i].min(gap[i]));
        let most = if self.touch() { APART } else { TOUCH };
        if (0..2).all(|i| gap[i] > most[i]) {
            self.met = None;
            return (None, None);
        }
        let height = (l[1] + r[1]) * 0.5;
        let (from, since) = *self.met.get_or_insert_with(|| {
            self.times += 1;
            (height, now_us)
        });
        self.held_us += dt_us;
        let by_hand = libm::atan2f(height - from, RISE_M).to_degrees();
        self.up = by_hand + sway(now_us.saturating_sub(since) as f32 * 1e-6);
        (Some(push_of(self.up)), None)
    }

    fn end(&mut self, why: &str, now_us: u64) -> Option<String> {
        let line = self.on().then(|| self.told(why, now_us));
        (self.since_us, self.met) = (0, None);
        (self.times, self.held_us) = (0, 0);
        (self.close, self.nearest) = (0.0, [f32::INFINITY; 2]);
        line
    }

    fn told(&self, why: &str, now_us: u64) -> String {
        let [grips, ends] = self.nearest.map(|v| v * 100.0);
        let nearest = if !grips.is_finite() {
            String::from("the hands never had one each")
        } else if ends.is_finite() {
            format!("with one in each hand the nearest was {grips:.0} cm from grip to grip and {ends:.0} cm from end to end")
        } else {
            format!("with one in each hand the nearest was {grips:.0} cm from grip to grip")
        };
        format!(
            "vr wires: wires_by_hand: over after {:.1} s: {why}; the ends were together {} times, {:.1} s in all, and pointed {:.0} deg above level at last; {nearest}; the game's own sign {}",
            now_us.saturating_sub(self.since_us) as f32 * 1e-6,
            self.times,
            self.held_us as f32 * 1e-6,
            self.up,
            if self.signed { "came" } else { "did not come" }
        )
    }
}

// ---- The two wires ------------------------------------------------------------------------------------

/// The middle between the hanging ends, where this model's wheel is not known: this far ahead of the eyes and below them
/// (m; the character's axes: right, ahead, up), between the seat and the dash. (Runs 60 to 65: in 15 rides, in cars
/// from 0.91 to 1.57 m high, the wheel's middle was 0.25 to 0.43 ahead of the eyes and 0.20 to 0.29 below them, no lower
/// in the high ones. In a car not driven before, whose seat is not known either, the eyes are up to 0.18 m
/// further back: run 66, 0.46 ahead and 0.25 below.)
const BY_EYES: Vec3 = Vec3::new(0.0, 0.35, -0.45);
/// Where it is known: from the wheel's middle.
const UNDER_HUB: Vec3 = Vec3::new(0.0, -0.06, -0.19);
/// Wherever that is, it is no further to a side of the eyes than this, this far ahead of them, and this far below (m): in
/// reach, not before the face and not over the chest.
const ASIDE_M: f32 = 0.15;
const AHEAD_M: [f32; 2] = [0.28, 0.50];
const BELOW_M: [f32; 2] = [0.42, 0.60];
/// From the top of the rim to the wheel's middle (run 64, one car: the top 0.482 ahead and 0.45 up, the middle by the grips
/// learnt there at (-0.01, 0.36, 0.33)).
const TOP_TO_HUB: Vec3 = Vec3::new(0.0, -0.12, -0.12);
/// From that middle: where the wires come out under the column, and where their bare ends hang (left, right).
const ROOT: [Vec3; 2] = [Vec3::new(-0.05, 0.12, 0.09), Vec3::new(0.05, 0.12, 0.09)];
/// (Further apart than the hands that count as together, [`TOUCH`].)
const HANG: [Vec3; 2] = [Vec3::new(-0.10, 0.0, 0.0), Vec3::new(0.10, 0.0, 0.0)];
/// The view is at rest this near to where it goes (m); not so for this long (us), they come all the same.
pub const RESTS_M: f32 = 0.03;
pub const WAITS_US: u64 = 5_000_000;
/// Until a hand has taken one they go along with the seat's eye point: in about this time (s), no faster than this (m/s),
/// and not for less than this (m).
const ALONG_S: f32 = 0.35;
const ALONG_MPS: f32 = 0.40;
const ALONG_FROM_M: f32 = 0.02;
/// A hand that is not drawn is a ring this large (m).
pub const HAND_M: f32 = 0.03;
/// A wire is this long (m): pulled further it slips out of the hand.
const LONG_M: f32 = 0.60;
/// A hand this near to an end (m) can take it, and until it is that much further away.
const NEAR_M: f32 = 0.12;
const NEAR_MORE_M: f32 = 0.02;
/// The grip is closed from here on, and open again below that (holster.rs has the same).
const CLOSES: f32 = 0.60;
const OPENS: f32 = 0.35;
/// The bare end is this far from the middle of the fist, out of it at the thumb (m).
const OUT_M: f32 = 0.07;
/// An end let go of falls and swings as on a spring of this pull (1/s2), and comes to rest by this (1/s).
const PULL: f32 = 120.0;
const REST: f32 = 6.0;
/// Not looked at for this long (us): they hang anew.
const ANEW_US: u64 = 500_000;
/// Half a wire's width (m).
const HALF_M: f32 = 0.003;
/// The left wire, the right one; and an end that a hand can take.
const COLOURS: [u32; 2] = [crate::guide::WIRE | 1 << 8, crate::guide::WIRE];
const LIT: u32 = 1 << 9;
/// A hand has it: the host keeps its bare end in sight behind the fist (marks.rs; one before version 7 takes no notice).
const HELD: u32 = 1 << 10;

/// The steering wheel's middle: the one learnt with the hands' grips, or from its rim's top as measured (ahead, up).
pub fn hub(learnt: Option<Vec3>, top: Option<(f32, f32)>) -> Option<Vec3> {
    let sane = |p: &Vec3| {
        p.is_finite()
            && p.x.abs() < 0.25
            && (0.05..0.75).contains(&p.y)
            && (0.0..0.7).contains(&p.z)
    };
    let top = top.map(|(ahead, up)| Vec3::new(0.0, ahead, up) + TOP_TO_HUB);
    learnt.filter(sane).or(top.filter(sane))
}

/// The middle between the hanging ends, for the eyes at `eye` in the seat (both the character's axes).
pub fn place(eye: Vec3, hub: Option<Vec3>) -> Vec3 {
    let d = hub.map_or(BY_EYES, |h| h + UNDER_HUB - eye);
    eye + Vec3::new(
        d.x.clamp(-ASIDE_M, ASIDE_M),
        d.y.clamp(AHEAD_M[0], AHEAD_M[1]),
        d.z.clamp(-BELOW_M[1], -BELOW_M[0]),
    )
}

/// Where they hang, in the vehicle's axes. (Run 66: fixed to the car from the first moment on, from where the eyes were
/// just then.)
#[derive(Clone, Copy, Debug)]
pub struct Hang {
    mid: Option<Vec3>,
    /// It goes along now; a hand has taken one: fixed to the car from then on.
    goes: bool,
    fixed: bool,
    last_us: u64,
    /// How far it went along (m), for the log.
    pub went: f32,
}

impl Hang {
    pub const NEW: Hang = Hang {
        mid: None,
        goes: false,
        fixed: false,
        last_us: 0,
        went: 0.0,
    };

    /// They hang somewhere.
    pub fn is_set(&self) -> bool {
        self.mid.is_some()
    }

    pub fn is_fixed(&self) -> bool {
        self.fixed
    }

    /// One hook call: the middle between the hanging ends. `to`: where the seat's eye point has it now; `taken`: a hand
    /// has had one.
    pub fn step(&mut self, to: Vec3, taken: bool, now_us: u64) -> Option<Vec3> {
        let dt = now_us.saturating_sub(self.last_us).min(50_000) as f32 * 1e-6;
        self.last_us = now_us;
        let Some(mid) = self.mid else {
            self.mid = Some(to).filter(|v| v.is_finite());
            return self.mid;
        };
        self.fixed |= taken;
        if self.fixed || !to.is_finite() {
            return self.mid;
        }
        let way = to - mid;
        let far = way.length();
        // (It sets off for more than a little, and then goes all the way.)
        self.goes = far > if self.goes { 0.002 } else { ALONG_FROM_M };
        if self.goes {
            let go = (far * (dt / ALONG_S).min(1.0)).min(ALONG_MPS * dt);
            self.mid = Some(mid + way * (go / far));
            self.went += go;
        }
        self.mid
    }
}

/// A hand as it is drawn: the middle of the fist, its thumb's side, and its grip (0 to 1, if told).
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub at: Vec3,
    pub thumb: Vec3,
    pub grip: Option<f32>,
}

/// The wires' bare ends, left and right, in the character's axes.
#[derive(Clone, Copy, Debug)]
pub struct Ends {
    at: [Vec3; 2],
    speed: [Vec3; 2],
    /// The hand each is in.
    by: [Option<usize>; 2],
    /// For each hand: its grip is closed; the free end it can take.
    closed: [bool; 2],
    near: [Option<usize>; 2],
    last_us: u64,
    /// For the log: taken, slipped out of the hand.
    pub taken: u32,
    pub slipped: u32,
}

impl Ends {
    pub const NEW: Ends = Ends {
        at: HANG,
        speed: [Vec3::new(0.0, 0.0, 0.0); 2],
        by: [None; 2],
        // (A grip closed as they come takes nothing until it has been open.)
        closed: [true; 2],
        near: [None; 2],
        last_us: 0,
        taken: 0,
        slipped: 0,
    };

    /// Each hand has one.
    pub fn both(&self) -> bool {
        self.by.iter().all(Option::is_some)
    }

    /// How far apart the bare ends are (m), while each hand has one.
    pub fn apart(&self) -> Option<f32> {
        self.both().then(|| (self.at[0] - self.at[1]).length())
    }

    /// One hook call while the wires are there. A hand that is not seen, or whose grip is not told, keeps what it has.
    /// `mid`: the middle between the hanging ends.
    pub fn step(&mut self, mid: Vec3, hands: [Option<Hand>; 2], now_us: u64) {
        let gap = now_us.saturating_sub(self.last_us);
        if self.last_us == 0 || gap > ANEW_US {
            *self = Ends {
                at: HANG.map(|p| mid + p),
                taken: self.taken,
                slipped: self.slipped,
                ..Ends::NEW
            };
        }
        self.last_us = now_us.max(1);
        for (k, hand) in hands.into_iter().enumerate() {
            let was_near = self.near[k].take();
            let Some(h) = hand.filter(|h| h.at.is_finite() && h.thumb.is_finite()) else {
                continue;
            };
            let was = self.closed[k];
            if let Some(g) = h.grip.filter(|g| g.is_finite()) {
                self.closed[k] = g >= if was { OPENS } else { CLOSES };
            }
            let tip = h.at + h.thumb * OUT_M;
            if let Some(w) = (0..2).find(|w| self.by[*w] == Some(k)) {
                if !self.closed[k] {
                    self.by[w] = None;
                } else if (tip - mid - ROOT[w]).length() > LONG_M {
                    self.by[w] = None;
                    self.slipped += 1;
                } else {
                    self.at[w] = tip;
                }
                continue;
            }
            let far = |w: usize| (self.at[w] - h.at).length();
            let reach = |w: usize| {
                if was_near == Some(w) {
                    NEAR_M + NEAR_MORE_M
                } else {
                    NEAR_M
                }
            };
            let free = (0..2)
                .filter(|w| self.by[*w].is_none() && far(*w) < reach(*w))
                .min_by(|a, b| far(*a).total_cmp(&far(*b)));
            if !self.closed[k] {
                self.near[k] = free;
            } else if let (false, Some(w)) = (was, free) {
                (self.by[w], self.at[w], self.taken) = (Some(k), tip, self.taken + 1);
                self.speed[w] = Vec3::new(0.0, 0.0, 0.0);
            }
        }
        let dt = gap.min(50_000) as f32 * 1e-6;
        for w in 0..2 {
            if self.by[w].is_none() {
                let to = mid + HANG[w] - self.at[w];
                self.speed[w] = self.speed[w] + (to * PULL - self.speed[w] * REST) * dt;
                self.at[w] = self.at[w] + self.speed[w] * dt;
            }
        }
        HERE.store(self.here(), Ordering::Relaxed);
        HERE_US.store(now_us.max(1), Ordering::Relaxed);
    }

    /// The hands at a wire or with one, for the host as with a holster: a short buzz as the hand comes there, and its
    /// grip is not the game's.
    fn here(&self) -> u32 {
        let bit = |k: usize, flag: u32| {
            if self.near[k].is_some() || self.by.contains(&Some(k)) {
                flag
            } else {
                0
            }
        };
        bit(0, GAME_HOLSTER_L) | bit(1, GAME_HOLSTER_R)
    }

    /// The marks for the host (place, half the width, kind): each wire from where it comes to its bare end. Together
    /// (`close` 1) the ends are one place, with a spark that is another size every 40 ms. As they come near each
    /// other (`close` over 0) both glow, and small sparks come and go on them, larger the nearer they are.
    pub fn marks(&self, mid: Vec3, close: f32, now_us: u64) -> [(Vec3, f32, u32); 4] {
        let mut ends = self.at;
        let mut sparks = [0; 2];
        let n = ((now_us / 40_000) as u32).wrapping_mul(0x9E37_79B9) >> 28;
        let comes = close > 0.0;
        if close >= 1.0 {
            ends = [(ends[0] + ends[1]) * 0.5; 2];
            sparks[1] = 14 + n;
        } else if comes {
            sparks = [n, n ^ 8].map(|n| {
                if n & 8 != 0 {
                    3 + (close * 7.0) as u32
                } else {
                    0
                }
            });
        }
        let kind = [0, 1].map(|w| {
            let lit = comes || self.near.contains(&Some(w));
            let held = self.by[w].is_some();
            COLOURS[w] | if lit { LIT } else { 0 } | if held { HELD } else { 0 }
        });
        [
            (mid + ROOT[0], HALF_M, kind[0]),
            (ends[0], HALF_M, kind[0] | sparks[0] << 16),
            (mid + ROOT[1], HALF_M, kind[1]),
            (ends[1], HALF_M, kind[1] | sparks[1] << 16),
        ]
    }
}

// ---- The view meanwhile -------------------------------------------------------------------------------

/// The engine runs for so long (us) before the character can sit for good; after this it is waited for no more.
const RUNS_US: u64 = 1_000_000;
const RUNS_MOST_US: u64 = 6_000_000;
/// The wires gone with the engine off: the character sits for so long (us).
const GONE_US: u64 = 1_500_000;
/// A head at rest nearer than this (m) moves nothing; else the eyes go there this fast (m/s), in no less than this (s).
const RISE_FROM_M: f32 = 0.04;
const RISE_MPS: f32 = 0.10;
const RISE_LEAST_S: f32 = 1.5;

/// The head so far under the eye point (m) is bent to the wires (car.rs takes 0.14 m for ducking).
pub const BENT_M: f32 = 0.10;

/// What one call sees of the seat.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sat {
    /// The vehicle (0: none), and that it can be hotwired by hand from this seat.
    pub veh: usize,
    pub may: bool,
    /// The wires are there.
    pub wires: bool,
    /// The head is this low ([`BENT_M`]) in a car that has not run since the player got in, and it is not the
    /// player's own ducking: the character bends to its wires, whatever the game says of them now.
    pub bent: bool,
    pub engine: bool,
    /// It drives off.
    pub drives: bool,
    /// The view still goes its own way into the seat.
    pub enters: bool,
    /// The character sits upright, and where its head came to rest so.
    pub upright: bool,
    pub rested: Option<Vec3>,
    /// The model's seat is known: the eyes are at it already.
    pub known: bool,
    /// The eye point (the head bone's place that the eyes are put on).
    pub anchor: Option<Vec3>,
}

/// The eye point is held while the character is bent to its wires, and goes over to where its head comes to rest once,
/// slowly, when it sits. (Run 65: 17 cm ahead and down to the bent head, in some 0.3 s.)
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    /// 0: nothing is held.
    veh: usize,
    engine_us: u64,
    gone_us: u64,
    /// From, to, since (us), for how long (us).
    rise: Option<(Vec3, Vec3, u64, u64)>,
}

impl Hold {
    pub const NEW: Hold = Hold {
        veh: 0,
        engine_us: 0,
        gone_us: 0,
        rise: None,
    };

    pub fn on(&self) -> bool {
        self.veh != 0
    }

    /// One hook call: the eye point, while it is this one's.
    pub fn step(&mut self, s: &Sat, now_us: u64) -> Option<Vec3> {
        let now_us = now_us.max(1);
        if s.veh == 0 || !s.may || (self.on() && s.veh != self.veh) {
            *self = Hold::NEW;
            return None;
        }
        if !self.on() {
            if !s.wires && !s.bent {
                return None;
            }
            self.veh = s.veh;
        }
        let at = s.anchor.filter(|a| a.is_finite())?;
        let ago = |t: u64| now_us.saturating_sub(t);
        if let Some((from, to, since, long)) = self.rise {
            let u = (ago(since) as f32 / long as f32).min(1.0);
            if u >= 1.0 {
                *self = Hold::NEW;
            }
            // (It starts and ends with no speed and no change of it.)
            let part = u * u * u * (10.0 - 15.0 * u + 6.0 * u * u);
            return Some(from + (to - from) * part);
        }
        let since = |on: bool, t: u64| match (on, t) {
            (false, _) => 0,
            (true, 0) => now_us,
            (true, t) => t,
        };
        self.engine_us = since(s.engine, self.engine_us);
        self.gone_us = since(!s.wires, self.gone_us);
        let over = if s.engine {
            let runs = ago(self.engine_us);
            (s.upright && runs >= RUNS_US) || runs >= RUNS_MOST_US || s.drives
        } else {
            self.gone_us != 0 && ago(self.gone_us) >= GONE_US && s.upright
        };
        if !over || s.enters {
            return Some(at);
        }
        let to = s
            .rested
            .filter(|p| p.is_finite() && s.upright && !s.known)
            .filter(|p| (*p - at).length() > RISE_FROM_M);
        let Some(to) = to else {
            *self = Hold::NEW;
            return None;
        };
        let long = ((to - at).length() / RISE_MPS).clamp(RISE_LEAST_S, 5.0);
        self.rise = Some((at, to, now_us, (long * 1e6) as u64));
        Some(at)
    }
}

/// The hands at a wire or with one (the host's flags of the holsters), and when that was said (us).
static HERE: AtomicU32 = AtomicU32::new(0);
static HERE_US: AtomicU64 = AtomicU64::new(0);

/// The VRG1 flags for the host now.
pub fn flags(now_us: u64) -> u32 {
    let at = HERE_US.load(Ordering::Relaxed);
    if at != 0 && now_us.saturating_sub(at) < FRESH_US {
        HERE.load(Ordering::Relaxed)
    } else {
        0
    }
}

/// The timer's question: only the hands are drawn for the wires, though the character gets in unseen. It counts only
/// while the hook calls go on.
static SHOWN_US: AtomicU64 = AtomicU64::new(0);
const FRESH_US: u64 = 400_000;
/// The rest of the body is left out for this long (us) before the hands are drawn, and the arms have gone over to the
/// controllers by then (pose.rs `FADE_US`).
pub const BEFORE_US: u64 = 550_000;

pub fn show(on: bool, now_us: u64) {
    SHOWN_US.store(if on { now_us.max(1) } else { 0 }, Ordering::Relaxed);
}

pub fn shown(now_us: u64) -> bool {
    let at = SHOWN_US.load(Ordering::Relaxed);
    at != 0 && now_us.saturating_sub(at) < FRESH_US
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 33_000;
    const CAR: usize = 7;
    /// Where the ends hang in the seat of run 64.
    const MID: Vec3 = Vec3::new(0.0, 0.27, 0.14);

    fn at(far: f32, height: f32) -> Option<[[f32; 3]; 2]> {
        Some([[-far / 2.0, height, -0.4], [far / 2.0, height, -0.4]])
    }

    fn seen(far: f32) -> Seen {
        Seen {
            veh: CAR,
            may: true,
            game: true,
            hands: at(far, 1.0),
            held: true,
            ..Seen::default()
        }
    }

    fn run(w: &mut Wires, now: &mut u64, ms: u64, s: &Seen) -> (Option<[i16; 2]>, Option<String>) {
        let mut out = (None, None);
        for _ in 0..ms * 1000 / DT {
            *now += DT;
            let (push, line) = w.step(s, *now);
            out = (push, line.or(out.1));
        }
        out
    }

    /// The left and the right stick as minilog.rs has them (deg clockwise from up).
    fn angles([x, y]: [i16; 2]) -> [f32; 2] {
        let deg = |x: f32, y: f32| (libm::atan2f(x, y).to_degrees() + 360.0) % 360.0;
        let (x, y) = (f32::from(x), f32::from(y));
        [deg(-x, y), deg(x, y)]
    }

    #[test]
    fn the_sticks_go_towards_each_other_and_up_or_down_alike() {
        for (up, left, right) in [
            (0.0, 90.0, 270.0),
            (14.0, 76.0, 284.0),
            (-35.0, 125.0, 235.0),
        ] {
            let [l, r] = angles(push_of(up));
            assert!((l - left).abs() < 0.1 && (r - right).abs() < 0.1, "{l} {r}");
        }
        for up in -180..180 {
            let [x, y] = push_of(up as f32).map(f32::from);
            assert!(libm::hypotf(x, y) > 32_760.0);
        }
    }

    #[test]
    fn nothing_is_pushed_until_the_ends_meet_and_held_together_every_spot_of_run_63_is_found() {
        // (Left, right) as each of the three began to rumble.
        for spot in [[98.0, 257.0], [74.0, 283.0], [117.0, 227.0]] {
            let (mut w, mut now) = (Wires::NEW, 1_000_000);
            assert_eq!(run(&mut w, &mut now, 700, &seen(0.4)).0, None);
            assert!(w.on() && !w.touch());
            let (from, mut found) = (now, None);
            while found.is_none() && now - from < 4_000_000 {
                now += DT;
                let [l, r] = angles(w.step(&seen(0.11), now).0.unwrap());
                let near = |a: f32, b: f32| (a - b).abs() < 9.0;
                if near(l, spot[0]) && near(r, spot[1]) {
                    found = Some(now - from);
                }
            }
            assert!(found.is_some_and(|us| us < 2_500_000), "{spot:?} {found:?}");
        }
    }

    #[test]
    fn the_mods_own_search_is_steady_and_goes_wider_each_time() {
        let mut most = [0.0f32; 2];
        for k in 0..3000 {
            let (a, b) = (sway(k as f32 * 0.01), sway((k + 1) as f32 * 0.01));
            assert!((b - a).abs() <= SWAY_DPS * 0.01 + 1e-2, "{k}: {a} {b}");
            if k < 300 {
                most = [most[0].min(a), most[1].max(a)];
            }
        }
        assert!((most[0] + 45.0).abs() < 1.0 && (most[1] - 45.0).abs() < 1.0);
        assert!(sway(0.1) < 0.0 && (sway(4.5) + 90.0).abs() < 1.0 && sway(1e6).abs() <= 180.0);
    }

    #[test]
    fn hands_that_go_up_or_down_take_the_wires_along() {
        let (mut w, mut now) = (Wires::NEW, 1_000_000);
        run(&mut w, &mut now, 100, &seen(0.4));
        run(&mut w, &mut now, 100, &seen(0.11));
        let (_, since) = w.met.unwrap();
        for (up, deg) in [(0.10, 45.0), (-0.10, -45.0), (0.0, 0.0)] {
            now += DT;
            let s = Seen {
                hands: at(0.11, 1.0 + up),
                ..seen(0.11)
            };
            w.step(&s, now);
            assert!((w.up - deg - sway((now - since) as f32 * 1e-6)).abs() < 0.1);
        }
        // A little further apart they still touch; further, and it begins anew where they meet again.
        now += DT;
        assert!(w.step(&seen(0.21), now).0.is_some());
        now += DT;
        assert!(w.step(&seen(0.23), now).0.is_none() && !w.touch());
        now += DT;
        assert!(w.step(&seen(0.21), now).0.is_none());
        now += DT;
        w.step(&seen(0.12), now);
        assert!(w.touch() && w.up.abs() < 1.0);
    }

    /// Two controllers in fists, 0.16 apart at the nearest: run 66 had no touch there. And fists 0.28 apart
    /// whose thumbs point at each other: 0.07 out of each, the ends are 0.14 apart, and a little nearer they touch.
    #[test]
    fn either_the_grips_or_the_bare_ends_near_each_other_are_together() {
        let (mut w, mut now) = (Wires::NEW, 1_000_000);
        run(&mut w, &mut now, 100, &seen(0.16));
        assert!(w.touch() && w.close() == 1.0);
        let thumbs = |grips: f32| Seen {
            ends: Some(grips - 2.0 * OUT_M),
            ..seen(grips)
        };
        let mut w = Wires::NEW;
        run(&mut w, &mut now, 100, &thumbs(0.50));
        assert!(w.on() && !w.touch() && w.close() == 0.0);
        // The hint grows before it.
        run(&mut w, &mut now, 100, &thumbs(0.34));
        let first = w.close();
        run(&mut w, &mut now, 100, &thumbs(0.28));
        assert!(!w.touch() && first > 0.0 && w.close() > first && w.close() < 1.0);
        run(&mut w, &mut now, 100, &thumbs(0.26));
        assert!(w.touch());
        run(&mut w, &mut now, 100, &thumbs(0.31));
        assert!(w.touch());
        run(&mut w, &mut now, 100, &thumbs(0.33));
        assert!(!w.touch());
        // Without a wire in each hand there is no hint, and the log has the nearest of when there was.
        let empty = Seen {
            held: false,
            ..seen(0.05)
        };
        run(&mut w, &mut now, 100, &empty);
        assert!(w.close() == 0.0);
        let runs = Seen {
            engine: true,
            ..empty
        };
        now += DT;
        let line = w.step(&runs, now).1.unwrap();
        assert!(
            line.contains("the nearest was 26 cm from grip to grip and 12 cm from end to end"),
            "{line}"
        );
        // As it was told of run 66 there was nothing of it.
        let mut w = Wires::NEW;
        run(&mut w, &mut now, 100, &empty);
        now += DT;
        assert!(w.step(&runs, now).1.unwrap().contains("never had one each"));
    }

    /// Run 66: a hotwire whose sign was there for 6 s in a vehicle without doors.
    #[test]
    fn a_sign_without_wires_is_told_once_with_what_is_missing() {
        let (mut y, mut now) = (Why::NEW, 1_000_000);
        let has = [(true, "the setting"), (false, "the seat"), (false, "hands")];
        let mut lines = alloc::vec::Vec::new();
        for _ in 0..6_000_000 / DT {
            now += DT;
            lines.extend(y.step(CAR, true, has, now));
        }
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].ends_with("missing: the seat, hands"),
            "{}",
            lines[0]
        );
        // The next ride, and a sign too short to count.
        let mut short = 0;
        for k in 0..100u64 {
            now += DT;
            short += usize::from(y.step(CAR + 1, k % 10 != 0, has, now).is_some());
        }
        assert_eq!(short, 0);
    }

    #[test]
    fn a_slim_jim_is_sign_enough_but_ones_own_car_has_no_wires() {
        let none = Seen {
            game: false,
            ..seen(0.4)
        };
        // One's own car, its engine off: never, however long it takes to sit down.
        let (mut w, mut now) = (Wires::NEW, 1_000_000);
        run(&mut w, &mut now, 900, &Seen { task: true, ..none });
        assert!(run(&mut w, &mut now, 9_000, &none).1.is_none() && !w.on());
        // Opened with a slim jim: as soon as the game has the character in.
        let jim = Seen { jim: true, ..none };
        let mut w = Wires::NEW;
        run(&mut w, &mut now, 600, &Seen { task: true, ..jim });
        assert!(!w.on());
        let (_, line) = run(&mut w, &mut now, 100, &jim);
        assert!(w.on() && line.unwrap().contains("slim jim"));
        // (The sticks count before the game's sign: run 63, the second one.)
        assert!(run(
            &mut w,
            &mut now,
            100,
            &Seen {
                hands: at(0.1, 1.0),
                ..jim
            }
        )
        .0
        .is_some());
        // The engine runs: over at once, told once, and off again in the same ride it is no hotwire.
        now += DT;
        let (push, line) = w.step(
            &Seen {
                engine: true,
                ..jim
            },
            now,
        );
        assert!(push.is_none() && line.unwrap().contains("the engine runs") && !w.on());
        assert!(run(&mut w, &mut now, 3_000, &jim).1.is_none() && !w.on());
        // No hotwire after all: it ends by itself.
        let mut w = Wires::NEW;
        let (_, line) = run(&mut w, &mut now, 13_000, &jim);
        assert!(line.unwrap().contains("never") && !w.on());
    }

    #[test]
    fn whatever_is_not_known_leaves_it_to_the_game() {
        let (mut w, mut now) = (Wires::NEW, 1_000_000);
        for s in [
            Seen {
                may: false,
                ..seen(0.1)
            },
            Seen {
                hands: None,
                ..seen(0.1)
            },
            Seen {
                veh: 0,
                ..seen(0.1)
            },
        ] {
            assert_eq!(run(&mut w, &mut now, 500, &s), (None, None));
            assert!(!w.on());
        }
        run(&mut w, &mut now, 200, &seen(0.1));
        assert!(w.touch());
        // A hand lost, or not a number, pushes nothing and ends nothing.
        for hands in [None, at(f32::NAN, 1.0)] {
            now += DT;
            assert!(w.step(&Seen { hands, ..seen(0.1) }, now).0.is_none() && w.on() && !w.touch());
        }
        // The sign may miss a moment, not longer.
        let gone = Seen {
            game: false,
            ..seen(0.1)
        };
        assert!(run(&mut w, &mut now, 300, &gone).0.is_some());
        assert!(
            run(&mut w, &mut now, 600, &gone)
                .1
                .unwrap()
                .contains("no sign")
                && !w.on()
        );
        // Out of the car.
        run(&mut w, &mut now, 200, &seen(0.1));
        now += DT;
        assert!(w
            .step(&Seen::default(), now)
            .1
            .unwrap()
            .contains("out of the car"));
    }

    #[test]
    fn nothing_is_pushed_for_hands_together_without_the_wires() {
        let (mut w, mut now) = (Wires::NEW, 1_000_000);
        let empty = Seen {
            held: false,
            ..seen(0.1)
        };
        assert!(run(&mut w, &mut now, 1_000, &empty).0.is_none() && w.on() && !w.touch());
        assert!(run(&mut w, &mut now, 100, &seen(0.1)).0.is_some());
        // Let go of one: nothing at once.
        now += DT;
        assert!(w.step(&empty, now).0.is_none() && !w.touch());
    }

    fn hand(at: Vec3, grip: f32) -> Option<Hand> {
        Some(Hand {
            at,
            thumb: Vec3::new(0.0, 0.0, 1.0),
            grip: Some(grip),
        })
    }

    /// `n` calls with the hands there.
    fn hold(e: &mut Ends, now: &mut u64, n: u32, hands: [Option<Hand>; 2]) {
        for _ in 0..n {
            *now += DT;
            e.step(MID, hands, *now);
        }
    }

    #[test]
    fn a_grip_closed_at_an_end_takes_it_and_opened_lets_it_drop() {
        let (mut e, mut now) = (Ends::NEW, 1_000_000);
        let away = Vec3::new(0.0, 0.2, 0.6);
        let (l, r) = (MID + HANG[0], MID + HANG[1]);
        hold(&mut e, &mut now, 2, [hand(away, 0.0); 2]);
        assert!((e.at[0] - l).length() < 1e-5 && (e.at[1] - r).length() < 1e-5);
        assert!(((r - l).length() - 0.20).abs() < 1e-5 && (r - l).length() > TOUCH[0]);
        // Closed elsewhere and brought there: nothing. Open there: it can be taken, and glows.
        hold(&mut e, &mut now, 1, [hand(away, 1.0), None]);
        hold(&mut e, &mut now, 2, [hand(l, 1.0), None]);
        assert!(e.by == [None; 2] && e.near == [None; 2]);
        hold(&mut e, &mut now, 1, [hand(l, 0.0), None]);
        assert!(e.near[0] == Some(0) && e.here() == GAME_HOLSTER_L);
        let m = e.marks(MID, 0.0, now);
        assert!(m[1].2 & LIT != 0 && m[3].2 & LIT == 0);
        hold(&mut e, &mut now, 1, [hand(l, 1.0), None]);
        assert!(e.by[0] == Some(0) && !e.both() && e.here() == GAME_HOLSTER_L);
        // It goes along, out of the fist at the thumb; a hand not seen for a moment keeps it.
        let up = Vec3::new(0.0, 0.2, 0.3);
        hold(&mut e, &mut now, 1, [hand(up, 1.0), None]);
        assert!((e.at[0] - up - Vec3::new(0.0, 0.0, OUT_M)).length() < 1e-5);
        hold(&mut e, &mut now, 3, [None; 2]);
        assert!(e.by[0] == Some(0));
        // Let go of, it falls, and hangs as before.
        hold(&mut e, &mut now, 1, [hand(up, 0.0), None]);
        assert!(e.by[0].is_none() && (e.at[0] - l).length() > 0.05);
        hold(&mut e, &mut now, 90, [hand(away, 0.0), None]);
        assert!((e.at[0] - l).length() < 0.005 && e.here() == 0);
    }

    #[test]
    fn either_hand_takes_either_wire_but_one_each() {
        let (mut e, mut now) = (Ends::NEW, 1_000_000);
        let (l, r) = (MID + HANG[0], MID + HANG[1]);
        hold(&mut e, &mut now, 2, [hand(r, 0.0), hand(l, 0.0)]);
        assert!(e.marks(MID, 0.0, 0).iter().all(|m| m.2 & HELD == 0));
        hold(&mut e, &mut now, 1, [hand(r, 1.0), hand(l, 1.0)]);
        assert!(e.marks(MID, 0.0, 0).iter().all(|m| m.2 & HELD != 0));
        assert!(e.both() && e.by == [Some(1), Some(0)] && e.taken == 2);
        // A wire that another hand has is not taken from it.
        let mut e = Ends::NEW;
        hold(&mut e, &mut now, 2, [hand(l, 0.0); 2]);
        hold(&mut e, &mut now, 1, [hand(l, 1.0), None]);
        let mid = (l + r) * 0.5 - Vec3::new(0.05, 0.0, 0.0);
        hold(&mut e, &mut now, 1, [hand(l, 1.0), hand(mid, 0.0)]);
        assert!(e.by == [Some(0), None] && e.near[1] != Some(0));
    }

    #[test]
    fn a_wire_pulled_too_far_slips_out_and_the_grip_must_open_first() {
        let (mut e, mut now) = (Ends::NEW, 1_000_000);
        let l = MID + HANG[0];
        hold(&mut e, &mut now, 1, [hand(l, 0.0), None]);
        hold(&mut e, &mut now, 1, [hand(l, 1.0), None]);
        let root = MID + ROOT[0];
        let out = |m: f32| root + Vec3::new(0.0, -m, -OUT_M);
        hold(&mut e, &mut now, 1, [hand(out(LONG_M - 0.02), 1.0), None]);
        assert!(e.by[0] == Some(0));
        hold(&mut e, &mut now, 1, [hand(out(LONG_M + 0.02), 1.0), None]);
        assert!(e.by[0].is_none() && e.slipped == 1);
        hold(&mut e, &mut now, 60, [hand(l, 1.0), None]);
        assert!(e.by[0].is_none());
        hold(&mut e, &mut now, 1, [hand(l, 0.0), None]);
        hold(&mut e, &mut now, 1, [hand(l, 1.0), None]);
        assert!(e.by[0] == Some(0));
    }

    #[test]
    fn the_ends_together_are_one_place_with_a_spark() {
        let mut e = Ends::NEW;
        e.step(MID, [None; 2], 1_000_000);
        let m = e.marks(MID, 0.0, 0);
        assert!((m[0].0 - MID - ROOT[0]).length() < 1e-5);
        assert!((m[2].0 - MID - ROOT[1]).length() < 1e-5);
        assert!(m[0].2 == m[1].2 && m[2].2 == m[3].2 && m[0].2 != m[2].2);
        assert!(m
            .iter()
            .all(|(_, _, kind)| kind & 0xff == crate::guide::WIRE));
        let m = e.marks(MID, 1.0, 400_000);
        assert!((m[1].0 - m[3].0).length() < 1e-6);
        let sizes: alloc::vec::Vec<u32> = (0..50)
            .map(|k| e.marks(MID, 1.0, k * 40_000)[3].2 >> 16)
            .collect();
        assert!(
            sizes.iter().all(|s| (14..=29).contains(s)) && sizes.iter().any(|s| *s != sizes[0])
        );
        // Near each other: both glow where they are, and small sparks come and go on each, larger the nearer.
        let most = |close: f32, end: usize| {
            let sizes = (0..50).map(|k| {
                let m = e.marks(MID, close, k * 40_000);
                assert!((m[1].0 - m[3].0).length() > 0.1 && m[1].2 & m[3].2 & LIT != 0);
                m[end].2 >> 16
            });
            let sizes: alloc::vec::Vec<u32> = sizes.collect();
            assert!(sizes.contains(&0));
            sizes.into_iter().max().unwrap()
        };
        for end in [1, 3] {
            assert!(most(0.1, end) >= 3 && most(0.9, end) > most(0.1, end));
            assert!(most(0.99, end) < 14);
        }
    }

    /// Run 66: the eyes were still 0.45 m behind the seat's place, or the head leant, as they were hung up.
    #[test]
    fn they_go_along_with_the_seats_eye_point_until_a_hand_has_one() {
        let seat = Vec3::new(0.0, -0.12, 0.58);
        let to = place(seat, None);
        let (mut h, mut now) = (Hang::NEW, 1_000_000);
        assert!(!h.is_set());
        let first = place(seat - Vec3::new(0.0, 0.45, 0.0), None);
        assert_eq!(h.step(first, false, now), Some(first));
        let (mut at, mut fast) = (first, 0.0f32);
        for _ in 0..3_000_000 / DT {
            now += DT;
            let next = h.step(to, false, now).unwrap();
            fast = fast.max((next - at).length() / (DT as f32 * 1e-6));
            at = next;
        }
        assert!(
            (at - to).length() < 0.005 && fast <= ALONG_MPS * 1.01 && fast > 0.2,
            "{fast}"
        );
        assert!((h.went - 0.45).abs() < 0.01);
        // A centimetre or so of the seat's own sway moves nothing.
        now += DT;
        let sway = to + Vec3::new(0.0, 0.0, 0.015);
        assert!((h.step(sway, false, now).unwrap() - at).length() < 1e-6);
        // Taken: fixed to the car, also once it is let go of; no number is no place.
        for (to, taken) in [(first, true), (first, false), (sway, false)] {
            now += DT;
            assert!((h.step(to, taken, now).unwrap() - at).length() < 1e-6 && h.is_fixed());
        }
        let odd = Vec3::new(f32::NAN, 0.0, 0.0);
        assert_eq!(Hang::NEW.step(odd, false, now), None);
    }

    /// From the eyes, as the logs of runs 60 to 66 have them: each wheel's middle.
    #[test]
    fn they_hang_this_side_of_every_wheel_seen_so_far() {
        let eye = Vec3::new(0.0, 0.06, 0.58);
        for (y, z) in [
            (0.25, -0.24),
            (0.28, -0.23),
            (0.30, -0.25),
            (0.33, -0.21),
            (0.33, -0.29),
            (0.38, -0.23),
            (0.42, -0.29),
            (0.43, -0.25),
            (0.46, -0.25),
        ] {
            let d = place(eye, hub(Some(eye + Vec3::new(0.0, y, z)), None)) - eye;
            // Not before the face, under the wheel, and no further away than it (the nearest: 3 cm).
            assert!(d.z <= -0.419 && d.z < z - 0.10, "{d:?}");
            assert!(d.y >= 0.279 && d.y < y + 0.031, "{d:?}");
        }
    }

    #[test]
    fn they_hang_before_the_chest_and_in_reach_wherever_the_wheel_is() {
        // (The usual seat's eyes, a tall one's, the eyes of run 65's dip, the head of a bent character.)
        for eye in [
            Vec3::new(0.0, -0.12, 0.58),
            Vec3::new(0.05, 0.08, 0.66),
            Vec3::new(0.0, -0.02, 0.42),
            Vec3::new(0.04, 0.34, 0.46),
        ] {
            assert!((place(eye, None) - eye - BY_EYES).length() < 1e-5);
            for hub in [
                None,
                Some(Vec3::new(-0.01, 0.36, 0.33)),
                Some(Vec3::new(0.2, 0.7, 0.69)),
                Some(Vec3::new(-0.2, 0.06, 0.01)),
            ] {
                let mid = place(eye, hub);
                for w in 0..2 {
                    for p in [mid + HANG[w], mid + ROOT[w]] {
                        let d = p - eye;
                        assert!(
                            d.z <= -0.32 && d.length() > 0.45 && d.length() < 0.95,
                            "{d:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_wheels_own_place_counts_if_it_can_be_one() {
        let learnt = Vec3::new(-0.01, 0.36, 0.33);
        assert_eq!(hub(Some(learnt), Some((0.5, 0.5))), Some(learnt));
        // (Run 64's rim, measured in the same car.)
        assert!((hub(None, Some((0.482, 0.45))).unwrap() - learnt).length() < 0.02);
        assert_eq!(hub(None, None), None);
        let odd = Vec3::new(f32::NAN, 0.0, 0.0);
        assert_eq!(hub(Some(odd), Some((3.0, 0.4))), None);
    }

    /// Calls for `s` seconds: the eye point as lib.rs has it, and its fastest (m/s).
    fn sit(h: &mut Hold, now: &mut u64, s: f32, at: &mut Vec3, sat: Sat) -> f32 {
        let mut fast = 0.0f32;
        for _ in 0..(s * 1e6) as u64 / DT {
            *now += DT;
            let sat = Sat {
                anchor: Some(*at),
                ..sat
            };
            if let Some(a) = h.step(&sat, *now) {
                fast = fast.max((a - *at).length() / (DT as f32 * 1e-6));
                *at = a;
            }
        }
        fast
    }

    #[test]
    fn the_eyes_stay_in_the_seat_through_it_and_go_over_once_slowly() {
        let usual = Vec3::new(0.0, -0.12, 0.58);
        let rest = Vec3::new(-0.013, 0.079, 0.561);
        let bent = Sat {
            veh: CAR,
            may: true,
            wires: true,
            ..Sat::default()
        };
        let (mut h, mut now, mut at) = (Hold::NEW, 1_000_000, usual);
        // Before the wires nothing is held.
        let before = Sat {
            wires: false,
            ..bent
        };
        sit(&mut h, &mut now, 1.0, &mut at, before);
        assert!(!h.on());
        assert_eq!(sit(&mut h, &mut now, 20.0, &mut at, bent), 0.0);
        // (Run 65: the game's sign was gone for 4.6 s, the character still bent.)
        assert_eq!(sit(&mut h, &mut now, 4.6, &mut at, before), 0.0);
        assert!(h.on());
        // The engine starts, and only then the character sits up.
        let runs = Sat {
            engine: true,
            ..before
        };
        assert_eq!(sit(&mut h, &mut now, 1.5, &mut at, runs), 0.0);
        let sits = Sat {
            upright: true,
            rested: Some(rest),
            ..runs
        };
        let fast = sit(&mut h, &mut now, 4.0, &mut at, sits);
        assert!(fast > 0.05 && fast < 0.2, "{fast}");
        assert!(!h.on() && (at - rest).length() < 1e-4);
        // (Run 65, the second car.) Bent without a word of the game: held from the first call on.
        let (mut h, mut at) = (Hold::NEW, usual);
        let low = Sat {
            bent: true,
            ..before
        };
        assert_eq!(sit(&mut h, &mut now, 0.1, &mut at, low), 0.0);
        assert!(h.on());
        // A seat that is known: it is there already.
        let (mut h, mut at) = (Hold::NEW, usual);
        sit(&mut h, &mut now, 1.0, &mut at, bent);
        let known = Sat {
            known: true,
            ..sits
        };
        assert_eq!(sit(&mut h, &mut now, 2.0, &mut at, known), 0.0);
        assert!(!h.on());
        // Nobody is held for ever: no rest seen, it drives off, it gets out.
        for end in [
            runs,
            Sat {
                drives: true,
                ..runs
            },
            Sat { veh: 0, ..runs },
        ] {
            let mut h = Hold::NEW;
            sit(&mut h, &mut now, 1.0, &mut at, bent);
            sit(&mut h, &mut now, 6.5, &mut at, end);
            assert!(!h.on());
        }
    }

    #[test]
    fn the_word_for_the_host_is_wire() {
        assert_eq!(&TAG.to_le_bytes(), b"WIRE");
    }
}
