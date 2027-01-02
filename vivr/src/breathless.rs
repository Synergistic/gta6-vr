//! (`no_breathless_blur`) Out of breath, the picture stays clear.
//!
//! With no stamina left the game starts the screen effect `player_staminadepleted`, and stops it once there
//! is some again (the function that changes a person's stamina, image +0x1971180: the start at +0x19712D7).
//! In a headset: the border blurred, with red and blue fringes, and the colours paler (run 65, hunt_039 and
//! 040; the player: sprinting did that). Our modifier (sharp.rs) is in the scripts' slot and does not reach it.
//!
//! So that one start is left out while the VR view has the screen, where the phone's is (the detour of
//! phoneblack.rs). Every other effect starts as ever, and so does this one in the flat game. Its stop is not
//! touched: one that was on already ends as the game ends it. The stamina itself is the game's as before. As
//! the effect is then never on, the game tries again at each change while there is none left: each is left out.
//!
//! [`leaves_out`] runs on a game thread and neither allocates, logs nor waits.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// `player_staminadepleted`, by its name's hash (joaat; fxwatch.rs tests that it is).
pub const EFFECT: u32 = 0xDABA_B33F;
/// Not asked for again by the timer for this long (us), it is over: a menu, a scene, VR off.
const ASKED_US: u64 = 400_000;

static ON: AtomicBool = AtomicBool::new(true);
/// When the timer last asked for it (us, 0: it does not).
static ASKED: AtomicU64 = AtomicU64::new(0);
static LEFT_OUT: AtomicU32 = AtomicU32::new(0);
static TOLD: AtomicBool = AtomicBool::new(false);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn drops(name: u32, on: bool, asked: u64, now: u64) -> bool {
    name == EFFECT && on && asked != 0 && now.saturating_sub(asked) < ASKED_US
}

/// (phoneblack.rs) Whether this start is left out.
pub fn leaves_out(name: u32, now: u64) -> bool {
    let out = drops(name, on(), ASKED.load(Ordering::Relaxed), now);
    if out {
        LEFT_OUT.fetch_add(1, Ordering::Relaxed);
    }
    out
}

/// Every run of the timer with VR on; `view`: our camera has the screen. A line the first time it was left out.
///
/// # Safety
/// On the home thread; `ped` is the player's own character.
pub unsafe fn tick(view: bool, ped: usize, now: u64) -> Option<String> {
    ASKED.store(if view { now.max(1) } else { 0 }, Ordering::Relaxed);
    if LEFT_OUT.load(Ordering::Relaxed) == 0 || TOLD.swap(true, Ordering::Relaxed) {
        return None;
    }
    let stamina = match crate::fxwatch::stamina(ped) {
        Some(s) => format!("{s:.1}"),
        None => String::from("not known"),
    };
    Some(format!(
        "player_staminadepleted ({EFFECT:#010x}) was not started (no_breathless_blur); stamina {stamina}. Told once"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_that_start_is_left_out_and_only_in_the_view() {
        let now = 9_000_000;
        assert!(drops(EFFECT, true, now - 30_000, now));
        // Another effect, the phone's among them; the setting off; the flat game; a menu since.
        for name in [0, 0xB3BB_5C45, 0x96E6_009F, 0x2772_8287] {
            assert!(!drops(name, true, now - 30_000, now));
        }
        assert!(!drops(EFFECT, false, now - 30_000, now));
        assert!(!drops(EFFECT, true, 0, now));
        assert!(!drops(EFFECT, true, now - ASKED_US, now));
    }
}
