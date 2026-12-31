//! Knives and bats hit with the arm (0.9.204, `blade_swing`). With a melee weapon in the hand the
//! controllers' right trigger is no longer the game's attack: held, it makes a fast swing of the
//! right hand hit (the host's fist.rs, 0.5.111, as with bare fists: X for the game). The host is
//! told with two flags that never go together otherwise, `GAME_FISTS` and `GAME_NO_FIRE`.
//!
//! That a blade follows the fists' swing with its trigger held is as in **LarpCity VR** 0.9.340 by
//! Rivas1985 and **larp-vr** 0.9.43 by egaliTechnology (GPL-3.0-or-later); which weapons those
//! are is read here from the game's own weapon groups.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static ON: AtomicBool = AtomicBool::new(true);
/// The melee weapon in the hand (hash; 0: none, or not one), and the last weapon asked about.
static BLADE: AtomicU32 = AtomicU32::new(0);
static ASKED: AtomicU32 = AtomicU32::new(0);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    // (Off in Gamepad mode, control.rs.)
    crate::control::gesture(ON.load(Ordering::Relaxed))
}

/// The weapon in the hand (home thread, ten times a second; 0: none). Asks the game for its group
/// until it answers (its data may not be loaded yet).
pub fn look(hash: u32) {
    if ASKED.load(Ordering::Relaxed) == hash {
        return;
    }
    let group = if hash == 0 {
        Some("")
    } else {
        crate::holster::group_name(hash)
    };
    let Some(group) = group else {
        BLADE.store(0, Ordering::Relaxed);
        ASKED.store(0, Ordering::Relaxed);
        return;
    };
    ASKED.store(hash, Ordering::Relaxed);
    let blade = is_blade(group);
    BLADE.store(if blade { hash } else { 0 }, Ordering::Relaxed);
    if blade {
        viper::log!(
            "vr blade: melee weapon {hash:#010x} in the hand ({})",
            if on() {
                "right trigger held and a fast swing = hit"
            } else {
                "blade_swing is off: the right trigger attacks"
            }
        );
    }
}

fn is_blade(group: &str) -> bool {
    group == "Melee"
}

/// Whether the arm's swing hits with what is in the hand (every camera call).
pub fn swings() -> bool {
    on() && BLADE.load(Ordering::Relaxed) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_games_melee_group() {
        assert!(is_blade("Melee"));
        // A grenade is thrown, and what has no named group (a flashlight, binoculars) is a tool.
        assert!(!["Thrown", "", "Pistol", "Shotgun"]
            .into_iter()
            .any(is_blade));
    }
}
