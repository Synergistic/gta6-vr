//! How the game is played (`control_mode`): with the hands, or as a pad game seen in VR.
//!
//! **Motion** (default): as ever. The arms follow the controllers and every gesture the player has
//! on counts: holsters, reloading by hand, throwing, punching, doors, ladders, things picked
//! up, the two-handed hold, leaning on a bike, the gun shooting where the hand points.
//!
//! **Gamepad**: the game is played with its own buttons, on the headset's controllers held as a pad
//! or on a real pad. Every gesture in [`GESTURES`] reads as off whatever its own setting says, the
//! arms are the game's own (its animations, its aim), and nothing a hand does is asked of the host.
//! The view still follows the head. The gestures' own settings are not touched: back in Motion each
//! is as the player left it.
//!
//! The view from behind the character (`camera = "third"`, third.rs) holds the hands off the same
//! way while it is on, in either mode: the hands are not in that picture. [`hands_off`] is the one
//! question for both. So does getting into a vehicle (`veh_entry_arms`, car.rs `EntryArms`), from
//! the first sign of it until the character sits as it drives: its arms open the door and start
//! the engine meanwhile.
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
    "grab_by_hand",
    "touch_people",
    "phone_aim",
    "key_by_hand",
    "wires_by_hand",
    "climb_hands",
    "reload_hand",
    "reload_only_hand",
    "rack_slide",
    "pull_bolt",
    "pump_shots",
    "loose_rounds",
    "break_open",
    "two_hand",
    "hand_aim",
    // The host's (vivr_host.toml).
    "wheel_hand",
    "wheel_two_hands",
    "grip_wheel",
    "stick_drive",
    "b_bullet_time",
];

static GAMEPAD: AtomicBool = AtomicBool::new(false);
/// The view is from behind the character now (third.rs): the hands are not in the picture, so
/// they do nothing either, as in Gamepad mode. Not a setting: lib.rs says it while it is so.
static THIRD: AtomicBool = AtomicBool::new(false);
/// (`veh_entry_arms`) The character is getting into a vehicle now: its arms are busy with the
/// door, the driver, the wires. Not a setting either: lib.rs says it while it is so.
static BUSY: AtomicBool = AtomicBool::new(false);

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

/// The view is from behind the character (third.rs), or no longer.
pub fn set_third(on: bool) {
    THIRD.store(on, Ordering::Relaxed);
}

/// The character is getting into a vehicle (car.rs `EntryArms`), or no longer.
pub fn set_busy(on: bool) {
    BUSY.store(on, Ordering::Relaxed);
}

/// The hands do nothing now: Gamepad mode, the view from behind the character, or the character
/// is getting into a vehicle. The one place they are looked at: the arms are the game's own, no
/// gesture counts, nothing a hand does is asked of the host.
pub fn hands_off() -> bool {
    gamepad() || THIRD.load(Ordering::Relaxed) || BUSY.load(Ordering::Relaxed)
}

/// Whether a gesture whose own setting says `own` counts in `mode`, with the view from behind the
/// character or not (`third`).
pub const fn counts(own: bool, mode: Mode, third: bool) -> bool {
    own && matches!(mode, Mode::Motion) && !third
}

/// Whether a gesture whose own setting says `own` counts now (getting into a vehicle holds them
/// off as the view from behind does). Three loads: fit for every call.
pub fn gesture(own: bool) -> bool {
    counts(
        own,
        mode(),
        THIRD.load(Ordering::Relaxed) || BUSY.load(Ordering::Relaxed),
    )
}

/// Whether `key` is a gesture's setting.
pub fn is_gesture(key: &str) -> bool {
    GESTURES.contains(&key)
}

/// Whether `key` is held off now (Gamepad mode, or the view from behind the character): the VR
/// menu shows it off and leaves its setting alone. (Not for the seconds of getting into a
/// vehicle: the rows stay as they are.)
pub fn locks(key: &str) -> bool {
    (gamepad() || THIRD.load(Ordering::Relaxed)) && is_gesture(key)
}

/// For the VR menu: why a gesture's row is held off now.
pub fn locked_note() -> &'static str {
    if gamepad() {
        "VR: off while Controls is Gamepad"
    } else {
        "VR: off while the camera is Third person"
    }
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
        assert!(counts(true, Mode::Motion, false));
        assert!(!counts(false, Mode::Motion, false));
        // Gamepad: off whatever it says.
        assert!(!counts(true, Mode::Gamepad, false));
        assert!(!counts(false, Mode::Gamepad, false));
        // The setting itself is only read: what it said is there again in Motion.
        let own = [true, false, true];
        let in_pad = own.map(|o| counts(o, Mode::Gamepad, false));
        let back = own.map(|o| counts(o, Mode::Motion, false));
        assert_eq!(in_pad, [false; 3]);
        assert_eq!(back, own);
    }

    #[test]
    fn the_view_from_behind_holds_the_hands_off_as_gamepad_does() {
        // In either mode, and nothing is changed: back in first person each is as it was.
        let own = [true, false, true];
        assert_eq!(own.map(|o| counts(o, Mode::Motion, true)), [false; 3]);
        assert_eq!(own.map(|o| counts(o, Mode::Gamepad, true)), [false; 3]);
        assert_eq!(own.map(|o| counts(o, Mode::Motion, false)), own);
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
            "turn_rate",
            "third_stick",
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
