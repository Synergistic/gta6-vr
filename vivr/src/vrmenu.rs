//! In-game settings menu for VR (0.9.59): what used to be keys and toml lines, in a menu drawn
//! with the game's own UI (VIper's menu movie, the same look as VIper's trainer menu), usable with
//! the Quest controllers inside the headset or with the keyboard.
//!
//! **Opening it.** Ctrl+Alt+M (rebindable as `[keys] vr_menu`), or both thumbsticks pressed in
//! and held half a second (host with the controllers' buttons, VRH1 flag bit 17). An Xbox pad
//! opens and moves it the same way (both sticks pressed and held, left stick or direction pad, A,
//! B), with a host that tells the pad in the VRH1 flags, bits 22 to 28.
//!
//! **Moving in it.** Controllers: left stick up/down picks a row, left/right changes its value,
//! A chooses (on/off, opens a page), B goes back (closes on the first page). Keyboard: arrows,
//! Enter, Backspace. While the menu is open the host gives the game the controllers at rest
//! (VRG1 offset 60, see PROTOCOLO_POSE.md), so the player does not walk while choosing.
//!
//! **Where the values go.** The headset's settings (picture, HUD panel, controllers) are the
//! host's: they are written into `vivr_host.toml` (the host reads it again whenever it
//! changes, so they apply at once; the first write of a session keeps the file as it was as
//! `vivr_host.toml.antes-menu`). The mod's own settings apply at once too and are saved with
//! VIper's settings (`mods\vivr\settings.toml`, which wins over `vivr.toml` at the next
//! start), so the 4096-byte limit of `vivr.toml` is not touched.
//!
//! Input is read on every hook call (any thread, lock-free but for a try-lock) and queued; the
//! menu itself (its state, the movie, the files) lives on VIper's home thread, in a timer.

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use viper::{Chord, Flow, Game, Key, Mod, Movie, MovieArg};

use crate::{adjust, Locked, Shared, FRAME};

/// VIper's menu movie (GPL-3.0, from VIper's `crates/viper/menu`): `root.viper_set` /
/// `root.viper_hide`.
static MENU_GFX: &[u8] = include_bytes!("../assets/menu.gfx");

// --- What the menu shows ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Src {
    /// `vivr_host.toml`.
    Host,
    /// This mod's settings.
    Mod,
}

/// Of each choice: the text shown, its value, and the word written to the file.
type Choices = &'static [(&'static str, f32, &'static str)];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// A number from `min` to `max` in steps of `step`, shown with `dec` decimals and `unit`.
    Num {
        min: f32,
        max: f32,
        step: f32,
        dec: u8,
        unit: &'static str,
    },
    Bool,
    /// One of these.
    Choice(Choices),
    /// Opens page n.
    Page(u8),
    /// Runs something.
    Act(Act),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// VR on / off (as Numpad0).
    Vr,
    /// Measure height and arms (as Ctrl+Shift+Num5) and keep the result.
    Calibrate,
    /// Where the head looks becomes "ahead" (as Numpad5).
    Recenter,
    /// The weapon in the hand back as the game holds it (adjust.rs).
    Unadjust,
    /// The size of the view that suits a Steam Frame ([`FRAME_VIEW`]).
    FrameView,
    /// Closes the game, through the host (`vivr_host_exit`), at the second press.
    Exit,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    label: &'static str,
    key: &'static str,
    /// Other names the file may use for the same setting.
    aliases: &'static [&'static str],
    src: Src,
    kind: Kind,
    /// The value when the file says nothing.
    def: f32,
    desc: &'static str,
}

const fn num(
    label: &'static str,
    key: &'static str,
    src: Src,
    (min, max, step, dec): (f32, f32, f32, u8),
    unit: &'static str,
    def: f32,
    desc: &'static str,
) -> Item {
    Item {
        label,
        key,
        aliases: &[],
        src,
        kind: Kind::Num {
            min,
            max,
            step,
            dec,
            unit,
        },
        def,
        desc,
    }
}

const fn flag(
    label: &'static str,
    key: &'static str,
    src: Src,
    def: bool,
    desc: &'static str,
) -> Item {
    Item {
        label,
        key,
        aliases: &[],
        src,
        kind: Kind::Bool,
        def: if def { 1.0 } else { 0.0 },
        desc,
    }
}

const fn pick(
    label: &'static str,
    key: &'static str,
    src: Src,
    of: Choices,
    def: f32,
    desc: &'static str,
) -> Item {
    Item {
        label,
        key,
        aliases: &[],
        src,
        kind: Kind::Choice(of),
        def,
        desc,
    }
}

const fn page(label: &'static str, n: u8, desc: &'static str) -> Item {
    Item {
        label,
        key: "",
        aliases: &[],
        src: Src::Mod,
        kind: Kind::Page(n),
        def: 0.0,
        desc,
    }
}

const fn act(label: &'static str, a: Act, desc: &'static str) -> Item {
    Item {
        label,
        key: "",
        aliases: &[],
        src: Src::Mod,
        kind: Kind::Act(a),
        def: 0.0,
        desc,
    }
}

/// A page of the menu: its title, and its rows as they are shown.
struct Page {
    title: &'static str,
    rows: &'static [Item],
}

// The pages by their place in [`PAGES`].
const PICTURE: u8 = 1;
const FOOT: u8 = 2;
const FOOT_THIRD: u8 = 3;
const VEHICLES: u8 = 4;
const VEH_OUTSIDE: u8 = 5;
const VEH_BODY: u8 = 6;
const SETTINGS: u8 = 7;
const SCREENS: u8 = 8;
const HUD_PANEL: u8 = 9;
const RADAR: u8 = 10;
const BODY: u8 = 11;
const WEAPONS: u8 = 12;
/// The page of the weapon in the hand.
const ADJUST: u8 = 13;
const RELOADING: u8 = 14;
const AIMING: u8 = 15;
const HANDS_PAGE: u8 = 16;
const CONTROLLERS: u8 = 17;
const ADVANCED: u8 = 18;
const VIEW_SIZE: u8 = 19;
const SAME_LIGHT: u8 = 20;
const TRIALS: u8 = 21;

/// What is changed in play is on the first page or one page from it; what is set once is under
/// "Settings". A page has at most the rows seen at once at the "Large" size (6), so that it does
/// not scroll there; only the first page and the weapon's are longer. A setting nobody changes
/// while playing has no row: it is in the settings files (and most are in the launcher).
static PAGES: &[Page] = &[
    Page {
        title: "VR",
        rows: MAIN_ROWS,
    },
    Page {
        title: "Picture",
        rows: PICTURE_ROWS,
    },
    Page {
        title: "On foot",
        rows: FOOT_ROWS,
    },
    Page {
        title: "Third person view",
        rows: FOOT_THIRD_ROWS,
    },
    Page {
        title: "Vehicles",
        rows: VEHICLES_ROWS,
    },
    Page {
        title: "Outside views",
        rows: VEH_OUTSIDE_ROWS,
    },
    Page {
        title: "Body and steering",
        rows: VEH_BODY_ROWS,
    },
    Page {
        title: "Settings",
        rows: SETTINGS_ROWS,
    },
    Page {
        title: "HUD and screens",
        rows: SCREENS_ROWS,
    },
    Page {
        title: "HUD panel",
        rows: HUD_PANEL_ROWS,
    },
    Page {
        title: "Radar",
        rows: RADAR_ROWS,
    },
    Page {
        title: "Body",
        rows: BODY_ROWS,
    },
    Page {
        title: "Weapons",
        rows: WEAPONS_ROWS,
    },
    Page {
        title: "Weapon in hand",
        rows: ADJUST_ROWS,
    },
    Page {
        title: "Reloading",
        rows: RELOADING_ROWS,
    },
    Page {
        title: "Aiming",
        rows: AIMING_ROWS,
    },
    Page {
        title: "Hands",
        rows: HANDS_ROWS,
    },
    Page {
        title: "Controllers",
        rows: CONTROLLERS_ROWS,
    },
    Page {
        title: "Advanced",
        rows: ADVANCED_ROWS,
    },
    Page {
        title: "Size of the view",
        rows: VIEW_SIZE_ROWS,
    },
    Page {
        title: "Light and traffic",
        rows: SAME_LIGHT_ROWS,
    },
    Page {
        title: "Being tested",
        rows: TRIALS_ROWS,
    },
];

const H: Src = Src::Host;
const M: Src = Src::Mod;

/// First or third person, as third.rs reads it.
const VIEWS: Choices = &[
    ("First person", 0.0, "first"),
    ("Third person", 1.0, "third"),
];

/// It has no row to close the menu: B does that here (and what opened it does anywhere). The two
/// rows that do something at once and could be hit by mistake are kept apart: Recenter is not the
/// row the menu opens on, and Exit game is the last one and asks twice ([`exits`]).
static MAIN_ROWS: &[Item] = &[
    act("VR on", Act::Vr, "Turns VR on or off."),
    act("Recenter", Act::Recenter,
        "Sit or stand as you play, look straight ahead and press A: that way is now ahead."),
    pick("Controls", "control_mode", M, &[("Motion", 0.0, "motion"), ("Gamepad", 1.0, "gamepad")], 0.0,
        "Motion: your hands play. Gamepad: the game's own buttons, on these controllers or a gamepad, and no hand gestures."),
    page("Picture", PICTURE, "3D depth, the sharp part, and how wide and high the game draws."),
    page("On foot", FOOT, "First or third person, turning and walking."),
    page("Vehicles", VEHICLES, "First or third person, your seat, a steadier ride, steering by hand."),
    page("Settings", SETTINGS, "HUD, body, weapons, hands and controllers: what you set once."),
    act("Exit game", Act::Exit, "Closes the game as it is, so save first. Press A, and a moment later A again."),
];

static PICTURE_ROWS: &[Item] = &[
    flag("3D depth", "stereo", H, false, "Each eye sees its own picture. Off: the same flat picture in both."),
    num("Depth strength", "stereo_strength", H, (0.0, 3.0, 0.1, 1), "", 1.0,
        "How deep the 3D looks. 0 is flat, 1 is as in real life."),
    flag("More depth far away", "stereo_far_depth", H, false,
        "More depth on people and streets, about the same on your hands. Does nothing at strength 0."),
    // (In the file 0 to 8: another number is shown as the nearer of the two and stays until this is changed.)
    pick("Calm edges", "stereo_smooth", H, &[("Off", 0.0, "0"), ("On", 3.0, "3")], 0.0,
        "Less flicker round poles and people. The background right beside them is stretched a little. Does nothing at strength 0."),
    page("Size of the view", VIEW_SIZE, "How wide and high the game draws. Less is sharper."),
    // (In the file the box's width, 0.3 to 0.7: another one reads as On and stays until this is changed.)
    pick("Sharp middle", "dlss_center", H, &[("Off", 0.0, "0"), ("On", 0.5, "0.5")], 0.0,
        "Full detail only in one part of the picture, and less at the edges: less work for the graphics card."),
    pick("Sharp part follows", "dlss_center_follow", H,
        &[("Picture's middle", 0.0, "off"), ("Straight ahead", 1.0, "ahead"), ("Where I look", 2.0, "eyes")], 0.0,
        "Where the sharp part of the picture sits. Where I look needs eye tracking shared in SteamVR (Steam Link settings)."),
];

static VIEW_SIZE_ROWS: &[Item] = &[
    num("Width of the view", "square_margin", H, (0.50, 1.50, 0.02, 2), "x", 1.2,
        "How wide the game draws: 1.00 is what your eyes see. Lower is sharper, but under 1.00 the sides are black."),
    // (Three decimals: a value set by hand, such as 0.933, is shown as it is.)
    num("Height of the view", "fov_margin", H, (0.80, 1.50, 0.005, 3), "x", 1.10,
        "How high the game draws: 1.00 is what your eyes see. Lower is sharper, but black shows above and below."),
    num("Top of the view", "view_top", H, (0.40, 1.00, 0.05, 2), "x", 1.0,
        "How much of the view above the middle is drawn. Lower cuts only the top and makes the rest sharper."),
    act("Steam Frame defaults", Act::FrameView,
        "Sets the three sizes to what was found best in a Steam Frame: sharp, with no black in sight."),
];

/// The size of the view found in a Steam Frame, step by step, by what its player could see of it.
const FRAME_VIEW: [(&str, f32); 3] = [
    ("square_margin", 0.76),
    ("fov_margin", 0.933),
    ("view_top", 0.65),
];

static FOOT_ROWS: &[Item] = &[
    pick("Camera on foot", "camera", M, VIEWS, 0.0,
        "Third person: you see your character from behind and play with the buttons."),
    page("Third person view", FOOT_THIRD, "On foot: where behind your character the view is."),
    pick("Turn", "snap_turn", M,
        &[("Smooth", 0.0, "0"), ("15°", 15.0, "15"), ("30°", 30.0, "30"), ("45°", 45.0, "45"), ("60°", 60.0, "60"), ("90°", 90.0, "90")],
        0.0,
        "How the right stick turns you. Turning in steps can help against motion sickness."),
    flag("Look back", "look_back", M, true,
        "Right stick pulled back: on foot you turn round; in a vehicle you see behind while you hold it."),
    pick("Body follows view", "body_with_view", M,
        &[("Off", 2.0, "false"), ("On", 1.0, "true"), ("Gamepad only", 0.0, "auto")], 0.0,
        "You walk where you look at once, also with empty hands. Gamepad only: on when Controls is Gamepad."),
    flag("Look while running", "pad_look", M, false,
        "Controls on Gamepad: look around and keep running the same way. Off: you run where you look."),
];

/// On foot, from behind (third.rs): where.
static FOOT_THIRD_ROWS: &[Item] = &[
    num(
        "Distance",
        "third_distance",
        M,
        (crate::third::DISTANCE.0, crate::third::DISTANCE.1, 0.1, 1),
        "m",
        crate::third::DISTANCE.2,
        "How far behind your character the view is.",
    ),
    num(
        "Height",
        "third_height",
        M,
        (crate::third::HEIGHT.0, crate::third::HEIGHT.1, 0.05, 2),
        "m",
        crate::third::HEIGHT.2,
        "How far above your character's eyes the view is. Negative is below.",
    ),
    num(
        "To the side",
        "third_side",
        M,
        (crate::third::SIDE.0, crate::third::SIDE.1, 0.05, 2),
        "m",
        crate::third::SIDE.2,
        "How far to the right of your character the view is. Negative is to the left.",
    ),
];

static VEHICLES_ROWS: &[Item] = &[
    pick("Camera in vehicles", "veh_camera", M, VIEWS, 0.0,
        "Third person: you see the vehicle from behind and your hands do nothing."),
    num("Seat height", "veh_eye_up", M, (-0.30, 0.20, 0.01, 2), "m", 0.02,
        "How high your eyes sit. Lower it if you look out at the top of the windscreen, then Recenter."),
    num("Seat forward", "veh_eye_forward", M, (-0.10, 0.30, 0.01, 2), "m", 0.10,
        "How far forward your eyes sit."),
    pick("Steady ride", "veh_ride", M,
        &[("Off", 0.0, "off"), ("Low", 1.0, "low"), ("Medium", 2.0, "medium"), ("High", 3.0, "high")], 2.0,
        "Keeps the shaking of a bumpy road out of your view. Hills and kerbs are still felt."),
    page("Outside views", VEH_OUTSIDE, "How far behind third person is, getting in and out, the game's crash shot, the parachute."),
    page("Body and steering", VEH_BODY, "Your torso out of the view, steering by hand, the horn, leaning on a bike."),
];

/// The vehicle seen from outside: from behind (third.rs), and the game's shot of a crash (slowmo.rs).
static VEH_OUTSIDE_ROWS: &[Item] = &[
    num("Distance", "third_veh_distance", M,
        (crate::third::VEH_DISTANCE.0, crate::third::VEH_DISTANCE.1, 0.25, 2), "m", crate::third::VEH_DISTANCE.2,
        "Third person: how far behind the vehicle the view is."),
    num("Height", "third_veh_height", M,
        (crate::third::VEH_HEIGHT.0, crate::third::VEH_HEIGHT.1, 0.1, 1), "m", crate::third::VEH_HEIGHT.2,
        "Third person: how far above the vehicle's middle the view is."),
    pick("Getting in view", "veh_entry_view", M, VIEWS, 0.0,
        "Third person: you see your character get in, hotwire and get out from behind. Then you are in the seat."),
    flag("Get out facing out", "veh_exit_out", M, false,
        "Getting out of a car stays first person, and your view is turned to face away from the car at once."),
    flag("Crash cinematic", "crash_cinematic", M, true,
        "After a hard crash, the game's slow-motion shot on a flat screen. Off: you stay in first person."),
    flag("Turn with the chute", "chute_turns", M, true,
        "Under a parachute the view turns with it. Off: only your head turns the view."),
];

static VEH_BODY_ROWS: &[Item] = &[
    flag("Hide torso on entry", "veh_entry_hide", M, true,
        "Getting in, your character's torso is hidden until you sit, so it does not block your view."),
    flag("Hide torso on lean", "veh_lean_hide", M, false,
        "When your character leans forward by itself, its torso is hidden meanwhile."),
    flag("Steer by hand", "wheel_hand", H, true,
        "Close the right grip at the steering wheel and turn it with your hand."),
    flag("Both hands on wheel", "wheel_two_hands", H, true,
        "In a car the left grip takes the wheel too. Away from the wheel it still draws your pistol."),
    flag("Horn on the wheel", "wheel_horn", M, false,
        "Driving a car, push an open hand onto the middle of the steering wheel: the horn sounds while it stays. With nitrous, that fires instead."),
    flag("Lean on the bike", "bike_lean", M, true,
        "On a motorbike or bicycle, lean forward or back to move the rider's weight."),
    num("Torso back", "veh_trunk_back", M, (0.0, crate::TRUNK_BACK_MOST_M, 0.01, 2), "m", 0.0,
        "Being tested: seated in a car, your character's chest leans back this far, clothes and all, out of your view. 0 is off."),
];

static SETTINGS_ROWS: &[Item] = &[
    page(
        "HUD and screens",
        SCREENS,
        "The HUD panel, the radar, cutscenes, the flat screen, this menu's size.",
    ),
    page(
        "Body",
        BODY,
        "Measure yourself, play seated, how much of your character you see.",
    ),
    page(
        "Weapons",
        WEAPONS,
        "How each weapon sits in your hand, reloading, aiming, holding.",
    ),
    page(
        "Hands",
        HANDS_PAGE,
        "What your hands do by themselves: take, throw, hit, open, climb, eat.",
    ),
    page(
        "Controllers",
        CONTROLLERS,
        "Vibration, the sticks' dead zone, lights that guide your hands.",
    ),
    page(
        "Advanced",
        ADVANCED,
        "Only if something looks or works wrong.",
    ),
];

static SCREENS_ROWS: &[Item] = &[
    page(
        "HUD panel",
        HUD_PANEL,
        "Where the game's HUD and menus float, how big and how bright.",
    ),
    page(
        "Radar",
        RADAR,
        "On your wrist, or on the dash of a vehicle.",
    ),
    flag(
        "Scenes in 3D",
        "scenes_3d",
        M,
        true,
        "Cutscenes are around you and you look about with your head. Off: on the flat screen.",
    ),
    num(
        "Screen distance",
        "screen_distance",
        H,
        (0.5, 10.0, 0.1, 1),
        "m",
        2.2,
        "How far away the flat screen is.",
    ),
    num(
        "Screen width",
        "screen_width",
        H,
        (0.5, 20.0, 0.1, 1),
        "m",
        3.2,
        "How wide the flat screen is.",
    ),
    pick(
        "Menu size",
        "menu_size",
        M,
        &[
            ("Normal", 1.0, "1"),
            ("Large", 1.5, "1.5"),
            ("Double", 1.9, "2"),
        ],
        1.9,
        "The size of this menu. Bigger shows fewer rows at a time.",
    ),
];

static HUD_PANEL_ROWS: &[Item] = &[
    num(
        "Distance",
        "ui_distance",
        H,
        (0.4, 5.0, 0.05, 2),
        "m",
        1.5,
        "How far away the panel floats.",
    ),
    num(
        "Size",
        "ui_width",
        H,
        (0.2, 6.0, 0.05, 2),
        "m",
        1.4,
        "How wide the panel is.",
    ),
    num(
        "Height",
        "ui_height",
        H,
        (-2.0, 2.0, 0.05, 2),
        "m",
        -0.05,
        "How far above your eyes the panel is. Negative is below.",
    ),
    num(
        "Follow your gaze",
        "ui_follow_deg",
        H,
        (0.0, 90.0, 5.0, 0),
        "°",
        20.0,
        "The panel comes along once you look this far to a side. 0: it is always in front.",
    ),
    num(
        "Brightness",
        "ui_brightness",
        H,
        (0.2, 3.0, 0.05, 2),
        "",
        1.0,
        "How bright the panel is.",
    ),
];

static RADAR_ROWS: &[Item] = &[
    flag(
        "Radar on wrist",
        "ui_wrist",
        H,
        true,
        "Look at the back of your left wrist, like a watch, to see the radar and your ammo.",
    ),
    flag(
        "Radar on the dash",
        "ui_dash",
        H,
        false,
        "In a vehicle the radar sits on the dash like a GPS. The rows below place it.",
    ),
    num(
        "To the right",
        "ui_dash_right",
        H,
        (-1.0, 1.0, 0.02, 2),
        "m",
        0.30,
        "How far to the right of your seat. Negative is to the left.",
    ),
    num(
        "Height",
        "ui_dash_up",
        H,
        (-1.0, 1.0, 0.02, 2),
        "m",
        -0.32,
        "How far above your eyes. Negative is below.",
    ),
    num(
        "Ahead",
        "ui_dash_ahead",
        H,
        (0.2, 2.0, 0.02, 2),
        "m",
        0.62,
        "How far in front of your seat.",
    ),
    num(
        "Size",
        "ui_dash_width",
        H,
        (0.05, 1.0, 0.01, 2),
        "m",
        0.20,
        "How wide the radar on the dash is.",
    ),
];

/// (`calibration_done` looks the two measures up here.)
static BODY_ROWS: &[Item] = &[
    act("Calibrate", Act::Calibrate,
        "Press A, then stand straight with your arms out to the sides for 4 seconds. Sets the two rows below."),
    num("Height", "player_height", M, (1.20, 2.30, 0.01, 2), "m", 0.0, "How tall you are."),
    num("Arm length", "arm_length", M, (0.40, 0.90, 0.01, 2), "m", 0.0, "From your shoulder to your wrist."),
    flag("Play seated", "seated", M, false,
        "Sit up straight, then turn it on: your character stands while you sit."),
    pick("Body shown", "body_shown", M,
        &[("No body", 0.0, "none"), ("Hands only", 1.0, "hands"), ("Arms only", 2.0, "arms"), ("Torso and arms", 3.0, "torso"), ("Full body", 4.0, "full")],
        0.0,
        "How much of your character you see. Clothes are not cut with it."),
    flag(
        "Hands at real size",
        "drawn_size",
        M,
        false,
        "The game draws the characters a little larger or smaller than their skeletons. This puts the hands right on your controllers (2 to 4 cm).",
    ),
];

static WEAPONS_ROWS: &[Item] = &[
    page(
        "Weapon in hand",
        ADJUST,
        "Move and turn the weapon you hold until it sits right. Each one keeps its own.",
    ),
    page(
        "Reloading",
        RELOADING,
        "What you do by hand: magazines, slides, pumps, single rounds.",
    ),
    page(
        "Aiming",
        AIMING,
        "The aim dot, the game's crosshair, the rifle scope.",
    ),
    flag(
        "Two-handed weapons",
        "two_hand",
        M,
        true,
        "Your other hand takes hold of the gun when you bring it close.",
    ),
    pick(
        "Virtual stock",
        "virtual_stock",
        M,
        &[
            ("Off", 0.0, "0"),
            ("Low", 1.0, "1"),
            ("Medium", 2.0, "2"),
            ("High", 3.0, "3"),
        ],
        2.0,
        "How much steadier a long gun is when you hold it with both hands.",
    ),
    num(
        "Weapon kick",
        "gun_kick",
        M,
        (0.0, 2.0, 0.25, 2),
        "",
        1.0,
        "How hard the gun jumps when you fire. 0 is not at all.",
    ),
];

/// The weapon in the hand moved to the player's liking (adjust.rs, `KEYS`): kept per weapon in the
/// mod's store, not among the settings.
static ADJUST_ROWS: &[Item] = &[
    num(
        "Ahead or back",
        "adj_ahead",
        M,
        (-adjust::MOST_CM, adjust::MOST_CM, 0.5, 1),
        "cm",
        0.0,
        "More is ahead. Hold the weapon as if to aim while you change it.",
    ),
    num(
        "Up or down",
        "adj_up",
        M,
        (-adjust::MOST_CM, adjust::MOST_CM, 0.5, 1),
        "cm",
        0.0,
        "More is up.",
    ),
    num(
        "Right or left",
        "adj_right",
        M,
        (-adjust::MOST_CM, adjust::MOST_CM, 0.5, 1),
        "cm",
        0.0,
        "More is to the right.",
    ),
    num(
        "Muzzle up or down",
        "adj_tilt",
        M,
        (-adjust::MOST_DEG, adjust::MOST_DEG, 1.0, 0),
        "°",
        0.0,
        "More is up. The bullets go where the weapon points.",
    ),
    num(
        "Muzzle to a side",
        "adj_turn",
        M,
        (-adjust::MOST_DEG, adjust::MOST_DEG, 1.0, 0),
        "°",
        0.0,
        "More is to the right.",
    ),
    num(
        "Rolled to a side",
        "adj_roll",
        M,
        (-adjust::MOST_DEG, adjust::MOST_DEG, 1.0, 0),
        "°",
        0.0,
        "Leans the top of the weapon. More is to the right.",
    ),
    act(
        "Back to normal",
        Act::Unadjust,
        "Puts this weapon back as the game holds it.",
    ),
];

/// What the hands must do. What is only seen or heard meanwhile (`mag_drops`, `mag_show`,
/// `reload_sounds`) has no row.
static RELOADING_ROWS: &[Item] = &[
    flag("Reload only by hand", "reload_only_hand", M, true,
        "Take a magazine at your belt with the left grip and put it in the gun. Off: the game also reloads for you."),
    flag("Pull the slide", "rack_slide", M, true,
        "A pistol loaded from empty: pull its slide back with your left hand before you fire."),
    flag("Pull the bolt", "pull_bolt", M, true,
        "A rifle or submachine gun loaded from empty: pull its handle back with your left hand before you fire."),
    flag("Pump the shotgun", "pump_shots", M, true,
        "After every shot, pull the pump back and push it forward with your left hand."),
    flag("Rounds one by one", "loose_rounds", M, true,
        "Shotguns and revolvers take one round at a time. Off: all of them at once."),
    flag("Open the barrels", "break_open", M, true,
        "Double-barrel shotguns: pull the barrels down with your left hand to open, lift them to shut."),
];

static AIMING_ROWS: &[Item] = &[
    flag(
        "Aim dot",
        "aim_dot",
        M,
        false,
        "A dot where the bullet from the gun in your hand will hit.",
    ),
    num(
        "Aim dot opacity",
        "aim_dot_alpha",
        M,
        (0.2, 1.0, 0.1, 1),
        "x",
        1.0,
        "How solid the aim dot is. Lower lets you see what is behind it.",
    ),
    num(
        "Aim dot size",
        "aim_dot_scale",
        M,
        (0.4, 3.0, 0.1, 1),
        "x",
        1.0,
        "How big the aim dot is.",
    ),
    flag(
        "Hide the crosshair",
        "ui_hide_reticle",
        H,
        true,
        "Hides the game's own aiming cross: you aim with your hand.",
    ),
    flag(
        "Rifle scope",
        "scope",
        M,
        true,
        "Bring a sniper rifle to your eye to look through its scope.",
    ),
    num(
        "Scope zoom",
        "scope_zoom",
        M,
        (2.0, 10.0, 0.5, 1),
        "x",
        4.0,
        "How much closer the scope brings things.",
    ),
];

static HANDS_ROWS: &[Item] = &[
    flag("Pick things up", "hand_grab", M, true,
        "When the controller buzzes by something small, close the grip to take it. Swing and let go to throw it."),
    flag("Throw by hand", "hand_throw", M, true,
        "Grenades and bottles: hold the trigger, swing your arm and let go."),
    flag("Knives and bats", "blade_swing", M, true,
        "Hold the right trigger and swing your arm to hit. Off: the right trigger attacks."),
    flag("Doors by hand", "hand_doors", M, true,
        "Close a grip on a door and move it, or push it open."),
    flag("Climb by hand", "climb_hands", M, true,
        "On a ladder, close a grip on a rung and pull down. The stick works too."),
    flag("Food from chest", "body_food", M, true,
        "Close the left grip at the left of your chest and go up to your mouth to eat what you carry."),
];

static CONTROLLERS_ROWS: &[Item] = &[
    num(
        "Vibration",
        "vibration",
        H,
        (0.0, 1.0, 0.1, 1),
        "",
        1.0,
        "How strong the controllers vibrate. 0 is not at all.",
    ),
    flag(
        "Vibration by gun",
        "gun_rumble",
        M,
        true,
        "Each kind of gun shakes its own way, only in the hands that hold it.",
    ),
    num(
        "Dead zone",
        "dead_zone",
        H,
        (0.0, 0.5, 0.01, 2),
        "",
        0.12,
        "How far a stick must move to count. Raise it if you walk by yourself.",
    ),
    flag(
        "Guide lights",
        "guides",
        M,
        true,
        "Rings show where your hand goes: magazines, doors and things in reach.",
    ),
];

/// Last resort: for when something looks or works wrong.
static ADVANCED_ROWS: &[Item] = &[
    pick("Show the game", "mode", H, &[("Auto", 0.0, "auto"), ("Screen", 1.0, "pantalla"), ("VR", 2.0, "vr")], 0.0,
        "Auto: around you in play, on the flat screen in menus. Screen: always flat. VR: always around you."),
    Item {
        aliases: &["panel_hud"],
        ..flag("HUD on its own panel", "ui_panel", H, true,
            "Keeps the HUD and menus sharp in front of you. Off: they stay in the game's picture, which is less sharp.")
    },
    num("Picture size", "image_scale", H, (0.50, 2.00, 0.01, 2), "x", 1.0,
        "Change it only if the world moves with you or against you when you turn your head."),
    num("Extra width in turns", "square_turn_ms", H, (0.0, 200.0, 10.0, 0), "ms", 80.0,
        "Raise it if you see black at the edge when you turn your head fast."),
    num("Flat far scenery", "stereo_car_far", H, (0.0, 30.0, 1.0, 0), "m", 0.0,
        "In a vehicle, past this distance there is no 3D depth. Try 6 if rain on the glass looks torn. 0 is off."),
    flag("Weapon wheel in 3D", "wheel_3d", M, true,
        "The weapon wheel opens over the VR view. Off: on the flat screen."),
    page("Being tested", TRIALS,
        "New settings to try, and the same light and weather at every launch to compare them."),
];

static TRIALS_ROWS: &[Item] = &[
    flag("Free hands in a car", "arms_in_vehicle", M, false,
        "Driving, a hand you take off the wheel follows its controller. By the wheel it holds it. Off: both stay on the wheel unless a gun is out."),
    flag("Game arms getting in", "veh_entry_arms", M, true,
        "Getting into a vehicle the arms are your character's own, for the door and the engine, until it sits and drives."),
    // (In the file 0 to 0.95: another number is shown as the nearer of the two.)
    pick("Steady edges", "stereo_steady", H, &[("Off", 0.0, "0"), ("On", 0.85, "0.85")], 0.0,
        "Less shimmer, like hot air, beside poles and people. Needs Calm edges on. Does nothing at depth strength 0."),
    pick("In-between pictures", "move_between", H,
        &[("Off", 0.0, "false"), ("World", 1.0, "true"), ("All", 2.0, "all")], 0.0,
        "Moves the game's last picture on until the next one comes: smoother cars and streets. World: not your arms and the cabin. Needs 3D depth."),
    pick("Straight background", "stereo_whole", H, &[("Off", 0.0, "0"), ("On", 1.0, "1")], 0.0,
        "What is behind a near thing is no longer stretched beside its edge. Edges shimmer a little more. In place of Calm and Steady edges."),
    page("Light and traffic", SAME_LIGHT,
        "The same time of day, weather and traffic every time, to compare settings."),
];

// (samelight.rs. The numbers: the minute of the day + 1, and the weather's kind. A time or a
// weather of the file that is not one of these is shown as the nearest and stays until changed.)
static SAME_LIGHT_ROWS: &[Item] = &[
    pick("Time of day", "test_time", M,
        &[("Runs", 0.0, "off"), ("Morning", 541.0, "09:00"), ("Noon", 721.0, "12:00"),
            ("Evening", 1111.0, "18:30"), ("Night", 1381.0, "23:00")], 0.0,
        "Stops the clock at 09:00, 12:00, 18:30 or 23:00, at every launch too. Runs: it goes on by itself. Turn off for missions."),
    pick("Weather", "test_weather", M,
        &[("Changes", 0.0, "off"), ("Clear", 1.0, "Clear"), ("Overcast", 2.0, "Overcast"), ("Rain", 3.0, "Rain")], 0.0,
        "Holds one weather, at every launch too. Changes: it goes on by itself. Turn off for missions."),
    // (traffic.rs. A part of the file that is not one of these is shown as the nearest.)
    pick("Traffic", "traffic", M,
        &[("100 %", 1.0, "1.0"), ("75 %", 0.75, "0.75"), ("50 %", 0.5, "0.5"), ("25 %", 0.25, "0.25")], 1.0,
        "Fewer moving and parked vehicles, to compare speed. Never more than the launch gave. Those there stay until out of sight. 100 % in missions."),
];

fn page_items(n: u8) -> &'static [Item] {
    PAGES.get(n as usize).unwrap_or(&PAGES[0]).rows
}

fn page_title(n: u8) -> &'static str {
    PAGES.get(n as usize).unwrap_or(&PAGES[0]).title
}

/// "Exit game" closes the game at the second press, and only if it comes at least this long after
/// the first: pressing twice at once by mistake does not.
const EXIT_WAIT_US: u64 = 600_000;

/// Whether a press of "Exit game" at `now` closes the game, with the first one at `armed`.
fn exits(armed: Option<u64>, now: u64) -> bool {
    armed.is_some_and(|at| now.saturating_sub(at) >= EXIT_WAIT_US)
}

// --- Pure helpers (tested) -------------------------------------------------------------------------

/// The value `v` moved `dir` steps (-1 or 1) and kept in range; for a choice, the next one.
fn stepped(kind: Kind, v: f32, dir: i32) -> f32 {
    match kind {
        Kind::Num { min, max, step, .. } => {
            if v < min - 1e-4 {
                // Not set yet (an uncalibrated height): start from the middle.
                return min + libm::roundf((max - min) / 2.0 / step) * step;
            }
            let n = libm::roundf((v - min) / step) + dir as f32;
            (min + n * step).clamp(min, max)
        }
        Kind::Bool => {
            if dir > 0 {
                1.0
            } else {
                0.0
            }
        }
        Kind::Choice(list) => {
            let i = choice_index(list, v) as i32 + dir;
            list[i.clamp(0, list.len() as i32 - 1) as usize].1
        }
        Kind::Page(_) | Kind::Act(_) => v,
    }
}

fn choice_index(list: &[(&str, f32, &str)], v: f32) -> usize {
    let mut best = 0;
    for (i, c) in list.iter().enumerate() {
        if (c.1 - v).abs() < (list[best].1 - v).abs() {
            best = i;
        }
    }
    best
}

/// A number as written: `dec` decimals, with a decimal comma when `comma` (shown on screen).
fn fmt_num(v: f32, dec: u8, comma: bool) -> String {
    let s = alloc::format!("{:.*}", dec as usize, v);
    let s = if s == "-0" || s.starts_with("-0") && s.trim_start_matches(['-', '0', '.']).is_empty()
    {
        alloc::format!("{:.*}", dec as usize, 0.0f32)
    } else {
        s
    };
    if comma {
        s.replace('.', ",")
    } else {
        s
    }
}

/// What the row shows on its right.
fn shown(item: &Item, v: f32) -> String {
    match item.kind {
        Kind::Num { min, .. } if v < min - 1e-4 => String::from("not calibrated ›"),
        Kind::Num {
            dec,
            unit,
            min,
            max,
            ..
        } => {
            let left = if v > min + 1e-4 { "‹ " } else { "  " };
            let right = if v < max - 1e-4 { " ›" } else { "  " };
            let sep = if unit.is_empty() || unit == "°" || unit == "x" {
                ""
            } else {
                " "
            };
            alloc::format!("{left}{}{sep}{unit}{right}", fmt_num(v, dec, false))
        }
        Kind::Choice(list) => {
            let i = choice_index(list, v);
            let left = if i > 0 { "‹ " } else { "  " };
            let right = if i + 1 < list.len() { " ›" } else { "  " };
            alloc::format!("{left}{}{right}", list[i].0)
        }
        _ => String::new(),
    }
}

/// The value as the file takes it.
fn file_word(item: &Item, v: f32) -> String {
    match item.kind {
        Kind::Num { dec, .. } => fmt_num(v, dec, false),
        Kind::Bool => String::from(if v > 0.5 { "true" } else { "false" }),
        Kind::Choice(list) => String::from(list[choice_index(list, v)].2),
        _ => String::new(),
    }
}

/// The text of a `key = value` line without its comment and quotes, if `line` sets `key`.
fn line_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let body = line.split('#').next().unwrap_or("").trim();
    let (k, v) = body.split_once('=')?;
    (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim().trim_matches('"').trim())
}

/// The last value `text` gives `key` (or one of its aliases), as the host reads it.
fn find_value<'a>(text: &'a str, keys: &[&str]) -> Option<&'a str> {
    let mut found = None;
    for line in text.lines() {
        if let Some(v) = keys.iter().find_map(|k| line_value(line, k)) {
            found = Some(v);
        }
    }
    found
}

/// Reads a value word the way the host does.
fn parse_word(item: &Item, w: &str) -> Option<f32> {
    let low = w.to_ascii_lowercase();
    match item.kind {
        Kind::Bool => match low.as_str() {
            "true" | "1" | "si" | "sí" | "yes" | "on" => Some(1.0),
            "false" | "0" | "no" | "off" => Some(0.0),
            _ => None,
        },
        Kind::Choice(list) => list
            .iter()
            .find(|c| c.2.eq_ignore_ascii_case(&low) || c.0.eq_ignore_ascii_case(&low))
            .map(|c| c.1)
            .or_else(|| low.replace(',', ".").parse::<f32>().ok()),
        Kind::Num { min, max, .. } => {
            // vibration also takes on/off.
            match low.as_str() {
                "true" | "on" | "si" | "sí" | "yes" => Some(max),
                "false" | "off" | "no" => Some(min),
                _ => low
                    .replace(',', ".")
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(|v| v.clamp(min, max)),
            }
        }
        _ => None,
    }
}

/// `text` with every line that sets `keys[0]` (or an alias) set to `word`, comments kept; the line
/// is added at the end when there is none.
fn with_value(text: &str, keys: &[&str], word: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut done = false;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']);
        let ending = &line[bare.len()..];
        if keys.iter().any(|k| line_value(bare, k).is_some()) {
            let comment = bare.find('#').map(|i| &bare[i..]).unwrap_or("");
            let indent = &bare[..bare.len() - bare.trim_start().len()];
            out.push_str(indent);
            out.push_str(keys[0]);
            out.push_str(" = ");
            out.push_str(word);
            if !comment.is_empty() {
                out.push_str("  ");
                out.push_str(comment);
            }
            out.push_str(ending);
            done = true;
        } else {
            out.push_str(line);
        }
    }
    if !done {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(if out.contains("\r\n") { "\r\n" } else { "\n" });
        }
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        out.push_str(keys[0]);
        out.push_str(" = ");
        out.push_str(word);
        out.push_str("  # VR menu");
        out.push_str(nl);
    }
    out
}

fn keys_of(item: &Item) -> Vec<&'static str> {
    let mut k = alloc::vec![item.key];
    k.extend_from_slice(item.aliases);
    k
}

/// The rows as the movie takes them: `kind \t label \t detail`, one per line.
fn encode_row(out: &mut String, kind: &str, label: &str, detail: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(kind);
    out.push('\t');
    out.push_str(label);
    out.push('\t');
    out.push_str(detail);
}

// --- Input (every hook call, any thread) -----------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nav {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    /// Open or close (the controllers' combination).
    Toggle,
}

/// What is held right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    select: bool,
    back: bool,
    /// Both thumbsticks pressed in.
    combo: bool,
}

const REPEAT_FIRST_US: u64 = 400_000;
const REPEAT_EVERY_US: u64 = 110_000;
const COMBO_US: u64 = 500_000;
const QUEUE_MAX: usize = 16;

/// Presses and auto-repeat, turned into [`Nav`]s.
struct Input {
    last: Held,
    /// When the direction held now was first pressed, and when it last fired.
    dir_since: u64,
    dir_fired: u64,
    combo_since: Option<u64>,
    combo_fired: bool,
    queue: Vec<Nav>,
}

impl Input {
    const fn new() -> Self {
        Self {
            last: Held {
                up: false,
                down: false,
                left: false,
                right: false,
                select: false,
                back: false,
                combo: false,
            },
            dir_since: 0,
            dir_fired: 0,
            combo_since: None,
            combo_fired: false,
            queue: Vec::new(),
        }
    }

    fn push(&mut self, n: Nav) {
        if self.queue.len() < QUEUE_MAX {
            self.queue.push(n);
        }
    }

    /// One look at what is held, at `now` (us). `open`: the menu takes the other inputs.
    fn feed(&mut self, h: Held, now: u64, open: bool) {
        // The combination opens and closes, once per hold.
        if h.combo {
            let since = *self.combo_since.get_or_insert(now);
            if !self.combo_fired && now.saturating_sub(since) >= COMBO_US {
                self.combo_fired = true;
                self.push(Nav::Toggle);
            }
        } else {
            self.combo_since = None;
            self.combo_fired = false;
        }
        if !open || h.combo {
            self.last = h;
            return;
        }
        let dir = |x: &Held| {
            if x.up {
                Some(Nav::Up)
            } else if x.down {
                Some(Nav::Down)
            } else if x.left {
                Some(Nav::Left)
            } else if x.right {
                Some(Nav::Right)
            } else {
                None
            }
        };
        match (dir(&h), dir(&self.last)) {
            (Some(d), prev) if prev != Some(d) => {
                self.push(d);
                self.dir_since = now;
                self.dir_fired = now;
            }
            (Some(d), _) => {
                if now.saturating_sub(self.dir_since) >= REPEAT_FIRST_US
                    && now.saturating_sub(self.dir_fired) >= REPEAT_EVERY_US
                {
                    self.push(d);
                    self.dir_fired = now;
                }
            }
            (None, _) => {}
        }
        if h.select && !self.last.select {
            self.push(Nav::Select);
        }
        if h.back && !self.last.back {
            self.push(Nav::Back);
        }
        self.last = h;
    }
}

static INPUT: Locked<Input> = Locked::new(Input::new());
/// The menu is on screen (set by the timer).
static OPEN: AtomicBool = AtomicBool::new(false);

// The controllers' block (VRH1, read only) and the game block (VRG1, offset 60 written).
const HANDS_NAME: &str = "Local\\ViperVrHands";
const HANDS_MAGIC: u32 = 0x3148_5256;
const GAME_NAME: &str = "Local\\ViperVrGame";
const GAME_MAGIC: u32 = 0x3147_5256;
/// VRH1 flags: the buttons at hand+36 (bit 17), the left stick at 120 (bit 18).
const HANDS_BUTTONS: u32 = 1 << 17;
const HANDS_LEFT_STICK: u32 = 1 << 18;
const BTN_FACE_LOW: u32 = 1; // A / X
const BTN_FACE_HIGH: u32 = 1 << 1; // B / Y
const BTN_STICK: u32 = 1 << 2;
/// The left hand's word: the direction pad of a controller that has one (Steam Frame; a host
/// that says it).
const BTN_DPAD_UP: u32 = 1 << 4;
const BTN_DPAD_DOWN: u32 = 1 << 5;
const BTN_DPAD_LEFT: u32 = 1 << 6;
const BTN_DPAD_RIGHT: u32 = 1 << 7;
/// VRG1 offset 60: counts up on every hook call while the menu is open (the host rests the pad).
const GAME_MENU_BEAT: usize = 60;
const STICK_ON: f32 = 0.6;
/// VRH1 flags, bits 22 to 28 (a host that tells them; 0 from an older one): what a real pad does
/// in this menu: left stick or direction pad up, down, left, right; A; B; both sticks pressed.
const PAD_UP: u32 = 1 << 22;
const PAD_DOWN: u32 = 1 << 23;
const PAD_LEFT: u32 = 1 << 24;
const PAD_RIGHT: u32 = 1 << 25;
const PAD_SELECT: u32 = 1 << 26;
const PAD_BACK: u32 = 1 << 27;
const PAD_BOTH: u32 = 1 << 28;
const PAD_ALL: u32 = 0x7F << 22;
/// The pad's bits count while the block goes on changing (the host writes it on every headset
/// frame while anything is held): a host that stopped must not leave a button held.
const PAD_STALE_US: u64 = 500_000;

static HANDS: AtomicUsize = AtomicUsize::new(0);
static GAME_BLOCK: AtomicUsize = AtomicUsize::new(0);
static NEXT_OPEN_US: AtomicU32 = AtomicU32::new(0);
static BEAT: AtomicU32 = AtomicU32::new(0);
/// The hands block's sequence number as last seen, and when it last changed (ms, never 0 once
/// seen; a u32 of ms wraps after 49 days, as the retry clock above).
static PAD_SEQ: AtomicU32 = AtomicU32::new(0);
static PAD_SEQ_MS: AtomicU32 = AtomicU32::new(0);

type OpenFileMappingW = unsafe extern "system" fn(u32, i32, *const u16) -> *mut c_void;
type MapViewOfFile = unsafe extern "system" fn(*mut c_void, u32, u32, u32, usize) -> *mut c_void;

/// Asks the host to close the game (its export `vivr_host_exit`, host 0.5.116): it closes the
/// game's window as its X would, and ends the program if that is not taken. `false`: no such host.
fn ask_host_exit() -> bool {
    // SAFETY: looks an export up in a loaded DLL; the host's takes nothing and returns at once.
    unsafe {
        match viper::host::resolve_proc("vivr_host.dll", "vivr_host_exit") {
            Some(p) => {
                let f: unsafe extern "system" fn() -> u32 = core::mem::transmute(p);
                f() != 0
            }
            None => false,
        }
    }
}

fn kernel(name: &str) -> Option<*const c_void> {
    unsafe {
        viper::host::resolve_proc("kernelbase.dll", name)
            .or_else(|| viper::host::resolve_proc("kernel32.dll", name))
    }
}

fn wide(s: &str) -> Vec<u16> {
    let mut w: Vec<u16> = s.encode_utf16().collect();
    w.push(0);
    w
}

fn map_block(name: &str, size: usize, write: bool) -> usize {
    let (Some(open), Some(map)) = (kernel("OpenFileMappingW"), kernel("MapViewOfFile")) else {
        return 0;
    };
    let open: OpenFileMappingW = unsafe { core::mem::transmute(open) };
    let map: MapViewOfFile = unsafe { core::mem::transmute(map) };
    let access = if write { 0x0004 | 0x0002 } else { 0x0004 };
    let n = wide(name);
    let h = unsafe { open(access, 0, n.as_ptr()) };
    if h.is_null() {
        return 0;
    }
    let v = unsafe { map(h, access, 0, 0, size) };
    v as usize
}

fn open_blocks(now_us: u64) {
    if HANDS.load(Ordering::Relaxed) != 0 && GAME_BLOCK.load(Ordering::Relaxed) != 0 {
        return;
    }
    // Retry once a second (u32 of ms wraps after 49 days: fine for a retry clock).
    let now_ms = (now_us / 1000) as u32;
    let next = NEXT_OPEN_US.load(Ordering::Relaxed);
    if next != 0 && now_ms.wrapping_sub(next) > u32::MAX / 2 {
        return;
    }
    NEXT_OPEN_US.store(now_ms.wrapping_add(1000) | 1, Ordering::Relaxed);
    if HANDS.load(Ordering::Relaxed) == 0 {
        HANDS.store(map_block(HANDS_NAME, 128, false), Ordering::Relaxed);
    }
    if GAME_BLOCK.load(Ordering::Relaxed) == 0 {
        GAME_BLOCK.store(map_block(GAME_NAME, 64, true), Ordering::Relaxed);
    }
}

fn rd32(base: usize, off: usize) -> u32 {
    unsafe { core::ptr::read_volatile((base + off) as *const u32) }
}

/// The controllers' buttons (left, right) and left stick, if the host publishes them.
fn controllers() -> Option<([u32; 2], [f32; 2])> {
    let base = HANDS.load(Ordering::Relaxed);
    if base == 0 || rd32(base, 0) != HANDS_MAGIC {
        return None;
    }
    for _ in 0..4 {
        let s1 = rd32(base, 8);
        if s1 & 1 == 1 {
            continue;
        }
        core::sync::atomic::fence(Ordering::Acquire);
        let flags = rd32(base, 12);
        let b = [rd32(base, 32 + 36), rd32(base, 72 + 36)];
        let stick = [
            f32::from_bits(rd32(base, 120)),
            f32::from_bits(rd32(base, 124)),
        ];
        core::sync::atomic::fence(Ordering::Acquire);
        if rd32(base, 8) != s1 {
            continue;
        }
        if flags & HANDS_BUTTONS == 0 {
            return None;
        }
        let stick = if flags & HANDS_LEFT_STICK != 0 && stick.iter().all(|v| v.is_finite()) {
            stick
        } else {
            [0.0, 0.0]
        };
        return Some((b, stick));
    }
    None
}

/// What a real pad does in the menu (`PAD_*` bits), if the host tells it and is still writing.
fn real_pad(now_us: u64) -> u32 {
    let base = HANDS.load(Ordering::Relaxed);
    if base == 0 || rd32(base, 0) != HANDS_MAGIC {
        return 0;
    }
    for _ in 0..4 {
        let s1 = rd32(base, 8);
        if s1 & 1 == 1 {
            continue;
        }
        core::sync::atomic::fence(Ordering::Acquire);
        let flags = rd32(base, 12);
        core::sync::atomic::fence(Ordering::Acquire);
        if rd32(base, 8) != s1 {
            continue;
        }
        let now_ms = ((now_us / 1000) as u32) | 1;
        if PAD_SEQ.swap(s1, Ordering::Relaxed) != s1 {
            // (The first look proves nothing: what is there may be long stale.)
            let first = PAD_SEQ_MS.swap(now_ms, Ordering::Relaxed) == 0;
            return if first { 0 } else { flags & PAD_ALL };
        }
        let at = PAD_SEQ_MS.load(Ordering::Relaxed);
        let fresh = at != 0 && u64::from(now_ms.wrapping_sub(at)) * 1000 < PAD_STALE_US;
        return if fresh { flags & PAD_ALL } else { 0 };
    }
    0
}

const VK_BACK: i32 = 0x08;
const VK_RETURN: i32 = 0x0D;
const VK_LEFT: i32 = 0x25;
const VK_UP: i32 = 0x26;
const VK_RIGHT: i32 = 0x27;
const VK_DOWN: i32 = 0x28;

/// The VR menu is open (0.9.87: the on-foot flag for the host is off meanwhile).
pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Every hook call (any thread): reads the keyboard and the controllers and queues what the menu
/// is to do; while the menu is open, tells the host to keep the pad from the game.
pub(crate) fn on_hook_call(now_us: u64) {
    open_blocks(now_us);
    let open = OPEN.load(Ordering::Relaxed);
    let mut h = Held::default();
    if let Some((b, stick)) = controllers() {
        h.combo = b[0] & BTN_STICK != 0
            && b[1] & BTN_STICK != 0
            && (open || OWN_MENU.load(Ordering::Relaxed));
        if open {
            h.select = b[1] & BTN_FACE_LOW != 0;
            h.back = b[1] & BTN_FACE_HIGH != 0;
            h.up = stick[1] > STICK_ON || b[0] & BTN_DPAD_UP != 0;
            h.down = stick[1] < -STICK_ON || b[0] & BTN_DPAD_DOWN != 0;
            h.left = stick[0] < -STICK_ON || b[0] & BTN_DPAD_LEFT != 0;
            h.right = stick[0] > STICK_ON || b[0] & BTN_DPAD_RIGHT != 0;
        }
    }
    // A real pad (told by the host apart from the controllers, and also without them).
    let p = real_pad(now_us);
    if p != 0 {
        h.combo |= p & PAD_BOTH != 0 && (open || OWN_MENU.load(Ordering::Relaxed));
        if open {
            h.select |= p & PAD_SELECT != 0;
            h.back |= p & PAD_BACK != 0;
            h.up |= p & PAD_UP != 0;
            h.down |= p & PAD_DOWN != 0;
            h.left |= p & PAD_LEFT != 0;
            h.right |= p & PAD_RIGHT != 0;
        }
    }
    if open && viper_rt::win32::focused_window().is_some() {
        let k = viper_rt::win32::async_key_down;
        h.up |= k(VK_UP);
        h.down |= k(VK_DOWN);
        h.left |= k(VK_LEFT);
        h.right |= k(VK_RIGHT);
        h.select |= k(VK_RETURN);
        h.back |= k(VK_BACK);
    }
    let thread = viper_rt::sys::thread_id();
    let _ = INPUT.try_with(thread, |i| i.feed(h, now_us, open));
    if open {
        let g = GAME_BLOCK.load(Ordering::Relaxed);
        if g != 0 && rd32(g, 0) == GAME_MAGIC {
            let beat = BEAT.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            unsafe { core::ptr::write_volatile((g + GAME_MENU_BEAT) as *mut u32, beat) };
        }
    }
}

// --- Files (home thread) ---------------------------------------------------------------------------

type CreateFileW = unsafe extern "system" fn(
    *const u16,
    u32,
    u32,
    *const c_void,
    u32,
    u32,
    *mut c_void,
) -> *mut c_void;
type ReadFile = unsafe extern "system" fn(*mut c_void, *mut u8, u32, *mut u32, *mut c_void) -> i32;
type WriteFile =
    unsafe extern "system" fn(*mut c_void, *const u8, u32, *mut u32, *mut c_void) -> i32;
type CloseHandle = unsafe extern "system" fn(*mut c_void) -> i32;
type MoveFileExW = unsafe extern "system" fn(*const u16, *const u16, u32) -> i32;
type CopyFileW = unsafe extern "system" fn(*const u16, *const u16, i32) -> i32;
type GetFileAttributesW = unsafe extern "system" fn(*const u16) -> u32;
type GetModuleFileNameW = unsafe extern "system" fn(*mut c_void, *mut u16, u32) -> u32;
type GetModuleHandleW = unsafe extern "system" fn(*const u16) -> *mut c_void;

const INVALID: *mut c_void = usize::MAX as *mut c_void;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const OPEN_EXISTING: u32 = 3;
const CREATE_ALWAYS: u32 = 2;
const SHARE_ALL: u32 = 7;
const NO_ATTRIBUTES: u32 = u32::MAX;
const DIRECTORY: u32 = 0x10;

macro_rules! api {
    ($name:literal as $t:ty) => {
        match kernel($name) {
            Some(p) => unsafe { core::mem::transmute::<*const c_void, $t>(p) },
            None => return None,
        }
    };
}

fn module_dir(module: *mut c_void) -> Option<String> {
    let get: GetModuleFileNameW = api!("GetModuleFileNameW" as GetModuleFileNameW);
    let mut buf = [0u16; 1024];
    let n = unsafe { get(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..n]);
    path.rfind('\\').map(|i| String::from(&path[..i]))
}

fn attributes(path: &str) -> u32 {
    match kernel("GetFileAttributesW") {
        Some(p) => {
            let f: GetFileAttributesW = unsafe { core::mem::transmute(p) };
            unsafe { f(wide(path).as_ptr()) }
        }
        None => NO_ATTRIBUTES,
    }
}

/// Where the host reads its settings, as the host itself decides (`logger.rs` there): beside its DLL
/// when they are there (the launcher's own folder), else `<program folder>\mods` when it exists,
/// else beside the DLL. `None`: no host loaded.
fn host_toml() -> Option<String> {
    let handle: GetModuleHandleW = api!("GetModuleHandleW" as GetModuleHandleW);
    // `vivr_host.dll`, or the old name `viper_vr_host.dll`.
    let mut host = unsafe { handle(wide("vivr_host.dll").as_ptr()) };
    if host.is_null() {
        host = unsafe { handle(wide("viper_vr_host.dll").as_ptr()) };
    }
    if host.is_null() {
        return None;
    }
    let beside_game = module_dir(core::ptr::null_mut())
        .map(|d| alloc::format!("{d}\\mods"))
        .filter(|d| {
            let a = attributes(d);
            a != NO_ATTRIBUTES && a & DIRECTORY != 0
        });
    let beside_dll = module_dir(host);
    let own_folder = beside_dll
        .clone()
        .filter(|d| attributes(&alloc::format!("{d}\\vivr_host.toml")) != NO_ATTRIBUTES);
    let dir = own_folder.or(beside_game).or(beside_dll)?;
    // The host reads `vivr_host.toml`, or the old `viper_vr_host.toml` while the new one is missing.
    let new = alloc::format!("{dir}\\vivr_host.toml");
    let old = alloc::format!("{dir}\\viper_vr_host.toml");
    if attributes(&new) == NO_ATTRIBUTES && attributes(&old) != NO_ATTRIBUTES {
        Some(old)
    } else {
        Some(new)
    }
}

fn read_text(path: &str) -> Option<String> {
    let create: CreateFileW = api!("CreateFileW" as CreateFileW);
    let read: ReadFile = api!("ReadFile" as ReadFile);
    let close: CloseHandle = api!("CloseHandle" as CloseHandle);
    let h = unsafe {
        create(
            wide(path).as_ptr(),
            GENERIC_READ,
            SHARE_ALL,
            core::ptr::null(),
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        )
    };
    if h == INVALID || h.is_null() {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let mut got = 0u32;
        let ok = unsafe {
            read(
                h,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut got,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 || got == 0 || out.len() > 256 * 1024 {
            break;
        }
        out.extend_from_slice(&buf[..got as usize]);
    }
    unsafe { close(h) };
    let text = String::from_utf8_lossy(&out).into_owned();
    Some(text.trim_start_matches('\u{feff}').into())
}

/// Writes `text` to `path` through a temporary file swapped in, so the host never reads half a
/// file. The first time (per mod copy), the old file is kept as `.antes-menu` unless that exists.
fn write_text(path: &str, text: &str) -> Option<()> {
    let create: CreateFileW = api!("CreateFileW" as CreateFileW);
    let write: WriteFile = api!("WriteFile" as WriteFile);
    let close: CloseHandle = api!("CloseHandle" as CloseHandle);
    let mv: MoveFileExW = api!("MoveFileExW" as MoveFileExW);
    let copy: CopyFileW = api!("CopyFileW" as CopyFileW);
    static BACKED_UP: AtomicBool = AtomicBool::new(false);
    if !BACKED_UP.swap(true, Ordering::Relaxed) && attributes(path) != NO_ATTRIBUTES {
        let backup = alloc::format!("{path}.antes-menu");
        // Fails (keeps the older copy) when it exists already.
        unsafe { copy(wide(path).as_ptr(), wide(&backup).as_ptr(), 1) };
    }
    let tmp = alloc::format!("{path}.menu-tmp");
    let h = unsafe {
        create(
            wide(&tmp).as_ptr(),
            GENERIC_WRITE,
            0,
            core::ptr::null(),
            CREATE_ALWAYS,
            0,
            core::ptr::null_mut(),
        )
    };
    if h == INVALID || h.is_null() {
        return None;
    }
    let mut put = 0u32;
    let ok = unsafe {
        write(
            h,
            text.as_ptr(),
            text.len() as u32,
            &mut put,
            core::ptr::null_mut(),
        )
    };
    unsafe { close(h) };
    if ok == 0 || put as usize != text.len() {
        return None;
    }
    // MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH
    let ok = unsafe { mv(wide(&tmp).as_ptr(), wide(path).as_ptr(), 0x1 | 0x8) };
    (ok != 0).then_some(())
}

// --- The mod's own settings ------------------------------------------------------------------------

/// The menu's size (`menu_size`: 1 normal, 1.5 big, 2 = 1.9 double), f32 bits.
static MENU_SIZE: AtomicU32 = AtomicU32::new(0x3FF3_3333); // 1.9

fn menu_size() -> f32 {
    f32::from_bits(MENU_SIZE.load(Ordering::Relaxed))
}

/// Rows shown at once for a size, so the menu (with a three-line description) fits the
/// 1080-high stage.
fn visible_rows(size: f32) -> usize {
    if size >= 1.8 {
        4
    } else if size >= 1.3 {
        6
    } else {
        10
    }
}

/// The first row shown so that `sel` is in a window of `visible` rows out of `count`.
fn window_top(sel: usize, count: usize, visible: usize) -> usize {
    if count <= visible {
        0
    } else {
        sel.saturating_sub(visible / 2).min(count - visible)
    }
}

/// Where the movie's root goes for a size: the menu (450 x `rows` local px at 1.5 inside the
/// movie, its top-left at 72,72 of the root) in the middle of the 1920 x 1080 stage.
fn root_place(size: f32, rows: usize) -> (f64, f64) {
    let s = f64::from(size);
    let w = 450.0 * 1.5;
    // Banner 100, subtitle 38, rows 38 each, a description of up to three lines (~78).
    let h = (100.0 + 38.0 + 38.0 * rows as f64 + 78.0) * 1.5;
    let x = (1920.0 - s * w) / 2.0 - s * 72.0;
    let y = ((1080.0 - s * h) / 2.0).max(4.0) - s * 72.0;
    (x, y)
}

fn mod_value(shared: &Shared, key: &str) -> Option<f32> {
    if key == "menu_size" {
        return Some(menu_size());
    }
    if let Some(i) = adjust::KEYS.iter().position(|k| *k == key) {
        let hash = crate::reload::weapon();
        return (hash != 0).then(|| adjust::of(hash)[i]);
    }
    value_in(&shared.borrow().config, key)
}

/// A setting's value now: in the settings `c`, or in the module that keeps it.
fn value_in(c: &crate::Config, key: &str) -> Option<f32> {
    let b = |x: bool| if x { 1.0 } else { 0.0 };
    Some(match key {
        "control_mode" => b(crate::control::gamepad()),
        "camera" => b(c.third),
        "third_distance" => c.third_distance,
        "third_height" => c.third_height,
        "third_side" => c.third_side,
        "veh_lean_hide" => b(c.veh_lean_hide),
        "veh_entry_hide" => b(c.veh_entry_hide),
        "veh_entry_arms" => b(c.veh_entry_arms),
        "arms_in_vehicle" => b(c.arms_in_vehicle),
        "veh_trunk_back" => c.veh_trunk_back,
        "veh_ride" => f32::from(c.veh_ride),
        "veh_entry_view" => b(c.veh_entry_third),
        "veh_exit_out" => b(c.veh_exit_out),
        "pad_look" => b(c.pad_look),
        "body_with_view" => match c.body_with_view {
            None => 0.0,
            Some(true) => 1.0,
            Some(false) => 2.0,
        },
        "veh_camera" => b(c.veh_third),
        "third_veh_distance" => c.third_veh_distance,
        "third_veh_height" => c.third_veh_height,
        "crash_cinematic" => b(c.crash_show),
        "snap_turn" => c.snap_turn,
        "body_shown" => f32::from(c.body_shown),
        "veh_eye_up" => c.veh_eye_up,
        "veh_eye_forward" => c.veh_eye_forward,
        "aim_dot" => b(crate::DOT_ON.load(Ordering::Relaxed)),
        "aim_dot_alpha" => c.aim_dot_alpha,
        "aim_dot_scale" => c.aim_dot_scale,
        "gun_kick" => crate::kick::how(),
        "reload_only_hand" => b(crate::magazine::only_hand()),
        "rack_slide" => b(crate::action::slide_on()),
        "pump_shots" => b(crate::action::pump_on()),
        "pull_bolt" => b(crate::action::bolt_on()),
        "loose_rounds" => b(crate::action::loose_on()),
        "blade_swing" => b(crate::blade::on()),
        "break_open" => b(crate::barrels::on()),
        "climb_hands" => b(crate::climb::on()),
        "gun_rumble" => b(crate::kick::rumble()),
        "hand_throw" => b(crate::throw::on()),
        "hand_grab" => b(crate::grab::on()),
        "hand_doors" => b(crate::door::on()),
        "guides" => b(crate::guide::on()),
        "scope" => b(crate::scope::on()),
        "scope_zoom" => crate::scope::zoom(),
        "wheel_3d" => b(crate::wheel::on()),
        "wheel_horn" => b(crate::horn::on()),
        "scenes_3d" => b(crate::scene::on()),
        "look_back" => b(crate::lookback::on()),
        "test_time" => crate::samelight::time_value(),
        "test_weather" => crate::samelight::weather_value(),
        "traffic" => crate::traffic::value(),
        "virtual_stock" => crate::stock::level() as f32,
        "body_food" => b(crate::food::on()),
        "bike_lean" => b(crate::ride::lean_on()),
        "chute_turns" => b(crate::ride::chute_turns()),
        "seated" => b(crate::lead::seated()),
        "drawn_size" => b(crate::bodysize::on()),
        "two_hand" => b(crate::twohand::mode() != crate::twohand::OFF),
        "player_height" | "arm_length" => {
            // This session's calibration wins over the settings (as in the camera's code).
            let calib = FRAME.with(|f| f.calib).flatten();
            match (key, calib) {
                ("player_height", Some(k)) => k.height,
                ("arm_length", Some(k)) => k.arm,
                ("player_height", None) => c.player_height,
                _ => c.arm_length,
            }
        }
        _ => return None,
    })
}

/// Moves or turns the weapon in the hand (`i` of [`adjust::KEYS`]; `None`: all back to 0) and keeps
/// it in the mod's store.
fn adjust_weapon(g: &Game<'_>, change: Option<(usize, f32)>) {
    let hash = crate::reload::weapon();
    if hash == 0 {
        return;
    }
    let mut v = [0.0; 6];
    if let Some((i, x)) = change {
        v = adjust::of(hash);
        v[i] = x;
    }
    if !adjust::set(hash, v) {
        let _ = g.notify("VR: no room to keep another weapon");
        return;
    }
    let key = alloc::format!("adj.{hash:08x}");
    if v == [0.0; 6] {
        g.store().remove(&key);
        viper::log!("vr adjust: {hash:#010x} sits in the hand as the game holds it");
        return;
    }
    let word = adjust::word(v);
    let r = g.store().set(&key, &word);
    viper::log!(
        "vr adjust: {hash:#010x} ahead, up, right (cm), tilt, turn, roll (deg) = {word}, kept in the store ({r:?})"
    );
}

/// The host's settings with the mod's control mode in them; `None`: they say so already (no line
/// is Motion, as in the host).
fn with_mode(text: &str, mode: crate::control::Mode) -> Option<String> {
    let said = find_value(text, &["control_mode"])
        .and_then(crate::control::parse)
        .unwrap_or(crate::control::Mode::Motion);
    (said != mode).then(|| with_value(text, &["control_mode"], crate::control::word(mode)))
}

/// Whether the host's file was checked against the mod's control mode (once per copy of the mod).
static MODE_TOLD: AtomicBool = AtomicBool::new(false);

/// The `control_mode` row's value as a mode.
fn mode_of(v: f32) -> crate::control::Mode {
    if v > 0.5 {
        crate::control::Mode::Gamepad
    } else {
        crate::control::Mode::Motion
    }
}

/// Puts a setting into `c`; false: it is not one of those kept there.
fn change_config(c: &mut crate::Config, key: &str, v: f32) -> bool {
    let on = v > 0.5;
    match key {
        // (The view goes behind the character, or back, at the next call: lib.rs, `third_decide`.)
        "camera" => c.third = on,
        "third_distance" => c.third_distance = v,
        "third_height" => c.third_height = v,
        "third_side" => c.third_side = v,
        "veh_lean_hide" => c.veh_lean_hide = on,
        "veh_entry_hide" => c.veh_entry_hide = on,
        "veh_entry_arms" => c.veh_entry_arms = on,
        "arms_in_vehicle" => c.arms_in_vehicle = on,
        "veh_trunk_back" => c.veh_trunk_back = v.clamp(0.0, crate::TRUNK_BACK_MOST_M),
        "veh_entry_view" => c.veh_entry_third = on,
        "veh_exit_out" => c.veh_exit_out = on,
        "veh_ride" => c.veh_ride = (v + 0.5).clamp(0.0, 3.0) as u8,
        "pad_look" => c.pad_look = on,
        "body_with_view" => {
            c.body_with_view = if v > 1.5 {
                Some(false)
            } else if v > 0.5 {
                Some(true)
            } else {
                None
            }
        }
        "veh_camera" => c.veh_third = on,
        "third_veh_distance" => c.third_veh_distance = v,
        "third_veh_height" => c.third_veh_height = v,
        // (The timer looks at it on its next run: lib.rs, `tick`.)
        "crash_cinematic" => c.crash_show = on,
        "snap_turn" => c.snap_turn = v,
        "body_shown" => {
            c.body_shown = (v.clamp(0.0, 4.0) + 0.5) as u8;
            c.hide_body = c.body_shown == crate::pose::SHOW_NONE;
        }
        "veh_eye_up" => c.veh_eye_up = v,
        "veh_eye_forward" => c.veh_eye_forward = v,
        // (The dot's own task looks at these on its next run.)
        "aim_dot_alpha" => {
            c.aim_dot_alpha = v;
            crate::DOT_ALPHA.store(u32::from(crate::dot_alpha(v)), Ordering::Relaxed);
        }
        "aim_dot_scale" => {
            c.aim_dot_scale = v;
            crate::DOT_SCALE.store(v.to_bits(), Ordering::Relaxed);
        }
        "player_height" => c.player_height = v,
        "arm_length" => c.arm_length = v,
        _ => return false,
    }
    true
}

/// Puts a setting into the module that keeps it; false: none does.
fn set_switch(key: &str, v: f32) -> bool {
    let on = v > 0.5;
    match key {
        "gun_kick" => crate::kick::set(v),
        "reload_only_hand" => crate::magazine::set_only_hand(on),
        "rack_slide" => crate::action::set_slide(on),
        "pump_shots" => crate::action::set_pump(on),
        "pull_bolt" => crate::action::set_bolt(on),
        "loose_rounds" => crate::action::set_loose(on),
        "blade_swing" => crate::blade::set_on(on),
        "break_open" => crate::barrels::set_on(on),
        "seated" => crate::lead::set_seated(on),
        "drawn_size" => crate::bodysize::set_on(on),
        "climb_hands" => crate::climb::set_on(on),
        "gun_rumble" => crate::kick::set_rumble(on),
        "scope" => crate::scope::set_on(on),
        "wheel_3d" => crate::wheel::set_on(on),
        "wheel_horn" => crate::horn::set_on(on),
        "scenes_3d" => crate::scene::set_on(on),
        "look_back" => crate::lookback::set_on(on),
        // (The script's next run sets the clock or the weather, or lets them go: samelight.rs.)
        "test_time" => crate::samelight::set_time_value(v),
        "test_weather" => crate::samelight::set_weather_value(v),
        // (And the next one caps the traffic, or gives the game its own back: traffic.rs.)
        "traffic" => crate::traffic::set(v),
        "virtual_stock" => crate::stock::set_level(v),
        "scope_zoom" => crate::scope::set_zoom(v),
        "guides" => crate::guide::set_on(on),
        "hand_doors" => crate::door::set_on(on),
        "hand_grab" => crate::grab::set_on(on),
        "bike_lean" => crate::ride::set_lean(on),
        "chute_turns" => crate::ride::set_chute_turns(on),
        "body_food" => crate::food::set_on(on),
        "hand_throw" => crate::throw::set_on(on),
        "two_hand" => crate::twohand::set_mode(if on {
            crate::twohand::ON
        } else {
            crate::twohand::OFF
        }),
        _ => return false,
    }
    true
}

/// Applies a mod setting now (in both copies of the settings: the timer's and the per-call
/// update's) and saves it with VIper's settings.
fn set_mod_value(g: &Game<'_>, shared: &Shared, item: &Item, v: f32) {
    if let Some(i) = adjust::KEYS.iter().position(|k| *k == item.key) {
        return adjust_weapon(g, Some((i, v)));
    }
    let on = v > 0.5;
    if item.key == "drawn_size" {
        // What was seen until now goes to the log first.
        crate::bodysize::tell();
    }
    if item.key == "menu_size" {
        MENU_SIZE.store(v.to_bits(), Ordering::Relaxed);
    } else if item.key == "control_mode" {
        let mode = mode_of(v);
        if crate::control::set(mode) {
            viper::log!("vr controls: {}", crate::control::line(mode));
        }
    } else if item.key == "aim_dot" {
        if crate::DOT_ON.load(Ordering::Relaxed) != on {
            let _ = crate::dot_switch(g);
        }
    } else if !set_switch(item.key, v) {
        if matches!(item.key, "player_height" | "arm_length") {
            // A calibration of this session is fine-tuned in place.
            let _ = FRAME.with(|f| {
                if let Some(k) = f.calib.as_mut() {
                    if item.key == "player_height" {
                        k.height = v;
                        k.eyes = v * 0.936;
                    } else {
                        k.arm = v;
                    }
                }
            });
        }
        change_config(&mut shared.borrow_mut().config, item.key, v);
        if FRAME
            .with(|f| change_config(&mut f.config, item.key, v))
            .is_none()
        {
            viper::log!(
                "vr menu: {} will apply on the next VR on (the camera was busy)",
                item.key
            );
        }
    }
    // The view from behind (third.rs) cannot start without these: said here, not only in the log.
    if matches!(item.key, "camera" | "veh_camera" | "veh_entry_view") {
        let c = shared.borrow().config;
        if let Some(text) = crate::third::menu_notice(
            c.third || c.veh_third || c.veh_entry_third,
            c.camera_lead,
            c.head_position,
        ) {
            let _ = g.notify(text);
            viper::log!("vr menu: {text}");
        }
    }
    let word = match item.key {
        "aim_dot" => String::from(if on { "auto" } else { "off" }),
        _ => file_word(item, v),
    };
    let s = g.settings();
    match s.set(item.key, &word).and_then(|_| s.save()) {
        Ok(()) => viper::log!(
            "vr menu: {} = {word} (saved in mods\\vivr\\settings.toml)",
            item.key
        ),
        Err(e) => viper::log!("vr menu: {} = {word}, not saved: {e}", item.key),
    }
}

// --- The menu (home thread) ------------------------------------------------------------------------

struct Menu {
    shared: Shared,
    /// Pages open (page number, selected row).
    stack: Vec<(u8, usize)>,
    /// The host's settings file and its text as last read or written.
    host_path: Option<String>,
    host_text: String,
    movie: Option<Movie>,
    failed: bool,
    /// What the movie shows now (`None`: hidden).
    shown: Option<String>,
    /// The size the movie's root was last put at (`NaN`: not yet).
    placed: f32,
    /// A calibration was asked from the menu: save what it measures.
    calib_asked: bool,
    /// When "Exit game" was pressed once: another press on it closes the game ([`exits`]).
    exit_armed: Option<u64>,
    /// The weapon in the hand and its name, for its page.
    weapon: (u32, String),
}

impl Menu {
    fn new(shared: Shared) -> Self {
        Self {
            shared,
            stack: Vec::new(),
            host_path: None,
            host_text: String::new(),
            movie: None,
            failed: false,
            shown: None,
            placed: f32::NAN,
            calib_asked: false,
            exit_armed: None,
            weapon: (0, String::new()),
        }
    }

    fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }

    fn open(&mut self, g: &Game<'_>) {
        if self.failed {
            let _ = g.notify("VR: the menu can't be shown (see vivr.log)");
            return;
        }
        self.host_path = host_toml();
        self.host_text = self
            .host_path
            .as_deref()
            .and_then(read_text)
            .unwrap_or_default();
        viper::log!(
            "vr menu: open (host settings: {})",
            self.host_path.as_deref().unwrap_or("no host loaded")
        );
        self.stack = alloc::vec![(0, 0)];
        OPEN.store(true, Ordering::Relaxed);
    }

    fn close(&mut self) {
        self.stack.clear();
        OPEN.store(false, Ordering::Relaxed);
    }

    fn value(&self, item: &Item) -> Option<f32> {
        // Gamepad mode, or the view from behind (control.rs): a gesture reads as off, whatever its
        // own setting says.
        if crate::control::locks(item.key) {
            return Some(0.0);
        }
        match item.src {
            Src::Mod => mod_value(&self.shared, item.key),
            Src::Host => {
                self.host_path.as_ref()?;
                Some(
                    find_value(&self.host_text, &keys_of(item))
                        .and_then(|w| parse_word(item, w))
                        .unwrap_or(item.def),
                )
            }
        }
    }

    fn set(&mut self, g: &Game<'_>, item: &Item, v: f32) {
        // Gamepad mode, or the view from behind (control.rs): a gesture stays off and its own
        // setting as the player left it.
        if crate::control::locks(item.key) {
            let _ = g.notify(crate::control::locked_note());
            return;
        }
        match item.src {
            Src::Mod => {
                set_mod_value(g, &self.shared, item, v);
                // The host has the same setting in its own file: both change together.
                if item.key == "control_mode" {
                    self.set_host(g, item, v);
                }
            }
            Src::Host => self.set_host(g, item, v),
        }
    }

    /// Writes a row's value into the host's settings file (the host reads it again at once).
    fn set_host(&mut self, g: &Game<'_>, item: &Item, v: f32) {
        let Some(path) = self.host_path.clone() else {
            return;
        };
        // The file as it is now (another hand may have changed it).
        if let Some(t) = read_text(&path) {
            self.host_text = t;
        }
        let word = file_word(item, v);
        let text = with_value(&self.host_text, &keys_of(item), &word);
        if write_text(&path, &text).is_some() {
            self.host_text = text;
            viper::log!("vr menu: host {} = {word}", item.key);
        } else {
            viper::log!("vr menu: host {} = {word} NOT written to {path}", item.key);
            let _ = g.notify("VR: the headset setting could not be saved");
        }
    }

    fn nav(&mut self, g: &Game<'_>, n: Nav) {
        let Some(&(page, sel)) = self.stack.last() else {
            return;
        };
        let items = page_items(page);
        let item = items[sel.min(items.len() - 1)];
        let count = items.len();
        // "Exit game" asks twice: anything else in between takes the first press back.
        let armed = if n == Nav::Select && matches!(item.kind, Kind::Act(Act::Exit)) {
            self.exit_armed.take()
        } else {
            self.exit_armed = None;
            None
        };
        match n {
            Nav::Up => self.stack.last_mut().unwrap().1 = (sel + count - 1) % count,
            Nav::Down => self.stack.last_mut().unwrap().1 = (sel + 1) % count,
            Nav::Left | Nav::Right => {
                let dir = if n == Nav::Right { 1 } else { -1 };
                if matches!(item.kind, Kind::Num { .. } | Kind::Bool | Kind::Choice(_)) {
                    if let Some(v) = self.value(&item) {
                        let w = stepped(item.kind, v, dir);
                        if (w - v).abs() > 1e-5 {
                            self.set(g, &item, w);
                        }
                    }
                } else if n == Nav::Right {
                    // On a row with nothing to change: right opens a page, as A does.
                    if let Kind::Page(p) = item.kind {
                        self.stack.push((p, 0));
                    }
                } else if self.stack.len() > 1 {
                    // ... and left goes back a page (never out of the menu: that is B).
                    self.stack.pop();
                }
            }
            Nav::Select => match item.kind {
                Kind::Bool => {
                    if let Some(v) = self.value(&item) {
                        self.set(g, &item, if v > 0.5 { 0.0 } else { 1.0 });
                    }
                }
                Kind::Page(p) => self.stack.push((p, 0)),
                Kind::Act(Act::Exit) if exits(armed, viper_rt::sys::now_us()) => {
                    let asked = ask_host_exit();
                    viper::log!(
                        "vr menu: exit game: {}",
                        if asked {
                            "the host was asked to close the game"
                        } else {
                            "the host has no vivr_host_exit (older than 0.5.116, or not loaded)"
                        }
                    );
                    let _ = g.notify(if asked {
                        "VR: closing the game"
                    } else {
                        "VR: this headset host cannot close the game"
                    });
                }
                // (Pressed again too soon: the first press still counts.)
                Kind::Act(Act::Exit) => {
                    self.exit_armed = Some(armed.unwrap_or_else(viper_rt::sys::now_us));
                }
                Kind::Act(Act::Calibrate) => self.calibrate(g),
                Kind::Act(Act::Unadjust) => adjust_weapon(g, None),
                Kind::Act(Act::FrameView) => {
                    for it in VIEW_SIZE_ROWS {
                        if let Some((_, v)) = FRAME_VIEW.iter().find(|(k, _)| *k == it.key) {
                            self.set_host(g, it, *v);
                        }
                    }
                }
                Kind::Act(Act::Recenter) => {
                    let done = FRAME.with(|f| f.want_recenter = true).is_some();
                    crate::scene::restart();
                    let _ = g.notify(if done {
                        "VR: recentered"
                    } else {
                        "VR: busy, press again"
                    });
                }
                Kind::Act(Act::Vr) => {
                    if let Err(e) = crate::toggle(g, &self.shared) {
                        viper::log!("vr menu: VR on/off: {e}");
                    }
                }
                Kind::Num { .. } | Kind::Choice(_) => {
                    if let Some(v) = self.value(&item) {
                        let w = stepped(item.kind, v, 1);
                        let first = match item.kind {
                            Kind::Num { min, .. } => min,
                            Kind::Choice(list) => list[0].1,
                            _ => v,
                        };
                        let w = if (w - v).abs() < 1e-5 { first } else { w };
                        self.set(g, &item, w);
                    }
                }
            },
            Nav::Back => {
                self.stack.pop();
                if self.stack.is_empty() {
                    self.close();
                }
            }
            Nav::Toggle => {}
        }
    }

    /// Starts a calibration (as Ctrl+Shift+Num5); its result is saved when it comes.
    fn calibrate(&mut self, g: &Game<'_>) {
        let asked = FRAME.with(|f| {
            f.calib_at = viper_rt::sys::now_us().max(1);
            f.calib_sum = [[0.0; 3]; 3];
            f.calib_n = 0;
        });
        if asked.is_none() {
            let _ = g.notify("VR: busy, press again");
            return;
        }
        self.calib_asked = true;
        viper::log!("vr menu: calibration asked: measuring in 4 s");
        let _ = g.notify("VR: calibrating. Stand straight with your arms out to the sides (4 s)");
    }

    /// Once a calibration asked from the menu is done, keeps its height and arm.
    fn calibration_done(&mut self, g: &Game<'_>) {
        if !self.calib_asked {
            return;
        }
        let Some((at, calib)) = FRAME.with(|f| (f.calib_at, f.calib)) else {
            return;
        };
        if at != 0 {
            return;
        }
        self.calib_asked = false;
        // A failure is told on screen by the camera's code; a success is kept here.
        let Some(k) = calib else { return };
        for (key, v) in [("player_height", k.height), ("arm_length", k.arm)] {
            if let Some(item) = page_items(BODY).iter().find(|i| i.key == key) {
                set_mod_value(g, &self.shared, item, v);
            }
        }
    }

    /// The name of the weapon in the hand, looked up when it changes.
    fn name_weapon(&mut self, g: &Game<'_>) {
        let hash = crate::reload::weapon();
        if self.weapon.0 == hash {
            return;
        }
        let name = crate::arsenal::of(hash)
            .map(|a| String::from(a.name))
            .or_else(|| {
                g.weapons()
                    .iter()
                    .find(|m| m.weapon.hash() == hash)
                    .map(|m| m.label())
            })
            .unwrap_or_else(|| alloc::format!("{hash:#010x}"));
        self.weapon = (hash, name);
    }

    /// The rows, the selection and the description, as the movie takes them.
    fn view(&self) -> Option<(String, String, String, i32, String)> {
        let &(page, sel) = self.stack.last()?;
        let items = page_items(page);
        let sel = sel.min(items.len() - 1);
        let visible = visible_rows(menu_size());
        let top = window_top(sel, items.len(), visible);
        let mut rows = String::new();
        for it in items.iter().skip(top).take(visible) {
            match it.kind {
                Kind::Page(_) => encode_row(&mut rows, "s", it.label, ""),
                Kind::Act(Act::Vr) => {
                    let on = self.shared.borrow().enabled;
                    encode_row(&mut rows, if on { "1" } else { "0" }, it.label, "")
                }
                Kind::Act(Act::Calibrate) => {
                    let detail = if self.calib_asked { "measuring…" } else { "" };
                    encode_row(&mut rows, "a", it.label, detail)
                }
                Kind::Act(Act::Exit) => {
                    let detail = if self.exit_armed.is_some() {
                        "press again"
                    } else {
                        ""
                    };
                    encode_row(&mut rows, "a", it.label, detail)
                }
                Kind::Act(_) => encode_row(&mut rows, "a", it.label, ""),
                Kind::Bool => match self.value(it) {
                    Some(v) => encode_row(&mut rows, if v > 0.5 { "1" } else { "0" }, it.label, ""),
                    None => encode_row(&mut rows, "a", it.label, "no host"),
                },
                _ => match self.value(it) {
                    Some(v) => encode_row(&mut rows, "a", it.label, &shown(it, v)),
                    None if it.src == Src::Mod => encode_row(&mut rows, "a", it.label, "-"),
                    None => encode_row(&mut rows, "a", it.label, "no host"),
                },
            }
        }
        let mut desc = String::from(items[sel].desc);
        if items[sel].src == Src::Host
            && self.host_path.is_none()
            && !matches!(items[sel].kind, Kind::Page(_) | Kind::Act(_))
        {
            desc = String::from("The headset host (vivr_host.dll) is not loaded.");
        }
        let counter = alloc::format!("{}/{}", sel + 1, items.len());
        let mut title = String::from(page_title(page));
        if page == ADJUST {
            if self.weapon.0 == 0 {
                desc = String::from("Take a weapon in your hand first.");
            } else {
                title = self.weapon.1.clone();
            }
        }
        Some((title, counter, rows, (sel - top) as i32, desc))
    }

    /// Brings the movie up to date.
    fn render(&mut self, g: &Game<'_>) {
        if self.failed {
            return;
        }
        if self.stack.last().is_some_and(|p| p.0 == ADJUST) {
            self.name_weapon(g);
        }
        let view = self.view();
        let key = view
            .as_ref()
            .map(|(t, c, r, s, d)| alloc::format!("{t}\u{1}{c}\u{1}{r}\u{1}{s}\u{1}{d}"));
        if key == self.shown {
            return;
        }
        if view.is_some() && self.movie.is_none() {
            match g.load_movie(MENU_GFX) {
                Ok(m) => {
                    viper::log!("vr menu: movie loaded");
                    self.movie = Some(m);
                }
                Err(e) => {
                    viper::log!("vr menu: can't be shown: {e}");
                    self.failed = true;
                    self.close();
                    return;
                }
            }
        }
        let Some(movie) = self.movie.as_mut() else {
            return;
        };
        if view.is_some() && !movie.is_shown() {
            match movie.show(g) {
                Ok(()) => {}
                Err(viper::Error::NotReady) => return,
                Err(e) => {
                    viper::log!("vr menu: can't be shown: {e}");
                    self.failed = true;
                    self.close();
                    return;
                }
            }
        }
        let size = menu_size();
        if self.placed != size && view.is_some() {
            // In the middle of the stage, where the headset's panel has it in front of the eyes,
            // at the chosen size.
            let (x, y) = root_place(size, visible_rows(size));
            let ok = [
                ("root.scaleX", f64::from(size)),
                ("root.scaleY", f64::from(size)),
                ("root.x", x),
                ("root.y", y),
            ]
            .iter()
            .all(|(path, v)| movie.set(g, path, MovieArg::Num(*v)).is_ok());
            if ok {
                self.placed = size;
                viper::log!("vr menu: size {size} ({} rows at once)", visible_rows(size));
            }
        }
        let done = match &view {
            Some((title, counter, rows, sel, desc)) => movie.call(
                g,
                "root.viper_set",
                &[
                    MovieArg::Str(title),
                    MovieArg::Null,
                    MovieArg::Str(counter),
                    MovieArg::Str(rows),
                    MovieArg::Int(*sel),
                    MovieArg::Str(desc),
                ],
            ),
            None => movie.call(g, "root.viper_hide", &[]),
        };
        match done {
            Ok(_) => {
                if view.is_none() {
                    movie.hide(g);
                }
                self.shown = key;
            }
            Err(viper::Error::NotReady) => {}
            Err(e) => viper::log!("vr menu: the movie didn't take the update: {e}"),
        }
    }

    /// Once, at the first tick: the mod's `control_mode` is the one that counts, so a host file
    /// that says otherwise (set by hand in one file only) is brought in line. The host reads it
    /// again at once.
    fn tell_host_mode(&mut self) {
        let mode = crate::control::mode();
        let Some(path) = host_toml() else { return };
        // No file yet is an empty one; a file that does not read is left alone.
        let text = match read_text(&path) {
            Some(text) => text,
            None if attributes(&path) == NO_ATTRIBUTES => String::new(),
            None => return,
        };
        let Some(new) = with_mode(&text, mode) else {
            return;
        };
        let word = crate::control::word(mode);
        if write_text(&path, &new).is_some() {
            viper::log!("vr controls: the host's file said otherwise: control_mode = {word} written to {path}");
        } else {
            viper::log!("vr controls: control_mode = {word} NOT written to {path}: the host may play the other way");
        }
    }

    fn tick(&mut self, g: &Game<'_>, toggle_key: bool) {
        if !MODE_TOLD.swap(true, Ordering::Relaxed) {
            self.tell_host_mode();
        }
        let navs = INPUT
            .with(|i| core::mem::take(&mut i.queue))
            .unwrap_or_default();
        let mut toggles =
            navs.iter().filter(|n| **n == Nav::Toggle).count() + usize::from(toggle_key);
        while toggles > 0 {
            toggles -= 1;
            if self.is_open() {
                self.close();
            } else {
                self.open(g);
            }
        }
        if self.is_open() {
            for n in navs.into_iter().filter(|n| *n != Nav::Toggle) {
                self.nav(g, n);
                if !self.is_open() {
                    break;
                }
            }
        }
        self.calibration_done(g);
        self.render(g);
        if !OWN_MENU.load(Ordering::Relaxed) {
            self.follow_larpvr_arms(g);
        }
    }

    /// (0.9.148) Inside larp-vr (`own_menu = false`): its F10 row "6DoF Motion Controls" chooses
    /// whose arms move: 2 = vivr's (ours on), 0 or 1 = none or larp-vr's own (ours off). Read
    /// from larp-vr's `%LOCALAPPDATA%\larp\vr_settings.ini` (`skeletal_ik`, saved at each change)
    /// about every 1.5 s; an older larp-vr without the vivr choice leaves ours as set.
    fn follow_larpvr_arms(&mut self, g: &Game<'_>) {
        let n = ARMS_POLL.fetch_add(1, Ordering::Relaxed);
        if n % 90 != 0 {
            return;
        }
        let Some(dir) = local_app_data() else { return };
        let Some(text) = read_text(&alloc::format!("{dir}\\larp\\vr_settings.ini")) else {
            return;
        };
        let Some(v) = text.lines().find_map(|l| line_value(l, "skeletal_ik")) else {
            return;
        };
        let want = v.trim() == "2";
        if self.shared.borrow().config.arms != want {
            self.shared.borrow_mut().config.arms = want;
            let _ = FRAME.with(|f| f.config.arms = want);
            viper::log!(
                "vr arms: larp-vr's 6DoF Motion Controls = {} -> our arms {}",
                v.trim(),
                if want { "on" } else { "off" }
            );
        }
        // (0.9.149) VR on by itself when the choice becomes vivr (and off when it leaves vivr),
        // without Numpad0; only when the choice changes, so Numpad0 still works by hand. Until it
        // has worked the choice is not taken as seen, so it is tried again at the next check.
        let seen = if want { 2 } else { 1 };
        if LARP_ARMS_SEEN.load(Ordering::Relaxed) == seen {
            return;
        }
        let (on, pending_off) = {
            let st = self.shared.borrow();
            (st.enabled, st.pending_off)
        };
        if on == want {
            LARP_ARMS_SEEN.store(seen, Ordering::Relaxed);
            return;
        }
        // Turning on: never over a cutscene or a mission's/shop's camera (a second try would
        // force it off), nor while the last turn-off finishes or the player is not in the world.
        if want
            && (pending_off
                || g.cutscene_active()
                || g.cameras_rendering()
                || !g
                    .player()
                    .is_ok_and(|p| !p.death_state().is_ok_and(|d| d.is_dead())))
        {
            return;
        }
        match crate::toggle(g, &self.shared) {
            Ok(()) => {
                LARP_ARMS_SEEN.store(seen, Ordering::Relaxed);
                viper::log!(
                    "vr: VR {} by larp-vr's 6DoF Motion Controls",
                    if want { "on" } else { "off" }
                );
            }
            Err(e) => {
                viper::log!("vr: VR on/off by larp-vr's choice: {e} (tried again in a moment)")
            }
        }
    }
}

/// (0.9.148) Ticks of the larp-vr arms check.
static ARMS_POLL: AtomicU32 = AtomicU32::new(0);
/// (0.9.149) What the arms check last saw (0 nothing yet, 1 not vivr, 2 vivr).
static LARP_ARMS_SEEN: AtomicU32 = AtomicU32::new(0);

type GetEnvironmentVariableW = unsafe extern "system" fn(*const u16, *mut u16, u32) -> u32;

/// `%LOCALAPPDATA%`.
fn local_app_data() -> Option<String> {
    let get: GetEnvironmentVariableW = api!("GetEnvironmentVariableW" as GetEnvironmentVariableW);
    let mut buf = [0u16; 520];
    let n = unsafe {
        get(
            wide("LOCALAPPDATA").as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n]))
}

static TOGGLE_KEY: AtomicBool = AtomicBool::new(false);
/// (0.9.147) `own_menu = false`: this menu never opens (inside larp-vr its own F10 menu is used;
/// both sticks pressed are left to the game).
static OWN_MENU: AtomicBool = AtomicBool::new(true);

/// Registers the menu's key and its timer.
pub(crate) fn register(m: &mut Mod, shared: Shared) {
    if let Some(v) = m.setting("menu_size").and_then(|v| {
        v.trim()
            .trim_matches('"')
            .replace(',', ".")
            .parse::<f32>()
            .ok()
    }) {
        // "2" in the file is the double size (1.9, the most that fits the stage).
        let v: f32 = if v >= 1.8 {
            1.9
        } else if v >= 1.3 {
            1.5
        } else {
            1.0
        };
        MENU_SIZE.store(v.to_bits(), Ordering::Relaxed);
    }
    if let Some(v) = m.setting("own_menu") {
        let off = matches!(
            v.trim().trim_matches('"').to_ascii_lowercase().as_str(),
            "false" | "no" | "0" | "off"
        );
        OWN_MENU.store(!off, Ordering::Relaxed);
    }
    m.action("vr_menu", Chord::new(Key::M).ctrl().alt(), |_| {
        if !OWN_MENU.load(Ordering::Relaxed) {
            return Ok(());
        }
        TOGGLE_KEY.store(true, Ordering::Relaxed);
        Ok(())
    });
    let menu = alloc::rc::Rc::new(core::cell::RefCell::new(Menu::new(shared)));
    let mm = menu.clone();
    m.on_start(move |g| {
        let mm = mm.clone();
        let _ = g.every(1, move |g| {
            let key = TOGGLE_KEY.swap(false, Ordering::Relaxed);
            if let Ok(mut m) = mm.try_borrow_mut() {
                m.tick(g, key);
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
    m.on_unload(move |g| {
        OPEN.store(false, Ordering::Relaxed);
        if let Ok(mut m) = menu.try_borrow_mut() {
            m.close();
            if let Some(movie) = m.movie.take() {
                let _ = movie.call(g, "root.viper_hide", &[]);
                movie.release(g);
            }
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_rows() -> impl Iterator<Item = &'static Item> {
        PAGES.iter().flat_map(|p| p.rows.iter())
    }

    fn is_setting(it: &Item) -> bool {
        !matches!(it.kind, Kind::Page(_) | Kind::Act(_))
    }

    /// The row of a setting, wherever it is.
    fn row(key: &str) -> &'static Item {
        all_rows()
            .find(|i| i.key == key)
            .unwrap_or_else(|| panic!("no row for {key}"))
    }

    #[test]
    fn big_menus_fit_the_stage_and_scroll() {
        for size in [1.0f32, 1.5, 1.9] {
            let rows = visible_rows(size);
            let (x, y) = root_place(size, rows);
            let s = f64::from(size);
            let h = (100.0 + 38.0 + 38.0 * rows as f64 + 78.0) * 1.5 * s;
            assert!(
                y + s * 72.0 >= 0.0 && y + s * 72.0 + h <= 1080.0,
                "size {size}"
            );
            assert!(
                x + s * 72.0 >= 0.0 && x + s * 72.0 + s * 675.0 <= 1920.0,
                "size {size}"
            );
        }
        assert_eq!(window_top(0, 9, 4), 0);
        assert_eq!(window_top(5, 9, 4), 3);
        assert_eq!(window_top(8, 9, 4), 5);
        assert_eq!(window_top(3, 3, 4), 0);
    }

    #[test]
    fn steps_stay_in_range() {
        let k = Kind::Num {
            min: 0.8,
            max: 1.5,
            step: 0.01,
            dec: 2,
            unit: "",
        };
        assert!((stepped(k, 1.10, 1) - 1.11).abs() < 1e-4);
        assert!((stepped(k, 1.10, -1) - 1.09).abs() < 1e-4);
        assert!((stepped(k, 1.5, 1) - 1.5).abs() < 1e-4);
        assert!((stepped(k, 0.8, -1) - 0.8).abs() < 1e-4);
        let c = Kind::Choice(&[("a", 0.0, "0"), ("b", 30.0, "30"), ("c", 45.0, "45")]);
        assert_eq!(stepped(c, 30.0, 1), 45.0);
        assert_eq!(stepped(c, 45.0, 1), 45.0);
        assert_eq!(stepped(c, 32.0, -1), 0.0);
        assert_eq!(stepped(Kind::Bool, 0.0, 1), 1.0);
        let h = Kind::Num {
            min: 1.2,
            max: 2.3,
            step: 0.01,
            dec: 2,
            unit: "m",
        };
        assert!((stepped(h, 0.0, 1) - 1.75).abs() < 1e-3);
        assert!((stepped(h, 0.0, -1) - 1.75).abs() < 1e-3);
    }

    #[test]
    fn numbers_read_like_the_screen() {
        assert_eq!(fmt_num(1.1, 2, true), "1,10");
        assert_eq!(fmt_num(-0.0001, 2, false), "0.00");
        assert_eq!(fmt_num(-0.15, 2, false), "-0.15");
        let it = row("fov_margin");
        assert_eq!(shown(it, 1.10), "‹ 1.100x ›");
        assert_eq!(shown(it, 1.50), "‹ 1.500x  ");
        assert_eq!(file_word(it, 1.1), "1.100");
        // A value set by hand is shown as it is.
        assert_eq!(shown(it, 0.933), "‹ 0.933x ›");
    }

    #[test]
    fn host_file_is_edited_in_place() {
        let text =
            "# ajustes\r\nmode = auto\r\nfov_margin = 1.10   # margen\r\nui_height = -0.15\r\n";
        let it = row("fov_margin");
        assert_eq!(find_value(text, &keys_of(it)), Some("1.10"));
        let out = with_value(text, &keys_of(it), "1.02");
        assert_eq!(
            out,
            "# ajustes\r\nmode = auto\r\nfov_margin = 1.02  # margen\r\nui_height = -0.15\r\n"
        );
        let out = with_value(text, &["stereo", "estereo", "3d"], "true");
        assert!(out.ends_with("ui_height = -0.15\r\nstereo = true  # VR menu\r\n"));
        // An alias line is rewritten under the setting's own name.
        let out = with_value("panel_hud = no\n", &["ui_panel", "panel_hud"], "true");
        assert_eq!(out, "ui_panel = true\n");
        // A file without a last newline.
        assert_eq!(
            with_value("a = 1", &["b"], "2"),
            "a = 1\nb = 2  # VR menu\n"
        );
        // The last line wins, as in the host.
        assert_eq!(find_value("x = 1\nx = 2\n", &["x"]), Some("2"));
        assert_eq!(find_value("# x = 1\n", &["x"]), None);
    }

    #[test]
    fn words_read_as_the_host_reads_them() {
        let mode = row("mode");
        assert_eq!(parse_word(mode, "pantalla"), Some(1.0));
        assert_eq!(parse_word(mode, "screen"), Some(1.0));
        assert_eq!(parse_word(mode, "VR"), Some(2.0));
        let vib = row("vibration");
        assert_eq!(parse_word(vib, "off"), Some(0.0));
        assert_eq!(parse_word(vib, "0,5"), Some(0.5));
        assert_eq!(parse_word(row("ui_panel"), "sí"), Some(1.0));
        assert_eq!(file_word(row("snap_turn"), 30.0), "30");
        // The control mode's words are the ones both files take.
        let mode = row("control_mode");
        assert_eq!(file_word(mode, 1.0), "gamepad");
        assert_eq!(file_word(mode, 0.0), "motion");
        assert_eq!(parse_word(mode, "Gamepad"), Some(1.0));
        for (_, v, word) in [("", 0.0, "motion"), ("", 1.0, "gamepad")] {
            assert_eq!(crate::control::parse(word), Some(mode_of(v)));
        }
    }

    #[test]
    fn presses_repeat_and_the_combination_toggles() {
        let mut i = Input::new();
        let down = Held {
            down: true,
            ..Held::default()
        };
        i.feed(down, 0, true);
        i.feed(down, 100_000, true);
        assert_eq!(i.queue, [Nav::Down]);
        i.feed(down, 420_000, true);
        i.feed(down, 480_000, true);
        i.feed(down, 540_000, true);
        assert_eq!(i.queue, [Nav::Down, Nav::Down, Nav::Down]);
        i.feed(Held::default(), 600_000, true);
        let sel = Held {
            select: true,
            ..Held::default()
        };
        i.feed(sel, 610_000, true);
        i.feed(sel, 620_000, true);
        assert_eq!(i.queue.len(), 4);
        i.queue.clear();
        // Closed: only the combination counts, once per hold.
        let combo = Held {
            combo: true,
            down: true,
            ..Held::default()
        };
        i.feed(combo, 1_000_000, false);
        i.feed(combo, 1_400_000, false);
        assert!(i.queue.is_empty());
        i.feed(combo, 1_520_000, false);
        i.feed(combo, 2_520_000, false);
        assert_eq!(i.queue, [Nav::Toggle]);
    }

    #[test]
    fn every_page_fits_and_every_text_is_short() {
        for (n, p) in PAGES.iter().enumerate() {
            // No scrolling at "Large", but for the first page, the picture's and the weapon's; never
            // at "Normal".
            let most = match n as u8 {
                0 => 8,
                PICTURE | ADJUST | ADVANCED | VEH_BODY => 7,
                _ => visible_rows(1.5),
            };
            assert!(!p.rows.is_empty() && p.rows.len() <= most, "{}", p.title);
            assert!(most <= visible_rows(1.0));
            for it in p.rows {
                assert!(it.label.chars().count() <= 20, "{}", it.label);
                let desc = it.desc.chars().count();
                assert!(desc > 0 && desc <= 140, "{}: {desc}", it.label);
                match it.kind {
                    Kind::Num { min, max, step, .. } => {
                        let def_ok = (it.def >= min && it.def <= max) || it.def == 0.0;
                        assert!(min < max && step > 0.0 && def_ok, "{}", it.key);
                    }
                    Kind::Choice(list) => {
                        assert!(list.iter().any(|c| c.1 == it.def), "{}", it.key);
                        // Every word it writes is read back as the same choice.
                        for c in list {
                            assert_eq!(parse_word(it, &file_word(it, c.1)), Some(c.1));
                        }
                    }
                    _ => {}
                }
            }
            // No two rows of a page with the same name.
            for (i, it) in p.rows.iter().enumerate() {
                assert!(!p.rows[..i].iter().any(|o| o.label == it.label));
            }
        }
    }

    #[test]
    fn nothing_is_in_the_menu_twice() {
        let mut keys: Vec<&str> = Vec::new();
        let mut ways_in = alloc::vec![0u8; PAGES.len()];
        for it in all_rows() {
            match it.kind {
                Kind::Page(n) => {
                    ways_in[n as usize] += 1;
                    // The page's title is the name of the row that opens it.
                    assert_eq!(page_title(n), it.label);
                }
                Kind::Act(_) => {}
                _ => {
                    for k in keys_of(it) {
                        assert!(!keys.contains(&k), "{k} has two rows");
                        keys.push(k);
                    }
                }
            }
        }
        // One row opens each page; none opens the first.
        assert_eq!(ways_in[0], 0);
        assert!(ways_in[1..].iter().all(|n| *n == 1), "{ways_in:?}");
        // A page that is not there is the first one.
        assert_eq!(page_title(PAGES.len() as u8), page_title(0));
    }

    #[test]
    fn what_is_changed_in_play_is_near() {
        // Recenter is next to the row the menu opens on, not on it; Exit game is the last one.
        let main = page_items(0);
        assert_eq!(main[0].kind, Kind::Act(Act::Vr));
        assert_eq!(main[1].kind, Kind::Act(Act::Recenter));
        assert_eq!(main[2].key, "control_mode");
        assert_eq!(main[main.len() - 1].kind, Kind::Act(Act::Exit));
        // The settings changed most are one page away.
        for (page, keys) in [
            (
                PICTURE,
                &["stereo_strength", "stereo_far_depth", "stereo_smooth"][..],
            ),
            (FOOT, &["camera", "body_with_view"][..]),
            (VEHICLES, &["veh_camera", "veh_eye_up", "veh_ride"][..]),
        ] {
            assert!(main.iter().any(|i| i.kind == Kind::Page(page)));
            for k in keys {
                assert!(page_items(page).iter().any(|i| i.key == *k), "{k}");
            }
        }
    }

    #[test]
    fn exit_needs_a_second_press_a_moment_later() {
        assert!(!exits(None, 5_000_000));
        assert!(!exits(Some(5_000_000), 5_000_000));
        assert!(!exits(Some(5_000_000), 5_000_000 + EXIT_WAIT_US - 1));
        assert!(exits(Some(5_000_000), 5_000_000 + EXIT_WAIT_US));
        assert!(!exits(Some(5_000_000), 4_000_000));
    }

    /// Settings that had a row once: still read from the files, and the saved ones with them.
    const WITHOUT_A_ROW: &[&str] = &[
        "no_spread",
        "hide_clothes",
        "sharp",
        "strafe",
        "turn_body",
        "turn_angle",
        "body_lean",
        "camera_lead",
        "head_position",
        "head_hide",
        "mag_drops",
        "mag_show",
        "reload_sounds",
        "gun_fingers",
        "gun_on_back",
    ];
    const HOST_WITHOUT_A_ROW: &[&str] = &["fps_lock", "delay_frames", "predict_ms"];

    #[test]
    fn every_setting_is_read_from_its_file() {
        // The code that reads the files at the start, as text: each key is named in it.
        let ours = [include_str!("lib.rs"), include_str!("vrmenu.rs")];
        let ours = ours.map(|t| t.split("#[cfg(test)]\nmod tests").next().unwrap());
        let read = |key: &str| {
            let name = alloc::format!("\"{key}\"");
            ours.iter().any(|t| {
                t.match_indices(&name).any(|(at, _)| {
                    let before = t[..at].trim_end();
                    before.ends_with("setting(") || before.ends_with("m,")
                })
            })
        };
        let host = include_str!("../../vivr_host/src/config.rs");
        for it in all_rows().filter(|i| is_setting(i)) {
            match it.src {
                // (The weapon's are in the mod's store, by weapon.)
                Src::Mod => {
                    assert!(read(it.key) || adjust::KEYS.contains(&it.key), "{}", it.key)
                }
                Src::Host => {
                    for k in keys_of(it) {
                        assert!(host.contains(&alloc::format!("\"{k}\"")), "{k}");
                    }
                }
            }
        }
        for key in WITHOUT_A_ROW {
            assert!(read(key), "{key}");
            assert!(!all_rows().any(|i| i.key == *key), "{key} has a row");
        }
        for key in HOST_WITHOUT_A_ROW {
            assert!(host.contains(&alloc::format!("\"{key}\"")), "{key}");
            assert!(!all_rows().any(|i| i.key == *key), "{key} has a row");
        }
    }

    #[test]
    fn every_row_shows_and_changes_its_setting() {
        for it in all_rows().filter(|i| is_setting(i) && i.src == Src::Mod) {
            if adjust::KEYS.contains(&it.key) {
                continue;
            }
            let mut c = crate::Config::DEFAULT;
            // Shown from outside `value_in`, or through a lock that only works in the game.
            if matches!(it.key, "menu_size" | "player_height" | "arm_length") {
                assert!(it.key == "menu_size" || change_config(&mut c, it.key, 1.5));
                continue;
            }
            let now = value_in(&c, it.key).unwrap_or_else(|| panic!("{} shows nothing", it.key));
            // Changed in `set_mod_value` itself.
            if matches!(it.key, "control_mode" | "aim_dot") {
                continue;
            }
            // A module's own switch is only set to what it is: other tests use them meanwhile.
            if set_switch(it.key, now) {
                continue;
            }
            let values: Vec<f32> = match it.kind {
                Kind::Num { min, max, .. } => alloc::vec![min, max],
                Kind::Choice(list) => list.iter().map(|x| x.1).collect(),
                _ => alloc::vec![1.0, 0.0],
            };
            for v in values {
                assert!(
                    change_config(&mut c, it.key, v),
                    "{} changes nothing",
                    it.key
                );
                assert_eq!(value_in(&c, it.key), Some(v), "{}", it.key);
            }
        }
    }

    #[test]
    fn the_light_for_tests_is_written_as_samelight_reads_it() {
        use crate::samelight::{parse_time, parse_weather};
        let time = row("test_time");
        let Kind::Choice(times) = time.kind else {
            panic!()
        };
        // Off by default, and off is the first choice; the others are times of day, and their
        // numbers are the minute of the day + 1 (what samelight.rs keeps and shows).
        assert_eq!((time.def, times[0].1), (0.0, 0.0));
        assert_eq!(parse_time(times[0].2), Some(None));
        for c in &times[1..] {
            let (h, m) = parse_time(c.2)
                .unwrap()
                .unwrap_or_else(|| panic!("{}", c.2));
            assert_eq!(c.1, (h * 60 + m + 1) as f32, "{}", c.2);
        }
        assert_eq!(times.len(), 5);
        let weather = row("test_weather");
        let Kind::Choice(kinds) = weather.kind else {
            panic!()
        };
        assert_eq!((weather.def, kinds[0].1), (0.0, 0.0));
        assert_eq!(parse_weather(kinds[0].2), Ok(None));
        for (i, c) in kinds.iter().enumerate().skip(1) {
            // A weather VIper knows, written by its own name, at its number.
            assert_eq!(parse_weather(c.2).unwrap().unwrap().1, c.2);
            assert_eq!(c.1, i as f32);
        }
        assert_eq!(kinds.len(), 4);
        // Both say what the mod cannot know.
        for it in [time, weather] {
            assert!(it.desc.contains("Turn off for missions"));
        }
        // The traffic on the same page: all of it by default (and then nothing is asked of the
        // game), each choice written as traffic.rs reads it, and none above what the launch gave.
        let traffic = row("traffic");
        let Kind::Choice(parts) = traffic.kind else {
            panic!()
        };
        assert_eq!((traffic.def, parts[0].1), (1.0, 1.0));
        for c in parts {
            assert_eq!(crate::traffic::parse(c.2), Some(c.1), "{}", c.2);
            assert!(c.1 > 0.0 && c.1 <= 1.0);
        }
        assert_eq!(parts.len(), 4);
        assert!(traffic.desc.contains("Never more than the launch gave"));
        // They are one page under Settings > Advanced > Being tested.
        for (from, to) in [(ADVANCED, TRIALS), (TRIALS, SAME_LIGHT)] {
            assert!(page_items(from).iter().any(|i| i.kind == Kind::Page(to)));
        }
    }

    #[test]
    fn views_are_written_as_third_reads_them() {
        for key in ["camera", "veh_camera", "veh_entry_view"] {
            for (v, third) in [(0.0, false), (1.0, true)] {
                assert_eq!(crate::third::parse(&file_word(row(key), v)), Some(third));
            }
        }
        let crash = row("crash_cinematic");
        assert!(matches!(crash.kind, Kind::Bool) && crash.def == 1.0);
        for (v, show) in [(0.0, false), (1.0, true)] {
            assert_eq!(crate::slowmo::parse(&file_word(crash, v)), Some(show));
        }
    }

    #[test]
    fn the_hosts_file_follows_the_mods_control_mode() {
        use crate::control::Mode;
        // Nothing said is Motion: nothing to write.
        assert_eq!(with_mode("mode = auto\n", Mode::Motion), None);
        assert_eq!(
            with_mode("control_mode = \"Gamepad\"\n", Mode::Gamepad),
            None
        );
        // Otherwise the line is added or changed in place, and nothing else.
        assert_eq!(
            with_mode("mode = auto\n", Mode::Gamepad).as_deref(),
            Some("mode = auto\ncontrol_mode = gamepad  # VR menu\n")
        );
        assert_eq!(
            with_mode("control_mode = gamepad\nwheel_hand = true\n", Mode::Motion).as_deref(),
            Some("control_mode = motion\nwheel_hand = true\n")
        );
    }

    #[test]
    fn gamepad_mode_holds_only_rows_that_are_on_or_off() {
        // A gesture held off by the mode is shown as "Off": its row must be one that can say so.
        let mut held = 0;
        for it in all_rows().filter(|i| crate::control::is_gesture(i.key)) {
            assert_eq!(it.kind, Kind::Bool, "{}", it.key);
            held += 1;
        }
        // The rows the player knows as gestures are all among them.
        assert!(held >= 15, "{held}");
        for key in ["hand_throw", "reload_only_hand", "wheel_hand", "two_hand"] {
            assert!(crate::control::is_gesture(key), "{key}");
        }
        // The mode's own row is never held, or there would be no way back.
        assert!(!crate::control::is_gesture(row("control_mode").key));
    }

    /// Every size on the page is set, to a value its row can show and the file gives back.
    #[test]
    fn the_steam_frames_view_sets_the_whole_page() {
        let sizes = VIEW_SIZE_ROWS.iter().filter(|i| !i.key.is_empty());
        assert_eq!(sizes.clone().count(), FRAME_VIEW.len());
        for it in sizes {
            let (_, v) = FRAME_VIEW.iter().find(|(k, _)| *k == it.key).unwrap();
            let back = parse_word(it, &file_word(it, *v)).unwrap();
            assert!((back - v).abs() < 1e-4, "{}: {back}", it.key);
        }
    }

    #[test]
    fn every_value_of_a_weapon_has_its_row() {
        let rows: Vec<&str> = page_items(ADJUST).iter().map(|i| i.key).collect();
        assert_eq!(rows[..6], adjust::KEYS);
        // From one end to the other in its own steps, through 0.
        let it = &page_items(ADJUST)[0];
        assert_eq!(stepped(it.kind, 0.0, 1), 0.5);
        assert_eq!(stepped(it.kind, -0.5, 1), 0.0);
        assert_eq!(shown(it, 0.0), "‹ 0.0 cm ›");
    }
}
