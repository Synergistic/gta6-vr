//! The first shot without the wait.
//!
//! From rest the game fires some 300 ms after the trigger (run 58 here: 294 ms from half way, one shot; another
//! mod tells the same of the flat game): it counts the pull only from half way, and then the character raises
//! the gun, which in VR the player's hand has done already.
//!
//! * `first_shot_fast` (on): on foot, with a gun that has rounds in the hand, the host (bit 20 at VRG1's
//!   offset 56, padmap.rs `LightPull`) makes a small pull a full one. Here: when that is asked for, and how
//!   far the trigger counts as pulled for what the game's aim does to the view ([`level`]).
//! * How long the first shot of each pull took goes to the log ([`Meter`]), always, a line a second at most.
//! * `first_shot_log` (on): what in the character and the gun tells a gun that is up from one at rest
//!   (raising.rs), to find what the raising waits for.

use alloc::string::String;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::raising::Raising;

static ON: AtomicBool = AtomicBool::new(true);
static LOG: AtomicBool = AtomicBool::new(true);
/// What is in the hand is a gun with rounds in its clip (`ready`; reload.rs, ten times a second).
static READY: AtomicBool = AtomicBool::new(false);

/// As the host's padmap.rs has them (`LIGHT_ON`, `LIGHT_OFF`, `HALF`): a small pull, let go of, and half
/// way, where the game is said to count a pull by itself.
const LIGHT: f32 = 0.20;
const LIGHT_OFF: f32 = 0.10;
const HALF: f32 = 0.50;
/// Less than this is a trigger at rest.
const REST: f32 = 0.05;
/// A line of the log no more often than this (us).
const TELL_US: u64 = 1_000_000;
/// A finger that lies on the trigger is looked at over this long (us): the last piece before a pull is
/// left out, it is the pull itself.
const LIES_US: u64 = 500_000;

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
    tell();
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set_log(on: bool) {
    LOG.store(on, Ordering::Relaxed);
}

/// Whether `hash` is a gun that can fire now, with `clip` rounds in it. By the mod's own table, which has
/// neither blades nor what is thrown: the game's IS_PED_ARMED was asked for its kind 2 before, and the
/// light pull was never in force (run 63). Presumably 2 is what is thrown and 4 the guns (not proven); the
/// log line says what each kind answers.
pub fn ready(hash: u32, clip: u32) -> bool {
    clip > 0 && crate::arsenal::of(hash).is_some()
}

pub fn set_ready(ready: bool) {
    READY.store(ready, Ordering::Relaxed);
    tell();
}

/// (Off in Gamepad mode, control.rs: there the triggers are a pad's.)
fn tell() {
    let ready = READY.load(Ordering::Relaxed);
    crate::viewport::set_light_pull(ready && crate::control::gesture(on()));
}

/// How far the triggers (left, right) are pulled for the game: 0 no, 1 a little where that counts as all
/// (`light`), 2 half way. `was`: the same at the call before.
pub fn level(was: u32, [left, right]: [f32; 2], light: bool) -> u32 {
    if left > HALF || right > HALF {
        2
    } else if light && (right >= LIGHT || was != 0 && right >= LIGHT_OFF) {
        1
    } else {
        0
    }
}

/// A deep pull is let go of under this, as in the host (padmap.rs `HALF_OFF`).
const HALF_BACK: f32 = 0.45;

/// The finger on the right trigger from call to call, as the host has it (padmap.rs `LightPull`): 0 off it, 1 a
/// little pulled where that counts (`light`), 2 half way or more, 3 eased off after that: let go of, also
/// where the trigger never comes all the way back.
pub fn finger(was: u32, pull: f32, light: bool) -> u32 {
    if pull > HALF || was == 2 && pull >= HALF_BACK {
        2
    } else if !light || pull < LIGHT_OFF {
        0
    } else if was >= 2 {
        3
    } else if was == 1 || pull >= LIGHT {
        1
    } else {
        0
    }
}

/// The first shot of a pull (us): since the trigger left rest, was a fifth and half of the way in (none:
/// not yet), and since the shot before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct First {
    left: u64,
    light: Option<u64>,
    half: Option<u64>,
    deepest: f32,
    gap: Option<u64>,
    /// How far apart the calls are: the trigger is known no better than that.
    call: u64,
}

impl First {
    /// Since the game had the pull, and since the shot before, for raising.rs.
    fn waited(&self, fast: bool) -> Option<(u64, u64)> {
        let from = if fast {
            self.light.or(self.half)
        } else {
            self.half
        };
        Some((from?, self.gap.unwrap_or(u64::MAX)))
    }
}

/// The trigger and the shots, call by call.
#[derive(Clone, Copy, Debug)]
pub struct Meter {
    call_us: u64,
    /// When the trigger left rest, was a fifth and half of the way in (us; 0: it is not).
    left: u64,
    light: u64,
    half: u64,
    /// How far in this pull went (0: none goes on).
    deepest: f32,
    /// This pull had a shot.
    fired: bool,
    shots: Option<u32>,
    shot_us: u64,
    /// The most the trigger read in this half second and in the one before, when this one began, and the
    /// most of all such: a finger that lies on it.
    lies: [f32; 2],
    lies_us: u64,
    lies_most: f32,
}

impl Meter {
    pub const NEW: Self = Self {
        call_us: 0,
        left: 0,
        light: 0,
        half: 0,
        deepest: 0.0,
        fired: false,
        shots: None,
        shot_us: 0,
        lies: [0.0; 2],
        lies_us: 0,
        lies_most: 0.0,
    };

    /// One call. `trigger`: the right one (none: not known, or no gun is in the hand); `shots`, `shot_us`:
    /// the player's shots so far and when the last was. Whether a pull begins now, and the first shot of one.
    pub fn step(
        &mut self,
        now_us: u64,
        trigger: Option<f32>,
        shots: u32,
        shot_us: u64,
    ) -> (bool, Option<First>) {
        let call = now_us.saturating_sub(self.call_us);
        self.call_us = now_us;
        let fired = self.shots.replace(shots).is_some_and(|s| s != shots);
        let gap = (self.shot_us != 0).then(|| shot_us.saturating_sub(self.shot_us));
        if fired {
            self.shot_us = shot_us;
        }
        let Some(t) = trigger.filter(|t| t.is_finite()) else {
            (self.left, self.light, self.half) = (0, 0, 0);
            (self.deepest, self.fired) = (0.0, false);
            (self.lies, self.lies_us) = ([0.0; 2], now_us);
            return (false, None);
        };
        self.lie(now_us, t);
        let was = self.deepest;
        if t < LIGHT_OFF {
            (self.light, self.half) = (0, 0);
            self.deepest = 0.0;
        } else {
            self.deepest = self.deepest.max(t);
        }
        for (at, from) in [
            (&mut self.left, REST),
            (&mut self.light, LIGHT),
            (&mut self.half, HALF),
        ] {
            if t >= from && *at == 0 {
                *at = now_us.max(1);
            }
        }
        if t < REST {
            self.left = 0;
        }
        let begins = was == 0.0 && self.deepest > 0.0;
        if begins {
            self.fired = false;
        }
        // (A tap that is over at the call that sees its shot is not told: how it went is not known.)
        if !fired || self.fired || self.deepest == 0.0 {
            return (begins, None);
        }
        self.fired = true;
        // (A shot is at its own time, the trigger only at the calls: one just seen was there before.)
        let since = |at: u64| (at != 0).then(|| shot_us.saturating_sub(at));
        let first = First {
            left: since(self.left).unwrap_or(0),
            light: since(self.light),
            half: since(self.half),
            deepest: self.deepest,
            gap,
            call,
        };
        (begins, Some(first))
    }

    fn lie(&mut self, now_us: u64, t: f32) {
        if t >= LIGHT {
            (self.lies, self.lies_us) = ([0.0; 2], now_us);
            return;
        }
        if now_us.saturating_sub(self.lies_us) >= LIES_US {
            self.lies_most = self.lies_most.max(self.lies[1]);
            (self.lies, self.lies_us) = ([0.0, self.lies[0]], now_us);
        }
        self.lies[0] = self.lies[0].max(t);
    }

    fn line(&self, f: &First, gun: &str, hash: u32, fast: bool) -> String {
        let ms = |us: u64| (us + 500) / 1000;
        let after = |us: Option<u64>| {
            us.map_or(String::from("not reached"), |us| {
                alloc::format!("{} ms", ms(us))
            })
        };
        let gap = f.gap.map_or(String::from("none"), |g| {
            alloc::format!("{:.1} s earlier", g as f32 / 1.0e6)
        });
        alloc::format!(
            "vr first shot: {gun} {hash:#010x}: after the trigger was half way in: {}; a fifth: {}; since it left rest: {} ms (known to {} ms, a call); so far in {:.2}; the shot before: {gap}; first_shot_fast: switch {}, in force {}; a finger lying on the trigger so far: up to {:.2}",
            after(f.half),
            after(f.light),
            ms(f.left),
            ms(f.call),
            f.deepest,
            if on() { "on" } else { "off" },
            if fast { "yes" } else { "no" },
            self.lies_most
        )
    }
}

struct State {
    meter: Meter,
    raising: Raising,
    /// The shot to be told, whether a small pull was a full one then, and when the last was (us).
    found: Option<(First, bool)>,
    told_us: u64,
}

static STATE: crate::Locked<State> = crate::Locked::new(State {
    meter: Meter::NEW,
    raising: Raising::NEW,
    found: None,
    told_us: 0,
});

/// Every hook call (never waits, writes no line): the right trigger with a gun in the hand.
///
/// # Safety
/// Inside the hook; with a trigger, `ped` is the live local player's.
pub unsafe fn call(now_us: u64, ped: usize, trigger: Option<f32>) {
    let (shots, shot_us) = (crate::pose::shots_mine(), crate::pose::shot_at_us());
    // (The host ends a tap it holds.)
    crate::viewport::set_shots(shots);
    // (As the host was told: with nothing of it asked for, half way is the pull.)
    let fast = crate::viewport::light_pull();
    STATE.try_with(viper_rt::sys::thread_id(), |s| {
        let (begins, first) = s.meter.step(now_us, trigger, shots, shot_us);
        if begins && LOG.load(Ordering::Relaxed) {
            // SAFETY: as this function (a pull only begins with a trigger).
            unsafe { s.raising.pull(ped) };
        }
        let Some(first) = first else { return };
        if let Some((waited, gap)) = first.waited(fast) {
            s.raising.shot(waited, gap);
        }
        if s.found.is_none() && now_us.saturating_sub(s.told_us) >= TELL_US {
            s.told_us = now_us;
            s.found = Some((first, fast));
        }
    });
}

/// Ten times a second on the home thread (reload.rs): the log, and what raising.rs is to look at. `hash`: the
/// weapon in the hand of `ped` (0 none), with `clip` rounds; `kind`: whether the game says that the player
/// is armed with that kind of weapon (asked only for a line).
///
/// # Safety
/// `ped` is the live local player's.
pub unsafe fn tick(ped: usize, hash: u32, clip: u32, kind: impl Fn(u32) -> Option<bool>) {
    let log = LOG.load(Ordering::Relaxed) && READY.load(Ordering::Relaxed);
    let lines = STATE.with(|s| {
        let shot = s.found.take().map(|(f, fast)| {
            let gun = crate::arsenal::of(hash).map_or("a gun", |g| g.name);
            s.meter.line(&f, gun, hash, fast)
        });
        // SAFETY: as this function.
        let found = unsafe { s.raising.tick(ped, if log { hash } else { 0 }) };
        (shot, found)
    });
    // (Written with the lock given back: a line waits for the disk.)
    let Some((shot, found)) = lines else { return };
    if let Some(line) = shot {
        let word = crate::viewport::paused_word();
        let why = why(hash, clip, word, [1, 2, 4].map(kind));
        viper::log!("{line}; {why}");
    }
    for line in found {
        viper::log!("{line}");
    }
}

/// All that the light pull hangs on, as it is now (a moment after the shot). `told`: the word for the host.
fn why(hash: u32, clip: u32, told: u32, kinds: [Option<bool>; 3]) -> String {
    let word = |b: bool| if b { "yes" } else { "no" };
    let [one, two, four] = kinds.map(|k| k.map_or("?", word));
    alloc::format!(
        "now: {clip} rounds in the clip, in the gun table {}, gestures {}, the host told of a gun {}, of the light pull {}; armed by the game's kind 1 {one}, 2 {two}, 4 {four}",
        word(crate::arsenal::of(hash).is_some()),
        word(crate::control::gesture(true)),
        word(told & crate::viewport::GUN != 0),
        word(told & crate::viewport::LIGHT_PULL != 0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    const CALL: u64 = 33_000;

    #[test]
    fn a_pull_for_the_view_is_as_it_is_for_the_game() {
        // Without the light pull: half way, either hand, as before.
        assert_eq!(level(0, [0.0, 0.5], false), 0);
        assert_eq!(level(0, [0.0, 0.51], false), 2);
        assert_eq!(level(0, [0.51, 0.0], false), 2);
        assert_eq!(level(2, [0.0, 0.3], false), 0);
        // With it: from a fifth, kept down to a tenth, and half way is a new step.
        assert_eq!(level(0, [0.3, 0.19], true), 0);
        assert_eq!(level(0, [0.0, 0.2], true), 1);
        assert_eq!(level(1, [0.0, 0.11], true), 1);
        assert_eq!(level(1, [0.0, 0.09], true), 0);
        assert_eq!(level(1, [0.0, 0.6], true), 2);
        assert_eq!(level(2, [0.0, 0.3], true), 1);
    }

    /// The small pull and where it ends are the host's.
    #[test]
    fn the_host_counts_a_small_pull_the_same_way() {
        let host = include_str!("../../vivr_host/src/padmap.rs");
        for (name, v) in [
            ("LIGHT_ON", LIGHT),
            ("LIGHT_OFF", LIGHT_OFF),
            ("HALF", HALF),
        ] {
            let n = libm::roundf(v * 255.0) as u8;
            let line = alloc::format!("const {name}: u8 = {n};");
            assert!(host.contains(&line), "{line}");
        }
    }

    /// A row of trigger places, a call each, with the shots in between (`true`: one just before that call).
    fn run(m: &mut Meter, from: u64, way: &[(f32, bool)]) -> (u32, Vec<First>) {
        let (mut pulls, mut out) = (0, Vec::new());
        let (mut shots, mut at) = (m.shots.unwrap_or(0), m.shot_us);
        for (i, (t, shot)) in way.iter().enumerate() {
            let now = from + i as u64 * CALL;
            if *shot {
                shots += 1;
                at = now - 10_000;
            }
            let (b, f) = m.step(now, Some(*t), shots, at);
            pulls += u32::from(b);
            out.extend(f);
        }
        (pulls, out)
    }

    #[test]
    fn the_first_shot_is_timed_from_each_step_of_the_pull() {
        let mut m = Meter::NEW;
        let way = [
            (0.0, false),
            (0.07, false),
            (0.3, false),
            (0.8, false),
            (1.0, false),
            (1.0, true),
            (1.0, true),
            (0.0, false),
        ];
        let (pulls, shots) = run(&mut m, 1_000_000, &way);
        // One of the two shots: the first.
        assert_eq!((pulls, shots.len()), (1, 1));
        let f = shots[0];
        assert_eq!(f.left, 4 * CALL - 10_000);
        assert_eq!(f.light, Some(3 * CALL - 10_000));
        assert_eq!(f.half, Some(2 * CALL - 10_000));
        assert_eq!((f.deepest, f.gap, f.call), (1.0, None, CALL));
        assert_eq!(f.waited(true), Some((3 * CALL - 10_000, u64::MAX)));
        assert_eq!(f.waited(false), Some((2 * CALL - 10_000, u64::MAX)));
        // A light one, with the shot before known.
        let way = [(0.0, false), (0.25, false), (0.3, true), (0.0, false)];
        let (pulls, shots) = run(&mut m, 3_000_000, &way);
        assert_eq!((pulls, shots.len()), (1, 1));
        let f = shots[0];
        assert!(f.half.is_none() && f.waited(false).is_none());
        assert_eq!(f.light, Some(CALL - 10_000));
        assert!(f.gap.unwrap() > 1_000_000);
        let line = m.line(&f, "Pistol", 7, true);
        assert!(line.contains("half way in: not reached; a fifth: 23 ms"));
        assert!(line.contains("first_shot_fast: switch on, in force yes;"));
        let line = m.line(&f, "Pistol", 7, false);
        assert!(line.contains("first_shot_fast: switch on, in force no;"));
    }

    #[test]
    fn every_gun_with_rounds_is_ready_and_nothing_else() {
        crate::arsenal::fill();
        // The submachine gun of run 63, a pistol, a shotgun.
        for gun in [0x817f_229b, 0x5875_b5dc, 0x6231_5124] {
            assert!(ready(gun, 1), "{gun:#x}");
            assert!(!ready(gun, 0), "{gun:#x}");
        }
        // Empty hands, a grenade, a sticky bomb, something unknown.
        for other in [0, 0xC24E_18BF, 0x25ea_e03c, 7] {
            assert!(!ready(other, 1), "{other:#x}");
        }
        let line = why(0x817f_229b, 12, 1 << 14, [Some(false), None, Some(true)]);
        assert!(line.starts_with("now: 12 rounds in the clip, in the gun table yes,"));
        assert!(line.contains("told of a gun yes, of the light pull no;"));
        assert!(line.ends_with("kind 1 no, 2 ?, 4 yes"), "{line}");
    }

    #[test]
    fn no_trigger_no_first_shot() {
        let mut m = Meter::NEW;
        // No gun, a shot of something else, and the gun there with the trigger at rest.
        assert_eq!(m.step(1_000_000, None, 3, 0), (false, None));
        assert_eq!(m.step(1_033_000, None, 4, 1_030_000), (false, None));
        assert_eq!(m.step(1_066_000, Some(0.0), 5, 1_060_000), (false, None));
        assert_eq!(m.step(1_099_000, Some(f32::NAN), 6, 1_090_000).1, None);
    }

    #[test]
    fn a_finger_that_lies_on_the_trigger_is_told_without_the_pull() {
        let mut m = Meter::NEW;
        let mut way = alloc::vec![(0.07, false); 60];
        // The pull itself goes through more, and is not taken for it.
        way.extend([(0.12, false), (0.18, false), (0.6, false), (0.0, false)]);
        way.extend([(0.0, false); 60]);
        run(&mut m, 1_000_000, &way);
        assert_eq!(m.lies_most, 0.07);
    }
}
