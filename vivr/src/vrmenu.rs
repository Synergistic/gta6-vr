//! In-game settings menu for VR (0.9.59): what used to be keys and toml lines, in a menu drawn
//! with the game's own UI (VIper's menu movie, the same look as VIper's trainer menu), usable with
//! the Quest controllers inside the headset or with the keyboard.
//!
//! **Opening it.** Ctrl+Alt+M (rebindable as `[keys] vr_menu`), or the Menu button or both
//! thumbsticks pressed in and held half a second (the host's `menu_open`, told in the VRH1 flags'
//! bits 30 and 31; the sticks need its bit 17). An Xbox pad opens and moves it the same way (left
//! stick or direction pad, A, B), with a host that tells the pad in bits 22 to 28. Open, a short
//! press of the Menu button closes it.
//!
//! **Moving in it.** Controllers: left stick up/down picks a row, left/right changes its value,
//! A chooses (on/off, opens a page), B goes back (closes on the first page). Keyboard: arrows,
//! Enter, Backspace. While the menu is open the host gives the game the controllers at rest
//! (VRG1 offset 60, see PROTOCOLO_POSE.md), so the player does not walk while choosing.
//! `menu_walk` (the default), with a direction pad in the hands: that pad alone moves in the menu,
//! with A and B, and the sticks and all the rest go on being the game's ([`is_open`]). Not on the
//! phone, nor with controllers that have no direction pad: there it is as above.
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

use crate::phonepage::{self, Page as Seen};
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
    /// Under test: one of these, the first the normal one. They are called A, B, C.
    Test {
        of: Choices,
        when: When,
    },
    /// All of reloading by hand in one row: a way of [`RELOAD_WAYS`], for the settings in [`RELOAD_KEYS`].
    Reload,
    /// Opens page n.
    Page(u8),
    /// Runs something.
    Act(Act),
}

/// When a change of what is under test shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Now,
    /// Read only when the game starts. (None on trial now is.)
    #[cfg_attr(not(test), allow(dead_code))]
    NextStart,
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
    /// The seats kept of the cars driven are forgotten (seatkeep.rs).
    ForgetSeats,
    /// As many rounds as the character can carry, for each weapon it has.
    FillAmmo,
    /// The view that suits a Steam Frame ([`FRAME_VIEW`]).
    FrameView,
    /// The sharp spot goes where the eyes look, by a dot that they look at ([`ask_line_up`]).
    LineUp,
    /// ... and back to where the headset says.
    LineUpOff,
    /// All that is under test back to its normal value.
    TestsBack,
    /// The game's own camera recorded for a while (camrec.rs); pressed again, it ends.
    Record,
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

/// Something under test ([`TESTS_ROWS`]): `of` its values, the normal one first.
const fn trial(
    label: &'static str,
    key: &'static str,
    src: Src,
    of: Choices,
    when: When,
    desc: &'static str,
) -> Item {
    Item {
        label,
        key,
        aliases: &[],
        src,
        kind: Kind::Test { of, when },
        def: of[0].1,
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
const DRIVING: u8 = 2;
const FOOT: u8 = 3;
const GESTURES: u8 = 4;
const WEAPONS: u8 = 5;
/// The page of the weapon in the hand.
const ADJUST: u8 = 6;
const SETTINGS: u8 = 7;
const RADAR_HUD: u8 = 8;
const TESTS: u8 = 9;
/// Not in [`PAGES`]: the first page on the phone when it has one tile of ours for both.
const FRONT: u8 = u8::MAX;

/// What is changed in play is one page from the first; what is set once is under "Settings". The
/// pages of the gestures and of the tests may grow, and only they may be longer than what is seen at once
/// at the "Normal" size (10). A setting that nobody changes while playing has no row: it is in the
/// settings files, and those that had one are in the launcher too (a test sees to it). What is being
/// tested has a page of its own ([`TESTS_ROWS`]) and no other row until it is settled. The phone's app
/// (phoneapp.rs) shows these same pages.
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
        title: "Driving",
        rows: DRIVING_ROWS,
    },
    Page {
        title: "On foot",
        rows: FOOT_ROWS,
    },
    Page {
        title: "Gestures",
        rows: GESTURES_ROWS,
    },
    Page {
        title: "Hands, weapons",
        rows: WEAPONS_ROWS,
    },
    Page {
        title: "Weapon in hand",
        rows: ADJUST_ROWS,
    },
    Page {
        title: "Settings",
        rows: SETTINGS_ROWS,
    },
    Page {
        title: "Radar and HUD",
        rows: RADAR_HUD_ROWS,
    },
    Page {
        title: "Tests",
        rows: TESTS_ROWS,
    },
];

const H: Src = Src::Host;
const M: Src = Src::Mod;

/// What is being tried now, and nothing else: the phone's "VR Tests", and the page "Tests" of the
/// menu on the buttons. One line is one experiment: a setting that is there already, its values (the
/// normal one first), when a change shows, and what to look at. To drop one, drop its line; to keep
/// one, move its line to the page it belongs to and make it a `pick`, `flag` or `num` (until then
/// the setting has no other row, but for those in [`SETTLED`]: a test sees to it). Each change goes
/// to the log with the time.
static TESTS_ROWS: &[Item] = &[
    trial("Head turns", "head_lead", H,
        &[("As now", 0.0, "off"), ("Turn", 2.0, "turn"), ("Place", 1.0, "place"), ("Both", 3.0, "both")], When::Now,
        "Turn: turn fast and stop, is there less black at the edge? Place: lean left and right at a railing, does it stay where it is?"),
    trial("Wider in turns", "square_turn_ms", H, &[("As now", 120.0, "120"), ("Half", 60.0, "60"), ("Off", 0.0, "0")], When::Now,
        "In a moving car turn your head right, back, left: does the picture go soft as it starts and ends? Off: black at the side?"),
    trial("Crisper in between", "move_crisp", H, &[("As before", 0.5, "0.5"), ("Crisper", 0.75, "0.75")], When::Now,
        "Needs Smoother motion. Walk slowly past leaves, signs and fences: is fine detail clearer, and does anything shimmer more?"),
    trial("Fast things close by", "move_passing", H, &[("There", 1.0, "true"), ("As before", 0.0, "false")], When::Now,
        "Needs Smoother motion. Drive fast and look out of the side window: do posts and trees close by flicker or go missing?"),
    trial("Dim into the car", "veh_third_dim", M, &[("On", 1.0, "true"), ("Off", 0.0, "false")], When::Now,
        "In third person get into a car. Is the change to first person calm with the short dim, or nicer without it?"),
    trial("View at a safe", "safe_view", M, &[("On", 1.0, "true"), ("Off", 0.0, "false")], When::Now,
        "Rob a shop and open its safe: with On, is the keypad right before you, near enough, and are your glasses out of the way?"),
    trial("WAiNK's green", "phone_aim_ready", M, &[("When ready", 1.0, "true"), ("On any car", 0.0, "false")], When::Now,
        "On foot, WAiNK open, point at a car near and far: amber until it can scan, and does RB scan it as soon as it is green?"),
    trial("Ring on offers", "offers_mark", M, &[("Off", 0.0, "false"), ("On", 1.0, "true")], When::Now,
        "Needs Guide lights (launcher). Near a shop item with a button prompt: is there a ring, and is it on the thing that the button takes?"),
    trial("Grab by hand", "grab_by_hand", M,
        &[("Open cars", 1.0, "true"), ("Every car", 2.0, "all"), ("Off", 0.0, "false")], When::Now,
        "Empty hand to a front door's handle: a ring, a buzz, close the grip: you get in. Is the ring on the handle? Every car: locked ones too."),
    trial("Touch people", "touch_people", M,
        &[("Off", 0.0, "false"), ("On", 1.0, "true"), ("Slaps are attacks", 2.0, "attack")], When::Now,
        "Empty hands, by somebody: does your hand stop at them? Push slowly, then slap with an open hand: do they move, turn, run, call the police?"),
    trial("Up and down in car", "veh_ride_travel", M,
        &[("5 cm", 0.05, "0.05"), ("3 cm", 0.03, "0.03"), ("12 cm, as before", 0.12, "0.12")], When::Now,
        "Steady ride on High or Lock, a fast bumpy road: do your eyes stay over the wheel and under the roof? Too many bumps with 3 cm?"),
    trial("Calm seat", "veh_calm_view", M, &[("On", 1.0, "true"), ("Off", 0.0, "false")], When::Now,
        "Drive a van over rough ground, hit something, tip it over: with On, does your view stay calm and level? Too stiff?"),
    trial("Calm falls", "fall_calm", M, &[("On", 1.0, "true"), ("Off", 0.0, "false")], When::Now,
        "Get knocked down, tackled, or roll down stairs: with On, do your eyes go down calmly, not up and down? Ever under the floor?"),
    trial("Clear when winded", "no_breathless_blur", M, &[("On", 1.0, "true"), ("Off", 0.0, "false")], When::Now,
        "On foot, sprint until your stamina is gone: with On, do the picture's edge and its colours stay clear?"),
    trial("Far trees", "detail_distance", M,
        &[("As now", 0.0, "0"), ("1.0", 1.0, "1.0"), ("1.3", 1.3, "1.3"), ("1.6", 1.6, "1.6")], When::Now,
        "Sprint down a road with palms: do they turn from dark balls into leaves further away, and is it slower? Any holes or missing things?"),
    act("Record the camera", Act::Record,
        "Close the menu: VR goes off and the game's own camera is recorded for 90 s. Then VR comes on again. Press again to end it."),
    act("All back to normal", Act::TestsBack,
        "Puts the rows here back to A, but for Head turns, which you choose by feel."),
];

/// Of those on trial, the settings that the player chooses in the settled menu too: each has its row
/// there, and "All back to normal" leaves them as they are. (None now.)
const SETTLED: &[&str] = &[];
/// And those that are a matter of each player's eyes and hands: they have no other row yet, but what was
/// chosen stays too.
const BY_FEEL: &[&str] = &["head_lead"];

/// The phone's one tile of ours asks for either.
static FRONT_ROWS: &[Item] = &[
    page("Menu", 0, "The VR settings."),
    page("Tests", TESTS, "Only what is being tried now."),
];

/// First or third person, as third.rs reads it.
const VIEWS: Choices = &[
    ("First person", 0.0, "first"),
    ("Third person", 1.0, "third"),
];

/// It has no row to close the menu: B does that here (and what opened it does anywhere). Recenter does
/// something at once, so it is not the row the menu opens on. Exit game is the last row and asks twice ([`exits`]).
static MAIN_ROWS: &[Item] = &[
    act("VR on", Act::Vr,
        "Turns VR on or off. In a cutscene it waits and comes on after it; choose it again to cancel."),
    act("Recenter", Act::Recenter,
        "Sit or stand as you play, look straight ahead and press A: that way is now ahead."),
    page("Picture", PICTURE, "3D depth, smoother motion, and how sharp and how wide the game draws."),
    page("Driving", DRIVING, "Your seat, a steadier ride, calmer steering, first or third person."),
    page("On foot", FOOT, "First or third person, turning and walking."),
    page("Gestures", GESTURES, "What you do by hand: steer, reload, throw, hit, climb, doors, keys and wires."),
    page("Hands, weapons", WEAPONS, "How each weapon sits in your hand, the aim dot, how much of your body you see."),
    page("Settings", SETTINGS, "Controls, radar and HUD, your size, time and weather, and ammo."),
    page("Tests", TESTS, "What is being tried now: one press changes between A and B."),
    act("Exit game", Act::Exit, "Closes the game as it is, so save first. Press A, and a moment later A again."),
];

static PICTURE_ROWS: &[Item] = &[
    flag("3D depth", "stereo", H, true, "Each eye sees its own picture. Off: the same flat picture in both."),
    num("Depth strength", "stereo_strength", H, (0.0, 3.0, 0.1, 1), "", 0.4,
        "How deep the 3D looks. 0 is flat, 1 is as in real life. Needs 3D depth."),
    pick("Smoother motion", "move_between", H,
        &[("Off", 0.0, "false"), ("World", 1.0, "true"), ("All", 2.0, "all"), ("Wait in cars", 3.0, "wait"), ("Wait always", 4.0, "wait_always")], 4.0,
        "Fills in between the game's pictures. World: not your arms and the cabin. Wait: surer, a little late. Needs 3D depth."),
    // (In the file the box's width, 0.3 to 0.7: another one reads as On and stays until this is changed.)
    pick("Sharp middle", "dlss_center", H, &[("Off", 0.0, "0"), ("On", 0.5, "0.5")], 0.0,
        "Full detail only in one part of the picture, and less at the edges: less work for the graphics card."),
    act("Line up sharp spot", Act::LineUp,
        "Needs Sharp middle. Sharp beside where you look? Press, then look at the dot straight ahead until a message comes (2 to 7 s)."),
    act("Undo lining up", Act::LineUpOff,
        "Needs Sharp middle. The sharp spot is again exactly where the headset says that you look."),
    num("Width of the view", "square_margin", H, (0.50, 1.50, 0.02, 2), "x", 1.2,
        "How wide the game draws: 1.00 is what your eyes see. Lower is sharper, but under 1.00 the sides are black."),
    // (Three decimals: a value set by hand, such as 0.933, is shown as it is.)
    num("Height of the view", "fov_margin", H, (0.80, 1.50, 0.005, 3), "x", 1.10,
        "How high the game draws: 1.00 is what your eyes see. Lower is sharper, but black shows above and below."),
    act("Steam Frame defaults", Act::FrameView,
        "What was found best in a Steam Frame: width, height and top with no black in sight, and sharp where you look."),
];

/// What was found in a Steam Frame, step by step, by what its player could see: the size of the view,
/// and the sharp part where the eyes look. Here and not in the defaults: in another headset that size
/// shows black at the edges, and where the eyes are not seen the sharp part would stay straight ahead.
/// (Two of them have no row: they are written as the host's file takes them.)
const FRAME_VIEW: [(&str, &str); 5] = [
    ("dlss_center", "0.5"),
    ("dlss_center_follow", "eyes"),
    ("square_margin", "0.76"),
    ("fov_margin", "0.925"),
    ("view_top", "0.60"),
];

static FOOT_ROWS: &[Item] = &[
    pick("Camera on foot", "camera", M, VIEWS, 0.0,
        "Third person: you see your character from behind and play with the buttons."),
    pick("Turn", "snap_turn", M,
        &[("Smooth", 0.0, "0"), ("15°", 15.0, "15"), ("30°", 30.0, "30"), ("45°", 45.0, "45"), ("60°", 60.0, "60"), ("90°", 90.0, "90")],
        0.0,
        "How the right stick turns you. Turning in steps can help against motion sickness."),
    pick("Turn speed", "turn_rate", M,
        &[("Slow", 60.0, "60"), ("Medium", 100.0, "100"), ("Fast", 150.0, "150"), ("Game's own", 0.0, "0")],
        crate::rate::DEFAULT,
        "How fast you turn on foot, with Turn on Smooth. Slower is easier on the stomach. Aiming, the game's own."),
    pick("Body follows view", "body_with_view", M,
        &[("Off", 2.0, "false"), ("On", 1.0, "true"), ("Gamepad only", 0.0, "auto")], 0.0,
        "You walk where you look at once, also with empty hands. Gamepad only: on when Controls is Gamepad."),
];

/// What is changed while driving. (The view getting in and out, the hands on the wheel, the seats kept: the
/// launcher.)
static DRIVING_ROWS: &[Item] = &[
    num("Seat height", "veh_eye_up", M, (-0.30, 0.20, 0.01, 2), "m", 0.02,
        "How high your eyes sit, added to the height that your car's steering wheel gives: 0 is the same in every car."),
    num("Seat forward", "veh_eye_forward", M, (-0.10, 0.30, 0.01, 2), "m", 0.10,
        "How far forward your eyes sit. More is nearer the windscreen."),
    pick("Steady ride", "veh_ride", M,
        &[("Off", 0.0, "off"), ("Low", 1.0, "low"), ("Medium", 2.0, "medium"), ("High", 3.0, "high"), ("Lock", 4.0, "lock")], 3.0,
        "Keeps the shaking of a bumpy road out of your view; hills are still felt. Lock: your view is always level, on hills too."),
    pick("Calm steering", "steer_calm", H,
        &[("Off", 0.0, "off"), ("Low", 1.0, "low"), ("Medium", 2.0, "medium"), ("High", 3.0, "high")], 2.0,
        "The stick turns the wheel more gently: small pushes do less, and it takes a moment to full lock."),
    pick("Camera in vehicles", "veh_camera", M, VIEWS, 0.0,
        "Third person: you see the vehicle from behind and your hands do nothing."),
    act("Forget seats", Act::ForgetSeats,
        "If a seat came out wrong: forgets all it remembers. Each car is measured anew the next time you get in."),
];

/// What is set once, and what is for the whole game.
static SETTINGS_ROWS: &[Item] = &[
    pick("Controls", "control_mode", M, &[("Motion", 0.0, "motion"), ("Gamepad", 1.0, "gamepad")], 0.0,
        "Motion: your hands play. Gamepad: the game's own buttons, on these controllers or a gamepad, and no hand gestures."),
    page("Radar and HUD", RADAR_HUD, "Where the game's HUD floats, how big and bright, and where the radar is."),
    act("Calibrate", Act::Calibrate,
        "Press A, then stand straight with your arms out to the sides for 4 seconds. Sets your height and your arms."),
    flag("Play seated", "seated", M, false,
        "Sit up straight, then turn it on: your character stands while you sit."),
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
    // (samelight.rs. The numbers: the minute of the day + 1, and the weather's kind. A time or a
    // weather of the file that is not one of these is shown as the nearest and stays until changed.)
    pick("Time of day", "test_time", M,
        &[("Runs", 0.0, "off"), ("Morning", 541.0, "09:00"), ("Noon", 721.0, "12:00"),
            ("Evening", 1111.0, "18:30"), ("Night", 1381.0, "23:00")], 0.0,
        "Stops the clock at 09:00, 12:00, 18:30 or 23:00, at every launch too. Runs: it goes on by itself. Choose Runs for missions."),
    pick("Weather", "test_weather", M,
        &[("Changes", 0.0, "off"), ("Clear", 1.0, "Clear"), ("Overcast", 2.0, "Overcast"), ("Rain", 3.0, "Rain")], 0.0,
        "Holds one weather, at every launch too. Changes: it goes on by itself. Choose Changes for missions."),
    act(
        "Fill up ammo",
        Act::FillAmmo,
        "As many rounds as you can carry, for every weapon you have.",
    ),
];

/// Where the HUD's panel floats. (Where on the dash the radar sits is in the launcher.)
static RADAR_HUD_ROWS: &[Item] = &[
    num(
        "HUD distance",
        "ui_distance",
        H,
        (0.4, 5.0, 0.05, 2),
        "m",
        1.5,
        "How far away the panel floats.",
    ),
    num(
        "HUD size",
        "ui_width",
        H,
        (0.2, 6.0, 0.05, 2),
        "m",
        1.4,
        "How wide the panel is.",
    ),
    num(
        "HUD height",
        "ui_height",
        H,
        (-2.0, 2.0, 0.05, 2),
        "m",
        -0.05,
        "How far above your eyes the panel is. Negative is below.",
    ),
    num(
        "HUD brightness",
        "ui_brightness",
        H,
        (0.2, 3.0, 0.05, 2),
        "",
        1.0,
        "How bright the panel is.",
    ),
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
        "In a vehicle the radar sits on the dash like a GPS. The launcher (GTA6-VR.exe) places it.",
    ),
];

/// What "Calibrate" writes (`calibration_done`). They have no row: the launcher fine-tunes them.
static MEASURES: &[Item] = &[
    num(
        "Height",
        "player_height",
        M,
        (1.20, 2.30, 0.01, 2),
        "m",
        0.0,
        "How tall you are.",
    ),
    num(
        "Arm length",
        "arm_length",
        M,
        (0.40, 0.90, 0.01, 2),
        "m",
        0.0,
        "From your shoulder to your wrist.",
    ),
];

static WEAPONS_ROWS: &[Item] = &[
    page(
        "Weapon in hand",
        ADJUST,
        "Move and turn the weapon you hold until it sits right. Each one keeps its own.",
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
        "How much steadier a long gun is in both hands. Needs Two-handed weapons.",
    ),
    flag(
        "Aim dot",
        "aim_dot",
        M,
        true,
        "A dot where the bullet from the gun in your hand will hit.",
    ),
    pick("Body shown", "body_shown", M,
        &[("No body", 0.0, "none"), ("Hands only", 1.0, "hands"), ("Hands and forearms", 5.0, "forearms"), ("Arms only", 2.0, "arms"), ("Torso and arms", 3.0, "torso"), ("Full body", 4.0, "full")],
        1.0,
        "How much of your character you see, for your eyes alone: you stay dressed."),
    flag(
        "Hands at real size",
        "drawn_size",
        M,
        true,
        "Puts your character's hands right on your controllers. Off: they can be 2 to 4 cm away from them.",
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

/// What the hands do themselves, in a vehicle and on foot; nothing with Controls on Gamepad.
static GESTURES_ROWS: &[Item] = &[
    flag("Steer by hand", "wheel_hand", H, true,
        "Hold the right grip closed at the steering wheel and turn it with your hand."),
    flag("Grip frees a hand", "arms_in_vehicle", M, true,
        "In a vehicle a short press of a grip lets that hand follow its controller; another puts it back on the wheel. Weapons: the left bumper."),
    Item {
        kind: Kind::Reload,
        ..num("Reload by hand", "reload_only_hand", M, (0.0, 2.0, 1.0, 0), "", 1.0,
            "Magazine, slide, bolt, pump, shells. Both: the game reloads for you too. Off: only the game. Mixed: one press sets them all alike.")
    },
    flag("Key by hand", "key_by_hand", M, false,
        "Copying a car's key with your phone: move the phone in your hand round the lock. Off: with the right stick."),
    flag("Wires by hand", "wires_by_hand", M, false,
        "Hotwiring: take the red and the green wire with your grips, hold the ends together. Needs Grip frees a hand. Off: with the sticks."),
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
    flag("Aim WAiNK by hand", "phone_aim", M, true,
        "On foot, the phone's car scanner takes the car your hand points at, not the one you look at."),
];

/// The settings of "Reload by hand": whether the hand reloads at all, whether the game no longer does, and
/// what the hand has to do on each kind of gun. What is only seen or heard meanwhile (`mag_drops`,
/// `mag_show`, `reload_sounds`) is not among them.
const RELOAD_KEYS: [&str; 7] = [
    "reload_hand",
    "reload_only_hand",
    "rack_slide",
    "pull_bolt",
    "pump_shots",
    "loose_rounds",
    "break_open",
];

/// The ways the row goes through. "Both" is how the mod comes.
const RELOAD_WAYS: [&str; 3] = ["Off", "Both", "Only by hand"];

/// Added to a way: the settings are not all as it has them (set one by one in the files or in the launcher).
const RELOAD_MIXED: f32 = 0.25;

/// What a setting is in a way.
fn reload_wants(way: f32, key: &str) -> bool {
    way > if key == "reload_only_hand" { 1.5 } else { 0.5 }
}

/// The way that the settings `on` are in, or the nearest one and [`RELOAD_MIXED`].
fn reload_way(on: impl Fn(&str) -> bool) -> f32 {
    let way = match (on("reload_hand"), on("reload_only_hand")) {
        (false, _) => 0.0,
        (true, false) => 1.0,
        (true, true) => 2.0,
    };
    if RELOAD_KEYS.iter().all(|k| on(k) == reload_wants(way, k)) {
        way
    } else {
        way + RELOAD_MIXED
    }
}

fn page_items(n: u8) -> &'static [Item] {
    if n == FRONT {
        return FRONT_ROWS;
    }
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
        Kind::Test { of, .. } => match test_at(of, v) {
            Some(i) => of[(i as i32 + dir).clamp(0, of.len() as i32 - 1) as usize].1,
            None => of[0].1,
        },
        // Mixed: first all alike, in the way it is nearest to.
        Kind::Reload if v != libm::floorf(v) => libm::floorf(v),
        Kind::Reload => (v + dir as f32).clamp(0.0, RELOAD_WAYS.len() as f32 - 1.0),
        Kind::Page(_) | Kind::Act(_) => v,
    }
}

/// Which of a test's values `v` is; `None`: another one, set by hand.
fn test_at(of: Choices, v: f32) -> Option<usize> {
    of.iter().position(|c| (c.1 - v).abs() < 1e-3)
}

/// The value one press of A changes to: the next one, and the first after the last.
fn swapped(of: Choices, v: f32) -> f32 {
    of[test_at(of, v).map_or(0, |i| (i + 1) % of.len())].1
}

/// A test's value in words: "B: Right".
fn test_name(of: Choices, v: f32) -> String {
    match test_at(of, v) {
        Some(i) => alloc::format!("{}: {}", (b'A' + i as u8) as char, of[i].0),
        None => alloc::format!("other: {v}"),
    }
}

/// What a test's row shows: what is on, and if that is not what the game runs with (`runs`), both.
fn test_shown(of: Choices, v: f32, runs: f32) -> String {
    let now = test_name(of, v);
    if (v - runs).abs() < 1e-3 {
        now
    } else {
        alloc::format!("{} now, {now} next start", test_name(of, runs))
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
        Kind::Reload => {
            let way = (v.max(0.0) as usize).min(RELOAD_WAYS.len() - 1);
            let mixed = v > way as f32;
            let left = if way > 0 || mixed { "‹ " } else { "  " };
            let right = if way + 1 < RELOAD_WAYS.len() || mixed {
                " ›"
            } else {
                "  "
            };
            let more = if mixed { ", mixed" } else { "" };
            alloc::format!("{left}{}{more}{right}", RELOAD_WAYS[way])
        }
        _ => String::new(),
    }
}

/// The value as the file takes it.
fn file_word(item: &Item, v: f32) -> String {
    match item.kind {
        Kind::Num { dec, .. } => fmt_num(v, dec, false),
        Kind::Bool => String::from(if v > 0.5 { "true" } else { "false" }),
        Kind::Choice(list) | Kind::Test { of: list, .. } => {
            String::from(list[choice_index(list, v)].2)
        }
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
        Kind::Choice(list) | Kind::Test { of: list, .. } => list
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

/// The value of the row "VR on" while VR waits for the game to allow it (vron.rs).
const VR_WAITING: &str = "waiting";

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
    /// What opens the menu is held: both thumbsticks pressed in, or the Menu button.
    combo: bool,
    /// The Menu button, which also closes the menu as it is pressed.
    button: bool,
    /// The host's word that the Menu button was held for the menu ([`PAD_HELD`]).
    held: bool,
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
    /// The menu is on the phone: a short press of the Menu button does nothing there.
    phone: bool,
    /// The game has the sticks meanwhile (`menu_walk`).
    walks: bool,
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
                button: false,
                held: false,
            },
            dir_since: 0,
            dir_fired: 0,
            combo_since: None,
            combo_fired: false,
            phone: false,
            walks: false,
            queue: Vec::new(),
        }
    }

    fn push(&mut self, n: Nav) {
        if self.queue.len() < QUEUE_MAX {
            self.queue.push(n);
        }
    }

    /// Whether the menu is on the phone. What is held as it comes there (the A that opened it) is
    /// not for the menu until it is let go.
    fn place(&mut self, phone: bool, h: Held, now: u64) {
        if phone && !self.phone {
            self.last = h;
            (self.dir_since, self.dir_fired) = (now, now);
        }
        self.phone = phone;
    }

    /// Whether the game has the sticks while the menu is open. What is held as that begins is not for the
    /// menu until it is let go: the player runs (A), and a real pad's stick is told as a direction
    /// until the host has seen that it is the game's.
    fn walk(&mut self, walks: bool, h: Held, now: u64) {
        if walks && !self.walks {
            self.last = h;
            (self.dir_since, self.dir_fired) = (now, now);
        }
        self.walks = walks;
    }

    /// One look at what is held, at `now` (us). `open`: the menu takes the other inputs.
    fn feed(&mut self, h: Held, now: u64, open: bool) {
        // Open, the Menu button closes it at once (and does not open it again, held on).
        let closes = open && !self.phone && h.button && !self.last.button;
        if closes {
            self.push(Nav::Toggle);
        }
        // The host's word that the button was held: it opens, once. (Two of them while the game
        // loads and nothing takes them from here are one menu, not one opened and closed.)
        if h.held && !self.last.held && !open && !self.queue.contains(&Nav::Toggle) {
            self.push(Nav::Toggle);
        }
        // The combination opens and closes, once per hold.
        if h.combo {
            let since = *self.combo_since.get_or_insert(now);
            self.combo_fired |= closes;
            if !self.combo_fired && now.saturating_sub(since) >= COMBO_US {
                self.combo_fired = true;
                self.push(Nav::Toggle);
            }
        } else {
            self.combo_since = None;
            self.combo_fired = false;
        }
        if !open || h.combo || h.button {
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

// The menu on the phone (phoneapp.rs draws it there).
/// It is there, or asked to be.
static ON_PHONE: AtomicBool = AtomicBool::new(false);
/// What the phone asks for: nothing, a page to open (plus 1), or [`PHONE_CLOSE`].
static PHONE_ASK: AtomicU32 = AtomicU32::new(0);
const PHONE_CLOSE: u32 = u32::MAX;
/// The page as it is to be drawn there.
static PHONE_PAGE: Locked<Option<Seen>> = Locked::new(None);

/// A way into the menu from the phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Door {
    /// The settled menu.
    Menu,
    /// Only what is being tried now.
    Tests,
    /// A page that asks for one of the two.
    Both,
}

/// Opens the menu on the phone instead of over the view; its first page is the way out.
pub(crate) fn phone_open(door: Door) {
    let page = match door {
        Door::Menu => 0,
        Door::Tests => TESTS,
        Door::Both => FRONT,
    };
    ON_PHONE.store(true, Ordering::Relaxed);
    PHONE_ASK.store(u32::from(page) + 1, Ordering::Release);
}

/// Closes it there.
pub(crate) fn phone_close() {
    PHONE_ASK.store(PHONE_CLOSE, Ordering::Release);
}

/// Whether it is there still (the player leaves it with B).
pub(crate) fn on_phone() -> bool {
    ON_PHONE.load(Ordering::Relaxed)
}

/// The page to draw there.
pub(crate) fn phone_page() -> Option<Seen> {
    PHONE_PAGE.with(|p| p.clone()).flatten()
}

/// Whether the host is there, to keep the pad from the game while the menu is open.
pub(crate) fn has_host() -> bool {
    let g = GAME_BLOCK.load(Ordering::Relaxed);
    g != 0 && rd32(g, 0) == GAME_MAGIC && OWN_MENU.load(Ordering::Relaxed)
}

// The controllers' block (VRH1, read only) and the game block (VRG1, offset 60 written).
const HANDS_NAME: &str = "Local\\ViperVrHands";
const HANDS_MAGIC: u32 = 0x3148_5256;
const GAME_NAME: &str = "Local\\ViperVrGame";
const GAME_MAGIC: u32 = 0x3147_5256;
/// VRH1 flags: the right stick at 112 (bit 16), the buttons at hand+36 (bit 17), the left stick at
/// 120 (bit 18).
const HANDS_RIGHT_STICK: u32 = 1 << 16;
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
/// The Menu button is held, a real pad's or the controllers', and opens the menu (`menu_open`).
const PAD_MENU: u32 = 1 << 30;
/// Both sticks do not open it (`menu_open = "button"`): a real pad's nor the controllers'.
const PAD_NO_STICKS: u32 = 1 << 31;
/// (VRH1 version 2) The Menu button was held for this menu, and the game gets nothing of the press:
/// the host alone times it, so that a press let go at about half a second is never the game's pause
/// and this menu's both (nor nobody's). With an older host it is timed here.
const PAD_HELD: u32 = 1 << 7;
const HANDS_TELL_HELD: u32 = 2;
/// What is in the player's hands has a direction pad: the Steam Frame's controllers, or a real pad
/// alone. Not Touch controllers (nor the Steam Frame's taken for them); an older host never says it.
const PAD_DPAD: u32 = 1 << 6;
const PAD_ALL: u32 = 0x7F << 22 | PAD_MENU | PAD_NO_STICKS | PAD_HELD | PAD_DPAD;
/// It is taken to be there for this long after it was last told (ms): one look at the block that
/// did not come off must not have the hands let go of what they hold.
const DPAD_KEPT_MS: u32 = 300;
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

/// The host's setting with what lining up found: degrees right and up. It has no row that shows it.
const EYES_OFFSET: &str = "dlss_center_eyes_offset";
/// The host tells how lining up went after about two seconds; longer than this (us), and it does not.
const LINE_UP_MOST_US: u64 = 9_000_000;

/// Asks the host to show the dot and read the eyes (its export `vivr_host_line_up`, host 0.5.136; lineup.rs
/// there). `None`: no such host; `Some(false)`: its sharp part does not follow the eyes.
fn ask_line_up() -> Option<bool> {
    // SAFETY: looks an export up in a loaded DLL; the host's takes nothing and returns at once.
    unsafe {
        let p = viper::host::resolve_proc("vivr_host.dll", "vivr_host_line_up")?;
        let f: unsafe extern "system" fn() -> u32 = core::mem::transmute(p);
        Some(f() != 0)
    }
}

/// How it went (the host's `vivr_host_lined_up`), and what it found.
fn lined_up() -> (u32, [f32; 2]) {
    let mut by = [0.0f32; 2];
    // SAFETY: as above; the host's writes two numbers, or none.
    let how = unsafe {
        match viper::host::resolve_proc("vivr_host.dll", "vivr_host_lined_up") {
            Some(p) => {
                let f: unsafe extern "system" fn(*mut f32) -> u32 = core::mem::transmute(p);
                f(by.as_mut_ptr())
            }
            None => 0,
        }
    };
    (how, by)
}

/// The setting as the file has it.
fn offset_word(by: [f32; 2]) -> String {
    if by == [0.0; 2] {
        return String::from("0");
    }
    alloc::format!("\"{:.1} {:.1}\"", by[0], by[1])
}

/// What the player is told of how it went, and whether what it found is to be kept. `None`: not ended yet.
fn line_up_told(how: u32, waited_us: u64) -> Option<(&'static str, bool)> {
    Some(match how {
        1 if waited_us < LINE_UP_MOST_US => return None,
        2 => ("VR: the sharp spot is lined up", true),
        3 => (
            "VR: lined up as far as it goes; seat the headset again",
            true,
        ),
        4 => (
            "VR: not lined up: keep looking at the dot, try again",
            false,
        ),
        5 => (
            "VR: not lined up: the headset does not see your eyes",
            false,
        ),
        _ => ("VR: not lined up: no dot could be shown", false),
    })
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

/// The controllers' buttons and sticks (left, right), if the host publishes them.
fn controllers() -> Option<([u32; 2], [[f32; 2]; 2])> {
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
        let stick = [120, 112].map(|at| [at, at + 4].map(|at| f32::from_bits(rd32(base, at))));
        core::sync::atomic::fence(Ordering::Acquire);
        if rd32(base, 8) != s1 {
            continue;
        }
        if flags & HANDS_BUTTONS == 0 {
            return None;
        }
        let told = [HANDS_LEFT_STICK, HANDS_RIGHT_STICK];
        let sticks = core::array::from_fn(|i| {
            if flags & told[i] != 0 && stick[i].iter().all(|v| v.is_finite()) {
                stick[i]
            } else {
                [0.0, 0.0]
            }
        });
        return Some((b, sticks));
    }
    None
}

/// The host times the Menu button's hold and tells it ([`PAD_HELD`]).
fn host_times_it() -> bool {
    let base = HANDS.load(Ordering::Relaxed);
    base != 0 && rd32(base, 0) == HANDS_MAGIC && rd32(base, 4) >= HANDS_TELL_HELD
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

/// (`menu_walk`) The game keeps the sticks and the rest while the menu is open.
static MENU_WALK: AtomicBool = AtomicBool::new(true);
/// It can now: the setting is on, there is a direction pad, and the game's own menu is not open.
/// Known before the menu opens, so that nothing stops for a moment as it does.
static CAN_WALK: AtomicBool = AtomicBool::new(false);
/// When a direction pad was last told (ms, never 0 once it was).
static DPAD_MS: AtomicU32 = AtomicU32::new(0);
/// The controllers' B is the menu's: pressed in it, and not let go since.
static HAS_B: AtomicBool = AtomicBool::new(false);

/// The VR menu is open and has the controllers: the game gets none of them, and what the hands and
/// the sticks do here waits. With `menu_walk` the menu only takes the direction pad, A and B, and this
/// says no: all that goes on. For whether it is on the screen at all: [`on_screen`].
pub(crate) fn is_open() -> bool {
    takes_all(
        OPEN.load(Ordering::Relaxed),
        CAN_WALK.load(Ordering::Relaxed),
        on_phone(),
    )
}

fn takes_all(open: bool, can_walk: bool, phone: bool) -> bool {
    open && (phone || !can_walk)
}

/// The VR menu is open, whoever has the controllers.
pub(crate) fn on_screen() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// B is the menu's, not the game's crouch.
pub(crate) fn has_b() -> bool {
    HAS_B.load(Ordering::Relaxed)
}

/// Whether a direction pad is there, from when it was last told.
fn dpad_there(told_ms: u32, now_ms: u32) -> bool {
    told_ms != 0 && now_ms.wrapping_sub(told_ms) < DPAD_KEPT_MS
}

/// What the player presses now on the controllers or on a real pad, for who only looks
/// (phonewatch.rs): 1 A, 2 B, 4 up, 8 down, 16 left, 32 right (the direction pad or the left
/// stick), 64 Menu (not told with `menu_open = "sticks"`).
pub(crate) fn pressed(now_us: u64) -> u32 {
    let p = real_pad(now_us);
    let mut on = [
        p & PAD_SELECT != 0,
        p & PAD_BACK != 0,
        p & PAD_UP != 0,
        p & PAD_DOWN != 0,
        p & PAD_LEFT != 0,
        p & PAD_RIGHT != 0,
        p & PAD_MENU != 0,
    ];
    if let Some((b, [stick, _])) = controllers() {
        on[0] |= b[1] & BTN_FACE_LOW != 0;
        on[1] |= b[1] & BTN_FACE_HIGH != 0;
        on[2] |= stick[1] > STICK_ON || b[0] & BTN_DPAD_UP != 0;
        on[3] |= stick[1] < -STICK_ON || b[0] & BTN_DPAD_DOWN != 0;
        on[4] |= stick[0] < -STICK_ON || b[0] & BTN_DPAD_LEFT != 0;
        on[5] |= stick[0] > STICK_ON || b[0] & BTN_DPAD_RIGHT != 0;
    }
    on.iter()
        .enumerate()
        .fold(0, |bits, (i, on)| bits | u32::from(*on) << i)
}

/// Every hook call (any thread): reads the keyboard and the controllers and queues what the menu
/// is to do; while the menu is open, tells the host to keep the pad from the game.
pub(crate) fn on_hook_call(now_us: u64) {
    open_blocks(now_us);
    let open = OPEN.load(Ordering::Relaxed);
    let phone = open && on_phone();
    let mut h = Held::default();
    // A real pad (told by the host apart from the controllers, and also without them), and by what
    // the menu opens.
    let p = real_pad(now_us);
    let now_ms = ((now_us / 1000) as u32) | 1;
    if p & PAD_DPAD != 0 {
        DPAD_MS.store(now_ms, Ordering::Relaxed);
    }
    let can = MENU_WALK.load(Ordering::Relaxed)
        && dpad_there(DPAD_MS.load(Ordering::Relaxed), now_ms)
        && !crate::viewport::paused();
    CAN_WALK.store(can, Ordering::Relaxed);
    let walks = open && !takes_all(open, can, phone);
    // (Closed, it stays as it was: the host takes the menu for open a moment longer, and the sticks
    // would stop for that.)
    if open {
        crate::viewport::set_menu_walks(walks);
    }
    let mut b_down = false;
    // (Never over the game's own menu or map: a press there is the game's.)
    let may = open || OWN_MENU.load(Ordering::Relaxed) && !crate::viewport::paused();
    let sticks = may && p & PAD_NO_STICKS == 0;
    h.button = may && p & PAD_MENU != 0;
    h.held = may && p & PAD_HELD != 0;
    if let Some((b, [left, right])) = controllers() {
        // (The phone is worked with the right stick too, as the game's own apps are.)
        let far = |s: [f32; 2]| s[0].abs().max(s[1].abs());
        let stick = if phone && far(right) > far(left) {
            right
        } else {
            left
        };
        // (`menu_walk`: the stick is the game's.)
        let stick = if walks { [0.0; 2] } else { stick };
        b_down = b[1] & BTN_FACE_HIGH != 0;
        h.combo = b[0] & BTN_STICK != 0 && b[1] & BTN_STICK != 0 && sticks;
        if open {
            h.select = b[1] & BTN_FACE_LOW != 0;
            h.back = b[1] & BTN_FACE_HIGH != 0;
            h.up = stick[1] > STICK_ON || b[0] & BTN_DPAD_UP != 0;
            h.down = stick[1] < -STICK_ON || b[0] & BTN_DPAD_DOWN != 0;
            h.left = stick[0] < -STICK_ON || b[0] & BTN_DPAD_LEFT != 0;
            h.right = stick[0] > STICK_ON || b[0] & BTN_DPAD_RIGHT != 0;
        }
    }
    HAS_B.store(
        b_down && (open || HAS_B.load(Ordering::Relaxed)),
        Ordering::Relaxed,
    );
    // (On the phone the menu is open for the host, which times no hold then: the one that takes it
    // from there to the view is timed here.)
    h.combo |= h.button && (phone || !host_times_it());
    if p != 0 {
        h.combo |= p & PAD_BOTH != 0 && sticks;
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
    let _ = INPUT.try_with(thread, |i| {
        i.place(phone, h, now_us);
        i.walk(walks, h, now_us);
        i.feed(h, now_us, open);
    });
    let g = GAME_BLOCK.load(Ordering::Relaxed);
    if g != 0 && rd32(g, 0) == GAME_MAGIC {
        // (Before VR is on nobody else tells the host of the pause, or that this menu listens.)
        let word = crate::viewport::paused_word();
        if rd32(g, crate::viewport::GAME_PAUSED) != word {
            // SAFETY: inside the host's block (64 bytes), mapped for the life of the process.
            unsafe {
                core::ptr::write_volatile((g + crate::viewport::GAME_PAUSED) as *mut u32, word)
            };
        }
        if open {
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
    let copy: CopyFileW = api!("CopyFileW" as CopyFileW);
    static BACKED_UP: AtomicBool = AtomicBool::new(false);
    if !BACKED_UP.swap(true, Ordering::Relaxed) && attributes(path) != NO_ATTRIBUTES {
        let backup = alloc::format!("{path}.antes-menu");
        // Fails (keeps the older copy) when it exists already.
        unsafe { copy(wide(path).as_ptr(), wide(&backup).as_ptr(), 1) };
    }
    swap_in(path, text)
}

/// A file of this mod's own, `name`, in the folder of the host's settings (home thread).
pub(crate) fn put_beside_host(name: &str, text: &str) -> Option<()> {
    let host = host_toml()?;
    let dir = &host[..host.rfind('\\')?];
    swap_in(&alloc::format!("{dir}\\{name}"), text)
}

fn swap_in(path: &str, text: &str) -> Option<()> {
    let create: CreateFileW = api!("CreateFileW" as CreateFileW);
    let write: WriteFile = api!("WriteFile" as WriteFile);
    let close: CloseHandle = api!("CloseHandle" as CloseHandle);
    let mv: MoveFileExW = api!("MoveFileExW" as MoveFileExW);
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

/// (seatkeep.rs) The kept seats' file goes, and what is known of them: at the next getting in, not now.
fn forget_seats(g: &Game<'_>) {
    let done = FRAME.with(|f| f.keep.forget());
    let Some(n) = done else {
        let _ = g.notify("VR: busy, press again");
        return;
    };
    let gone = g.delete_mod_file(crate::seatkeep::FILE).unwrap_or(false);
    viper::log!(
        "veh_seat_keep: {n} kept seats forgotten from the menu; the file is {}",
        if gone { "gone" } else { "NOT deleted" }
    );
    let _ = g.notify("VR: seats forgotten, each car is measured anew");
}

/// Every weapon the character has gets as many rounds as it can carry, and a full clip. Weapons that
/// share their rounds are filled once: the inventory takes them a moment later, so the second would
/// be counted as still empty.
fn fill_ammo(g: &Game<'_>) {
    let Ok(me) = g.player() else {
        return;
    };
    let mut kinds: Vec<u32> = Vec::new();
    let (mut weapons, mut failed) = (0, 0);
    for w in viper_rt::engine::weapon_items() {
        let w = viper::Weapon::from_hash(w.hash);
        if !me.has_weapon(w).unwrap_or(false) {
            continue;
        }
        let Ok(Some(kind)) = me.ammo_type(w) else {
            continue;
        };
        if !kinds.contains(&kind) {
            let done = me.max_ammo(w).and_then(|most| me.set_ammo(w, most));
            failed += u32::from(done.is_err());
            kinds.push(kind);
        }
        let _ = me.fill_clip(w);
        weapons += 1;
    }
    viper::log!(
        "vr menu: ammo filled up: {weapons} weapons, {} kinds of rounds, {failed} refused",
        kinds.len()
    );
    let _ = g.notify(match (weapons, failed) {
        (0, _) => "VR: no weapon that takes ammo",
        (_, 0) => "VR: ammo filled up",
        _ => "VR: some ammo could not be filled",
    });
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
        "veh_entry_hide" => b(c.veh_entry_hide),
        "veh_entry_arms" => b(c.veh_entry_arms),
        "veh_entry_unseen" => b(c.veh_entry_unseen),
        "arms_in_vehicle" => b(c.arms_in_vehicle),
        "veh_hands_hold" => b(c.veh_hands_hold),
        "veh_third_dim" => b(c.veh_third_dim),
        "veh_eye_wheel" => b(c.veh_eye_wheel),
        "veh_trunk_back" => c.veh_trunk_back,
        "veh_seat_keep" => b(c.veh_seat_keep),
        "veh_ride" => f32::from(c.veh_ride),
        "veh_calm_view" => b(c.veh_calm_view),
        "veh_ride_travel" => c.veh_ride_travel,
        "veh_out_dark" => b(c.veh_out_dark),
        "fall_calm" => b(c.fall_calm),
        "veh_tool_view" => f32::from(c.veh_tool_view),
        "veh_entry_view" => b(c.veh_entry_third),
        "veh_exit_unseen" => b(c.veh_exit_unseen),
        "veh_exit_turn" => c.veh_exit_turn,
        "pad_look" => b(c.pad_look),
        "body_with_view" => match c.body_with_view {
            None => 0.0,
            Some(true) => 1.0,
            Some(false) => 2.0,
        },
        "veh_camera" => b(c.veh_third),
        "crash_cinematic" => b(c.crash_show),
        "snap_turn" => c.snap_turn,
        "turn_rate" => c.turn_rate,
        "third_stick" => c.third_stick.number(),
        "third_tilt" => c.third_tilt,
        "third_turn_rate" => c.third_turn_rate,
        "body_shown" => f32::from(c.body_shown),
        "head_hide" => f32::from(c.head_hide as u8),
        "veh_eye_up" => c.veh_eye_up,
        "veh_eye_forward" => c.veh_eye_forward,
        "aim_dot" => b(crate::DOT_ON.load(Ordering::Relaxed)),
        "aim_dot_alpha" => c.aim_dot_alpha,
        "aim_dot_scale" => c.aim_dot_scale,
        "gun_kick" => crate::kick::how(),
        "reload_hand" => b(crate::reload::is_on()),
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
        "first_shot_fast" => b(crate::firstshot::on()),
        "key_by_hand" => b(crate::keyhand::on()),
        "safe_view" => b(crate::safe::on()),
        "holster_drop_failed" => b(crate::holster::drop_failed()),
        "wires_by_hand" => b(crate::wires::on()),
        "veh_tool_hands_only" => b(crate::onlyhands::on()),
        "hand_grab" => b(crate::grab::on()),
        "hand_doors" => b(crate::door::on()),
        "phone_aim" => b(crate::phoneaim::on()),
        "phone_aim_far" => b(crate::phoneaim::far_on()),
        "phone_aim_world" => b(crate::phoneaim::world()),
        "phone_aim_ready" => b(crate::phoneready::on()),
        "no_breathless_blur" => b(crate::breathless::on()),
        "offers_mark" => b(crate::offers::marks()),
        "grab_by_hand" => crate::carhandle::value(),
        "touch_people" => crate::touch::value(),
        "phone_hand_calm" => b(crate::phonehand::on()),
        "guides" => b(crate::guide::on()),
        "menu_walk" => b(MENU_WALK.load(Ordering::Relaxed)),
        "scope" => b(crate::scope::on()),
        "scope_zoom" => crate::scope::zoom(),
        "wheel_3d" => b(crate::wheel::on()),
        "scenes_3d" => b(crate::scene::on()),
        "look_back" => b(crate::lookback::on()),
        "test_time" => crate::samelight::time_value(),
        "test_weather" => crate::samelight::weather_value(),
        "traffic" => crate::traffic::value(),
        "detail_distance" => crate::detail::value(),
        "virtual_stock" => crate::stock::level() as f32,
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
        "veh_entry_hide" => c.veh_entry_hide = on,
        "veh_entry_arms" => c.veh_entry_arms = on,
        "veh_entry_unseen" => c.veh_entry_unseen = on,
        "arms_in_vehicle" => c.arms_in_vehicle = on,
        "veh_hands_hold" => c.veh_hands_hold = on,
        "veh_third_dim" => c.veh_third_dim = on,
        "veh_eye_wheel" => c.veh_eye_wheel = on,
        "veh_seat_keep" => c.veh_seat_keep = on,
        "veh_trunk_back" => c.veh_trunk_back = v.clamp(0.0, crate::TRUNK_BACK_MOST_M),
        "veh_entry_view" => c.veh_entry_third = on,
        "veh_exit_unseen" => c.veh_exit_unseen = on,
        "veh_exit_turn" => c.veh_exit_turn = v.clamp(0.0, 5.0),
        "veh_ride" => c.veh_ride = (v + 0.5).clamp(0.0, 4.0) as u8,
        "veh_calm_view" => c.veh_calm_view = on,
        "veh_ride_travel" => c.veh_ride_travel = v,
        "veh_out_dark" => c.veh_out_dark = on,
        "fall_calm" => c.fall_calm = on,
        "veh_tool_view" => c.veh_tool_view = (v + 0.5).clamp(0.0, 2.0) as u8,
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
        // (The timer looks at it on its next run: lib.rs, `tick`.)
        "crash_cinematic" => c.crash_show = on,
        "snap_turn" => c.snap_turn = v,
        "turn_rate" => c.turn_rate = v,
        "third_stick" => c.third_stick = crate::thirdstick::Mode::of(v),
        "third_turn_rate" => c.third_turn_rate = v.clamp(0.0, crate::rate::MOST),
        "third_tilt" => c.third_tilt = v.clamp(crate::orbit::TILT.0, crate::orbit::TILT.1),
        "body_shown" => {
            c.body_shown = (v.clamp(0.0, 5.0) + 0.5) as u8;
            c.hide_body = c.body_shown == crate::pose::SHOW_NONE;
        }
        "head_hide" => {
            use crate::lead::HeadHide::{Bone, Off, Parts};
            c.head_hide = [Parts, Bone, Off][((v.clamp(0.0, 2.0) + 0.5) as usize).min(2)];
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
        "reload_hand" => crate::reload::set_on(on),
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
        "scenes_3d" => crate::scene::set_on(on),
        "look_back" => crate::lookback::set_on(on),
        // (The script's next run sets the clock or the weather, or lets them go: samelight.rs.)
        "test_time" => crate::samelight::set_time_value(v),
        "test_weather" => crate::samelight::set_weather_value(v),
        // (And the next one caps the traffic, or gives the game its own back: traffic.rs.)
        "traffic" => crate::traffic::set(v),
        // (Asked of the game from the next frame on: detail.rs.)
        "detail_distance" => crate::detail::set(v),
        "virtual_stock" => crate::stock::set_level(v),
        "scope_zoom" => crate::scope::set_zoom(v),
        "guides" => crate::guide::set_on(on),
        "menu_walk" => MENU_WALK.store(on, Ordering::Relaxed),
        "hand_doors" => crate::door::set_on(on),
        "phone_aim" => crate::phoneaim::set_on(on),
        "phone_aim_far" => crate::phoneaim::set_far(on),
        "phone_aim_world" => crate::phoneaim::set_world(on),
        "phone_aim_ready" => crate::phoneready::set_on(on),
        "no_breathless_blur" => crate::breathless::set_on(on),
        "offers_mark" => crate::offers::set_mark(on),
        "grab_by_hand" => crate::carhandle::set(v),
        "touch_people" => crate::touch::set(v),
        "phone_hand_calm" => crate::phonehand::set_on(on),
        "hand_grab" => crate::grab::set_on(on),
        "chute_turns" => crate::ride::set_chute_turns(on),
        "hand_throw" => crate::throw::set_on(on),
        "first_shot_fast" => crate::firstshot::set_on(on),
        "key_by_hand" => crate::keyhand::set_on(on),
        "safe_view" => crate::safe::set_on(on),
        "holster_drop_failed" => crate::holster::set_drop_failed(on),
        "wires_by_hand" => crate::wires::set_on(on),
        "veh_tool_hands_only" => crate::onlyhands::set_on(on),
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
    shown: Option<Seen>,
    /// It is on the phone, not over the view.
    phone: bool,
    /// What the game started with, of what it reads only then.
    started: Vec<(&'static str, f32)>,
    /// The size the movie's root was last put at (`NaN`: not yet).
    placed: f32,
    /// A calibration was asked from the menu: save what it measures.
    calib_asked: bool,
    /// The sharp spot is being lined up since then (us).
    lining_up: Option<u64>,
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
            phone: false,
            started: Vec::new(),
            placed: f32::NAN,
            calib_asked: false,
            lining_up: None,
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
        self.begin(0);
    }

    /// Opens at a page, which is the last one B goes back to.
    fn begin(&mut self, page: u8) {
        self.host_path = host_toml();
        self.host_text = self
            .host_path
            .as_deref()
            .and_then(read_text)
            .unwrap_or_default();
        viper::log!(
            "vr menu: open{} (host settings: {})",
            if self.phone {
                " on the phone"
            } else if CAN_WALK.load(Ordering::Relaxed) {
                ", the direction pad, A and B are its and the rest is the game's (menu_walk)"
            } else {
                ""
            },
            self.host_path.as_deref().unwrap_or("no host loaded")
        );
        self.remember_start();
        self.stack = alloc::vec![(page, 0)];
        OPEN.store(true, Ordering::Relaxed);
    }

    fn close(&mut self) {
        self.stack.clear();
        if self.phone {
            self.phone = false;
            let _ = PHONE_PAGE.with(|p| *p = None);
            ON_PHONE.store(false, Ordering::Relaxed);
        }
        OPEN.store(false, Ordering::Relaxed);
    }

    fn value(&self, item: &Item) -> Option<f32> {
        // Gamepad mode, or the view from behind (control.rs): a gesture reads as off, whatever its
        // own setting says.
        if crate::control::locks(item.key) {
            return Some(0.0);
        }
        if item.kind == Kind::Reload {
            let on = |key: &str| mod_value(&self.shared, key).is_some_and(|v| v > 0.5);
            return Some(reload_way(on));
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

    /// The rows of a page. (On the phone the tests have their own tile, or the front page.)
    fn items(&self, page: u8) -> Vec<&'static Item> {
        let here = |i: &&Item| !self.phone || page == FRONT || i.kind != Kind::Page(TESTS);
        page_items(page).iter().filter(here).collect()
    }

    /// Once: what the game started with, of the host's settings that are read only then. Kept in
    /// the process, so that a copy of this mod loaded later does not take a change for it.
    fn remember_start(&mut self) {
        let (Some(_), true) = (&self.host_path, self.started.is_empty()) else {
            return;
        };
        let kept = environment(AT_START).unwrap_or_default();
        let mut all = String::new();
        for it in TESTS_ROWS.iter().filter(|i| next_start(i)) {
            let word = kept
                .split(';')
                .find_map(|l| line_value(l, it.key))
                .or_else(|| find_value(&self.host_text, &keys_of(it)));
            let v = word.and_then(|w| parse_word(it, w)).unwrap_or(it.def);
            all.push_str(&alloc::format!("{} = {};", it.key, file_word(it, v)));
            self.started.push((it.key, v));
        }
        // (The host asks the headset for eye tracking only if it is wanted then.)
        let eyes = match kept.split(';').find_map(|l| line_value(l, EYES_ASKED)) {
            Some(w) => w == "true",
            None => eyes_wanted(&self.host_text),
        };
        all.push_str(&alloc::format!("{EYES_ASKED} = {eyes};"));
        self.started.push((EYES_ASKED, f32::from(u8::from(eyes))));
        if all != kept {
            keep_environment(AT_START, &all);
        }
    }

    /// After a change of the sharp part: says it if that is to follow the eyes, and the headset was not
    /// asked for them in this start of the game.
    fn tell_eyes(&self, g: &Game<'_>) {
        let asked = self.started.iter().any(|s| *s == (EYES_ASKED, 1.0));
        if !asked && eyes_wanted(&self.host_text) {
            viper::log!("vr menu: eye tracking was not asked for in this start of the game: from the next one");
            let _ =
                g.notify("VR: the sharp middle follows your eyes from the next start of the game");
        }
    }

    /// What the game runs with, `v` being what the file says.
    fn runs(&self, item: &Item, v: f32) -> f32 {
        let at = self.started.iter().find(|(k, _)| *k == item.key);
        at.filter(|_| next_start(item)).map_or(v, |s| s.1)
    }

    /// Changes what is under test, and says so in the log with the time of day.
    fn try_out(&mut self, g: &Game<'_>, item: &Item, of: Choices, to: f32) {
        let Some(from) = self.value(item) else { return };
        if (to - from).abs() < 1e-3 {
            return;
        }
        let done = self.set(g, item, to);
        viper::log!(
            "vr tests: {} {} = {} ({}), was {}{}",
            clock(),
            item.key,
            file_word(item, to),
            test_name(of, to),
            test_name(of, from),
            match (done, next_start(item)) {
                (false, _) => ": NOT saved, nothing changed",
                (true, true) => ": from the next start of the game",
                (true, false) => "",
            }
        );
    }

    /// Whether it was done.
    fn set(&mut self, g: &Game<'_>, item: &Item, v: f32) -> bool {
        // Gamepad mode, or the view from behind (control.rs): a gesture stays off and its own
        // setting as the player left it.
        if crate::control::locks(item.key) {
            let _ = g.notify(crate::control::locked_note());
            return false;
        }
        if item.kind == Kind::Reload {
            for key in RELOAD_KEYS {
                let want = reload_wants(v, key);
                let is = mod_value(&self.shared, key).is_some_and(|v| v > 0.5);
                if is != want {
                    let one = flag("", key, M, false, "");
                    set_mod_value(g, &self.shared, &one, f32::from(u8::from(want)));
                }
            }
            return true;
        }
        match item.src {
            Src::Mod => {
                set_mod_value(g, &self.shared, item, v);
                // The host has the same setting in its own file: both change together.
                if item.key == "control_mode" {
                    self.set_host(g, item, v);
                }
                true
            }
            Src::Host => {
                let done = self.set_host(g, item, v);
                if done && matches!(item.key, "dlss_center" | "dlss_center_follow") {
                    self.tell_eyes(g);
                }
                done
            }
        }
    }

    /// Writes a row's value into the host's settings file (the host reads it again at once).
    fn set_host(&mut self, g: &Game<'_>, item: &Item, v: f32) -> bool {
        let word = file_word(item, v);
        let done = self.write_host(g, &keys_of(item), &word);
        let not = if done { "" } else { " NOT written" };
        viper::log!("vr menu: host {} = {word}{not}", item.key);
        done
    }

    /// (What is written is for the caller to log, or not.)
    fn write_host(&mut self, g: &Game<'_>, keys: &[&str], word: &str) -> bool {
        let Some(path) = self.host_path.clone() else {
            return false;
        };
        // The file as it is now (another hand may have changed it).
        if let Some(t) = read_text(&path) {
            self.host_text = t;
        }
        let text = with_value(&self.host_text, keys, word);
        if write_text(&path, &text).is_some() {
            self.host_text = text;
            true
        } else {
            viper::log!("vr menu: {} NOT written to {path}", keys[0]);
            let _ = g.notify("VR: the headset setting could not be saved");
            false
        }
    }

    fn nav(&mut self, g: &Game<'_>, n: Nav) {
        let Some(&(page, sel)) = self.stack.last() else {
            return;
        };
        let items = self.items(page);
        let item = *items[sel.min(items.len() - 1)];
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
                if let Kind::Test { of, .. } = item.kind {
                    if let Some(v) = self.value(&item) {
                        self.try_out(g, &item, of, stepped(item.kind, v, dir));
                    }
                } else if matches!(
                    item.kind,
                    Kind::Num { .. } | Kind::Bool | Kind::Choice(_) | Kind::Reload
                ) {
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
                Kind::Test { of, .. } => {
                    if let Some(v) = self.value(&item) {
                        self.try_out(g, &item, of, swapped(of, v));
                    }
                }
                Kind::Act(Act::TestsBack) => {
                    for it in TESTS_ROWS
                        .iter()
                        .filter(|i| !SETTLED.contains(&i.key) && !BY_FEEL.contains(&i.key))
                    {
                        if let Kind::Test { of, .. } = it.kind {
                            self.try_out(g, it, of, of[0].1);
                        }
                    }
                }
                Kind::Page(p) => self.stack.push((p, 0)),
                Kind::Act(Act::Exit) if exits(armed, viper_rt::sys::now_us()) => {
                    crate::seats_write(g, true);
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
                Kind::Act(Act::ForgetSeats) => forget_seats(g),
                Kind::Act(Act::FillAmmo) => fill_ammo(g),
                Kind::Act(Act::FrameView) => {
                    for (key, word) in FRAME_VIEW {
                        let done = self.write_host(g, &[key], word);
                        let not = if done { "" } else { " NOT written" };
                        viper::log!("vr menu: host {key} = {word}{not}");
                    }
                    self.tell_eyes(g);
                }
                Kind::Act(Act::LineUp) => self.line_up(g),
                Kind::Act(Act::LineUpOff) => {
                    // (One that is under way is not kept either.)
                    self.lining_up = None;
                    if self.write_host(g, &[EYES_OFFSET], &offset_word([0.0; 2])) {
                        viper::log!("vr menu: host {EYES_OFFSET} = 0");
                        let _ = g.notify("VR: the sharp spot is where the headset says");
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
                Kind::Act(Act::Record) => crate::camrec::pressed(g, &self.shared),
                Kind::Act(Act::Vr) => {
                    if let Err(e) = crate::vron::pressed(g, &self.shared) {
                        viper::log!("vr menu: VR on/off: {e}");
                    }
                }
                Kind::Num { .. } | Kind::Choice(_) | Kind::Reload => {
                    if let Some(v) = self.value(&item) {
                        let w = stepped(item.kind, v, 1);
                        let first = match item.kind {
                            Kind::Num { min, .. } => min,
                            Kind::Choice(list) => list[0].1,
                            Kind::Reload => 0.0,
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

    /// The dot is shown, if the sharp part follows the eyes.
    fn line_up(&mut self, g: &Game<'_>) {
        let asked = ask_line_up();
        self.lining_up = (asked == Some(true)).then(viper_rt::sys::now_us);
        viper::log!(
            "vr menu: line up the sharp spot: {}",
            match asked {
                Some(true) => "the host shows the dot",
                Some(false) => "the sharp part does not follow the eyes",
                None => "the host has no vivr_host_line_up (older than 0.5.136, or not loaded)",
            }
        );
        let _ = g.notify(match asked {
            Some(true) => "VR: look at the dot straight ahead",
            Some(false) => {
                "VR: first turn on Sharp middle. In the launcher it must follow where you look"
            }
            None => "VR: this headset host cannot line it up",
        });
    }

    /// At every tick while it goes on: how it went, kept in the host's file and told.
    fn line_up_done(&mut self, g: &Game<'_>) {
        let Some(since) = self.lining_up else { return };
        let waited = viper_rt::sys::now_us().saturating_sub(since);
        let (how, by) = lined_up();
        let Some((told, keep)) = line_up_told(how, waited) else {
            return;
        };
        self.lining_up = None;
        let kept = keep && self.write_host(g, &[EYES_OFFSET], &offset_word(by));
        // (The numbers come from the eyes: in the file alone.)
        viper::log!(
            "vr menu: line up the sharp spot: the host says {how}; {}",
            if kept {
                "the offset was written"
            } else {
                "nothing was written"
            }
        );
        if kept || !keep {
            let _ = g.notify(told);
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
            if let Some(item) = MEASURES.iter().find(|i| i.key == key) {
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

    /// The rows, the selection and the description, as the movie and the phone's page take them,
    /// with `visible` rows at once.
    fn view(&self, visible: usize) -> Option<Seen> {
        let &(page, sel) = self.stack.last()?;
        let items = self.items(page);
        let sel = sel.min(items.len() - 1);
        let top = window_top(sel, items.len(), visible);
        let mut rows = String::new();
        for it in items.iter().skip(top).take(visible) {
            match it.kind {
                Kind::Page(_) => encode_row(&mut rows, "s", it.label, ""),
                Kind::Act(Act::Vr) => {
                    let on = self.shared.borrow().enabled;
                    if !on && crate::vron::waiting() {
                        // (A switch's row shows no words.)
                        encode_row(&mut rows, "a", it.label, VR_WAITING)
                    } else {
                        encode_row(&mut rows, if on { "1" } else { "0" }, it.label, "")
                    }
                }
                Kind::Act(Act::Record) => {
                    let on = crate::camrec::on();
                    encode_row(&mut rows, if on { "1" } else { "0" }, it.label, "")
                }
                Kind::Act(Act::Calibrate) => {
                    let detail = if self.calib_asked { "measuring…" } else { "" };
                    encode_row(&mut rows, "a", it.label, detail)
                }
                Kind::Act(Act::LineUp) => {
                    let detail = if self.lining_up.is_some() {
                        "look at the dot…"
                    } else {
                        ""
                    };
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
                Kind::Test { of, .. } => {
                    let detail = match self.value(it) {
                        Some(v) => test_shown(of, v, self.runs(it, v)),
                        None => String::from("no host"),
                    };
                    encode_row(&mut rows, "a", it.label, &detail)
                }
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
        Some(Seen {
            title,
            counter,
            rows,
            picked: sel - top,
            about: desc,
            top,
            count: items.len(),
        })
    }

    /// Brings the movie up to date.
    fn render(&mut self, g: &Game<'_>) {
        if self.stack.last().is_some_and(|p| p.0 == ADJUST) {
            self.name_weapon(g);
        }
        let view = if self.phone {
            let page = self.view(phonepage::ROWS);
            let _ = PHONE_PAGE.with(|p| {
                if *p != page {
                    *p = page;
                }
            });
            None
        } else {
            self.view(visible_rows(menu_size()))
        };
        if self.failed || view == self.shown {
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
            Some(v) => movie.call(
                g,
                "root.viper_set",
                &[
                    MovieArg::Str(&v.title),
                    MovieArg::Null,
                    MovieArg::Str(&v.counter),
                    MovieArg::Str(&v.rows),
                    MovieArg::Int(v.picked as i32),
                    MovieArg::Str(&v.about),
                ],
            ),
            None => movie.call(g, "root.viper_hide", &[]),
        };
        match done {
            Ok(_) => {
                if view.is_none() {
                    movie.hide(g);
                }
                self.shown = view;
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
            self.host_path = host_toml();
            if let Some(text) = self.host_path.as_deref().and_then(read_text) {
                self.host_text = text;
                self.remember_start();
            }
        }
        match PHONE_ASK.swap(0, Ordering::AcqRel) {
            0 => {}
            PHONE_CLOSE if self.phone => self.close(),
            // (Over the view already, or closed meanwhile: not on the phone.)
            PHONE_CLOSE => ON_PHONE.store(false, Ordering::Relaxed),
            _ if self.is_open() => ON_PHONE.store(self.phone, Ordering::Relaxed),
            page => {
                self.phone = true;
                self.begin((page - 1) as u8);
            }
        }
        let navs = INPUT
            .with(|i| core::mem::take(&mut i.queue))
            .unwrap_or_default();
        let mut toggles =
            navs.iter().filter(|n| **n == Nav::Toggle).count() + usize::from(toggle_key);
        while toggles > 0 {
            toggles -= 1;
            if self.phone {
                // From the phone to the menu over the view.
                self.close();
                self.open(g);
            } else if self.is_open() {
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
        self.line_up_done(g);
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

type SetEnvironmentVariableW = unsafe extern "system" fn(*const u16, *const u16) -> i32;
type GetLocalTime = unsafe extern "system" fn(*mut [u16; 8]);

/// What this process keeps of the settings that are read only when the game starts.
const AT_START: &str = "VIVR_AT_START";

/// Kept there too: the host asked the headset for eye tracking in this start of the game.
const EYES_ASKED: &str = "eyes_asked";

/// The host's file asks for it: the sharp part is on and follows the eyes (xr.rs there, `gaze_wanted`).
fn eyes_wanted(host: &str) -> bool {
    let sharp = PICTURE_ROWS.iter().find(|i| i.key == "dlss_center");
    let on = sharp
        .and_then(|it| parse_word(it, find_value(host, &keys_of(it))?))
        .is_some_and(|v| v > 0.0);
    // (It has no row. A word that the host does not know changes nothing there: the eyes.)
    let elsewhere = find_value(host, &["dlss_center_follow"]).is_some_and(|w| {
        ["ahead", "frente", "off", "no", "false", "0"]
            .iter()
            .any(|o| w.eq_ignore_ascii_case(o))
    });
    on && !elsewhere
}

fn next_start(item: &Item) -> bool {
    matches!(
        item.kind,
        Kind::Test {
            when: When::NextStart,
            ..
        }
    )
}

fn keep_environment(name: &str, value: &str) {
    let set: SetEnvironmentVariableW = match kernel("SetEnvironmentVariableW") {
        // SAFETY: the documented signature.
        Some(p) => unsafe { core::mem::transmute::<*const c_void, SetEnvironmentVariableW>(p) },
        None => return,
    };
    // SAFETY: two texts that end in 0.
    unsafe { set(wide(name).as_ptr(), wide(value).as_ptr()) };
}

/// The time of day, to find a change in a recording.
pub(crate) fn clock() -> String {
    let Some(p) = kernel("GetLocalTime") else {
        return String::from("--:--:--");
    };
    let mut t = [0u16; 8];
    // SAFETY: the documented signature; eight words: year, month, weekday, day, hour, minute,
    // second, millisecond.
    unsafe { core::mem::transmute::<*const c_void, GetLocalTime>(p)(&mut t) };
    alloc::format!("{:02}:{:02}:{:02}", t[4], t[5], t[6])
}

/// `%LOCALAPPDATA%`.
fn local_app_data() -> Option<String> {
    environment("LOCALAPPDATA")
}

fn environment(name: &str) -> Option<String> {
    let get: GetEnvironmentVariableW = api!("GetEnvironmentVariableW" as GetEnvironmentVariableW);
    let mut buf = [0u16; 520];
    let n = unsafe { get(wide(name).as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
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
    if let Some(v) = m.setting("menu_walk") {
        let off = matches!(
            v.trim().trim_matches('"').to_ascii_lowercase().as_str(),
            "false" | "no" | "0" | "off"
        );
        MENU_WALK.store(!off, Ordering::Relaxed);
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
            // (It runs: a hold is heard from now on.)
            crate::viewport::set_menu_listens(OWN_MENU.load(Ordering::Relaxed));
            if let Ok(mut m) = mm.try_borrow_mut() {
                m.tick(g, key);
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
    m.on_unload(move |g| {
        OPEN.store(false, Ordering::Relaxed);
        crate::viewport::set_menu_listens(false);
        crate::viewport::set_menu_walks(false);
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

    /// What is under test has its values, and no other row.
    fn tests() -> impl Iterator<Item = (&'static Item, Choices, When)> {
        TESTS_ROWS.iter().filter_map(|i| match i.kind {
            Kind::Test { of, when } => Some((i, of, when)),
            _ => None,
        })
    }

    /// The settings of the files that the launcher shows.
    fn in_launcher(key: &str) -> bool {
        include_str!("../../launcher/src/opciones.rs").contains(&alloc::format!("op(&[\"{key}\""))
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
    fn with_menu_walk_the_menu_takes_only_its_own_buttons() {
        // (open, a direction pad and the setting, on the phone): the menu has all the controllers.
        assert!(!takes_all(false, true, false) && !takes_all(false, false, false));
        assert!(takes_all(true, false, false));
        assert!(!takes_all(true, true, false));
        assert!(takes_all(true, true, true));
        // No direction pad told: none. Told a moment ago: still there.
        assert!(!dpad_there(0, 5_001));
        assert!(dpad_there(5_001, 5_001) && dpad_there(5_001, 5_201));
        assert!(!dpad_there(5_001, 5_401));
        assert!(dpad_there(u32::MAX, 101));
        // Its bit is none of a hand's (orientation, position, tracked) nor the held button's.
        assert_eq!(PAD_DPAD & (0b111 | PAD_HELD), 0);

        // The player runs (A) with the stick ahead as it opens: nothing is chosen or moved.
        let mut i = Input::new();
        let held = Held {
            up: true,
            select: true,
            ..Held::default()
        };
        i.feed(Held::default(), 900_000, false);
        i.walk(true, held, 1_000_000);
        i.feed(held, 1_000_000, true);
        i.walk(true, Held::default(), 1_050_000);
        i.feed(Held::default(), 1_050_000, true);
        assert!(i.queue.is_empty());
        // The direction pad then moves, A chooses.
        i.walk(true, held, 1_200_000);
        i.feed(held, 1_200_000, true);
        assert_eq!(i.queue, [Nav::Up, Nav::Select]);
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
        // (A choice by its word or by the name shown, in any case.)
        const SHOW: Choices = &[
            ("Auto", 0.0, "auto"),
            ("Screen", 1.0, "pantalla"),
            ("VR", 2.0, "vr"),
        ];
        let mode = &pick("Show the game", "mode", H, SHOW, 0.0, "");
        assert_eq!(parse_word(mode, "pantalla"), Some(1.0));
        assert_eq!(parse_word(mode, "screen"), Some(1.0));
        assert_eq!(parse_word(mode, "VR"), Some(2.0));
        let vib = &num("Vibration", "vibration", H, (0.0, 1.0, 0.1, 1), "", 1.0, "");
        assert_eq!(parse_word(vib, "off"), Some(0.0));
        assert_eq!(parse_word(vib, "0,5"), Some(0.5));
        assert_eq!(parse_word(row("stereo"), "sí"), Some(1.0));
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
        // The Menu button held: open after as long. Still held, it does not close it again; let go
        // and pressed, it closes it at once, and however long that press lasts it stays closed.
        i.queue.clear();
        let menu = Held {
            combo: true,
            button: true,
            ..Held::default()
        };
        i.feed(Held::default(), 3_000_000, false);
        i.feed(menu, 3_100_000, false);
        i.feed(menu, 3_590_000, false);
        assert!(i.queue.is_empty());
        i.feed(menu, 3_610_000, false);
        i.feed(menu, 3_640_000, true);
        i.feed(menu, 5_000_000, true);
        assert_eq!(i.queue, [Nav::Toggle]);
        i.feed(Held::default(), 5_100_000, true);
        i.feed(menu, 5_200_000, true);
        assert_eq!(i.queue, [Nav::Toggle, Nav::Toggle]);
        i.feed(menu, 5_230_000, false);
        i.feed(menu, 6_500_000, false);
        i.feed(Held::default(), 6_600_000, false);
        assert_eq!(i.queue.len(), 2);
    }

    /// (VRH1 version 2) The host times the Menu button.
    #[test]
    fn the_hosts_word_opens_the_menu_once_and_a_press_closes_it() {
        let mut i = Input::new();
        let button = Held {
            button: true,
            ..Held::default()
        };
        let held = Held {
            held: true,
            ..button
        };
        let told = Held {
            held: true,
            ..Held::default()
        };
        // However long the button is down here, only the host's word counts.
        i.feed(button, 1_000_000, false);
        i.feed(button, 1_900_000, false);
        assert!(i.queue.is_empty());
        i.feed(held, 1_910_000, false);
        i.feed(held, 1_930_000, false);
        // Open, still held, let go: one menu.
        i.feed(held, 1_950_000, true);
        i.feed(told, 2_000_000, true);
        assert_eq!(i.queue, [Nav::Toggle]);
        // A press closes it, while the word is still told or not, and however long it lasts.
        i.feed(button, 2_100_000, true);
        assert_eq!(i.queue, [Nav::Toggle, Nav::Toggle]);
        i.feed(button, 2_130_000, false);
        i.feed(button, 4_000_000, false);
        i.feed(Held::default(), 4_100_000, false);
        assert_eq!(i.queue.len(), 2);
        // The press was over before this looked: the word alone.
        i.queue.clear();
        i.feed(told, 5_000_000, false);
        assert_eq!(i.queue, [Nav::Toggle]);
        // Held a second time while the game loads: still one menu.
        i.feed(Held::default(), 6_500_000, false);
        i.feed(told, 7_000_000, false);
        assert_eq!(i.queue, [Nav::Toggle]);
    }

    #[test]
    fn every_page_fits_and_every_text_is_short() {
        for (n, p) in PAGES.iter().enumerate() {
            // No scrolling at "Normal", but where things are still being added.
            let most = match n as u8 {
                TESTS => 20,
                GESTURES => 14,
                _ => visible_rows(1.0),
            };
            assert!(!p.rows.is_empty() && p.rows.len() <= most, "{}", p.title);
            for it in p.rows {
                assert!(it.label.chars().count() <= 20, "{}", it.label);
                let desc = it.desc.chars().count();
                assert!(desc > 0 && desc <= 140, "{}: {desc}", it.label);
                match it.kind {
                    Kind::Num { min, max, step, .. } => {
                        let def_ok = (it.def >= min && it.def <= max) || it.def == 0.0;
                        assert!(min < max && step > 0.0 && def_ok, "{}", it.key);
                    }
                    Kind::Choice(list) | Kind::Test { of: list, .. } => {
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
        // (What is on trial and settled both, `SETTLED`, is counted by its settled row; see
        // `what_is_under_test_has_no_row_in_the_settled_menu`.)
        let twice = |it: &&Item| matches!(it.kind, Kind::Test { .. }) && SETTLED.contains(&it.key);
        for it in all_rows().filter(|i| !twice(i)) {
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
        // Recenter is next to the row the menu opens on, not on it; Exit game is the last one of the first page.
        let main = page_items(0);
        assert_eq!(main[0].kind, Kind::Act(Act::Vr));
        assert_eq!(main[1].kind, Kind::Act(Act::Recenter));
        assert_eq!(main[main.len() - 1].kind, Kind::Act(Act::Exit));
        let settings = page_items(SETTINGS);
        assert_eq!(settings[0].key, "control_mode");
        // The settings changed most are one page away, and seen without scrolling at "Large".
        for (page, keys) in [
            (PICTURE, &["stereo_strength", "move_between"][..]),
            (
                DRIVING,
                &[
                    "veh_eye_up",
                    "veh_eye_forward",
                    "veh_ride",
                    "steer_calm",
                    "veh_camera",
                ][..],
            ),
            (FOOT, &["camera", "body_with_view"][..]),
            (GESTURES, &["wheel_hand", "reload_only_hand"][..]),
            (WEAPONS, &["body_shown"][..]),
        ] {
            assert!(main.iter().any(|i| i.kind == Kind::Page(page)));
            for k in keys {
                let seen = &page_items(page)[..visible_rows(1.5).min(page_items(page).len())];
                assert!(seen.iter().any(|i| i.key == *k), "{k}");
            }
        }
    }

    /// The menu had grown to 144 rows on 21 pages: a new row takes the place of one that is settled.
    #[test]
    fn the_menu_stays_small() {
        assert!(PAGES.len() <= 10);
        assert!(all_rows().count() <= 85, "{}", all_rows().count());
    }

    /// A row that does nothing without another one names it.
    #[test]
    fn what_needs_another_row_says_so() {
        let at = |label: &str| {
            let found = all_rows().find(|i| i.label == label);
            found.unwrap_or_else(|| panic!("no row {label}"))
        };
        for (label, needs) in [
            ("Depth strength", "3D depth"),
            ("Smoother motion", "3D depth"),
            ("Line up sharp spot", "Sharp middle"),
            ("Undo lining up", "Sharp middle"),
            ("Crisper in between", "Smoother motion"),
            ("Fast things close by", "Smoother motion"),
            ("Turn speed", "Turn on Smooth"),
            ("Virtual stock", "Two-handed weapons"),
            ("Wires by hand", "Grip frees a hand"),
        ] {
            assert!(at(label).desc.contains(needs), "{label}");
            let other = needs.strip_suffix(" on Smooth").unwrap_or(needs);
            at(other);
        }
    }

    #[test]
    fn one_row_is_all_of_reloading_by_hand() {
        let it = row("reload_only_hand");
        assert_eq!(it.kind, Kind::Reload);
        // Each way has all its settings, and is read back as itself.
        for (i, name) in RELOAD_WAYS.iter().enumerate() {
            let way = i as f32;
            assert_eq!(reload_way(|k| reload_wants(way, k)), way);
            assert!(shown(it, way).contains(name) && !shown(it, way).contains("mixed"));
        }
        assert!(RELOAD_KEYS.iter().all(|k| !reload_wants(0.0, k)));
        assert!(RELOAD_KEYS.iter().all(|k| reload_wants(2.0, k)));
        // As the mod comes (the keys that its file does not say are on in the code): "Both".
        let file = include_str!("../vivr.toml");
        let comes = |k: &str| find_value(file, &[k]).map_or(k == "reload_hand", |v| v == "true");
        assert_eq!(reload_way(comes), it.def);
        assert_eq!(shown(it, it.def), "‹ Both ›");
        // One setting otherwise: it says so, and a press to either side makes them alike first.
        for (way, other, said) in [
            (0.0, "pump_shots", "‹ Off, mixed ›"),
            (1.0, "rack_slide", "‹ Both, mixed ›"),
            (2.0, "break_open", "‹ Only by hand, mixed ›"),
        ] {
            let v = reload_way(|k| reload_wants(way, k) != (k == other));
            assert_eq!(shown(it, v), said);
            assert_eq!(
                (stepped(it.kind, v, 1), stepped(it.kind, v, -1)),
                (way, way)
            );
        }
        // Without the hand the game reloads, whatever `reload_only_hand` says.
        assert_eq!(reload_way(|k| k != "reload_hand"), RELOAD_MIXED);
        // From one end to the other.
        assert_eq!(stepped(it.kind, 0.0, -1), 0.0);
        assert_eq!(stepped(it.kind, 1.0, 1), 2.0);
        assert_eq!(stepped(it.kind, 2.0, 1), 2.0);
        // Each can be shown and set, and is a gesture: off and left alone in Gamepad mode.
        for key in RELOAD_KEYS {
            let now = value_in(&crate::Config::DEFAULT, key).unwrap();
            assert!(set_switch(key, now) && crate::control::is_gesture(key));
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

    /// Settings that had a row once (or none yet, `veh_tool_view`: the pages are full): still read from the files, and the saved ones with them.
    const WITHOUT_A_ROW: &[&str] = &[
        "phone_aim_far",
        "phone_aim_world",
        "head_hide",
        "third_tilt",
        "third_turn_rate",
        "no_spread",
        "phone_no_black",
        "sharp",
        "strafe",
        "turn_body",
        "turn_angle",
        "body_lean",
        "camera_lead",
        "head_position",
        "mag_drops",
        "mag_show",
        "reload_sounds",
        "gun_fingers",
        "gun_on_back",
        "third_distance",
        "third_height",
        "third_side",
        "third_tilt_most",
        "third_come_most",
        "third_curve",
        "third_updown",
        "third_veh_distance",
        "third_veh_height",
        "veh_entry_path",
        "veh_tool_view",
    ];
    const HOST_WITHOUT_A_ROW: &[&str] = &[
        "stereo_posts",
        "move_outlines",
        "shadows_on_road",
        "move_glass",
        "move_again",
        "fps_lock",
        "delay_frames",
        "stereo_smooth",
        "stereo_steady",
        "predict_ms",
        "game_masks",
        "stereo_held_far",
        "dlss_center_lost",
        "dlss_center_eyes_offset",
        "sharpen",
        "stereo_held",
        "move_corners",
        "ui_calm",
    ];

    /// And those that left the menu when it was made small (1 Jan 2027): each is in the launcher.
    const LEFT: &[&str] = &[
        "veh_tool_hands_only",
        "third_stick",
        "look_back",
        "chute_turns",
        "pad_look",
        "veh_trunk_back",
        "veh_entry_view",
        "veh_entry_unseen",
        "veh_exit_unseen",
        "veh_exit_turn",
        "crash_cinematic",
        "veh_eye_wheel",
        "veh_hands_hold",
        "veh_seat_keep",
        "scenes_3d",
        "player_height",
        "arm_length",
        "gun_kick",
        "gun_rumble",
        "reload_hand",
        "rack_slide",
        "pull_bolt",
        "pump_shots",
        "loose_rounds",
        "break_open",
        "aim_dot_alpha",
        "aim_dot_scale",
        "scope",
        "scope_zoom",
        "menu_walk",
        "guides",
        "wheel_3d",
    ];
    const HOST_LEFT: &[&str] = &[
        "hand_steady",
        "ui_games",
        "stereo_far_depth",
        "stereo_whole",
        "dlss_center_follow",
        "view_top",
        "ui_follow_deg",
        "screen_distance",
        "screen_width",
        "ui_dash_right",
        "ui_dash_up",
        "ui_dash_ahead",
        "ui_dash_width",
        "ui_hide_reticle",
        "wheel_two_hands",
        "vibration",
        "dead_zone",
        "menu_open",
        "mode",
        "ui_panel",
        "image_scale",
        "stereo_car_far",
    ];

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
        for key in WITHOUT_A_ROW.iter().chain(LEFT) {
            assert!(read(key), "{key}");
            assert!(!all_rows().any(|i| i.key == *key), "{key} has a row");
        }
        for key in HOST_WITHOUT_A_ROW.iter().chain(HOST_LEFT) {
            assert!(host.contains(&alloc::format!("\"{key}\"")), "{key}");
            assert!(!all_rows().any(|i| i.key == *key), "{key} has a row");
        }
        for key in LEFT.iter().chain(HOST_LEFT) {
            assert!(in_launcher(key), "{key} can be changed nowhere");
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
                Kind::Choice(list) | Kind::Test { of: list, .. } => {
                    list.iter().map(|x| x.1).collect()
                }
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
        for (it, off) in [(time, times[0].0), (weather, kinds[0].0)] {
            assert!(it
                .desc
                .contains(&alloc::format!("Choose {off} for missions")));
        }
        // They are together, on a page opened from the first one.
        let page = page_items(SETTINGS);
        let at = page.iter().position(|i| i.key == "test_time").unwrap();
        assert_eq!(page[at + 1].key, "test_weather");
    }

    #[test]
    fn what_is_under_test_is_a_setting_with_values_it_takes() {
        assert!(tests().count() >= 2);
        // The host's own reader, as text: how it reads each key.
        let host = include_str!("../../vivr_host/src/config.rs");
        for (it, of, _) in tests() {
            assert!((2..=4).contains(&of.len()), "{}", it.key);
            assert_eq!(it.def, of[0].1, "{}: the first is the normal one", it.key);
            for (i, c) in of.iter().enumerate() {
                assert!(of[..i].iter().all(|o| o.1 != c.1 && o.2 != c.2));
                assert_eq!(parse_word(it, c.2), Some(c.1), "{}", it.key);
            }
            if it.src == Src::Mod {
                // (The others are looked at by `every_setting_is_read_from_its_file` and
                // `every_row_shows_and_changes_its_setting`.)
                continue;
            }
            let at = host
                .find(&alloc::format!("\"{}\"", it.key))
                .unwrap_or_else(|| panic!("the host does not read {}", it.key));
            let arm = host[at..].split("is_some()").next().unwrap();
            for c in of {
                let good = if arm.contains("parse_bool(v)") && it.key != "move_between" {
                    matches!(c.2, "true" | "false")
                } else if arm.contains("parse_eye(v)") {
                    matches!(c.2, "off" | "right" | "left")
                } else if arm.contains("parse_held(v)") {
                    matches!(c.2, "full" | "flat" | "still" | "aim")
                } else if arm.contains("parse_lead(v)") {
                    matches!(c.2, "off" | "place" | "turn" | "both")
                } else if arm.contains("parse_games(v)") {
                    matches!(c.2, "off" | "whole" | "phone")
                } else if arm.contains("parse_lost(v)") {
                    matches!(c.2, "whole" | "stay" | "ahead")
                } else if arm.contains("parse_corners(v)") {
                    matches!(c.2, "true" | "false" | "car")
                } else if it.key == "move_between" {
                    // (Its arm is a list of words.)
                    arm.contains(&alloc::format!("(\"{}\", _)", c.2))
                } else {
                    // parse_f32(v, least, most)
                    let mut n = arm.split("parse_f32(v, ").nth(1).unwrap().split([',', ')']);
                    let mut next = || n.next().unwrap().trim().parse::<f32>().unwrap();
                    let (least, most) = (next(), next());
                    let v = c.2.parse::<f32>().unwrap();
                    v == c.1 && (least..=most).contains(&v)
                };
                assert!(good, "{} = {}", it.key, c.2);
            }
        }
    }

    #[test]
    fn what_is_under_test_has_no_row_in_the_settled_menu() {
        let settled = || PAGES.iter().filter(|p| p.title != "Tests");
        for (it, ..) in tests() {
            let rows = settled().flat_map(|p| p.rows.iter());
            let n = rows.filter(|o| keys_of(o).contains(&it.key)).count();
            assert_eq!(n, usize::from(SETTLED.contains(&it.key)), "{}", it.key);
        }
        for key in SETTLED.iter().chain(BY_FEEL) {
            assert!(tests().any(|t| t.0.key == *key), "{key}");
        }
        // And nothing in the settled menu is a test.
        for p in PAGES.iter().filter(|p| p.title != "Tests") {
            assert!(!p.rows.iter().any(|i| matches!(i.kind, Kind::Test { .. })));
        }
        // The last row puts all back.
        let last = TESTS_ROWS.last().unwrap();
        assert_eq!(last.kind, Kind::Act(Act::TestsBack));
        // (And the one before it records.)
        assert_eq!(tests().count(), TESTS_ROWS.len() - 2);
    }

    #[test]
    fn a_test_changes_at_one_press_and_says_what_is_on() {
        const FOUR: &[(&str, f32, &str)] = &[
            ("95", 95.0, "95"),
            ("110", 110.0, "110"),
            ("80", 80.0, "80"),
            ("As the game", 0.0, "0"),
        ];
        let it = trial("Four values", "third_turn_rate", M, FOUR, When::Now, "");
        let Kind::Test { of, .. } = it.kind else {
            panic!()
        };
        assert_eq!(swapped(of, 95.0), 110.0);
        assert_eq!(swapped(of, 110.0), 80.0);
        assert_eq!(swapped(of, 80.0), 0.0);
        assert_eq!(swapped(of, 0.0), 95.0);
        // Another value, set by hand: it is shown as that, and a press goes to the normal one.
        assert_eq!(swapped(of, 11.0), 95.0);
        assert_eq!(test_shown(of, 11.0, 11.0), "other: 11");
        assert_eq!(test_shown(of, 80.0, 80.0), "C: 80");
        assert_eq!(stepped(it.kind, 0.0, 1), 0.0);
        assert_eq!(stepped(it.kind, 0.0, -1), 80.0);
    }

    #[test]
    fn what_waits_for_the_next_start_never_looks_changed() {
        let of = &[("Off", 0.0, "false"), ("On", 1.0, "true")];
        assert_eq!(test_shown(of, 0.0, 0.0), "A: Off");
        assert_eq!(test_shown(of, 1.0, 0.0), "A: Off now, B: On next start");
        assert_eq!(test_shown(of, 0.0, 1.0), "B: On now, A: Off next start");
        // The ones the host reads only then are marked so, here and in its file.
        let file = include_str!("../../vivr_host/src/config.rs");
        let (_, said) = file.split_once("(read when the game starts)").unwrap();
        let said = said.split(");").next().unwrap();
        for (it, _, when) in tests().filter(|t| t.0.src == Src::Host) {
            let late = said.contains(&alloc::format!("c.{}", it.key));
            assert_eq!(when == When::NextStart, late, "{}", it.key);
            assert_eq!(it.desc.contains("next"), late, "{}", it.key);
        }
    }

    /// On the phone: every page and every value it can show, with letters for all of it.
    #[test]
    fn every_page_fits_the_phone() {
        let l = phonepage::Letters::read();
        for p in PAGES.iter().map(|p| p.rows).chain([FRONT_ROWS]) {
            for it in p {
                let label = l.width(it.label, phonepage::LABEL_SIZE);
                assert!(label <= phonepage::TEXT_W, "{}: {label}", it.label);
                let lines = l.lines(it.desc, phonepage::DESC_SIZE, phonepage::TEXT_W);
                assert!(lines.len() <= phonepage::DESC_LINES, "{}", it.label);
                let mut all = alloc::vec![String::from(it.label), String::from(it.desc)];
                match it.kind {
                    Kind::Num { min, max, .. } => all.extend([shown(it, min), shown(it, max)]),
                    Kind::Choice(list) => all.extend(list.iter().map(|c| shown(it, c.1))),
                    Kind::Test { of, when } => {
                        // (Two values at once only where the change waits for the next start.)
                        let pairs = of.iter().flat_map(|a| of.iter().map(move |b| (a, b)));
                        for (a, b) in pairs.filter(|p| when == When::NextStart || p.0 .1 == p.1 .1)
                        {
                            all.push(test_shown(of, a.1, b.1));
                        }
                    }
                    Kind::Reload => {
                        let ways = (0..RELOAD_WAYS.len()).map(|i| i as f32);
                        all.extend(ways.flat_map(|w| [shown(it, w), shown(it, w + RELOAD_MIXED)]))
                    }
                    Kind::Act(Act::Vr) => all.push(String::from(VR_WAITING)),
                    _ => {}
                }
                for (i, t) in all.iter().enumerate() {
                    assert!(l.has(t), "{t}");
                    // (A value is drawn smaller to fit, but never much.)
                    let w = l.width(t, phonepage::VALUE_SIZE);
                    assert!(i < 2 || w <= phonepage::TEXT_W * 1.3, "{t}: {w}");
                }
            }
        }
    }

    #[test]
    fn the_a_that_opens_it_on_the_phone_is_not_for_the_menu() {
        let mut i = Input::new();
        let held = Held {
            select: true,
            down: true,
            ..Held::default()
        };
        i.place(true, held, 1_000_000);
        i.feed(held, 1_000_000, true);
        i.feed(held, 1_100_000, true);
        assert!(i.queue.is_empty());
        i.feed(Held::default(), 1_200_000, true);
        i.feed(held, 1_300_000, true);
        assert_eq!(i.queue, [Nav::Down, Nav::Select]);
        // A short press of the Menu button does nothing there; held, it goes over.
        i.queue.clear();
        let menu = Held {
            combo: true,
            button: true,
            ..Held::default()
        };
        i.feed(Held::default(), 2_000_000, true);
        i.feed(menu, 2_100_000, true);
        i.feed(Held::default(), 2_300_000, true);
        assert!(i.queue.is_empty());
        i.feed(menu, 3_000_000, true);
        i.feed(menu, 3_600_000, true);
        assert_eq!(i.queue, [Nav::Toggle]);
    }

    #[test]
    fn views_are_written_as_third_reads_them() {
        for key in ["camera", "veh_camera"] {
            for (v, third) in [(0.0, false), (1.0, true)] {
                assert_eq!(crate::third::parse(&file_word(row(key), v)), Some(third));
            }
        }
        // (Written as the menu did when it had a row, and the launcher does.)
        let crash = &flag("Crash cinematic", "crash_cinematic", M, true, "");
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
            // (The one for reloading says "Off" at 0 too.)
            let off = match it.kind {
                Kind::Bool => true,
                // (And any other with more than two values, if 0 is its "Off".)
                Kind::Test { of, .. } => test_shown(of, 0.0, 0.0).ends_with(": Off"),
                _ => shown(it, 0.0).contains("Off"),
            };
            assert!(off, "{}", it.key);
            held += 1;
        }
        // The rows the player knows as gestures are all among them.
        assert!(held >= 9, "{held}");
        for key in ["hand_throw", "reload_only_hand", "wheel_hand", "two_hand"] {
            assert!(crate::control::is_gesture(key), "{key}");
        }
        // The mode's own row is never held, or there would be no way back.
        assert!(!crate::control::is_gesture(row("control_mode").key));
    }

    /// The menu's normal values are the ones the host's code and the example files have.
    #[test]
    fn what_is_normal_here_is_normal_everywhere() {
        // The word of a key's line in an example file.
        fn said<'a>(file: &'a str, key: &str) -> Option<&'a str> {
            file.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                let v = v.split('#').next().unwrap();
                (k.trim() == key).then(|| v.trim().trim_matches('"'))
            })
        }
        // (The host's file starts these otherwise than its code does without a line.)
        const FILE_ONLY: &[&str] = &["fov_margin", "screen_width", "ui_width", "ui_height"];
        let code = include_str!("../../vivr_host/src/config.rs");
        let code = code.split_once("const DEFAULT: Config").unwrap().1;
        let files = [
            include_str!("../../vivr_host/vivr_host.toml"),
            include_str!("../vivr.toml").split("[keys]").next().unwrap(),
        ];
        let mut seen = 0;
        // (The one for reloading: `one_row_is_all_of_reloading_by_hand`.)
        let plain = |i: &&Item| !i.key.is_empty() && i.kind != Kind::Reload;
        for it in all_rows().filter(plain) {
            let same = |v: f32, whose: &str| {
                assert!((v - it.def).abs() < 1e-4, "{}: {v} in {whose}", it.key);
            };
            let host = it.src == Src::Host;
            if host {
                let at = code.split_once(&alloc::format!(" {}: ", it.key));
                let word = at.unwrap().1.split(',').next().unwrap();
                same(
                    match word.split("::").last().unwrap() {
                        "true" | "On" => 1.0,
                        "false" | "Off" | "Auto" | "Both" | "Whole" => 0.0,
                        "Eyes" => 2.0,
                        "Aim" => 3.0,
                        "WaitAlways" => 4.0,
                        n => n.parse().unwrap_or_else(|_| panic!("{}: {n}", it.key)),
                    },
                    "config.rs",
                );
            }
            let file = files[usize::from(!host)];
            if let Some(w) = said(file, it.key).filter(|_| !FILE_ONLY.contains(&it.key)) {
                let v = match (it.key, w) {
                    ("aim_dot", "auto") => 1.0,
                    ("test_time" | "test_weather", "") => 0.0,
                    _ => parse_word(it, w).unwrap_or_else(|| panic!("{}: {w}", it.key)),
                };
                same(v, "its example file");
                seen += 1;
            }
        }
        assert!(seen > 30, "{seen}");
    }

    /// The headset is asked for eye tracking only where it is used.
    #[test]
    fn eyes_are_wanted_only_for_a_sharp_part_that_follows_them() {
        // As it comes, and with the file that is not there.
        assert!(!eyes_wanted(""));
        assert!(!eyes_wanted(include_str!("../../vivr_host/vivr_host.toml")));
        for (text, want) in [
            ("dlss_center = 0.5\n", true),
            ("dlss_center = 0.5\ndlss_center_follow = eyes\n", true),
            ("dlss_center = 0\ndlss_center_follow = \"eyes\"\n", false),
            ("dlss_center = 0.5\ndlss_center_follow = \"ahead\"\n", false),
            ("dlss_center = 0.5\ndlss_center_follow = \"off\"\n", false),
        ] {
            assert_eq!(eyes_wanted(text), want, "{text}");
        }
        // What the Steam Frame's button writes.
        let mut text = String::new();
        for (key, word) in FRAME_VIEW {
            text = with_value(&text, &[key], word);
        }
        assert!(eyes_wanted(&text), "{text}");
    }

    #[test]
    fn the_sharp_spot_is_lined_up_by_the_host_and_kept_in_its_file() {
        // Beside the row it belongs to, and undone by the next one.
        let at = PICTURE_ROWS
            .iter()
            .position(|i| i.key == "dlss_center")
            .unwrap();
        assert_eq!(PICTURE_ROWS[at + 1].kind, Kind::Act(Act::LineUp));
        assert_eq!(PICTURE_ROWS[at + 2].kind, Kind::Act(Act::LineUpOff));
        // One line with two numbers, which takes the place of the last one; the rest of the file stays.
        let file = include_str!("../../vivr_host/vivr_host.toml");
        let (once, by) = (
            with_value(file, &[EYES_OFFSET], &offset_word([-3.46, 2.0])),
            "\"-3.5 2.0\"",
        );
        assert_eq!(
            find_value(&once, &[EYES_OFFSET]).map(|v| v.trim_matches('"')),
            Some(by.trim_matches('"'))
        );
        assert_eq!(once.matches("\ndlss_center_eyes_offset = ").count(), 1);
        assert_eq!(
            with_value(&once, &[EYES_OFFSET], &offset_word([0.0; 2])),
            file
        );
        // Told once it ended, and only what was found is kept.
        assert_eq!(line_up_told(1, 1_000_000), None);
        for (how, kept) in [
            (2, true),
            (3, true),
            (4, false),
            (5, false),
            (6, false),
            (0, false),
            (1, false),
        ] {
            assert_eq!(line_up_told(how, LINE_UP_MOST_US).unwrap().1, kept, "{how}");
        }
    }

    /// Each is one the host's file has, and where it has a row, a value that row can show.
    #[test]
    fn the_steam_frames_view_is_written_as_the_host_reads_it() {
        let file = include_str!("../../vivr_host/vivr_host.toml");
        for (key, word) in FRAME_VIEW {
            assert!(find_value(file, &[key]).is_some(), "{key}");
            if let Some(it) = all_rows().find(|i| i.key == key) {
                let v = parse_word(it, word).unwrap();
                assert_eq!(parse_word(it, &file_word(it, v)), Some(v), "{key}");
            }
        }
        assert_eq!(FRAME_VIEW[1], ("dlss_center_follow", "eyes"));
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
