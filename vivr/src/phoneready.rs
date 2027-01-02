//! When WAiNK, the phone's car scanner, can scan the car that the phone points at (phoneaim.rs), and what
//! came of each press of RB, for the log.
//!
//! Run 65, the player: the mark went green before RB could scan. Seen in the logs of runs 48 to 65: the
//! app's script asks for its car only some 4.5 times a second, so for up to a quarter of a second it does
//! not know the one that the line is on; no scan began sooner than 0.42 s after the viewfinder opened; the
//! farthest car scanned was 30.3 m along the line, and none was from 30.6 m on, in 12 s with one there. RB
//! was not in those logs: that it was pressed in vain is not known.
//!
//! No sign that the app is ready has been read yet. So the rule ([`can_scan`], `phone_aim_ready`) is a
//! GUESS: the app was told of this car twice running, and the line meets it within [`FAR_M`]. Until then
//! the mark is amber. The log's `vr waink:` lines are there to settle it: each press of RB, with what the
//! phone was on and for how long, and whether a scan began.
//!
//! How a scan shows itself: as it begins the app's script starts the screen effect [`WAVE`] (phoneblack.rs
//! passes every effect on), and as it is done the phone gets the event [`SCANNED`] (phonehooks.rs). Both
//! were found in the logs; that the first is the violet wave is WAiNK IT 2.0's finding (see
//! THIRD_PARTY.md).

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use viper_rt::command::{self as raw, Args};
use viper_rt::engine;

use crate::memok::readable;
use crate::phoneui::{self, Event};
use crate::pose::Seq;

/// The right hand's buttons (VRH1, hand+36): its bumper, the game's RB. Only a Steam Frame controller's,
/// and only from a host that tells it.
pub const BTN_RB: u32 = 1 << 4;
/// The screen effect that the app's script starts with a scan, by its name's hash.
const WAVE: u32 = 0xACF4_945B;
/// What the phone's event says when a scan is done (its `hash`, with the kind [`phoneui::SELECT`]).
const SCANNED: u32 = 0xD212_E07C;

/// (Guesses) The app has heard of the car this often, one answer after the other; and the line meets it
/// within this (m), or this once it was so: at the limit it does not go to and fro.
const TIMES: u32 = 2;
const FAR_M: f32 = 30.0;
const FAR_KEPT_M: f32 = 30.5;
/// The app asks every 0.22 s: after this long (us) without, it is a new beginning.
const GAP_US: u64 = 700_000;

/// The setting `phone_aim_ready`.
static ON: AtomicBool = AtomicBool::new(true);
/// The vehicle that the app is told, and the one that the line is on.
static TOLD: Seq<Spell> = Seq::new(Spell::NONE);
static LINE: Seq<Spell> = Seq::new(Spell::NONE);
/// RB is held; when it went down and up last; when a scan began and was done last (us, 0: never).
static HELD: AtomicBool = AtomicBool::new(false);
static DOWN_US: AtomicU64 = AtomicU64::new(0);
static UP_US: AtomicU64 = AtomicU64::new(0);
static BEGAN_US: AtomicU64 = AtomicU64::new(0);
static DONE_US: AtomicU64 = AtomicU64::new(0);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// One vehicle (its script handle, zeros: none) without a break: since when, until when, how often.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spell {
    vehicle: [u64; 2],
    since_us: u64,
    last_us: u64,
    times: u32,
}

impl Spell {
    const NONE: Spell = Spell {
        vehicle: [0; 2],
        since_us: 0,
        last_us: 0,
        times: 0,
    };

    fn with(self, vehicle: [u64; 2], now_us: u64) -> Spell {
        let goes_on = vehicle == self.vehicle && now_us.saturating_sub(self.last_us) < GAP_US;
        Spell {
            vehicle,
            since_us: if goes_on { self.since_us } else { now_us },
            last_us: now_us,
            times: if goes_on {
                self.times.saturating_add(1)
            } else {
                1
            },
        }
    }

    /// For the log: how long (s) and how often, if it is this vehicle's.
    fn of(self, vehicle: [u64; 2], now_us: u64) -> Option<(f32, u32)> {
        (self.vehicle == vehicle && now_us.saturating_sub(self.last_us) < GAP_US)
            .then(|| (seconds(self.since_us, now_us), self.times))
    }
}

fn seconds(from_us: u64, to_us: u64) -> f32 {
    to_us.saturating_sub(from_us) as f32 * 1e-6
}

/// The app was just told this vehicle (phoneaim.rs, on the thread of the app's script).
pub fn told(vehicle: [u64; 2], now_us: u64) {
    if let Some(was) = TOLD.read() {
        TOLD.write(was.with(vehicle, now_us));
    }
}

/// The line is on this vehicle (the home thread), which it meets `far` along (m); `was`: it was ready a
/// moment ago. Whether RB scans it now, as far as is known.
pub fn ready(vehicle: [u64; 2], far: f32, was: bool, now_us: u64) -> bool {
    if let Some(l) = LINE.read() {
        LINE.write(l.with(vehicle, now_us));
    }
    if !on() {
        return vehicle != [0; 2];
    }
    TOLD.read()
        .map_or(was, |t| can_scan(t, vehicle, far, was, now_us))
}

fn can_scan(told: Spell, vehicle: [u64; 2], far: f32, was: bool, now_us: u64) -> bool {
    vehicle != [0; 2]
        && far <= if was { FAR_KEPT_M } else { FAR_M }
        && told
            .of(vehicle, now_us)
            .is_some_and(|(_, times)| times >= TIMES)
}

/// Whether RB is held, each hook call while the phone aims.
pub fn button(held: bool, now_us: u64) {
    if HELD.swap(held, Ordering::Relaxed) != held {
        let at = if held { &DOWN_US } else { &UP_US };
        at.store(now_us, Ordering::Relaxed);
    }
}

/// A screen effect is started (phoneblack.rs, any thread).
pub fn effect(name: u32, now_us: u64) {
    if name == WAVE {
        BEGAN_US.store(now_us, Ordering::Relaxed);
    }
}

/// The phone gets an event (phonehooks.rs, any thread).
pub fn event(e: &Event, now_us: u64) {
    if e.kind == phoneui::SELECT && e.hash == SCANNED {
        DONE_US.store(now_us, Ordering::Relaxed);
    }
}

// --- The log ---------------------------------------------------------------------------------------

/// After RB was let go a scan may still show itself for this long (us); held for longer than the second
/// one it is not coming (a scan takes some 0.7 s from its beginning).
const AFTER_US: u64 = 400_000;
const IN_VAIN_US: u64 = 2_500_000;
/// The press is seen once a hook call, so it may be written down a little after the scan that it began.
const LATE_US: u64 = 50_000;
/// Lines for one opening of the viewfinder, at most.
const LINES: u32 = 40;

/// What came of a press of RB.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Came {
    /// A scan began, so long after it (us).
    Scan(u64),
    /// None, and RB was let go after this long (us); or it is still held.
    LetGo(u64),
    StillHeld,
}

/// `None`: not known yet.
fn came(down_us: u64, up_us: u64, began_us: u64, now_us: u64) -> Option<Came> {
    if began_us != 0 && began_us + LATE_US >= down_us {
        Some(Came::Scan(began_us.saturating_sub(down_us)))
    } else if up_us >= down_us {
        (now_us.saturating_sub(up_us) > AFTER_US).then_some(Came::LetGo(up_us - down_us))
    } else {
        (now_us.saturating_sub(down_us) > IN_VAIN_US).then_some(Came::StillHeld)
    }
}

/// The presses and scans of one opening of the viewfinder (the home thread).
#[derive(Default)]
pub struct Tries {
    /// A press of which nothing is known yet: when, and what the phone was on then.
    press: Option<(u64, String)>,
    down_us: u64,
    began_us: u64,
    done_us: u64,
    lines: u32,
}

impl Tries {
    /// Each run while the viewfinder is open, since `open_us`. `vehicle`: what the line is on; `green`: as
    /// it is marked; `place`: in words where it is and how it was found.
    pub fn run(
        &mut self,
        vehicle: [u64; 2],
        green: bool,
        open_us: u64,
        now_us: u64,
        place: impl Fn() -> String,
    ) {
        let new = |at: &AtomicU64, last: u64| {
            Some(at.load(Ordering::Relaxed)).filter(|t| *t != last && *t >= open_us)
        };
        let now = || {
            format!(
                "{:.2} s after opening, on {}; {}",
                seconds(open_us, now_us),
                place(),
                state(vehicle, green, now_us)
            )
        };
        if let Some(down) = new(&DOWN_US, self.down_us) {
            self.down_us = down;
            self.given_up("no scan began before RB was pressed again");
            self.press = Some((down, now()));
        }
        let began = new(&BEGAN_US, self.began_us);
        let up = UP_US.load(Ordering::Relaxed);
        if let Some(how) = self
            .press
            .as_ref()
            .and_then(|p| came(p.0, up, began.unwrap_or(0), now_us))
        {
            self.given_up(&match how {
                Came::Scan(us) => format!("the scan BEGAN {} ms later", us / 1000),
                Came::LetGo(us) => format!("NO scan began, RB was held for {} ms", us / 1000),
                Came::StillHeld => "NO scan began, and RB is still held".into(),
            });
        } else if began.is_some() && self.press.is_none() {
            self.say(format_args!(
                "a scan began {}; its RB was not seen here (a host that does not tell it, or other controllers)",
                now()
            ));
        }
        if let Some(t) = began {
            self.began_us = t;
        }
        if let Some(t) = new(&DONE_US, self.done_us) {
            self.done_us = t;
            let took = match self.began_us {
                0 => "its beginning was not seen".into(),
                b => format!("{:.2} s after it began", seconds(b, t)),
            };
            self.say(format_args!("the scan is DONE, {took}: {}", now()));
        }
    }

    /// The viewfinder closed.
    pub fn closed(&mut self) {
        self.given_up("the viewfinder closed before a scan began");
    }

    /// The press that is waited for is settled.
    fn given_up(&mut self, how: &str) {
        if let Some((_, what)) = self.press.take() {
            self.say(format_args!("RB pressed {what}: {how}"));
        }
    }

    fn say(&mut self, what: core::fmt::Arguments<'_>) {
        if self.lines < LINES {
            self.lines += 1;
            viper::log!("vr waink: {what}");
        }
    }
}

/// In words: how long the line has been on the vehicle, what the app knows of it, and the mark.
fn state(vehicle: [u64; 2], green: bool, now_us: u64) -> String {
    if vehicle == [0; 2] {
        return "no car".into();
    }
    let line = LINE.read().and_then(|l| l.of(vehicle, now_us));
    let told = TOLD.read().and_then(|t| t.of(vehicle, now_us));
    format!(
        "on the line for {:.2} s, {}, marked {}, scanned before: {}",
        line.map_or(0.0, |l| l.0),
        told.map_or("the app has NOT been told of it".into(), |(s, n)| format!(
            "the app told {n} times in {s:.2} s"
        )),
        if green { "green" } else { "amber" },
        match scanned(vehicle) {
            Some(true) => "yes",
            Some(false) => "no",
            None => "not known",
        }
    )
}

// --- The game's commands ---------------------------------------------------------------------------

/// `bool(int player, Handle vehicle)`, build 1.0.2.1: the vehicle was discovered by a scan. (Its catalogue
/// name, `_GET_IS_BLOCKED_ENTITY_FOR_PLAYER_TARGETING`, is a guess that is wrong; what it says is the
/// finding of WainkScanner and WAiNK IT 2.0, see THIRD_PARTY.md.) The command's id, and its handler.
const DISCOVERED: (u64, usize) = (0x17E9_41E8_49DD_4541, 0x044F_F880);
/// The button prompts' commands, build 1.0.2.1 (ids and handlers from the same list): enabled and visible
/// are set by the app's script, and the third asks. If the prompt for RB is told by one of them, that is the
/// sign to go by; the first bytes are needed to listen in, and are only written to the log.
const PROMPTS: [(&str, u64, usize); 3] = [
    ("set enabled", 0xC59C_F2DE_75F0_4B2F, 0x0450_B8E0),
    ("set visible", 0x021F_8A11_8EDE_A533, 0x0450_C0F0),
    ("is enabled", 0x4A74_80D7_F2FF_1220, 0x0450_B0A0),
];
/// A handler names itself with its command's id within so many bytes; the next one begins after them.
const HANDLER: usize = 0x80;

/// The handler's first bytes, if it is the one of this command.
fn handler((id, rva): (u64, usize)) -> Option<&'static [u8]> {
    let base = viper_rt::link::game_base();
    let at = base + rva;
    if base == 0 || !readable(at, HANDLER) {
        return None;
    }
    // SAFETY: just checked readable; the game's code stays.
    let code = unsafe { core::slice::from_raw_parts(at as *const u8, HANDLER) };
    code.windows(8)
        .any(|w| w == id.to_le_bytes())
        .then_some(code)
}

/// Whether the vehicle was scanned before (`None`: it cannot be asked). Home thread, for the log only.
fn scanned(vehicle: [u64; 2]) -> Option<bool> {
    let code = handler(DISCOVERED)?;
    if engine::entity_from_script_handle(vehicle) == 0 {
        return None;
    }
    let mut a = Args::new();
    a.i32(0);
    a.push_slots(&vehicle);
    // SAFETY: on the home thread; the handler is the command's own, and the vehicle is there.
    Some(unsafe { raw::invoke(code.as_ptr() as usize, &a, 1) }.bool())
}

/// The first time that the viewfinder opens: the rule, and what of a scan can be seen.
pub fn describe(sees_start: bool, sees_end: bool) {
    let word = |sees| if sees { "seen" } else { "NOT seen" };
    let mut prompts = String::new();
    for (name, id, rva) in PROMPTS {
        prompts.push_str(&format!("; {name}:"));
        match handler((id, rva)) {
            Some(code) => code[..16]
                .iter()
                .for_each(|b| prompts.push_str(&format!(" {b:02x}"))),
            None => prompts.push_str(" not where it is expected"),
        }
    }
    viper::log!(
        "vr waink: phone_aim_ready={}: green once the app was told of the car {TIMES} times running and it is within {FAR_M:.0} m along the line (a guess), amber before; a scan's beginning is {}, its end {}; the prompts' commands{prompts}",
        on(),
        word(sees_start),
        word(sees_end)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAR: [u64; 2] = [7, 9];
    const OTHER: [u64; 2] = [8, 1];
    const POLL_US: u64 = 220_000;

    fn told_times(n: u32, t: u64) -> (Spell, u64) {
        let mut s = Spell::NONE;
        for i in 0..n {
            s = s.with(CAR, t + u64::from(i) * POLL_US);
        }
        (s, t + u64::from(n.max(1) - 1) * POLL_US)
    }

    #[test]
    fn a_car_is_ready_once_the_app_has_heard_of_it_twice() {
        let t = 90_000_000;
        assert!(!can_scan(Spell::NONE, CAR, 10.0, false, t));
        let (once, at) = told_times(1, t);
        assert!(!can_scan(once, CAR, 10.0, false, at + 100_000));
        let (twice, at) = told_times(2, t);
        assert!(can_scan(twice, CAR, 10.0, false, at));
        // Another one is not, nor is none, and the first is not any more once another was told.
        assert!(!can_scan(twice, OTHER, 10.0, true, at));
        assert!(!can_scan(twice.with([0; 2], at), [0; 2], 10.0, true, at));
        let back = twice.with(OTHER, at).with(CAR, at + POLL_US);
        assert!(!can_scan(back, CAR, 10.0, true, at + POLL_US));
        // The app does not ask any more.
        assert!(can_scan(twice, CAR, 10.0, true, at + GAP_US - 1));
        assert!(!can_scan(twice, CAR, 10.0, true, at + GAP_US));
        assert_eq!(twice.with(CAR, at + GAP_US).times, 1);
    }

    #[test]
    fn a_car_too_far_away_is_not_and_the_limit_does_not_flicker() {
        let (s, at) = told_times(9, 90_000_000);
        let can = |far, was| can_scan(s, CAR, far, was, at);
        assert!(can(29.9, false) && !can(30.2, false) && can(30.2, true));
        assert!(!can(30.6, true) && !can(34.0, true) && !can(f32::NAN, true));
    }

    #[test]
    fn a_press_is_settled_by_a_scan_or_by_letting_go() {
        let d = 90_000_000;
        // Held: a scan may still come, and then it did.
        assert_eq!(came(d, d - 1, 0, d + 500_000), None);
        assert_eq!(
            came(d, d - 1, d + 60_000, d + 70_000),
            Some(Came::Scan(60_000))
        );
        // Written down after the scan that it began; an older scan is not its own.
        assert_eq!(came(d, 0, d - 20_000, d), Some(Came::Scan(0)));
        assert_eq!(came(d, 0, d - 900_000, d), None);
        // Let go: a moment later it is settled.
        let up = d + 200_000;
        assert_eq!(came(d, up, 0, up + AFTER_US), None);
        assert_eq!(
            came(d, up, 0, up + AFTER_US + 1),
            Some(Came::LetGo(200_000))
        );
        assert_eq!(came(d, 0, 0, d + IN_VAIN_US + 1), Some(Came::StillHeld));
    }

    #[test]
    fn only_the_apps_own_signs_are_taken_for_a_scan() {
        effect(0x1234_5678, 5);
        assert_eq!(BEGAN_US.load(Ordering::Relaxed), 0);
        effect(WAVE, 7);
        assert_eq!(BEGAN_US.load(Ordering::Relaxed), 7);
        let mut e = Event {
            kind: phoneui::SELECT,
            hash: phoneui::ACCEPT,
            ..Event::default()
        };
        event(&e, 8);
        assert_eq!(DONE_US.load(Ordering::Relaxed), 0);
        e.hash = SCANNED;
        event(&e, 9);
        assert_eq!(DONE_US.load(Ordering::Relaxed), 9);
    }
}
