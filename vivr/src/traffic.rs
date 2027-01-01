//! (`traffic`) Less traffic while playing, to compare the game's speed on one spot without a
//! relaunch: the game's own caps on moving and parked vehicles, through VIper
//! (`set_traffic_density`, `set_parked_vehicle_density`: the script commands
//! SET_RANDOM_VEHICLE_DENSITY and SET_PARKED_VEHICLE_DENSITY). 1.0 is what the launch gave, and
//! then nothing is called at all.
//!
//! They only lower (VIper: 0 to 1, "it can only lower it"). The emulator's own factor (its
//! LARP_TRAFFIC_DENSITY, given at the launch) is put on what the game's density functions give
//! back, whatever the scripts asked for (its source, the population module), so it stays on top
//! and this cannot go above what the launch gave. Whether the two multiply or the lower one
//! counts is not known: the log's counts will tell.
//! Vehicles already out drive on and are not replaced: the streets follow as they leave.
//! How long that takes is told in the log (the vehicles around at the change, and 10, 30 and 60 s
//! after it).
//!
//! There is nothing like it here for people: VIper's table has no command for their density.
//!
//! A script of the game's that empties the streets by itself would get traffic back from the
//! asking again below (and from the giving back): nothing is asked during a cutscene, and the
//! setting is for comparing speed, not for missions (the menu's help says so).
//!
//! The setting and what the game was last asked for are kept here; the script's run ([`step`],
//! lib.rs `tick`) does the asking. VR off or an unload gives the game its own amount back
//! ([`release`]).

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use viper::Game;
use viper_rt::engine::Pool;

/// Nothing was asked of the game.
const NONE: u32 = u32::MAX;
/// Every this many runs of the script the caps are asked for again (a script of the game's, or a
/// loaded save, may have given them back).
const LOOK_EVERY: u32 = 64;
/// The vehicles around are told in the log this long (s) after a change.
const TELL_AFTER_S: [u64; 3] = [10, 30, 60];

/// The part of the launch's traffic asked for (an `f32`'s bits; 1.0: all of it).
static WANT: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
/// What the game was last asked for, as the above ([`NONE`]: nothing).
static SET: AtomicU32 = AtomicU32::new(NONE);
/// When that changed (us, 0: never), the vehicles around then, and how many of [`TELL_AFTER_S`]
/// were told since.
static CHANGED_US: AtomicU64 = AtomicU64::new(0);
static AROUND: AtomicU32 = AtomicU32::new(0);
static TOLD: AtomicU32 = AtomicU32::new(TELL_AFTER_S.len() as u32);
static RUNS: AtomicU32 = AtomicU32::new(0);

/// `traffic` as the file has it: a part of 1 ("0.5"), or a percentage ("50%", "50 %"). `None`: a
/// word that is no number. Above 1 (or 100 %) is 1: it cannot go above what the launch gave.
pub fn parse(word: &str) -> Option<f32> {
    let w = word.trim().trim_matches('"').trim();
    let (w, per) = match w.strip_suffix('%') {
        Some(rest) => (rest.trim(), 100.0),
        None => (w, 1.0),
    };
    let v = w.replace(',', ".").parse::<f32>().ok()? / per;
    v.is_finite().then(|| v.clamp(0.0, 1.0))
}

pub fn set(v: f32) {
    let v = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    };
    WANT.store(v.to_bits(), Ordering::Relaxed);
}

/// For the VR menu.
pub fn value() -> f32 {
    f32::from_bits(WANT.load(Ordering::Relaxed))
}

fn around() -> u32 {
    Pool::Vehicles.live().len() as u32
}

fn ask(g: &Game<'_>, part: Option<f32>) -> viper::Result<()> {
    g.set_traffic_density(part)?;
    g.set_parked_vehicle_density(part)
}

/// One run of the script (not a per-frame hook path: the log lines here are one for each change
/// and three after it). `there`: the player's character is in the game; `in_scene`: a cutscene
/// runs, and then the game's own scripts are left alone.
pub fn step(g: &Game<'_>, there: bool, in_scene: bool, now_us: u64) {
    let want = WANT.load(Ordering::Relaxed);
    let had = SET.load(Ordering::Relaxed);
    let told = TOLD.load(Ordering::Relaxed) as usize;
    let all = want == 1.0f32.to_bits();
    if all && had == NONE && told >= TELL_AFTER_S.len() {
        return;
    }
    if !there || in_scene {
        return;
    }
    let goal = if all { NONE } else { want };
    if goal != had {
        let part = f32::from_bits(want);
        let n = around();
        match ask(g, (!all).then_some(part)) {
            Ok(()) if all => viper::log!(
                "vr traffic: the game's own amount of moving and parked vehicles again ({n} vehicles around now; more come as the streets fill)"
            ),
            Ok(()) => viper::log!(
                "vr traffic: moving and parked vehicles are capped at {:.0} % of what the launch gave ({n} vehicles around now; those already out drive on, and are not replaced)",
                part * 100.0
            ),
            Err(e) => viper::log!("vr traffic: {:.0} %: not set: {e}", part * 100.0),
        }
        SET.store(goal, Ordering::Relaxed);
        AROUND.store(n, Ordering::Relaxed);
        CHANGED_US.store(now_us.max(1), Ordering::Relaxed);
        TOLD.store(0, Ordering::Relaxed);
        return;
    }
    if let Some(after) = TELL_AFTER_S.get(told) {
        let since = now_us.saturating_sub(CHANGED_US.load(Ordering::Relaxed));
        if since >= after * 1_000_000 {
            TOLD.store(told as u32 + 1, Ordering::Relaxed);
            viper::log!(
                "vr traffic: {} vehicles around {after} s after the change ({} at the change)",
                around(),
                AROUND.load(Ordering::Relaxed)
            );
        }
    }
    if !all
        && RUNS
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(LOOK_EVERY)
    {
        // Asked again, with no line (it is no change).
        let _ = ask(g, Some(f32::from_bits(want)));
    }
}

/// VR off, or the mod unloads: the game's own amount back, if this mod had capped it. The
/// setting stays: with VR on again the script's next run caps it anew.
pub fn release(g: &Game<'_>) {
    TOLD.store(TELL_AFTER_S.len() as u32, Ordering::Relaxed);
    if SET.swap(NONE, Ordering::Relaxed) != NONE {
        let _ = ask(g, None);
        viper::log!("vr traffic: VR is off: the game's own amount of vehicles again");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_traffic_of_the_file() {
        assert_eq!(parse("1.0"), Some(1.0));
        assert_eq!(parse(" \"0.5\" "), Some(0.5));
        assert_eq!(parse("0,25"), Some(0.25));
        assert_eq!(parse("75%"), Some(0.75));
        assert_eq!(parse("50 %"), Some(0.5));
        assert_eq!(parse("0"), Some(0.0));
        // Not above what the launch gave, and not under nothing.
        assert_eq!(parse("1.5"), Some(1.0));
        assert_eq!(parse("150%"), Some(1.0));
        assert_eq!(parse("-0.5"), Some(0.0));
        for bad in ["", "half", "NaN", "inf", "%"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
