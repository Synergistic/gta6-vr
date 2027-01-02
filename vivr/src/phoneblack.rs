//! No black picture as the game's phone comes out or goes away (`phone_no_black`, on as it comes).
//!
//! Seen in run 52, in the game's own picture: as the handset comes into the hand, black, and then
//! over seven pictures (140 ms) bright again, blurred and darker to the corners meanwhile. A plain
//! fade of the screen does not blur. Two things of the game's can do all three, and its code does
//! not say which of them it is here:
//!
//! - its *look* for the phone: a script puts timecycle modifier 3553 in the one slot for scripts
//!   about then, and takes it out just before the handset leaves the hand. Its strength is a number
//!   of its own, which a script can run down over some pictures. Each such change also starts the
//!   eye's getting used to the light anew (three pictures), and so does ours (sharp.rs), put back
//!   up to a quarter of a second after the phone's is gone;
//! - a *screen effect* (the game's "animpostfx"): one started by name, which runs by itself.
//!
//! Both are mended, and only round the phone:
//!
//! - the phone's look is not shown while the phone is out: where the game applies its modifiers,
//!   once a picture, ours (or none, with `sharp` off) stands in its place for that one call. The
//!   slot itself keeps what the script put there, so the script finds it as it left it. Nobody
//!   else's modifier is ever replaced;
//! - one screen effect, [`PHONE_EFFECT`], does not start within two seconds from when the home screen's
//!   list is emptied (the phone comes out, or goes away) or the phone is first seen in the hand. Every
//!   other one starts as ever, a mission's too, and is told as started.
//!
//! What happened in those seconds is kept in memory and told in one line when they are over
//! ([`tell`]): each change of the slot, its strength, the way from one modifier to another, the
//! game's screen fade, and each effect by its name's hash with the script that asked. In run 53 there was
//! no black with both mended; which of the two it was is not known yet.
//!
//! The detours run on the game's threads and neither allocate, log nor wait.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};

use viper_rt::script;

use crate::phone;
use crate::phoneui::{self, Live};
use crate::relay::{Moved, Relay};

// --- The game's side (build 1.0.2.1) ---------------------------------------------------------------

/// Applies the scripts' timecycle modifiers, `void()`, once a picture: found as the one reader of
/// the slot below. Eight pushes and `sub rsp, 0xB8`.
static APPLY: Relay = Relay::new(
    0x0049_8110,
    &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0xB8, 0x00, 0x00, 0x00,
    ],
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPBAPL\0"),
);
/// Starts a screen effect, `void(u32 name, u32 kind, u32 ms, f32 strength, bool)`: what the commands
/// VI_ANIMPOSTFX_PLAY (0x03C0FC30) and _ANIMPOSTFX_PLAY_TAG (0x03C0FC80) call, and the game's own
/// code. It puts the effect in a queue and returns nothing. Eight pushes and `sub rsp, 0x78`.
static EFFECT: Relay = Relay::new(
    0x00B2_CB00,
    &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC,
        0x78,
    ],
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPBEFF\0"),
);

// The scripts' slot, in the timecycle's own data. Found in what SET_TIMECYCLE_MODIFIER (0x03C23680),
// its strength (0x03C23670), CLEAR (0x03C35F40) and the two transitions (0x043452A0, 0x059872C0)
// write, and [`APPLY`] reads.
/// The modifier's index (i32, -1: none).
const INDEX: usize = 0x0AB4_BB04;
/// Its strength (f32).
const STRENGTH: usize = 0x0AB4_BB08;
/// The index it goes over to (i32, -1: none), and how far that is, or the way out (f32).
const NEXT: usize = 0x0AB4_BB0C;
const PROGRESS: usize = 0x0AB4_BB10;
/// Whether it is on its way out (a byte).
const LEAVING: usize = 0x0AB4_BB18;
/// How many more pictures the exposure starts anew (i32): 3 is put here by 0x05B7D8F0, which SET and
/// CLEAR end with, and 0x055530A0, the exposure's mean over the last pictures, counts it down.
const RESTART: usize = 0x0765_9800;
/// How dark the screen's fade is, 0 to 1: 0x05975440 makes the drawn alpha of it.
const FADE: usize = 0x098C_144C;

/// The code that names those places, as it is in the build: another build, and nothing is done.
const CODE: [(u32, &str); 4] = [
    (
        0x03C2_3692,
        "89 05 6C 84 F2 06 C7 05 6A 84 F2 06 FF FF FF FF B9 03 00 00 00 48 83 C4 28 E9 40 A2 F5 01",
    ),
    (
        0x03C3_5F40,
        "48 B8 FF FF FF FF 00 00 80 3F B9 03 00 00 00 48 89 05 AE 5B F1 06 C7 05 AC 5B F1 06 FF FF FF FF C6 05 B1 5B F1 06 00 E9 84 79 F4 01",
    ),
    (0x05B7_D8F0, "89 0D 0A BF AD 01 C3"),
    (
        0x0597_5440,
        "C5 FA 10 05 04 C0 F4 03 C5 FA 59 05 18 4B 7E 00",
    ),
];

/// The phone's look by its place in the game's table: the same in all three openings of run 52 that
/// could show it (its name is not known). Files that mods load are put after the game's own.
const PHONE_LOOK: i32 = 3553;

/// A word of the game's own data.
fn word(rva: usize) -> &'static AtomicU32 {
    // SAFETY: only reached with the detours in, so in the build whose code names these places
    // ([`install`]): four bytes at a multiple of four in the image's data, always there.
    unsafe { &*((viper_rt::hooks::game_base() + rva) as *const AtomicU32) }
}

fn byte(rva: usize) -> &'static AtomicU8 {
    // SAFETY: as above, one byte.
    unsafe { &*((viper_rt::hooks::game_base() + rva) as *const AtomicU8) }
}

// --- The setting -----------------------------------------------------------------------------------

/// Which of the two is mended: a bit each.
const LOOK: u32 = 1;
const EFFECTS: u32 = 2;
const BOTH: u32 = LOOK | EFFECTS;
static MODE: AtomicU32 = AtomicU32::new(BOTH);

/// What the word of the settings files says, as a number ([`set`]).
pub fn parse(word: &str) -> Option<f32> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["on", "true", "1", "yes", "si", "sí"]) {
        Some(0.0)
    } else if is(&["look"]) {
        Some(1.0)
    } else if is(&["effects"]) {
        Some(2.0)
    } else if is(&["off", "false", "0", "no"]) {
        Some(3.0)
    } else {
        None
    }
}

fn mode_of(number: f32) -> u32 {
    match number {
        n if n > 2.5 => 0,
        n if n > 1.5 => EFFECTS,
        n if n > 0.5 => LOOK,
        _ => BOTH,
    }
}

pub fn set(number: f32) {
    MODE.store(mode_of(number), Ordering::Relaxed);
}

fn mode_word(mode: u32) -> &'static str {
    match mode {
        0 => "off",
        EFFECTS => "effects",
        LOOK => "look",
        _ => "on",
    }
}

// --- When ------------------------------------------------------------------------------------------

/// What is watched after the phone's list was emptied or the phone was first seen: in run 52 the
/// handset was in the hand 0.6 s after the one, and out of it 0.7 s and the phone away 1.5 s after
/// the other.
const MOMENT_US: u64 = 2_000_000;
/// And after the phone's look came or went, should that be late: ours is back within 0.25 s.
const AFTER_LOOK_US: u64 = 700_000;
/// The timer tells it this long after the end (nothing is being written then).
const QUIET_US: u64 = 200_000;
/// However many times it is made longer, one line is of no more than this.
const LONGEST_US: u64 = 6_000_000;

/// When it began (0: nothing is being watched or waits to be told), and when it is over.
static BEGAN: AtomicU64 = AtomicU64::new(0);
static UNTIL: AtomicU64 = AtomicU64::new(0);

/// It begins, or goes on for `more`.
fn watch(now_us: u64, more: u64) {
    let began = match BEGAN.compare_exchange(0, now_us, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => now_us,
        Err(at) => at,
    };
    UNTIL.fetch_max((now_us + more).min(began + LONGEST_US), Ordering::AcqRel);
}

fn watched(now_us: u64) -> bool {
    BEGAN.load(Ordering::Relaxed) != 0 && now_us < UNTIL.load(Ordering::Relaxed)
}

/// The home screen's list is emptied: the phone comes out, or goes away (phonehooks.rs).
pub fn emptied(now_us: u64) {
    if APPLY.installed() && crate::LIVE.load(Ordering::Relaxed) {
        watch(now_us, MOMENT_US);
    }
}

// --- What is kept for the log ----------------------------------------------------------------------

const KEPT: usize = 40;
/// Each: when and what kind, and two words of its own.
static NOTES: [[AtomicU64; 3]; KEPT] = [const { [const { AtomicU64::new(0) }; 3] }; KEPT];
static NOTED: AtomicU32 = AtomicU32::new(0);
/// Pictures in which another look stood for the phone's.
static STOOD: AtomicU32 = AtomicU32::new(0);

const KIND_SLOT: u64 = 1;
const KIND_EFFECT: u64 = 2;
const DROPPED: u64 = 1 << 4;

fn note(now_us: u64, kind: u64, a: u64, b: u64) {
    let i = NOTED.fetch_add(1, Ordering::AcqRel) as usize;
    if let Some(n) = NOTES.get(i) {
        n[1].store(a, Ordering::Relaxed);
        n[2].store(b, Ordering::Relaxed);
        n[0].store(now_us << 8 | kind, Ordering::Release);
    }
}

// --- The look --------------------------------------------------------------------------------------

/// The scripts' slot as one call finds it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    index: i32,
    strength: f32,
    next: i32,
    leaving: bool,
}

impl Slot {
    fn read() -> Slot {
        Slot {
            index: word(INDEX).load(Ordering::Relaxed) as i32,
            strength: f32::from_bits(word(STRENGTH).load(Ordering::Relaxed)),
            next: word(NEXT).load(Ordering::Relaxed) as i32,
            leaving: byte(LEAVING).load(Ordering::Relaxed) != 0,
        }
    }
}

/// What is done about the phone's look in one call, with the phone out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    /// The slot is as it is.
    Nothing,
    /// For this call ours is in the slot.
    Stand,
    /// It was going over to the phone's look: it is there at once, and then as above.
    Arrive,
    /// It was on its way out of the phone's look: that is done at once, and then as above.
    Leave,
}

fn what(s: Slot) -> Do {
    match (s.index, s.next) {
        (_, PHONE_LOOK) => Do::Arrive,
        // (Over to another's look: that one is not ours to touch.)
        (_, n) if n >= 0 => Do::Nothing,
        (PHONE_LOOK, _) if s.leaving => Do::Leave,
        (PHONE_LOOK, _) => Do::Stand,
        _ => Do::Nothing,
    }
}

/// The modifier of sharp.rs while it is wanted (-1: it is not).
static OURS: AtomicI32 = AtomicI32::new(-1);

/// (sharp.rs) The index of its modifier while it is to be on.
pub fn ours(index: Option<u32>) {
    let i = index.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1);
    OURS.store(i, Ordering::Relaxed);
}

// What the calls remember of each other: only [`apply_detour`] uses these (and [`tell`] the second).
static LAST_INDEX: AtomicI32 = AtomicI32::new(-1);
static LAST_NOTED: AtomicU64 = AtomicU64::new(u64::MAX);
static WAS_OUT: AtomicBool = AtomicBool::new(false);
/// For so many calls more a new start of the exposure is taken to be the last change's.
static CHANGED: AtomicU32 = AtomicU32::new(0);

/// A strength or a fade in hundredths (255: more than 2.5, less than 0, or no number).
fn percent(v: f32) -> u64 {
    if (0.0..=2.5).contains(&v) {
        (v * 100.0 + 0.5) as u64
    } else {
        255
    }
}

/// A slot, the fade and whether the exposure starts anew, in one word for the log.
fn packed(s: Slot, fade: f32, anew: bool) -> u64 {
    u64::from(s.index as u16)
        | u64::from(s.next as u16) << 16
        | percent(s.strength) << 32
        | percent(fade) << 40
        | u64::from(s.leaving) << 48
        | u64::from(anew) << 49
}

extern "C" fn apply_detour() {
    let original = APPLY.original();
    if original == 0 {
        return;
    }
    // SAFETY: the relay's copy of the function's start, which goes on in the function itself; it
    // takes nothing and returns nothing.
    let run = || unsafe { core::mem::transmute::<usize, extern "C" fn()>(original)() };
    if !crate::LIVE.load(Ordering::Relaxed) {
        return run();
    }
    let now = viper_rt::sys::now_us();
    let out = phone::out(now);
    if out && !WAS_OUT.swap(out, Ordering::Relaxed) {
        watch(now, MOMENT_US);
    }
    WAS_OUT.store(out, Ordering::Relaxed);
    let s = Slot::read();
    let before = LAST_INDEX.swap(s.index, Ordering::Relaxed);
    if before != s.index {
        CHANGED.store(3, Ordering::Relaxed);
        if out && (before == PHONE_LOOK || s.index == PHONE_LOOK) {
            watch(now, AFTER_LOOK_US);
        }
    } else {
        let n = CHANGED.load(Ordering::Relaxed);
        CHANGED.store(n.saturating_sub(1), Ordering::Relaxed);
    }
    let watching = watched(now);
    if !watching && !out {
        return run();
    }
    let mend = MODE.load(Ordering::Relaxed) & LOOK != 0;
    if watching {
        let anew = word(RESTART).load(Ordering::Relaxed) as i32 > 0;
        let fade = f32::from_bits(word(FADE).load(Ordering::Relaxed));
        let p = packed(s, fade, anew);
        if LAST_NOTED.swap(p, Ordering::Relaxed) != p {
            note(now, KIND_SLOT, p, 0);
        }
        // The exposure goes on from what it was, if it is a modifier's change that starts it anew.
        if mend && anew && CHANGED.load(Ordering::Relaxed) > 0 {
            word(RESTART).store(0, Ordering::Relaxed);
        }
    }
    let held = match if mend { what(s) } else { Do::Nothing } {
        Do::Nothing => return run(),
        Do::Stand => PHONE_LOOK,
        // As the function itself ends the way there and the way out (0x0049870D, 0x004982B1).
        Do::Arrive => {
            word(INDEX).store(PHONE_LOOK as u32, Ordering::Relaxed);
            word(NEXT).store(u32::MAX, Ordering::Relaxed);
            PHONE_LOOK
        }
        Do::Leave => {
            byte(LEAVING).store(0, Ordering::Relaxed);
            word(PROGRESS).store(0, Ordering::Relaxed);
            word(INDEX).store(u32::MAX, Ordering::Relaxed);
            -1
        }
    };
    STOOD.fetch_add(1, Ordering::Relaxed);
    let (ours, full) = (OURS.load(Ordering::Relaxed), 1.0f32.to_bits());
    word(INDEX).store(ours as u32, Ordering::Relaxed);
    word(STRENGTH).store(full, Ordering::Relaxed);
    run();
    // Back, unless a script has put something else there meanwhile.
    let back = |rva, from: u32, to: u32| {
        let _ = word(rva).compare_exchange(from, to, Ordering::Relaxed, Ordering::Relaxed);
    };
    back(INDEX, ours as u32, held as u32);
    back(STRENGTH, full, s.strength.to_bits());
}

// --- The effects -----------------------------------------------------------------------------------

/// The effect of the phone coming out and going away, by its name's hash (the name is not known): run 53
/// had it 40 times, started by the game itself with the phone each time. One other came then, 0xacf4945b,
/// once, by the phone's own script.
const PHONE_EFFECT: u32 = 0xB3BB_5C45;

/// This one is not started (within the time that is watched).
fn drops(mode: u32, name: u32) -> bool {
    mode & EFFECTS != 0 && name == PHONE_EFFECT
}

extern "C" fn effect_detour(name: u32, kind: u32, ms: u32, strength: f32, last: u8) {
    let now = viper_rt::sys::now_us();
    crate::phoneready::effect(name, now);
    // (`no_breathless_blur`, breathless.rs: not the phone's, but it comes this way too.)
    if crate::LIVE.load(Ordering::Relaxed) && crate::breathless::leaves_out(name, now) {
        return;
    }
    if watched(now) && crate::LIVE.load(Ordering::Relaxed) {
        // SAFETY: on a game thread, in a game that VIper checked; it only answers.
        let script = unsafe { script::current() }.unwrap_or(0);
        let drop = drops(MODE.load(Ordering::Relaxed), name);
        let how = KIND_EFFECT | if drop { DROPPED } else { 0 };
        let b = u64::from(script) | u64::from(ms.min(0xFFFF)) << 32;
        note(now, how, u64::from(name), b);
        if drop {
            return;
        }
    }
    crate::fxwatch::started(name);
    let original = EFFECT.original();
    if original == 0 {
        return;
    }
    type Start = extern "C" fn(u32, u32, u32, f32, u8);
    // SAFETY: the relay's copy of the function's start, with what it was called with.
    unsafe { core::mem::transmute::<usize, Start>(original)(name, kind, ms, strength, last) }
}

/// Every screen effect passes here (phoneready.rs).
pub fn sees_effects() -> bool {
    EFFECT.installed()
}

// --- In, out, and the line -------------------------------------------------------------------------

static TRIED: AtomicBool = AtomicBool::new(false);

/// Puts the detours in, once; how it went, for the log.
fn install() -> String {
    let base = viper_rt::hooks::game_base();
    let good = |c: &(u32, &str)| phoneui::code_is(&Live, base + c.0 as usize, c.1) == Some(true);
    if base == 0 || !CODE.iter().all(good) {
        return "; the game's code is not as expected: nothing is done".into();
    }
    // SAFETY: on the home thread, in the game. The relay checks the code before it changes the
    // entry, and each detour has the function's signature and calls it with what it was given.
    let how = unsafe {
        [
            ("look", APPLY.install(apply_detour as *const () as usize)),
            (
                "effects",
                EFFECT.install(effect_detour as *const () as usize),
            ),
        ]
    };
    let mut line = String::new();
    for (name, r) in how {
        line.push_str(&match r {
            Ok(s) => format!("; {name}: {s}"),
            Err(e) => format!("; {name}: NOT in ({e})"),
        });
    }
    line
}

/// Each timer run with VR on (home thread): the detours the first time the setting is not off, or
/// `no_breathless_blur` is on, and the line of what is over.
pub fn tell(now_us: u64) {
    let mode = MODE.load(Ordering::Relaxed);
    // (The effects' detour is breathless.rs's way in too; what is not asked for passes through both.)
    if (mode != 0 || crate::breathless::on()) && !TRIED.swap(true, Ordering::Relaxed) {
        viper::log!(
            "vr phone black: phone_no_black={}{}",
            mode_word(mode),
            install()
        );
    }
    let began = BEGAN.load(Ordering::Acquire);
    if began == 0 || now_us < UNTIL.load(Ordering::Acquire) + QUIET_US {
        return;
    }
    let n = NOTED.load(Ordering::Acquire) as usize;
    let stood = STOOD.swap(0, Ordering::Relaxed);
    viper::log!(
        "vr phone black: phone_no_black={}, the phone {} at the end: {}",
        mode_word(mode),
        if phone::out(now_us) { "out" } else { "away" },
        line(began, n, stood)
    );
    for n in &NOTES {
        n[0].store(0, Ordering::Relaxed);
    }
    NOTED.store(0, Ordering::Release);
    LAST_NOTED.store(u64::MAX, Ordering::Relaxed);
    UNTIL.store(0, Ordering::Release);
    BEGAN.store(0, Ordering::Release);
}

fn line(began: u64, n: usize, stood: u32) -> String {
    let scripts = script::threads();
    let mut line = String::new();
    for [head, a, b] in NOTES.iter().take(n) {
        let (head, a) = (head.load(Ordering::Acquire), a.load(Ordering::Relaxed));
        let b = b.load(Ordering::Relaxed);
        if head == 0 {
            continue;
        }
        let ms = (head >> 8).saturating_sub(began) / 1000;
        line.push_str(&format!("+{ms} "));
        if head & 0xF == KIND_SLOT {
            line.push_str(&slot_text(a));
        } else {
            let id = b as u32;
            let by = scripts.iter().find(|t| t.id == id).map(|t| t.name_hash);
            let by = match by {
                _ if id == 0 => String::from("the game itself"),
                Some(name) => format!("script {name:#010x}"),
                None => String::from("a script that is gone"),
            };
            let dropped = if head & DROPPED != 0 {
                ", not started"
            } else {
                ", started"
            };
            line.push_str(&format!(
                "EFFECT {:#010x} for {} ms by {by}{dropped}",
                a as u32,
                b >> 32,
            ));
        }
        line.push_str("; ");
    }
    if n > KEPT {
        line.push_str(&format!("{} more; ", n - KEPT));
    }
    line.push_str(&format!(
        "the phone's look was not shown in {stood} pictures"
    ));
    line
}

/// One note of the slot, in words.
fn slot_text(p: u64) -> String {
    let look = |i: u16| match i32::from(i as i16) {
        -1 => String::from("none"),
        PHONE_LOOK => format!("the phone's ({PHONE_LOOK})"),
        i if i == OURS.load(Ordering::Relaxed) => format!("ours ({i})"),
        i => format!("{i}"),
    };
    let hundredths = |at: u32| (p >> at & 0xFF) as f32 / 100.0;
    let mut t = format!("look {} x{:.2}", look(p as u16), hundredths(32));
    let next = (p >> 16) as u16;
    if next != u16::MAX {
        t.push_str(&format!(" going over to {}", look(next)));
    }
    if p >> 48 & 1 == 1 {
        t.push_str(" on its way out");
    }
    if p >> 49 & 1 == 1 {
        t.push_str(", exposure anew");
    }
    if p >> 40 & 0xFF != 0 {
        t.push_str(&format!(", SCREEN FADE {:.2}", hundredths(40)));
    }
    t
}

/// The game's functions run as they were from now on.
pub fn unload() {
    APPLY.release();
    EFFECT.release();
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: Slot = Slot {
        index: -1,
        strength: 1.0,
        next: -1,
        leaving: false,
    };

    #[test]
    fn only_the_phones_look_gives_way() {
        let phones = Slot {
            index: PHONE_LOOK,
            ..FREE
        };
        // However strong it is.
        for strength in [0.0, 0.4, 1.0] {
            assert_eq!(what(Slot { strength, ..phones }), Do::Stand);
        }
        // None, ours or a mission's: as they are, and on their way out too.
        for index in [-1, 63, 3552, 3554] {
            for leaving in [false, true] {
                let s = Slot {
                    index,
                    leaving,
                    ..FREE
                };
                assert_eq!(what(s), Do::Nothing);
            }
        }
        // On the way there from another, on the way out, and on the way to a mission's.
        let to = |index, next| Slot {
            index,
            next,
            ..FREE
        };
        assert_eq!(what(to(63, PHONE_LOOK)), Do::Arrive);
        assert_eq!(what(to(-1, PHONE_LOOK)), Do::Arrive);
        assert_eq!(what(to(PHONE_LOOK, 63)), Do::Nothing);
        let out = Slot {
            leaving: true,
            ..phones
        };
        assert_eq!(what(out), Do::Leave);
    }

    #[test]
    fn only_the_phones_effect_is_left_out() {
        for mode in [BOTH, EFFECTS] {
            assert!(drops(mode, PHONE_EFFECT));
            // The phone's script's, a mission's, none.
            for name in [0xACF4_945B, 0x1234_5678, 0] {
                assert!(!drops(mode, name));
            }
        }
        assert!(!drops(LOOK, PHONE_EFFECT) && !drops(0, PHONE_EFFECT));
    }

    #[test]
    fn the_words_of_the_file_are_known() {
        for (word, number, mode) in [
            ("on", 0.0, BOTH),
            ("true", 0.0, BOTH),
            ("look", 1.0, LOOK),
            ("effects", 2.0, EFFECTS),
            ("off", 3.0, 0),
            ("false", 3.0, 0),
        ] {
            assert_eq!(parse(word), Some(number), "{word}");
            assert_eq!(mode_of(number), mode, "{word}");
            assert_eq!(parse(mode_word(mode)), Some(number));
        }
        assert_eq!(parse("maybe"), None);
    }

    #[test]
    fn a_note_says_what_the_slot_was() {
        let s = Slot {
            index: PHONE_LOOK,
            strength: 0.57,
            ..FREE
        };
        assert_eq!(
            slot_text(packed(s, 0.0, false)),
            "look the phone's (3553) x0.57"
        );
        let s = Slot {
            index: 63,
            next: PHONE_LOOK,
            leaving: true,
            ..FREE
        };
        assert_eq!(
            slot_text(packed(s, 0.25, true)),
            "look 63 x1.00 going over to the phone's (3553) on its way out, exposure anew, SCREEN FADE 0.25"
        );
        assert_eq!(slot_text(packed(FREE, 0.0, false)), "look none x1.00");
        assert_eq!(percent(f32::NAN), 255);
    }

    #[test]
    fn a_moment_goes_on_but_not_for_ever() {
        watch(1_000, MOMENT_US);
        assert!(watched(1_000) && watched(MOMENT_US));
        assert!(!watched(1_000 + MOMENT_US));
        for t in 1..20 {
            watch(t * 1_000_000, MOMENT_US);
        }
        assert!(watched(LONGEST_US) && !watched(1_000 + LONGEST_US));
        UNTIL.store(0, Ordering::Relaxed);
        BEGAN.store(0, Ordering::Relaxed);
    }

    #[test]
    fn the_ways_in_have_enough_room() {
        assert!(APPLY.prologue.len() >= 14 && EFFECT.prologue.len() >= 14);
        assert!(APPLY.mark != EFFECT.mark && APPLY.rva != EFFECT.rva);
    }
}
