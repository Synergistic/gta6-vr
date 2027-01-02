//! (`detail_distance`) How far away trees, houses and things keep their detail, to try in the
//! headset (VR menu > Tests): palms were seen to turn from a dark ball into leaves at about 60 m.
//!
//! The game works out one scale for these distances each frame. A script may give its own number
//! for that one frame: `STREAMING::OVERRIDE_LODSCALE_THIS_FRAME` (f32), which the game's own
//! scripts call with about 0.3 to 2. It is asked for in every run of the mod's script while VR is
//! on, and is gone by itself the frame after the last asking: nothing to give back at an unload.
//! 0 (as it comes): nothing is asked at all.
//!
//! The emulator puts its own factor (its LARP_DRAW_SCALE, given at the launch) into the game's world
//! scale. Whether the number here takes the place of that factor or comes on top of it is not
//! known: the log tells, with the scales before and 2 s after each change.
//!
//! Two other ways were left alone. The world scale could be written straight into the game's
//! memory, but it would have to be put back. And the game's "tree quality" above medium moves only
//! the flat trees further out and not the end of the real ones: trees go missing in between.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper::commands::Args;
use viper::Game;
use viper_rt::link::game_addr;

use crate::memok::readable;

/// `OVERRIDE_LODSCALE_THIS_FRAME(f32)`. The hash: two public lists of build 1.0.2.1 (VISE's
/// `natives.1.0.2.1.json`, MIT, handler at 0x04460A10; ViceHook's, CC BY 4.0). The handler is looked
/// up in the running game by this hash.
const OVERRIDE: u64 = 0x903D_6545_1CCA_559A;
/// `() -> f32`: the scale in use (ViceHook's list, CC BY 4.0: "inferred, not checked in game").
const IN_USE: u64 = 0xA2BA_141A_894A_AF2E;
/// The world's scale (f32, 1.0.2.1), where the game's settings put theirs: named in the source of
/// Vodka Continued (GPL-3.0-or-later), whose log shows it. Only read, for the log.
const WORLD: u32 = 0x0A15_E200;
/// The scale of the main view this frame (f32, 1.0.2.1): named in the source of Tequila
/// (GPL-3.0-or-later, `larp-recomp`'s lod.rs). Only read, for the log.
const VIEW: u32 = 0x0A15_E100;

/// What the game's own scripts ask for.
const LEAST: f32 = 0.3;
const MOST: f32 = 2.0;
/// The log tells the scales again this long after a change.
const TELL_AFTER_US: u64 = 2_000_000;

/// The scale asked for (an `f32`'s bits; 0: none).
static WANT: AtomicU32 = AtomicU32::new(0);
/// The one that was asked for in the last run.
static SET: AtomicU32 = AtomicU32::new(0);
/// When that changed (us; 0: told, or never).
static CHANGED_US: AtomicU64 = AtomicU64::new(0);
/// The game has no such command: not looked for again.
static MISSING: AtomicBool = AtomicBool::new(false);

fn clean(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.clamp(LEAST, MOST)
    } else {
        0.0
    }
}

/// `detail_distance` as the file has it: a number, or "off". `None`: neither.
pub fn parse(word: &str) -> Option<f32> {
    let w = word.trim().trim_matches('"').trim();
    if matches!(w, "off" | "false" | "no") {
        return Some(0.0);
    }
    let v = w.replace(',', ".").parse::<f32>().ok()?;
    v.is_finite().then(|| clean(v))
}

pub fn set(v: f32) {
    WANT.store(clean(v).to_bits(), Ordering::Relaxed);
}

/// For the VR menu.
pub fn value() -> f32 {
    f32::from_bits(WANT.load(Ordering::Relaxed))
}

/// A float of the game's, for the log (NaN: not there).
fn peek(rva: u32) -> f32 {
    let at = game_addr(rva);
    if !readable(at, 4) {
        return f32::NAN;
    }
    // SAFETY: four bytes that can be read, just looked at.
    unsafe { viper_rt::engine::rd::<f32>(at) }
}

fn tell(g: &Game<'_>, when: &str) {
    // SAFETY: the command takes nothing and gives one float.
    let used = unsafe { g.call_by_hash(IN_USE, &Args::new(), 1) }.map_or(f32::NAN, |r| r.f32());
    viper::log!(
        "vr detail: {when}: the scale in use {used:.3}, the world's {:.3}, the main view's {:.3}",
        peek(WORLD),
        peek(VIEW)
    );
}

/// One run of the script, once a frame. `there`: the player's character is in the game; `in_scene`:
/// a cutscene runs, and then its own distances are left alone. Two log lines for each change, no more.
pub fn step(g: &Game<'_>, there: bool, in_scene: bool, now_us: u64) {
    let want = WANT.load(Ordering::Relaxed);
    let changed = CHANGED_US.load(Ordering::Relaxed);
    if want == 0 && SET.load(Ordering::Relaxed) == 0 && changed == 0 {
        return;
    }
    if !there || in_scene || MISSING.load(Ordering::Relaxed) {
        return;
    }
    if SET.load(Ordering::Relaxed) != want {
        // (The first look for a command goes through all the game's, about 50 ms, once.)
        if g.command_handler(OVERRIDE).is_none() {
            MISSING.store(true, Ordering::Relaxed);
            viper::log!("vr detail: the game has no command for the distance: nothing is done");
            return;
        }
        tell(g, "before");
        if want == 0 {
            viper::log!("vr detail: nothing is asked for any more");
        } else {
            viper::log!("vr detail: {:.2} is asked for", f32::from_bits(want));
        }
        SET.store(want, Ordering::Relaxed);
        CHANGED_US.store(now_us.max(1), Ordering::Relaxed);
    } else if changed != 0 && now_us.saturating_sub(changed) >= TELL_AFTER_US {
        CHANGED_US.store(0, Ordering::Relaxed);
        tell(g, "2 s after");
    }
    if want != 0 {
        let mut a = Args::new();
        a.f32(f32::from_bits(want));
        // SAFETY: (f32), nothing given back; on VIper's home thread, as all commands here.
        let _ = unsafe { g.call_by_hash(OVERRIDE, &a, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_of_the_file() {
        assert_eq!(parse("0"), Some(0.0));
        assert_eq!(parse("off"), Some(0.0));
        assert_eq!(parse(" \"1.3\" "), Some(1.3));
        assert_eq!(parse("1,6"), Some(1.6));
        // No further than the game's own scripts go, and never backwards.
        assert_eq!(parse("9"), Some(MOST));
        assert_eq!(parse("0.1"), Some(LEAST));
        assert_eq!(parse("-1"), Some(0.0));
        for bad in ["", "far", "NaN", "inf"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
