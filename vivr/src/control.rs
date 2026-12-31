//! How the game is played (`control_mode`): with the hands, or as a pad game seen in VR.
//!
//! **Motion** (default): as ever. The arms follow the controllers and every gesture the player has
//! on counts: holsters, reloading by hand, throwing, punching, doors, ladders, food, things picked
//! up, the two-handed hold, leaning on a bike, the gun shooting where the hand points.
//!
//! **Gamepad**: the game is played with its own buttons, on the headset's controllers held as a pad
//! or on a real pad. Every gesture in [`GESTURES`] reads as off whatever its own setting says, the
//! arms are the game's own (its animations, its aim), and nothing a hand does is asked of the host.
//! The view still follows the head. The gestures' own settings are not touched: back in Motion each
//! is as the player left it.
//!
//! The mode is over the gestures, not in them: each gesture's switch asks [`gesture`] with its own
//! setting, and that is the one place the mode is looked at. The host has the same setting in its
//! own file (`control_mode` in `vivr_host.toml`, config.rs there); the VR menu writes both.

use core::sync::atomic::{AtomicBool, Ordering};

/// `control_mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Motion,
    Gamepad,
}

/// The settings that read as off in Gamepad mode (the mod's and the host's, by their names in the
/// files): each replaces or blocks something a pad button does. The VR menu shows them off and
/// does not change them there.
pub const GESTURES: &[&str] = &[
    // The mod's (vivr.toml).
    "holster",
    "veh_draw",
    "fists",
    "blade_swing",
    "hand_throw",
    "hand_grab",
    "hand_doors",
    "climb_hands",
    "body_food",
    "reload_hand",
    "reload_only_hand",
    "rack_slide",
    "pull_bolt",
    "pump_shots",
    "loose_rounds",
    "break_open",
    "two_hand",
    "bike_lean",
    "hand_aim",
    // The host's (vivr_host.toml).
    "wheel_hand",
    "wheel_two_hands",
    "grip_wheel",
    "stick_drive",
    "b_bullet_time",
];

static GAMEPAD: AtomicBool = AtomicBool::new(false);

/// The word of the settings files for a mode (any case; Spanish too, as the host reads it).
pub fn parse(word: &str) -> Option<Mode> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["motion", "movimiento", "hands", "manos"]) {
        Some(Mode::Motion)
    } else if is(&["gamepad", "pad", "mando"]) {
        Some(Mode::Gamepad)
    } else {
        None
    }
}

/// The word written to the settings files.
pub const fn word(mode: Mode) -> &'static str {
    match mode {
        Mode::Motion => "motion",
        Mode::Gamepad => "gamepad",
    }
}

pub fn mode() -> Mode {
    if GAMEPAD.load(Ordering::Relaxed) {
        Mode::Gamepad
    } else {
        Mode::Motion
    }
}

/// Gamepad mode is on.
pub fn gamepad() -> bool {
    GAMEPAD.load(Ordering::Relaxed)
}

/// Sets the mode; whether it changed.
pub fn set(mode: Mode) -> bool {
    GAMEPAD.swap(mode == Mode::Gamepad, Ordering::Relaxed) != (mode == Mode::Gamepad)
}

/// Whether a gesture whose own setting says `own` counts in `mode`.
pub const fn counts(own: bool, mode: Mode) -> bool {
    own && matches!(mode, Mode::Motion)
}

/// Whether a gesture whose own setting says `own` counts now. One load: fit for every call.
pub fn gesture(own: bool) -> bool {
    counts(own, mode())
}

/// Whether `key` is a gesture's setting.
pub fn is_gesture(key: &str) -> bool {
    GESTURES.contains(&key)
}

/// Whether the mode holds `key` off now: the VR menu shows it off and leaves its setting alone.
pub fn locks(key: &str) -> bool {
    gamepad() && is_gesture(key)
}

/// For the log, when the mode is read or changed.
pub fn line(mode: Mode) -> &'static str {
    match mode {
        Mode::Motion => "control_mode = motion: the hands play (every gesture as its own setting says)",
        Mode::Gamepad => "control_mode = gamepad: the game is played with the pad's buttons; the arms are the game's own and every hand gesture is off, whatever its own setting says (holsters, reloading by hand, throwing, fists, doors, ladders, food, picking up, the two-handed hold, leaning on a bike, shots from the hand)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_the_files() {
        assert_eq!(parse("motion"), Some(Mode::Motion));
        assert_eq!(parse(" \"Gamepad\" "), Some(Mode::Gamepad));
        assert_eq!(parse("MANDO"), Some(Mode::Gamepad));
        assert_eq!(parse("manos"), Some(Mode::Motion));
        assert_eq!(parse("keyboard"), None);
        assert_eq!(parse(""), None);
        for m in [Mode::Motion, Mode::Gamepad] {
            assert_eq!(parse(word(m)), Some(m));
        }
    }

    #[test]
    fn gamepad_is_over_the_gestures_and_changes_none() {
        // Motion: each gesture is as its own setting says.
        assert!(counts(true, Mode::Motion));
        assert!(!counts(false, Mode::Motion));
        // Gamepad: off whatever it says.
        assert!(!counts(true, Mode::Gamepad));
        assert!(!counts(false, Mode::Gamepad));
        // The setting itself is only read: what it said is there again in Motion.
        let own = [true, false, true];
        let in_pad = own.map(|o| counts(o, Mode::Gamepad));
        let back = own.map(|o| counts(o, Mode::Motion));
        assert_eq!(in_pad, [false; 3]);
        assert_eq!(back, own);
    }

    #[test]
    fn the_gestures_are_named_once() {
        for (i, k) in GESTURES.iter().enumerate() {
            assert!(!GESTURES[..i].contains(k), "{k} twice");
            assert!(is_gesture(k));
        }
        // What only draws or turns the view is no gesture.
        for k in [
            "snap_turn",
            "look_back",
            "strafe",
            "body_lean",
            "turn_body",
            "wheel_3d",
            "chute_turns",
            "aim_dot",
            "gun_fingers",
            "control_mode",
        ] {
            assert!(!is_gesture(k), "{k}");
        }
    }
}
