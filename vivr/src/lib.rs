//! VIper VR: first-person camera driven by a VR headset (Meta Quest 3 through OpenXR).
//!
//! The headset pose comes from a shared memory block (`Local\ViperVrPose`, see
//! `PROTOCOLO_POSE.md`) written by the VR host (`viper_vr_host.dll`, loaded by Darner). The mod
//! turns the script camera with the head: mouse = body (yaw), head = look. Without a headset, a
//! simulated head (numpad) lets you test the whole path on a monitor.
//!
//! **What the host is told.** Each time the camera is turned, the mod writes what it turned it
//! with to a second block (`Local\ViperVrGame`, made by the host): whether it was the headset's
//! pose, that pose's sequence number, and the field of view set. The host shows each game picture
//! in the headset with the head pose it was drawn with, and falls back to a flat screen while the
//! mod is not turning the camera with the head (VR off here, menus; cutscenes: scene.rs).
//!
//! **When the camera turns.** VIper runs timers only on the hook calls that land on its *home*
//! thread. The game runs the hook as a job on about eight worker threads (about 30 calls a second
//! in all), so a `g.every(1)` timer runs on a minority of frames, unevenly, and stops for at least
//! 0.5 s each time the home thread moves (`HOME_STALE_MS`). A camera turned from there follows the
//! mouse in jerks. So the rotation is written on *every* call of the hook entry, whatever thread
//! runs it (`every_call`, on by default): `viper::register!` evaluates its argument on every call,
//! before VIper's dispatcher, and [`on_hook_call`] runs there. That code has no `Game`: it uses
//! only [`FRAME`] (a lock it shares with the home thread, which it never waits for) and calls the
//! camera commands directly. The timer keeps the rest (cutscenes, death, re-creating and
//! re-attaching the camera, taking the screen back when another script switched script cameras
//! off) and writes a rate report to the log every 30 s while VR is on, and once more when it is
//! turned off (each log line is a synchronous write on a game thread, so not more often).
//!
//! **The body.** The camera sits where the eyes are, inside the head, so the head, the hair and
//! the mouth would fill the view. While VR is on, the player's ped is drawn invisible (alpha 0,
//! `hide_body`, on by default): the only verified way to hide the head, since VIper has no command
//! for the game's own first-person view or for hiding one part of a ped. It hides the whole body,
//! until a later version draws a body of its own. Turning VR off, a cutscene, death, another
//! script's camera on screen (a shop, a mission shot) and unloading the mod show it again. A copy
//! of the mod that finds the player invisible when it starts (one stopped without its unload)
//! shows it again too.
//!
//! **Numpad0 in a cutscene, or while another script camera has the screen**, is kept as a wish
//! (vron.rs): VR comes on by itself once the game allows it, and a second press takes the wish back.
//! One more press within 8 s of that, still in another script's camera, switches script cameras off
//! and turns VR on anyway (a way out of a camera left frozen on screen).
//!
//! | Action      | Default        | What it does                                          |
//! |-------------|----------------|-------------------------------------------------------|
//! | `toggle`    | Numpad0        | VR camera on / off                                    |
//! | `recenter`  | Numpad5        | Recenter: the current head direction becomes "ahead"  |
//! | `simulate`  | Ctrl+Numpad5   | Simulated head on / off (Numpad 4/6, 8/2, 7/9 move it) |
//! | `simulate_move` | Ctrl+Alt+N | With the simulated head: scripted headset movement on / off |
//! | `lead_less` / `lead_more` | Ctrl+Num- / Ctrl+Num+ | Camera lead on foot one frame less / more (fixed) |
//! | `test_run` / `test_sprint` / `test_stop` | Ctrl+Num1 / Ctrl+Num3 / Ctrl+Num2 | Tests: run or sprint 25 m towards the view, stop |
//! | `model_mode` | Shift+Num-    | The game's models on the player's frame: with the mod's arm, not run, as the game (in turn) |
//! | `hand_aim`  | Shift+Num+     | The player's shots from the gun in the hand / from the camera |
//!
//! Settings (`[mod]`): `fov` (deg, without headset), `fov_from_headset` (true), `mouse_pitch`
//! (false), `invert_roll` (false), `foot_height`, `foot_forward`, `veh_height`, `veh_forward`,
//! `near_clip`, `veh_near_clip`, `eye_forward`, `eye_up`, `veh_eye_forward`, `veh_eye_up`,
//! `arms_in_vehicle` (true), `arms_on_fall` (false), `every_call` (true; false = turn the camera
//! from the timer only, as before, for comparison), `diag` (true: the rate report in the log),
//! `hide_body` (older than `body_shown`, which wins; true: the player's ped is invisible while VR is on), `hide_on_fall` (true: hide
//! the player's ped while fallen / ragdolling even if `hide_body` is off), `snap_turn` (0: degrees
//! a flick of the right stick turns the view at once on foot, see snap.rs; 0 = smooth turn),
//! `turn_rate` (60: degrees a second of that smooth turn, see rate.rs; 0 = the game's own speed),
//! `sharp` (true: no motion blur, depth of field, vignette, chromatic aberration, grain or lens
//! distortion while VR is on, see sharp.rs), `postfx` (true: the game's motion blur off by its own
//! settings manager while VR is on, see postfx.rs), `rt_ab` (0: seconds a phase of the ray-tracing
//! test, postfx.rs) and `rt_ab_rounds` (3).
//! Booleans take true/false,
//! 1/0, si/no, yes/no, on/off or verdadero/falso, any case; numbers take a decimal point or a
//! decimal comma. The settings in effect are logged when the mod starts.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

mod action;
mod adjust;
mod aimdot;
mod arsenal;
mod barrels;
mod blade;
mod body;
mod bodydata;
mod bodysize;
mod breathless;
mod bumps;
mod cadence;
mod camfind;
mod camrec;
mod car;
mod carhandle;
mod carry;
mod clearway;
mod climb;
mod control;
mod detail;
mod door;
mod doorway;
mod entryway;
mod eyeoff;
mod eyes;
mod eyewheel;
mod fingers;
mod firstshot;
mod follow;
mod force;
mod fxwatch;
mod gate;
mod grab;
mod ground;
mod guide;
mod handback;
mod hands;
mod handset;
mod handsonly;
mod head;
mod holds;
mod holster;
mod jumps;
mod keyhand;
mod kick;
mod lead;
mod lens;
mod locked;
mod lookback;
mod magazine;
mod memok;
mod minigame;
mod offers;
mod offhand;
mod onlyhands;
mod orbit;
mod outdark;
mod padwalk;
mod pedask;
mod phone;
mod phoneaim;
mod phoneapp;
mod phoneblack;
mod phonehand;
mod phonehooks;
mod phoneleave;
mod phonepage;
mod phoneready;
mod phonetile;
mod phoneui;
mod phonewatch;
mod pose;
mod postfx;
mod probe;
mod raising;
mod rate;
mod recoil;
mod relay;
mod reload;
mod ride;
mod rim;
mod roomstep;
mod safe;
mod samelight;
mod scan;
mod scene;
mod scope;
mod screen;
mod seat;
mod seatkeep;
mod selfdrive;
mod sharp;
mod sidestep;
mod slowmo;
mod snap;
mod spread;
mod stance;
mod standing;
mod stock;
mod strafe;
mod strands;
mod synced;
mod third;
mod thirdstick;
mod throw;
mod tool;
mod toolwatch;
mod touch;
mod traffic;
mod twohand;
mod viewport;
mod vrmenu;
mod vron;
mod wall;
mod watch;
mod wheel;
mod whichcar;
mod wires;

use alloc::rc::Rc;
use alloc::string::String;
use core::cell::{RefCell, UnsafeCell};
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper::events::GameEvent;
use viper::{
    Camera, Chord, Error, Flow, Game, Key, Mod, Result, Rotation, ScriptHandle, TaskId, Vec3,
};
use viper_rt::command::{self as raw, Args};
use viper_rt::layout::game as cmd;
use viper_rt::math::{basis, heading_of, rotation_of, wrap_angle};

// The argument is evaluated by the hook entry on every call, on whatever thread the game runs the
// cheat-input job, before VIper's dispatcher (which runs actions and timers on its home thread
// only): that is where the per-call camera update runs.
#[cfg(not(test))]
viper::register!({
    on_hook_call();
    register
});

// --- Defaults --------------------------------------------------------------------------------------

const DEFAULT_FOV: f32 = 90.0;
const MIN_FOV: f32 = 60.0;
const MAX_FOV: f32 = 120.0;
const DEFAULT_FOOT_HEIGHT: f32 = 0.66;
const DEFAULT_FOOT_FORWARD: f32 = 0.15;
const DEFAULT_VEH_HEIGHT: f32 = 0.58;
const DEFAULT_VEH_FORWARD: f32 = 0.20;
const DEFAULT_NEAR_CLIP: f32 = 0.12;
/// Closer near clip inside a vehicle cabin so the roof liner and A-pillar are not sliced open.
const DEFAULT_VEH_NEAR_CLIP: f32 = 0.05;
/// The eyes from the head bone, in the ped's axes (metres): a little forward and up.
const DEFAULT_EYE_FORWARD: f32 = 0.10;
const DEFAULT_EYE_UP: f32 = 0.07;
/// In a vehicle, keep the eyes lower than on foot so the camera stays below the car roof.
const DEFAULT_VEH_EYE_FORWARD: f32 = 0.10;
const DEFAULT_VEH_EYE_UP: f32 = 0.02;
/// The top of the steering wheel's rim below the eyes (m). Run 52: some 8 cm in the car whose end place
/// the player called good (14.6 cm less 6.0, and the headset up to 1 cm below its zero), 2 cm in the one
/// that was too low. (0.055 before, from pictures of two cars they had tuned by hand.)
const DEFAULT_VEH_EYE_RIM: f32 = 0.08;
/// (`veh_eye_reach`) With `veh_eye_forward` 0.10 the top of the rim is 0.42 m ahead of the eyes, the middle
/// of the pictures `veh_eye_rim` was taken from (0.40 to 0.45).
const DEFAULT_VEH_EYE_REACH: f32 = 0.52;
/// How quickly the camera follows the head (seconds to cover about two thirds of a move): enough
/// to take the jolts of the steps out without letting the head get in front of it.
const DEFAULT_HEAD_SMOOTH: f32 = 0.05;
/// While the head's layout is being looked for, a line with what was read every this long (us).
const HEAD_NOTE_US: u64 = 10_000_000;
/// Standing still, the body turns to where the player looks once that is this far from where it
/// faces (degrees), at this speed (degrees per second), until it faces the view again.
const DEFAULT_TURN_ANGLE: f32 = 45.0;
const DEFAULT_TURN_SPEED: f32 = 200.0;
/// Below this speed (m/s) the ped counts as standing still.
const STILL_SPEED: f32 = 0.3;
/// After a step to a side or back with empty hands, how long the ped may take to come to a stop
/// (microseconds) with its body still held (see [`stand_direction`]).
const STAND_GRACE_US: u64 = 1_500_000;
/// The player holds the aim from here (the game's aim input, 0 to 1).
const AIM_HELD: f32 = 0.3;
/// The stick rests below this (0 to 1).
const STICK_REST: f32 = 0.15;
/// The body has come round to the head within this (radians).
const STAND_ARRIVED: f32 = 0.09;
/// For the probe's line: what the last hook call held the body to (0 nothing, 1 a step to a side
/// or back, 2 standing).
static HOLD: AtomicU32 = AtomicU32::new(0);

/// balas1: a weapon already carried gets no rounds from `give_weapon` (the inventory only adds
/// ammo with a new weapon): top the rounds carried up to 60 and fill the clip. Errors only logged.
fn top_up_ammo(me: &viper::Ped<'_>, w: viper::Weapon, who: &str) {
    let had = me.ammo(w);
    if had.as_ref().map_or(true, |&n| n < 60) {
        let set = me.set_ammo(w, 60);
        let fill = me.fill_clip(w);
        viper::log!(
            "{who}: ammo for {:#010x} was {:?}, set to 60: {:?}, clip filled: {:?}",
            w.hash(),
            had,
            set,
            fill
        );
    }
}
/// giro2: calls with the body held to the head under the player's aim.
pub static AIM_HEAD_N: AtomicU32 = AtomicU32::new(0);
/// giro3: calls with the armed body eased to the head while standing.
pub static TORSO_N: AtomicU32 = AtomicU32::new(0);
/// giro2: how long after a shot the body is held to the head.
const SHOT_HOLD_US: u64 = 1_500_000;

// ---- giro3: armed, the body follows the head (and the gun hand) all the time, eased ----

/// The right hand seen from the head (world): heading (radians) and how far out flat (m), f32
/// bits, and when (us).
static HAND_YAW: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static HAND_US: AtomicU64 = AtomicU64::new(0);
/// 0.9.146 (`aim_hold`): how long after a trigger goes down the game's own camera turn is kept
/// off the view (us; a trigger is down as firstshot.rs `level` says), the right stick at rest below
/// this push and for this long (us), and a larger turn in one call taken as a jump of another
/// kind (radians), left alone.
const AIM_HOLD_US: u64 = 1_000_000;
const AIM_STICK_REST: f32 = 0.15;
const AIM_STICK_QUIET_US: u64 = 300_000;
const AIM_MAX_STEP: f32 = 1.2;
/// 0.9.162: a turn this big in one call is a cut of the game's camera, never the stick (radians);
/// it is kept off the view this long after a trigger went down (us), and while an earlier kept
/// turn has not come round. Two reached the view in a player's log: 112 deg just after the first
/// second, and 69 deg with the stick let go a moment before. Calls further apart than
/// `AIM_GAP_US` are not compared (a scene or a loading in between).
const AIM_JUMP: f32 = 0.35;
const AIM_JUMP_US: u64 = 6_000_000;
const AIM_GAP_US: u64 = 500_000;

/// Whether a turn `d` of the game's camera is kept off the view. `open`: within `AIM_HOLD_US` of
/// a trigger; `quiet`: the right stick at rest; `since_us`: since a trigger last went down;
/// `kept`: what is still off from earlier turns.
fn aim_keeps(d: f32, open: bool, quiet: bool, since_us: u64, kept: f32) -> bool {
    let cut = d.abs() > AIM_JUMP && (since_us < AIM_JUMP_US || kept.abs() > AIM_JUMP);
    d.is_finite() && (cut || open && quiet)
}
static EASE_US: AtomicU64 = AtomicU64::new(0);
/// How fast the body comes round: the time constant of the easing (s).
const TORSO_TAU_S: f32 = 0.18;
/// The right hand counts from this far out (m), fully (`TORSO_HAND_W`) from `TORSO_HAND_FULL_M`.
const TORSO_HAND_FROM_M: f32 = 0.20;
const TORSO_HAND_FULL_M: f32 = 0.40;
const TORSO_HAND_W: f32 = 0.5;

/// `steady_view`: the turn kept off the view after the game's camera turned by `d` (radians) by
/// itself; a jump of another kind is left alone.
fn steady(off: f32, d: f32) -> f32 {
    if d.is_finite() && d.abs() < AIM_MAX_STEP {
        wrap_angle(off - d)
    } else {
        off
    }
}

/// (0.9.191) Whether a cut of the game's camera from the heading `from` to `to` put it where the
/// player looks (`look`): the game takes its camera there as it starts to aim (seen at a rifle's
/// scope: 96, 97, 97 and 76 deg, each to within 4 deg of the look). The view hangs from that camera
/// and would turn as much again, away from what the player aims at.
fn cut_to_look(from: f32, to: f32, look: f32) -> bool {
    let (before, after) = (wrap_angle(from - look).abs(), wrap_angle(to - look).abs());
    after < CUT_TO_LOOK && after < before * 0.5
}
/// The barrel at a scope, or an aim just begun, may be this far from the head's look (radians).
const CUT_TO_LOOK: f32 = 0.35;

/// Where an armed body should face: the head's heading, pulled towards the gun hand held out
/// ahead (within 90 deg of the head).
fn torso_target(face: f32, now: u64) -> f32 {
    if now.saturating_sub(HAND_US.load(Ordering::Relaxed)) > 200_000 {
        return face;
    }
    let hy = f32::from_bits(HAND_YAW[0].load(Ordering::Relaxed));
    let d = f32::from_bits(HAND_YAW[1].load(Ordering::Relaxed));
    let off = wrap_angle(hy - face);
    if !(hy.is_finite() && d.is_finite() && off.is_finite())
        || off.abs() > core::f32::consts::FRAC_PI_2
    {
        return face;
    }
    let w = ((d - TORSO_HAND_FROM_M) / (TORSO_HAND_FULL_M - TORSO_HAND_FROM_M)).clamp(0.0, 1.0)
        * TORSO_HAND_W;
    wrap_angle(face + off * w)
}

/// One step of easing the body's heading `from` towards `to` (radians).
fn torso_ease(from: f32, to: f32, now: u64) -> f32 {
    let last = EASE_US.swap(now, Ordering::Relaxed);
    if !from.is_finite() {
        return to;
    }
    let dt = (now.saturating_sub(last) as f32 / 1.0e6).clamp(0.0, 0.1);
    let k = 1.0 - libm::expf(-dt / TORSO_TAU_S);
    wrap_angle(from + wrap_angle(to - from) * k)
}
/// The viewport hook was asked for (lead.rs).
static LEAD_HOOK: AtomicBool = AtomicBool::new(false);

/// Whether the headset's movement goes on the picture's frames (lead.rs): only with both settings.
/// The picture's hook itself is put in either way: it also stamps each frame with its head pose.
const fn picture_moves(camera_lead: bool, head_position: bool) -> bool {
    camera_lead && head_position
}
/// The hook of the view's shape was asked for (viewport.rs, 0.9.190).
static SHAPE_HOOK: AtomicBool = AtomicBool::new(false);
static LENS_HOOKS: AtomicBool = AtomicBool::new(false);
static SCREEN_HOOK: AtomicBool = AtomicBool::new(false);
/// 0.9.158: when the script last said the body may turn to the view (us; 0: it may not).
static TURN_OK_US: AtomicU64 = AtomicU64::new(0);
/// ... and how long that holds (us): the script runs about six times per second.
const TURN_OK_FOR_US: u64 = 700_000;
/// Whether nothing solid is near enough to be met by the body going round the eyes: else it turns
/// on its own spot (put into a wall or a car, the game throws the character out).
static TURN_ROOM: AtomicBool = AtomicBool::new(false);
/// The eye point on the ped now (its axes, flat; f32 bits), for the script to look round it.
static TURN_EYE: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// Room kept for the body round its middle (m), and how far under the middle it is looked for (m:
/// between the knees and the hips, so that bonnets and low walls count).
const TURN_BODY_M: f32 = 0.40;
const TURN_LOOK_DOWN_M: f32 = 0.35;
/// On foot the camera is placed where the eyes go every call, ahead of where the ped is by its
/// velocity for this many frames (the ped may still move this frame after the call).
const DEFAULT_LEAD_FRAMES: f32 = 1.0;
/// In a vehicle the camera is attached anew only when the eyes are this far (m) from where it is,
/// and at most once in this long (us).
const VEHICLE_REATTACH_M: f32 = 0.05;
const VEHICLE_REATTACH_US: u64 = 1_000_000;
/// The headset's place in the seat is told in the log this long (us) after its zero was taken.
const SEAT_ZERO_US: u64 = 10_000_000;
/// The same on foot with `head_move = raro` (the head bobs while running: a wider margin).
const FOOT_REATTACH_M: f32 = 0.10;
const FOOT_REATTACH_US: u64 = 1_000_000;
/// Large posture shift (entering a car, crouching, being knocked back): reattach sooner than the
/// 1 s `raro` cooldown so the camera does not sit inside the head or car roof.
const REATTACH_URGENT_M: f32 = 0.18;
const REATTACH_URGENT_US: u64 = 150_000;
/// Consecutive non-upright skeleton samples before arm IK pauses (ragdoll, knocked down).
const ARMS_FALL_STREAK: u32 = 3;
/// See [`Config::run_forward`].
const DEFAULT_RUN_FORWARD: f32 = 0.15;
/// A controller further than this from the headset (m) is not in a hand.
const MAX_HAND_FROM_HEAD: f32 = 1.3;
/// From the controller's grip (in the palm) to the wrist: back along the fingers, and towards the
/// back of the hand (m).
const DEFAULT_HAND_BACK: f32 = 0.08;
const DEFAULT_HAND_DEPTH: f32 = 0.02;

/// How the camera follows the head on foot (`head_move`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HeadMove {
    /// `raro` (the default): attached to the ped, attached anew only when the head has moved well
    /// away and at most once a second, like in a vehicle. The game moves an attached camera with
    /// the body when it draws it, so it never lags behind the head.
    Rare,
    /// `attach` (0.5): attached anew at every new offset; each new attachment makes the game drop
    /// what it kept of the frames before, and the picture smears while moving.
    Attach,
    /// `coord` (0.6): placed in the world every call, `lead_frames` ahead. The game draws it about
    /// half a metre behind where it was put while running, so the head shows.
    Coord,
}
/// The most frames of lead, set or learnt.
const MAX_LEAD_FRAMES: f32 = 6.0;
/// With `auto_lead`, where the drawn camera should be along the motion from the eyes now (m), and
/// how much of the gap one sample corrects.
const LEAD_TARGET_M: f32 = 0.05;
const LEAD_GAIN: f32 = 0.03;
/// Above this speed (m/s) the report measures where the drawn camera was.
const MOVING_SPEED: f32 = 1.5;
/// (alc1) How fast the push ahead while moving ([`Config::run_forward`]) comes and goes (m/s).
const RUN_PUSH_MPS: f32 = 0.6;
/// The push ahead applied now (m, bits).
static RUN_PUSH: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// `v` within `lo..=hi`. `f32::clamp` panics when the limits cross or are not numbers, and a panic
/// closes the game: limits worked out from the game's bones or guns go through here (then `lo`,
/// or 0 when that is no number).
pub(crate) fn within(v: f32, lo: f32, hi: f32) -> f32 {
    if lo <= hi {
        v.clamp(lo, hi)
    } else if lo.is_finite() {
        lo
    } else {
        0.0
    }
}

/// The push ahead now: a step of at most what `dt` seconds allow towards `want`.
fn run_push(want: f32, dt: f32) -> f32 {
    let now = f32::from_bits(RUN_PUSH.load(core::sync::atomic::Ordering::Relaxed));
    let step = RUN_PUSH_MPS * dt.clamp(0.0, 0.1);
    let next = if now.is_finite() && want.is_finite() {
        now + (want - now).clamp(-step, step)
    } else {
        0.0
    };
    RUN_PUSH.store(next.to_bits(), core::sync::atomic::Ordering::Relaxed);
    next
}
/// A turn ends this close to the view (radians).
const TURN_DONE: f32 = 0.05;
const MIN_FAR_CLIP: f32 = 1000.0;
/// Pose older than this (no new sequence number) counts as "no headset".
const STALE_MS: u64 = 500;
/// How often to try to open the shared block while it isn't there.
const RETRY_OPEN_MS: u64 = 1000;
/// Simulated head speed, radians per second.
const SIM_SPEED: f32 = 1.2;
/// Longest step of the simulated head, in seconds (a pause or a load in between).
const MAX_DT: f32 = 0.25;
/// Rotation order the camera commands use for (pitch, roll, heading), as in `viper::camera`.
const ROT_ORDER: u32 = 2;
/// How often the rate report goes to the log while VR is on (microseconds). Each line costs a
/// synchronous write and flush (a few ms) on the game worker that runs VIper's timer.
const DIAG_US: u64 = 30_000_000;
/// The report written when VR is turned off covers at least this long (microseconds).
const DIAG_FINAL_MIN_US: u64 = 1_000_000;
/// How long the home thread waits for a hook call that holds [`FRAME`] (microseconds). A hook call
/// holds it for a few command calls; a wait this long means that call is stuck behind something
/// the waiting thread itself holds further up its stack, and waiting on would never end.
const LOCK_WAIT_US: u64 = 50_000;
/// A Numpad0 within this long (milliseconds) of one that took back the wish for VR while another
/// script camera had the screen (vron.rs) turns VR on anyway. Long enough to read the hint (about
/// 100 characters) and then press, as it says; a press after that is a first one again.
const FORCE_WINDOW_MS: u64 = 8_000;
/// After ours is put on screen, how long (game time, ms) `IS_CAM_RENDERING` may still report it
/// not rendering (its report lags a frame or two) before that means another camera has the screen.
const SCREEN_GRACE_MS: u32 = 250;
/// A gameplay-camera angle change smaller than this (radians) counts as "unchanged".
const ROT_EPS: f32 = 1e-5;
/// Distinct hook threads counted per report.
const MAX_THREADS: usize = 16;
/// With `every_call` on, the timer still turns the camera when no hook call did for this long
/// (microseconds): a safety net, counted as `timer_writes` in the report.
const FALLBACK_US: u64 = 250_000;

// --- Shared pose block (PROTOCOLO_POSE.md) ---------------------------------------------------------

const POSE_NAME: &str = "Local\\ViperVrPose";
const POSE_MAGIC: u32 = 0x3150_5256; // "VRP1"
const POSE_SIZE: usize = 128;
const FLAG_ORIENTATION: u32 = 1;
const FLAG_POSITION: u32 = 1 << 1;
const FLAG_FOV: u32 = 1 << 3;
const FILE_MAP_READ: u32 = 0x0004;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    flags: u32,
    /// OpenXR orientation (x, y, z, w): right-handed, +Y up, -Z ahead.
    orient: [f32; 4],
    /// Where the head is (metres, OpenXR LOCAL space); meaningful with `FLAG_POSITION`.
    pos: [f32; 3],
    /// Left eye fov (angleLeft, angleRight, angleUp, angleDown), radians.
    fov_left: [f32; 4],
    /// The distance between the eyes the headset gives (m; 0: not known).
    ipd: f32,
}

/// The shape (width over height, as tangents) of the view the headset asks the game to draw. Host
/// 0.5.51 or later says a narrower one than 16:9 when it can show it (`square_view`).
fn shape_of(p: &Pose) -> Option<f32> {
    let [left, right, up, down] = p.fov_left.map(libm::tanf);
    let (w, h) = (right - left, up - down);
    (p.flags & FLAG_FOV != 0 && w > 0.1 && h > 0.1).then(|| w / h)
}

type OpenFileMappingW = unsafe extern "system" fn(u32, i32, *const u16) -> *mut c_void;
type MapViewOfFile = unsafe extern "system" fn(*mut c_void, u32, u32, u32, usize) -> *mut c_void;

struct PoseLink {
    base: usize,
    next_try_ms: u64,
    last_seq: u32,
    last_change_ms: u64,
    /// Set when the block was just opened (the caller logs it, outside the lock).
    just_opened: bool,
}

impl PoseLink {
    const fn new() -> Self {
        Self {
            base: 0,
            next_try_ms: 0,
            last_seq: 0,
            last_change_ms: 0,
            just_opened: false,
        }
    }

    fn resolve(name: &str) -> Option<*const c_void> {
        unsafe {
            viper::host::resolve_proc("kernelbase.dll", name)
                .or_else(|| viper::host::resolve_proc("kernel32.dll", name))
        }
    }

    fn try_open(&mut self, now: u64) {
        if self.base != 0 || now < self.next_try_ms {
            return;
        }
        self.next_try_ms = now + RETRY_OPEN_MS;
        let (Some(open), Some(map)) = (
            Self::resolve("OpenFileMappingW"),
            Self::resolve("MapViewOfFile"),
        ) else {
            return;
        };
        let open: OpenFileMappingW = unsafe { core::mem::transmute(open) };
        let map: MapViewOfFile = unsafe { core::mem::transmute(map) };
        let mut name: alloc::vec::Vec<u16> = POSE_NAME.encode_utf16().collect();
        name.push(0);
        let h = unsafe { open(FILE_MAP_READ, 0, name.as_ptr()) };
        if h.is_null() {
            return;
        }
        let v = unsafe { map(h, FILE_MAP_READ, 0, 0, POSE_SIZE) };
        if v.is_null() {
            return;
        }
        self.base = v as usize;
        gate::set_block(self.base);
        self.just_opened = true;
    }

    fn rd32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    fn rdf(&self, off: usize) -> f32 {
        f32::from_bits(self.rd32(off))
    }

    /// The latest pose, if the host is publishing one. After `Some`, `last_seq` is its sequence
    /// number.
    fn read(&mut self, now: u64) -> Option<Pose> {
        self.try_open(now);
        if self.base == 0 || self.rd32(0) != POSE_MAGIC {
            return None;
        }
        for _ in 0..4 {
            let s1 = self.rd32(8);
            if s1 & 1 == 1 {
                continue;
            }
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let p = Pose {
                flags: self.rd32(12),
                orient: [self.rdf(24), self.rdf(28), self.rdf(32), self.rdf(36)],
                pos: [self.rdf(40), self.rdf(44), self.rdf(48)],
                fov_left: [self.rdf(56), self.rdf(60), self.rdf(64), self.rdf(68)],
                ipd: self.rdf(52),
            };
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            if self.rd32(8) != s1 {
                continue;
            }
            if s1 != self.last_seq {
                self.last_seq = s1;
                self.last_change_ms = now;
            }
            if now.saturating_sub(self.last_change_ms) > STALE_MS || p.flags & FLAG_ORIENTATION == 0
            {
                return None;
            }
            return Some(p);
        }
        None
    }
}

// --- Shared hands block (PROTOCOLO_POSE.md) --------------------------------------------------------

const HANDS_NAME: &str = "Local\\ViperVrHands";
const HANDS_MAGIC: u32 = 0x3148_5256; // "VRH1"
const HANDS_SIZE: usize = 128;
/// Flags of one hand (the right hand's are shifted left by 8): orientation and position valid.
const HAND_PLACED: u32 = 0b11;
/// VRH1 flag (host 0.4.3 or later): the right controller's stick is at offset 112 (x, f32) and
/// 116 (y, f32), -1 to 1, x to the right.
const HANDS_STICK: u32 = 1 << 16;
/// VRH1 flag (host 0.5.40): the left grip is the game's LB (the right stick was pressed with it).
const HANDS_WHEEL: u32 = 1 << 19;
/// VRH1 flag (host 0.5.77): the left hand holds the steering wheel (its grip is not told then).
const HANDS_STEERS: u32 = 1 << 20;
/// VRH1 flag (host 0.5.82): the direction pad is held down: the game shows its markers.
const HANDS_MAP: u32 = 1 << 21;
/// Held this long the view is given up for the wheel: a short press only draws or puts away.
const WHEEL_AFTER_US: u64 = 250_000;

/// Where the two controllers are (left, right), from the host (0.3 or later): `None` for a hand
/// the headset cannot place. Same space as the head's pose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hands {
    pos: [Option<[f32; 3]>; 2],
    /// How each controller is turned (its grip pose, a quaternion x y z w), for a hand placed.
    rot: [Option<[f32; 4]>; 2],
    /// Each controller's trigger, grip and buttons (dedos; `None`: not sent).
    buttons: [Option<Buttons>; 2],
}

/// A controller's trigger and grip (0 to 1) and its buttons' bits (VRH1 hand+36, fingers.rs
/// `BTN_*` / `TOUCH_*`; `None` from a host that does not send them).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Buttons {
    trigger: f32,
    grip: f32,
    bits: Option<u32>,
}

/// VRH1 flag (host "dedos"): each hand's u32 at hand+36 holds its buttons.
const HANDS_BUTTONS: u32 = 1 << 17;

/// B held this long (us) in a seat ducks; let go, the body is up again after this.
const DUCK_HELD_US: u64 = 200_000;
/// (`veh_trunk_back`) The most the trunk leans back (m, at the head), and how long the character
/// must have sat in the seat (engine running, not getting in or out, not ducking) before it
/// does: the pose it is held in is taken then, and must be the one it drives in.
pub(crate) const TRUNK_BACK_MOST_M: f32 = 0.25;
const TRUNK_SETTLE_US: u64 = 2_000_000;
/// The seat was told of this long ago at most (us), it still counts.
const TRUNK_TOLD_US: u64 = 300_000;
/// The trunk waits this long at most for the hands on the wheel to be learnt.
const TRUNK_LEARN_US: u64 = 20_000_000;
const DUCK_UP_US: u64 = 1_200_000;

struct HandsLink {
    base: usize,
    next_try_ms: u64,
    last_seq: u32,
    last_change_ms: u64,
    just_opened: bool,
    /// (minigame.rs `Sticks`) The right stick is not the view's: it reads as at rest.
    rests: bool,
}

impl HandsLink {
    const fn new() -> Self {
        Self {
            base: 0,
            next_try_ms: 0,
            last_seq: 0,
            last_change_ms: 0,
            just_opened: false,
            rests: false,
        }
    }

    fn try_open(&mut self, now: u64) {
        if self.base != 0 || now < self.next_try_ms {
            return;
        }
        self.next_try_ms = now + RETRY_OPEN_MS;
        let (Some(open), Some(map)) = (
            PoseLink::resolve("OpenFileMappingW"),
            PoseLink::resolve("MapViewOfFile"),
        ) else {
            return;
        };
        let open: OpenFileMappingW = unsafe { core::mem::transmute(open) };
        let map: MapViewOfFile = unsafe { core::mem::transmute(map) };
        let mut name: alloc::vec::Vec<u16> = HANDS_NAME.encode_utf16().collect();
        name.push(0);
        let h = unsafe { open(FILE_MAP_READ, 0, name.as_ptr()) };
        if h.is_null() {
            return;
        }
        let v = unsafe { map(h, FILE_MAP_READ, 0, 0, HANDS_SIZE) };
        if v.is_null() {
            return;
        }
        self.base = v as usize;
        self.just_opened = true;
    }

    fn rd32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    /// The right controller's stick, sideways (-1 left to 1 right), if the host publishes it
    /// (0.4.3 or later) and the hands are fresh.
    fn right_stick(&mut self, now: u64) -> Option<f32> {
        self.right_stick_both(now).map(|[x, _]| x)
    }

    /// The same stick both ways: x to the right, y ahead. In the middle while it is not the view's (`rests`).
    fn right_stick_both(&mut self, now: u64) -> Option<[f32; 2]> {
        let held = self.right_stick_held(now);
        if self.rests {
            held.map(|_| [0.0; 2])
        } else {
            held
        }
    }

    /// And as the player holds it, whosever it is.
    fn right_stick_held(&mut self, now: u64) -> Option<[f32; 2]> {
        self.try_open(now);
        if self.base == 0 || self.rd32(0) != HANDS_MAGIC {
            return None;
        }
        for _ in 0..4 {
            let s1 = self.rd32(8);
            if s1 & 1 == 1 {
                continue;
            }
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let flags = self.rd32(12);
            let at = [112, 116].map(|o| f32::from_bits(self.rd32(o)));
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            if self.rd32(8) != s1 {
                continue;
            }
            if s1 != self.last_seq {
                self.last_seq = s1;
                self.last_change_ms = now;
            }
            if now.saturating_sub(self.last_change_ms) > STALE_MS {
                return None;
            }
            return (flags & HANDS_STICK != 0 && at.iter().all(|v| v.is_finite()))
                .then_some(at.map(|v| v.clamp(-1.0, 1.0)));
        }
        None
    }

    /// The hands now, if the host is publishing them.
    /// One controller's grip (0 to 1), straight from the block (holster.rs); `None` without it.
    fn grip(&self, k: usize) -> Option<f32> {
        if self.base == 0 || self.rd32(0) != HANDS_MAGIC {
            return None;
        }
        Some(f32::from_bits(self.rd32(32 + 40 * k.min(1) + 32))).filter(|g| g.is_finite())
    }

    /// The buttons pressed on one controller, straight from the block (fingers.rs `BTN_*`; none
    /// from a host that does not send them).
    fn pressed(&self, k: usize) -> u32 {
        if self.base == 0
            || self.rd32(0) != HANDS_MAGIC
            || self.rd32(12) & HANDS_BUTTONS == 0
            || viper_rt::sys::now_ms().saturating_sub(self.last_change_ms) > STALE_MS
        {
            return 0;
        }
        self.rd32(32 + 40 * k.min(1) + 36)
    }

    /// Both sticks are pressed now, on the controllers or (a host that tells it, VRH1 flags bit
    /// 28) on a real pad: the game's own slow motion in a vehicle (slowmo.rs). As the block has
    /// it, fresh or not: a press that stays there only keeps the view in VR.
    /// A real pad's LB is held (a host that tells it, VRH1 flags bit 29; 0 from an older one):
    /// the game's weapon wheel, which slows the game's clock too (slowmo.rs). [`Hands::wheel`]
    /// is the controllers' only.
    fn pad_wheel(&self) -> bool {
        self.base != 0 && self.rd32(0) == HANDS_MAGIC && self.rd32(12) & (1 << 29) != 0
    }

    fn sticks_both(&self) -> bool {
        if self.base == 0 || self.rd32(0) != HANDS_MAGIC {
            return false;
        }
        let flags = self.rd32(12);
        let stick = |k: usize| self.rd32(32 + 40 * k + 36) & fingers::BTN_STICK != 0;
        flags & (1 << 28) != 0 || (flags & HANDS_BUTTONS != 0 && stick(0) && stick(1))
    }

    /// The left grip is the game's LB now (host 0.5.40): the weapon wheel, once held.
    fn wheel(&self) -> bool {
        self.base != 0 && self.rd32(0) == HANDS_MAGIC && self.rd32(12) & HANDS_WHEEL != 0
    }

    /// Down is held on the direction pad (host 0.5.82): the markers in the world, once held.
    fn map(&self) -> bool {
        self.base != 0 && self.rd32(0) == HANDS_MAGIC && self.rd32(12) & HANDS_MAP != 0
    }

    /// The left hand holds the steering wheel (host 0.5.77).
    fn steers(&self) -> bool {
        self.base != 0 && self.rd32(0) == HANDS_MAGIC && self.rd32(12) & HANDS_STEERS != 0
    }

    fn read(&mut self, now: u64) -> Option<Hands> {
        self.try_open(now);
        if self.base == 0 || self.rd32(0) != HANDS_MAGIC {
            return None;
        }
        for _ in 0..4 {
            let s1 = self.rd32(8);
            if s1 & 1 == 1 {
                continue;
            }
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let flags = self.rd32(12);
            let at = |i: usize| {
                let b = 32 + 40 * i + 16;
                [0, 4, 8].map(|o| f32::from_bits(self.rd32(b + o)))
            };
            let raw = [at(0), at(1)];
            let turned =
                |i: usize| [0, 4, 8, 12].map(|o| f32::from_bits(self.rd32(32 + 40 * i + o)));
            let quats = [turned(0), turned(1)];
            let pressed = |i: usize| {
                let b = 32 + 40 * i;
                (
                    f32::from_bits(self.rd32(b + 28)),
                    f32::from_bits(self.rd32(b + 32)),
                    self.rd32(b + 36),
                )
            };
            let pressed = [pressed(0), pressed(1)];
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            if self.rd32(8) != s1 {
                continue;
            }
            if s1 != self.last_seq {
                self.last_seq = s1;
                self.last_change_ms = now;
            }
            if now.saturating_sub(self.last_change_ms) > STALE_MS {
                return None;
            }
            let placed = |i: usize| {
                ((flags >> (8 * i)) & HAND_PLACED == HAND_PLACED
                    && raw[i].iter().all(|v| v.is_finite()))
                .then_some(raw[i])
            };
            let unit = |q: [f32; 4]| (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 0.01;
            let rot = |i: usize| placed(i).and(Some(quats[i]).filter(|q| unit(*q)));
            let buttons = |i: usize| {
                let (trigger, grip, bits) = pressed[i];
                let sent = flags & HANDS_BUTTONS != 0;
                (sent || (flags >> (8 * i)) & 1 != 0).then_some(Buttons {
                    trigger,
                    grip,
                    bits: sent.then_some(bits),
                })
            };
            return Some(Hands {
                pos: [placed(0), placed(1)],
                rot: [rot(0), rot(1)],
                buttons: [buttons(0), buttons(1)],
            });
        }
        None
    }
}

// --- Shared game block (PROTOCOLO_POSE.md) ---------------------------------------------------------

const GAME_NAME: &str = "Local\\ViperVrGame";
const GAME_MAGIC: u32 = 0x3147_5256; // "VRG1"
const GAME_SIZE: usize = 64;
/// The camera is on screen and was turned with a headset pose on this call.
const GAME_HEAD_DRIVEN: u32 = 1;
/// On foot and the stick points to a side or back: the host holds the aim (the pad's left
/// trigger), so the body keeps facing the view (see strafe.rs).
const GAME_STRAFE: u32 = 1 << 1;
/// Snap turn (snap.rs; host 0.4.3 or later): the host keeps the right stick's sideways push
/// from the game and gives it `turn_rx` (offset 28, i32) instead.
const GAME_SNAP: u32 = 1 << 2;
/// (Bits 3 and 4: the holsters, holster.rs.) 0.9.87: VR is on, the player is on foot (not in a
/// vehicle) and the VR menu is closed: the host (0.5.4, `move_dir = hand`) turns the controllers'
/// left stick so that it walks where the left hand points.
const GAME_ON_FOOT: u32 = 1 << 5;
/// The view is about to jump (getting in or out of a vehicle, car.rs): the host (0.5.5) fades to
/// black for a moment.
const GAME_FADE: u32 = 1 << 6;
/// 0.9.107 (roomstep.rs, host 0.5.7): the player walked in the room: the host gives the game's
/// left stick the push at offsets 44 (x, right) and 48 (y, ahead), i32 -32767..32767, while the
/// controllers' own left stick is at rest.
const GAME_ROOM_STEP: u32 = 1 << 7;
/// 0.9.150 (host 0.5.23 / puente.3): VR is on, the player is on foot with empty hands (no weapon,
/// not even a melee one), the arms follow the controllers and the VR menu is closed: the host
/// gives the game no RT from the controllers' triggers (they close the hands into fists here,
/// fingers.rs) and presses RT for a moment when a hand with its trigger held swings fast (a
/// punch), with a buzz in that controller. LT goes to the game as ever (talk, pick up, aim).
const GAME_FISTS: u32 = 1 << 9;
/// 0.9.204 (host 0.5.111): with `GAME_NO_FIRE` (action.rs) as well, the hand is not empty but holds
/// a knife or a bat (blade.rs): the right hand alone swings it, and nothing is a fist.
/// (An older host takes both for fists that swing: the right one hits just the same.)
const GAME_BLADE: u32 = GAME_FISTS | action::GAME_NO_FIRE;
/// 0.9.180: the player sits in a vehicle, and (host 0.5.42) that this mod says so: "not on foot"
/// alone is not a seat (a scene, a load, the first calls after VR is turned on).
const GAME_IN_VEHICLE: u32 = 1 << 8;
/// What the hands ask of the host: the holsters' grips, the fists and the blade, the trigger kept
/// back until a round is in the chamber. None of it goes out in Gamepad mode (control.rs).
const GAME_GESTURES: u32 =
    holster::GAME_HOLSTER_L | holster::GAME_HOLSTER_R | GAME_FISTS | action::GAME_NO_FIRE;
const GAME_SEAT_TOLD: u32 = 1 << 25;

/// What the host is told with the hands off (Gamepad mode, the view from behind): all of it but
/// what the hands ask ([`GAME_GESTURES`]). On foot, strafing, the snap turn, the step in the
/// room: the same in both modes.
fn told_in(flags: u32, hands_off: bool) -> u32 {
    if hands_off {
        flags & !GAME_GESTURES
    } else {
        flags
    }
}
/// (padwalk.rs; a host that writes version 2 in VRG1) On foot, the left stick the game sees is to
/// be turned, any pad's: with this at offset 48 and `GAME_ROOM_STEP` clear, offset 44 is the angle
/// (f32, radians, to the left positive). Every flag bit and every other offset has an owner.
const WALK_TAG: u32 = 0x4B4C_4157; // "WALK"
/// 0.9.164 (host 0.5.32): the player has the phone out (phone.rs): the host makes the controllers'
/// right stick the direction pad and leaves B as it is.
const GAME_PHONE: u32 = 1 << 10;
/// 0.9.166 (host 0.5.33): swimming, or something to eat in the hand: the right grip goes to the game as RB (dive, eat) even with
/// `right_grip = false`.
const GAME_RB: u32 = 1 << 11;
/// 0.9.167 (host 0.5.34): on foot but using something (a cash machine...): the buttons are the
/// game's own, B is B (leave).
const GAME_USING: u32 = 1 << 12;
/// 0.9.168 (host 0.5.36): on foot, the phone comes out or goes away: B is kept from the game (it
/// crouches then, and a B too many on closing the phone left the player crouched).
const GAME_NO_B: u32 = 1 << 13;
/// (0.9.200, host 0.5.104) A cutscene of the game's, drawn around the head (scene.rs).
const GAME_SCENE: u32 = 1 << 31;
const FILE_MAP_WRITE: u32 = 0x0002;

/// What this mod did with the pose, for the host (which makes the block): written on every call
/// that turns the camera. One writer at a time: only reached through [`FRAME`].
struct GameLink {
    base: usize,
    next_try_ms: u64,
    calls: u32,
    /// Set when the block was just opened (the caller logs it, outside the lock).
    just_opened: bool,
    /// The room step's push for the host (roomstep.rs), XInput axes.
    step: Option<[i16; 2]>,
    /// (padwalk.rs) How far the host is to turn the left stick the game sees (radians, to the
    /// left positive).
    walk_turn: Option<f32>,
    /// (keyhand.rs) The right stick's push for the host, XInput axes.
    key: Option<[i16; 2]>,
    /// (wires.rs) The same while the wires' ends are together: the left stick's is its mirror.
    wires: Option<[i16; 2]>,
}

impl GameLink {
    const fn new() -> Self {
        Self {
            base: 0,
            next_try_ms: 0,
            calls: 0,
            just_opened: false,
            step: None,
            walk_turn: None,
            key: None,
            wires: None,
        }
    }

    /// The host gives the game the right stick's push under [`keyhand::TAG`] (as [`Self::turns_stick`]).
    fn takes_key(&self) -> bool {
        self.base != 0 && self.rd32(0) == GAME_MAGIC && self.rd32(4) >= keyhand::HOST
    }

    /// The host gives the game both sticks' push under [`wires::TAG`].
    fn takes_wires(&self) -> bool {
        self.base != 0 && self.rd32(0) == GAME_MAGIC && self.rd32(4) >= wires::HOST
    }

    /// The host makes the picture black while it is asked for (viewport.rs `set_dark`).
    fn takes_dark(&self) -> bool {
        self.base != 0 && self.rd32(0) == GAME_MAGIC && self.rd32(4) >= viewport::DARK_HOST
    }

    /// The host gives the game a press of the button for getting in (viewport.rs `press_enter`).
    fn takes_enter(&self) -> bool {
        self.base != 0 && self.rd32(0) == GAME_MAGIC && self.rd32(4) >= viewport::ENTER_HOST
    }

    /// The host turns the left stick by the angle under [`WALK_TAG`]: it says so with the block's
    /// version, 2 or later (it writes magic and version when it makes the block).
    fn turns_stick(&self) -> bool {
        self.base != 0 && self.rd32(0) == GAME_MAGIC && self.rd32(4) >= 2
    }

    fn try_open(&mut self, now: u64) {
        if self.base != 0 || now < self.next_try_ms {
            return;
        }
        self.next_try_ms = now + RETRY_OPEN_MS;
        let (Some(open), Some(map)) = (
            PoseLink::resolve("OpenFileMappingW"),
            PoseLink::resolve("MapViewOfFile"),
        ) else {
            return;
        };
        let open: OpenFileMappingW = unsafe { core::mem::transmute(open) };
        let map: MapViewOfFile = unsafe { core::mem::transmute(map) };
        let mut name: alloc::vec::Vec<u16> = GAME_NAME.encode_utf16().collect();
        name.push(0);
        let access = FILE_MAP_READ | FILE_MAP_WRITE;
        let h = unsafe { open(access, 0, name.as_ptr()) };
        if h.is_null() {
            return;
        }
        let v = unsafe { map(h, access, 0, 0, GAME_SIZE) };
        if v.is_null() {
            return;
        }
        self.base = v as usize;
        self.just_opened = true;
        viewport::set_game_block(self.base);
        // 0.9.143: the host's camera block (host 0.5.19 or later; none with an older host).
        let mut cam: alloc::vec::Vec<u16> = "Local\\VivrCam1".encode_utf16().collect();
        cam.push(0);
        let hc = unsafe { open(access, 0, cam.as_ptr()) };
        if !hc.is_null() {
            let vc = unsafe { map(hc, access, 0, 0, viewport::CAM_SIZE) };
            if !vc.is_null() {
                viewport::set_cam_block(vc as usize);
            }
        }
        // 0.9.180: the host's block for the rings of light (host 0.5.42 or later).
        let mut marks: alloc::vec::Vec<u16> = guide::NAME.encode_utf16().collect();
        marks.push(0);
        let hm = unsafe { open(access, 0, marks.as_ptr()) };
        if !hm.is_null() {
            // (All of it: an older host's is smaller.)
            let vm = unsafe { map(hm, access, 0, 0, 0) };
            if !vm.is_null() {
                guide::set_block(vm as usize);
            }
        }
        // The host's block for the vehicle's seat (a host with `ui_dash`; none with another).
        let mut seat: alloc::vec::Vec<u16> = seat::NAME.encode_utf16().collect();
        seat.push(0);
        let hs = unsafe { open(access, 0, seat.as_ptr()) };
        if !hs.is_null() {
            let vs = unsafe { map(hs, access, 0, 0, seat::SIZE) };
            if !vs.is_null() {
                seat::set_block(vs as usize);
            }
        }
        // The host's block for the steering wheel's place (`veh_eye_wheel`; none with an older host).
        let mut rim: alloc::vec::Vec<u16> = eyewheel::NAME.encode_utf16().collect();
        rim.push(0);
        let hr = unsafe { open(access, 0, rim.as_ptr()) };
        if !hr.is_null() {
            let vr = unsafe { map(hr, access, 0, 0, eyewheel::SIZE) };
            if !vr.is_null() {
                eyewheel::set_block(vr as usize);
            }
        }
    }

    fn rd32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    fn wr32(&self, off: usize, v: u32) {
        unsafe { core::ptr::write_volatile((self.base + off) as *mut u32, v) }
    }

    fn put(&self, flags: u32, seq: u32, fov: f32, turn_rx: i16) {
        // The pose the camera now has, for the viewport's stamp (viewport.rs).
        viewport::set_applied_seq(if flags & GAME_HEAD_DRIVEN != 0 {
            seq
        } else {
            0
        });
        if self.base == 0 || self.rd32(0) != GAME_MAGIC {
            return;
        }
        // Sequence lock: odd while the fields change.
        let s = self.rd32(8).wrapping_add(1) | 1;
        self.wr32(8, s);
        core::sync::atomic::fence(Ordering::SeqCst);
        self.wr32(12, flags);
        self.wr32(16, seq);
        self.wr32(20, self.calls);
        self.wr32(24, fov.to_bits());
        self.wr32(28, i32::from(turn_rx) as u32);
        let tagged = |push: Option<[i16; 2]>, tag| push.map(|p| (p, tag));
        let key = tagged(self.key, keyhand::TAG)
            .or(tagged(self.wires, wires::TAG))
            .filter(|_| flags != 0);
        // (A hand that copies a key reaches about: no steps of the room's then.)
        let step = self.step.filter(|_| flags != 0 && key.is_none());
        let [sx, sy] = step.unwrap_or([0, 0]);
        let walk = self
            .walk_turn
            .filter(|d| flags != 0 && step.is_none() && d.is_finite());
        if let Some((push, tag)) = key {
            self.wr32(44, keyhand::word(push));
            self.wr32(48, tag);
        } else if let Some(d) = walk {
            self.wr32(44, d.to_bits());
            self.wr32(48, WALK_TAG);
        } else {
            self.wr32(44, i32::from(sx) as u32);
            self.wr32(48, i32::from(sy) as u32);
        }
        if step.is_some() {
            self.wr32(12, flags | GAME_ROOM_STEP);
        }
        core::sync::atomic::fence(Ordering::SeqCst);
        self.wr32(8, s.wrapping_add(1));
    }

    /// One call turned the camera: with the headset pose `seq` (`driven`) or without it.
    /// `turn_rx`: snap turn on, with the right stick's sideways push the game is to see.
    fn turned(
        &mut self,
        now: u64,
        driven: bool,
        seq: u32,
        fov: f32,
        strafe: bool,
        turn_rx: Option<i16>,
        on_foot: bool,
        seated: bool,
        fists: bool,
        blade: bool,
    ) {
        self.try_open(now);
        self.calls = self.calls.wrapping_add(1);
        let now_us = viper_rt::sys::now_us();
        let phone = phone::out(now_us);
        let strafe = if strafe { GAME_STRAFE } else { 0 }
            | GAME_SEAT_TOLD
            | if seated { GAME_IN_VEHICLE } else { 0 }
            | if on_foot { GAME_ON_FOOT } else { 0 }
            | if on_foot && fists { GAME_FISTS } else { 0 }
            | if on_foot && blade { GAME_BLADE } else { 0 }
            | if phone { GAME_PHONE } else { 0 }
            | if phone && on_foot && (pedask::HELD_UP.just_no() || phoneleave::going(now_us)) {
                GAME_NO_B
            } else {
                0
            }
            | if pedask::SWIMMING.yes(now_us) || !phone && pedask::HOLDING.yes(now_us) {
                GAME_RB
            } else {
                0
            }
            | if on_foot && (pedask::ROAMING.no(now_us) || pedask::LADDER.yes(now_us)) {
                GAME_USING
            } else {
                0
            };
        let snap = if turn_rx.is_some() { GAME_SNAP } else { 0 };
        let rx = turn_rx.unwrap_or(0);
        let strafe = strafe
            | holster::flags(viper_rt::sys::now_us())
            | grab::flags()
            | touch::flags(now_us)
            | kick::flags()
            | action::flags(now_us)
            | twohand::flags(now_us)
            | ride::flags(now_us)
            | wheel::flags()
            | car::flags(now_us)
            | wires::flags(now_us);
        let strafe = strafe
            | if car::fading(viper_rt::sys::now_us()) {
                GAME_FADE
            } else {
                0
            };
        // Gamepad mode, or the view from behind (control.rs): nothing a hand does is asked of the
        // host.
        let strafe = told_in(strafe, control::hands_off());
        wheel::watch(now_us, holster::left_grip(), strafe);
        if driven {
            self.put(GAME_HEAD_DRIVEN | strafe | snap, seq, fov, rx);
        } else {
            self.put(strafe | snap, 0, fov, rx);
        }
    }

    /// One call of a cutscene drawn around the head (scene.rs), with the headset pose `seq` (0:
    /// without it): nothing of the player's is asked of the host meanwhile.
    fn scene(&mut self, now: u64, seq: u32, fov: f32) {
        self.try_open(now);
        self.calls = self.calls.wrapping_add(1);
        (self.step, self.key) = (None, None);
        let driven = if seq != 0 { GAME_HEAD_DRIVEN } else { 0 };
        self.put(driven | GAME_SCENE | GAME_SEAT_TOLD, seq, fov, 0);
    }

    /// The camera is no longer turned from here (VR off, camera gone, mod unloading).
    fn stopped(&mut self) {
        (self.step, self.key) = (None, None);
        viewport::set_dark(false, 0);
        guide::publish(0, core::iter::empty());
        self.put(0, 0, 0.0, 0);
    }
}

// --- Math ------------------------------------------------------------------------------------------

type Quat = [f32; 4]; // x, y, z, w

fn quat_mul(a: Quat, b: Quat) -> Quat {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn axis_quat(axis: usize, angle: f32) -> Quat {
    let (s, c) = (libm::sinf(angle * 0.5), libm::cosf(angle * 0.5));
    let mut q = [0.0, 0.0, 0.0, c];
    q[axis] = s;
    q
}

/// OpenXR (x right, y up, -z ahead) to game (x right, y ahead, z up).
fn xr_to_game(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], -v[2], v[1])
}

/// The head's right, forward and up vectors in the game's axes.
fn head_basis(q: Quat) -> Option<[Vec3; 3]> {
    let [x, y, z, w] = q;
    let n = libm::sqrtf(x * x + y * y + z * z + w * w);
    if !n.is_finite() || n < 1e-3 {
        return None;
    }
    let (x, y, z, w) = (x / n, y / n, z / n, w / n);
    let right = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + w * z),
        2.0 * (x * z - w * y),
    ];
    let up = [
        2.0 * (x * y - w * z),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + w * x),
    ];
    let back = [
        2.0 * (x * z + w * y),
        2.0 * (y * z - w * x),
        1.0 - 2.0 * (x * x + y * y),
    ];
    Some([
        xr_to_game(right),
        xr_to_game([-back[0], -back[1], -back[2]]),
        xr_to_game(up),
    ])
}

/// Where the camera was drawn (`drawn`, world) from the ped `ped`, in its axes: a moving
/// vehicle does not count as the eyes jumping.
fn eye_on_ped(ped: usize, drawn: Vec3) -> Vec3 {
    // SAFETY: `ped` is the live local player ped (checked by the callers).
    let (at, b) = unsafe {
        (
            viper_rt::engine::position(ped),
            viper_rt::engine::basis(ped),
        )
    };
    car::to_frame(b, drawn - at)
}

/// The player lies on the ground (a ragdoll: its axes lie down with it), not swimming.
/// (`veh_entry_view`) What the log is told of one getting in (`Frame::entry_told`; us, 0: not).
#[derive(Clone, Copy)]
struct EntryLog {
    /// The last press of the enter button on foot, and whether a vehicle was near then.
    press_us: u64,
    near: bool,
    /// The part at the door, once it ended.
    door: Option<car::DoorTimes>,
    /// The character in the vehicle (the game's word).
    in_us: u64,
    /// The game's on-foot task first seen gone after the press.
    task_gone_us: u64,
}

impl EntryLog {
    const NEW: EntryLog = EntryLog {
        press_us: 0,
        near: false,
        door: None,
        in_us: 0,
        task_gone_us: 0,
    };
}

/// (`third_place`, `third_walls`) Where the view of one getting in or out was, for its log line:
/// calls with the game's camera's place and with the settings' own, the nearest and the furthest
/// it was from the character's eyes (m), the game's camera's distance when it was not taken, and
/// whether no place had room.
#[derive(Clone, Copy)]
struct EntryCam {
    game: u32,
    own: u32,
    unchecked: u32,
    near: f32,
    far: f32,
    game_bad: Option<f32>,
    no_room: bool,
}

impl EntryCam {
    const NEW: EntryCam = EntryCam {
        game: 0,
        own: 0,
        unchecked: 0,
        near: f32::INFINITY,
        far: 0.0,
        game_bad: None,
        no_room: false,
    };

    fn line(&self) -> String {
        let mut s = String::from(" | the view's place: ");
        if self.game + self.own + self.unchecked == 0 {
            s += "no picture from behind";
        } else {
            s += &alloc::format!(
                "the game's camera in {} calls, the settings' place with the mod's look in {}, unchecked in {}; {:.2} to {:.2} m from the character's eyes",
                self.game, self.own, self.unchecked, self.near, self.far
            );
        }
        if let Some(d) = self.game_bad {
            s += &alloc::format!(
                "; the game's camera was not taken at {d:.2} m from the eyes (not one from behind)"
            );
        } else if !clearway::game() {
            s += "; third_place = own";
        }
        if self.no_room {
            s += "; no room behind or to the sides: the player's own eyes";
        }
        s
    }
}

/// (`veh_entry_view`) The tasks in the seat are watched this long after the engine started, and
/// this long in all (us).
const SEAT_AFTER_US: u64 = 2_000_000;
const SEAT_MOST_US: u64 = 40_000_000;
/// The tasks that ran in the seat during the one hotwire looked at (31-12-2026): followed from the
/// first call in the seat (pedask.rs `SeatWatch`); others are added as a sweep finds them.
const SEAT_FIRST: [u16; 4] = [46, 153, 156, 157];

/// The on-foot tasks are gone through this many times a session (pedask.rs `Sweep`).
const FOOT_SWEEPS: u32 = 20;
/// (`veh_exit_out`) The vehicle left is the one of this call (us), and the button for getting
/// out counts this long (us).
const EXIT_FRESH_US: u64 = 500_000;
const EXIT_ASKED_US: u64 = 6_000_000;
/// (doorway.rs) A character bent through a door does not read as upright for a moment: fallen only
/// after this many calls in a row (about a second; one that lies is seen at once by its axes).
const LEAVE_FALL_STREAK: u32 = 30;
/// (ground.rs) For the log: eyes too low this soon (us) after a vehicle count as thrown out of it.
const GROUND_OUT_US: u64 = 3_000_000;
/// (`veh_out_dark`) A character that stands has its head this far over its own place (m; 0.53 to 0.55
/// upright, standing.rs).
const DARK_STANDS_M: f32 = 0.40;
/// A standing character's head bone over its place (m; 0.45 to 0.66 were seen).
const LEAP_HEAD_M: f32 = 0.60;
/// The view's own place is no further than this (m) from where the camera is attached
/// (viewport.rs moves a picture by 2 m at most), and is held from there while the character goes
/// slower than this (m/s).
const GLIDE_MOST_M: f32 = 1.9;
const GLIDE_STANDS_MPS: f32 = 0.3;
/// Where the picture was held at a locked door is where it is for no longer than this (us).
const HELD_EYE_US: u64 = 100_000;
/// Nearer than this (m) to a car's middle line the character is at its seat, and climbs there no more.
const CAR_SEAT_MOST_M: f32 = 0.45;

/// The live vehicle nearest to `at` within `most` m (of its own place), with its pool slot.
/// Goes through the game's vehicles (a list is made): once a press of the enter button, not at
/// every call.
fn nearest_vehicle(at: Vec3, most: f32) -> Option<(usize, u32)> {
    use viper_rt::engine::{self, Pool};
    let mut best: Option<(usize, f32)> = None;
    for veh in Pool::Vehicles.live() {
        if !engine::plausible(veh) {
            continue;
        }
        // SAFETY: a live object of the vehicle pool.
        let d = (unsafe { engine::position(veh) } - at).length();
        if d.is_finite() && d <= most && best.is_none_or(|(_, b)| d < b) {
            best = Some((veh, d));
        }
    }
    let (veh, _) = best?;
    Some((veh, Pool::Vehicles.slot_of(veh)?))
}

/// How far the widest of the four doors people get in by is open (front and rear, left and right; 0 to
/// 1).
///
/// # Safety
/// Inside the hook, with LIVE set; `veh` is a live vehicle.
unsafe fn doors_open(veh: usize) -> f32 {
    let handle = viper_rt::engine::script_handle(veh);
    let mut most = 0.0f32;
    for door in 0..4 {
        let mut a = Args::new();
        a.push_slots(&handle);
        a.i32(door);
        // GET_VEHICLE_DOOR_ANGLE_RATIO is `(Handle, i32) -> f32` (0 for a door the vehicle has not).
        let open = raw::call(&cmd::GET_VEHICLE_DOOR_ANGLE_RATIO, &a, 1).f32();
        if open.is_finite() && open > most {
            most = open.min(1.0);
        }
    }
    most
}

/// One vehicle, for `sat_in`: its address and model (0: none).
fn seat_key(veh: usize) -> usize {
    if !viper_rt::engine::plausible(veh) {
        return 0;
    }
    veh ^ ride::model(veh).rotate_left(20)
}

/// (car.rs `exit_outward`) The heading out of the side of `veh` that `ped` is on, or why there is
/// none: what the game says of the two now.
///
/// # Safety
/// Inside the hook; `ped` is the live local player ped and `veh` a live vehicle.
unsafe fn exit_side(
    ped: usize,
    veh: usize,
    kind: ride::Ride,
    asked: bool,
    fallen: bool,
) -> core::result::Result<f32, &'static str> {
    use viper_rt::engine;
    let mut a = Args::new();
    a.push_slots(&engine::script_handle(veh));
    car::exit_outward(car::ExitSeen {
        car: kind == ride::Ride::Other,
        // GET_VEHICLE_WHEEL_COUNT is `(Handle) -> i32`.
        wheels: raw::call(&cmd::GET_VEHICLE_WHEEL_COUNT, &a, 1).i32(),
        at: engine::position(veh),
        axes: engine::basis(veh),
        speed: engine::velocity(veh).map_or(f32::NAN, |v| v.length()),
        ped: engine::position(ped),
        asked,
        fallen,
    })
}

fn lying_down(ped: usize, on_foot: bool, now_us: u64) -> bool {
    // SAFETY: `ped` is the live local player ped (checked by the callers).
    on_foot
        && !pedask::SWIMMING.yes(now_us)
        && lead::lying(unsafe { viper_rt::engine::basis(ped) }[2].z)
}

/// `v` (in a frame turned by `heading`) in world axes.
fn turn(heading: f32, v: Vec3) -> Vec3 {
    let [r, f, u] = basis(heading);
    r * v.x + f * v.y + u * v.z
}

/// Camera rotation: body heading (mouse) + optional mouse pitch + head (recentered).
fn compose(
    body_yaw: f32,
    body_pitch: f32,
    head: [Vec3; 3],
    center_yaw: f32,
    invert_roll: bool,
) -> Rotation {
    let [r, f, u] = head.map(|v| turn(-center_yaw, v));
    let pitched = |v: Vec3| {
        // Rotate about the body's right axis (x) by body_pitch.
        let (s, c) = (libm::sinf(body_pitch), libm::cosf(body_pitch));
        Vec3::new(v.x, v.y * c - v.z * s, v.y * s + v.z * c)
    };
    let [r, f, u] = [r, f, u].map(|v| turn(body_yaw, pitched(v)));
    let mut rot = rotation_of([r, f, u]);
    if invert_roll {
        rot.roll = -rot.roll;
    }
    rot
}

/// The frame `b` (right, ahead, up) tipped up by `pitch` about its own right, as [`compose`] does it.
fn tipped([r, f, u]: [Vec3; 3], pitch: f32) -> [Vec3; 3] {
    let (s, c) = (libm::sinf(pitch), libm::cosf(pitch));
    [r, f * c + u * s, u * c - f * s]
}

/// A vector from the head (OpenXR axes, headset's space) in world axes, turned as [`compose`]
/// turns the head: recentred, pitched with the body, then turned to the body's heading.
/// Where the eyes sit from the point the head turns about (the neck), in the headset's own axes
/// (+Y up, -Z ahead), metres.
const NECK_TO_EYES: [f32; 3] = [0.0, 0.11, -0.09];
/// After how long without a place from the headset (taken off) where the player stands is
/// taken again once it gives one.
const POSITION_LOST_US: u64 = 500_000;

/// The simulated headset movement's neck height when no standing place is known yet (OpenXR
/// LOCAL metres; only the movement from it counts).
const SIM_STAND_NECK_Y: f32 = 1.5;

/// The simulated headset movement `t` seconds after it was switched on: rounds of 8 s like
/// the body's own test. 0-4 s straight down and up again (0.45 m at 2 s), 4-6 s forward
/// 0.25 m and back, 6-8 s right 0.20 m and back; each leg 0.5 - 0.5 cos. Forward and right
/// are the headset's own at `yaw` (about +Y, as the simulated head turns); OpenXR axes.
fn sim_move_offset(t: f32, yaw: f32) -> [f32; 3] {
    let bump = |x: f32| 0.5 - 0.5 * libm::cosf(core::f32::consts::TAU * x);
    let t = t.max(0.0);
    let r = t - 8.0 * libm::floorf(t / 8.0);
    let (down, fwd, right) = if r < 4.0 {
        (0.45 * bump(r / 4.0), 0.0, 0.0)
    } else if r < 6.0 {
        (0.0, 0.25 * bump((r - 4.0) / 2.0), 0.0)
    } else {
        (0.0, 0.0, 0.20 * bump((r - 6.0) / 2.0))
    };
    let q = axis_quat(1, yaw);
    let f = xr_rotate(q, [0.0, 0.0, -1.0]);
    let s = xr_rotate(q, [1.0, 0.0, 0.0]);
    [f[0] * fwd + s[0] * right, -down, f[2] * fwd + s[2] * right]
}

/// `v` turned by the quaternion `q` (x, y, z, w).
fn xr_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let c1 = [
        y * v[2] - z * v[1],
        z * v[0] - x * v[2],
        x * v[1] - y * v[0],
    ];
    let c2 = [
        y * c1[2] - z * c1[1],
        z * c1[0] - x * c1[2],
        x * c1[1] - y * c1[0],
    ];
    [
        v[0] + 2.0 * (w * c1[0] + c2[0]),
        v[1] + 2.0 * (w * c1[1] + c2[1]),
        v[2] + 2.0 * (w * c1[2] + c2[2]),
    ]
}

/// Whether a quaternion reads as a turn.
fn xr_turn_ok(q: [f32; 4]) -> bool {
    let n: f32 = q.iter().map(|v| v * v).sum();
    n.is_finite() && (0.9..1.1).contains(&n)
}

/// The neck (the point the head turns about) from the headset's pose (OpenXR LOCAL space).
fn neck_of(p: &Pose) -> [f32; 3] {
    if !xr_turn_ok(p.orient) {
        return [p.pos[0], p.pos[1] - NECK_TO_EYES[1], p.pos[2]];
    }
    let e = xr_rotate(p.orient, NECK_TO_EYES);
    [p.pos[0] - e[0], p.pos[1] - e[1], p.pos[2] - e[2]]
}

/// How far the eyes are from where they would be with the head level (same heading): what
/// looking up or down moves them round the neck (OpenXR axes).
fn eyes_from_level(p: &Pose) -> [f32; 3] {
    if !xr_turn_ok(p.orient) {
        return [0.0; 3];
    }
    let f = xr_rotate(p.orient, [0.0, 0.0, -1.0]);
    let yaw = libm::atan2f(-f[0], -f[2]);
    let level = [0.0, libm::sinf(yaw * 0.5), 0.0, libm::cosf(yaw * 0.5)];
    let a = xr_rotate(p.orient, NECK_TO_EYES);
    let b = xr_rotate(level, NECK_TO_EYES);
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn headset_to_world(v: [f32; 3], body_yaw: f32, body_pitch: f32, center_yaw: f32) -> Vec3 {
    let v = turn(-center_yaw, xr_to_game(v));
    let (s, c) = (libm::sinf(body_pitch), libm::cosf(body_pitch));
    turn(
        body_yaw,
        Vec3::new(v.x, v.y * c - v.z * s, v.y * s + v.z * c),
    )
}

/// The inverse of [`headset_to_world`]: a world vector in the headset's space (OpenXR axes).
fn world_to_headset(w: Vec3, body_yaw: f32, body_pitch: f32, center_yaw: f32) -> [f32; 3] {
    let v = turn(-body_yaw, w);
    let (s, c) = (libm::sinf(body_pitch), libm::cosf(body_pitch));
    let v = Vec3::new(v.x, v.y * c + v.z * s, -v.y * s + v.z * c);
    let g = turn(center_yaw, v);
    [g.x, g.z, -g.y]
}

/// Where the fingers of a hand that holds a controller point, and its thumb's side, in the
/// headset's space (OpenXR axes), from the controller's grip pose `q`. In the grip's own axes
/// the open hand's fingers point along -Y and the thumb is towards -Z (X goes through the
/// palm). `tune` (degrees) corrects that for a controller: the hand rolled around its fingers,
/// swung towards the thumb, and bent towards the back of the hand.
fn grip_directions(q: [f32; 4], right: bool, tune: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
    let about = |axis: Vec3, deg: f32| -> [f32; 4] {
        let (s, c) = (
            libm::sinf(deg.to_radians() * 0.5),
            libm::cosf(deg.to_radians() * 0.5),
        );
        [axis.x * s, axis.y * s, axis.z * s, c]
    };
    let cross = |a: Vec3, b: Vec3| {
        Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    };
    let (mut along, mut thumb) = (Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 0.0, -1.0));
    // The back of the hand: fingers x thumb on a right hand, the other way on a left one.
    let back = |along: Vec3, thumb: Vec3| cross(along, thumb) * if right { 1.0 } else { -1.0 };
    // Rolled around the fingers (the thumb towards the back of the hand).
    thumb = head::rotate(about(along, if right { tune[0] } else { -tune[0] }), thumb);
    // Swung towards the thumb, around the line through the palm.
    let through = back(along, thumb);
    let swing = about(through, if right { tune[1] } else { -tune[1] });
    (along, thumb) = (head::rotate(swing, along), head::rotate(swing, thumb));
    // Bent towards the back of the hand, around the thumb's line.
    along = head::rotate(about(thumb, if right { -tune[2] } else { tune[2] }), along);
    let (a, t) = (head::rotate(q, along), head::rotate(q, thumb));
    (a.is_finite() && t.is_finite()).then_some(([a.x, a.y, a.z], [t.x, t.y, t.z]))
}

/// The wrist's place from the head, from the grip's (in the palm): `back` m back along the
/// fingers and `depth` m towards the back of the hand, when the hand's directions (`turn`: its
/// fingers and its thumb's side) are known.
fn wrist_from_grip(
    grip: Vec3,
    turn: Option<(Vec3, Vec3)>,
    right: bool,
    back: f32,
    depth: f32,
) -> Vec3 {
    let Some((along, thumb)) = turn else {
        return grip;
    };
    let cross = Vec3::new(
        along.y * thumb.z - along.z * thumb.y,
        along.z * thumb.x - along.x * thumb.z,
        along.x * thumb.y - along.y * thumb.x,
    );
    grip - along * back + cross * if right { depth } else { -depth }
}

/// Where a hand goes, in the ped's axes from its origin: the camera's offset on the ped (`eyes`)
/// plus the controller's place from the head (`from_head`, world axes), seen from the ped
/// (`ped_axes`: its right, forward and up in the world). `None` when it is no hand's place.
fn hand_goal(eyes: Vec3, from_head: Vec3, ped_axes: [Vec3; 3]) -> Option<Vec3> {
    let [r, f, u] = ped_axes;
    let g = eyes + Vec3::new(from_head.dot(r), from_head.dot(f), from_head.dot(u));
    (g.is_finite() && from_head.length() < MAX_HAND_FROM_HEAD).then_some(g)
}

/// One correction of the lead (frames) from one sample: the drawn camera was `ahead` metres
/// ahead of the eyes along the motion, while the ped moves `step` metres a frame.
fn next_lead(lead: f32, ahead: f32, step: f32) -> f32 {
    if step.is_nan() || step <= 0.01 || !ahead.is_finite() {
        return lead;
    }
    (lead + LEAD_GAIN * (LEAD_TARGET_M - ahead) / step).clamp(0.0, MAX_LEAD_FRAMES)
}

/// The last head, pelvis and root bone read, for the log.
fn head_line(f: &head::Follower) -> String {
    let hp = f.last.map_or(String::from("-"), |(h, p)| {
        alloc::format!(
            "head ({:.2}, {:.2}, {:.2}) pelvis ({:.2}, {:.2}, {:.2})",
            h.x,
            h.y,
            h.z,
            p.x,
            p.y,
            p.z
        )
    });
    let root = f.last_root.map_or(String::from("not a transform"), |r| {
        alloc::format!(
            "q ({:.2}, {:.2}, {:.2}, {:.2}) t ({:.2}, {:.2}, {:.2})",
            r.q[0],
            r.q[1],
            r.q[2],
            r.q[3],
            r.t.x,
            r.t.y,
            r.t.z
        )
    });
    alloc::format!(
        "{hp} root {root}{}",
        if f.with_root {
            " (added)"
        } else {
            " (left out)"
        }
    )
}

/// Where the eyes are from the head, in the ped's axes (x right, y forward): towards the view
/// (`view` heading) from the body's own (`body` heading).
fn eye_direction(view: f32, body: f32) -> Vec3 {
    let rel = wrap_angle(view - body);
    if rel.is_finite() {
        basis(rel)[1]
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    }
}

/// Standing with empty hands (the stick at rest), where the body is held facing, and whether it
/// is coming round to the head. The game itself would turn a standing ped to where it last
/// walked: after a step to a side that is a quarter turn away from the head, and the body swung
/// there and back (0.8.6). `stand`: where it is held now (`None`: it just stopped, so where it
/// faces, `heading`); `face`: where the head looks; `turn`: the angle past which the body comes
/// round to the head (`turn_body`), `None`: never. All radians. It also comes round when the
/// body itself is that far from the head, held or not: after the game's aim the game turned the
/// body away for a moment whatever it was held to (0.8.8).
fn stand_direction(
    stand: Option<f32>,
    follow: bool,
    heading: f32,
    face: f32,
    turn: Option<f32>,
) -> (f32, bool) {
    let at = stand.filter(|a| a.is_finite()).unwrap_or(heading);
    if !face.is_finite() || !at.is_finite() {
        return (at, false);
    }
    let follow = follow
        || turn.is_some_and(|t| {
            wrap_angle(face - at).abs() > t || wrap_angle(face - heading).abs() > t
        });
    if !follow {
        return (at, false);
    }
    // Coming round: held to the head itself, until the body is there.
    (face, wrap_angle(face - heading).abs() > STAND_ARRIVED)
}

/// The head bone's height (m, the ped's axes) from which the character stands, and down to which
/// it is crouched: read in the logs, 0.54 to 0.66 standing and about -0.02 in the game's crouch.
const CROUCH_BONE_UP_M: f32 = 0.45;
const CROUCH_BONE_DOWN_M: f32 = 0.10;

/// For the log, once each time the character goes into a crouch on foot or comes up from it:
/// what went before. `head`: the head bone's height (m, the ped's axes); `ago`: how long ago
/// (ms) B on the right controller and a stick's click were last down (`None`: never);
/// `up`: the headset above where the player stands straight (m); `posed`: this mod holds the
/// body lowered or bent with the headset; `began`: how long ago (ms) the head bone itself was
/// last on the other side (up before a crouch, down before standing up: the line comes later,
/// when the gliding eye point has followed it); `menu`: how long ago (ms) the VR menu was last
/// open (`None`: never). All times are said to 0.1 s.
fn crouch_line(
    down: bool,
    head: f32,
    ago: [Option<u64>; 2],
    up: Option<f32>,
    posed: bool,
    began: Option<u64>,
    menu: Option<u64>,
) -> String {
    let s = |ms: u64| ms as f32 / 1000.0;
    let button = |name: &str, ago: Option<u64>| match ago {
        // (The game's crouch follows its button within a second or so.)
        Some(ms) if ms <= 3000 => alloc::format!("{name} was down {:.1} s before", s(ms)),
        Some(ms) => alloc::format!("{name} was last down {:.1} s before", s(ms)),
        None => alloc::format!("{name} was never down"),
    };
    let asked = ago.iter().any(|a| a.is_some_and(|ms| ms <= 3000));
    alloc::format!(
        "vr crouch: the character {} (head bone at {:.2}; {}): {}, {}{}; the VR menu {}; the headset is {}; this mod {}",
        if down { "went into a crouch" } else { "is up again" },
        head,
        match (began, down) {
            (Some(ms), true) => alloc::format!("the bone itself was last up {:.1} s before", s(ms)),
            (Some(ms), false) => {
                alloc::format!("the bone itself was last down {:.1} s before", s(ms))
            }
            (None, _) => String::from("the bone itself was not seen on the other side"),
        },
        button("B on the right controller", ago[0]),
        button("a stick's click", ago[1]),
        if asked {
            ""
        } else {
            " (no button of the controllers: a real pad, the game itself, or this mod's own lowered body read as the game's)"
        },
        match menu {
            Some(0) => String::from("is open"),
            Some(ms) => alloc::format!("was last open {:.1} s before", s(ms)),
            None => String::from("was never open"),
        },
        match up {
            Some(u) if u >= 0.0 => alloc::format!("{u:.2} m above standing straight"),
            Some(u) => alloc::format!("{:.2} m below standing straight", -u),
            None => String::from("not placed"),
        },
        if posed {
            "holds the body lowered or bent with the headset"
        } else {
            "leaves the body to the game"
        }
    )
}

/// (`body_with_view`) Whether a body with empty hands is held to the view on this call, as an
/// armed one is. `on`: the setting; `pushed`: the movement stick is pushed; `sprint`: the sprint
/// is held; `games`: the body is the game's now (swimming, a ladder, the parachute, using
/// something, the phone, a menu).
fn body_with_view_now(on: bool, armed: bool, pushed: bool, sprint: bool, games: bool) -> bool {
    on && !armed && pushed && !sprint && !games
}

/// Standing still, how far to a side the view is before the body turns to it, and how fast it
/// turns (radians, radians a second): `turn_angle` and `turn_speed`; in Gamepad mode with
/// `pad_look`, a small dead zone and quickly (padwalk.rs), so that the character faces where the
/// player looks before the stick is pushed.
fn stand_turn(cfg: &Config) -> (f32, f32) {
    stand_turn_in(cfg, control::gamepad())
}

fn stand_turn_in(cfg: &Config, gamepad: bool) -> (f32, f32) {
    let (angle, speed) = (cfg.turn_angle.to_radians(), cfg.turn_speed.to_radians());
    if cfg.pad_look && gamepad {
        (angle.min(padwalk::DEAD_ZONE), speed.max(padwalk::TURN))
    } else {
        (angle, speed)
    }
}

/// One step of turning the body to the view while standing still: whether it is (still) turning,
/// and by how much to turn it now (radians, signed). `diff`: the view's heading less the body's.
fn body_turn(
    turning: bool,
    diff: f32,
    speed: f32,
    dt: f32,
    start: f32,
    rate: f32,
) -> (bool, Option<f32>) {
    let diff = wrap_angle(diff);
    if !diff.is_finite() || speed.is_nan() || speed >= STILL_SPEED {
        return (false, None);
    }
    if !turning && diff.abs() <= start {
        return (false, None);
    }
    let step = (rate * dt).clamp(0.0, diff.abs());
    let left = diff.abs() - step;
    (
        left > TURN_DONE,
        (step > 0.0).then_some(step * diff.signum()),
    )
}

/// The script director's state with no script camera on the screen (`cam_render_state`).
const CAM_STATE_OFF: u32 = 3;
/// How far the character must move (flat) for the point `off` on it (its axes) to stay where it is
/// in the world when it turns from `heading` to `heading + step`.
fn turn_round(off: Vec3, heading: f32, step: f32) -> [f32; 2] {
    let flat = Vec3::new(off.x, off.y, 0.0);
    let d = turn(heading, flat) - turn(heading + step, flat);
    [d.x, d.y]
}

// --- Configuration ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Config {
    fov: f32,
    fov_from_headset: bool,
    mouse_pitch: bool,
    invert_roll: bool,
    foot_height: f32,
    foot_forward: f32,
    veh_height: f32,
    veh_forward: f32,
    near_clip: f32,
    veh_near_clip: f32,
    /// Turn the camera on every hook call (any thread) instead of only from the timer.
    every_call: bool,
    /// Write the rate report to the log every 30 s while VR is on, and once when it goes off.
    diag: bool,
    /// Draw the player's ped invisible while VR is on (the camera is inside the head).
    hide_body: bool,
    /// (`body_shown`) What of the player's body is drawn (pose.rs `SHOW_*`): nothing, the hands,
    /// the arms, down to the waist, or all of it. `hide_body` is its "nothing".
    body_shown: u8,
    /// (`body_shown_way`, `body_shown_probe`) How the parts go (handsonly.rs `WAY_*`), and its probe.
    body_shown_way: u8,
    body_shown_probe: bool,
    /// Hide the player's ped while fallen / ragdolling (`hide_on_fall`; on by default so the
    /// tumbling head, hair and torso do not clip into the camera when `hide_body = false`).
    hide_on_fall: bool,
    /// The camera rides on the head bone (else on the fixed offsets above).
    follow_head: bool,
    eye_forward: f32,
    eye_up: f32,
    veh_eye_forward: f32,
    veh_eye_up: f32,
    /// (`veh_eye_wheel`, eyewheel.rs) In a car whose steering wheel the host sees, the eyes are set
    /// by it: the top of its rim `veh_eye_rim` (m) below them, and `veh_eye_up` on top of that.
    veh_eye_wheel: bool,
    veh_eye_rim: f32,
    /// (`veh_eye_reach`) How far ahead of them the top of its rim is at `veh_eye_forward` 0 (m; 0: the
    /// distance is the seat's own).
    veh_eye_reach: f32,
    /// (`veh_seat_keep`) Each model's seat is kept from one start of the game to the next (seatkeep.rs).
    veh_seat_keep: bool,
    /// (`veh_seat_steady`) The seat is learnt from a head at rest in the middle of it, and the
    /// headset's zero is put right once the player sits still (seat.rs).
    veh_seat_steady: bool,
    head_smooth: f32,
    /// Standing still, turn the body to the view when the player looks far to a side or behind.
    turn_body: bool,
    turn_angle: f32,
    turn_speed: f32,
    /// 0.9.158: turned every frame, round the eyes (see [`Frame::turn_body_tick`]), not by the script.
    turn_smooth: bool,
    /// 0.9.158: script cameras switched off under ours: back in the same frame.
    keep_screen: bool,
    /// How the camera follows the head on foot (`head_move`, see [`HeadMove`]); with `coord`, the
    /// ped's velocity for `lead_frames` frames is added.
    head_move: HeadMove,
    lead_frames: f32,
    /// Attached on foot: this much further ahead (m) while running.
    run_forward: f32,
    /// (`attach_smooth`) On foot with `head_move = "raro"` the camera is attached anew only now
    /// and then, so whatever moved the eye point on the body by degrees (the push ahead of a run,
    /// the head leaning into a sprint, a stance gone to) reached the picture as steps of 10 cm
    /// and more, in one picture each. With this the picture's place goes to the eye point at
    /// every call (on the viewport, with the headset's movement; `SMOOTH_MPS` at most), and the
    /// camera is attached anew under it without the picture moving. false: as before.
    attach_smooth: bool,
    /// Correct `lead_frames` while running, from where the game drew the camera (`auto_lead`).
    auto_lead: bool,
    /// Add the skeleton's root bone (the body's posture) to the head's place (`head_root`).
    head_root: bool,
    /// The player's hands go where the VR controllers are (`arms`; host 0.3 or later).
    arms: bool,
    /// A hand can be let go in a vehicle, also with no weapon out (`arms_in_vehicle`; off: the
    /// game's own arms, on the wheel or the handlebar). On, as it comes: every ride starts like
    /// that, and a short press of a hand's grip lets it follow its controller or puts it back
    /// (car.rs `HandTap`).
    arms_in_vehicle: bool,
    /// With the gun out in a vehicle, the body does not bend with the game's shot (body.rs).
    veh_hold_body: bool,
    /// Keep arm IK active while fallen / ragdolling (`arms_on_fall`; off by default).
    arms_on_fall: bool,
    /// The hands turn as the controllers do (`hand_turn`). The wrist is `hand_back` m behind the
    /// controller's grip along the fingers and `hand_depth` m towards the back of the hand; and
    /// the hand is turned from the grip by `hand_roll`, `hand_side` and `hand_bend` degrees (see
    /// [`grip_directions`]).
    hand_turn: bool,
    /// 0.9.164: the phone's screen turned to the eyes (phone.rs).
    phone_face: bool,
    /// The fingers follow the controllers (`fingers`; fingers.rs), and the palm's side turned
    /// over by hand (`finger_flip`) if they close the wrong way.
    fingers: bool,
    finger_flip: bool,
    /// (0.9.150) Fists (`fists`, idea from larp-vr 0.9.14-0.9.16, GPL-3.0,
    /// github.com/egaliTechnology/larp-vr): on foot with empty hands, a trigger closes that hand
    /// into a fist and the host (`GAME_FISTS`) turns a fast swing of it into a punch (the pad's
    /// RT for a moment) with a buzz; the triggers' own RT is not given to the game then, LT is.
    fists: bool,
    hand_back: f32,
    hand_depth: f32,
    hand_tune: [f32; 3],
    /// How much of the upper arm's turn the bones beside it take (`shoulder_follow`, 0 to 1): the
    /// shoulder's helpers, which the animation leaves as with the arm down. Off (0): turned whole
    /// they dent the shirt at the neck (0.9.1), and the sleeve is not theirs.
    shoulder_follow: f32,
    /// The clothes' bones around the arms (a sleeve's, a watch's) turn with them
    /// (`clothes_follow`): the game places them by the arm it animated, not by the arm the hands
    /// moved (0.9.2: the sleeves stayed hanging).
    clothes_follow: bool,
    /// The arm's turns are also written into the animation's frame (`arm_frame`), for what
    /// reads the arm from there and not from the skeleton's bones (0.9.6: a long sleeve stayed
    /// where the game's arm was).
    arm_frame: bool,
    /// The bones that lie on an arm without hanging from it in the skeleton turn with it
    /// (`body_follow`; 0.9.7: what a sleeve may be skinned to).
    body_follow: bool,
    /// The other skeletons the game makes from the player's body (0.9.8: maybe what the clothes
    /// are drawn from) get the player's arms too (`twin_follow`).
    twin_follow: bool,
    /// The bones that keep their place on a part of the game's arm while it moves, without
    /// hanging from the arm (`arm_follow`; 0.9.9), turn with the arms.
    arm_follow: bool,
    /// The arm posed here also goes into the animation's frame before the game's own pose
    /// solvers read it, so that the clothes the game works out there (the long sleeve) are on
    /// this arm (`arm_early`, on; 0.9.38; also Ctrl+Alt+U).
    arm_early: bool,
    /// With `arm_early`: the game's other animation layers (an idle gesture played over the
    /// standing pose, ...) get the arm too (`arm_early_layers`, on; 0.9.39).
    arm_early_layers: bool,
    /// The arms are bent by the elbows' hinges, learnt from the game's animation: the same arm
    /// whatever pose it starts from (`arm_hinge`, on; 0.9.40).
    arm_hinge: bool,
    /// Whether the game's own arm solver (the animation networks' solver of type 14) may run
    /// for the player while the arms are posed here. Off: it is blocked by the game's own
    /// block flag, so the sleeves and what hangs from the hands stay with the arms
    /// (`arm_game_solver`, off; 0.9.48).
    arm_game_solver: bool,
    /// Whether the game's idle gestures (fidgets, idle variations: arms up, hand to the face...)
    /// may play for the player while the arms are posed here. Off: they are blocked by the game's
    /// own attributes, so the arms stay the player's (`arm_game_idles`, off; 0.9.49).
    arm_game_idles: bool,
    /// For the sleeve's diagnosis (0.9.21): how far the arms posed here are from the game's own
    /// goes to the log four times a second while they are posed (`arm_gap`, off; also
    /// Ctrl+Shift+NumPor).
    arm_gap: bool,
    /// What the detour of the game's models on the animation frame does for the player
    /// (`arm_model`; 0.9.10): `feed` (the arm goes into the frame before the model reads it),
    /// `skip` (the model is not run), `leave` (only counted out), `off` (`None`: no detour).
    arm_model: Option<u32>,
    /// The player's shots leave the gun in the hand along its barrel while the mod places the
    /// right arm, and not from the camera (`hand_aim`; 0.9.11). Since 0.9.12 the line the game
    /// gives from its own pose of the gun can be moved to the hand the mod places (`hand_move`,
    /// off unless asked for: 0.9.13 measures which hand the game's line rides on).
    hand_aim: bool,
    hand_move: bool,
    /// The player's gun's muzzle record (what the game reads before it lets a shot go):
    /// `fake` (made what it would be with the gun in the game's own hand, so that the game
    /// fires wherever the hand points; the shot then gets the gun's real line), `watch` (looked
    /// at, for the log: the game then fires only while the gun points about where it aims),
    /// `off` (`None`: no detour) (`aim_record`; 0.9.14, `fake` by default since 0.9.15).
    aim_record: Option<u32>,
    /// A dot where the bullet of the gun in the hand will hit (0.9.16; since 0.9.19 a small picture
    /// on screen where the first thing the gun's line meets is). `None`: off until Ctrl+Num0 turns
    /// it on; `Some(_)`: on (`aim_dot` = `off` or `auto`). Shift+NumMenos: its next size.
    aim_dot: Option<u32>,
    /// The dot's size (`aim_dot_scale`) and how far the gun's line is followed (`aim_dot_far`,
    /// metres; the pistol's range is 250).
    aim_dot_scale: f32,
    aim_dot_far: f32,
    /// How solid the dot is (`aim_dot_alpha`, 0.2 to 1.0; 1.0: as before, nothing seen through it).
    aim_dot_alpha: f32,
    /// On foot, the body keeps facing the view while the stick points to a side or back
    /// (`strafe`, see strafe.rs; host 0.3.1 or later presses the aim for it).
    strafe: bool,
    /// With empty hands, how the mod makes the game see the ped as strafing while the stick
    /// points to a side or back (`sidestep`: the words of sidestep.rs joined by "+", the one
    /// that works is "property+body"; anything else: not at all). Needs `strafe`.
    sidestep: Option<sidestep::Method>,
    /// With a weapon in the hands the same is done as with empty hands (`sidestep_armed`), and
    /// the mod does not ask for the game's aim (which raises the weapon and shows the reticle);
    /// while the player holds the aim, the game's own aim has the body. Needs `sidestep`.
    sidestep_armed: bool,
    /// giro2: under the player's aim with the VR view the body is held to where the head looks
    /// (`aim_body_head`), not left to the game, which turns it to its own camera (only the
    /// stick's heading in VR). Needs `sidestep_armed`.
    aim_body_head: bool,
    /// While VR is on, the game's motion blur, depth of field, vignette, chromatic aberration,
    /// grain and lens distortion are off (sharp.rs).
    sharp: bool,
    /// While VR is on, the game's motion blur is off through its settings manager (postfx.rs).
    postfx: bool,
    /// The ray-tracing test (postfx.rs): seconds a phase (0: none) and rounds of four phases.
    rt_ab: u32,
    rt_ab_rounds: u32,
    /// The camera leads (0.9.58, lead.rs): on foot it sits at a fixed eye point on the body, not
    /// on the animated head bone; the headset's own movement is put on the viewport
    /// (`head_position`); the character's head turns with the view and is hidden (`head_hide`).
    camera_lead: bool,
    head_position: bool,
    head_hide: lead::HeadHide,
    /// The body crouches and leans with the headset (body.rs; `body_lean`, on by default).
    body_lean: bool,
    /// Real steps in the room walk the character (roomstep.rs; `room_step`, on by default), once
    /// the headset is `room_step_start` m from the body.
    room_step: bool,
    /// 0.9.159: the character stays under the headset every frame (follow.rs), not step by step.
    room_follow: bool,
    room_step_start: f32,
    /// The body's own test for this many seconds from its first pose after loading (body.rs;
    /// `body_test_s`, 0 = none): it crouches and leans by itself, then does what `body_lean`
    /// says. For a check with no keys and no headset.
    body_test_s: u32,
    /// The body is written into the frames of the other bone maps too (body.rs; `body_layers`,
    /// off by default: the main map only).
    body_layers: bool,
    /// (alc1) The chest turns and the shoulder goes towards a hand the arm does not reach
    /// (body.rs; `reach_help`).
    reach_help: bool,
    /// The camera on the eyes of the game's head bone, the head turned to the view (eyes.rs;
    /// `eye_follow`, experimental, off by default; on foot, with `camera_lead`), followed with these time
    /// constants (s): up and down, to the sides, ahead and back.
    eye_follow: bool,
    eye_follow_up: f32,
    eye_follow_side: f32,
    eye_follow_fwd: f32,
    /// The player's height and arm length (m; 0: measure with Ctrl+Alt+C).
    player_height: f32,
    arm_length: f32,
    /// (0.9.141) The viewport's moves (6DoF offset, alternate eyes) are put on the game's global
    /// camera too, so hair and clothes are drawn in place (viewport.rs).
    global_cam: bool,
    /// 0.9.142: with the alternate eyes, the game's clock stands still for the right eye's
    /// frame (both eyes show the same moment). Test, off by default (synced.rs).
    synced_eyes: bool,
    /// 0.9.157: each frame is drawn for one eye, in turn (`viewport::set_alternate`).
    alternate_eyes: bool,
    /// 0.9.143: inside larp-vr (it shows the game and turns the drawn view by the head itself):
    /// our camera keeps only the body's heading, the head's turn is larp-vr's; the recentre
    /// follows what larp-vr draws, and the viewport's place is not moved (larp-vr does 6DoF).
    larpvr_view: bool,
    /// (`camera = "third"`, third.rs) The view from behind the character, on foot: this far behind
    /// the point over its middle at the eyes' height, above it and to its right (m).
    third: bool,
    third_distance: f32,
    third_height: f32,
    third_side: f32,
    /// (`third_tilt`, `third_tilt_most`, orbit.rs) With the smooth stick the view tilts towards the character by
    /// this part of its way over or under them, and no further than this (degrees).
    third_tilt: f32,
    third_tilt_most: f32,
    /// (`third_come_most`, orbit.rs) And it goes back behind and to its height by itself while the character moves, no
    /// faster than this (degrees a second; 0: not at all).
    third_come_most: f32,
    /// (`third_curve`, orbit.rs) How much of the game's ball it goes over and under the character by (0 to 1).
    third_curve: f32,
    /// (`third_turn_rate`, orbit.rs) How fast the smooth stick turns it at the most (degrees a second; 0: as the
    /// game's camera). Apart from `turn_rate`, which is the turn in first person.
    third_turn_rate: f32,
    /// (`third_updown`, orbit.rs) The smooth stick goes up and down as in the game: ahead looks up, from lower down.
    third_updown_game: bool,
    /// (`third_stick`, thirdstick.rs) What the right stick does then.
    third_stick: thirdstick::Mode,
    /// (`veh_camera = "third"`) The same in a vehicle, chosen on its own: this far behind the
    /// vehicle's own place and above it (m).
    veh_third: bool,
    third_veh_distance: f32,
    third_veh_height: f32,
    /// (`crash_cinematic`, slowmo.rs) The game's slow-motion shot after a crash in a vehicle
    /// is shown (flat, the VR camera given up meanwhile). Off: first person stays, and the game
    /// is asked for its normal speed.
    crash_show: bool,
    /// (`veh_entry_hide`, car.rs `EntryHide`) Getting into a vehicle, and seated with the engine
    /// off: while the character's head is away from the view's eye its trunk is not drawn.
    veh_entry_hide: bool,
    /// (`veh_entry_arms`, car.rs `EntryArms`) Getting into a vehicle the arms are the game's own
    /// until the character sits as it drives.
    veh_entry_arms: bool,
    /// (`veh_entry_unseen`) Getting into a vehicle in first person the player's character is not
    /// drawn at all (the game's own alpha), from the first sign of it until it sits as it
    /// drives (car.rs `EntryArms`, the same time as the arms').
    veh_entry_unseen: bool,
    /// (`veh_hand_idles`; off) With `arms_in_vehicle`: the game's idle gestures of a driver (a
    /// hand to the lap) are left to play. Off, they are switched off (pose.rs `idle_tick`).
    veh_hand_idles: bool,
    /// (`veh_hands_hold`, rim.rs) With `arms_in_vehicle`: this mod holds the hands on a car's
    /// wheel, not the game's animations.
    veh_hands_hold: bool,
    /// (`veh_entry_soon`, doorway.rs `Soon`) With `veh_entry_path`: the view sets off towards the
    /// vehicle as the enter button goes down.
    veh_entry_soon: bool,
    /// (`veh_entry_path`, car.rs `Entry`) With `veh_entry_unseen`: the view's own way into the
    /// seat (down towards the dash while the engine is off, up as it starts), not the head's.
    veh_entry_path: bool,
    /// (entryway.rs `Cut`) The view from behind over at a vehicle's door: the picture comes up from the dark.
    veh_third_dim: bool,
    /// (`veh_trunk_back`, m; 0: off) Seated in a cabin in first person, with the controllers:
    /// the character's trunk leans back this far at the head, clothes and all, out of the view
    /// (body.rs bends the spine; the hips, the legs and the arms' hands stay).
    veh_trunk_back: f32,
    /// (`veh_entry_view = "third"`, car.rs `EntryView`) Getting into a vehicle and out of it is
    /// seen from behind, with the view from behind's own distances; seated and on foot the view
    /// is the player's own choice.
    veh_entry_third: bool,
    /// (`veh_exit_out`, car.rs `exit_outward`) Getting out of a car by the player's own button is
    /// seen with the own eyes, the view's heading put facing away from the vehicle at once and
    /// left there (the head turns on top of it as always); never from behind.
    veh_exit_out: bool,
    /// (`veh_exit_unseen`, doorway.rs) Getting out of a car by the player's own button the
    /// character is not drawn, and the view faces out and goes through the door by itself, until
    /// the player can walk.
    veh_exit_unseen: bool,
    /// (doorway.rs `FaceTurn`) With it, how long the view takes to turn to the door (s, for a
    /// quarter turn; 0: at once).
    veh_exit_turn: f32,
    /// (`veh_ride`, bumps.rs) Seated in first person: how much of the vehicle's fast shake is
    /// taken out of the view (off, low, medium, high, lock). Never the headset's own rotation.
    veh_ride: u8,
    /// (`veh_calm_view`, bumps.rs `calm`, car.rs `Duck::calm`) Seated in first person, what throws the vehicle
    /// or the character's head about reaches the view slowly and small, and the view stays level in a vehicle
    /// that tips over.
    veh_calm_view: bool,
    /// (`veh_ride_travel`, bumps.rs `within`) With it, so far (m) the eye goes up or down in the cabin.
    veh_ride_travel: f32,
    /// (`veh_out_dark`, outdark.rs) Out of a vehicle on its side, or thrown out of one: black until the
    /// character stands.
    veh_out_dark: bool,
    /// (`fall_calm`, ground.rs `Calm`) Knocked down in first person, the eyes' height goes down with the
    /// character and not up and down with its tumbling body.
    fall_calm: bool,
    /// (`veh_tool_view`, tool.rs) The view at a locked car's door while it is opened with a slim jim or
    /// its key copied: off, held with the character not drawn, or with it drawn.
    veh_tool_view: u8,
    /// (`pad_look`, padwalk.rs) Gamepad mode on foot: while the left stick is held the path keeps
    /// the heading it had when the stick left rest (the head looks around freely, the right
    /// stick turns it), and standing still the body turns to the view quickly.
    pad_look: bool,
    /// (`veh_phone_hand`, phone.rs) In a vehicle the hand with the phone follows its controller.
    veh_phone_hand: bool,
    /// (`body_with_view`) On foot with empty hands, the body is held to the view while the
    /// stick is pushed, as it is with a weapon in the hands (`aim_body_head`). `None` ("auto",
    /// as it comes): in Gamepad mode, where it was tried in a headset and liked better; not in
    /// Motion mode. What the player sets is over that in both.
    body_with_view: Option<bool>,
    /// (`crouch_free`, stance.rs) From the end of a short press of the crouch button the body is the
    /// game's until the character has gone down or up, and the eye point goes with its head.
    crouch_free: bool,
    /// (`veh_calm_entry`, car.rs `Entry`) Getting in, the view goes to the seat in one calm
    /// movement and does not follow the animated head.
    veh_calm_entry: bool,
    /// Snap turn (snap.rs): on foot with the headset, a flick of the right stick turns the view
    /// by this many degrees at once; 0 = the game's smooth turn.
    snap_turn: f32,
    /// (`turn_rate`, rate.rs) How fast the smooth turn goes on foot with the stick at its end, in
    /// degrees a second; 0 = as fast as the game's own.
    turn_rate: f32,
    /// In a vehicle (car.rs): the view is the vehicle's (`veh_cockpit`; false = the old way, the
    /// game's chase camera and the head bone), with this much of its pitch and roll
    /// (`veh_tilt`, 0 to 1); the headset moves the picture in the cabin (`veh_lean`); getting in
    /// and out, the picture follows the head bone smoothly (`veh_follow`).
    veh_cockpit: bool,
    veh_tilt: f32,
    veh_lean: bool,
    veh_follow: bool,
    /// A short fade to black when the view jumps getting in or out (car.rs; host 0.5.5). Off by
    /// default: the view keeps its heading instead (`veh_keep_view`), and the difference goes
    /// away as the head turns (`veh_turn_gain`, 0 to 0.4) and, on foot, by turning the game's
    /// camera under the view.
    veh_fade: bool,
    veh_keep_view: bool,
    veh_turn_gain: f32,
    /// Sitting down, the view comes round with the body at most this fast (degrees a second;
    /// 0 = only as the head turns).
    veh_sit_turn: f32,
    /// 0.9.146: on foot, the game's own turn of its camera right after a trigger is pressed (its
    /// aim, about 15 degrees) is kept off the view (the view stays; it comes round as the head
    /// turns, as after getting out of a vehicle). false = as before.
    aim_hold: bool,
    /// 0.9.151: VR comes back by itself after the player died (`back_after_death`).
    back_on_respawn: bool,
    /// 0.9.151: on foot, only the head and the right stick turn the view (see `steady_tick`).
    steady_view: bool,
}

fn f32_setting(m: &Mod, key: &str, default: f32, min: f32, max: f32) -> f32 {
    // A decimal comma (`0,30`, as written in Spanish) reads like a point.
    m.setting(key)
        .and_then(|v| v.trim().replace(',', ".").parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(default, |v| v.clamp(min, max))
}

/// The word of the setting `arm_model` for a way of the models' detour.
fn model_word(mode: u32) -> &'static str {
    match mode {
        pose::MODEL_FEED => "feed",
        pose::MODEL_SKIP => "skip",
        _ => "leave",
    }
}

/// `body_shown`'s word as a mode (pose.rs `SHOW_*`).
fn body_shown_word(w: &str) -> Option<u8> {
    Some(
        match w.trim().trim_matches('"').to_ascii_lowercase().as_str() {
            "none" => pose::SHOW_NONE,
            "hands" => pose::SHOW_HANDS,
            "arms" => pose::SHOW_ARMS,
            "torso" => pose::SHOW_TORSO,
            "full" => pose::SHOW_FULL,
            "forearms" => pose::SHOW_FOREARMS,
            _ => return None,
        },
    )
}

/// What of the body is drawn: `body_shown`, or without it the older `hands_only` and `hide_body`; with
/// none of them the hands.
fn body_shown_setting(m: &Mod) -> u8 {
    if let Some(mode) = m.setting("body_shown").and_then(body_shown_word) {
        return mode;
    }
    if bool_setting(m, "hands_only", false) || m.setting("hide_body").is_none() {
        pose::SHOW_HANDS
    } else if bool_setting(m, "hide_body", true) {
        pose::SHOW_NONE
    } else {
        pose::SHOW_FULL
    }
}

impl Config {
    /// (`body_with_view`) Whether it is on in this control mode: what the player set, else on
    /// in Gamepad mode and off in Motion mode.
    fn body_with_view_in(&self, gamepad: bool) -> bool {
        self.body_with_view.unwrap_or(gamepad)
    }
}

fn bool_setting(m: &Mod, key: &str, default: bool) -> bool {
    // Any case, as VIper's own settings (`hide_body = False` must not fall back to the default).
    match m
        .setting(key)
        .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
        .as_deref()
    {
        Some("true" | "1" | "si" | "sí" | "yes" | "on" | "verdadero") => true,
        Some("false" | "0" | "no" | "off" | "falso") => false,
        _ => default,
    }
}

/// The view from behind (third.rs): after this many frames in a row without its arm, the log says so.
const THIRD_REFUSED_SAID: u64 = 120;

/// A distance of the view from behind (third.rs): (least, most, what it is with nothing said).
fn third_setting(m: &Mod, key: &str, (least, most, default): (f32, f32, f32)) -> f32 {
    f32_setting(m, key, default, least, most)
}

impl Config {
    /// (`veh_exit_unseen`) Whether getting out can go its own way to the end: not where the view
    /// from behind takes over as soon as the character is out (it would turn to the door, the
    /// character gone, only to be cut short), nor with a camera placed in the world on foot, nor
    /// with the fade (the heading out of the door would be left between the view and the game's
    /// camera).
    fn exits_unseen(&self) -> bool {
        self.veh_exit_unseen
            && !self.third
            && (!self.veh_entry_third || self.veh_exit_out)
            && self.head_move != HeadMove::Coord
            && !self.veh_fade
    }

    const DEFAULT: Config = Config {
        fov: DEFAULT_FOV,
        fov_from_headset: true,
        mouse_pitch: false,
        invert_roll: false,
        foot_height: DEFAULT_FOOT_HEIGHT,
        foot_forward: DEFAULT_FOOT_FORWARD,
        veh_height: DEFAULT_VEH_HEIGHT,
        veh_forward: DEFAULT_VEH_FORWARD,
        near_clip: DEFAULT_NEAR_CLIP,
        veh_near_clip: DEFAULT_VEH_NEAR_CLIP,
        every_call: true,
        diag: true,
        hide_body: true,
        body_shown: pose::SHOW_NONE,
        body_shown_way: handsonly::WAY_AUTO,
        body_shown_probe: false,
        hide_on_fall: true,
        follow_head: true,
        eye_forward: DEFAULT_EYE_FORWARD,
        eye_up: DEFAULT_EYE_UP,
        veh_eye_forward: DEFAULT_VEH_EYE_FORWARD,
        veh_eye_up: DEFAULT_VEH_EYE_UP,
        veh_eye_wheel: true,
        veh_eye_rim: DEFAULT_VEH_EYE_RIM,
        veh_eye_reach: DEFAULT_VEH_EYE_REACH,
        veh_seat_keep: true,
        veh_seat_steady: true,
        head_smooth: DEFAULT_HEAD_SMOOTH,
        turn_body: true,
        turn_angle: DEFAULT_TURN_ANGLE,
        turn_speed: DEFAULT_TURN_SPEED,
        turn_smooth: true,
        keep_screen: true,
        head_move: HeadMove::Rare,
        run_forward: DEFAULT_RUN_FORWARD,
        attach_smooth: true,
        lead_frames: DEFAULT_LEAD_FRAMES,
        auto_lead: true,
        head_root: true,
        arms: true,
        arms_in_vehicle: true,
        veh_hold_body: true,
        arms_on_fall: false,
        strafe: true,
        sidestep: None,
        sidestep_armed: true,
        aim_body_head: true,
        sharp: true,
        postfx: true,
        rt_ab: 0,
        rt_ab_rounds: 3,
        camera_lead: true,
        head_position: true,
        head_hide: lead::HeadHide::Parts,
        body_lean: true,
        room_step: true,
        room_follow: true,
        room_step_start: 0.30,
        body_test_s: 0,
        body_layers: false,
        reach_help: true,
        eye_follow: false,
        eye_follow_up: 0.25,
        eye_follow_side: 0.35,
        eye_follow_fwd: 0.12,
        player_height: 0.0,
        arm_length: 0.0,
        global_cam: true,
        synced_eyes: false,
        alternate_eyes: false,
        larpvr_view: false,
        third: false,
        third_distance: third::DISTANCE.2,
        third_height: third::HEIGHT.2,
        third_side: third::SIDE.2,
        third_tilt: orbit::TILT.2,
        third_tilt_most: orbit::TILT_MOST.2,
        third_come_most: orbit::COME_MOST.2,
        third_curve: orbit::CURVE.2,
        third_turn_rate: orbit::TURN,
        third_updown_game: true,
        third_stick: thirdstick::Mode::Smooth,
        veh_third: false,
        third_veh_distance: third::VEH_DISTANCE.2,
        third_veh_height: third::VEH_HEIGHT.2,
        crash_show: true,
        veh_entry_hide: true,
        veh_entry_arms: true,
        veh_entry_unseen: true,
        veh_entry_soon: true,
        veh_hand_idles: false,
        veh_hands_hold: true,
        veh_entry_path: true,
        veh_third_dim: true,
        veh_trunk_back: 0.0,
        veh_ride: bumps::HIGH,
        veh_calm_view: true,
        veh_ride_travel: 0.05,
        veh_out_dark: true,
        fall_calm: true,
        veh_entry_third: false,
        veh_exit_out: true,
        veh_exit_unseen: true,
        veh_exit_turn: 2.5,
        veh_tool_view: tool::BARE,
        pad_look: false,
        body_with_view: None,
        crouch_free: true,
        veh_phone_hand: true,
        veh_calm_entry: true,
        snap_turn: 0.0,
        turn_rate: rate::DEFAULT,
        veh_cockpit: true,
        veh_tilt: 1.0,
        veh_lean: true,
        veh_follow: true,
        veh_fade: false,
        veh_keep_view: true,
        veh_turn_gain: 0.15,
        veh_sit_turn: 90.0,
        aim_hold: true,
        steady_view: true,
        back_on_respawn: true,
        hand_turn: true,
        phone_face: true,
        fingers: true,
        finger_flip: false,
        fists: true,
        hand_back: DEFAULT_HAND_BACK,
        hand_depth: DEFAULT_HAND_DEPTH,
        hand_tune: [0.0; 3],
        shoulder_follow: 1.0,
        clothes_follow: true,
        arm_frame: true,
        body_follow: true,
        twin_follow: true,
        arm_follow: false,
        arm_early: true,
        arm_early_layers: true,
        arm_hinge: true,
        arm_game_solver: false,
        arm_game_idles: false,
        arm_gap: false,
        arm_model: None,
        hand_aim: true,
        hand_move: false,
        aim_record: Some(pose::RECORD_FAKE),
        aim_dot: Some(0),
        aim_dot_scale: 1.0,
        aim_dot_far: 250.0,
        aim_dot_alpha: 1.0,
    };

    fn from_mod(m: &Mod) -> Self {
        Self {
            fov: f32_setting(m, "fov", DEFAULT_FOV, MIN_FOV, MAX_FOV),
            fov_from_headset: bool_setting(m, "fov_from_headset", true),
            mouse_pitch: bool_setting(m, "mouse_pitch", false),
            invert_roll: bool_setting(m, "invert_roll", false),
            foot_height: f32_setting(m, "foot_height", DEFAULT_FOOT_HEIGHT, 0.2, 1.0),
            foot_forward: f32_setting(m, "foot_forward", DEFAULT_FOOT_FORWARD, 0.0, 0.5),
            veh_height: f32_setting(m, "veh_height", DEFAULT_VEH_HEIGHT, 0.2, 1.0),
            veh_forward: f32_setting(m, "veh_forward", DEFAULT_VEH_FORWARD, 0.0, 0.6),
            near_clip: f32_setting(m, "near_clip", DEFAULT_NEAR_CLIP, 0.05, 0.6),
            veh_near_clip: f32_setting(m, "veh_near_clip", DEFAULT_VEH_NEAR_CLIP, 0.03, 0.6),
            every_call: bool_setting(m, "every_call", true),
            diag: bool_setting(m, "diag", true),
            hide_body: body_shown_setting(m) == pose::SHOW_NONE,
            body_shown: body_shown_setting(m),
            body_shown_way: match m.setting("body_shown_way") {
                Some(w) if w.contains("parts") => handsonly::WAY_PARTS,
                Some(w) if w.contains("matrices") => handsonly::WAY_MATRICES,
                _ => handsonly::WAY_AUTO,
            },
            body_shown_probe: bool_setting(m, "body_shown_probe", false),
            hide_on_fall: bool_setting(m, "hide_on_fall", true),
            follow_head: bool_setting(m, "follow_head", true),
            eye_forward: f32_setting(m, "eye_forward", DEFAULT_EYE_FORWARD, -0.1, 0.3),
            eye_up: f32_setting(m, "eye_up", DEFAULT_EYE_UP, -0.1, 0.3),
            veh_eye_forward: f32_setting(m, "veh_eye_forward", DEFAULT_VEH_EYE_FORWARD, -0.1, 0.3),
            veh_eye_up: f32_setting(m, "veh_eye_up", DEFAULT_VEH_EYE_UP, -0.30, 0.3),
            veh_eye_wheel: bool_setting(m, "veh_eye_wheel", true),
            veh_eye_rim: f32_setting(m, "veh_eye_rim", DEFAULT_VEH_EYE_RIM, -0.10, 0.20),
            veh_seat_keep: bool_setting(m, "veh_seat_keep", true),
            veh_eye_reach: match f32_setting(m, "veh_eye_reach", DEFAULT_VEH_EYE_REACH, 0.0, 0.70) {
                v if v < 0.30 => 0.0,
                v => v,
            },
            veh_seat_steady: bool_setting(m, "veh_seat_steady", true),
            head_smooth: f32_setting(m, "head_smooth", DEFAULT_HEAD_SMOOTH, 0.0, 0.5),
            turn_body: bool_setting(m, "turn_body", true),
            turn_angle: f32_setting(m, "turn_angle", DEFAULT_TURN_ANGLE, 10.0, 170.0),
            turn_speed: f32_setting(m, "turn_speed", DEFAULT_TURN_SPEED, 30.0, 720.0),
            turn_smooth: bool_setting(m, "turn_smooth", true),
            keep_screen: bool_setting(m, "keep_screen", true),
            head_move: match m
                .setting("head_move")
                .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
                .as_deref()
            {
                Some("attach" | "pegar") => HeadMove::Attach,
                Some("coord") => HeadMove::Coord,
                _ => HeadMove::Rare,
            },
            run_forward: f32_setting(m, "run_forward", DEFAULT_RUN_FORWARD, 0.0, 0.5),
            attach_smooth: bool_setting(m, "attach_smooth", true),
            lead_frames: f32_setting(m, "lead_frames", DEFAULT_LEAD_FRAMES, 0.0, MAX_LEAD_FRAMES),
            auto_lead: bool_setting(m, "auto_lead", true),
            head_root: bool_setting(m, "head_root", true),
            arms: bool_setting(m, "arms", true),
            arms_in_vehicle: bool_setting(m, "arms_in_vehicle", true),
            veh_hold_body: bool_setting(m, "veh_hold_body", true),
            arms_on_fall: bool_setting(m, "arms_on_fall", false),
            hand_turn: bool_setting(m, "hand_turn", true),
            phone_face: bool_setting(m, "phone_face", true),
            fingers: bool_setting(m, "fingers", true),
            finger_flip: bool_setting(m, "finger_flip", false),
            fists: bool_setting(m, "fists", true),
            hand_back: f32_setting(m, "hand_back", DEFAULT_HAND_BACK, 0.0, 0.2),
            hand_depth: f32_setting(m, "hand_depth", DEFAULT_HAND_DEPTH, -0.1, 0.1),
            hand_tune: ["hand_roll", "hand_side", "hand_bend"]
                .map(|key| f32_setting(m, key, 0.0, -180.0, 180.0)),
            shoulder_follow: f32_setting(m, "shoulder_follow", 1.0, 0.0, 1.0),
            clothes_follow: bool_setting(m, "clothes_follow", true),
            arm_frame: bool_setting(m, "arm_frame", true),
            body_follow: bool_setting(m, "body_follow", true),
            twin_follow: bool_setting(m, "twin_follow", true),
            arm_follow: bool_setting(m, "arm_follow", false),
            arm_early: bool_setting(m, "arm_early", true),
            arm_early_layers: bool_setting(m, "arm_early_layers", true),
            arm_hinge: bool_setting(m, "arm_hinge", true),
            arm_game_solver: bool_setting(m, "arm_game_solver", false),
            arm_game_idles: bool_setting(m, "arm_game_idles", false),
            arm_gap: bool_setting(m, "arm_gap", false),
            arm_model: match m
                .setting("arm_model")
                .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
                .as_deref()
            {
                Some("feed") => Some(pose::MODEL_FEED),
                Some("skip") => Some(pose::MODEL_SKIP),
                Some("leave") => Some(pose::MODEL_LEAVE),
                _ => None,
            },
            hand_aim: bool_setting(m, "hand_aim", true),
            hand_move: bool_setting(m, "hand_move", false),
            aim_record: match m
                .setting("aim_record")
                .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
                .as_deref()
            {
                Some("off") => None,
                Some("watch") => Some(pose::RECORD_WATCH),
                _ => Some(pose::RECORD_FAKE),
            },
            aim_dot: match m
                .setting("aim_dot")
                .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
                .as_deref()
            {
                Some("off" | "no" | "false" | "0") => None,
                None | Some("" | "auto" | "on" | "true" | "si" | "sí") => Some(0),
                Some(w) => Some(
                    w.strip_prefix("0x")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .unwrap_or_else(|| viper_rt::hash::joaat(w)),
                ),
            },
            aim_dot_scale: f32_setting(m, "aim_dot_scale", 1.0, 0.01, 50.0),
            aim_dot_far: f32_setting(m, "aim_dot_far", 250.0, 1.0, 250.0),
            aim_dot_alpha: f32_setting(m, "aim_dot_alpha", 1.0, 0.2, 1.0),
            strafe: bool_setting(m, "strafe", true),
            sidestep: sidestep::Method::parse(
                m.setting("sidestep")
                    .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
                    .as_deref(),
            ),
            sidestep_armed: bool_setting(m, "sidestep_armed", true),
            aim_body_head: bool_setting(m, "aim_body_head", true),
            sharp: bool_setting(m, "sharp", true),
            postfx: bool_setting(m, "postfx", true),
            rt_ab: f32_setting(m, "rt_ab", 0.0, 0.0, 120.0) as u32,
            rt_ab_rounds: f32_setting(m, "rt_ab_rounds", 3.0, 1.0, 20.0) as u32,
            camera_lead: bool_setting(m, "camera_lead", true),
            head_position: bool_setting(m, "head_position", true),
            head_hide: lead::HeadHide::parse(m.setting("head_hide")),
            body_lean: bool_setting(m, "body_lean", true),
            room_step: bool_setting(m, "room_step", true),
            room_follow: bool_setting(m, "room_follow", true),
            room_step_start: f32_setting(m, "room_step_start", 0.30, 0.15, 1.0),
            body_test_s: f32_setting(m, "body_test_s", 0.0, 0.0, 600.0) as u32,
            body_layers: bool_setting(m, "body_layers", false),
            reach_help: bool_setting(m, "reach_help", true),
            eye_follow: bool_setting(m, "eye_follow", false),
            eye_follow_up: f32_setting(m, "eye_follow_up", 0.25, 0.0, 2.0),
            eye_follow_side: f32_setting(m, "eye_follow_side", 0.35, 0.0, 2.0),
            eye_follow_fwd: f32_setting(m, "eye_follow_fwd", 0.12, 0.0, 2.0),
            player_height: f32_setting(m, "player_height", 0.0, 0.0, 2.3),
            arm_length: f32_setting(m, "arm_length", 0.0, 0.0, 0.9),
            global_cam: bool_setting(m, "global_cam", true),
            synced_eyes: bool_setting(m, "synced_eyes", false),
            alternate_eyes: bool_setting(m, "alternate_eyes", false),
            larpvr_view: bool_setting(m, "larpvr_view", false),
            third: m.setting("camera").and_then(third::parse).unwrap_or(false),
            third_distance: third_setting(m, "third_distance", third::DISTANCE),
            third_height: third_setting(m, "third_height", third::HEIGHT),
            third_side: third_setting(m, "third_side", third::SIDE),
            third_tilt: third_setting(m, "third_tilt", orbit::TILT),
            third_tilt_most: third_setting(m, "third_tilt_most", orbit::TILT_MOST),
            third_come_most: third_setting(m, "third_come_most", orbit::COME_MOST),
            third_curve: third_setting(m, "third_curve", orbit::CURVE),
            third_turn_rate: f32_setting(m, "third_turn_rate", orbit::TURN, 0.0, rate::MOST),
            third_updown_game: m
                .setting("third_updown")
                .and_then(orbit::updown)
                .unwrap_or(true),
            third_stick: m
                .setting("third_stick")
                .and_then(thirdstick::parse)
                .unwrap_or(thirdstick::Mode::Smooth),
            veh_third: m
                .setting("veh_camera")
                .and_then(third::parse)
                .unwrap_or(false),
            third_veh_distance: third_setting(m, "third_veh_distance", third::VEH_DISTANCE),
            third_veh_height: third_setting(m, "third_veh_height", third::VEH_HEIGHT),
            crash_show: m
                .setting("crash_cinematic")
                .and_then(slowmo::parse)
                .unwrap_or(true),
            veh_entry_hide: bool_setting(m, "veh_entry_hide", true),
            veh_entry_arms: bool_setting(m, "veh_entry_arms", true),
            veh_entry_unseen: bool_setting(m, "veh_entry_unseen", true),
            veh_entry_soon: bool_setting(m, "veh_entry_soon", true),
            veh_hand_idles: bool_setting(m, "veh_hand_idles", false),
            veh_hands_hold: bool_setting(m, "veh_hands_hold", true),
            veh_entry_path: bool_setting(m, "veh_entry_path", true),
            veh_third_dim: bool_setting(m, "veh_third_dim", true),
            veh_trunk_back: f32_setting(m, "veh_trunk_back", 0.0, 0.0, TRUNK_BACK_MOST_M),
            veh_entry_third: m
                .setting("veh_entry_view")
                .and_then(third::parse)
                .unwrap_or(false),
            veh_exit_out: bool_setting(m, "veh_exit_out", true),
            veh_exit_unseen: bool_setting(m, "veh_exit_unseen", true),
            veh_exit_turn: f32_setting(m, "veh_exit_turn", 2.5, 0.0, 5.0),
            veh_calm_view: bool_setting(m, "veh_calm_view", true),
            veh_ride_travel: f32_setting(m, "veh_ride_travel", 0.05, 0.02, 0.12),
            veh_out_dark: bool_setting(m, "veh_out_dark", true),
            fall_calm: bool_setting(m, "fall_calm", true),
            veh_ride: m
                .setting("veh_ride")
                .and_then(bumps::parse)
                .unwrap_or(bumps::HIGH),
            veh_tool_view: m
                .setting("veh_tool_view")
                .and_then(tool::parse)
                .unwrap_or(tool::BARE),
            pad_look: bool_setting(m, "pad_look", false),
            crouch_free: bool_setting(m, "crouch_free", true),
            veh_phone_hand: bool_setting(m, "veh_phone_hand", true),
            body_with_view: match m
                .setting("body_with_view")
                .map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
                .as_deref()
            {
                Some("true" | "1" | "si" | "sí" | "yes" | "on" | "verdadero") => Some(true),
                Some("false" | "0" | "no" | "off" | "falso") => Some(false),
                _ => None,
            },
            veh_calm_entry: bool_setting(m, "veh_calm_entry", true),
            snap_turn: f32_setting(m, "snap_turn", 0.0, 0.0, 90.0),
            turn_rate: f32_setting(m, "turn_rate", rate::DEFAULT, 0.0, rate::MOST),
            veh_cockpit: bool_setting(m, "veh_cockpit", true),
            veh_tilt: f32_setting(m, "veh_tilt", 1.0, 0.0, 1.0),
            veh_lean: bool_setting(m, "veh_lean", true),
            veh_follow: bool_setting(m, "veh_follow", true),
            veh_fade: bool_setting(m, "veh_fade", false),
            veh_keep_view: bool_setting(m, "veh_keep_view", true),
            veh_turn_gain: f32_setting(m, "veh_turn_gain", 0.15, 0.0, 0.4),
            veh_sit_turn: f32_setting(m, "veh_sit_turn", 90.0, 0.0, 360.0),
            aim_hold: bool_setting(m, "aim_hold", true),
            steady_view: bool_setting(m, "steady_view", true),
            back_on_respawn: bool_setting(m, "back_on_respawn", true),
        }
    }

    /// Where the view from behind is from the camera's pivot (third.rs).
    fn third_shape(&self) -> third::Shape {
        third::Shape {
            distance: self.third_distance,
            height: self.third_height,
            side: self.third_side,
        }
    }

    fn offset_for(&self, in_vehicle: bool) -> Vec3 {
        if in_vehicle {
            Vec3::new(0.0, self.veh_forward, self.veh_height)
        } else {
            Vec3::new(0.0, self.foot_forward, self.foot_height)
        }
    }

    fn near_clip_for(&self, in_vehicle: bool) -> f32 {
        if in_vehicle {
            self.veh_near_clip
        } else {
            self.near_clip
        }
    }

    /// (`veh_eye_wheel`) What counts of these for eyewheel.rs.
    fn eye_wheel_set(&self) -> eyewheel::Set {
        eyewheel::Set {
            on: self.veh_eye_wheel && self.veh_cockpit && self.head_position,
            below: self.veh_eye_rim,
            up: self.veh_eye_up,
            reach: self.veh_eye_reach,
        }
    }

    fn eye_offset_for(&self, on_foot: bool) -> (f32, f32) {
        if on_foot {
            (self.eye_forward, self.eye_up)
        } else {
            (self.veh_eye_forward, self.veh_eye_up)
        }
    }
}

/// Whether VR arm IK should run on this call or pause so the game's own animation keeps the arms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ArmPause {
    Active,
    Vehicle,
    Fallen,
}

fn arm_pause(
    on_foot: bool,
    armed: bool,
    fallen: bool,
    arms_in_vehicle: bool,
    arms_on_fall: bool,
) -> ArmPause {
    if !on_foot && !armed && !arms_in_vehicle {
        ArmPause::Vehicle
    } else if fallen && !arms_on_fall {
        ArmPause::Fallen
    } else {
        ArmPause::Active
    }
}

/// 0.9.152: the game draws a camera of its own over ours while `IS_CAM_RENDERING` still names ours:
/// the shot after an arrest or a respawn, which holds until the player moves. The frames tell: they
/// have that camera's field of view (38 degrees there), not ours (99). Shown around the head they
/// would be a wrong picture stuck to it, with the character headless in it: meanwhile the view is
/// given up, as in a cutscene, and the host shows the flat screen.
#[derive(Clone, Copy, Debug, Default)]
struct OtherView {
    since_us: u64,
    frames: u64,
    on: bool,
}

/// How far apart (deg) the two fields of view are when the frame is another camera's.
const OTHER_FOV_DEG: f32 = 4.0;
/// How long the frames have to be another camera's: a script that switches ours off for a moment
/// is over sooner (0.5 s at most in the logs), and the host leaves out such frames for 0.7 s.
const OTHER_VIEW_US: u64 = 600_000;
/// How far (m) the player may have gone meanwhile for the view to go on where it looked.
const OTHER_STAYED_M: f32 = 4.0;
/// And how long it may have lasted: the shot after an arrest holds until the player moves.
const OTHER_SHORT_US: u64 = 5_000_000;

impl OtherView {
    /// One timer run: the newest frame's fov and count, the fov ours was given, and the one a camera of
    /// ours is made with. Whether another camera has the picture now.
    ///
    /// 0.9.184: `made` too. After a death or the weapon wheel ours is a new camera, still with the fov
    /// it was made with (90, not the headset's 99): taken for another's, the view stayed flat until VR
    /// was turned off and on.
    fn step(&mut self, now_us: u64, (drawn, frames): (f32, u64), ours: f32, made: f32) -> bool {
        // No new frame (loading), or a number that is no fov: as it was.
        if frames == self.frames
            || !(1.0..=170.0).contains(&drawn)
            || !(1.0..=170.0).contains(&ours)
        {
            return self.on;
        }
        self.frames = frames;
        if (drawn - ours).abs() <= OTHER_FOV_DEG || (drawn - made).abs() <= OTHER_FOV_DEG {
            self.since_us = 0;
            self.on = false;
        } else if self.since_us == 0 {
            self.since_us = now_us.max(1);
        } else if now_us.saturating_sub(self.since_us) >= OTHER_VIEW_US {
            self.on = true;
        }
        self.on
    }
}

fn should_hide_body(hide_body: bool, hide_on_fall: bool, lost_screen: bool, fallen: bool) -> bool {
    !lost_screen && (hide_body || (hide_on_fall && fallen))
}

/// The timer shows the character early in its run: a scene, or the view is from behind (third.rs), where all
/// of it is drawn. Unless it is hidden for the cut to its own eyes, which is about to come (entryway.rs).
fn shows_early(lost_screen: bool, third: bool, getting_in: bool) -> bool {
    lost_screen || (third && !getting_in)
}

/// ... and whether it is hidden at the end of the run (`hides`: what [`should_hide_body`] said). `getting_in`
/// has to be the same reading as for [`shows_early`]: the hook may change it meanwhile.
fn hides_late(third: bool, getting_in: bool, hides: bool) -> bool {
    (!third || getting_in) && hides
}

/// The character's own alpha, from what was `read` before it is hidden. Never 0: in the run that gave it back
/// it still reads what this mod had set (the game's own comes a frame later), and kept as its own it would
/// leave the character unseen for good.
fn own_alpha(read: Option<u8>) -> u8 {
    read.filter(|a| *a != 0).unwrap_or(255)
}

/// (`attach_smooth`) The picture's eye goes to the eye point this fast at most (m/s), at once
/// when it is farther than this (m: another body, a fall), and the character counts as standing
/// under this speed (m/s).
const SMOOTH_MPS: f32 = 1.5;
/// ... and this fast while it goes with the head for the crouch button (stance.rs).
const ASKED_MPS: f32 = 4.0;
const SMOOTH_SNAP_M: f32 = 0.8;
const SMOOTH_STILL_MPS: f32 = 0.5;
/// (`attach_smooth`) Moving, the camera is attached anew only when the eye point is this far to
/// a side or ahead of it (m).
const SMOOTH_FAR_M: f32 = 0.40;

/// (`attach_smooth`) Where the picture's eye is on the body (the ped's axes) `dt` seconds after
/// it was at `at`, on its way to `want`.
fn eye_slide(at: Option<Vec3>, want: Vec3, dt: f32, asked: bool) -> Vec3 {
    let Some(at) = at.filter(|a| a.is_finite() && dt > 0.0) else {
        return want;
    };
    let d = want - at;
    let mps = if asked { ASKED_MPS } else { SMOOTH_MPS };
    let (far, most) = (d.length(), mps * dt);
    if far.is_nan() || far <= most || far > SMOOTH_SNAP_M {
        want
    } else {
        at + d * (most / far)
    }
}

/// (`attach_smooth`) Whether the camera is attached anew at `want` now, `since_us` after the
/// last time: for a change of height as before (the body's size is read from it); to a side
/// or ahead only standing, or well away, since the picture does not wait for it.
fn smooth_reattach(applied: Option<Vec3>, want: Vec3, since_us: u64, moving: bool) -> bool {
    let Some(a) = applied else { return true };
    let d = want - a;
    let (up, flat) = (d.z.abs(), libm::sqrtf(d.x * d.x + d.y * d.y));
    if !(up.is_finite() && flat.is_finite()) {
        return false;
    }
    (since_us >= FOOT_REATTACH_US
        && (up >= FOOT_REATTACH_M || flat >= SMOOTH_FAR_M || (flat >= FOOT_REATTACH_M && !moving)))
        || (up >= REATTACH_URGENT_M && since_us >= REATTACH_URGENT_US)
}

/// Whether an attached camera should be re-attached at `off` (in ped axes) now, `since_us` after
/// the previous attachment.
fn should_reattach(
    applied: Option<Vec3>,
    off: Vec3,
    since_us: u64,
    on_foot: bool,
    rare: bool,
) -> bool {
    let Some(a) = applied else { return true };
    let dist = (a - off).length();
    if dist < 0.002 {
        return false;
    }
    if !rare {
        return true;
    }
    let (far, every) = if on_foot {
        (FOOT_REATTACH_M, FOOT_REATTACH_US)
    } else {
        (VEHICLE_REATTACH_M, VEHICLE_REATTACH_US)
    };
    (dist >= far && since_us >= every)
        || (dist >= REATTACH_URGENT_M && since_us >= REATTACH_URGENT_US)
}

/// Seated: what the picture's place has of the way from where the camera is attached to the eye
/// point `off` (the ped's axes, m), and whether the camera is attached anew for it, `since_us`
/// after the last time. `carries`: the picture can be moved and the eye point holds still. Without
/// this a Seat height changed by less than `VEHICLE_REATTACH_M`, or the last of the way after the
/// character sat up, was never seen, and the height over the steering wheel (`veh_eye_wheel`) was
/// that much off. Far away the camera is attached there as before.
fn seat_way(applied: Option<Vec3>, off: Vec3, since_us: u64, carries: bool) -> (Vec3, bool) {
    let zero = Vec3::new(0.0, 0.0, 0.0);
    let Some(a) = applied.filter(|_| carries) else {
        return (zero, should_reattach(applied, off, since_us, false, true));
    };
    let way = off - a;
    if !way.is_finite() {
        return (zero, false);
    }
    if way.length() >= REATTACH_URGENT_M && since_us >= REATTACH_URGENT_US {
        return (zero, true);
    }
    (way, false)
}

// --- State of the home thread (actions, timer) -------------------------------------------------------

struct State {
    config: Config,
    enabled: bool,
    paused_for_cutscene: bool,
    /// 0.9.152: a camera of the game's own is drawn over ours (see [`OtherView`]).
    other_view: OtherView,
    /// Where the player was when it began.
    other_from: Option<(Vec3, u64)>,
    cam: Option<Camera>,
    tick: Option<TaskId>,
    attached: Option<(usize, u32, bool)>,
    /// The near plane the camera has is the one for the view from behind (third.rs).
    clip_third: bool,
    /// The game's clock against the real one (slowmo.rs), and whether the VR camera is given up
    /// now for the game's slow-motion shot (`crash_cinematic = "show"`).
    clock: slowmo::Clock,
    cine: bool,
    /// (`crash_cinematic = false`) The game is asked for its normal speed meanwhile.
    cancel: slowmo::Cancel,
    /// What the timer saw of the vehicle and the sticks lately, and what the slow clock that is
    /// on now was judged to be when it began (`None`: the clock is not slow).
    /// The engine of the player's vehicle at the last run (car.rs): its start re-seats the view.
    engine: car::Engine,
    /// (minigame.rs) The vehicle whose wires may begin.
    seat: minigame::Seat,
    evidence: slowmo::Evidence,
    slow_kind: Option<slowmo::Kind>,
    /// The ped drawn invisible (`hide_body`), to show again: kept by handle, so a ped the game
    /// switched away from (another character) still gets its alpha back.
    hidden: Option<ScriptHandle>,
    /// The alpha that ped had before it was hidden (255: as the game draws it by itself).
    hidden_was: u8,
    /// (`body_shown`) What of the player is drawn (handsonly.rs).
    handsonly: handsonly::State,
    bodydata: bodydata::State,
    strands: strands::State,
    /// The game has reported our camera on screen since we last put it there, in a report taken at
    /// least [`SCREEN_GRACE_MS`] after (`IS_CAM_RENDERING` lags a frame or two behind
    /// `render_cameras`, so a sooner report may still describe the frames before). Then "not
    /// rendering" means that another script's camera took the screen.
    seen_on_screen: bool,
    /// `IS_CAM_RENDERING` has reported one of our cameras on screen at least once (it sees VIper's
    /// cameras): then "not rendering" also means another camera has the screen once
    /// [`SCREEN_GRACE_MS`] have passed since ours was put there, even if no run saw it in between
    /// (a mission shot that starts right after ours took the screen back).
    ever_seen: bool,
    /// Game time (ms) when ours was last put on screen (VR on, re-created, taken back).
    rendered_at: u32,
    /// When (VIper's clock, ms) a wish for VR was last taken back (vron.rs), or VR refused, while
    /// another script camera had the screen: a press soon after forces VR on.
    refused_at: Option<u64>,
    /// A [`deactivate`] that could not take [`FRAME`] is queued for the next run: until it has run,
    /// VR is not turned on again (it would turn that new session off and leave its camera behind).
    pending_off: bool,
    /// The view is given up for the weapon wheel, and since when its button is held.
    wheel: bool,
    wheel_since: u64,
    /// The body is being turned to the view (`turn_body`), and when the last run was (us).
    turning: bool,
    turn_us: u64,
    /// Body turns made since VR was switched on (the first one is logged).
    turns: u32,
}

type Shared = Rc<RefCell<State>>;

// --- State of the per-call update (any thread) -------------------------------------------------------

/// A lock around state that VIper's home thread (actions, timer) and every hook call (any thread)
/// share. Each side holds it for a few command calls (microseconds). Not re-entrant: never take it
/// inside its own closure.
struct Locked<T> {
    busy: AtomicBool,
    /// The thread holding it (0: none), so a thread never waits for itself.
    owner: AtomicU32,
    value: UnsafeCell<T>,
}

// SAFETY: `value` is only reached while `busy` is held; its acquire/release order the accesses.
unsafe impl<T: Send> Sync for Locked<T> {}

impl<T> Locked<T> {
    const fn new(value: T) -> Self {
        Self {
            busy: AtomicBool::new(false),
            owner: AtomicU32::new(0),
            value: UnsafeCell::new(value),
        }
    }

    fn run<R>(&self, thread: u32, f: impl FnOnce(&mut T) -> R) -> R {
        self.owner.store(thread, Ordering::Relaxed);
        // SAFETY: `busy` is held by this thread.
        let r = f(unsafe { &mut *self.value.get() });
        self.owner.store(0, Ordering::Relaxed);
        self.busy.store(false, Ordering::Release);
        r
    }

    /// Runs `f`, or returns `None` at once while another thread holds the lock (hook calls: a
    /// game thread never waits for us).
    fn try_with<R>(&self, thread: u32, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        if self.busy.swap(true, Ordering::Acquire) {
            return None;
        }
        Some(self.run(thread, f))
    }

    /// Runs `f`, waiting while a hook call on another thread holds the lock (home thread only:
    /// actions and timer). `None` if this thread holds it further up its stack (a hook call
    /// re-entered from inside a command, never seen), or after [`LOCK_WAIT_US`] (the holder is
    /// stuck behind something this thread holds, such as the game's script lock): waiting would
    /// never end. Every caller copes with `None` (skips, retries later, or reports busy).
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let me = viper_rt::sys::thread_id();
        let mut spins = 0u32;
        let mut since_us = 0u64;
        loop {
            if !self.busy.load(Ordering::Relaxed) && !self.busy.swap(true, Ordering::Acquire) {
                return Some(self.run(me, f));
            }
            if self.owner.load(Ordering::Relaxed) == me {
                return None;
            }
            spins = spins.wrapping_add(1);
            if spins & 63 == 0 {
                let now = viper_rt::sys::now_us();
                if since_us == 0 {
                    since_us = now;
                } else if now.saturating_sub(since_us) > LOCK_WAIT_US {
                    return None;
                }
                viper_rt::sys::sleep_ms(0);
            } else {
                core::hint::spin_loop();
            }
        }
    }
}

/// Set while the camera is shown and the per-call update may turn it. Read without the lock, so a
/// hook call costs one load while VR is off; also keeps hook calls away from the game until VIper
/// has set the mod up (it is only set from an action or the timer).
static LIVE: AtomicBool = AtomicBool::new(false);
/// When the arms test's counts go to the log (us; 0: not waiting): a few seconds after it starts.
static ARM_REPORT_US: AtomicU64 = AtomicU64::new(0);
/// When the arms' gap next goes to the log (us; see `arm_gap`).
static GAP_REPORT_US: AtomicU64 = AtomicU64::new(0);
/// Hook calls skipped because the home thread held [`FRAME`] (for the report).
static SKIPPED: AtomicU32 = AtomicU32::new(0);
/// The per-call update's state.
static FRAME: Locked<Frame> = Locked::new(Frame::new());

// Log lines owed by the per-call update, written once the lock is released.
const EV_POSE_OPENED: u8 = 1;
const EV_HEADSET_LIVE: u8 = 2;
const EV_HEADSET_LOST: u8 = 4;
const EV_CAMERA_GONE: u8 = 8;
const EV_GAME_OPENED: u8 = 16;

fn log_events(ev: u8) {
    if ev & EV_POSE_OPENED != 0 {
        viper::log!("vr: shared pose block opened");
    }
    if ev & EV_HEADSET_LIVE != 0 {
        viper::log!("vr: headset pose live");
    }
    if ev & EV_HEADSET_LOST != 0 {
        viper::log!("vr: headset pose lost");
    }
    if ev & EV_CAMERA_GONE != 0 {
        viper::log!("vr: the camera is gone; the timer makes a new one");
    }
    if ev & EV_GAME_OPENED != 0 {
        viper::log!("vr: shared game block opened (the VR host is listening)");
    }
}

/// How often one path ran over a report window: count, gaps between runs (microseconds) and how
/// many runs saw the gameplay camera turned since the run before.
#[derive(Clone, Copy)]
struct Rate {
    n: u32,
    gaps: u32,
    sum_us: u64,
    min_us: u64,
    max_us: u64,
    last_us: u64,
    gp_seen: u32,
    gp_changed: u32,
    last_gp: Option<Rotation>,
}

impl Rate {
    const fn new() -> Self {
        Self {
            n: 0,
            gaps: 0,
            sum_us: 0,
            min_us: u64::MAX,
            max_us: 0,
            last_us: 0,
            gp_seen: 0,
            gp_changed: 0,
            last_gp: None,
        }
    }

    /// The next window: counts start over, the last run stays (so its gap to the next counts).
    fn carry(&self) -> Self {
        Self {
            last_us: self.last_us,
            last_gp: self.last_gp,
            ..Self::new()
        }
    }

    fn note(&mut self, now_us: u64, gp: Option<Rotation>) {
        self.n += 1;
        if self.last_us != 0 {
            let gap = now_us.saturating_sub(self.last_us);
            self.gaps += 1;
            self.sum_us += gap;
            self.min_us = self.min_us.min(gap);
            self.max_us = self.max_us.max(gap);
        }
        self.last_us = now_us;
        if let Some(gp) = gp {
            if let Some(p) = self.last_gp {
                self.gp_seen += 1;
                if (p.yaw - gp.yaw).abs() > ROT_EPS || (p.pitch - gp.pitch).abs() > ROT_EPS {
                    self.gp_changed += 1;
                }
            }
            self.last_gp = Some(gp);
        }
    }

    fn describe(&self, secs: f32) -> String {
        let per_s = if secs > 0.0 {
            self.n as f32 / secs
        } else {
            0.0
        };
        if self.gaps == 0 {
            return alloc::format!(
                "{per_s:.1}/s n={} gap_us min/avg/max=-/-/- gp_changed={}/{}",
                self.n,
                self.gp_changed,
                self.gp_seen
            );
        }
        alloc::format!(
            "{per_s:.1}/s n={} gap_us min/avg/max={}/{}/{} gp_changed={}/{}",
            self.n,
            self.min_us,
            self.sum_us / u64::from(self.gaps),
            self.max_us,
            self.gp_changed,
            self.gp_seen
        )
    }
}

/// The rate report's numbers for one window.
struct Diag {
    since_us: u64,
    /// Hook calls that reached the per-call update, and runs of VIper's timer.
    calls: Rate,
    timer: Rate,
    /// The thread the timer last ran on (VIper's home thread then).
    home_thread: u32,
    home_calls: u32,
    threads: [u32; MAX_THREADS],
    nthreads: usize,
    /// Game time at the previous call: calls that see the same value ran in the same game frame.
    last_game_ms: Option<u32>,
    same_frame: u32,
    new_frames: u32,
    game_ms: u64,
    cost_sum_us: u64,
    cost_max_us: u64,
    gone: u32,
    /// Timer runs that turned the camera (all of them with `every_call` off).
    timer_writes: u32,
}

impl Diag {
    const fn new() -> Self {
        Self {
            since_us: 0,
            calls: Rate::new(),
            timer: Rate::new(),
            home_thread: 0,
            home_calls: 0,
            threads: [0; MAX_THREADS],
            nthreads: 0,
            last_game_ms: None,
            same_frame: 0,
            new_frames: 0,
            game_ms: 0,
            cost_sum_us: 0,
            cost_max_us: 0,
            gone: 0,
            timer_writes: 0,
        }
    }

    fn next_window(&mut self, now_us: u64) {
        *self = Self {
            since_us: now_us,
            calls: self.calls.carry(),
            timer: self.timer.carry(),
            home_thread: self.home_thread,
            last_game_ms: self.last_game_ms,
            ..Self::new()
        };
    }
}

/// What the per-call update needs. Only reached through [`FRAME`].
struct Frame {
    config: Config,
    /// The camera to turn while it is shown (`live`).
    cam: Option<Camera>,
    live: bool,
    applied_fov: f32,
    /// (0.9.186) The eye at a rifle's scope (scope.rs): its state, what it sees in this call,
    /// and where the head looks (world).
    scope: scope::Scope,
    /// The gun's line for the picture being made, for the dot in the world (aimdot.rs).
    gun_lead: aimdot::Lead,
    scope_view: Option<scope::View>,
    /// The eye at the sights of whatever gun is held, for the host (viewport.rs, `set_gun`).
    sights: scope::Sights,
    look: Vec3,
    link: PoseLink,
    hands: HandsLink,
    /// A line about the arms for the log (written by the timer when `note` is free), and for
    /// the report: hook calls that gave the arms a goal (left, right), or paused them (vehicle,
    /// fallen).
    arm_note: Option<String>,
    arm_goals: [u32; 2],
    arm_paused: [u32; 2],
    /// The last call asked for the aim, to walk back or sideways facing the view (strafe.rs).
    strafing: bool,
    /// The stick asks for a step to a side or back with empty hands, and `sidestep` is set.
    sidestepping: bool,
    /// With empty hands and the stick at rest, the body is held to `stand` (see
    /// [`stand_direction`]); `stand_follow`: it is coming round to the head; `side_us`: when the
    /// stick last asked for a step to a side or back (or the player last aimed); `aimed`: the
    /// last call saw the player's own aim, with a weapon the mod steps with.
    standing: bool,
    stand: Option<f32>,
    stand_follow: bool,
    side_us: u64,
    aimed: bool,
    /// Snap turn (snap.rs), the push it asks the game to see (`None`: off), and a line about
    /// the last turn for the log.
    snap: snap::Snap,
    /// (`turn_rate`) The smooth turn, at a speed of this mod's own (rate.rs).
    rate: rate::Turn,
    turn_rx: Option<i16>,
    snap_note: Option<String>,
    game: GameLink,
    center_yaw: f32,
    /// 0.9.144 (larpvr_view): whether larp-vr adds the head's turn to the drawn view now (it
    /// does not while a trigger is held: its "aiming"), the votes towards changing that, and the
    /// heading this camera was last given.
    larp_adds: bool,
    larp_votes: u8,
    larp_set_yaw: Option<f32>,
    want_recenter: bool,
    simulate: bool,
    sim: [f32; 3], // yaw, pitch, roll
    /// Simulated headset movement (Ctrl+Alt+N, with the simulated head on): since when (us; 0
    /// off), the neck's place it moves from (OpenXR LOCAL space) and the heading it moves in.
    sim_move_from_us: u64,
    /// The simulated headset movement is the room walk (Ctrl+Alt+L, roomstep.rs `sim_walk`).
    sim_walk: bool,
    /// Real steps in the room (roomstep.rs).
    room: roomstep::RoomStep,
    /// Ladders climbed with the hands (climb.rs), and each hand's height and grip for it.
    climb: climb::Climb,
    arm: throw::Arm,
    /// The hands' swings for what they carry (grab.rs).
    grab_arms: [throw::Arm; 2],
    /// (`touch_people`) The hands at other people's bodies (touch.rs).
    touch: touch::Touch,
    climb_hands: [Option<(f32, f32)>; 2],
    sim_move_neck: [f32; 3],
    sim_move_yaw: f32,
    /// When the head was last updated (microseconds), for the simulated head's step.
    last_us: u64,
    had_headset: bool,
    /// The head the last update used: 0 none, 1 simulated, 2 headset (for the report).
    head_kind: u8,
    /// Log lines owed (`EV_*`).
    events: u8,
    /// "Camera gone" was logged since VR was switched on (later ones only count in the report).
    gone_logged: bool,
    /// The camera the per-call update found destroyed, for the timer: the game may hand its id to
    /// another script's new camera, so the timer must not take that one for ours.
    lost: Option<Camera>,
    diag: Diag,
    /// Following the head: the ped the camera rides on, and what was found of its head.
    target: Option<Target>,
    follower: head::Follower,
    /// The last head read well (ped axes), the offset the camera is easing to it with, and the
    /// one last given to the game.
    last_head: Option<Vec3>,
    cam_off: Option<Vec3>,
    applied_off: Option<Vec3>,
    /// The camera leads (lead.rs): the eye point on the body, the player's body as measured (this
    /// session), where the headset stood (OpenXR LOCAL), the calibration under way (when the key
    /// was pressed, and the sums of head, left and right grips, and how many), the headset's
    /// movement put on the picture now (world, and the ped's axes, for the hands), the check of
    /// the viewport, and lines for the log and the screen.
    eye: lead::EyePoint,
    /// The stance changes seen by body.rs.
    stances: u32,
    calib: Option<lead::Calib>,
    /// `seated` as it was in the last call.
    was_seated: bool,
    stand_ref: Option<[f32; 3]>,
    /// Since when the headset gives no place (0: it does).
    pos_lost_us: u64,
    /// The headset staying above the standing height (lead.rs `stand_rise`): since when (us; 0
    /// not), the least it was above in that time (m), and how many times it raised it.
    rise_since: u64,
    /// 0.9.168: the standing height coming down (lead.rs `Settle`).
    settle: lead::Settle,
    rise_least: f32,
    stand_rises: u32,
    calib_at: u64,
    calib_sum: [[f32; 3]; 3],
    calib_n: u32,
    lean: Vec3,
    lean_ped: Vec3,
    /// The body is being turned to the view, and the last call (us; [`Frame::turn_body_tick`]).
    turning: bool,
    turn_us: u64,
    /// The character under the headset (follow.rs), and where the last call left it.
    follow_room: follow::Follow,
    follow_ped: Option<[f32; 2]>,
    /// The camera on the eyes (eyes.rs): the game's head bone as last read (the ped's axes),
    /// the shift followed from the eye point to the eyes, the shift put on the picture now (the
    /// ped's axes, for the hands), when it last stepped, and the stance count it last saw.
    eye_head: Option<Vec3>,
    eye_follow: eyes::Follow,
    eye_shift: Vec3,
    eye_follow_us: u64,
    eye_relevels: u32,
    verify: lead::Verify,
    lead_note: Option<String>,
    /// For the line that names what went before a crouch of the game's (`crouch_line`): whether
    /// the character was crouched at the last call, when B on the right controller and a stick's
    /// click were last down (us; 0: never), and how far the headset is above where the player
    /// stands straight (m).
    crouch_was: bool,
    /// (`crouch_free`) The crouch button and what came of it (stance.rs), and its line for the log.
    stance: stance::Stance,
    stance_note: Option<String>,
    /// Whether the game has the character crouched (pose.rs).
    crouch: pose::Crouch,
    crouch_b_us: u64,
    crouch_stick_us: u64,
    crouch_up: Option<f32>,
    /// And when the head bone itself was last up and last down (us; 0: never), and when the VR
    /// menu was last open.
    crouch_high_us: u64,
    crouch_low_us: u64,
    crouch_menu_us: u64,
    calib_msg: Option<String>,
    follow_us: u64,
    /// A line for the log, written by the timer; when the last periodic one was made; the last
    /// reason the head could not be read.
    note: Option<String>,
    note_at_us: u64,
    /// For the report: the camera's offsets given to the game in this window (min, max), and
    /// how many times.
    off_range: Option<(Vec3, Vec3)>,
    attaches: u32,
    /// Where the camera looks (heading, radians), as the last update turned it.
    view_yaw: Option<f32>,
    /// For the report, while the ped moves (above [`MOVING_SPEED`]): samples, and the sums of its
    /// speed, the frame time, and how far the last drawn camera was ahead of where the eyes are
    /// now along the motion (negative: behind), with its lowest and highest.
    mv: Moving,
    /// When the camera was last attached (us), in a vehicle.
    attach_us: u64,
    /// The lead in use (frames): `lead_frames`, corrected while running with `auto_lead`.
    lead: Option<f32>,
    /// The lead was set by hand (Ctrl+Num+ / Ctrl+Num-): `auto_lead` leaves it alone.
    lead_fixed: bool,
    /// For the report: where the ped was at the last placement (and when), and where the camera
    /// was placed then.
    prev_at: Option<(Vec3, u64)>,
    last_world: Option<Vec3>,
    /// In a vehicle (car.rs): getting in and out as seen, the view's frame this call (the
    /// vehicle's), where the headset was once seated (OpenXR LOCAL), the headset's place in the
    /// cabin now (vehicle axes), the eye point that follows the head bone (the ped's axes) and
    /// whether it did on the last call, and a line for the log.
    car: car::Track,
    veh_frame: Option<[Vec3; 3]>,
    seat_ref: Option<[f32; 3]>,
    /// The zero as it was taken, and (`veh_seat_steady`) its way to where the player sits (seat.rs).
    seat_ref_first: [f32; 3],
    seat_zero: seat::Zero,
    /// (`veh_seat_steady`) The looks at the head at rest in this ride (car.rs).
    rests: car::Rests,
    /// When it was taken (us; 0: told in the log, or none).
    seat_ref_us: u64,
    /// (`veh_eye_wheel`) The driver's eyes set by the steering wheel (eyewheel.rs).
    eye_wheel: eyewheel::EyeWheel,
    /// (`veh_seat_keep`) The seats and wheels kept from one start to the next (seatkeep.rs).
    keep: seatkeep::Keeper,
    keep_of: (u32, usize),
    car_lean: Vec3,
    /// What the player sits in (ride.rs).
    ride: ride::Ride,
    ride_veh: usize,
    car_follow_eye: Option<Vec3>,
    /// Ducking in the seat (car.rs), and whether it has the picture now.
    duck: car::Duck,
    /// (`veh_calm_view`) For the log: the character's head thrown about while the view stays.
    thrown: car::Thrown,
    ducking: bool,
    /// Since when (us) B is held in the seat (0: it is not), and until when the body is the game's
    /// for it.
    duck_held_us: u64,
    duck_until_us: u64,
    /// When (us) Y was last down, which gets the player in or out of a vehicle.
    door_us: u64,
    /// The eyes held before a wall (wall.rs): the picture's move, the same in the ped's axes for
    /// the hands, and when it was last done (us).
    wall: wall::Hold,
    wall_ped: Vec3,
    wall_us: u64,
    /// (ground.rs) The eyes held over the ground and calm in a fall: what both move the picture by
    /// (world axes), and when that was last done (us).
    ground: ground::Hold,
    fall: ground::Calm,
    ground_by: Vec3,
    /// The height (world) of where the camera is attached, while the picture's counts from there.
    height_from: Option<f32>,
    ground_us: u64,
    car_following: bool,
    car_note: Option<String>,
    /// 0.9.192: the seat's eye point as it was when the game's menu took the screen, and the
    /// vehicle it is for: the view goes on from there (it was taken anew from the animated head).
    seat_eye: Option<(usize, lead::EyePoint)>,
    /// 0.9.192: when (us) that menu came, if still getting in (the picture followed the head): the
    /// game stood still meanwhile, and the following goes on for the time it had left.
    seat_paused: u64,
    /// 0.9.192: how many times the left hand's coming to the wheel was logged.
    wheel_notes: u32,
    /// (`veh_entry_arms`) Getting into a vehicle, and its lines in the log.
    entry_arms: car::EntryArms,
    entry_arms_lines: u32,
    /// (`arms_in_vehicle`, car.rs `HandTap`) Each hand's grip in this ride: a short press lets
    /// the hand go to its controller or puts it back on the wheel. And what the log was last
    /// told of that.
    car_taps: [car::HandTap; 2],
    /// The phone was out in the vehicle at the last call, for the log.
    car_phone_told: bool,
    /// (car.rs `SeatSign`) The character's own sign of sitting: what it last said, and when.
    seat_sign: car::SeatSign,
    seat_sign_now: (bool, bool),
    seat_sign_us: u64,
    /// Vehicles (`seat_key`) sat in with the engine off and no wires: where the head was. And
    /// whether the engine ran as the character got in (`None`: on foot).
    sat_in: car::Seats,
    engine_in: Option<bool>,
    /// (`veh_hand_idles`, car.rs `RimWatch`) Each of the game's own hands at the wheel, the lines
    /// written of one leaving its place, and the vehicle's heading at the last call (radians, us).
    rim: [car::RimWatch; 2],
    rim_lines: car::RimLines,
    rim_heading: (f32, u64),
    /// (`veh_hands_hold`, rim.rs) The hands on the wheel held by this mod.
    rim_hook: rim::Hook,
    car_free_told: [bool; 2],
    /// 0.9.193: how high the left hand is from the seat's eye point (m), and whether it held the
    /// wheel and had its grip closed at the last look (for the log).
    left_up: Option<f32>,
    left_was: [bool; 2],
    /// The cockpit view as the vehicle last said (before any hold), and the old view's frame
    /// held until then while the picture fades.
    cockpit_on: bool,
    hold: Option<(u64, Option<[Vec3; 3]>)>,
    /// Native turning (car.rs): the view's heading kept from getting in or out (radians, left
    /// positive), the headset's heading at the last call, and on foot the game's camera being
    /// turned under the view (since when, us; 0 not) with its heading at the last call.
    car_off: f32,
    prev_head_yaw: Option<f32>,
    aligning_since: u64,
    /// 0.9.197 (lookback.rs): the right stick pulled back; the picture is turned to what is behind
    /// the vehicle now; and when the player last turned round on foot (us, 0 never).
    pull: lookback::Pull,
    back: bool,
    round_us: u64,
    own_turn: lookback::OwnTurn,
    /// When the turning of the game's camera under the view was last looked at (us).
    align_call_us: u64,
    prev_gp: Option<f32>,
    car_turn_us: u64,
    /// 0.9.146 (`aim_hold`): a trigger held at the last call, when one last went down (us; 0
    /// never), when the right stick was last pushed (us), the game camera's heading at the last
    /// call, and the turn kept off the view since the trigger went down (radians).
    aim_trig: u32,
    aim_down_us: u64,
    aim_stick_us: u64,
    aim_prev_gp: Option<f32>,
    /// 0.9.162: when a trigger last went down, and this check's last call (us).
    aim_last_us: u64,
    aim_call_us: u64,
    /// 0.9.151 (`steady_view`): the turns the game's camera made by itself on foot, kept off the
    /// view (radians, added to its heading), its heading at the last call, and when the player (or
    /// this mod's own push of the stick) last turned it or held a gun's trigger (us).
    steady_off: f32,
    /// 0.9.191: the last cut of the game's camera to the look, kept off the view (radians).
    cut_kept: f32,
    steady_prev: Option<f32>,
    /// 0.9.152: the heading given last, and whether to go on with it whatever the game's camera did
    /// meanwhile (a short camera of the game's own, `OtherView`, the player where they were).
    steady_held: Option<f32>,
    steady_resume: bool,
    /// With the parachute open: the body's heading the call before (the view turns with it).
    chute_heading: Option<f32>,
    chute_us: u64,
    steady_busy_us: u64,
    /// 0.9.167: when the player was last using something (a cash machine...; us, 0 never), and
    /// where they stood at the last call: the big turn the game's camera makes there is kept off
    /// the view too, while they stay where they are.
    steady_using_us: u64,
    steady_at: Option<Vec3>,
    aim_kept: f32,
    /// 0.9.188: the weapon wheel in the 3D view (wheel.rs): where that is.
    wheel: wheel::Phase,
    /// The view from behind the character (third.rs): what the view is now (said in the log when
    /// it changes) and whether this call's is from behind.
    third_state: third::State,
    third: bool,
    /// Where the headset was (OpenXR LOCAL, m) when the view went behind or was last recentred:
    /// its movement from there moves the view. And that movement as last put on it (world).
    third_ref: Option<[f32; 3]>,
    third_moved: Vec3,
    /// The height the view takes from the character, eased, and the last call's time (us).
    third_z: third::Height,
    third_us: u64,
    /// Getting in or out with the view from behind in both: the anchor on its way between its
    /// two places.
    third_glide: third::Glide,
    /// (`third_place`, `third_walls`, clearway.rs) The view's place as the walls leave it: the
    /// settings' own and the game's camera's, eased; the view's place of the last call (from the
    /// character's own place), held for a call without a look; since when nothing says where it
    /// may be (us, 0: something does); and what gave it last (0 nothing, 1 the game's camera,
    /// 2 the settings' place with a look, 3 that place unchecked).
    third_held: clearway::Held,
    third_game: clearway::Place,
    third_view: Option<Vec3>,
    third_lost_us: u64,
    third_src: u8,
    /// (`third_stick`, thirdstick.rs) The stick's flicks; the game's camera on its way behind the view,
    /// and its push now (`None`: the stick is the game's own); how far apart the two are (radians, the view to its
    /// left positive); and where the view was by its own heading.
    third_flick: thirdstick::Flick,
    third_behind: thirdstick::Behind,
    /// (`"smooth"`, orbit.rs) The turn round the character, how far out the walls let the view be then, and
    /// whether the view is where that says at this call.
    third_orbit: orbit::Orbit,
    third_tilt: orbit::Tilt,
    third_reach: orbit::Reach,
    third_orbits: bool,
    third_push: Option<i16>,
    third_apart: f32,
    third_kept: thirdstick::Kept,
    /// From the game's place to the settings' own or back in mid-view, the view glides; and the
    /// heading the view looked along at the last call (radians), for the calls that come before
    /// this call's is known.
    third_swap: clearway::Swap,
    place_heading: f32,
    /// A view from behind may come soon (the enter button by a vehicle, or seated and slow): the
    /// script is asked to look before it does. And this getting in or out found no room.
    room_soon: bool,
    entry_no_room: bool,
    entry_cam: EntryCam,
    /// (`veh_entry_view`) The tasks in the seat, each followed from the getting in on (us, 0:
    /// not), when the engine was first on, and the sweep's passes at the last call.
    seat_watch: pedask::SeatWatch,
    seat_in_us: u64,
    seat_engine_us: u64,
    seat_passes: u32,
    /// (`veh_entry_hide`) The character's trunk was in the view's way at the last call (car.rs).
    entry_hides: car::EntryHide,
    /// (`veh_ride`) The vehicle's smoothed tilt and height (bumps.rs).
    bumps: bumps::Bumps,
    /// (`veh_entry_view`) Getting in or out is seen from behind now (car.rs).
    entry_view: car::EntryView,
    entry_view_on: bool,
    /// (`attach_smooth`) Where the picture's eye is on the body now and how far that is from
    /// where the camera is attached (the ped's axes, m): on the viewport and under the hands.
    eye_at: Option<Vec3>,
    attach_rest: Vec3,
    /// The same seated in a vehicle (`seat_way`).
    seat_rest: Vec3,
    /// The parts of the view at this call, for the watch for jumps (jumps.rs).
    jump: jumps::Sample,
    /// (`veh_entry_view`) The part at the door (car.rs `EntryDoor`): the vehicle nearest at the
    /// press of the enter button (with its pool slot, to tell it is still that one), what the
    /// log is told of this getting in, and the tasks seen on foot and at the door (pedask.rs).
    entry_door: car::EntryDoor,
    door_veh: Option<(usize, u32)>,
    entry_log: EntryLog,
    tasks_foot: pedask::Sweep,
    tasks_door: pedask::Sweep,
    /// The same seated with the engine off, seen from behind (what a hotwire runs, to be learnt).
    tasks_seat: pedask::Sweep,
    /// (`veh_exit_out`) The vehicle the character was in at the call before it was out (with its
    /// pool slot and kind, and when), and when the enter button was last down in a vehicle.
    left_veh: Option<(usize, u32, ride::Ride, u64)>,
    exit_press_us: u64,
    /// (doorway.rs) The view going through a vehicle's door by itself: its place, when the
    /// character is at the door or gets out, the turn to the front sitting down, and where
    /// car.rs `Entry` has it go (the vehicle's axes).
    glide: doorway::Glide,
    at_door: doorway::AtDoor,
    /// (`veh_entry_soon`) The enter button went down by this vehicle (with its pool slot).
    soon: doorway::Soon,
    soon_veh: Option<(usize, u32)>,
    /// (locked.rs) Whether the character really gets in, and the vehicle nearest at the press.
    way_in: locked::Way,
    /// What runs while a locked car is opened from outside (toolwatch.rs, the log only).
    tool_tasks: toolwatch::Tasks,
    /// (`safe_view`, safe.rs) The character knelt at a safe.
    safe: safe::Kneel,
    /// Until then (us) a low head is no kneeling at a safe: the character fell, or came out of a vehicle.
    safe_not_us: u64,
    way_veh: Option<(usize, u32)>,
    /// (whichcar.rs) The vehicles near while one is tried, and whether the character is at another one.
    cars_near: whichcar::Near,
    /// (selfdrive.rs) The eyes at one place in the car while the character does not sit as a driver does; and the
    /// vehicle the camera is attached to meanwhile, with its place there (the vehicle's axes, m).
    seat_hold: selfdrive::Hold,
    cam_on_veh: Option<(usize, Vec3)>,
    which: whichcar::Pick,
    /// (phoneleave.rs) No crouch for a B as the phone goes away.
    phone_leave: phoneleave::Leave,
    /// (phonehand.rs) The right hand's turn, over to the phone's and back.
    phone_turn: phonehand::Turn,
    /// (minigame.rs) The locked door tried last, where a key may still be copied.
    way_door: minigame::Door,
    /// (minigame.rs) Whose the sticks are; from behind a vehicle, where the game's camera was before they were
    /// the game's.
    sticks: minigame::Sticks,
    third_rests: Option<Vec3>,
    /// (tool.rs) The slim jim or the phone at a locked door: the eyes held before it; the view's heading
    /// is the one it gave; the vehicle whose key was copied last ([`seat_key`]; 0: none).
    tool: tool::Hold,
    tool_faces: bool,
    keyed_veh: usize,
    /// (`wires_by_hand`, wires.rs) The vehicle whose lock a slim jim was last at (0: none); the wires in the
    /// hands; the arms are the controllers' for them; and only the hands are drawn for them, since when (us; 0: not).
    jim_veh: usize,
    wires: wires::Wires,
    wires_ends: wires::Ends,
    /// Where they hang (the vehicle's axes), once the view is at rest; why they do not come (for the log); the view
    /// held meanwhile; and that this seat is one for it.
    wires_hang: wires::Hang,
    wires_why: wires::Why,
    /// The rings of light as they come and go.
    ring_fades: [guide::Fade; 5],
    wires_view: wires::Hold,
    wires_seat: bool,
    wires_arms: bool,
    wires_bare_us: u64,
    /// (keyhand.rs) The phone that copies the key in the player's own hand; or how it goes with the stick,
    /// and that stick (right, up); the heading the hands were last placed by; and the picture's eye point from
    /// the character while the view is held at a locked door (its axes, and when, us).
    key_hand: keyhand::Hand,
    /// (`veh_tool_hands_only`, onlyhands.rs) Only the hands are drawn at a locked door; and whether the slim
    /// jim, or the phone that copies the key, is in the hand at this call.
    alone: onlyhands::Alone,
    alone_on: bool,
    tool_held: bool,
    key_follow: keyhand::Follow,
    key_stick: [f32; 2],
    hands_yaw: f32,
    held_eye: Option<(Vec3, u64)>,
    /// How far up the view looked at the last call, the head's turn with it (rad; for tool.rs's log).
    view_pitch: f32,
    /// (eyeoff.rs) How far the picture is from the seat's eye point.
    eye_off: eyeoff::Watch,
    leave: doorway::Leave,
    /// (`veh_out_dark`) The picture black while the character climbs or falls out of a vehicle.
    dark: outdark::Dark,
    sit_turn: doorway::SitTurn,
    face: doorway::FaceTurn,
    entry_goal: Vec3,
    /// How the last getting out ended, until the view was told; which getting out it was (the
    /// head is not followed after it); and the heading the view faces out of the door.
    leave_end: Option<doorway::End>,
    exit_done_for: u32,
    /// (standing.rs) The head the eye point on foot goes by; which getting out it has begun for; and
    /// whether the character was on foot at the last call.
    upright: standing::Standing,
    upright_for: u32,
    was_foot: bool,
    left_facing: Option<f32>,
    /// (`veh_exit_turn`) Whether the player turns by themselves before that turn is over.
    face_own: doorway::Own,
    /// Where the camera is attached (world), while the picture's place is held from there.
    glide_from: Option<Vec3>,
    /// (entryway.rs) The opening of the door the character gets in by, of this vehicle ([`seat_key`]), and
    /// what of it was known (1: its box read, 2: as its door opened); hidden until the view is in; the cut from behind, and when it was (us).
    opening: Option<(usize, entryway::Opening, u8)>,
    way_lead: entryway::Lead,
    /// The player's own head from where the view counts it from, as the way into the seat began (the car's axes).
    way_lean: Option<Vec3>,
    leans: entryway::Leans,
    entry_unseen: entryway::Unseen,
    door_cut: entryway::Cut,
    cut_us: u64,
    /// The character got out while its getting in was not over yet: that one counts no more.
    entry_stale: bool,
    /// (`pad_look`) The heading the left stick walks from in Gamepad mode, a line for the log
    /// when one ends, and what was last said of the host turning the stick.
    walk: padwalk::Travel,
    walked: padwalk::Walked,
    /// (`veh_calm_entry`) Getting in: the view on its way to the seat, which time of getting in
    /// it is for ([`car::Track::ins`]), and the seats learnt.
    entry: Option<car::Entry>,
    entry_for: u32,
    /// The smoothed head two seconds ago, seated, and when it was taken: what the learnt seat
    /// is put right from.
    seat_sample: Option<Vec3>,
    seat_sample_us: u64,
    /// (`veh_trunk_back`) Since when the character sits in the seat as it drives (0: it does
    /// not), when that was last seen, whether the trunk leans back now, and the log lines left.
    seat_settled_us: u64,
    seat_told_us: u64,
    trunk_back_on: bool,
    trunk_back_lines: u8,
    entry_us: u64,
    /// The character's own place in the vehicle's axes as it got in, and by model where that was in the
    /// seat (car.rs `seat_ahead`).
    entry_root: Vec3,
    seat_roots: car::Seats,
    /// In this getting in: when the character was last seen to climb (us), where its head first came to
    /// rest in the seat after that (the ped's axes), whether this very vehicle was sat in before, and the
    /// eye point's anchor the view goes to.
    entry_climb_us: u64,
    entry_rest: Option<Vec3>,
    entry_sat_before: bool,
    entry_anchor: Option<Vec3>,
    /// It ended at the usual place of a seat: the seat's own is not known yet.
    entry_owed: bool,
    /// Where it has the view on this call (the ped's axes), and the time of getting in whose
    /// movement came to its end.
    entry_eye: Option<Vec3>,
    entry_done_for: u32,
    seats: car::Seats,
    walk_note: Option<String>,
    walk_said: Option<bool>,
    /// Whether the view was behind a vehicle at the last call (the change gets a line in the log).
    third_seated: bool,
    /// For the log, once each time the view goes behind: the frames the arm had been put on and
    /// left off before, and whether the first one since was said.
    third_from: (u64, u64),
    third_said: bool,
    third_note: Option<String>,
    /// When the frames' check first failed with the view behind the character (us; 0: it passes).
    third_failing_us: u64,
    /// When the last line about the view's state was made (us), whether the state has changed
    /// since without one, and for the report: its changes, and those of them without a line.
    third_line_us: u64,
    third_owed: bool,
    third_changes: u32,
    third_quiet: u32,
}

/// See [`Frame::mv`].
#[derive(Clone, Copy, Default)]
struct Moving {
    n: u32,
    speed: f32,
    frame: f32,
    ahead: f32,
    lo: f32,
    hi: f32,
    /// How far the ped really moved between two placements, against its velocity over that time
    /// (1: the velocity is right; negative: it points backwards).
    vn: u32,
    vchk: f32,
    /// How far the drawn camera was ahead of where this mod last placed it, along the motion
    /// (0: the game draws the camera where it was put).
    dn: u32,
    dset: f32,
}

impl Moving {
    const NONE: Moving = Moving {
        n: 0,
        speed: 0.0,
        frame: 0.0,
        ahead: 0.0,
        lo: 0.0,
        hi: 0.0,
        vn: 0,
        vchk: 0.0,
        dn: 0,
        dset: 0.0,
    };

    fn note(&mut self, speed: f32, frame: f32, ahead: f32) {
        if self.n == 0 {
            (self.lo, self.hi) = (ahead, ahead);
        }
        self.n += 1;
        self.speed += speed;
        self.frame += frame;
        self.ahead += ahead;
        self.lo = self.lo.min(ahead);
        self.hi = self.hi.max(ahead);
    }

    fn describe(&self) -> String {
        if self.n == 0 {
            return String::from("not moving");
        }
        let n = self.n as f32;
        alloc::format!(
            "moving n={} speed={:.1}m/s frame={:.0}ms drawn camera ahead of the eyes avg/min/max={:.2}/{:.2}/{:.2}m",
            self.n,
            self.speed / n,
            self.frame / n * 1000.0,
            self.ahead / n,
            self.lo,
            self.hi
        ) + &alloc::format!(
            "; real move / velocity {:.2} (n={}); drawn camera ahead of where it was put {:.2}m (n={})",
            self.vchk / self.vn.max(1) as f32,
            self.vn,
            self.dset / self.dn.max(1) as f32,
            self.dn
        )
    }
}

/// How many times the left hand's coming to the wheel is logged (car.rs).
const WHEEL_NOTES: u32 = 40;

/// What the camera rides on, as the timer last saw it.
#[derive(Clone, Copy, PartialEq)]
struct Target {
    ped: usize,
    handle: ScriptHandle,
    /// The fixed offset of the settings (on foot or in a vehicle): used while the head is unknown.
    base: Vec3,
    /// On foot (else in a vehicle, where the camera stays attached at the fixed offset).
    on_foot: bool,
    /// A weapon in the hands (as the timer last saw it). Only then does the game's aim keep the
    /// body facing the view; with empty hands the same button talks to people (strafe.rs).
    armed: bool,
    /// In a vehicle with doors (not a motorcycle or a quad).
    cabin: bool,
    /// 0.9.192: such a vehicle, and the player is its driver.
    drives: bool,
    /// The driver of any vehicle, doors or none (a cart, a buggy).
    at_wheel: bool,
}

impl Frame {
    const fn new() -> Self {
        Self {
            config: Config::DEFAULT,
            cam: None,
            live: false,
            applied_fov: 0.0,
            scope: scope::Scope::NEW,
            gun_lead: aimdot::Lead::NEW,
            sights: scope::Sights::NEW,
            scope_view: None,
            look: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            link: PoseLink::new(),
            hands: HandsLink::new(),
            arm_note: None,
            arm_goals: [0; 2],
            arm_paused: [0; 2],
            strafing: false,
            sidestepping: false,
            standing: false,
            stand: None,
            stand_follow: false,
            side_us: 0,
            aimed: false,
            snap: snap::Snap::new(),
            rate: rate::Turn::NEW,
            turn_rx: None,
            snap_note: None,
            game: GameLink::new(),
            center_yaw: 0.0,
            larp_adds: true,
            larp_votes: 0,
            larp_set_yaw: None,
            want_recenter: true,
            simulate: false,
            sim: [0.0; 3],
            sim_move_from_us: 0,
            sim_walk: false,
            room: roomstep::RoomStep::new(),
            climb: climb::Climb::new(),
            arm: throw::Arm::new(),
            grab_arms: [throw::Arm::new(), throw::Arm::new()],
            touch: touch::Touch::NEW,
            climb_hands: [None; 2],
            sim_move_neck: [0.0; 3],
            sim_move_yaw: 0.0,
            last_us: 0,
            had_headset: false,
            head_kind: 0,
            events: 0,
            gone_logged: false,
            lost: None,
            diag: Diag::new(),
            target: None,
            follower: head::Follower::new(),
            last_head: None,
            cam_off: None,
            applied_off: None,
            eye: lead::EyePoint::NEW,
            stances: 0,
            calib: None,
            was_seated: false,
            stand_ref: None,
            pos_lost_us: 0,
            rise_since: 0,
            settle: lead::Settle::NONE,
            rise_least: 0.0,
            stand_rises: 0,
            calib_at: 0,
            calib_sum: [[0.0; 3]; 3],
            calib_n: 0,
            lean: Vec3::new(0.0, 0.0, 0.0),
            lean_ped: Vec3::new(0.0, 0.0, 0.0),
            turning: false,
            turn_us: 0,
            follow_room: follow::Follow::NEW,
            follow_ped: None,
            eye_head: None,
            eye_follow: eyes::Follow::NEW,
            eye_shift: Vec3::new(0.0, 0.0, 0.0),
            eye_follow_us: 0,
            eye_relevels: 0,
            verify: lead::Verify::NEW,
            lead_note: None,
            crouch_was: false,
            stance: stance::Stance::NEW,
            stance_note: None,
            crouch: pose::Crouch::NEW,
            crouch_b_us: 0,
            crouch_stick_us: 0,
            crouch_up: None,
            crouch_high_us: 0,
            crouch_low_us: 0,
            crouch_menu_us: 0,
            calib_msg: None,
            follow_us: 0,
            note: None,
            note_at_us: 0,
            off_range: None,
            attaches: 0,
            view_yaw: None,
            mv: Moving::NONE,
            attach_us: 0,
            lead: None,
            lead_fixed: false,
            prev_at: None,
            last_world: None,
            car: car::Track::NEW,
            veh_frame: None,
            seat_ref: None,
            seat_ref_first: [0.0; 3],
            seat_zero: seat::Zero::new(0),
            rests: car::Rests::NEW,
            seat_ref_us: 0,
            eye_wheel: eyewheel::EyeWheel::NEW,
            keep: seatkeep::Keeper::NEW,
            keep_of: (0, 0),
            car_lean: Vec3::new(0.0, 0.0, 0.0),
            ride: ride::Ride::Other,
            ride_veh: 0,
            car_follow_eye: None,
            duck: car::Duck::NEW,
            thrown: car::Thrown::NEW,
            ducking: false,
            duck_held_us: 0,
            duck_until_us: 0,
            door_us: 0,
            wall: wall::Hold::NEW,
            wall_ped: Vec3::new(0.0, 0.0, 0.0),
            wall_us: 0,
            ground: ground::Hold::NEW,
            fall: ground::Calm::NEW,
            ground_by: Vec3::new(0.0, 0.0, 0.0),
            height_from: None,
            ground_us: 0,
            car_following: false,
            car_note: None,
            seat_eye: None,
            seat_paused: 0,
            wheel_notes: 0,
            entry_arms: car::EntryArms::NEW,
            entry_arms_lines: 0,
            car_taps: [car::HandTap::NEW; 2],
            car_phone_told: false,
            seat_sign: car::SeatSign::NEW,
            seat_sign_now: (false, false),
            seat_sign_us: 0,
            sat_in: car::Seats::NEW,
            engine_in: None,
            rim: [car::RimWatch::NEW; 2],
            rim_lines: car::RimLines::NEW,
            rim_heading: (0.0, 0),
            rim_hook: rim::Hook::NEW,
            car_free_told: [false; 2],
            left_up: None,
            left_was: [false; 2],
            cockpit_on: false,
            hold: None,
            car_off: 0.0,
            prev_head_yaw: None,
            aligning_since: 0,
            pull: lookback::Pull::NEW,
            back: false,
            round_us: 0,
            own_turn: lookback::OwnTurn::NEW,
            align_call_us: 0,
            prev_gp: None,
            car_turn_us: 0,
            aim_trig: 0,
            aim_down_us: 0,
            aim_stick_us: 0,
            aim_prev_gp: None,
            aim_last_us: 0,
            aim_call_us: 0,
            steady_off: 0.0,
            cut_kept: 0.0,
            steady_prev: None,
            steady_held: None,
            steady_resume: false,
            chute_heading: None,
            chute_us: 0,
            steady_busy_us: 0,
            steady_using_us: 0,
            steady_at: None,
            aim_kept: 0.0,
            wheel: wheel::Phase::Off,
            third_state: third::State::Off,
            third: false,
            third_ref: None,
            third_moved: Vec3::new(0.0, 0.0, 0.0),
            third_z: third::Height::NEW,
            third_us: 0,
            third_glide: third::Glide::NEW,
            third_held: clearway::Held::NEW,
            third_game: clearway::Place::NEW,
            third_view: None,
            third_lost_us: 0,
            third_src: 0,
            third_swap: clearway::Swap::NEW,
            third_flick: thirdstick::Flick::NEW,
            third_behind: thirdstick::Behind::NEW,
            third_orbit: orbit::Orbit::NEW,
            third_tilt: orbit::Tilt::NEW,
            third_reach: orbit::Reach::NEW,
            third_orbits: false,
            third_push: None,
            third_apart: 0.0,
            third_kept: thirdstick::Kept::NEW,
            place_heading: 0.0,
            room_soon: false,
            entry_no_room: false,
            entry_cam: EntryCam::NEW,
            seat_watch: pedask::SeatWatch::NEW,
            seat_in_us: 0,
            seat_engine_us: 0,
            seat_passes: 0,
            entry_hides: car::EntryHide::NEW,
            bumps: bumps::Bumps::NEW,
            entry_view: car::EntryView::NEW,
            entry_view_on: false,
            eye_at: None,
            attach_rest: Vec3::new(0.0, 0.0, 0.0),
            seat_rest: Vec3::new(0.0, 0.0, 0.0),
            jump: jumps::Sample::NEW,
            entry_door: car::EntryDoor::NEW,
            door_veh: None,
            entry_log: EntryLog::NEW,
            tasks_foot: pedask::Sweep::NEW,
            tasks_door: pedask::Sweep::NEW,
            tasks_seat: pedask::Sweep::NEW,
            left_veh: None,
            exit_press_us: 0,
            glide: doorway::Glide::NEW,
            at_door: doorway::AtDoor::NEW,
            soon: doorway::Soon::NEW,
            soon_veh: None,
            way_in: locked::Way::NEW,
            tool_tasks: toolwatch::Tasks::NEW,
            safe: safe::Kneel::NEW,
            safe_not_us: 0,
            way_veh: None,
            cars_near: whichcar::NONE,
            seat_hold: selfdrive::Hold::NEW,
            cam_on_veh: None,
            which: whichcar::Pick::NEW,
            phone_leave: phoneleave::Leave::NEW,
            phone_turn: phonehand::Turn::NEW,
            way_door: minigame::Door::NEW,
            sticks: minigame::Sticks::NEW,
            third_rests: None,
            tool: tool::Hold::NEW,
            tool_faces: false,
            keyed_veh: 0,
            jim_veh: 0,
            wires: wires::Wires::NEW,
            wires_ends: wires::Ends::NEW,
            wires_hang: wires::Hang::NEW,
            wires_why: wires::Why::NEW,
            ring_fades: [guide::Fade::NEW; 5],
            wires_view: wires::Hold::NEW,
            wires_seat: false,
            wires_arms: false,
            wires_bare_us: 0,
            key_hand: keyhand::Hand::NEW,
            alone: onlyhands::Alone::NEW,
            alone_on: false,
            tool_held: false,
            key_follow: keyhand::Follow::NEW,
            key_stick: [0.0; 2],
            hands_yaw: 0.0,
            held_eye: None,
            view_pitch: 0.0,
            eye_off: eyeoff::Watch::NEW,
            leave: doorway::Leave::NEW,
            dark: outdark::Dark::NEW,
            sit_turn: doorway::SitTurn::NEW,
            face: doorway::FaceTurn::NEW,
            entry_goal: Vec3::new(0.0, 0.0, 0.0),
            leave_end: None,
            exit_done_for: u32::MAX,
            upright: standing::Standing::NEW,
            upright_for: 0,
            was_foot: true,
            left_facing: None,
            face_own: doorway::Own::NEW,
            glide_from: None,
            opening: None,
            way_lead: entryway::Lead::NEW,
            way_lean: None,
            leans: entryway::Leans::NEW,
            entry_unseen: entryway::Unseen::NEW,
            door_cut: entryway::Cut::NEW,
            cut_us: 0,
            entry_stale: false,
            third_seated: false,
            walk: padwalk::Travel::NEW,
            walked: padwalk::Walked::NEW,
            entry: None,
            entry_for: u32::MAX,
            seat_sample: None,
            seat_sample_us: 0,
            seat_settled_us: 0,
            seat_told_us: 0,
            trunk_back_on: false,
            trunk_back_lines: 12,
            entry_us: 0,
            entry_root: Vec3::new(0.0, 0.0, 0.0),
            entry_climb_us: 0,
            entry_rest: None,
            entry_sat_before: false,
            entry_anchor: None,
            entry_owed: false,
            seat_roots: car::Seats::NEW,
            entry_eye: None,
            entry_done_for: u32::MAX,
            seats: car::Seats::NEW,
            walk_note: None,
            walk_said: None,
            third_from: (0, 0),
            third_said: false,
            third_note: None,
            third_failing_us: 0,
            third_line_us: 0,
            third_owed: false,
            third_changes: 0,
            third_quiet: 0,
        }
    }

    /// VR was switched on: recenter, and start the report afresh.
    fn start(&mut self, now_us: u64) {
        self.want_recenter = true;
        self.steady_off = 0.0;
        self.steady_prev = None;
        self.steady_held = None;
        self.steady_resume = false;
        self.last_us = 0;
        self.gone_logged = false;
        self.lost = None;
        self.diag = Diag::new();
        self.diag.since_us = now_us;
        SKIPPED.store(0, Ordering::Relaxed);
    }

    /// Hands the camera to the per-call update (again). `fov` is the one it was made with.
    fn publish(&mut self, cam: Camera, fov: f32) {
        if self.cam != Some(cam) {
            self.cam = Some(cam);
            self.applied_fov = fov;
        }
        self.live = true;
        LIVE.store(true, Ordering::Release);
        // With the weapon wheel open the camera has not got the screen, nor is to have it.
        screen::keep(self.config.keep_screen && self.wheel == wheel::Phase::Off);
    }

    /// Takes the camera away from the per-call update: once this returns, no hook call touches it.
    fn unpublish(&mut self) {
        // (Getting in: the view's own way to the seat ends with the view. The game's menu keeps
        // it over this, the timer.)
        self.entry = None;
        self.entry_eye = None;
        self.glide.forget();
        self.at_door = doorway::AtDoor::NEW;
        self.leave = doorway::Leave::NEW;
        self.face = doorway::FaceTurn::NEW;
        self.leave_end = None;
        self.left_facing = None;
        self.car_follow_eye = None;
        self.seat_eye = None;
        self.seat_paused = 0;
        self.target = None;
        self.applied_off = None;
        self.cam_off = None;
        self.view_yaw = None;
        self.pull = lookback::Pull::NEW;
        self.back = false;
        self.prev_at = None;
        self.last_world = None;
        self.live = false;
        self.cam = None;
        LIVE.store(false, Ordering::Release);
        screen::keep(false);
        self.wheel_over();
        self.strafing = false;
        strafe::stop();
        self.sidestepping = false;
        self.standing = false;
        self.stand = None;
        self.stand_follow = false;
        HOLD.store(0, Ordering::Release);
        if !sidestep::active() {
            sidestep::rest();
        }
        pose::set_goals(0, [None; 2], [None; 2]);
        self.lead_off();
        self.third_set(third::State::Off, viper_rt::sys::now_us());
        self.eye.forget();
        self.snap.off();
        self.turn_rx = None;
        self.game.stopped();
        scene::set_live(false);
    }

    /// One hook call of a cutscene drawn around the head (scene.rs): how the player looks, for the
    /// frames themselves. The game's menu, or no headset: the frames are the scene's own, flat.
    fn on_scene(&mut self, now_us: u64) -> u8 {
        if !scene::live() {
            return 0;
        }
        let (head, pose) = self.head(now_us);
        let Some(axes) = head.filter(|_| !viewport::paused()) else {
            // (First the pose: no frame of the game's own is to go as the headset's.)
            self.game.stopped();
            scene::set(None);
            return core::mem::take(&mut self.events);
        };
        self.applied_fov = self.fov_for(pose);
        let seq = if pose.is_some() {
            self.link.last_seq
        } else {
            0
        };
        scene::set(Some(scene::View {
            axes: axes.map(|v| [v.x, v.y, v.z]),
            at: pose
                .filter(|p| p.flags & FLAG_POSITION != 0 && self.config.head_position)
                .map(|p| xr_to_game(p.pos))
                .map(|v| [v.x, v.y, v.z]),
            fov: self.applied_fov,
            near: self.config.near_clip,
            seq,
        }));
        self.game.scene(now_us / 1000, seq, self.applied_fov);
        if core::mem::take(&mut self.game.just_opened) {
            self.events |= EV_GAME_OPENED;
        }
        core::mem::take(&mut self.events)
    }

    /// The vertical field of view (degrees): the headset's when it publishes one.
    fn fov_for(&self, pose: Option<Pose>) -> f32 {
        match pose {
            Some(p) if self.config.fov_from_headset && p.flags & FLAG_FOV != 0 => {
                // (Of a view with as much up as down, that is as high: the same but with a shift, lens.rs.)
                let [up, down] = [p.fov_left[2], p.fov_left[3]].map(libm::tanf);
                let v = 2.0 * libm::atanf((up - down) * 0.5).to_degrees();
                if v.is_finite() {
                    v.clamp(MIN_FOV, MAX_FOV)
                } else {
                    self.config.fov
                }
            }
            _ => self.config.fov,
        }
    }

    /// The weapon wheel in the view is over (wheel.rs): the frames are the game's again.
    fn wheel_over(&mut self) {
        self.wheel = wheel::Phase::Off;
        wheel::tell(false);
        viewport::set_own(None);
    }

    /// Whether the picture can be kept from the head without our camera (wheel.rs): all that
    /// [`Self::own_view`] needs is known, and the frame's places have been checked (lead.rs).
    fn can_keep_view(&self) -> bool {
        self.live
            && !self.config.larpvr_view
            && self.config.camera_lead
            && self.config.head_position
            // (Placed in the world, the camera goes ahead of the ped: not what `own_view` gives.)
            && self.config.head_move != HeadMove::Coord
            && self.verify.ok()
            && self.applied_off.is_some()
            && self.view_yaw.is_some()
            && self.here().is_some()
    }

    /// One call with the wheel open: the view our camera has, for the frames themselves.
    fn own_view(&self, rot: Rotation, seq: u32) {
        let (Some(t), Some(off)) = (self.target, self.applied_off) else {
            return;
        };
        // Places are counted from the world's origin, or from one the game moves.
        let from = |v: f32| if v.abs() > 1.0 { v } else { 0.0 };
        let o = self.verify.origin.unwrap_or(Vec3::new(0.0, 0.0, 0.0));
        viewport::set_own(Some(viewport::Own {
            ped: t.ped,
            axes: dot_axes(rot).map(|v| [v.x, v.y, v.z]),
            off: [off.x, off.y, off.z],
            moved: viewport::offset(),
            arm: if self.third {
                viewport::arm()
            } else {
                [0.0; 3]
            },
            origin: [from(o.x), from(o.y)],
            fov: self.applied_fov,
            // (From behind a vehicle the camera is not in its cabin.)
            near: self.config.near_clip_for(!t.on_foot && !self.third),
            seq,
        }));
    }

    /// The head now: the headset if it publishes, else the simulated head when on.
    fn head(&mut self, now_us: u64) -> (Option<[Vec3; 3]>, Option<Pose>) {
        let dt = if self.last_us == 0 {
            0.0
        } else {
            (now_us.saturating_sub(self.last_us) as f32 / 1_000_000.0).min(MAX_DT)
        };
        self.last_us = now_us;
        let pose = self.link.read(now_us / 1000);
        if core::mem::take(&mut self.link.just_opened) {
            self.events |= EV_POSE_OPENED;
        }
        // The simulated head, when on, wins over a headset (one lying on the desk during a test).
        if let Some(p) = pose.filter(|_| !self.simulate) {
            if !self.had_headset {
                self.had_headset = true;
                self.want_recenter = true;
                scene::restart();
                self.events |= EV_HEADSET_LIVE;
            }
            self.head_kind = 2;
            viewport::set_eye_distance(p.ipd);
            // (0.9.190) As wide as the headset sees, no more (viewport.rs, `set_shape`).
            viewport::set_shape(
                (self.config.fov_from_headset && !self.config.larpvr_view)
                    .then(|| shape_of(&p))
                    .flatten()
                    .map(|aspect| (aspect, self.applied_fov)),
            );
            // (0.9.203) And only what each eye sees, when the host says it (lens.rs).
            lens::set(
                (self.config.fov_from_headset
                    && !self.config.larpvr_view
                    && p.flags & FLAG_FOV != 0)
                    .then_some(p.fov_left),
            );
            return (head_basis(p.orient), Some(p));
        }
        if self.had_headset {
            self.had_headset = false;
            self.events |= EV_HEADSET_LOST;
        }
        if !self.simulate {
            self.head_kind = 0;
            return (None, None);
        }
        self.head_kind = 1;
        let held = |vk: i32| viper::host::async_key_down(vk);
        let step = SIM_SPEED * dt;
        if held(0x64) {
            self.sim[0] += step;
        } // Numpad4: left
        if held(0x66) {
            self.sim[0] -= step;
        } // Numpad6: right
        if held(0x68) {
            self.sim[1] += step;
        } // Numpad8: up
        if held(0x62) {
            self.sim[1] -= step;
        } // Numpad2: down
        if held(0x67) {
            self.sim[2] += step;
        } // Numpad7: roll
        if held(0x69) {
            self.sim[2] -= step;
        } // Numpad9: roll
        self.sim[1] = self.sim[1].clamp(-1.4, 1.4);
        // Same order as a real headset: yaw about +Y, then pitch about +X, then roll about +Z.
        let q = quat_mul(
            quat_mul(axis_quat(1, self.sim[0]), axis_quat(0, self.sim[1])),
            axis_quat(2, self.sim[2]),
        );
        // Simulated headset movement: a place as a real headset gives it (FLAG_POSITION, the
        // eyes in front of the neck as the head is turned), so everything after this sees it as
        // if the player moved.
        if self.sim_move_from_us == 0 {
            return (head_basis(q), None);
        }
        let t = now_us.saturating_sub(self.sim_move_from_us) as f32 / 1_000_000.0;
        let o = if self.sim_walk {
            let (ahead, right) = roomstep::sim_walk(t);
            let q = axis_quat(1, self.sim_move_yaw);
            let f = xr_rotate(q, [0.0, 0.0, -1.0]);
            let s = xr_rotate(q, [1.0, 0.0, 0.0]);
            [
                f[0] * ahead + s[0] * right,
                0.0,
                f[2] * ahead + s[2] * right,
            ]
        } else {
            sim_move_offset(t, self.sim_move_yaw)
        };
        let neck = [
            self.sim_move_neck[0] + o[0],
            self.sim_move_neck[1] + o[1],
            self.sim_move_neck[2] + o[2],
        ];
        let e = xr_rotate(q, NECK_TO_EYES);
        let pose = Pose {
            ipd: 0.0,
            flags: FLAG_POSITION,
            orient: q,
            pos: [neck[0] + e[0], neck[1] + e[1], neck[2] + e[2]],
            fov_left: [0.0; 4],
        };
        (head_basis(q), Some(pose))
    }

    /// Ctrl+Alt+N: the simulated headset movement on or off (only with the simulated head on).
    /// It moves from where the player stands now (`stand_ref`) in the simulated head's heading.
    fn sim_move_toggle(&mut self, now_us: u64) -> Option<bool> {
        if !self.simulate {
            self.sim_move_from_us = 0;
            return None;
        }
        if self.sim_move_from_us != 0 {
            self.sim_move_from_us = 0;
            return Some(false);
        }
        let neck = self.stand_ref.unwrap_or([0.0, SIM_STAND_NECK_Y, 0.0]);
        self.stand_ref = Some(neck);
        self.sim_move_neck = neck;
        self.sim_move_yaw = self.sim[0];
        self.sim_move_from_us = now_us.max(1);
        Some(true)
    }

    /// How far the controllers' triggers are pulled for the game now (firstshot.rs `level`).
    fn triggers(&mut self, now_ms: u64) -> u32 {
        let pulled = self.hands.read(now_ms).map_or([0.0; 2], |h| {
            h.buttons.map(|b| b.map_or(0.0, |b| b.trigger))
        });
        firstshot::level(self.aim_trig, pulled, viewport::light_pull())
    }

    /// (firstshot.rs) The right trigger and the shots, for the log: on foot with a gun in the hand that is
    /// posed here and the mod's menu closed.
    fn first_shot_tick(&mut self, now_us: u64) {
        let target = self.target.filter(|t| {
            t.on_foot
                && t.armed
                && t.ped == viper_rt::engine::local_ped()
                && !control::hands_off()
                && !vrmenu::is_open()
        });
        let trigger = self
            .hands
            .read(now_us / 1000)
            .and_then(|h| h.buttons[1])
            .map(|b| b.trigger);
        action::set_trigger(now_us, trigger);
        let trigger = trigger.filter(|_| target.is_some() && pose::gun_line().is_some());
        // SAFETY: inside the hook; with a trigger, the live local player's ped (just looked).
        unsafe { firstshot::call(now_us, target.map_or(0, |t| t.ped), trigger) };
    }

    /// 0.9.146 (`aim_hold`): on foot with the headset, for [`AIM_HOLD_US`] after a trigger goes
    /// down and with the right stick at rest (and not just let go), a turn of the game's camera
    /// is the game's own aim, not the player's: it goes into `car_off`, so the view stays where
    /// it looked (the offset then comes off as the head turns, `car::gain`).
    fn aim_hold_tick(&mut self, now_us: u64, gp_yaw: f32, can: bool) {
        let now_ms = now_us / 1000;
        // (Pulled a little where the game gets all of it, and then half way: each opens it.)
        let trig = self.triggers(now_ms);
        if trig > self.aim_trig {
            self.aim_down_us = now_us.max(1);
            self.aim_last_us = self.aim_down_us;
            self.aim_kept = 0.0;
        }
        self.aim_trig = trig;
        if self
            .hands
            .right_stick(now_ms)
            .is_some_and(|x| x.abs() > AIM_STICK_REST)
        {
            self.aim_stick_us = now_us;
        }
        let open = self.aim_down_us != 0 && now_us.saturating_sub(self.aim_down_us) < AIM_HOLD_US;
        if !open && self.aim_down_us != 0 {
            if self.aim_kept.abs() > 0.01 {
                viper::log!(
                    "vr aim hold: the game's camera turned {:.1} deg by itself after the trigger; kept off the view ({:.1} deg left to come round as the head turns)",
                    self.aim_kept.to_degrees(),
                    self.car_off.to_degrees()
                );
            }
            self.aim_down_us = 0;
            self.aim_kept = 0.0;
        }
        let on_foot = self.target.is_some_and(|t| t.on_foot);
        let quiet = now_us.saturating_sub(self.aim_stick_us) > AIM_STICK_QUIET_US;
        let near = now_us.saturating_sub(self.aim_call_us) < AIM_GAP_US;
        self.aim_call_us = now_us;
        if let Some(p) = self.aim_prev_gp.filter(|_| near) {
            let since_us = if self.aim_last_us == 0 {
                u64::MAX
            } else {
                now_us.saturating_sub(self.aim_last_us)
            };
            let d = wrap_angle(gp_yaw - p);
            // 0.9.155: big turns in one step, for the log (a view that jumped 80 deg at a trigger).
            if on_foot && d.is_finite() && d.abs() > 0.35 {
                viper::log!(
                    "vr view step: the heading the view hangs from turned {:.1} deg in one step | trigger window open {} can {} quiet {} aligning {} | steady_off {:.1} car_off {:.1}",
                    d.to_degrees(),
                    open,
                    can,
                    quiet,
                    self.aligning_since != 0,
                    self.steady_off.to_degrees(),
                    self.car_off.to_degrees()
                );
            }
            if self.config.aim_hold
                && can
                && on_foot
                && self.aligning_since == 0
                // 0.9.155: of any size. The aim starts with a cut of up to half a turn (52 deg seen
                // kept, 80 deg seen on the view when steps over `AIM_MAX_STEP` were let through).
                && aim_keeps(d, open, quiet, since_us, self.car_off)
            {
                self.car_off = wrap_angle(self.car_off - d);
                self.aim_kept += d;
            }
        }
        self.aim_prev_gp = gp_yaw.is_finite().then_some(gp_yaw);
    }

    /// (`turn_rate`, rate.rs) One call on foot: how far the right stick turns the view now, the
    /// game's camera being turned after it; `None`: it does not, or the turn is the game's own. That is
    /// so with a trigger held (`can`; the game's aim turns slower, for the aim's sake), at a scope, with
    /// the phone, the weapon wheel or the menu, where the stick is something else's (a minigame, a
    /// parachute), and in the view from behind, where it is `third_stick`'s. A turn by an input unknown here
    /// (a mouse, a pad the host does not see, as in run 46 with the Steam menu open) is held to the same speed while the controllers were in use just
    /// before; not in Gamepad mode nor with a weapon in the hands, when the game's camera may aim.
    fn rate_tick(&mut self, now_us: u64, gp_yaw: f32, can: bool) -> Option<f32> {
        let pad = control::gamepad();
        let stick = self.hands.right_stick_both(now_us / 1000);
        self.rate.call(now_us, stick.is_some());
        let full = self.config.turn_rate.to_radians();
        let can = can
            && full > 0.0
            && self.config.snap_turn <= 0.0
            && self.wheel == wheel::Phase::Off
            && self.aligning_since == 0
            && !self.third
            && !self.sticks.games()
            && !vrmenu::is_open();
        let camera = self
            .steady_prev
            .map_or(0.0, |p| wrap_angle(gp_yaw - p))
            .clamp(-AIM_MAX_STEP, AIM_MAX_STEP);
        let Some(stick) = stick.filter(|_| can) else {
            self.rate.off();
            let armed = self.target.is_some_and(|t| t.armed);
            if can && !pad && !armed && camera.abs() < AIM_MAX_STEP {
                let with = self.rate.limit(now_us, camera, full);
                self.steady_off = wrap_angle(self.steady_off + with - camera);
            }
            self.rate_say(now_us, full);
            return None;
        };
        // (A real pad's triggers are not in the hands' block: the game's own aim and fire, then, but
        // for the aim that the mod itself holds to walk sideways.)
        let held = |v: f32| v.is_nan() || v >= AIM_HELD;
        let aims = pad
            && !self.strafing
            && (held(control_now(viper::controls::AIM))
                || held(control_now(viper::controls::ATTACK)));
        if aims
            || self.scope_view.is_some()
            || phone::out(now_us)
            || pedask::ROAMING.no(now_us)
            || ride::chute(now_us)
        {
            self.rate.off();
            return None;
        }
        let turned = self.rate.step(now_us, stick, full, camera);
        if turned.is_none() {
            self.rate_say(now_us, full);
        }
        turned
    }

    fn rate_say(&mut self, now_us: u64, full: f32) {
        if let Some(line) = self.rate.told(now_us, full) {
            self.snap_note = Some(line);
        }
    }

    /// 0.9.151 (`steady_view`): the character walks where the camera drawn looks (the head), and
    /// the game's own camera comes round behind it by itself. The view hangs from that camera, so
    /// walking with the head turned made the whole world turn, on and on (30 deg: some 10 deg a
    /// second). Those turns are taken off here, before anything uses the heading; the right stick's
    /// (and this mod's pushes of it), and what the game turns with a gun's trigger held, stay.
    /// The heading the view hangs from.
    /// (`turn_rate`, rate.rs) While the stick turns the view at this mod's own speed, all the game's
    /// camera does is kept off, and that turn is put on.
    /// (`third_stick`, thirdstick.rs) From behind the character the view's heading is the mod's own: all the
    /// game's camera does is kept off, and the stick's steps are put on.
    fn steady_tick(&mut self, now_us: u64, gp_yaw: f32, can: bool) -> f32 {
        let now_ms = now_us / 1000;
        let stick = self.hands.right_stick(now_ms);
        let trig = !fingers::fists_wanted()
            && !(self.config.arms && blade::swings())
            && self.triggers(now_ms) != 0;
        let holds = can && self.third_holds(now_us);
        let by_rate = self.rate_tick(now_us, gp_yaw, can && !trig && !holds);
        if by_rate.is_none()
            && (trig || self.turn_rx.is_some() || stick.is_some_and(|x| x.abs() > AIM_STICK_REST))
        {
            self.steady_busy_us = now_us;
        }
        let quiet =
            by_rate.is_some() || now_us.saturating_sub(self.steady_busy_us) > AIM_STICK_QUIET_US;
        if let Some(p) = self.steady_prev {
            let d = wrap_angle(gp_yaw - p);
            let ours = can && self.third_steps() && self.aligning_since == 0;
            if ours && d.abs() >= AIM_MAX_STEP && self.in_place() {
                // (Run 54: the game's camera read heading 0 for 1.4 s with the character standing there, and the view
                // from behind went round by 129 deg in one picture, and back.)
                self.steady_off = wrap_angle(self.steady_off - d);
            } else if can && (holds || quiet && stick.is_some()) && self.aligning_since == 0 {
                self.steady_off = if d.abs() >= AIM_MAX_STEP
                    && (self.turned_by_using(now_us) || self.cut_to_aim(now_us, p, gp_yaw))
                {
                    wrap_angle(self.steady_off - d)
                } else {
                    steady(self.steady_off, d)
                };
            }
        }
        if let Some(d) = by_rate {
            self.steady_off = wrap_angle(self.steady_off + d);
        }
        if core::mem::take(&mut self.steady_resume) && can {
            if let Some(h) = self.steady_held {
                self.steady_off = wrap_angle(h - gp_yaw);
            }
        }
        // 0.9.188: with the weapon wheel open the stick chooses, and the game's camera is on screen
        // as far as the game knows: whatever it turns, the view stays. So at a lock, a key or the wires.
        let still = self.wheel != wheel::Phase::Off || self.sticks.shut();
        if let (true, true, Some(h)) = (can, still, self.steady_held) {
            self.steady_off = wrap_angle(h - gp_yaw);
        }
        // 0.9.177: hanging from the parachute the view turns with the body, as with a vehicle (the
        // game turns the body alone: the view ended up beside or behind it), and comes round to
        // where it faces.
        let chute = (can && ride::chute(now_us) && ride::chute_turns())
            .then(|| self.here())
            .flatten()
            // SAFETY: inside the hook; the local player's ped right now.
            .map(|ped| unsafe { viper_rt::engine::heading(ped) })
            .filter(|h| h.is_finite());
        if let (Some(h), Some(held)) = (chute, self.steady_held) {
            let dt = (now_us.saturating_sub(self.chute_us) as f32 / 1_000_000.0).min(0.1);
            // What getting out of the vehicle left between the view and the game's camera goes in
            // too, once: that camera is not turned to the view here.
            let left = if self.chute_heading.is_none() {
                self.car_off
            } else {
                0.0
            };
            if self.aligning_since != 0 {
                self.aligning_since = 0;
                self.prev_gp = None;
                self.turn_rx = None;
            }
            self.car_off = 0.0;
            let with = held + left + wrap_angle(h - self.chute_heading.unwrap_or(h));
            self.steady_off = wrap_angle(ride::come_round(with, h, dt) - gp_yaw);
        }
        self.chute_heading = chute;
        self.chute_us = now_us;
        self.third_stick_tick(now_us, gp_yaw, holds);
        self.steady_prev = Some(gp_yaw);
        if pedask::ROAMING.no(now_us) {
            self.steady_using_us = now_us;
        }
        // SAFETY: inside the hook; the local player's ped right now.
        self.steady_at = self
            .here()
            .map(|ped| unsafe { viper_rt::engine::position(ped) });
        let out = wrap_angle(gp_yaw + self.steady_off);
        self.steady_held = Some(out);
        out
    }

    /// (`third_stick`) On foot with the view from behind, and the stick is not the game's.
    fn third_steps(&self) -> bool {
        self.third && self.config.third && self.target.is_some_and(|t| t.on_foot)
    }

    /// (`third_stick`) The view's heading is the mod's own now. Not while a weapon is aimed (the game's fine
    /// aim turns the view), with the weapon wheel open, under a parachute, or using something (a cash machine).
    /// (An input that cannot be read counts as held.) At a vehicle's lock or its key it is, whatever else: as
    /// the key is copied the character does not move about by the game's word either, and the view then
    /// went round with the game's camera (run 58).
    fn third_holds(&self, now_us: u64) -> bool {
        self.third_steps()
            && self.wheel == wheel::Phase::Off
            && !ride::chute(now_us)
            && (self.sticks.games()
                || !pedask::ROAMING.no(now_us)
                    && !(self.target.is_some_and(|t| t.armed)
                        && !(control_now(viper::controls::AIM) < AIM_HELD)))
    }

    /// (`third_stick`, thirdstick.rs) One call on foot, the view's heading kept so far (`steady_off`): the
    /// stick's steps are put on it, and the game's camera is brought behind it. `holds`: [`Self::third_holds`].
    fn third_stick_tick(&mut self, now_us: u64, gp_yaw: f32, holds: bool) {
        self.third_push = None;
        if !holds {
            self.third_flick.step(None);
            self.third_orbit.stop();
            return;
        }
        // What getting out of a vehicle left between the view and the game's camera goes in, once.
        if self.car_off != 0.0 || self.aligning_since != 0 {
            let held = self.steady_held.unwrap_or(gp_yaw) + self.car_off;
            self.steady_off = wrap_angle(held - gp_yaw);
            self.car_off = 0.0;
            self.aligning_since = 0;
            self.prev_gp = None;
            self.aim_prev_gp = None;
        }
        // (The stick is the menu's, the phone's, the weapon wheel's or a small game's: the host gives it to the game.)
        let ours = !self.sticks.games()
            && !self.hands.wheel()
            && !self.hands.pad_wheel()
            && !self.hands.map()
            && !vrmenu::is_open()
            && !phone::out(now_us)
            && self.hands.grip(0).is_none_or(|g| g < lookback::LEFT_OPEN);
        // (A real pad alone, whose stick the host does not tell, as the game reads it. Its camera goes round with
        // it then, unseen. That back is +1, as with the left stick, is not known: the other way, a push ahead
        // puts the view behind.)
        let mode = self.config.third_stick;
        let rests = self.sticks.shut();
        let stick = (ours && mode != thirdstick::Mode::Off).then(|| {
            if rests {
                return [0.0; 2];
            }
            self.hands.right_stick_both(now_us / 1000).unwrap_or([
                control_now(viper::controls::LOOK_LR),
                -control_now(viper::controls::LOOK_UD),
            ])
        });
        if mode == thirdstick::Mode::Smooth {
            self.third_orbit_tick(now_us, stick);
        }
        let view = wrap_angle(gp_yaw + self.steady_off);
        let flick = stick.filter(|_| mode == thirdstick::Mode::Steps);
        let turn = match self.third_flick.step(flick) {
            Some(thirdstick::Ask::Turn(by)) => Some((by, if by > 0.0 { "left" } else { "right" })),
            Some(thirdstick::Ask::Behind) => self
                .here()
                // SAFETY: inside the hook; the local player's ped right now.
                .map(|ped| wrap_angle(unsafe { viper_rt::engine::heading(ped) } - view))
                .filter(|d| d.is_finite() && d.abs() > thirdstick::THERE)
                .map(|d| (d, "behind the character")),
            None => None,
        };
        if let Some((by, what)) = turn {
            self.steady_off = wrap_angle(self.steady_off + by);
            self.aim_prev_gp = None;
            self.third_cut(now_us);
            self.snap_note = Some(alloc::format!(
                "vr third stick: {what}: the view turned {:.0} deg at once round the character (heading {:.0} deg; the game's camera was {:.0} deg off it before)",
                by.to_degrees(),
                wrap_angle(view + by).to_degrees(),
                self.third_apart.to_degrees()
            ));
        }
        if ours {
            let apart = wrap_angle(self.steady_off);
            self.third_push = Some(self.third_behind.step(now_us, apart));
        }
    }

    /// (`third_stick = "smooth"`, orbit.rs) One call of the turn round the character by the right `stick`
    /// (`None`: both are something else's now, and the view rests).
    fn third_orbit_tick(&mut self, now_us: u64, stick: Option<[f32; 2]>) {
        if self.sticks.games() {
            // It stays as it is, its height, its distance and its tilt.
            self.third_orbit.stop();
            self.third_orbits = true;
            return;
        }
        // (As the player holds it: the host turned it by what it was told at the last call.)
        let (lr, ud) = stick_now();
        let (lr, ud) = padwalk::unturned(lr, ud, self.game.walk_turn.unwrap_or(0.0));
        let speed = self
            .here()
            // SAFETY: inside the hook; the local player's ped right now.
            .and_then(|ped| unsafe { viper_rt::engine::velocity(ped) })
            .map_or(0.0, |v| libm::hypotf(v.x, v.y));
        let rate = match self.config.third_turn_rate {
            r if r > 0.0 => r,
            _ => orbit::GAMES_OWN,
        }
        .to_radians();
        let way = orbit::Way {
            rate,
            most: self.config.third_come_most.to_radians(),
            curve: self.config.third_curve,
            games: self.config.third_updown_game,
        };
        let sticks = stick.map_or([[0.0; 2]; 2], |right| [right, [lr, -ud]]);
        let by = self.third_orbit.step(now_us, sticks, way, speed);
        if by != 0.0 {
            self.steady_off = wrap_angle(self.steady_off + by);
            // (Not a turn of the game's for `aim_hold` to keep off the view.)
            self.aim_prev_gp = None;
        }
        if self.third_orbit.turning() {
            // The game's camera is pushed after the view for as long as that turns.
            self.third_behind.anew();
        }
        if let Some(line) = self.third_orbit.told(now_us, rate) {
            self.snap_note = Some(line);
        }
        self.third_orbits = true;
    }

    /// The view from behind is somewhere else from this call on: nothing of its place is eased from where it
    /// was, and the host dims the picture for a moment as the new one comes (blink.rs).
    fn third_cut(&mut self, now_us: u64) {
        car::start_fade(now_us);
        self.third_glide = third::Glide::NEW;
        self.third_held.forget();
        self.third_game.forget();
        self.third_swap = clearway::Swap::NEW;
        self.third_view = None;
        self.third_lost_us = 0;
        self.third_src = 0;
        self.third_behind.anew();
        clearway::forget_room();
    }

    /// The local player's ped, if it is the one the camera is on.
    fn here(&self) -> Option<usize> {
        self.target
            .map(|t| t.ped)
            .filter(|&p| viper_rt::engine::local_ped() == p)
    }

    /// (0.9.191) A big turn of the game's camera, to where the player looks, with the player
    /// standing where they were: its aim starting ([`cut_to_look`]), not a scene or a new place.
    /// So is the cut that takes it back after.
    fn cut_to_aim(&mut self, now_us: u64, from: f32, to: f32) -> bool {
        // (`chute_us` is of the last `steady_tick`: what is known is of just before.)
        if now_us.saturating_sub(self.chute_us) > AIM_GAP_US {
            self.cut_kept = 0.0;
            return false;
        }
        let (Some(ped), Some(at)) = (self.here(), self.steady_at) else {
            return false;
        };
        // SAFETY: inside the hook; the local player's ped right now.
        let moved = unsafe { viper_rt::engine::position(ped) } - at;
        let flat = Vec3::new(self.look.x, self.look.y, 0.0);
        if !(moved.length() < 1.0 && flat.length() > 0.1) {
            self.cut_kept = 0.0;
            return false;
        }
        let d = wrap_angle(to - from);
        let (there, back) = (
            cut_to_look(from, to, heading_of(flat)),
            self.cut_kept != 0.0 && wrap_angle(d + self.cut_kept).abs() < CUT_TO_LOOK,
        );
        if there || back {
            viper::log!(
                "vr steady view: a cut of the game's camera kept off the view: {:.1} deg, {}",
                d.to_degrees(),
                if there {
                    "to where the player looks"
                } else {
                    "back from there"
                }
            );
        }
        self.cut_kept = if there { d } else { 0.0 };
        there || back
    }

    /// Whether the character is where they were at the last call (within a metre): nobody took them elsewhere.
    fn in_place(&self) -> bool {
        let (Some(ped), Some(at)) = (self.here(), self.steady_at) else {
            return false;
        };
        // SAFETY: inside the hook; the local player's ped right now.
        let moved = unsafe { viper_rt::engine::position(ped) } - at;
        moved.length() < 1.0
    }

    /// 0.9.167: whether a big turn of the game's camera now comes from the player starting or
    /// ending the use of something (a cash machine turns the player to it), standing where they
    /// were: not a scene or a new place, which the view should face.
    fn turned_by_using(&mut self, now_us: u64) -> bool {
        let (Some(ped), Some(at)) = (self.here(), self.steady_at) else {
            return false;
        };
        // SAFETY: inside the hook; the local player's ped right now.
        let (moved, roaming) = unsafe {
            (
                viper_rt::engine::position(ped) - at,
                pedask::ROAMING.now(ped, now_us),
            )
        };
        if roaming == Some(false) {
            self.steady_using_us = now_us;
        }
        let near = moved.x * moved.x + moved.y * moved.y + moved.z * moved.z < 1.0;
        near && self.steady_using_us != 0 && now_us.saturating_sub(self.steady_using_us) < 1_000_000
    }

    /// 0.9.158 (`keep_screen`, screen.rs): a script of the game switched the script cameras off:
    /// the VR camera is made the active one again and, if it went, gets the screen back now.
    fn keep_screen(&mut self, cam: Camera, now_us: u64) {
        if !self.config.keep_screen || self.wheel != wheel::Phase::Off {
            return;
        }
        let off = viper_rt::engine::cam_render_state() == Some(CAM_STATE_OFF);
        if !screen::owed() && !(off && screen::may_keep(now_us)) {
            return;
        }
        let mut a = Args::new();
        a.i32(cam.id()).bool(true);
        // SAFETY: SET_CAM_ACTIVE is `(i32 cam, bool)`; inside the hook with VR live.
        unsafe { raw::call(&cmd::SET_CAM_ACTIVE, &a, 0) };
        if off {
            viper_rt::engine::cam_start_rendering(0);
        }
    }

    /// (minigame.rs `Sticks`) One hook call: whether the sticks are the game's now, at a vehicle's lock, its key
    /// or its wires. `camera`: the heading of the game's own camera.
    fn sticks_now(&mut self, camera: f32, now_us: u64) {
        // (A real pad's stick is not in the host's block: as the game reads it.)
        let right = self
            .hands
            .right_stick_held(now_us / 1000)
            .unwrap_or_else(|| {
                [viper::controls::LOOK_LR, viper::controls::LOOK_UD].map(control_now)
            });
        self.key_stick = right;
        let (x, y) = stick_now();
        let on = minigame::goes_on(now_us) || self.wires.on();
        let line = self
            .sticks
            .step(on, right, libm::hypotf(x, y), camera, now_us);
        self.hands.rests = self.sticks.shut();
        if let Some(line) = line {
            self.car_say(line);
        }
    }

    /// Turns the camera: body from the gameplay camera (`gp`: the mouse), head on top.
    fn update(&mut self, now_us: u64, gp: Rotation) {
        let Some(cam) = self.cam else { return };
        if !self.live {
            return;
        }
        self.keep_screen(cam, now_us);
        // From behind (the character, or the vehicle) or from the character's eyes (third.rs):
        // decided here for the whole call, before the vehicle's frame is made for it.
        self.third_decide(now_us);
        self.sticks_now(gp.yaw, now_us);
        let cfg = self.config;
        let body_pitch = if cfg.mouse_pitch && gp.pitch.is_finite() {
            gp.pitch.clamp(-1.4, 1.4)
        } else {
            0.0
        };
        let body_yaw = if gp.yaw.is_finite() { gp.yaw } else { 0.0 };
        let (head, pose) = self.head(now_us);
        // In a vehicle the view turns with the vehicle, not the game's chase camera (car.rs).
        // (The view from behind stays until the character is hidden, entryway.rs `Cut`.)
        let fresh = self.cockpit_frame(now_us).filter(|_| !self.third_leaves());
        // (`veh_exit_unseen`) Before the view's heading is made: it may face out of the door now.
        self.leave_now(now_us);
        self.dark_now(now_us);
        self.third_push = None;
        self.third_orbits = false;
        let body_yaw = if (cfg.steady_view || self.third_steps()) && !cfg.larpvr_view {
            let on_foot = self.target.is_some_and(|t| t.on_foot);
            self.steady_tick(
                now_us,
                body_yaw,
                head.is_some() && fresh.is_none() && on_foot,
            )
        } else {
            self.rate.off();
            body_yaw
        };
        // (`third_tilt`) Under the head's own turn: of the whole world, as the heading is.
        let tilt = self.third_tilt.step(
            now_us,
            self.third_orbits.then_some(cfg.third_tilt),
            cfg.third_tilt_most.to_radians(),
            self.third_orbit.lifted(),
        );
        let body_pitch = body_pitch + tilt;
        // The cockpit view goes on or off: the view's heading jumps; a short fade to black
        // (host 0.5.5), the old view held while the picture darkens.
        let switched = fresh.is_some() != self.cockpit_on;
        if switched {
            self.cockpit_on = fresh.is_some();
            if cfg.veh_fade {
                car::start_fade(now_us);
                self.hold = Some((now_us + car::HOLD_US, self.veh_frame));
            }
        }
        let veh_frame = match self.hold {
            Some((until, held)) if now_us < until => held,
            _ => {
                self.hold = None;
                fresh
            }
        };
        // Snap turn: on foot with the headset, the view's heading turns in steps (snap.rs).
        let wheel = self.wheel != wheel::Phase::Off;
        let games = self.sticks.games();
        let snap_on = self.aligning_since == 0
            && !wheel
            && !games
            && cfg.snap_turn > 0.0
            && !self.third_steps()
            && !phone::out(now_us)
            && head.is_some()
            && pose.is_some()
            && self.target.is_some_and(|t| t.on_foot);
        let stick_x = if snap_on {
            self.hands.right_stick(now_us / 1000)
        } else {
            None
        };
        let body_yaw = match stick_x {
            Some(x) => {
                let o = self
                    .snap
                    .step(now_us, body_yaw, x, cfg.snap_turn.to_radians());
                self.turn_rx = o.turn_rx;
                if let Some(d) = self.snap.done {
                    self.snap_note = Some(alloc::format!(
                        "vr snap: asked {:.0} deg, the game's camera turned {:.1} deg ({:.1} of it after letting go){} | push {} ms, settle {} ms",
                        d.step_deg,
                        d.turned_deg,
                        d.coast_deg,
                        if d.cut { ", CUT: did not reach the step" } else { "" },
                        d.push_ms,
                        d.settle_ms
                    ));
                }
                o.body_yaw
            }
            None => {
                self.snap.off();
                // (`turn_rate`, `third_stick`: the game's camera after the view; none otherwise.)
                self.turn_rx = self.third_push.or_else(|| self.rate.push());
                body_yaw
            }
        };
        if let Some(h) = head {
            if self.want_recenter {
                self.want_recenter = false;
                self.center_yaw = heading_of(Vec3::new(h[1].x, h[1].y, 0.0));
                self.seat_ref = None;
                // The view from behind (third.rs): where the headset is now is at the anchor.
                self.third_ref = None;
                self.third_orbit.home();
                self.car_off = 0.0;
                self.aligning_since = 0;
                // (A turn to the door under way would go on from the new front.)
                self.face = doorway::FaceTurn::NEW;
                self.left_facing = None;
                // Where the headset is now is "standing straight here", its height too (0.9.167:
                // the height only ever rose, and one taken too high left the body crouched with
                // no way back; pressed while crouching, standing up raises it again). A height
                // calibrated this session stays.
                if let Some(p) = pose.filter(|p| p.flags & FLAG_POSITION != 0) {
                    let n = neck_of(&p);
                    let y = lead::stand_height(
                        self.calib.map(|c| c.stand[1] - NECK_TO_EYES[1]),
                        n[1],
                        lead::seated(),
                    );
                    self.stand_ref = Some([n[0], y, n[2]]);
                }
                self.rise_since = 0;
            }
        }
        // Native turning (car.rs): the head's turn eats the offset kept from getting in or out;
        // on foot, the game's camera turned under the view comes off it (the view stays).
        let head_yaw = head.map(|h| heading_of(Vec3::new(h[1].x, h[1].y, 0.0)));
        if let (Some(a), Some(b)) = (head_yaw, self.prev_head_yaw) {
            self.car_off = car::gain(self.car_off, wrap_angle(a - b), cfg.veh_turn_gain);
        }
        self.prev_head_yaw = head_yaw;
        self.first_shot_tick(now_us);
        self.aim_hold_tick(
            now_us,
            body_yaw,
            head.is_some()
                && stick_x.is_none()
                && veh_frame.is_none()
                && self.chute_heading.is_none(),
        );
        // Sitting down, the view comes round with the body as it turns to the seat: never
        // further from the vehicle's front than the body is, and no faster than `veh_sit_turn`.
        let call_dt = if self.car_turn_us == 0 {
            0.0
        } else {
            (now_us.saturating_sub(self.car_turn_us) as f32 / 1_000_000.0).min(0.1)
        };
        self.car_turn_us = now_us;
        if let (Some(b), Some(t)) = (veh_frame, self.target) {
            if self.car_off != 0.0
                && cfg.veh_sit_turn > 0.0
                && !self.leave.going()
                && viper_rt::engine::local_ped() == t.ped
            {
                // SAFETY: `t.ped` is the live local player ped (checked here).
                let body = unsafe { viper_rt::engine::heading(t.ped) };
                let room = wrap_angle(body - car::heading(b)).abs();
                let rate = cfg.veh_sit_turn.to_radians();
                self.car_off = if self.glide_in() {
                    self.sit_turn.step(self.car_off, room, rate, call_dt)
                } else {
                    car::sit_turn(self.car_off, room, rate * call_dt)
                };
            } else {
                self.sit_turn = doorway::SitTurn::NEW;
            }
        } else {
            // (Out in the middle of it: the next one begins from rest.)
            self.sit_turn = doorway::SitTurn::NEW;
        }
        if self.aligning_since != 0 && veh_frame.is_none() {
            if let Some(p) = self.prev_gp {
                self.car_off = wrap_angle(self.car_off - wrap_angle(body_yaw - p));
            }
            self.prev_gp = Some(body_yaw);
        }
        // 0.9.143 (larpvr_view): the recentre follows the view larp-vr drew, so the hands and the
        // body (headset_to_world) agree with it: drawn = body + head - centre.
        // 0.9.144: larp-vr leaves the head's turn out while a trigger is held (its "aiming"):
        // seen from the drawn heading against the one this camera was given (with or without
        // the head's turn added); 3 frames in a row change the mode. Then this camera turns with
        // the head itself (as without larp-vr) and the recentre is left alone.
        if cfg.larpvr_view {
            if let (Some(hy), Some(drawn)) = (head_yaw, viewport::drawn_yaw()) {
                let rel = wrap_angle(hy - self.center_yaw);
                if let Some(set) = self.larp_set_yaw.filter(|_| rel.abs() > 0.1) {
                    let with = wrap_angle(drawn - (set + rel)).abs();
                    let without = wrap_angle(drawn - set).abs();
                    let says_adds = with < without;
                    if says_adds != self.larp_adds && (with - without).abs() > 0.05 {
                        self.larp_votes += 1;
                        if self.larp_votes >= 3 {
                            self.larp_adds = says_adds;
                            self.larp_votes = 0;
                            viper::log!(
                                "vr larp-vr: {} (head {:.0} deg from the centre)",
                                if says_adds {
                                    "larp-vr turns the view by the head again"
                                } else {
                                    "larp-vr holds the view (trigger held): this camera turns with the head"
                                },
                                rel.to_degrees()
                            );
                        }
                    } else {
                        self.larp_votes = 0;
                    }
                }
                if self.larp_adds {
                    let want = wrap_angle(hy + body_yaw - drawn);
                    let d = wrap_angle(want - self.center_yaw);
                    self.center_yaw =
                        wrap_angle(self.center_yaw + if d.abs() > 0.35 { d } else { d * 0.05 });
                }
            }
        }
        let larpvr = cfg.larpvr_view && self.larp_adds;
        let center_yaw = self.center_yaw;
        let flies = self.ride == ride::Ride::Flying;
        // The right stick pulled back (lookback.rs): behind the vehicle while it is held, or the
        // player turned round on foot.
        // Y gets in and out: from then on the body is on its way (the game tells of a seat to be
        // left only once it is), and the open neck would come through a view that looks back.
        if self.hands.pressed(0) & fingers::BTN_FACE2 != 0 {
            self.door_us = now_us.max(1);
        }
        // (From behind on foot it is `third_stick`'s: behind the character.)
        let stick = (self.may_look_back(
            now_us,
            head.is_some() && pose.is_some(),
            veh_frame.is_some(),
        ) && !self.third_steps())
        .then(|| self.hands.right_stick_both(now_us / 1000))
        .flatten();
        let (held, pulled) = self.pull.step(stick);
        let back = held && veh_frame.is_some() && !self.car.following(now_us);
        if back && !self.back {
            self.car_say(String::from("looking back (right stick)"));
        }
        if back != self.back && self.third {
            // From behind the vehicle to in front of it or back: never on a way through it.
            self.third_cut(now_us);
        }
        self.back = back;
        lookback::set_beside(
            back && !flies && !self.third && self.target.is_some_and(|t| !t.on_foot && t.cabin),
            now_us,
        );
        let make = |off: f32| {
            let vf = veh_frame.map(|b| {
                if flies {
                    car::turn_in_frame(b, off)
                } else {
                    car::turn_frame(b, off)
                }
            });
            let by = body_yaw + off;
            // Only the picture looks back: the hands and the body go by `vf`.
            let seen = vf.map(|b| {
                let b = if back {
                    car::turn_in_frame(b, core::f32::consts::PI)
                } else {
                    b
                };
                // (Got in: what is left of the tilt goes, as it does on foot.)
                if tilt == 0.0 {
                    b
                } else {
                    tipped(b, tilt)
                }
            });
            let rot = match (head, seen) {
                // larp-vr adds the head's turn to whatever camera is drawn.
                (Some(_), Some(b)) if larpvr => rotation_of(b),
                (Some(_), None) if larpvr => Rotation {
                    pitch: 0.0,
                    roll: 0.0,
                    yaw: by,
                },
                (Some(h), Some(b)) => car::compose_in(b, h, center_yaw, cfg.invert_roll),
                (None, Some(b)) => rotation_of(b),
                (Some(h), None) => compose(by, body_pitch, h, center_yaw, cfg.invert_roll),
                (None, None) => Rotation {
                    pitch: if cfg.mouse_pitch {
                        body_pitch
                    } else {
                        gp.pitch.clamp(-1.4, 1.4)
                    },
                    roll: 0.0,
                    yaw: by,
                },
            };
            (vf, by, rot)
        };
        // From behind a vehicle (third.rs) the view is straight behind it: no heading is kept
        // from getting in.
        let behind = self.third && veh_frame.is_some();
        // (Nor coming from there: the first picture looks ahead already.)
        let cut = self.cut_us == now_us;
        if behind || cut {
            self.car_off = 0.0;
        }
        // (`veh_exit_turn`) The view's turn to the door, this call's part of it.
        let mut turn_by = 0.0;
        if self.third || cfg.larpvr_view {
            self.face = doorway::FaceTurn::NEW;
        } else if self.face.on() {
            turn_by = self.face.step(call_dt);
            self.car_off = wrap_angle(self.car_off + turn_by);
        }
        // (Out on foot the player's own turn, with the head or the stick, takes the rest of it over.)
        let out_turning = self.face.on() && veh_frame.is_none();
        let x = if out_turning {
            self.hands.right_stick(now_us / 1000).unwrap_or(0.0)
        } else {
            0.0
        };
        if self.face_own.takes(out_turning, head_yaw, x) {
            self.car_say(alloc::format!(
                "vr car: veh_exit_turn: the player turns: the {:.0} deg left of the turn to the door are dropped",
                self.face.left().to_degrees()
            ));
            self.face.stop();
        }
        // (`veh_tool_view`) At a locked door: turned to the slim jim or the phone once, and kept there
        // whatever the game's camera does, until the character is in the car.
        let to_tool = if veh_frame.is_none() && !self.third && !cfg.larpvr_view {
            let now = wrap_angle(body_yaw + self.car_off);
            let to = self.tool.heading(now, call_dt);
            to.or_else(|| self.safe.heading(now, call_dt))
        } else {
            None
        };
        if let Some(h) = to_tool {
            self.car_off = wrap_angle(h - body_yaw);
            self.face = doorway::FaceTurn::NEW;
            self.aligning_since = 0;
            self.prev_gp = None;
        } else if self.tool_faces && veh_frame.is_none() && self.car_off != 0.0 {
            // Given up: the game's camera is turned under the view, as after any getting out.
            self.aligning_since = now_us.max(1);
            self.prev_gp = Some(body_yaw);
        }
        self.tool_faces = to_tool.is_some();
        let (mut vf, mut by, mut rot) = make(self.car_off);
        if let Some(b) = vf.filter(|_| self.leave.going()) {
            self.left_facing = Some(car::heading(b));
        }
        // (`veh_exit_out`) Out of a car by the player's own button: the view's heading faces away
        // from it at once, and is left there while the character climbs out (the head's own turn
        // is on top of it as always; the game's camera is turned under it as after any getting
        // out, so nothing turns when that is over).
        let mut faced = false;
        if switched
            && veh_frame.is_none()
            && (cfg.veh_exit_out || self.leave.going())
            && !self.third
            && !cfg.larpvr_view
        {
            let way = self.exit_heading(now_us);
            // (`veh_exit_unseen`) It faces out already, and stays so, unless the character got
            // out on the other side.
            // (Its turn may still be under way: then it goes on, to that side or to the other.)
            // (Walking off ends `leave` at this very call, and it may have ended in the seat or not have begun:
            // then the view's heading is the one it had in the vehicle at the last call.)
            let led = self.left_facing.take();
            let faces = led.is_some() || self.leave_end.is_some();
            let was = led.or(self
                .veh_frame
                .filter(|_| self.view_yaw.is_some())
                .map(car::heading));
            let way = match (was.map(|was| was + turn_by), way) {
                (Some(was), way) if faces || way.is_ok() => {
                    Ok(self.face.goes_out(was, way.ok(), faces, cfg.veh_exit_turn))
                }
                (_, way) => way,
            };
            match way {
                Ok(out) => {
                    self.car_off = wrap_angle(out - body_yaw);
                    (vf, by, rot) = make(self.car_off);
                    self.aligning_since = now_us.max(1);
                    self.prev_gp = Some(body_yaw);
                    faced = true;
                    self.car_say(alloc::format!(
                        "vr car: veh_exit_out: the view faces away from the vehicle's side (heading {:.0} deg; the view turned {:.0} deg for it in this picture, and {:.0} deg are to come in {:.1} s); the head turns on top of it, and the game's camera turns under it",
                        by.to_degrees(),
                        self.view_yaw
                            .map_or(0.0, |v| wrap_angle(rot.yaw - v))
                            .to_degrees(),
                        self.face.left().to_degrees(),
                        self.face.left_s()
                    ));
                }
                Err(why) => self.car_say(alloc::format!(
                    "vr car: veh_exit_out: the view is left as it was ({why})"
                )),
            }
        }
        if switched && cfg.veh_keep_view && !cfg.veh_fade && !behind && !cut && !faced {
            if let Some(v) = self.view_yaw {
                // Getting in or out: the view keeps looking where it looked.
                let d = wrap_angle(v - rot.yaw);
                self.car_off = wrap_angle(self.car_off + d);
                (vf, by, rot) = make(self.car_off);
                self.car_say(alloc::format!(
                    "vr car: the view keeps its heading ({:.0} deg kept); it comes round as the head turns{}",
                    self.car_off.to_degrees(),
                    if vf.is_none() { ", and the game's camera turns under it" } else { "" }
                ));
                // On foot, the game's camera is turned under the view; in a vehicle, not.
                self.aligning_since = if vf.is_none() { now_us.max(1) } else { 0 };
                self.prev_gp = vf.is_none().then_some(body_yaw);
            }
        }
        // (Not while the view is kept on the slim jim: it was turned round for one picture, run 54.)
        if pulled && vf.is_none() && !self.tool_faces {
            // Turned round: half a turn of the view at once, and the game's camera turned under it.
            self.car_off = wrap_angle(self.car_off + core::f32::consts::PI);
            (vf, by, rot) = make(self.car_off);
            self.aligning_since = now_us.max(1);
            self.prev_gp = Some(body_yaw);
            self.round_us = now_us.max(1);
            // Whether there is room to turn round the eyes was asked for another way of facing:
            // on the spot until the timer has asked again.
            TURN_ROOM.store(false, Ordering::Relaxed);
            self.car_say(String::from("turned round on foot (right stick)"));
        }
        // On foot after getting out: the game's camera turned (its right stick) towards the view.
        // (Not counting the time it could not: the weapon wheel open, a vehicle's lock, or no call at all, a menu.)
        let gap = now_us.saturating_sub(self.align_call_us);
        self.align_call_us = now_us;
        let mut wait = wheel || games || gap > AIM_GAP_US;
        if self.aligning_since != 0 && vf.is_none() && !wheel && !phone::out(now_us) {
            // The mod has the stick meanwhile: the player's own turn goes on the view.
            let x = self.hands.right_stick(now_us / 1000).unwrap_or(0.0);
            let dt = (gap as f32 / 1_000_000.0).min(0.1);
            let speed = if cfg.snap_turn <= 0.0 && cfg.turn_rate > 0.0 {
                cfg.turn_rate.to_radians() / lookback::OWN_RATE
            } else {
                1.0
            };
            let d = speed * self.own_turn.step(x, cfg.snap_turn.to_radians(), dt);
            if d != 0.0 {
                self.car_off = wrap_angle(self.car_off + d);
                (vf, by, rot) = make(self.car_off);
                wait = true;
            }
        } else {
            self.own_turn = lookback::OwnTurn::NEW;
        }
        // (Nor the view's own turn to the door, `veh_exit_turn`, up to 10 s: given up in the middle
        // of it, what was left would stay between the two.)
        if self.aligning_since != 0 && (wait || self.face.on()) {
            self.aligning_since = (self.aligning_since + gap).min(now_us);
        }
        if self.aligning_since != 0 {
            if vf.is_some()
                || (self.car_off.abs() < car::ALIGN_DONE && !self.face.on())
                || now_us.saturating_sub(self.aligning_since) > car::ALIGN_MAX_US
            {
                self.car_say(alloc::format!(
                    "vr car: the game's camera came round to the view ({:.1} deg left over, {} ms)",
                    self.car_off.to_degrees(),
                    now_us.saturating_sub(self.aligning_since) / 1000
                ));
                self.aligning_since = 0;
                self.prev_gp = None;
                self.turn_rx = None;
            } else {
                self.turn_rx = (!wheel && !games).then(|| car::align_push(self.car_off));
            }
        }
        let veh_frame = vf;
        let body_yaw = by;
        if veh_frame.is_some() != self.veh_frame.is_some() {
            self.car_say(alloc::format!(
                "vr car: cockpit view {}; the view's heading changed by {:.0} deg",
                if veh_frame.is_some() {
                    "on (the vehicle's)"
                } else {
                    "off (the game's camera)"
                },
                self.view_yaw
                    .map_or(0.0, |v| wrap_angle(rot.yaw - v).to_degrees())
            ));
        }
        self.veh_frame = veh_frame;
        // Seated, the arms and the headset go by the vehicle's heading.
        let (body_yaw, body_pitch) =
            veh_frame.map_or((body_yaw, body_pitch), |b| (car::heading(b), 0.0));
        let turned = rot.pitch.is_finite() && rot.yaw.is_finite() && rot.roll.is_finite();
        if turned {
            // Where the player faces: a look back from the seat is not a turn.
            self.view_yaw = Some(if back {
                wrap_angle(rot.yaw + core::f32::consts::PI)
            } else {
                rot.yaw
            });
            self.view_pitch = rot.pitch;
            self.larp_set_yaw = Some(rot.yaw);
            if let Err(Error::EntityGone) = cam.set_rotation(rot) {
                // Destroyed under us (a load, another script): stop until the timer makes a new one.
                self.unpublish();
                self.lost = Some(cam);
                self.diag.gone += 1;
                if !self.gone_logged {
                    self.gone_logged = true;
                    self.events |= EV_CAMERA_GONE;
                }
                return;
            }
        }
        // (jumps.rs) The parts of the view's turn at this call; the place's are added below.
        self.jump = jumps::Sample {
            now_us,
            view: viper_rt::math::look_direction(rot),
            head: head.map_or(jumps::Sample::NEW.head, |h| h[1]),
            anchor_yaw: body_yaw,
            game_yaw: gp.yaw,
            kept: self.car_off,
            centre: self.center_yaw,
            stick: self
                .hands
                .right_stick_held(now_us / 1000)
                .map_or(0.0, |[x, _]| x),
            flags: [
                (self.third, jumps::F_THIRD),
                (wheel, jumps::F_WHEEL),
                (self.aligning_since != 0, jumps::F_ALIGNING),
                (pulled || self.turn_rx.is_some(), jumps::F_OWN_TURN),
                (self.scope_view.is_some(), jumps::F_SCOPE),
                (
                    pose.is_some_and(|p| p.flags & FLAG_POSITION != 0),
                    jumps::F_HEADSET,
                ),
            ]
            .iter()
            .fold(0, |all, (on, bit)| if *on { all | bit } else { all }),
            ..jumps::Sample::NEW
        };
        self.third_apart = wrap_angle(body_yaw - gp.yaw);
        self.turn_body_tick(now_us);
        self.follow_head(cam, now_us);
        self.lead_tick(now_us, body_yaw, body_pitch, pose, turned.then_some(rot));
        self.jump_seen(now_us);
        // The body goes down and bends with the headset (body.rs).
        // (0.9.160) With the gun out in a vehicle the body is held as if standing still: the
        // game's shot bends it to the window, and the open neck came into the picture.
        // Not while getting in or out; nor on a motorcycle: there the neck does not show, and a
        // body held away from the game's pose was left undrawn in some frames.
        // Nor ducking (B held, the game's own button for it): the body is the game's then, and the
        // picture goes down with it.
        let (left, right) = (self.hands.pressed(0), self.hands.pressed(1));
        // (For `crouch_line`: the buttons the game crouches by.)
        if right & fingers::BTN_FACE2 != 0 {
            self.crouch_b_us = now_us.max(1);
        }
        if (left | right) & fingers::BTN_STICK != 0 {
            self.crouch_stick_us = now_us.max(1);
        }
        if vrmenu::on_screen() {
            self.crouch_menu_us = now_us.max(1);
        }
        let b_held = self.target.is_some_and(|t| !t.on_foot)
            && right & fingers::BTN_FACE2 != 0
            && !vrmenu::has_b();
        if !b_held {
            self.duck_held_us = 0;
        } else if self.duck_held_us == 0 {
            self.duck_held_us = now_us.max(1);
        } else if now_us.saturating_sub(self.duck_held_us) >= DUCK_HELD_US {
            self.duck_until_us = now_us + DUCK_UP_US;
        }
        let seated_gun = self.config.veh_hold_body
            && !self.third
            && !self.car.following(now_us)
            && now_us >= self.duck_until_us
            && self.target.is_some_and(|t| {
                !t.on_foot && t.cabin && t.armed && viper_rt::engine::local_ped() == t.ped
            });
        // (`veh_trunk_back`) Seated as it drives, first person, the arms the controllers': the
        // trunk leans back out of the view. Not the hiding of pose.rs: the whole body keeps
        // its shape and body.rs bends the spine, which it also writes into the frame the
        // clothes are drawn from, so they go with it. The eye point keeps the head of the pose
        // the hold began in (`body::game_head`), so the view does not go back with it.
        let back = self.config.veh_trunk_back;
        let seated_back = back > 0.0
            && control::gesture(true)
            && !self.third
            && !self.car.following(now_us)
            && now_us >= self.duck_until_us
            && self.seat_settled_us != 0
            && now_us.saturating_sub(self.seat_settled_us) >= self.trunk_waits(TRUNK_SETTLE_US)
            && now_us.saturating_sub(self.seat_told_us) < TRUNK_TOLD_US
            && self
                .target
                .is_some_and(|t| !t.on_foot && t.cabin && viper_rt::engine::local_ped() == t.ped);
        if seated_back != self.trunk_back_on {
            self.trunk_back_on = seated_back;
            if self.trunk_back_lines > 0 {
                self.trunk_back_lines -= 1;
                viper::log!(
                    "vr seat: the trunk {} (veh_trunk_back = {:.2}; {})",
                    if seated_back {
                        "leans back out of the view from now on"
                    } else {
                        "is the game's again"
                    },
                    back,
                    body::note()
                );
            }
        }
        body::set_seated(seated_gun || seated_back);
        body::set_seat_flat(seated_back);
        // (standing.rs) Out of a vehicle the body is the game's until it stands: nothing of the seat's
        // stance is kept, nor one of a body still bent.
        if let Some(t) = self.target {
            let foot = t.on_foot && viper_rt::engine::local_ped() == t.ped;
            let first = foot && !self.was_foot;
            let follows = self.car_following && self.car.outs != self.upright_for;
            let getting_out = first || (foot && (self.leave.going() || follows));
            self.was_foot = foot;
            body::set_ground(foot, getting_out, now_us);
            if getting_out {
                carhandle::getting_out(first, now_us);
                body::stance_soon(first, now_us);
            }
        }
        let lean = if seated_back {
            self.lean_ped + Vec3::new(0.0, -back, 0.0)
        } else {
            self.lean_ped
        };
        body::set_lean(
            (self.lean_ped.length() > 0.0 || seated_gun || seated_back).then_some(lean),
            now_us,
        );
        // (0.9.109) And the ped's speed: standing still, the body is planned from its kept
        // stance, not from the game's pose (body.rs). While a real step in the room pushes the
        // ped (roomstep.rs) it walks, whatever its speed is yet.
        body::set_speed(
            self.target
                .filter(|t| t.on_foot && viper_rt::engine::local_ped() == t.ped)
                // SAFETY: `t.ped` is the local player's ped right now.
                .and_then(|t| unsafe { viper_rt::engine::velocity(t.ped) })
                .filter(|v| v.is_finite())
                .map(|v| {
                    if crate::roomstep::walking_now() {
                        v.length().max(1.0)
                    } else {
                        v.length()
                    }
                })
                .or(seated_gun.then_some(0.0)),
            now_us,
        );
        self.look = viper_rt::math::look_direction(rot);
        self.scope_view = None;
        self.reach(now_us, body_yaw, body_pitch, pose);
        // The eye at a rifle's scope: the picture is what is seen in it (scope.rs).
        match self.scope_view.filter(|_| turned) {
            Some(v) => {
                let flat = libm::sqrtf(v.dir.x * v.dir.x + v.dir.y * v.dir.y);
                let along = Rotation {
                    pitch: libm::atan2f(v.dir.z, flat),
                    roll: 0.0,
                    yaw: heading_of(Vec3::new(v.dir.x, v.dir.y, 0.0)),
                };
                if cam.set_rotation(along).is_ok() {
                    viewport::set_scope(Some([v.by.x, v.by.y, v.by.z]));
                } else {
                    self.scope_view = None;
                    viewport::set_scope(None);
                }
            }
            None => viewport::set_scope(None),
        }
        // On foot, the stick to a side or back: the body keeps facing the view. The mod makes the
        // game see the ped as strafing (sidestep.rs, when `sidestep` is set): with empty hands,
        // where the game ignores the aim, and with a weapon in the hands too (`sidestep_armed`),
        // unless the player aims. Without those settings and with a weapon, the mod asks for the
        // game's aim (strafe.rs).
        let me = self
            .target
            .filter(|t| t.on_foot && viper_rt::engine::local_ped() == t.ped);
        let was = self.strafing || self.sidestepping;
        // (stance.rs, `crouch_free`) The game's crouch button: from the end of a short press on the
        // body is the game's until the character has gone down or up.
        let games = wheel
            || vrmenu::is_open()
            || phone::out(now_us)
            || pedask::SWIMMING.yes(now_us)
            || pedask::LADDER.yes(now_us)
            || pedask::ROAMING.no(now_us)
            || ride::chute(now_us);
        let freed = {
            // (Aiming, the body is the aim's and the button may be another thing. An input that
            // cannot be read counts as held.)
            let may = me.is_some()
                && !games
                && !self.to_vehicle(now_us)
                && control_now(viper::controls::AIM) < AIM_HELD;
            let duck = if me.is_some() {
                control_now(viper::controls::DUCK)
            } else {
                0.0
            };
            let b =
                me.is_some() && self.hands.pressed(1) & fingers::BTN_FACE2 != 0 && !vrmenu::has_b();
            let speed = me
                .filter(|_| duck > 0.0 || b)
                // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                .and_then(|t| unsafe { viper_rt::engine::velocity(t.ped) })
                .map_or(0.0, |v| libm::sqrtf(v.x * v.x + v.y * v.y));
            let look = stance::Look {
                duck,
                b,
                may,
                hold: if self.sidestepping {
                    "stepped to a side facing the view"
                } else if self.standing {
                    "was held to the view"
                } else {
                    "was the game's"
                },
                speed,
                eye: me.and(self.applied_off).map(|o| o.z + self.attach_rest.z),
                // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                posture: me.and_then(|t| unsafe { sidestep::posture(t.ped) }),
            };
            if let Some(line) = self.stance.step(look, now_us) {
                self.stance_note = Some(line);
            }
            let free = self.stance.free(now_us).filter(|_| cfg.crouch_free);
            // (body.rs) Nor does the mod hold it in the stance it stood in.
            if let Some(first) = free {
                body::stance_soon(first, now_us);
            }
            free.is_some()
        };
        // Seen from behind (third.rs) the character walks as the game has it, turning to where
        // the stick sends it: nothing here holds its body to the view.
        let steps = me.filter(|_| !self.third);
        // A test walks the ped with the keys this reads as the stick: while one is on, neither
        // the aim nor the setting is asked for (the test does its own). And the stick is read
        // only where its answer is used.
        let testing = sidestep::active() || force::active();
        // Gamepad mode (padwalk.rs, `pad_look`): while the left stick is held its "ahead" is a
        // heading taken when it left rest, so the head looks around without bending the path;
        // the host turns the stick the game sees, the view is not touched. Not where the stick
        // is not the view's or the body is the game's (there it is as it was): seen from behind,
        // swimming, on a ladder, under the parachute, using something, the phone out, a menu or
        // the weapon wheel open, a test, the mod's own push of the stick; nor with a host that
        // does not turn the stick.
        let pad_look = cfg.pad_look && control::gamepad() && !testing && steps.is_some();
        let turns = pad_look && self.game.turns_stick();
        if pad_look && self.walk_said != Some(turns) {
            self.walk_said = Some(turns);
            self.walk_note = Some(String::from(if turns {
                "vr pad look: on (Gamepad mode): running, the path keeps its heading while the head looks around, and the right stick turns it; standing, the body turns to the view past 18 deg"
            } else {
                "vr pad look: the host does not turn the stick (an older host): running, the stick goes with the view as before; standing, the body turns to the view past 18 deg"
            }));
        }
        let walk_may = turns
            && turned
            && head.is_some()
            && self.game.step.is_none()
            && !wheel
            && !self.sticks.games()
            && !vrmenu::is_open()
            && !phone::out(now_us)
            && !pedask::SWIMMING.yes(now_us)
            && !pedask::LADDER.yes(now_us)
            && !pedask::ROAMING.no(now_us)
            && !ride::chute(now_us);
        let (walk_d, ran) = if walk_may {
            let (lr, ud) = stick_now();
            // Aiming or shooting the stick is the view's, as the game's aim is (an input that
            // cannot be read counts as held).
            let held = |v: f32| v.is_nan() || v >= AIM_HELD;
            let free = held(control_now(viper::controls::AIM))
                || held(control_now(viper::controls::ATTACK));
            self.walk.step(
                now_us,
                libm::sqrtf(lr * lr + ud * ud),
                wrap_angle(rot.yaw - by),
                free,
            )
        } else {
            (0.0, self.walk.off(now_us))
        };
        // (`veh_exit_turn`) Out of a car with the view still turning to face away from it: the stick goes by where
        // that turn ends. By the view as it is the way would begin along the car's side, and bend.
        let to_come = Some(self.face.left()).filter(|d| {
            self.face.on()
                && d.is_finite()
                && me.is_some()
                && veh_frame.is_none()
                && self.game.turns_stick()
                && self.game.step.is_none()
                && !testing
                && !wheel
        });
        let walk_d = wrap_angle(walk_d + to_come.unwrap_or(0.0));
        let walk_held = self.walk.held() || to_come.is_some();
        self.game.walk_turn = walk_held.then_some(walk_d);
        // (Only a run the head looked away from: 5 degrees or more.)
        if let Some(r) = ran.filter(|r| r.most > 0.09) {
            self.walk_note = Some(alloc::format!(
                "vr pad look: the stick was held for {} ms on its own heading; the head looked up to {:.0} deg away from it",
                r.ms,
                r.most.to_degrees()
            ));
        }
        // (What the game reads is the stick as the host turned it: turned back, it is the
        // player's, and "to a side" is from the path.)
        let stick =
            (cfg.strafe && !testing && steps.is_some_and(|t| t.armed || cfg.sidestep.is_some()))
                .then(stick_now)
                .map(|(lr, ud)| padwalk::unturned(lr, ud, walk_d));
        let want = !freed && stick.is_some_and(|(lr, ud)| strafe::wanted(was, lr, ud));
        let armed = steps.is_some_and(|t| t.armed);
        // With a weapon in the hands the mod does it itself (`own`), except while the player
        // holds the aim (`aiming`; an input that cannot be read counts as held).
        let own = armed && cfg.sidestep.is_some() && cfg.sidestep_armed;
        let aiming = own && stick.is_some() && !(control_now(viper::controls::AIM) < AIM_HELD);
        self.strafing = want && armed && !own;
        strafe::apply(self.strafing);
        // The body faces where the head looks, as it does when the ped walks ahead (the game
        // takes the stick from the camera, which the head turns): with the stick's own direction
        // (0.8.5) a head turned to a side saw its own shoulder, and the step to the side became
        // a walk ahead.
        // (`pad_look`, the stick held: where the path goes.)
        let face = if !turned {
            body_yaw
        } else if walk_held {
            wrap_angle(rot.yaw + walk_d)
        } else {
            rot.yaw
        };
        let (mut side, mut standing) = (false, false);
        if let (Some(method), Some(t), Some((lr, ud))) = (
            cfg.sidestep,
            steps.filter(|t| !freed && (!t.armed || (own && !aiming))),
            stick,
        ) {
            if want {
                // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                unsafe { sidestep::apply(method, t.ped, now_us, Some(face)) };
                side = true;
                self.side_us = now_us;
                self.stand = Some(face);
                self.stand_follow = false;
            } else if method.holds_body()
                && lr.is_finite()
                && ud.is_finite()
                && libm::sqrtf(lr * lr + ud * ud) < STICK_REST
            {
                // The stick at rest: the body stays as it stands (after a step: as the step left
                // it, while the ped comes to a stop), and comes round to the head once that
                // looks far to a side. Only standing still: a ped the game itself walks (to a
                // car's door) is the game's.
                // SAFETY: `t.ped` is the local player's ped right now.
                let (heading, vel) = unsafe {
                    (
                        viper_rt::engine::heading(t.ped),
                        viper_rt::engine::velocity(t.ped),
                    )
                };
                let still = vel.is_some_and(|v| libm::sqrtf(v.x * v.x + v.y * v.y) < STILL_SPEED);
                let stopping =
                    self.stand.is_some() && now_us.saturating_sub(self.side_us) < STAND_GRACE_US;
                if heading.is_finite() && (still || stopping) {
                    let turn = cfg.turn_body.then(|| stand_turn(&cfg).0);
                    let (mut at, mut follow) =
                        stand_direction(self.stand, self.stand_follow, heading, face, turn);
                    // giro3: armed, the body comes round to the head (and gun hand) all the time.
                    if turned && cfg.aim_body_head && t.armed {
                        at = torso_ease(
                            self.stand.unwrap_or(heading),
                            torso_target(face, now_us),
                            now_us,
                        );
                        follow = false;
                        TORSO_N.fetch_add(1, Ordering::Relaxed);
                    }
                    self.stand = Some(at);
                    self.stand_follow = follow;
                    // Coming to a stop (after a step, or after the aim) the game still has to
                    // see the ped as strafing: a ped that slides to a side and no longer
                    // strafes turns to where it slides, whatever its body is held to (0.8.9:
                    // 69 degrees away for two seconds after the aim). Once it stands, the
                    // body's direction is enough.
                    let how = if stopping {
                        method
                    } else {
                        sidestep::Method::BODY
                    };
                    // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                    unsafe { sidestep::apply(how, t.ped, now_us, Some(at)) };
                    standing = true;
                }
            }
        }
        // giro2/giro3b: armed, the body is held to the head (eased) also with the stick moved or
        // the ped moving (giro3b: walking with the pistol drawn it stayed 50 deg off and the first
        // shot swung it 100 deg), unless it steps to a side or the player aims (above / below).
        // (`body_with_view`) With empty hands too, while the stick is pushed: the push ahead
        // goes where the head looks at once, and the game's own run does not turn the character
        // round in an arc first. Only the body turns (eased from where it faces), never the
        // view. Not sprinting (the gait of a body held to the view may be slower: the sprint is
        // the game's own), nor where the body is the game's: swimming, on a ladder, under the
        // parachute, using something, the phone out, a menu or the weapon wheel open. (Seen
        // from behind and in a vehicle `steps` is none.)
        let with_view = body_with_view_now(
            cfg.body_with_view_in(control::gamepad()) && cfg.aim_body_head,
            armed,
            stick.is_some_and(|(lr, ud)| libm::sqrtf(lr * lr + ud * ud) >= STICK_REST * 2.0),
            cfg.body_with_view_in(control::gamepad()) && {
                let v = control_now(viper::controls::SPRINT);
                v.is_nan() || v >= AIM_HELD
            },
            games,
        );
        if !side && !standing && turned && cfg.aim_body_head && !aiming && !freed {
            if let (Some(method), Some(t)) = (
                cfg.sidestep,
                steps.filter(|t| (t.armed && own) || with_view),
            ) {
                if SHOT_HOLD_US > 0 {
                    // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                    let from = self
                        .stand
                        .unwrap_or_else(|| unsafe { viper_rt::engine::heading(t.ped) });
                    let at = torso_ease(from, torso_target(face, now_us), now_us);
                    // SAFETY: as above.
                    unsafe { sidestep::apply(method, t.ped, now_us, Some(at)) };
                    self.stand = Some(at);
                    self.stand_follow = false;
                    standing = true;
                    AIM_HEAD_N.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        if !side && !standing {
            // Under the player's aim the game has the body, at the head: when the aim ends with
            // the stick at rest, the body is held there at once, as after a step.
            let prev_stand = self.stand;
            self.stand = aiming.then_some(face);
            if aiming {
                self.side_us = now_us;
            }
            self.stand_follow = false;
            // The aim that ends into a walk ahead leaves the ped to the game at once, as a step
            // does.
            if (self.sidestepping || self.standing || freed || (self.aimed && !aiming))
                && !sidestep::active()
            {
                sidestep::rest();
            }
            // While the player aims the game itself says "strafing": the mod says so too
            // (nothing changes), so that the answer does not drop to "no" for the calls between
            // the end of the aim and the hold above.
            if let (true, Some(method), Some(t)) = (aiming, cfg.sidestep, steps) {
                if turned && cfg.aim_body_head {
                    // giro2: the body to the head, strafing still said (the game's own answer);
                    // giro3: eased from where it stood.
                    // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                    let from =
                        prev_stand.unwrap_or_else(|| unsafe { viper_rt::engine::heading(t.ped) });
                    let at = torso_ease(from, torso_target(face, now_us), now_us);
                    self.stand = Some(at);
                    // SAFETY: as above.
                    unsafe { sidestep::apply(method, t.ped, now_us, Some(at)) };
                    AIM_HEAD_N.fetch_add(1, Ordering::Relaxed);
                } else {
                    // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                    unsafe { sidestep::apply(method.only_strafing(), t.ped, now_us, None) };
                }
            }
        }
        // For the log, every half minute on foot: how the character was walked, by mode.
        if let Some(t) = steps.filter(|_| turned) {
            // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
            let (heading, vel) = unsafe {
                (
                    viper_rt::engine::heading(t.ped),
                    viper_rt::engine::velocity(t.ped),
                )
            };
            let moves = vel.is_some_and(|v| libm::sqrtf(v.x * v.x + v.y * v.y) > 0.5);
            if let Some(l) = self.walked.note(
                now_us,
                (
                    control::gamepad(),
                    cfg.body_with_view_in(control::gamepad()),
                ),
                t.armed,
                side,
                standing || aiming,
                moves.then(|| wrap_angle(heading - rot.yaw)),
            ) {
                self.walk_note = Some(alloc::format!(
                    "vr walk ({}, body_with_view {}): {} calls on foot, a weapon in the hands in {}; the body stepped to a side facing the view in {}, was held to the view in {} (standing, armed or aiming), and moving with the body left to the game in {}: there it was {:.0} deg from the view on average, {:.0} at most",
                    if l.gamepad { "gamepad" } else { "motion" },
                    if l.with_view { "on" } else { "off" },
                    l.calls,
                    l.armed,
                    l.step,
                    l.held,
                    l.moving,
                    l.off_mean,
                    l.off_most
                ));
            }
        }
        self.aimed = aiming && !side && !standing;
        self.sidestepping = side;
        self.standing = standing;
        HOLD.store(
            if side {
                1
            } else if standing {
                2
            } else {
                0
            },
            Ordering::Release,
        );
        // Field of view: the headset's vertical fov when it publishes one.
        let fov = self.fov_for(pose);
        let fov = if self.scope_view.is_some() {
            scope::fov(scope::zoom())
        } else {
            fov
        };
        if (self.applied_fov - fov).abs() > 0.05 && cam.set_fov(fov).is_ok() {
            self.applied_fov = fov;
        }
        // For the host: what this call turned the camera with.
        let driven = pose.is_some() && head.is_some() && turned;
        // On foot with the VR menu closed: the host may turn the left stick to the left hand.
        let on_foot = me.is_some() && !vrmenu::is_open();
        // 0.9.150: empty hands with the arms on: the triggers make fists, a swing punches.
        // 0.9.164: is the phone out? (On foot and in a vehicle; phone.rs.)
        phone::set_on(cfg.phone_face);
        if let Some(t) = self
            .target
            .filter(|t| viper_rt::engine::local_ped() == t.ped)
        {
            // SAFETY: inside the hook; the local player's ped right now.
            unsafe {
                phone::look(t.ped, now_us);
                pedask::SWIMMING.look(t.ped, now_us);
                pedask::HOLDING.look(t.ped, now_us);
                // Every call with the phone out: B must stop at once as it goes away.
                if phone::out(now_us) {
                    pedask::HELD_UP.now(t.ped, now_us);
                }
                // (phoneleave.rs, `phone_no_crouch`) Nor is a B of the phone's ever a crouch.
                let out = phone::out(now_us);
                let look = phoneleave::Look {
                    on_foot: me.is_some(),
                    out,
                    held_up: !pedask::HELD_UP.just_no(),
                    b: self.hands.pressed(1) & fingers::BTN_FACE2 != 0 && !vrmenu::has_b(),
                    posture: me
                        .filter(|_| out || self.phone_leave.on())
                        .and_then(|t| sidestep::posture(t.ped)),
                };
                if let Some(line) = self.phone_leave.step(look, now_us) {
                    self.stance_note = Some(match self.stance_note.take() {
                        Some(before) => alloc::format!("{before} || {line}"),
                        None => line,
                    });
                }
                self.phone_leave.watch(t.ped, now_us);
                if self.phone_leave.no_crouch(now_us) {
                    control_off(viper::controls::DUCK);
                }
                viewport::set_stand_up(self.phone_leave.stand(now_us));
                pedask::ROAMING.look(t.ped, now_us);
                pedask::LADDER.look(t.ped, now_us);
                ride::look(t.ped, t.on_foot, now_us);
            }
            // On a ladder the hands climb it (climb.rs): the push goes where the room walk's does.
            let ladder = pedask::LADDER.yes(now_us) && !pedask::LADDER.just_no();
            if ladder && climb::on() && cfg.arms && !vrmenu::is_open() {
                // SAFETY: as above.
                let z = unsafe { viper_rt::engine::position(t.ped) }.z;
                let push = self
                    .climb
                    .step(now_us, core::mem::take(&mut self.climb_hands), z);
                self.game.step = push.map(|y| roomstep::to_xinput([0.0, y]));
            } else {
                self.climb.leave();
            }
        }
        let seated = self
            .target
            .is_some_and(|t| !t.on_foot && viper_rt::engine::local_ped() == t.ped);
        let fists = control::gesture(cfg.fists)
            && cfg.arms
            && me.is_some_and(|t| !t.armed)
            && !phone::out(now_us);
        // 0.9.204: a knife or a bat hits with the arm's swing too.
        let blade =
            cfg.arms && me.is_some_and(|t| t.armed) && blade::swings() && !phone::out(now_us);
        fingers::set_fists(fists && on_foot);
        self.game.turned(
            now_us / 1000,
            driven,
            self.link.last_seq,
            self.applied_fov,
            // At a scope the game is told the player aims: its bullets go then where the cross is.
            !wheel && (self.strafing || self.scope_view.is_some()),
            self.turn_rx,
            on_foot,
            seated,
            fists && !wheel,
            blade && !wheel,
        );
        if wheel && turned {
            self.own_view(rot, if driven { self.link.last_seq } else { 0 });
        }
        if core::mem::take(&mut self.game.just_opened) {
            self.events |= EV_GAME_OPENED;
        }
    }

    /// 0.9.192: whether the left controller is at the steering wheel (car.rs), for the host: its grip
    /// takes the wheel there, and the gun anywhere else.
    fn left_at_wheel(&mut self, now_us: u64, t: Target, hands: Option<Hands>, pose: Option<Pose>) {
        let hand = |k: usize| {
            hands
                .and_then(|h| h.pos[k])
                .zip(pose.filter(|p| p.flags & FLAG_POSITION != 0))
                .zip(self.veh_frame)
                .map(|((h, p), b)| {
                    let from_head = [h[0] - p.pos[0], h[1] - p.pos[1], h[2] - p.pos[2]];
                    let v = turn(-self.center_yaw, xr_to_game(from_head)) * self.scales().1;
                    let lean = if self.config.head_position && self.verify.ok() {
                        self.car_lean
                    } else {
                        Vec3::new(0.0, 0.0, 0.0)
                    };
                    // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
                    let axes = unsafe { viper_rt::engine::basis(t.ped) };
                    car::on_seat(b, axes, lean + v)
                })
        };
        let at = hand(0);
        self.left_up = at.map(|v| v.z);
        // The wheel is where it was, though the eyes are lower.
        // (And `veh_eye_wheel`'s glide is the eyes' own: the wheel is found from where they are.)
        let glides = self.eye_wheel.loose();
        let at = at.map(|v| v + self.duck_off() - glides);
        self.left_grips(at);
        // (`arms_in_vehicle`) A short press of a grip lets that hand go to its controller, the
        // next one puts it back on the wheel, wherever the hand is. Every ride starts with both
        // on the wheel. (Not the hand with the gun, nor in the VR menu.)
        if t.on_foot || !self.config.arms_in_vehicle {
            self.car_taps = [car::HandTap::NEW; 2];
        } else {
            for k in 0..2 {
                // (Nor the hand with the phone: phone.rs `arm_follows`.)
                // (`wires_by_hand`: nor a hand that closes on a wire.)
                let may = !(k == 0 && t.armed)
                    && !(k == 1 && phone::out(now_us))
                    && !vrmenu::is_open()
                    && !self.wires_arms;
                self.car_taps[k].step(self.hands.grip(k), may, now_us);
            }
        }
        // The game's own hands are on the wheel: they say how far its place goes.
        let eyes = self.applied_off.unwrap_or(t.base) + self.seat_rest + glides;
        let own = pose::own_hands().map(|h| h - eyes);
        // (`veh_hand_idles`) Driving with the hands the game's: its idle gestures (a hand to
        // the lap, to the gear lever, out of the window) are switched off by the game's own
        // attributes, as on foot (pose.rs `idle_tick`). What a hand then still does away from
        // its place is written down with what steered meanwhile (car.rs `RimWatch`).
        let keeps =
            !t.on_foot && t.drives && self.config.arms_in_vehicle && !self.config.veh_hand_idles;
        if keeps {
            pose::block_car_idles(now_us);
        }
        self.rim_look(now_us, t, keeps, eyes);
        let place = car::Place::CAR.with(own);
        let quiet = holster::car_quiet(now_us);
        // (`wires_by_hand`: a grip takes a wire there, not the wheel.)
        let may = t.drives && !vrmenu::is_open() && !self.wires_arms;
        let at = at.filter(|v| may && car::may_take(t.armed, quiet, *v));
        // The first times it comes there are logged, with the game's own hands to compare.
        if car::left_hand(at, place, now_us) && self.wheel_notes < WHEEL_NOTES {
            self.wheel_notes += 1;
            let [l, r] = own;
            let at = at.unwrap_or(l);
            self.car_say(alloc::format!(
                "the left hand is at the wheel: ({:.2}, {:.2}, {:.2}) from the eyes; the game's own hands at ({:.2}, {:.2}, {:.2}) and ({:.2}, {:.2}, {:.2})",
                at.x, at.y, at.z, l.x, l.y, l.z, r.x, r.y, r.z
            ));
        }
    }

    /// (`veh_hand_idles`) For the log: the game's own hands that leave their place at the wheel
    /// (car.rs `RimWatch`), seated and on no way into the seat. Nothing is moved here.
    fn rim_look(&mut self, now_us: u64, t: Target, keeps: bool, eyes: Vec3) {
        if !keeps || t.armed || self.entry.is_some() || !self.car.settled(now_us) {
            self.rim = [car::RimWatch::NEW; 2];
            self.rim_heading.1 = 0;
            if t.on_foot {
                if let Some([quiet, steered]) = self.rim_lines.end_ride() {
                    self.car_say(alloc::format!(
                        "veh_hand_idles: in this ride the game's hands left their place at the wheel {quiet} times with nothing steering and {steered} times with the steering"
                    ));
                }
            }
            return;
        }
        // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
        let (heading, speed) = unsafe {
            (
                viper_rt::engine::heading(t.ped),
                viper_rt::engine::velocity(t.ped).map_or(f32::NAN, |v| v.length()),
            )
        };
        let (was, at) = core::mem::replace(&mut self.rim_heading, (heading, now_us.max(1)));
        let dt = now_us.saturating_sub(at) as f32 / 1e6;
        let turn = if at != 0 && (0.005..0.2).contains(&dt) {
            snap::wrap(heading - was) / dt
        } else {
            0.0
        };
        let steering = car::Steering {
            stick: control_now(viper::controls::MOVE_LR),
            turn,
        };
        let own = pose::own_hands();
        for k in 0..2 {
            if self.car_taps[k].free() || !pose::own_hand_now(k, now_us) {
                self.rim[k] = car::RimWatch::NEW;
                continue;
            }
            let Some(a) = self.rim[k].step(now_us, own[k], steering) else {
                continue;
            };
            if !self.rim_lines.take(a.steered, now_us) {
                continue;
            }
            let (from, far, other) = (a.usual - eyes, a.far - eyes, own[1 - k] - eyes);
            self.car_say(alloc::format!(
                "veh_hand_idles: the game's {} hand left its place at the wheel {} (stick {:.2}, the vehicle turning {:.0} deg/s at most, {speed:.1} m/s now): from ({:.2}, {:.2}, {:.2}) to ({:.2}, {:.2}, {:.2}) from the eyes, {:.1} s, {}; the other hand at ({:.2}, {:.2}, {:.2}){}; idle gestures {}",
                ["left", "right"][k],
                if a.steered {
                    "with the steering"
                } else {
                    "with NOTHING steering"
                },
                a.stick,
                a.turn.to_degrees(),
                from.x,
                from.y,
                from.z,
                far.x,
                far.y,
                far.z,
                a.us as f32 / 1e6,
                if a.back { "and back" } else { "still away" },
                other.x,
                other.y,
                other.z,
                if pose::own_hand_now(1 - k, now_us) {
                    ""
                } else {
                    " (an old reading: this mod poses it now)"
                },
                if pose::idles_blocked() {
                    "switched off"
                } else {
                    "not switched off: the switch was not found"
                },
            ));
        }
    }

    /// (`veh_trunk_back`) How long the trunk waits to lean back: the game's grip on the wheel is
    /// learnt first (rim.rs), from hands the lean has not moved; not for ever. Once it leans it
    /// stays so.
    fn trunk_waits(&self, least_us: u64) -> u64 {
        // (A passenger's hands, or those in a boat, are never learnt: nothing to wait for.)
        let learns = self.config.veh_hands_hold
            && self.config.arms_in_vehicle
            && self.target.is_some_and(|t| t.drives)
            && !self.rim_hook.no_wheel(self.ride_veh)
            && !self.trunk_back_on
            && self.ride == ride::Ride::Other
            && !rim::known(ride::model(self.ride_veh));
        if learns {
            TRUNK_LEARN_US.max(least_us)
        } else {
            least_us
        }
    }

    /// (`veh_hands_hold`, rim.rs) One hook call in a vehicle: what the pose calls are to do with the
    /// hands on the wheel. (Not reached while the character gets in: control.rs holds them off.)
    fn hold_wheel(&mut self, now_us: u64, t: Target, free: [bool; 2]) {
        if !self.config.veh_hands_hold || self.third {
            return;
        }
        let veh = self.ride_veh;
        // (`veh_eye_wheel`: the eyes as they are drawn.)
        let eyes = self.applied_off.unwrap_or(t.base) + self.seat_rest + self.eye_wheel.loose();
        let seen = rim::Seen {
            now_us,
            veh,
            model: ride::model(veh),
            drives: t.drives && self.ride == ride::Ride::Other,
            free,
            armed: t.armed,
            phone: phone::out(now_us),
            sits: car::engine_on() && !self.entry_arms.asks() && !self.seat_sign_now.1,
            thrown: self.ducking || self.duck.is_down() || now_us < self.duck_until_us,
            leaves: control_now(viper::controls::ENTER) >= 0.5,
            // (Nor with the trunk leaned back: the game's hands are not on the wheel then.)
            // (Nor while the character struggles: selfdrive.rs.)
            rests: self.entry.is_none()
                && self.car.settled(now_us)
                && !self.trunk_back_on
                && !self.seat_hold.draws(),
            stick: control_now(viper::controls::MOVE_LR),
            // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
            velocity: unsafe { viper_rt::engine::velocity(t.ped) },
            eyes,
            own: pose::own_hands(),
        };
        let line = self.rim_hook.step(&seen, || {
            let mut a = Args::new();
            // SAFETY: inside the hook; the player's vehicle on this call (`cockpit_frame`).
            // GET_VEHICLE_WHEEL_COUNT is `(Handle) -> i32`.
            unsafe {
                a.push_slots(&viper_rt::engine::script_handle(veh));
                raw::call(&cmd::GET_VEHICLE_WHEEL_COUNT, &a, 1).i32()
            }
        });
        if let Some(line) = line {
            self.car_say(line);
        }
    }

    /// For the log: where the left grip closes in a vehicle, and what it takes there.
    fn left_grips(&mut self, at: Option<Vec3>) {
        let steers = self.hands.steers();
        let closed = holster::car_held(self.left_was[1], self.hands.grip(0).unwrap_or(0.0));
        let was = core::mem::replace(&mut self.left_was, [steers, closed]);
        let took = if steers && !was[0] {
            "the wheel"
        } else if closed && !was[1] && !self.config.arms_in_vehicle {
            "the gun"
        } else {
            return;
        };
        if let Some(at) = at.filter(|_| self.wheel_notes < WHEEL_NOTES) {
            self.wheel_notes += 1;
            self.car_say(alloc::format!(
                "the left grip closed on {took} at ({:.2}, {:.2}, {:.2}) from the eyes",
                at.x,
                at.y,
                at.z
            ));
        }
    }

    /// The left hand for the gun in a vehicle (holster.rs).
    fn car_hand(&self, now_us: u64, t: Target, hands: Option<Hands>) -> Option<holster::CarHand> {
        let grip = self.hands.grip(0).filter(|_| !ride::flying(now_us))?;
        // (`arms_in_vehicle`, run 43) The grips only hold the wheel and let it go: a weapon comes
        // and goes with the game's own button (the left bumper). Nothing is asked for here.
        let gun = !self.config.arms_in_vehicle;
        let grip = if gun { grip } else { 0.0 };
        Some(holster::CarHand {
            grip,
            trigger: hands.and_then(|h| h.buttons[0]).map_or(0.0, |b| {
                if b.trigger.is_finite() {
                    b.trigger
                } else {
                    0.0
                }
            }),
            steers: gun && self.hands.steers(),
            armed: t.armed,
            up: self.left_up,
        })
    }

    /// The arms' goals for [`pose`]: where each controller is from the headset, put where it is
    /// from the camera on the ped. Without a headset that says where it and they are, the arms are
    /// left to the animation.
    fn reach(&mut self, now_us: u64, body_yaw: f32, body_pitch: f32, pose: Option<Pose>) {
        self.hands_yaw = body_yaw;
        if !self.config.arms {
            return;
        }
        let Some(t) = self
            .target
            .filter(|t| viper_rt::engine::local_ped() == t.ped)
        else {
            return;
        };
        action::set_on_foot(t.on_foot);
        // Gamepad mode, or the view from behind the character (control.rs, `hands_off`): the arms
        // are the game's own, as in a vehicle, and no hand is looked at: no holster, nothing
        // taken, thrown or reloaded. The skeleton is still learnt (the head is hidden, lead.rs),
        // but not for the view from behind: the head is drawn there.
        if control::hands_off() {
            holster::clear();
            self.climb_hands = [None; 2];
            pose::set_goals(now_us, [None; 2], [None; 2]);
            guide::publish(self.link.last_seq, core::iter::empty());
            if self.config.camera_lead
                && self.config.head_hide != lead::HeadHide::Off
                && !self.third
            {
                // SAFETY: inside the hook (or the timer); `t.ped` is the local player's ped.
                if let Some(line) = unsafe { pose::prepare(t.ped) } {
                    self.arm_note = Some(line);
                }
            }
            return;
        }
        match arm_pause(
            t.on_foot,
            t.armed,
            self.follower.fallen(ARMS_FALL_STREAK) || lying_down(t.ped, t.on_foot, now_us),
            self.config.arms_in_vehicle,
            self.config.arms_on_fall,
        ) {
            ArmPause::Vehicle => {
                let hands = self.hands.read(now_us / 1000);
                self.left_at_wheel(now_us, t, hands, pose);
                holster::in_car(now_us, self.car_hand(now_us, t, hands));
                self.arm_paused[0] += 1;
                pose::set_goals(now_us, [None; 2], [None; 2]);
                // The arms stay the game's, but the skeleton is still learnt: the head is hidden
                // in a vehicle too (lead.rs), also when the mod starts with the player in one.
                if self.config.camera_lead && self.config.head_hide != lead::HeadHide::Off {
                    // SAFETY: inside the hook (or the timer); `t.ped` is the local player's ped.
                    if let Some(line) = unsafe { pose::prepare(t.ped) } {
                        self.arm_note = Some(line);
                    }
                }
                return;
            }
            ArmPause::Fallen => {
                holster::clear();
                self.arm_paused[1] += 1;
                pose::set_goals(now_us, [None; 2], [None; 2]);
                return;
            }
            ArmPause::Active => {}
        }
        // SAFETY: inside the hook (or the timer); `t.ped` is the local player's ped right now.
        if let Some(line) = unsafe { pose::prepare(t.ped) } {
            self.arm_note = Some(line);
        }
        // SAFETY: as above.
        unsafe { bodysize::see(t.ped, now_us) };
        let hands = self.hands.read(now_us / 1000);
        self.climb_hands = [0, 1].map(|k| {
            let h = hands.as_ref()?;
            Some((h.pos[k]?[1], h.buttons[k]?.grip))
        });
        self.left_at_wheel(now_us, t, hands, pose);
        if core::mem::take(&mut self.hands.just_opened) {
            self.arm_note.get_or_insert_with(|| {
                String::from("vr arms: shared hands block opened (host 0.3 or later)")
            });
        }
        let mut goals = [None; 2];
        let mut turns = [None; 2];
        let mut holster_goals: [Option<Vec3>; 2] = [None; 2];
        let mut marks: [Option<guide::Mark>; 5] = [None; 5];
        let mut in_scope: Option<guide::Mark> = None;
        let mut phone_marks: Option<[Option<guide::Mark>; 3]> = None;
        let mut gun_hand: Option<scope::Hand> = None;
        let mut left_grip: Option<Vec3> = None;
        let mut both: [Option<Vec3>; 2] = [None; 2];
        let mut wire_marks: Option<[guide::Mark; 4]> = None;
        let mut hand_marks: [Option<guide::Mark>; 2] = [None; 2];
        let mut gun_dot: Option<guide::Mark> = None;
        let mut touching: [touch::Free; 2] = [None; 2];
        if let (Some(h), Some(p), Some(eyes)) = (
            hands,
            pose.filter(|p| p.flags & FLAG_POSITION != 0),
            self.applied_off,
        ) {
            let cfg = self.config;
            // Where the picture is: the eye point, the headset's movement and the camera on the
            // eyes (eyes.rs), so the hands stay where the controllers are in the view.
            let eyes = eyes
                + self.lean_ped
                + self.eye_shift
                + self.wall_ped
                + self.attach_rest
                + self.seat_rest;
            let arm_scale = self.scales().1;
            // SAFETY: as above.
            let axes = unsafe { viper_rt::engine::basis(t.ped) };
            // 0.9.192: in a vehicle the headset moves the picture in the cabin (`car_tick`): leaning
            // to the window left the hand with the gun behind.
            let eyes = match self.veh_frame {
                Some(b) if !t.on_foot && cfg.head_position && self.verify.ok() => {
                    eyes + car::on_seat(b, axes, self.car_lean) + self.duck_off()
                }
                _ => eyes,
            };
            // (`key_by_hand`) The view is held before the door: the hands are where that picture has them.
            // (`wires_by_hand`: and while it still goes its own way into the seat.)
            let shown = cfg.head_position && self.verify.ok();
            let held = self.key_hand.on() || (self.wires_arms && shown);
            let eyes = match self.held_eye {
                Some((eye, at)) if held && now_us.saturating_sub(at) < HELD_EYE_US => eye,
                _ => eyes,
            };
            // And the view leans with the vehicle on a slope: the hands with it.
            let frame = self.veh_frame.filter(|_| !t.on_foot);
            let world = |v: [f32; 3]| match frame {
                Some(b) => car::in_frame(b, turn(-self.center_yaw, xr_to_game(v))),
                None => headset_to_world(v, body_yaw, body_pitch, self.center_yaw),
            };
            carhandle::set_host(self.game.takes_enter());
            for (k, goal) in goals.iter_mut().enumerate() {
                let Some(at) = h.pos[k] else { continue };
                let grip = world([at[0] - p.pos[0], at[1] - p.pos[1], at[2] - p.pos[2]]);
                both[k] = Some(grip * arm_scale);
                // Loose things (grab.rs): an empty hand with nothing else to do.
                let free = grab::live()
                    && (self.wheel == wheel::Phase::Off || grab::holds(k))
                    && t.on_foot
                    && !vrmenu::is_open()
                    && !(climb::on() && pedask::LADDER.yes(now_us))
                    && if k == 1 {
                        !t.armed && !phone::out(now_us)
                    } else {
                        twohand::holding(now_us) <= 0.0
                            && !twohand::magazine(now_us).0
                            && !twohand::belt_claims(now_us)
                    }
                    && (grab::holds(k) || !holster::inside(now_us, k));
                let squeeze = h.buttons[k].map(|b| b.grip).filter(|_| free);
                let opened = self.grab_arms[k].opened(now_us, squeeze.map(|g| (grip, g)));
                // (`touch_people`) An empty hand on foot with nothing else to do: what it does to people.
                if touch::on() {
                    let from_head = [at[0] - p.pos[0], at[1] - p.pos[1], at[2] - p.pos[2]];
                    let speed = world(self.touch.speed(now_us, k, from_head));
                    touching[k] = h.buttons[k]
                        .filter(|_| {
                            self.wheel == wheel::Phase::Off
                                && t.on_foot
                                && !t.armed
                                && !grab::holds(k)
                                && !vrmenu::is_open()
                                && !phone::out(now_us)
                                && !pedask::LADDER.yes(now_us)
                                && !pedask::SWIMMING.yes(now_us)
                                && !pedask::ROAMING.no(now_us)
                                && !pedask::ENTERING.yes(now_us)
                                && !self.key_hand.on()
                                && !self.wires.on()
                                && !self.safe.on()
                                && !minigame::goes_on(now_us)
                        })
                        .map(|b| (speed, b.trigger));
                }
                grab::grip(now_us, k, squeeze, opened);
                if k == 1 {
                    // Something to throw in the hand (throw.rs).
                    let thing =
                        throw::on() && !vrmenu::is_open() && throw::is_thrown(reload::weapon());
                    let hand = h.buttons[1].filter(|_| thing).map(|b| (grip, b.trigger));
                    if let Some(v) = self.arm.step(now_us, hand) {
                        throw::thrown(now_us, grip, v);
                    }
                    // giro3: where the gun hand is, seen from the head.
                    let flat = Vec3::new(grip.x, grip.y, 0.0);
                    let d = libm::sqrtf(flat.x * flat.x + flat.y * flat.y);
                    if d.is_finite() && d > 0.05 {
                        HAND_YAW[0].store(heading_of(flat).to_bits(), Ordering::Relaxed);
                        HAND_YAW[1].store(d.to_bits(), Ordering::Relaxed);
                        HAND_US.store(now_us, Ordering::Relaxed);
                    }
                }
                // How the hand is turned, if the controller says: its fingers and its thumb's side.
                let turn = h.rot[k]
                    .filter(|_| cfg.hand_turn)
                    .and_then(|q| grip_directions(q, k == 1, cfg.hand_tune))
                    .map(|(a, t)| (world(a), world(t)));
                if k == 1 {
                    gun_hand = turn.map(|(a, t)| (grip, a, t));
                } else {
                    left_grip = Some(grip);
                }
                // WAiNK open: the phone points where the controller does (phoneaim.rs), upright.
                // SAFETY: inside the hook; the local player's ped right now.
                let aimed = turn
                    .filter(|_| k == 1 && unsafe { phoneaim::aims(t.ped, t.on_foot, now_us) })
                    .filter(|_| !vrmenu::is_open())
                    .map(|(along, _)| phoneaim::steadied(now_us, along));
                if let Some(along) = aimed {
                    let [r, f, u] = axes;
                    // SAFETY: as above.
                    let at = unsafe { viper_rt::engine::position(t.ped) };
                    let eye = at + r * eyes.x + f * eyes.y + u * eyes.z;
                    phoneaim::point(now_us, eye + grip * arm_scale, along);
                    let rb = self.hands.pressed(1) & phoneready::BTN_RB != 0;
                    phoneready::button(rb, now_us);
                    // Its beam and where it ends, from the eyes, as the picture shows things.
                    phone_marks = phoneaim::shown(now_us, along).map(|s| {
                        let way = |d| world_to_headset(d, body_yaw, body_pitch, self.center_yaw);
                        let mark = |d: Vec3, radius: f32, kind: u32| {
                            let v = way(grip * arm_scale + d);
                            let at = [p.pos[0] + v[0], p.pos[1] + v[1], p.pos[2] + v[2]];
                            guide::Mark { at, radius, kind }
                        };
                        [
                            Some(mark(s.from, phoneaim::BEAM_RADIUS_M, guide::BEAM)),
                            Some(mark(
                                s.to,
                                s.radius,
                                match (s.on, s.ready) {
                                    (true, true) => guide::AIM_ON,
                                    (true, false) => guide::soon(),
                                    _ => guide::AIM,
                                },
                            )),
                            s.face.map(|f| guide::Mark {
                                at: way(f),
                                radius: s.radius,
                                kind: guide::FACE,
                            }),
                        ]
                    });
                }
                // 0.9.164: with the phone out, its screen looks at the eyes (phone.rs).
                let turn = if k == 1 {
                    phonehand::controller(grip, turn);
                    let screen = phone::out(now_us) && (t.on_foot || cfg.veh_phone_hand);
                    let by = |by| move |t| (by, t);
                    let to = if screen {
                        aimed
                            .and_then(phone::facing)
                            .map(by(phonehand::By::Aim))
                            .or_else(|| phone::facing(grip).map(by(phonehand::By::Screen)))
                    } else {
                        None
                    };
                    // (`phone_hand_calm`, phonehand.rs) From the one to the other by degrees.
                    to.or(turn.map(by(phonehand::By::Controller)))
                        .map(|(by, to)| self.phone_turn.step(by, to, now_us))
                } else {
                    turn
                };
                *goal = hand_goal(
                    eyes,
                    wrist_from_grip(grip, turn, k == 1, cfg.hand_back, cfg.hand_depth) * arm_scale,
                    axes,
                );
                self.arm_goals[k] += u32::from(goal.is_some());
                holster_goals[k] = *goal;
                let [r, f, u] = axes;
                turns[k] = goal.and(turn).map(|(a, t)| {
                    (
                        Vec3::new(a.dot(r), a.dot(f), a.dot(u)),
                        Vec3::new(t.dot(r), t.dot(f), t.dot(u)),
                    )
                });
            }
            // (`wires_by_hand`, wires.rs) The two wires under the wheel, and the hands that take them, all in the
            // character's axes. No sooner than the hands are drawn and the view is at rest.
            if !self.wires.on() {
                self.wires_hang = wires::Hang::NEW;
            }
            let there = self.wires.on()
                && guide::has_wires()
                && !vrmenu::is_open()
                && (self.wires_bare_us == 0
                    || now_us.saturating_sub(self.wires_bare_us) >= wires::BEFORE_US);
            let mid = if there {
                self.wires_place(t, axes, eyes, now_us)
            } else {
                None
            };
            if let Some(mid) = mid {
                let held = [0, 1].map(|k: usize| {
                    let at = both[k].filter(|_| goals[k].is_some())?;
                    Some(wires::Hand {
                        at: eyes + car::to_frame(axes, at),
                        thumb: turns[k].map_or(Vec3::new(0.0, 0.0, 1.0), |(_, thumb)| thumb),
                        grip: h.buttons[k].map(|b| b.grip),
                    })
                });
                self.wires_ends.step(mid, held, now_us);
                let close = self.wires.close();
                let centre = self.center_yaw;
                let mark = |(at, radius, kind): (Vec3, f32, u32)| {
                    let d = car::in_frame(axes, at - eyes);
                    let v = match frame {
                        Some(b) => world_to_headset(car::to_frame(b, d), 0.0, 0.0, centre),
                        None => world_to_headset(d, body_yaw, body_pitch, centre),
                    };
                    let at = [p.pos[0] + v[0], p.pos[1] + v[1], p.pos[2] + v[2]];
                    guide::Mark { at, radius, kind }
                };
                wire_marks = Some(self.wires_ends.marks(mid, close, now_us).map(mark));
                // (The hands are not drawn, whatever the reason: a ring where each is.)
                if self.wires_undrawn(now_us) && guide::has_hands() {
                    hand_marks = held.map(|h| h.map(|h| mark((h.at, wires::HAND_M, guide::HAND))));
                }
            }
            // Any gun in the hand, and its sights at the eye: for the host's `stereo_held`.
            let gun = pose::gun_line().filter(|_| t.on_foot && t.armed);
            let seen = gun.map(|line| {
                let [r, f, u] = axes;
                // SAFETY: as above.
                let at = unsafe { viper_rt::engine::position(t.ped) };
                let eye = at + r * eyes.x + f * eyes.y + u * eyes.z;
                [eye, self.look, line.start, line.dir]
            });
            let at_eye = self.sights.step(now_us, seen);
            viewport::set_gun(now_us, gun.is_some(), at_eye);
            // The eye at a rifle's scope (scope.rs): only with a host that can show it.
            let sighted = scope::on()
                && self.wheel == wheel::Phase::Off
                && t.on_foot
                && t.armed
                && !vrmenu::is_open()
                && !phone::out(now_us)
                && guide::has_scope()
                && arsenal::has_scope(reload::weapon());
            if let Some(line) = pose::gun_line().filter(|_| sighted) {
                let [r, f, u] = axes;
                // SAFETY: as above.
                let eye = unsafe { viper_rt::engine::position(t.ped) }
                    + r * eyes.x
                    + f * eyes.y
                    + u * eyes.z;
                self.scope_view = {
                    let (start, dir) = self.scope.line(now_us, eye, gun_hand, line.start, line.dir);
                    self.scope.step(now_us, eye, self.look, start, dir)
                };
                in_scope = self.scope_view.map(|v| {
                    let d = world_to_headset(
                        v.dir * scope::AT_M,
                        body_yaw,
                        body_pitch,
                        self.center_yaw,
                    );
                    guide::Mark {
                        at: [p.pos[0] + d[0], p.pos[1] + d[1], p.pos[2] + d[2]],
                        radius: scope::RADIUS_M,
                        kind: scope::kind(scope::zoom()),
                    }
                });
            }
            // The dot where the gun's shot lands, in the world (aimdot.rs): on foot; in a vehicle it
            // stays in the game's interface. (In a scope its own middle is the aim.)
            if t.on_foot && gun_hand.is_some() && guide::has_dot() && pose::mode() != pose::SIM {
                aimdot::placed_here(now_us);
                let wanted =
                    in_scope.is_none() && DOT_ON.load(Ordering::Relaxed) && pose::hand_aim();
                let line = pose::gun_line().filter(|_| wanted);
                if let (Some(l), Some((grip, along, thumb))) = (line, gun_hand) {
                    let [r, f, u] = axes;
                    // SAFETY: as above.
                    let eye = unsafe { viper_rt::engine::position(t.ped) }
                        + r * eyes.x
                        + f * eyes.y
                        + u * eyes.z;
                    let hand = aimdot::Hand {
                        at: eye + grip * arm_scale,
                        turn: (along, thumb),
                        // Held by both hands the gun lies from one to the other.
                        other: left_grip
                            .filter(|_| twohand::holding(now_us) > 0.5)
                            .map(|g| eye + g * arm_scale),
                    };
                    let (start, dir) = self.gun_lead.step(now_us, hand, l.time_us, l.start, l.dir);
                    gun_dot = aimdot::ahead(now_us).map(|far| {
                        let d = start + dir * far - eye;
                        guide::Mark {
                            at: aimdot::seen_at(p.pos, d, body_yaw, body_pitch, self.center_yaw),
                            radius: aimdot::radius(dot_side()),
                            kind: aimdot::kind(DOT_ALPHA.load(Ordering::Relaxed)),
                        }
                    });
                }
            }
            // The rings of light (guide.rs): from the eyes, as the picture shows things.
            if guide::on() && !vrmenu::is_open() && in_scope.is_none() {
                let place = |d: Vec3, radius: f32, kind: u32| {
                    let v = world_to_headset(d, body_yaw, body_pitch, self.center_yaw);
                    let at = [p.pos[0] + v[0], p.pos[1] + v[1], p.pos[2] + v[2]];
                    guide::Mark { at, radius, kind }
                };
                let [r, f, u] = axes;
                let in_world = |v: Vec3| r * v.x + f * v.y + u * v.z;
                // Told among the skeleton's bones: where they are drawn (bodysize.rs).
                let drawn = bodysize::factor();
                // SAFETY: as above.
                let camera = unsafe { viper_rt::engine::position(t.ped) } + in_world(eyes);
                // (In the world, so that each can go by degrees where it was: guide.rs `Fade`.)
                let mut rings: [Option<(Vec3, f32, u32)>; 5] = [None; 5];
                if t.on_foot && reload::is_on() && t.armed && magazine::wanted(now_us) {
                    rings[2] = twohand::reload_goal(now_us).map(|(at, gun, there)| {
                        (
                            camera + in_world(at * drawn - eyes),
                            if gun { 0.032 } else { 0.045 },
                            u32::from(there),
                        )
                    });
                }
                // The slide or the pump that waits for the hand, unless rounds are on their way.
                if let Some((at, there)) = twohand::act_goal(now_us).filter(|_| {
                    t.on_foot && t.armed && !magazine::empty() && !twohand::magazine(now_us).0
                }) {
                    let at = camera + in_world(at * drawn - eyes);
                    rings[2] = Some((at, 0.032, u32::from(there)));
                }
                for (k, ring) in rings[..2].iter_mut().enumerate() {
                    *ring = guide::near(k, now_us).map(|(at, there)| {
                        // (Wider from further off: a car's handle.)
                        let radius = if there { 0.022 } else { 0.04 };
                        (at, radius, u32::from(there))
                    });
                }
                // (`key_by_hand`) Where on the stick's circle on the door the phone pushes.
                rings[4] = self.key_hand.dot().map(|at| (at, 0.022, 1));
                // (`offers_mark`) The thing that the game offers to do something with. Not while one is at it: a
                // key, a lock, the wires, a safe.
                let at_it = self.key_hand.on()
                    || self.wires.on()
                    || self.safe.on()
                    || minigame::goes_on(now_us);
                rings[3] = offers::mark(now_us)
                    .filter(|_| !at_it)
                    .map(|(at, r)| (at, r, 0));
                let fades = guide::has_fade();
                for ((mark, ring), fade) in marks.iter_mut().zip(rings).zip(&mut self.ring_fades) {
                    let ring = if fades { fade.step(ring, now_us) } else { ring };
                    *mark = ring.map(|(at, radius, kind)| place(at - camera, radius, kind));
                }
            }
        }
        guide::publish(
            self.link.last_seq,
            in_scope
                .into_iter()
                .chain(wire_marks.into_iter().flatten())
                .chain(hand_marks.into_iter().flatten())
                .chain(phone_marks.into_iter().flatten().flatten())
                .chain(gun_dot)
                .chain(marks.into_iter().flatten()),
        );
        // The fingers as the controllers' trigger, grip and buttons say (fingers.rs); the
        // support hand of the two-hand hold round the barrel.
        fingers::set_support(0, now_us, twohand::holding(now_us));
        fingers::set_input(
            now_us,
            hands.map_or([None; 2], |h| {
                let mut k = 0;
                h.buttons.map(|b| {
                    // Round something picked up the forefinger closes too.
                    let all = grab::holds(k);
                    k += 1;
                    b.map(|b| {
                        (
                            if all {
                                b.trigger.max(b.grip)
                            } else {
                                b.trigger
                            },
                            b.grip,
                            b.bits,
                        )
                    })
                })
            }),
            t.armed,
        );
        if let Some(eyes) = self.applied_off {
            // Held before a wall (wall.rs) the picture moves, and the hands with it; the body's own
            // places are as far from the eyes as before.
            let body_eyes = eyes + self.wall_ped;
            // On a ladder the grips hold on to it: no gun comes out of a holster.
            let climbing = climb::on() && pedask::LADDER.yes(now_us);
            let grips = [0, 1].map(|k| {
                holster_goals[k]
                    .and(self.hands.grip(k))
                    .map(|g| if climbing { 0.0 } else { g })
            });
            if t.on_foot {
                holster::observe(now_us, holster_goals, body_eyes, grips);
            } else {
                holster::in_car(now_us, self.car_hand(now_us, t, hands));
            }
        }
        // (0.9.160) In a vehicle the game holds the gun in the left hand (the window's): only that
        // arm follows its controller; the right hand stays at the wheel.
        if !t.on_foot && !self.config.arms_in_vehicle {
            (goals[1], turns[1]) = (None, None);
        }
        // (`arms_in_vehicle`) In a vehicle a hand is the game's, on the wheel, until a short
        // press of its grip lets it go to its controller (`left_at_wheel`, car.rs `HandTap`);
        // the arm goes over and comes back by degrees (pose.rs). The hand with the gun aims as
        // ever.
        if !t.on_foot && self.config.arms_in_vehicle {
            let free = [0, 1].map(|k: usize| self.car_taps[k].free());
            let phone = phone::out(now_us);
            let follows = [
                free[0] || t.armed,
                phone::arm_follows(phone, self.config.veh_phone_hand, free[1]),
            ];
            for k in 0..2 {
                // (`wires_by_hand`: both have their wire.)
                if !follows[k] && !self.wires_arms {
                    (goals[k], turns[k]) = (None, None);
                }
            }
            if phone != self.car_phone_told {
                self.car_phone_told = phone;
                self.car_say(String::from(if !phone {
                    "veh_phone_hand: the phone is away: the right hand is what its grip had made of it before"
                } else if follows[1] {
                    "veh_phone_hand: the phone is out in a vehicle: the right hand follows its controller, the screen to the eyes, and its grip does nothing"
                } else {
                    "veh_phone_hand: off: the phone is out in a vehicle: the right arm is the game's, and its grip does nothing"
                }));
            }
            if free != self.car_free_told && self.wheel_notes < WHEEL_NOTES {
                self.wheel_notes += 1;
                let word = |on: bool| {
                    if on {
                        "free (its grip was pressed)"
                    } else {
                        "on the wheel"
                    }
                };
                self.car_say(alloc::format!(
                    "arms_in_vehicle: the left hand is {}, the right {}",
                    word(free[0]),
                    word(free[1])
                ));
            }
            self.car_free_told = free;
            self.hold_wheel(now_us, t, free.map(|f| f || self.wires_arms));
        }
        // (`touch_people`, touch.rs) A hand stops at somebody's body: only where it is drawn.
        if touch::on() && t.on_foot {
            // SAFETY: inside the hook; `t.ped` is the local player's ped right now.
            let ([r, f, u], at) = unsafe {
                (
                    viper_rt::engine::basis(t.ped),
                    viper_rt::engine::position(t.ped),
                )
            };
            let out = |v: Vec3| r * v.x + f * v.y + u * v.z;
            let wrists =
                [0, 1].map(|k| goals[k].map(|g| (at + out(g), turns[k].map(|(a, _)| out(a)))));
            // SAFETY: as above.
            let moved = unsafe { self.touch.step(now_us, wrists, touching) };
            for (goal, m) in goals.iter_mut().zip(moved) {
                *goal = goal.map(|g| g + Vec3::new(m.dot(r), m.dot(f), m.dot(u)));
            }
        }
        pose::set_gun_hand(usize::from(t.on_foot));
        self.phone_turn.given(goals[1].is_some());
        pose::set_goals(now_us, goals, turns);
    }

    /// The ped the camera rides on (from the timer). A new one, or a camera attached anew with the
    /// fixed offset, is attached again on the next call.
    fn set_target(&mut self, t: Option<Target>) {
        if self.target != t {
            if self.target.map(|o| o.ped) != t.map(|n| n.ped) {
                self.cam_off = None;
                self.last_head = None;
                self.upright = standing::Standing::NEW;
            }
            self.target = t;
            self.applied_off = None;
        }
    }

    /// Moves the camera to the head (eased), when the head can be read; else to the fixed offset.
    fn follow_head(&mut self, cam: Camera, now_us: u64) {
        self.seat_rest = Vec3::new(0.0, 0.0, 0.0);
        let Some(t) = self.target else { return };
        let cfg = self.config;
        // Placed in the world every call (on foot), or attached anew at a new offset.
        let place = t.on_foot && cfg.head_move == HeadMove::Coord;
        // In a vehicle the camera stays attached (a ped placed in the world every call lags a fast
        // vehicle), attached anew only when the head has moved well away, and at most once every
        // VEHICLE_REATTACH_US: the seat's posture (leaning over a bike's bars) holds still, and
        // each new attachment smears one picture.
        let rare = !place && cfg.head_move != HeadMove::Attach;
        if viper_rt::engine::local_ped() != t.ped {
            // (Nothing of the last call's is left on the picture.)
            self.car_follow_eye = None;
            return;
        }
        if self.third {
            self.eye_forget();
            if self.cam_on_veh.take().is_some() {
                self.applied_off = None;
            }
            self.third_camera(cam, t, now_us);
            return;
        }
        self.car_camera(t);
        if !(cfg.follow_head || place) {
            return;
        }
        self.follower.with_root = cfg.head_root;
        let (read, news) = if cfg.follow_head {
            // SAFETY: inside the hook; `t.ped` is the local player's ped right now (checked above).
            unsafe { self.follower.read(t.ped) }
        } else {
            (head::Read::Failed(String::from("off")), None)
        };
        let f = &self.follower;
        let source = || f.bones.as_ref().map_or(String::new(), |b| b.source.clone());
        let last = || head_line(f);
        match news {
            Some(true) => {
                self.note = Some(alloc::format!(
                    "vr head: found ({}); the camera rides on the head now | {}",
                    source(),
                    last()
                ))
            }
            Some(false) => {
                self.note = Some(alloc::format!(
                    "vr head: no longer reads as a body standing up: back to the fixed offset | {}",
                    last()
                ))
            }
            None => {}
        }
        let head = match read {
            head::Read::Head(h) => {
                self.last_head = Some(h);
                Some(h)
            }
            // A short run of bad reads keeps the last good head.
            head::Read::Doubtful => {
                if !self.follower.trusted
                    && (self.note_at_us == 0
                        || now_us.saturating_sub(self.note_at_us) > HEAD_NOTE_US)
                {
                    self.note_at_us = now_us;
                    self.note = Some(alloc::format!(
                        "vr head: read, not trusted yet ({}) | {}",
                        source(),
                        last()
                    ));
                }
                if self.follower.trusted {
                    self.last_head
                } else {
                    None
                }
            }
            head::Read::Failed(why) => {
                if cfg.follow_head && self.follower.failure.as_ref() != Some(&why) {
                    self.note = Some(alloc::format!(
                        "vr head: {why}: the camera keeps the fixed offset"
                    ));
                    self.follower.failure = Some(why);
                }
                None
            }
        };
        // The eyes go ahead of the head where the player looks, not where the body faces: running
        // to a side, or looking back with the stick, the head stays behind the camera.
        let ahead = match self.view_yaw {
            // SAFETY: `t.ped` is the live local player ped (checked above).
            Some(v) => eye_direction(v, unsafe { viper_rt::engine::heading(t.ped) }),
            None => Vec3::new(0.0, 1.0, 0.0),
        };
        // (`veh_eye_wheel`) A getting in begins, or the camera is about to be attached anew: what the
        // steering wheel says of the eyes' height goes into the eye point itself.
        let (ins, ridden) = (self.car.ins(), ride::model(self.ride_veh));
        let anew = self.applied_off.is_none();
        self.seat_begins(ins, ridden);
        // (The place the view goes to in it: `entry_tick`.)
        let seat = self
            .seats
            .of(ridden)
            .or(self.sat_in.of(seat_key(self.ride_veh)))
            .unwrap_or(car::SEAT_USUAL);
        self.eye_wheel
            .begin(ins, ridden, anew, Some(seat), &cfg.eye_wheel_set());
        if t.on_foot {
            eyewheel::rest();
        }
        let (eye_forward, eye_up) = self.eye_offset(t.on_foot);
        // In a vehicle too (car.rs): a fixed seat eye point. Getting in or out, the picture
        // follows the head bone on the viewport while the eye point holds.
        let lead_on = cfg.camera_lead && (t.on_foot || cfg.veh_cockpit);
        // Seated, the picture is at the eye point itself (`seat_way`). Not on a bike: the eye point
        // goes after the head all the time there.
        let carries = lead_on
            && rare
            && !t.on_foot
            && self.ride != ride::Ride::Bike
            && cfg.head_position
            && self.verify.ok();
        let following = lead_on && cfg.veh_follow && self.car.following(now_us);
        self.hold_seat(t, head, following, lead_on, now_us);
        // (`veh_calm_entry`) Getting in, the view goes to the seat by itself (car.rs `Entry`).
        let entering = self.entry_tick(t, head, following, lead_on, now_us);
        // (car.rs `SeatSign`) The character's own sign of sitting upright, and of bending to
        // the wires: its head against the seat's place. Read though it is not drawn.
        {
            let veh = self.ride_veh;
            let inside = self.car.is_inside() && viper_rt::engine::plausible(veh);
            let sat = inside.then(|| self.sat_in.of(seat_key(veh))).flatten();
            let learnt = inside.then(|| self.seats.of(ride::model(veh))).flatten();
            self.engine_in = inside.then(|| self.engine_in.unwrap_or_else(car::engine_on));
            self.seat_sign.quick = sat.is_some() || self.engine_in == Some(true);
            let learnt = learnt.or(sat);
            self.seat_sign_now = self.seat_sign.step(
                now_us,
                head.filter(|_| inside),
                learnt,
                self.ride == ride::Ride::Other,
                car::engine_on(),
            );
            self.seat_sign_us = now_us;
            // The view ended its way in at the usual place of a seat (it drove off before the head had
            // come to rest): to the seat's own as soon as that is known, and not seconds later by the
            // rules for a head that has moved (run 52: 7 cm down, some 6 s after it).
            // (Nor while the character is bent to wires in the player's hands: wires.rs `Hold` goes there after it.)
            if self.entry_owed
                && self.entry.is_none()
                && !self.wires_view.on()
                && !self.seat_hold.draws()
            {
                let here = inside && self.entry_done_for == self.car.ins();
                let rested = self.seat_sign.rested(self.entry_climb_us);
                self.entry_owed = here && rested.is_none();
                if let (true, Some(p), Some(a)) = (here, rested, self.eye.anchor) {
                    if (p - a).length() > car::ENTRY_NEAR_M {
                        self.eye.ease_to(p);
                        self.car_say(alloc::format!(
                            "seated: the head has come to rest in this seat at ({:.3}, {:.3}, {:.3}), {:.1} cm from the usual place of one: the eye point goes there",
                            p.x,
                            p.y,
                            p.z,
                            (p - a).length() * 100.0
                        ));
                    }
                }
            }
        }
        // The head is not followed (the way it was) for a getting in the view goes or went
        // through by itself, nor is the eye point taken from the head at the end of it.
        let following = following
            && !entering
            && !(self.car.is_inside()
                && self.entry_done_for == self.car.ins()
                && !self.car.seat_pending())
            // (`veh_exit_unseen`) Nor after a getting out the view went through by itself.
            && !(!self.car.is_inside()
                && self.exit_done_for == self.car.outs
                && !self.car.seat_pending())
            // (`veh_out_dark`) Nor in the dark: out, the view waits at the standing place.
            && !self.dark.on();
        // (doorway.rs) The view has its own place now: the camera stays attached where it is.
        let passing = self.glide.on();
        let done = self.car_following && !following && !entering;
        if done {
            // Done: the eye point is taken anew where the head is, and the camera put there now.
            self.eye.forget();
            self.applied_off = None;
        }
        self.car_following = following;
        self.car_follow_eye = None;
        self.ducking = false;
        // (selfdrive.rs) The eyes are at their place in the car, whatever the character does.
        let fixed = (!entering && !following)
            .then(|| self.held_seat(t))
            .flatten();
        // (standing.rs) Out of a vehicle: the eye point is the standing character's from here on, not
        // that of the head on its way up.
        if t.on_foot && !following && !entering && self.upright_for != self.car.outs {
            self.upright_for = self.car.outs;
            self.upright.begin(now_us);
            self.eye.forget();
            self.applied_off = None;
        }
        // Back from the game's menu in the same seat: the eye point it had.
        if let Some((veh, eye)) = self.seat_eye.take() {
            if lead_on
                && !t.on_foot
                && !following
                && veh == self.ride_veh
                && self.eye.anchor.is_none()
            {
                self.eye = eye;
            }
        }
        // (`wires_by_hand`) Hotwired with the player's own hands, the eyes stay where they are in the seat.
        let held = if self.wires_seat && lead_on && !t.on_foot {
            let veh = self.ride_veh;
            // SAFETY: inside the hook; the vehicle the game gave as the player's on this call (`cockpit_frame`).
            let speed = (self.wires_view.on() && viper_rt::engine::plausible(veh))
                .then(|| unsafe { viper_rt::engine::velocity(veh) })
                .flatten()
                .map_or(0.0, |v| v.length());
            let sat = wires::Sat {
                veh,
                may: true,
                wires: self.wires.on(),
                // (Without doors only the game's own sign counts, as in `wires_now`.)
                bent: t.drives
                    && self.engine_in == Some(false)
                    && !car::engine_on()
                    && !self.seat_sign_now.0
                    && self.duck_held_us == 0
                    && now_us >= self.duck_until_us
                    && head
                        .zip(self.eye.anchor)
                        .is_some_and(|(h, a)| a.z - h.z > wires::BENT_M),
                engine: car::engine_on(),
                drives: speed > car::ENTRY_DRIVES_MPS,
                enters: entering || following || passing,
                upright: self.seat_sign_now.0,
                rested: self.seat_sign.rested(self.entry_climb_us),
                known: self.seats.of(ride::model(veh)).is_some(),
                anchor: self.eye.anchor,
            };
            let was = self.wires_view.on();
            let held = self.wires_view.step(&sat, now_us);
            if was && !self.wires_view.on() && held.is_some() {
                // (It went over to the seat's own place: nothing is owed.)
                self.entry_owed = false;
            }
            held.filter(|_| !entering && !following && !passing)
        } else {
            self.wires_view = wires::Hold::NEW;
            None
        };
        let lead_goal = if lead_on {
            let edt = if self.follow_us == 0 {
                0.0
            } else {
                (now_us.saturating_sub(self.follow_us) as f32 / 1_000_000.0).min(MAX_DT)
            };
            let before = self.eye.relevels;
            // The eye point from the game's own head, not the one body.rs moved.
            let head = head.map(|h| body::game_head(now_us).unwrap_or(h));
            // The camera on the eyes (eyes.rs) follows this head bone, on foot.
            self.eye_head = head.filter(|h| t.on_foot && h.is_finite());
            // (stance.rs) How the game has the character now: not a body this mod bends, nor one
            // on its way into a vehicle or out of it.
            if let Some(h) = head.filter(|_| {
                t.on_foot
                    && !following
                    && !entering
                    && !passing
                    && (!body::posed_away() || body::head_kept(now_us))
            }) {
                self.stance.head(h.z, now_us);
                // (`crouch_free`) It goes down or up for the button: the eye point with it, now.
                if self.stance.take_began() && cfg.crouch_free {
                    self.eye.chase_asked(now_us);
                }
            }
            if following || entering {
                if let Some(h) = head {
                    // (Entering: only for whether the head is still; the view is `entry`'s.)
                    let mut s = self.car.follow_head(h, edt, now_us);
                    if self.dark.lit() {
                        // (`veh_out_dark`) The light is back at the leap: over the character's place as it stands, and
                        // not with its head, which swings through the leap and the landing.
                        // SAFETY: inside the hook; the live local player ped.
                        let b = unsafe { viper_rt::engine::basis(t.ped) };
                        let up = Vec3::new(b[0].z, b[1].z, b[2].z) * LEAP_HEAD_M;
                        if up.is_finite() {
                            s = up;
                        }
                    }
                    if !entering {
                        self.car_follow_eye = Some(lead::eye_point(s, eye_forward, eye_up));
                    }
                }
            }
            if entering {
                self.car_follow_eye = self.entry_eye;
            }
            let stances = body::stance_changes();
            if stances != self.stances {
                self.stances = stances;
                if t.on_foot && !following {
                    self.eye.chase(now_us);
                }
            }
            // Ducking in the seat: the eye point waits and the picture goes with the head. (On a
            // motorbike the eye point goes after the head as it is, below.) Nor bent to the wires, also while
            // the view still comes to rest in the seat (run 65: 48 cm down and ahead).
            let ducks = !t.on_foot
                && !following
                && !entering
                && held.is_none()
                && fixed.is_none()
                && !self.wires_view.on()
                && cfg.veh_follow
                && self.ride != ride::Ride::Bike;
            self.ducking = false;
            // (But not while it still gets in, leaning over to somebody: the view stays in the seat.)
            let leans = ducks && self.leans.shown() && self.entry_arms.asks();
            if let Some(a) = self.eye.anchor.filter(|_| ducks && !leans) {
                let own = lead::eye_point(a, eye_forward, eye_up);
                let rest = a + self
                    .applied_off
                    .filter(|_| !carries)
                    .map_or(Vec3::new(0.0, 0.0, 0.0), |o| o - own);
                let p = if cfg.veh_calm_view {
                    let asked = self.duck_held_us != 0 || now_us < self.duck_until_us;
                    self.duck.calm(head, a, rest, asked, edt, now_us)
                } else {
                    self.duck.step(head, a, rest, edt, now_us)
                };
                if let Some(p) = p {
                    self.car_follow_eye = Some(lead::eye_point(p, eye_forward, eye_up));
                    self.ducking = true;
                }
            } else {
                self.duck.forget();
            }
            if fixed.is_some() {
                self.car_follow_eye = fixed;
            }
            self.thrown_say(
                head.filter(|_| ducks && !leans && cfg.veh_calm_view),
                now_us,
            );
            let anchor = if held.is_some() {
                // (Nor is the engine's start a movement of its own then.)
                let _ = car::take_engine_start(now_us);
                self.eye.anchor = held;
                self.eye.smooth = head.filter(|h| h.is_finite()).or(held);
                held
            } else if (following || entering || passing || leans || fixed.is_some())
                && self.eye.anchor.is_some()
            {
                self.eye.anchor
            } else {
                // (escala2) Not from a body this mod bends or lowers: the head bone follows the
                // player's own lean then, which the camera already gets (it took it twice).
                // (0.9.174) The kept stance's head does not: a crouch of the game's is followed
                // also with the headset a little low.
                let told = !body::posed_away() || body::head_kept(now_us);
                let head = head.filter(|_| told);
                if t.on_foot {
                    let look = standing::Look {
                        head,
                        pelvis: self
                            .follower
                            .last
                            .map(|(_, p)| p)
                            .filter(|_| !body::posed_away()),
                        free: pedask::SWIMMING.yes(now_us) || ride::chute(now_us),
                        asked: self.eye.asked(),
                        chases: self.eye.chasing(),
                    };
                    let head = self.upright.head(look, now_us);
                    if let Some((us, stands)) = self.upright.take() {
                        let p = self.upright.place();
                        self.lead_note = Some(alloc::format!(
                            "vr lead: out of the vehicle: the eye point went to the standing place ({:.2}, {:.2}, {:.2}); the character {} after {:.1} s",
                            p.x,
                            p.y,
                            p.z,
                            if stands {
                                "stood still"
                            } else {
                                "did not stand still, and the eyes go by its head again"
                            },
                            us as f32 / 1e6
                        ));
                    }
                    self.eye.follow(head, edt, now_us)
                } else if ducks
                    && (self.duck.holds() || (self.bumps.is_tipped() && self.eye.anchor.is_some()))
                {
                    // (A character that hangs in a vehicle on its side sits in no new place either.)
                    self.eye.anchor
                } else {
                    // The engine has just started (the timer's word): the character sits up.
                    if car::take_engine_start(now_us) && !self.third && self.eye.anchor.is_some() {
                        self.eye.reseat(now_us);
                        self.car_say(String::from(
                            "seated: the engine started: the eye point goes with the head for a moment, smoothly",
                        ));
                    }
                    // Later in the ride the seat learnt for this model is put right by degrees
                    // (for the next time of getting in): every two seconds, from a smoothed head
                    // that is where it was two seconds before, with the engine running.
                    if now_us.saturating_sub(self.seat_sample_us) >= 2_000_000 {
                        self.seat_sample_us = now_us;
                        let now_at = self
                            .eye
                            .smooth
                            .filter(|s| car::engine_on() && car::seat_sane(*s));
                        if let (Some(a), Some(b)) = (self.seat_sample, now_at) {
                            if (a - b).length() < 0.03 && self.ride != ride::Ride::Bike {
                                let model = ride::model(self.ride_veh);
                                if let Some(line) = self.seat_look(t, b, now_us) {
                                    self.car_say(line);
                                }
                                if cfg.veh_seat_steady {
                                    let middle = self.rests.look(b);
                                    self.seats.steady(model, b, middle);
                                } else {
                                    self.seats.improve(model, b);
                                }
                            }
                        }
                        self.seat_sample = now_at;
                    }
                    // Seated: a stance that changed is gone to in a moment, not jumped to.
                    self.eye.seated(head, edt, now_us)
                }
            };
            // (0.9.177) Hanging from the parachute too: the body swings well away from where
            // it stands, and the view was left outside it.
            // On a bicycle or a motorbike as well: standing on the pedals, a hop or a wheelie
            // took the body into the view.
            let riding = !t.on_foot && self.ride == ride::Ride::Bike;
            let loose = t.on_foot && (pedask::SWIMMING.yes(now_us) || ride::chute(now_us));
            let anchor = if !following && !entering && (loose || riding) {
                self.eye.swim(head, edt);
                self.eye.anchor
            } else {
                anchor
            };
            // Nor on the way into a vehicle or out of it, where the head bends as low: the arms
            // (pose.rs), the host's B and its log would take that for a crouch.
            let stands =
                t.on_foot && !following && !entering && !passing && !self.to_vehicle(now_us);
            let crouched = self.crouch.step(anchor.map(|a| a.z), stands, now_us);
            pose::set_crouched(crouched);
            ride::set_ducked(crouched && !pedask::SWIMMING.yes(now_us), now_us);
            // Once each time the character goes down or comes up on foot: what went before, for
            // the log (a crouch nobody asked for was reported).
            // (The head bone itself: the eye point that `crouched` is read from glides after it.)
            if let Some(z) = head.map(|h| h.z).filter(|z| z.is_finite() && t.on_foot) {
                if z >= CROUCH_BONE_UP_M {
                    self.crouch_high_us = now_us.max(1);
                } else if z <= CROUCH_BONE_DOWN_M {
                    self.crouch_low_us = now_us.max(1);
                }
            }
            if crouched != self.crouch_was && t.on_foot {
                let ago = |at: u64| (at != 0).then(|| now_us.saturating_sub(at) / 1000);
                let line = crouch_line(
                    crouched,
                    anchor.map_or(f32::NAN, |a| a.z),
                    [self.crouch_b_us, self.crouch_stick_us].map(ago),
                    self.crouch_up,
                    body::posed_away(),
                    ago(if crouched {
                        self.crouch_high_us
                    } else {
                        self.crouch_low_us
                    }),
                    ago(self.crouch_menu_us),
                );
                self.lead_note = Some(match self.lead_note.take() {
                    Some(before) => alloc::format!("{before} || {line}"),
                    None => line,
                });
            }
            self.crouch_was = crouched && t.on_foot;
            if self.eye.relevels != before {
                self.jump.flags |= jumps::F_STANCE;
                self.lead_note = Some(if t.on_foot {
                    alloc::format!(
                        "vr lead: the stance changed: the eye point goes to the head bone's new height {:.2} (change {})",
                        anchor.map_or(0.0, |a| a.z),
                        self.eye.relevels
                    )
                } else {
                    alloc::format!(
                        "vr lead: seated, the stance changed: the eye point goes over from height {:.2} to the head bone's {:.2}, smoothly (change {})",
                        anchor.map_or(0.0, |a| a.z),
                        self.eye.smooth.map_or(0.0, |s| s.z),
                        self.eye.relevels
                    )
                });
            }
            // (`veh_trunk_back`) The character sits as it drives: since when (the hook's next
            // call leans its trunk back once that is long enough). A driver's engine must run:
            // the character sits up from the wires or the key when it starts.
            let sits = !t.on_foot
                && !following
                && !entering
                && !self.ducking
                && fixed.is_none()
                && (car::engine_on() || !t.drives);
            if !sits {
                self.seat_settled_us = 0;
            } else if self.seat_settled_us == 0 {
                self.seat_settled_us = now_us.max(1);
            }
            self.seat_told_us = now_us;
            // (`veh_entry_hide`) Getting in, the view is on its way to the seat while the
            // character still sits down or bends to the wires, and it would be seen from behind
            // or from inside: its trunk is not drawn until its head is at the view's eye again.
            // Seated with the engine off as well (a hotwire longer than the getting in).
            // (`veh_entry_unseen`: the whole character is not drawn for that; drawn again, all of it
            // is. Run 44: its trunk put away after that left stretched clothes and no body.)
            let in_way = cfg.veh_entry_hide
                && !cfg.veh_entry_unseen
                && (entering || !t.on_foot)
                && !following
                && !self.third
                && !self.ducking
                && self.ride != ride::Ride::Bike;
            let eye_from = if entering {
                let (f, u) = self.eye_offset(false);
                self.entry_eye.map(|e| e - Vec3::new(0.0, f, u))
            } else {
                anchor
            };
            let hides = self.entry_hides.step(
                head.zip(eye_from).filter(|_| in_way).map(|(h, a)| h - a),
                entering,
                car::engine_on(),
                now_us,
            );
            car::set_entry_hide(hides, now_us);
            if done && !t.on_foot {
                let v = |p: Option<Vec3>| {
                    p.map_or(String::from("-"), |p| {
                        alloc::format!("({:.3}, {:.3}, {:.3})", p.x, p.y, p.z)
                    })
                };
                let line = alloc::format!(
                    "seated: the eye point is taken from the head at {} (the head now {}), {} ms after getting in",
                    v(anchor),
                    v(head),
                    now_us.saturating_sub(self.car.changed_us) / 1000
                );
                self.car_say(line);
            }
            Some(anchor.map_or(t.base, |a| lead::eye_point(a, eye_forward, eye_up)))
        } else {
            self.eye.forget();
            self.duck.forget();
            self.eye_head = None;
            None
        };
        let goal = match head {
            _ if lead_goal.is_some() => lead_goal.unwrap_or(t.base),
            Some(h) => {
                let g = h + ahead * eye_forward + Vec3::new(0.0, 0.0, eye_up);
                Vec3::new(
                    g.x.clamp(-0.5, 0.5),
                    g.y.clamp(-0.5, 0.9),
                    g.z.clamp(-0.2, 1.2),
                )
            }
            None => t.base,
        };
        let dt = if self.follow_us == 0 {
            0.0
        } else {
            (now_us.saturating_sub(self.follow_us) as f32 / 1_000_000.0).min(MAX_DT)
        };
        self.follow_us = now_us;
        let ease = if cfg.head_smooth <= 0.0 {
            1.0
        } else {
            1.0 - libm::expf(-dt / cfg.head_smooth)
        };
        let off = match self.cam_off {
            Some(c) if !rare => c + (goal - c) * ease,
            _ => goal,
        };
        self.cam_off = Some(off);
        if !off.is_finite() {
            return;
        }
        let mut off = off;
        let mut moving = false;
        if t.on_foot {
            // SAFETY: `t.ped` is the live local player ped (checked above).
            let (at, [r, f, u], vel) = unsafe {
                (
                    viper_rt::engine::position(t.ped),
                    viper_rt::engine::basis(t.ped),
                    viper_rt::engine::velocity(t.ped),
                )
            };
            let frame = {
                // SAFETY: GET_FRAME_TIME takes no arguments and returns an f32.
                let s = unsafe { raw::call(&cmd::GET_FRAME_TIME, &Args::new(), 1) }.f32();
                if s.is_finite() {
                    s.clamp(0.0, 0.1)
                } else {
                    0.0
                }
            };
            let vel = vel
                .filter(|v| v.is_finite() && v.length() < 50.0)
                .unwrap_or(Vec3::new(0.0, 0.0, 0.0));
            let speed = vel.length();
            // Attached (not placed): a bit further ahead while running, where the head leans (also with
            // camera_lead: the running head leans past the fixed eye point). Not with the camera on
            // the eyes: the head bone it follows already goes ahead.
            // Nor while the game walks for the player's own steps in the room (follow.rs): the view is
            // the headset's then, and this push went on after they had stopped.
            let ahead = !place
                && speed > MOVING_SPEED
                && !(lead_on && cfg.eye_follow)
                && !self.follow_room.walking(now_us);
            // (alc1) Not while body.rs holds the head at the kept head (the body follows the
            // headset): the head does not lean past the eye point then, and the push only took
            // the camera, and the hands with it, away from the shoulders. By degrees.
            let want = if ahead && !body::holds_head(now_us) {
                cfg.run_forward
            } else {
                0.0
            };
            let push = run_push(want, frame);
            pose::reach_bucket(push > 0.02);
            self.jump.run = push;
            off.y += push;
            moving = speed > SMOOTH_STILL_MPS;
            if !pedask::SWIMMING.yes(now_us) && !ride::chute(now_us) {
                off = lead::above_ground(off, Vec3::new(r.z, f.z, u.z));
            }
            let eyes = at + r * off.x + f * off.y + u * off.z;
            let mut lead_frames = self.lead.unwrap_or(cfg.lead_frames);
            if speed > MOVING_SPEED && (cfg.diag || cfg.auto_lead) {
                // Where the game drew the camera last, against where the eyes are now and where
                // this mod last put it (placed: the world point; attached: the offset on the ped now).
                // SAFETY: GET_FINAL_RENDERED_CAM_COORD takes no arguments and returns a Vec3.
                let drawn =
                    unsafe { raw::call(&cmd::GET_FINAL_RENDERED_CAM_COORD, &Args::new(), 2) }
                        .vec3();
                let dir = vel * (1.0 / speed);
                let along = |v: Vec3| v.x * dir.x + v.y * dir.y + v.z * dir.z;
                let ahead = along(drawn - eyes);
                if drawn.is_finite() && ahead.abs() < 3.0 {
                    self.mv.note(speed, frame, ahead);
                    if place && cfg.auto_lead && !self.lead_fixed && frame > 0.0 {
                        lead_frames = next_lead(lead_frames, ahead, speed * frame);
                    }
                    let put = if place {
                        self.last_world
                    } else {
                        self.applied_off.map(|o| at + r * o.x + f * o.y + u * o.z)
                    };
                    if let Some(w) = put {
                        let d = along(drawn - w);
                        if d.abs() < 3.0 {
                            self.mv.dn += 1;
                            self.mv.dset += d;
                        }
                    }
                }
                if let Some((pa, pt)) = self.prev_at {
                    let dt = now_us.saturating_sub(pt) as f32 / 1_000_000.0;
                    if (0.005..0.2).contains(&dt) {
                        let r = along(at - pa) / (speed * dt);
                        if r.is_finite() && r.abs() < 5.0 {
                            self.mv.vn += 1;
                            self.mv.vchk += r;
                        }
                    }
                }
            }
            self.prev_at = Some((at, now_us));
            if place {
                self.lead = Some(lead_frames);
                let lead = vel * (frame * lead_frames);
                let world = eyes + lead;
                if !world.is_finite() {
                    return;
                }
                self.last_world = Some(world);
                let mut a = Args::new();
                a.i32(cam.id()).vec3(world).bool(false);
                // SAFETY: SET_CAM_COORD is `(i32 cam, Vec3, bool)`; inside the hook with VR live.
                unsafe { raw::call(&cmd::SET_CAM_COORD, &a, 0) };
                self.applied_off = Some(off);
                self.note_offset(off);
                return;
            }
        }
        if let Some(eye) = fixed.filter(|_| !t.on_foot) {
            self.eye_forget();
            if self.attach_to_car(cam, t, eye, now_us) {
                return;
            }
        }
        // (`attach_smooth`) The picture goes to the eye point at every call, and the camera is
        // attached anew under it: where the viewport can be moved, and nothing else has the
        // picture's place (the head followed after getting out).
        let smooth = cfg.attach_smooth
            && t.on_foot
            && rare
            && cfg.head_position
            && self.verify.ok()
            && self.car_follow_eye.is_none();
        if !smooth {
            self.eye_forget();
        } else {
            let eye = eye_slide(self.eye_at, off, dt, self.eye.asked());
            self.eye_at = Some(eye);
            let since = now_us.saturating_sub(self.attach_us);
            if smooth_reattach(self.applied_off, off, since, moving) {
                self.jump.flags |= jumps::F_REATTACHED;
                self.attach_us = now_us;
                let mut a = Args::new();
                a.i32(cam.id()).handle(t.handle).vec3(off).bool(true);
                // SAFETY: as below.
                unsafe { raw::call(&cmd::ATTACH_CAM_TO_ENTITY, &a, 0) };
                self.applied_off = Some(off);
                self.note_offset(off);
            }
            self.attach_rest = self
                .applied_off
                .map_or(Vec3::new(0.0, 0.0, 0.0), |a| eye - a);
            return;
        }
        let since = now_us.saturating_sub(self.attach_us);
        let anew = if carries {
            // (The head followed, or a duck, has the picture's place by itself: `follow_world`.)
            let (way, anew) = seat_way(self.applied_off, off, since, self.car_follow_eye.is_none());
            self.seat_rest = way;
            anew
        } else {
            should_reattach(self.applied_off, off, since, t.on_foot, rare)
        };
        if !anew {
            return;
        }
        self.jump.flags |= jumps::F_REATTACHED;
        self.attach_us = now_us;
        let mut a = Args::new();
        a.i32(cam.id()).handle(t.handle).vec3(off).bool(true);
        // SAFETY: ATTACH_CAM_TO_ENTITY is `(i32 cam, Handle entity, Vec3 offset, bool relative)`;
        // called inside the hook with VR live (the camera was just turned, so it exists).
        unsafe { raw::call(&cmd::ATTACH_CAM_TO_ENTITY, &a, 0) };
        self.applied_off = Some(off);
        self.note_offset(off);
    }

    /// The player's body for this session: measured with the key, or from the settings.
    fn body(&self) -> Option<lead::Calib> {
        self.calib.or_else(|| {
            let c = self.config;
            (c.player_height > 1.0 && c.arm_length > 0.3).then(|| lead::Calib {
                height: c.player_height,
                eyes: c.player_height * 0.936,
                arm: c.arm_length,
                stand: self.stand_ref.unwrap_or([0.0; 3]),
            })
        })
    }

    /// How the player's movements are scaled to the character's body: (head, arms).
    fn scales(&self) -> (f32, f32) {
        let eyes_z = self.applied_off.map_or(0.0, |o| o.z);
        let (c_eyes, c_arm) = lead::character(eyes_z);
        lead::scales(self.body().as_ref(), c_eyes, c_arm)
    }

    /// A line for the log about the vehicle, after any not yet written.
    fn car_say(&mut self, line: String) {
        self.car_note = Some(match self.car_note.take() {
            Some(before) => alloc::format!("{before} || {line}"),
            None => line,
        });
    }

    /// One hook call: in a vehicle or not (getting in and out, car.rs), and the view's frame if
    /// the player sits in one (`veh_cockpit`).
    fn cockpit_frame(&mut self, now_us: u64) -> Option<[Vec3; 3]> {
        let t = self.target?;
        if viper_rt::engine::local_ped() != t.ped {
            return None;
        }
        // SAFETY: inside the hook; `t.ped` is the live local player ped (checked above).
        let (veh, pending) = unsafe {
            (
                viper_rt::engine::ped_vehicle(t.ped),
                car::pending_seat(t.ped),
            )
        };
        // Read once per vehicle.
        if veh.unwrap_or(0) != self.ride_veh {
            // (`veh_exit_out`) Out of it at this call: which it was.
            self.left_veh = viper_rt::engine::Pool::Vehicles
                .slot_of(self.ride_veh)
                .filter(|_| veh.is_none() && self.ride_veh != 0)
                .map(|slot| (self.ride_veh, slot, self.ride, now_us));
            self.ride_veh = veh.unwrap_or(0);
            pose::forget_own_hands();
            // (`arms_in_vehicle`) Every ride starts with both hands on the wheel.
            self.car_taps = [car::HandTap::NEW; 2];
            self.ride = ride::of(self.ride_veh);
            let line = alloc::format!("rides {:?}", self.ride);
            self.car_say(line);
        }
        ride::set_flying(self.ride == ride::Ride::Flying, now_us);
        if let Some(line) = self.car.step(veh.is_some(), pending, now_us) {
            self.car_say(line);
        }
        if !self.config.veh_cockpit {
            return None;
        }
        // SAFETY: a live vehicle the game just gave as the player's.
        let b = unsafe { viper_rt::engine::basis(veh?) };
        // From behind the vehicle (third.rs) the view turns with it and stays level.
        let tilt = if self.third {
            0.0
        } else {
            self.config.veh_tilt
        };
        // (`veh_calm_view`) On its roof too: the view is level then, and stays in the seat.
        let whole = self.ride == ride::Ride::Flying || self.rides_calm();
        let frame = car::cockpit(b, tilt, whole);
        self.ride_frame(frame, b[2].z, now_us)
    }

    /// (`veh_calm_view`) Seated in first person with the calm ride on (bumps.rs `calm`). Once on it goes on
    /// while the character gets out, or the view would tilt with a vehicle on its side then.
    fn rides_calm(&self) -> bool {
        self.config.veh_calm_view
            && bumps::level(self.config.veh_ride).is_some()
            && !self.third
            && self.ride == ride::Ride::Other
            && self.entry.is_none()
            && (!self.car_following || self.bumps.rides_calm())
    }

    /// (`veh_ride`, bumps.rs) The cockpit frame with the fast part of the vehicle's pitch and
    /// roll taken out, before the headset's rotation is put on it (which is not touched: it is
    /// no input here). Its heading stays. Not from behind the vehicle, on a bike (the view
    /// rides on the rider's head there) or in an aircraft (its frame is whole, loops and all),
    /// nor while the view is on its way to the seat. With the setting off: the frame as given.
    /// `up`: how far up the vehicle's own up points (`veh_calm_view`).
    fn ride_frame(&mut self, frame: Option<[Vec3; 3]>, up: f32, now_us: u64) -> Option<[Vec3; 3]> {
        if let Some(b) = frame.filter(|_| self.rides_calm()) {
            let r = rotation_of(b);
            let was = [r.pitch, r.roll, r.yaw];
            let now = self.bumps.calm(self.config.veh_ride, was, up, now_us);
            if now.map(f32::to_bits) == was.map(f32::to_bits) {
                return frame;
            }
            let [pitch, roll, yaw] = now;
            return Some(car::basis_of(Rotation { pitch, roll, yaw }));
        }
        let seated = !self.third
            && self.ride == ride::Ride::Other
            && self.entry.is_none()
            && !self.car_following;
        let Some(b) = frame.filter(|_| seated) else {
            self.bumps.forget();
            return frame;
        };
        let (pitch, roll) = car::tilt_of(b);
        let (p, r) = self.bumps.tilt(self.config.veh_ride, pitch, roll, now_us);
        if p.to_bits() == pitch.to_bits() && r.to_bits() == roll.to_bits() {
            return frame;
        }
        Some(car::with_tilt(b, p, r))
    }

    /// The frame the picture is drawn from in a vehicle: `veh_frame`, turned to what is behind
    /// while the player looks back.
    fn seen_frame(&self) -> Option<[Vec3; 3]> {
        self.veh_frame.map(|b| {
            if self.back {
                car::turn_in_frame(b, core::f32::consts::PI)
            } else {
                b
            }
        })
    }

    /// Whether a pull of the right stick is a look back now: with the headset, and nothing else
    /// that the stick is for.
    fn may_look_back(&self, now_us: u64, headset: bool, seated: bool) -> bool {
        let Some(t) = self.target else {
            return false;
        };
        lookback::on()
            && headset
            && (self.door_us == 0 || now_us.saturating_sub(self.door_us) >= lookback::DOOR_US)
            && !self.car.seat_pending()
            && !self.config.larpvr_view
            && self.wheel == wheel::Phase::Off
            // (The host's word comes before the wheel is seen to open; the markers' too.)
            && !self.hands.wheel()
            && !self.hands.map()
            && !vrmenu::is_open()
            && !phone::out(now_us)
            // The left grip closing may be the weapon wheel's, whose stick this is; in a vehicle, with
            // it closed on the gun, the right stick drives (host, padmap.rs).
            // (On foot, closed on a long gun, it is neither.)
            && (self.hands.grip(0).is_none_or(|g| g < lookback::LEFT_OPEN)
                || t.on_foot && twohand::holding(now_us) > 0.0)
            && if seated {
                !t.on_foot
            } else {
                t.on_foot
                    && self.chute_heading.is_none()
                    && self.scope_view.is_none()
                    && !pedask::ROAMING.no(now_us)
                    && !pedask::LADDER.yes(now_us)
            }
    }

    /// (`veh_calm_entry`) One call of getting in (car.rs `Entry`): whether the view is on its
    /// way to the seat. It is then at `entry_eye` (the ped's axes), which the viewport gets as
    /// the followed head was (`follow_world`); the camera stays attached where it was. Over, the
    /// eye point is where the view came to rest (no eye point is taken from the head for this
    /// getting in), and the seat's own rules go on from there. Not on a motorbike or a bicycle:
    /// the eye point goes after the head all the time there.
    fn entry_tick(
        &mut self,
        t: Target,
        head: Option<Vec3>,
        following: bool,
        lead_on: bool,
        now_us: u64,
    ) -> bool {
        let cfg = self.config;
        let veh = self.ride_veh;
        let may = cfg.veh_calm_entry
            && lead_on
            && cfg.veh_follow
            && !self.third
            && self.ride != ride::Ride::Bike
            && self.car.is_inside()
            && viper_rt::engine::plausible(veh)
            && viper_rt::engine::plausible(t.ped)
            // One left without its steps (another vehicle, calls that stopped for a while) is
            // not gone on with.
            && self.entry.is_none_or(|e| e.goes_on(veh, now_us));
        if !may {
            if self.entry.take().is_some() {
                // Cut short (out again, the view from behind): the eye point is taken anew.
                self.eye.forget();
                self.applied_off = None;
                // (Out again: standing.rs gives the eye point its place as the character is out.)
                self.car_say(String::from(if self.car.is_inside() {
                    "seated: getting in was cut short: the eye point is taken from the head"
                } else {
                    "seated: getting in was cut short, the character is out again"
                }));
            }
            self.entry_eye = None;
            return false;
        }
        // SAFETY: inside the hook; the local player's ped (checked by the caller) and the
        // vehicle the game gave as its own on this call (`cockpit_frame`), both plausible.
        let (pp, pb, vp, vb) = unsafe {
            (
                viper_rt::engine::position(t.ped),
                viper_rt::engine::basis(t.ped),
                viper_rt::engine::position(veh),
                viper_rt::engine::basis(veh),
            )
        };
        let into = |at: Vec3, b: [Vec3; 3], w: Vec3| {
            let d = w - at;
            Vec3::new(d.dot(b[0]), d.dot(b[1]), d.dot(b[2]))
        };
        // A place in the ped's axes, in the vehicle's, and back.
        let to_veh = |q: Vec3| into(vp, vb, pp + car::in_frame(pb, q));
        let to_ped = |p: Vec3| into(pp, pb, vp + car::in_frame(vb, p));
        let (eye_forward, eye_up) = self.eye_offset(false);
        let model = ride::model(veh);
        let ridden = self.seats.of(model);
        // (`veh_eye_wheel`) What of the wheel's correction is on the picture's place only: the view's way
        // goes there, and all the rest here is counted without it, as the eye point is.
        let loose = self.eye_wheel.loose();
        let loose = into(Vec3::new(0.0, 0.0, 0.0), vb, car::in_frame(pb, loose));
        // (doorway.rs) Already on its way from the door: it goes on from there, by its own rules.
        let carried = (self.glide.kind() == doorway::Kind::In).then(|| {
            let (p, vel) = self.glide.eye(&doorway::Axes {
                id: veh,
                at: vp,
                b: vb,
            });
            (p - loose, vel)
        });
        // (`veh_entry_path`) The game has the character in the vehicle while it still climbs in, its own
        // place beside the seat (run 50: 71 cm, for some 2 s): the view goes to where it will sit.
        let root = into(vp, vb, pp);
        // (Cut to from behind, the view is at the seat from its first picture on.)
        let cut = self.cut_us != 0 && self.cut_us >= self.car.changed_us;
        let climbs = (carried.is_some() || cut)
            && self.entry_arms.asks()
            && pedask::ENTERING.yes(now_us)
            && now_us.saturating_sub(self.car.changed_us) < car::CLIMB_US;
        if self.entry.is_none() {
            // Once for each time of getting in, while the head would be followed.
            if !following || self.car.ins() == self.entry_for {
                self.entry_eye = None;
                return false;
            }
            self.entry_for = self.car.ins();
            self.entry_climb_us = now_us;
            self.entry_rest = None;
            self.entry_sat_before = self.sat_in.of(seat_key(veh)).is_some();
            self.entry_owed = false;
            // (`car_follow_eye` is still the last call's here: the head followed for a seat
            // pending while on foot has the picture there already.)
            let from = car::entry_from(
                self.car_follow_eye.filter(|_| self.car_following),
                self.applied_off,
                head.map(|h| lead::eye_point(h, eye_forward, eye_up)),
                t.base,
            );
            // (`veh_entry_path`) With the character not drawn the way is the view's own.
            let own = cfg.veh_entry_path && cfg.veh_entry_unseen;
            let seat = ridden
                .or(self.sat_in.of(seat_key(veh)))
                .unwrap_or(car::SEAT_USUAL);
            let seat = lead::eye_point(seat, eye_forward, eye_up);
            let from = match (cut, climbs) {
                (true, true) => car::seat_ahead(root, self.seat_roots.of(model)) + seat,
                (true, false) => to_veh(seat),
                _ => to_veh(from),
            };
            self.entry = Some(
                car::Entry::begin(
                    carried.map_or(from, |c| c.0),
                    ridden.is_some() || self.entry_sat_before,
                    now_us,
                    veh,
                )
                .with_own(own),
            );
            self.entry_us = now_us;
            self.entry_root = root;
        }
        let dt = (now_us.saturating_sub(self.entry_us) as f32 / 1_000_000.0).min(MAX_DT);
        self.entry_us = now_us;
        if climbs {
            self.entry_climb_us = now_us;
        }
        // (A model not known: the seat is where the head comes to rest, from then on, and not only when
        // the engine runs.)
        let rested = self.seat_sign.rested(self.entry_climb_us);
        self.entry_rest = self.entry_rest.or(rested);
        let sat_before = self
            .sat_in
            .of(seat_key(veh))
            .filter(|_| self.entry_sat_before);
        let usual = ridden
            .or(sat_before)
            .or(self.entry_rest)
            .unwrap_or(car::SEAT_USUAL);
        // (selfdrive.rs) Not where the character's own place would have it: one place in the car.
        let fixed = self.seat_hold.goal();
        let head = head.filter(|_| fixed.is_none());
        let rested = rested.filter(|_| fixed.is_none());
        let Some(e) = self.entry.as_mut() else {
            return false;
        };
        if fixed.is_some() {
            e.hold();
        }
        e.carried = carried;
        e.climbs = climbs;
        // (tool.rs: "key cloned cars do NOT need hotwiring".)
        let keyed = self.keyed_veh != 0 && self.keyed_veh == seat_key(veh);
        e.keyed = keyed;
        e.holds = self.wires_seat;
        let seat_eye = lead::eye_point(usual, eye_forward, eye_up);
        let at = e.step(
            now_us,
            dt,
            if let Some(p) = fixed {
                p
            } else if climbs {
                car::seat_ahead(root, self.seat_roots.of(model)) + seat_eye
            } else {
                to_veh(seat_eye)
            },
            head.map(|h| to_veh(lead::eye_point(h, eye_forward, eye_up))),
            car::engine_on(),
            self.car.head_still(now_us),
        );
        // The character sits with the engine running, or the car drives: nothing more is waited for.
        // SAFETY: as above.
        let speed = unsafe { viper_rt::engine::velocity(veh) }.map_or(0.0, |v| v.length());
        // (With its key the character sits at once, and the engine may stay off until the player drives:
        // run 53 waited 8.3 s for it.)
        // (Nor is it over with the view still beside the car: what is left goes straight to the seat.)
        let beside = carried
            .zip(self.opening.filter(|o| o.0 == seat_key(veh)))
            .is_some_and(|((q, _), (_, o, _))| o.outside(q));
        let sits = !beside
            && (car::engine_on() || keyed)
            && self.seat_sign_now.0
            && now_us.saturating_sub(self.seat_sign_us) < TRUNK_TOLD_US
            && !self.entry_arms.asks()
            && !self.car.seat_pending();
        if sits || speed > car::ENTRY_DRIVES_MPS {
            // (Not the head of this one call: it may turn the key.)
            let rests = rested.filter(|_| sits);
            e.finish(
                now_us,
                rests.map(|h| to_veh(lead::eye_point(h, eye_forward, eye_up))),
            );
        }
        let (over, at_head, moves, most, path) =
            (e.over(now_us), e.at_head(), e.moves, e.most_step, e.path);
        let (may_learn, dips, at_once) = (e.may_learn(), e.dips, e.was_finished());
        self.entry_goal = e.goal() + loose;
        self.entry_anchor = Some(to_ped(e.goal()) - Vec3::new(0.0, eye_forward, eye_up));
        let eye = to_ped(if over { e.rest() } else { at });
        // The engine's start is this movement's: not a second one after it.
        let _ = car::take_engine_start(now_us);
        if !eye.is_finite() || eye.length() > 3.0 {
            self.entry = None;
            self.entry_eye = None;
            self.eye.forget();
            self.applied_off = None;
            self.car_say(String::from(
                "seated: getting in: the view's place did not read as one: the eye point is taken from the head",
            ));
            return false;
        }
        if fixed.is_some() {
            self.seat_hold.put(to_veh(eye));
        }
        if !over {
            self.entry_eye = Some(eye);
            return true;
        }
        // Over: the eye point is where the view rests, and the camera is attached there now.
        let anchor = eye - Vec3::new(0.0, eye_forward, eye_up);
        let mut point = lead::EyePoint::NEW;
        point.anchor = Some(anchor);
        point.smooth = head;
        point.relevels = self.eye.relevels;
        self.eye = point;
        self.applied_off = None;
        self.entry = None;
        self.entry_eye = None;
        self.entry_done_for = self.car.ins();
        self.entry_owed = ridden.is_none() && !self.entry_sat_before && self.entry_rest.is_none();
        // Learnt only from a head that sits upright (the engine had run long enough, not down
        // at the wires) at a height a seat can have.
        let learns = may_learn && fixed.is_none() && car::seat_sane(anchor);
        let learns = if learns && cfg.veh_seat_steady {
            self.seats.sat(model, anchor)
        } else {
            if learns {
                self.seats.learn(model, anchor);
            }
            learns
        };
        self.seat_sample = None;
        self.rests = car::Rests::NEW;
        if sits && fixed.is_none() && root.is_finite() {
            self.seat_roots.learn(model, root);
        }
        let came = (self.entry_root - root) * 100.0;
        self.car_say(alloc::format!(
            "seated: the view went to the seat in {} movement{}{}: {:.0} cm in all, {:.1} cm at most in one call, settled {} ms after getting in{}; the eye point is at ({:.3}, {:.3}, {:.3}), {}; as the game had it in the vehicle the character was ({:.0}, {:.0}, {:.0}) cm from where it sits; in the car's axes the seat's eyes are at ({:.2}, {:.2}, {:.2})",
            moves,
            if moves == 1 { "" } else { "s" },
            if dips > 0 {
                " (down to the wires with the character and up again)"
            } else {
                ""
            },
            path * 100.0,
            most * 100.0,
            now_us.saturating_sub(self.car.changed_us) / 1000,
            if at_once {
                alloc::format!(
                    " ({}, {speed:.1} m/s)",
                    if sits { "the character sits" } else { "it drives" }
                )
            } else {
                String::new()
            },
            anchor.x,
            anchor.y,
            anchor.z,
            alloc::format!(
                "{}{}{}",
                match (ridden.is_some(), self.entry_sat_before, self.entry_rest) {
                    (true, _, _) => "the seat known from an earlier ride in this model",
                    (_, true, _) => "the seat known from an earlier ride in this very vehicle",
                    (_, _, Some(_)) =>
                        "a model not ridden yet: where the head came to rest in it just now",
                    _ => "a model not ridden yet, the head not seen at rest: the usual place of a seat",
                },
                if learns { ", learnt for this model" } else { "" },
                if at_head {
                    " (the head is there)"
                } else {
                    " (the head is not there at this moment)"
                }
            ),
            came.x,
            came.y,
            came.z,
            self.entry_goal.x,
            self.entry_goal.y,
            self.entry_goal.z
        ));
        false
    }

    /// The character's place and axes, and the vehicle's, on this call in one.
    fn seat_axes(&self, t: Target) -> Option<(Vec3, [Vec3; 3], Vec3, [Vec3; 3])> {
        use viper_rt::engine;
        let veh = self.ride_veh;
        if t.on_foot
            || !self.car.is_inside()
            || !engine::plausible(veh)
            || !engine::plausible(t.ped)
        {
            return None;
        }
        // SAFETY: inside the hook; the local player's ped (checked by the callers) and the vehicle the game gave
        // as its own on this call (`cockpit_frame`), both plausible.
        let all = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::position(veh),
                engine::basis(veh),
            )
        };
        (all.0.is_finite() && all.2.is_finite()).then_some(all)
    }

    /// (selfdrive.rs) The camera is attached to the vehicle: where that is from the character now, as all the
    /// rest counts it. No longer in that vehicle, or the camera is another: attached anew as ever.
    fn car_camera(&mut self, t: Target) {
        let Some((veh, at)) = self.cam_on_veh else {
            return;
        };
        let off = self
            .seat_axes(t)
            .filter(|_| veh == self.ride_veh && self.applied_off.is_some())
            .map(|(pp, pb, vp, vb)| car::to_frame(pb, vp + car::in_frame(vb, at) - pp))
            .filter(|o| o.is_finite() && o.length() < 3.0);
        if off.is_none() {
            self.cam_on_veh = None;
        }
        self.applied_off = off;
    }

    /// (selfdrive.rs) Where the eyes are held in the car (the character's axes).
    fn held_seat(&self, t: Target) -> Option<Vec3> {
        let at = self.seat_hold.at()?;
        let (pp, pb, vp, vb) = self.seat_axes(t)?;
        Some(car::to_frame(pb, vp + car::in_frame(vb, at) - pp))
            .filter(|e| e.is_finite() && e.length() < 3.0)
    }

    /// (selfdrive.rs) The camera on the vehicle, its eyes at `eye` (the character's axes). The character's own place
    /// goes up and down in the car, and a camera attached to it is drawn there before this mod is asked again.
    /// False: it could not be.
    fn attach_to_car(&mut self, cam: Camera, t: Target, eye: Vec3, now_us: u64) -> bool {
        // (The rest of the way is on the picture's place; if that cannot be moved, it is attached nearer.)
        let moves = self.config.head_position && self.verify.ok();
        let (near, every) = if moves {
            (REATTACH_URGENT_M, REATTACH_URGENT_US)
        } else {
            (VEHICLE_REATTACH_M, VEHICLE_REATTACH_US)
        };
        let fits = self
            .applied_off
            .filter(|_| self.cam_on_veh.is_some())
            .is_some_and(|a| {
                (eye - a).length() < near || now_us.saturating_sub(self.attach_us) < every
            });
        if fits {
            return true;
        }
        let (Some(_), Some(at)) = (self.seat_axes(t), self.seat_hold.at()) else {
            return false;
        };
        let veh = self.ride_veh;
        self.jump.flags |= jumps::F_REATTACHED;
        self.attach_us = now_us;
        let mut a = Args::new();
        // SAFETY: ATTACH_CAM_TO_ENTITY is `(i32 cam, Handle entity, Vec3 offset, bool relative)`; called inside the
        // hook with VR live, and `veh` is the live vehicle the character is in (`seat_axes`).
        unsafe {
            a.i32(cam.id());
            a.push_slots(&viper_rt::engine::script_handle(veh));
            a.vec3(at).bool(true);
            raw::call(&cmd::ATTACH_CAM_TO_ENTITY, &a, 0);
        }
        self.cam_on_veh = Some((veh, at));
        self.applied_off = Some(eye);
        self.note_offset(eye);
        true
    }

    /// (`veh_calm_view`, selfdrive.rs) One call in a vehicle: whether the character sits in it as a driver does, or
    /// the eyes are to be at one place fixed in the car. `following`: the head is followed on a way in or out.
    fn hold_seat(
        &mut self,
        t: Target,
        head: Option<Vec3>,
        following: bool,
        lead_on: bool,
        now_us: u64,
    ) {
        use selfdrive::News;
        use viper_rt::engine;
        let cfg = self.config;
        let Some((pp, pb, vp, vb)) = self.seat_axes(t) else {
            if self.seat_hold.draws() || self.eye_wheel.quiet {
                self.seat_hold = selfdrive::Hold::NEW;
                self.eye_wheel.quiet = false;
            }
            return;
        };
        let veh = self.ride_veh;
        let to_veh = |q: Vec3| car::to_frame(vb, pp + car::in_frame(pb, q) - vp);
        let enters = self.entry.is_some();
        // (After a getting in that the view went through by itself the head is not followed any more.)
        let follows = following && !enters && self.entry_done_for != self.car.ins();
        let pelvis = self
            .follower
            .last
            .map(|(_, p)| p)
            .filter(|p| head.is_some() && p.is_finite());
        let (forward, up) = self.eye_offset(false);
        let eye = if enters {
            Some(self.entry_goal)
        } else {
            self.eye
                .anchor
                .map(|a| to_veh(lead::eye_point(a, forward, up) + self.eye_wheel.rest_of_it()))
        };
        // (Asked only as it may be needed: it looks the model up.)
        let low = pelvis.is_some_and(|p| p.z < selfdrive::LOW_M) && !self.seat_hold.draws();
        let known = low
            .then(|| {
                let (f, u) = cfg.eye_offset_for(false);
                let root = self.seat_roots.of(ride::model(veh))?;
                Some(root + lead::eye_point(self.seat_known(veh)?, f, u))
            })
            .flatten();
        let asks = self.duck_held_us != 0 || now_us < self.duck_until_us;
        let seen = selfdrive::Seen {
            now_us,
            ride: (veh, self.car.ins()),
            may: cfg.veh_calm_view
                && lead_on
                && !follows
                && self.ride == ride::Ride::Other
                // (Getting out by the view's own way, that begins where the eyes are.)
                && (!self.car.seat_pending() || self.leave.going()),
            begins: !asks && !self.wires_view.on() && !self.wires_arms && !self.leave.going(),
            enters,
            task: pedask::ENTERING.yes(now_us),
            engine: car::engine_on(),
            ran: self.engine_in == Some(true),
            inside_us: now_us.saturating_sub(self.car.changed_us),
            drives: t.drives,
            root: car::to_frame(vb, pp - vp),
            pelvis,
            head: head.filter(|h| h.is_finite()),
            sits_at: pelvis.map(to_veh),
            eye,
            known,
            gas: control_now(viper::controls::VEH_ACCELERATE),
            steer: control_now(viper::controls::MOVE_LR),
            // SAFETY: the live vehicle of this call (`seat_axes`).
            heading: unsafe { engine::heading(veh) },
            // SAFETY: as above.
            speed: unsafe { engine::velocity(veh) }.map_or(f32::NAN, |v| v.length()),
        };
        match self.seat_hold.step(&seen, seat_key(veh)) {
            News::None => {}
            News::Began => {
                self.eye_wheel.halt();
                self.seat_sample = None;
                self.rests = car::Rests::NEW;
                let line = self.seat_hold.began(&seen);
                self.car_say(line);
            }
            News::Sits(seat) => {
                if let Some(seat) = seat {
                    let mut point = lead::EyePoint::NEW;
                    point.anchor = Some(seat);
                    point.smooth = Some(seat);
                    point.relevels = self.eye.relevels;
                    self.eye = point;
                }
                self.entry_owed = false;
                let line = alloc::format!(
                    "seated: the character sits as a driver does again: the eyes go {}, {}",
                    if seat.is_some() {
                        "slowly to where its head is"
                    } else {
                        "by the seat's own rules again, from where they are"
                    },
                    self.seat_hold.told(now_us)
                );
                self.car_say(line);
            }
            News::Over => {
                self.eye_wheel.quiet = false;
                if self.cam_on_veh.take().is_some() {
                    self.applied_off = None;
                }
            }
        }
    }

    /// Where the eyes are from the head bone (m, ahead and up): the settings' place, and in a vehicle
    /// what the steering wheel adds to it (`veh_eye_wheel`, the part the camera is attached with).
    fn eye_offset(&self, on_foot: bool) -> (f32, f32) {
        let (forward, up) = self.config.eye_offset_for(on_foot);
        if on_foot {
            (forward, up)
        } else {
            let [ahead, higher] = self.eye_wheel.attached();
            (forward + ahead, up + higher)
        }
    }

    /// Ducking in the seat: how far that has the picture from where the camera is attached (the
    /// ped's axes, m).
    fn duck_off(&self) -> Vec3 {
        match (self.car_follow_eye, self.applied_off) {
            (Some(e), Some(a))
                if (self.ducking || self.cam_on_veh.is_some())
                    && self.config.head_position
                    && self.verify.ok() =>
            {
                e - a
            }
            _ => Vec3::new(0.0, 0.0, 0.0),
        }
    }

    /// Getting in or out: from where the camera is attached to the eye point that follows the
    /// head bone (world axes; nothing when not following).
    fn follow_world(&self, t: Target) -> Vec3 {
        let zero = Vec3::new(0.0, 0.0, 0.0);
        let (Some(e), Some(a)) = (self.car_follow_eye, self.applied_off) else {
            return zero;
        };
        // SAFETY: `t.ped` is the live local player ped (checked by the callers).
        let w = car::in_frame(unsafe { viper_rt::engine::basis(t.ped) }, e - a);
        if w.is_finite() && w.length() < 3.0 {
            w
        } else {
            zero
        }
    }

    /// Seated: the headset's place in the cabin, and the head followed getting in or out, on
    /// the picture (car.rs).
    fn car_tick(&mut self, now_us: u64, placed: Option<Pose>, t: Target, body_yaw: f32) {
        let cfg = self.config;
        let mut lean = None;
        let mut world = self.follow_world(t);
        // (eyeoff.rs) The picture's place as each of its parts is added (world axes).
        let mut parts = [world; 7];
        if self.seat_rest.length() > 0.0 && viper_rt::engine::plausible(t.ped) {
            // (`seat_way`; the hands have it from `seat_rest` too.)
            // SAFETY: `t.ped` is the live local player ped (checked by the callers).
            world =
                world + car::in_frame(unsafe { viper_rt::engine::basis(t.ped) }, self.seat_rest);
        }
        parts[1] = world;
        if !self.car.settled(now_us) {
            self.seat_ref = None;
        } else if self.seat_ref.is_none() {
            self.seat_ref = placed.map(|p| p.pos);
            self.seat_ref_us = now_us.max(1);
            self.seat_ref_first = placed.map_or([0.0; 3], |p| p.pos);
            self.seat_zero = seat::Zero::new(now_us);
            self.eye_wheel.sat_anew();
        } else if let (true, Some(zero), Some(p)) =
            (cfg.veh_seat_steady, self.seat_ref.as_mut(), placed)
        {
            // (A look to a side, back, or the menu, takes the head from where it sits.)
            let looks = head_basis(p.orient).is_some_and(|b| {
                let f = turn(-self.center_yaw, b[1]);
                f.y > 0.0 && (f.x / f.y).abs() < seat::AHEAD_RAD
            });
            let sits = looks && !self.back && !vrmenu::on_screen() && !self.ducking;
            if let Some(by) = self.seat_zero.step(now_us, zero, p.pos, sits) {
                let d = turn(-self.center_yaw, xr_to_game([by[0], 0.0, by[1]])) * 100.0;
                self.car_say(alloc::format!(
                    "seated: the player sits still {:.1} cm ahead and {:.1} cm to the right of the headset's zero in this seat: it goes there slowly (veh_seat_steady; its height stays)",
                    d.y,
                    d.x
                ));
            }
        }
        self.seat_zero_say(now_us, placed);
        // For the host (the radar on the dash): the seat and the vehicle's front, as the headset
        // has them.
        let front = turn(self.center_yaw, Vec3::new(0.0, 1.0, 0.0));
        seat::publish(self.seat_ref.map(|r| (r, [front.x, -front.y])));
        self.car_lean = Vec3::new(0.0, 0.0, 0.0);
        if let (true, Some(p), Some(r0), Some(b)) =
            (cfg.veh_lean, placed, self.seat_ref, self.veh_frame)
        {
            // Seated, one to one: the character's eye height says nothing about a seat.
            let raw = [p.pos[0] - r0[0], p.pos[1] - r0[1], p.pos[2] - r0[2]];
            let cab = car::clamp_cabin(turn(-self.center_yaw, xr_to_game(raw)));
            self.car_lean = cab;
            // Looking back, the picture moves as the headset does there.
            let own = car::in_frame(self.seen_frame().unwrap_or(b), cab);
            lean = Some(own);
            world = world + own;
        }
        parts[2] = world;
        // (How high the player sits now against the headset's zero in this seat.)
        let sat_up = self.car_lean.z;
        // (`veh_ride`, bumps.rs) The fast part of the eye's hops up and down is taken out, on the
        // picture's place. The hands are placed from the same eye (`car_lean`), so they stay
        // where the controllers are in the view.
        if let (Some(b), true) = (self.veh_frame, cfg.head_position && self.verify.ok()) {
            let eye = self.applied_off.unwrap_or(t.base);
            // SAFETY: `t.ped` is the live local player ped (checked by the callers).
            let z = unsafe {
                viper_rt::engine::position(t.ped).z
                    + car::in_frame(viper_rt::engine::basis(t.ped), eye).z
            };
            self.bumps.travel = cfg.veh_ride_travel;
            let up = self.bumps.heave(cfg.veh_ride, z, now_us);
            if up != 0.0 && up.is_finite() {
                let up = Vec3::new(0.0, 0.0, up);
                world = world + up;
                self.car_lean = self.car_lean + car::to_frame(b, up);
            }
        }
        parts[3] = world;
        // (`veh_eye_wheel`, eyewheel.rs) The eyes on their way to the height and the distance this
        // car's wheel gives: on the picture's place, and the hands with it, as above.
        let by = self.eye_wheel_tick(now_us, t, sat_up);
        if let (Some(b), true) = (self.veh_frame, by.length() != 0.0 && by.is_finite()) {
            // SAFETY: as above.
            let by = car::in_frame(unsafe { viper_rt::engine::basis(t.ped) }, by);
            world = world + by;
            self.car_lean = self.car_lean + car::to_frame(b, by);
        }
        parts[4] = world;
        if let Some(b) = self.veh_frame.filter(|_| self.back) {
            let veh = self.ride_veh;
            if viper_rt::engine::plausible(veh) {
                // SAFETY: the vehicle the game gave as the player's on this call (`cockpit_frame`).
                let from =
                    unsafe { viper_rt::engine::position(t.ped) - viper_rt::engine::position(veh) };
                let flies = self.ride == ride::Ride::Flying;
                world = world + car::in_frame(b, lookback::place(from.dot(b[0]), t.cabin, flies));
            }
        }
        parts[5] = world;
        let mut drew = None;
        // (Not with the weapon wheel open: the game's camera is not ours then.)
        if cfg.head_position && self.wheel == wheel::Phase::Off {
            // SAFETY: GET_FINAL_RENDERED_CAM_COORD takes no arguments and returns a Vec3.
            let drawn =
                unsafe { raw::call(&cmd::GET_FINAL_RENDERED_CAM_COORD, &Args::new(), 2) }.vec3();
            self.verify
                .sample(viewport::seen().0, viewport::seen_moved(), drawn);
            let following = self.car_following;
            self.car.note_eye(eye_on_ped(t.ped, drawn), following);
            drew = Some(drawn);
        }
        let placed = placed.filter(|_| cfg.veh_lean);
        let world = self.glide_view(now_us, t, world, lean, (body_yaw, 0.0), placed);
        parts[6] = world;
        self.eye_off_now(now_us, t, parts, drew);
        if cfg.head_position && self.verify.ok() && world.length() > 0.0005 {
            viewport::set_offset(Some([world.x, world.y, world.z]));
            self.hold_offset();
        } else {
            viewport::set_offset(None);
        }
    }

    /// (eyeoff.rs) One call seated: how far the picture is from the seat's eye point and through what
    /// (`parts`: its place as each part was added, world axes; `drew`: where the game drew its camera),
    /// with a line for the log once it was far. Not while the view goes its own way through the door,
    /// follows the head, looks back or is another one: it is meant to be elsewhere then.
    fn eye_off_now(&mut self, now_us: u64, t: Target, parts: [Vec3; 7], drew: Option<Vec3>) {
        use viper_rt::engine;
        let seated = self.car.is_inside()
            && self.entry.is_none()
            && !self.glide.on()
            && !self.leave.going()
            && !self.car_following
            && !self.back
            && !self.third
            && self.verify.ok()
            && engine::plausible(t.ped);
        let (Some(a), Some(drawn)) = (self.applied_off.filter(|_| seated), drew) else {
            self.eye_off.rest();
            return;
        };
        // SAFETY: inside the hook; `t.ped` is the live local player ped (checked by the callers).
        let (at, b, speed) = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::velocity(t.ped).map_or(0.0, |v| v.length()),
            )
        };
        self.eye_off.place(at + car::in_frame(b, a), now_us);
        // (Whether the game's word has the move of this mod in it or not.)
        let [x, y, z] = viewport::seen_moved();
        let drawn = [drawn, drawn - Vec3::new(x, y, z)];
        let camera = self.eye_off.path.off(drawn);
        let own = |w: Vec3| car::to_frame(b, w);
        let bone = match (self.last_head, self.eye.anchor) {
            (Some(h), Some(a)) => h - a,
            _ => Vec3::new(0.0, 0.0, 0.0),
        };
        let shares = eyeoff::Shares {
            follow: own(parts[0]),
            seat: own(parts[1] - parts[0]),
            own: own(parts[2] - parts[1]),
            ride: own(parts[3] - parts[2]),
            wheel: own(parts[4] - parts[3]),
            way: own(parts[6] - parts[5]),
            camera: own(camera),
            bone,
        };
        if let Some(line) = self.eye_off.step(shares, speed, now_us) {
            self.car_say(line);
        }
    }

    /// (`veh_eye_wheel`, eyewheel.rs) One call seated: the host is asked for a look at the steering
    /// wheel when the driver and the view have come to rest, and the eyes go to the place it gives.
    /// Returns how far (m, the character's axes) the picture is moved for it now.
    fn eye_wheel_tick(&mut self, now_us: u64, t: Target, head_up: f32) -> Vec3 {
        use viper_rt::engine;
        let cfg = self.config;
        let veh = self.ride_veh;
        // (Without the headset's place on the picture nothing can glide there.)
        let (true, Some(cam)) = (
            cfg.head_position && self.verify.ok() && engine::plausible(veh),
            self.applied_off,
        ) else {
            eyewheel::rest();
            return Vec3::new(0.0, 0.0, 0.0);
        };
        // (selfdrive.rs: no look at the wheel, and nothing of it on the picture.)
        if self.eye_wheel.quiet {
            eyewheel::rest();
            return Vec3::new(0.0, 0.0, 0.0);
        }
        // Going out, or to another seat.
        let leaves = self.car.seat_pending() || self.leave.going();
        let way_in = self.entry.is_some() || self.glide.on();
        let settled = !way_in
            && self.seat_settled_us != 0
            && now_us.saturating_sub(self.seat_settled_us) >= eyewheel::REST_US
            && now_us.saturating_sub(self.seat_told_us) < TRUNK_TOLD_US;
        // (From the moment the character sits, the engine on or not, and the view is nearly there: the
        // wheel's height is then a part of the way in. Run 52: measured 10 s later, and that was seen.)
        let sits = self.seat_sign_now.0
            && now_us.saturating_sub(self.seat_sign_us) < TRUNK_TOLD_US
            && (!self.glide.on() || self.glide.away() < eyewheel::NEAR_M);
        let rests = t.drives
            && self.ride == ride::Ride::Other
            && !leaves
            && !self.wires_view.on()
            && (settled || sits)
            && !self.car_following
            && !self.ducking
            && !self.duck.is_down()
            && !self.bumps.is_tipped()
            && !self.back
            && self.wheel == wheel::Phase::Off
            && !vrmenu::on_screen();
        // (On the way in the camera is still attached where it was: what is told is the seat's.)
        let coming = self.entry_anchor.filter(|_| self.entry.is_some());
        let eye = coming.map_or(cam, |a| {
            let (forward, up) = self.eye_offset(false);
            a + Vec3::new(0.0, forward, up)
        });
        // SAFETY: inside the hook; `t.ped` is the live local player ped (checked by the callers) and
        // the vehicle is the one the game gave as the player's on this call (`cockpit_frame`).
        let (b, velocity) = unsafe { (engine::basis(t.ped), engine::velocity(veh)) };
        let speed = velocity.map_or(0.0, |v| v.length());
        self.keep
            .rides(now_us, rests && !way_in && !self.third, velocity);
        let set = cfg.eye_wheel_set();
        let seen = eyewheel::Seen {
            now_us,
            veh,
            model: ride::model(veh),
            rests,
            coming: coming.is_some(),
            anchor: coming.or(self.eye.anchor),
            eye,
            cam,
            off: car::in_frame(b, cam - eye),
            ahead: b[1],
            up: b[2],
            head_up,
            speed,
        };
        let line = self.eye_wheel.look(&seen, &set, || {
            let mut a = Args::new();
            // SAFETY: as above. GET_VEHICLE_WHEEL_COUNT is `(Handle) -> i32`.
            unsafe {
                a.push_slots(&engine::script_handle(veh));
                raw::call(&cmd::GET_VEHICLE_WHEEL_COUNT, &a, 1).i32()
            }
        });
        if let Some(line) = line {
            self.car_say(line);
        }
        let good = self.eye_wheel.take_good().filter(|_| cfg.veh_seat_keep);
        if let Some(line) = good.and_then(|w| self.keep.wheel(now_us, w)) {
            self.car_say(line);
        }
        // (In a fast vehicle slower still, and not waited with. With the menu open the change is the
        // player's own.)
        self.eye_wheel.fast = speed >= eyewheel::SLOW_MPS && !vrmenu::on_screen();
        self.eye_wheel.blends = way_in || self.glide.left() > 0.01;
        self.eye_wheel.go(now_us, &set, !leaves, leaves)
    }

    /// (`veh_seat_keep`, seatkeep.rs) As a ride begins (the getting in `ins`, in this model), before its seat is
    /// asked for.
    fn seat_begins(&mut self, ins: u32, model: usize) {
        if model != 0 && self.keep_of != (ins, model) {
            self.keep_of = (ins, model);
            self.seat_kept(self.ride_veh);
            self.keep.begins(ins, seatkeep::model(self.ride_veh));
        }
    }

    /// (`veh_seat_keep`) The character gets into `veh` (a live vehicle), or is about to, beside it yet: a seat kept
    /// from another run of the game counts as one learnt in this one. Nothing if it is known already.
    fn seat_kept(&mut self, veh: usize) {
        // (Forgotten in the menu: not in the middle of a ride.)
        if core::mem::take(&mut self.keep.anew) {
            self.seats = car::Seats::NEW;
            self.sat_in = car::Seats::NEW;
            self.seat_roots = car::Seats::NEW;
            self.eye_wheel.forget();
        }
        let model = ride::model(veh);
        if model == 0 || !self.config.veh_seat_keep {
            return;
        }
        let Some(k) = self.keep.of(seatkeep::model(veh)) else {
            return;
        };
        if let Some(w) = k.wheel {
            self.eye_wheel.know(model, k.seat, w);
        }
        if self.seat_roots.of(model).is_none() {
            self.seat_roots.learn(model, k.root);
        }
        if self.seats.of(model).is_some() {
            return;
        }
        self.seats.learn(model, k.seat);
        let eyes = self.seat_known(veh).unwrap_or(k.seat) - k.seat;
        self.car_say(alloc::format!(
            "veh_seat_keep: the kept seat of this model is used ({:016x}): the head at ({:.3}, {:.3}, {:.3}), {} (the eyes {:.1} cm up and {:.1} cm ahead for it)",
            k.model,
            k.seat.x,
            k.seat.y,
            k.seat.z,
            if k.wheel.is_some() { "its wheel known too" } else { "its wheel not known yet" },
            eyes.z * 100.0,
            eyes.y * 100.0
        ));
    }

    /// (`veh_seat_keep`) One of the looks at the head at rest in the ride, at `head` (the character's axes). A
    /// line for the log when a seat is kept.
    fn seat_look(&mut self, t: Target, head: Vec3, now_us: u64) -> Option<String> {
        use viper_rt::engine;
        let veh = self.ride_veh;
        if !self.config.veh_seat_keep || !engine::plausible(veh) {
            return None;
        }
        // SAFETY: inside the hook; the live local player ped (checked by the caller) and the vehicle the game
        // gave as the player's on this call (`cockpit_frame`).
        let root = unsafe {
            car::to_frame(
                engine::basis(veh),
                engine::position(t.ped) - engine::position(veh),
            )
        };
        self.keep.look(now_us, head, root)
    }

    /// Where the driver's eyes will be in this vehicle, if its model's seat is known (from a ride in this run of the
    /// game, or kept from another: `veh_seat_keep`): in the character's axes as it sits (m), what the
    /// steering wheel adds counted in, and the player's own Seat height and Seat forward not. It can be asked
    /// before the character is in (two or three reads of memory).
    fn seat_known(&self, veh: usize) -> Option<Vec3> {
        let model = ride::model(veh);
        let kept = (self.config.veh_seat_keep && model != 0)
            .then(|| self.keep.of(seatkeep::model(veh)))
            .flatten();
        let seat = self.seats.of(model).or(kept.map(|k| k.seat))?;
        let set = self.config.eye_wheel_set();
        let wheel = kept.and_then(|k| k.wheel);
        let [ahead, up] = self.eye_wheel.for_seat(model, seat, wheel, &set);
        Some(seat + Vec3::new(0.0, ahead, up))
    }

    /// For the log, once for each seat: the headset's zero in it is wherever the headset was as the
    /// seat settled. Where it is ten seconds later tells whether the player was sitting up just then.
    fn seat_zero_say(&mut self, now_us: u64, placed: Option<Pose>) {
        let (Some(r0), Some(p)) = (self.seat_ref.map(|_| self.seat_ref_first), placed) else {
            return;
        };
        if self.seat_ref_us == 0 || now_us.saturating_sub(self.seat_ref_us) < SEAT_ZERO_US {
            return;
        }
        self.seat_ref_us = 0;
        let d = [p.pos[0] - r0[0], p.pos[1] - r0[1], p.pos[2] - r0[2]];
        let d = turn(-self.center_yaw, xr_to_game(d)) * 100.0;
        self.car_say(alloc::format!(
            "seated: the headset's zero in this seat was taken at height {:.3} m; 10 s later the headset is {:.1} cm {} it, {:.1} cm ahead and {:.1} cm to the right of it",
            r0[1],
            d.z.abs(),
            if d.z < 0.0 { "below" } else { "above" },
            d.y,
            d.x
        ));
    }

    /// (`veh_calm_view`) For the log: the character's head was far from the eye point, and the view stayed.
    /// (`head`: `None` while that says nothing.)
    fn thrown_say(&mut self, head: Option<Vec3>, now_us: u64) {
        let veh = self.ride_veh;
        let off = head.zip(self.eye.anchor).map(|(h, a)| h - a);
        let speed = if off.is_some() && viper_rt::engine::plausible(veh) {
            // SAFETY: inside the hook; the vehicle the game gave as the player's on this call
            // (`cockpit_frame`).
            unsafe { viper_rt::engine::velocity(veh) }.map_or(0.0, |v| v.length())
        } else {
            0.0
        };
        if let Some((d, mps, us)) = self.thrown.step(off, speed, now_us) {
            self.car_say(alloc::format!(
                "seated: veh_calm_view: the character's head was up to {:.0} cm from the eye point ({:.0}, {:.0}, {:.0}: right, ahead, up), for {:.1} s, at {mps:.1} m/s: the view did not go with it{}",
                d.length() * 100.0,
                d.x * 100.0,
                d.y * 100.0,
                d.z * 100.0,
                us as f32 / 1e6,
                if self.bumps.is_tipped() {
                    " (the vehicle is tipped over)"
                } else if self.ducking {
                    " but for the duck that was asked for"
                } else {
                    ""
                }
            ));
        }
    }

    /// For the report: the vehicle.
    fn car_line(&mut self) -> String {
        let l = self.car_lean;
        // (`veh_ride`) What the road did since the last report, and what was left of it.
        let ride = self.bumps.stats.line(self.config.veh_ride);
        self.bumps.stats = bumps::Stats::default();
        alloc::format!(
            "{}; ducked {} times; trunk not drawn for getting in {} times ({}); {}; cockpit {}; view kept {:.1} deg{}; headset in the cabin ({:.2}, {:.2}, {:.2}){}",
            self.car.describe(),
            self.duck.times,
            car::entry_hide_times(),
            pose::away_note(),
            ride,
            if self.veh_frame.is_some() {
                "on"
            } else {
                "off"
            },
            self.car_off.to_degrees(),
            if self.aligning_since != 0 {
                " (turning the game's camera)"
            } else {
                ""
            },
            l.x,
            l.y,
            l.z,
            if self.seat_ref.is_some() {
                ""
            } else {
                " (no seat zero yet)"
            }
        )
    }

    /// The line of the log for what the view is now (third.rs), for the timer to write.
    fn third_say(&mut self, now_us: u64) {
        let s = self.config.third_shape();
        let cfg = self.config;
        let seated = self.target.is_some_and(|t| !t.on_foot);
        self.third_note = Some(match self.third_state {
            third::State::On if seated => alloc::format!(
                "vr third: on, behind the vehicle (distance {:.2} m, height {:.2} m; the view turns with {})",
                cfg.third_veh_distance,
                cfg.third_veh_height,
                if cfg.veh_cockpit {
                    "the vehicle, level"
                } else {
                    "the game's own camera: veh_cockpit is off"
                }
            ),
            third::State::On => alloc::format!(
                "vr third: on (distance {:.2} m, height {:.2} m, side {:.2} m)",
                s.distance,
                s.height,
                s.side
            ),
            // First person here, the other view there: said, so the log shows the change.
            third::State::Off if self.target.is_some() && (cfg.third || cfg.veh_third) => {
                alloc::format!(
                    "vr third: off: first person {} ({} = \"first\")",
                    if seated { "in a vehicle" } else { "on foot" },
                    if seated { "veh_camera" } else { "camera" }
                )
            }
            third::State::Off => String::from("vr third: off"),
            third::State::Not(why) => {
                alloc::format!("vr third: first person for now: {}", why.text())
            }
        });
        self.third_line_us = now_us.max(1);
        self.third_owed = false;
        if self.third_state == third::State::On {
            // And once more, the first frame the arm is on (`third_tick`).
            self.third_from = viewport::arm_counts();
            self.third_said = false;
        }
    }

    /// What the view is from now on (third.rs). A change is said in the log, but no more than one
    /// line every `third::SAY_US`: changes that come sooner are counted for the report and the
    /// state they left is said once that time is over (a line is a write on a game thread, and a
    /// state that goes back and forth must not write one each time). Going behind the character
    /// or back, the camera is attached anew at its place and the headset's is taken anew.
    fn third_set(&mut self, state: third::State, now_us: u64) {
        let may_say =
            self.third_line_us == 0 || now_us.saturating_sub(self.third_line_us) >= third::SAY_US;
        if state != self.third_state {
            self.third_state = state;
            self.third_changes = self.third_changes.saturating_add(1);
            if may_say {
                self.third_say(now_us);
            } else {
                self.third_quiet = self.third_quiet.saturating_add(1);
                self.third_owed = true;
            }
        } else if self.third_owed && may_say {
            self.third_say(now_us);
        }
        let on = state == third::State::On;
        if on != self.third {
            self.third = on;
            third::set_active(on);
            control::set_third(on);
            self.applied_off = None;
            self.cam_off = None;
            self.third_ref = None;
            self.third_moved = Vec3::new(0.0, 0.0, 0.0);
            self.third_z = third::Height::NEW;
            self.third_us = 0;
            self.third_glide = third::Glide::NEW;
            self.third_held.forget();
            self.third_game.forget();
            self.third_view = None;
            self.third_lost_us = 0;
            self.third_src = 0;
            self.third_swap = clearway::Swap::NEW;
            self.third_kept.forget();
            // (How high the view was stays for the next time.)
            self.third_orbit.stop();
            self.third_reach = orbit::Reach::NEW;
            self.third_behind.anew();
            self.third_seated = self.target.is_some_and(|t| !t.on_foot);
            self.third_failing_us = 0;
            if !on {
                viewport::set_arm(None);
                // Back in first person the place where the player stands is taken again from
                // the headset's next one (as after it was taken off): they may have walked.
                self.pos_lost_us = 1;
            }
        }
    }

    /// (`veh_entry_view = "third"`) One hook call: whether getting in or out is seen from behind
    /// now (car.rs `EntryView`), with the vehicle's view the first-person one. A change is said
    /// in the log and made under the short fade of the cockpit view, if that is on.
    fn entry_view_now(&mut self, now_us: u64) -> bool {
        let cfg = self.config;
        let set = cfg.veh_entry_third && !cfg.veh_third;
        let Some(t) = self
            .target
            .filter(|t| viper_rt::engine::local_ped() == t.ped)
        else {
            self.entry_view = car::EntryView::NEW;
            self.entry_door = car::EntryDoor::NEW;
            self.door_veh = None;
            self.entry_view_on = false;
            self.room_soon = false;
            self.entry_no_room = false;
            self.seat_in_us = 0;
            return false;
        };
        let inside = self.car.is_inside();
        // (`veh_exit_out`) The button for getting out, while seated.
        if cfg.veh_exit_out && inside && control_now(viper::controls::ENTER) >= 0.5 {
            self.exit_press_us = now_us.max(1);
        }
        if !set && !self.entry_view_on {
            self.room_soon = false;
            return false;
        }
        let veh = self.ride_veh;
        // SAFETY: inside the hook; the vehicle the game gave as the player's at the last call
        // (`cockpit_frame`), checked to read as an entity.
        let speed = if inside && veh != 0 && viper_rt::engine::plausible(veh) {
            unsafe { viper_rt::engine::velocity(veh) }.map_or(0.0, |v| v.length())
        } else {
            0.0
        };
        let held = |v: f32| v.is_finite() && v >= AIM_HELD;
        let busy = set
            && (held(control_now(viper::controls::AIM))
                || held(control_now(viper::controls::ATTACK)));
        // Whether the character sits still: its head bone. From behind nothing else reads it
        // (`third_camera`); with the own eyes `follow_head` has just read it.
        let head = if self.entry_view.getting_in() {
            if self.third {
                // SAFETY: inside the hook; `t.ped` is the local player's ped (checked above).
                let _ = unsafe { self.follower.read(t.ped) };
            }
            self.follower.last.map(|(h, _)| h)
        } else {
            None
        };
        let seen = car::EntrySeen {
            inside,
            engine: car::engine_on(),
            speed: if speed.is_finite() { speed } else { 0.0 },
            stands: !inside && t.on_foot && !self.car.following(now_us),
            busy,
            head,
            out_first: cfg.veh_exit_out,
            // SAFETY: inside the hook; the local player's ped (checked above).
            hotwire: pedask::HOTWIRE_TASK
                .filter(|_| inside && self.entry_view.getting_in())
                .and_then(|task| unsafe { pedask::task_active(t.ped, task) }),
        };
        let was_in = self.entry_view.getting_in();
        let seated = self.entry_view.step(set, seen, now_us);
        if set && self.entry_view.getting_in() && !was_in {
            self.entry_log.in_us = now_us.max(1);
            self.tasks_seat = pedask::Sweep::NEW;
            self.seat_watch = pedask::SeatWatch::NEW;
            for task in SEAT_FIRST {
                self.seat_watch.add(task);
            }
            self.seat_in_us = now_us.max(1);
            self.seat_engine_us = 0;
            self.seat_passes = 0;
        }
        self.seat_watch_now(t, inside, seen.engine, now_us);
        let at_door = self.entry_door_now(set, t, inside, busy, now_us);
        // (`third_place`, `third_walls`) Only with a place for the view that is known to be free:
        // no picture from behind is drawn before that is known, and with none this getting in or
        // out is seen with the player's own eyes to its end.
        let wish = seated || at_door;
        if !wish {
            // One that found no room from its start is over: its line, and nothing of it is
            // left for the next one.
            if self.entry_no_room && !self.entry_view_on {
                self.entry_told(now_us);
            }
            self.entry_no_room = false;
            if !self.entry_view_on {
                self.entry_cam = EntryCam::NEW;
            }
        }
        let on = wish && !self.entry_no_room && self.entry_place_ok(t, now_us);
        self.room_soon = set
            && !self.entry_no_room
            && clearway::on()
            && (wish || self.entry_door.watches() || (inside && speed.is_finite() && speed < 3.0));
        if on != self.entry_view_on {
            self.entry_view_on = on;
            if cfg.veh_fade {
                car::start_fade(now_us);
            }
            self.car_say(String::from(if !on {
                "vr car: veh_entry_view: over, the view is the player's own again"
            } else if at_door {
                "vr car: veh_entry_view: getting in is seen from behind, from the door on"
            } else {
                "vr car: veh_entry_view: getting in or out is seen from behind"
            }));
            if !on {
                self.entry_told(now_us);
            }
        }
        on
    }

    /// (car.rs `driving_now`) The player drives: the gas, the brake or the steering given, or the
    /// vehicle moving under them. Called inside the hook, with `t.ped` the live local player ped.
    fn drives_now(&self, t: Target) -> bool {
        // SAFETY: as said above.
        let speed = unsafe { viper_rt::engine::velocity(t.ped) }.map_or(0.0, |v| v.length());
        car::driving_now(
            control_now(viper::controls::VEH_ACCELERATE),
            control_now(VEH_BRAKE),
            control_now(viper::controls::MOVE_LR),
            speed,
        )
    }

    /// (`veh_entry_soon`, doorway.rs `Soon`) One hook call on the way into a vehicle: the enter button
    /// by one in reach sets the view off; what became of it, for the log.
    /// `really`: the character gets in, as far as is known (locked.rs).
    fn soon_now(&mut self, pressed: bool, inside: bool, busy: bool, really: bool, now_us: u64) {
        let edge = self.soon.press(pressed, inside);
        if !self.config.veh_entry_soon || !self.glide_in() {
            (self.soon, self.soon_veh) = (doorway::Soon::NEW, None);
            return;
        }
        if edge && !busy {
            self.soon_veh = self.way_veh;
        }
        if !inside && !really {
            // (A locked door, or one not known: the view stays with the character until it opens.)
            self.soon.stop();
            if !self.way_in.on() && !busy {
                self.soon_veh = None;
            }
            return;
        }
        let (x, y) = stick_now();
        let seen = doorway::SoonSeen {
            inside,
            near: self.soon_veh.is_some(),
            task: busy,
            stick: libm::sqrtf(x * x + y * y),
        };
        if let Some(came) = self.soon.step(edge, seen, now_us) {
            self.car_say(match came {
                doorway::Came::Task(us) => alloc::format!(
                    "vr car: veh_entry_soon: the view set off at the button; the game's own getting in began {} ms after it",
                    us / 1000
                ),
                doorway::Came::Nothing => String::from(
                    "vr car: veh_entry_soon: nothing came of the button: the view goes back",
                ),
                doorway::Came::Walks => String::from(
                    "vr car: veh_entry_soon: the player walks: the view goes back",
                ),
            });
        }
        if !self.soon.on() && !busy && !self.way_in.on() {
            self.soon_veh = None;
        }
    }

    /// (locked.rs) One hook call: whether the character really gets into a vehicle, and is not only at
    /// a door that may be locked. The vehicle nearest is looked for once a press; its locks and its
    /// doors are asked from then until the character is in or has given up, its driver's seat once.
    fn way_in_now(
        &mut self,
        t: Target,
        pressed: bool,
        inside: bool,
        busy: bool,
        now_us: u64,
    ) -> bool {
        use viper_rt::engine::{self, Pool};
        let press = self.way_in.presses(pressed, inside, busy);
        if press {
            // SAFETY: inside the hook; the live local player ped (checked by the caller).
            let at = unsafe { engine::position(t.ped) };
            self.way_veh = nearest_vehicle(at, car::DOOR_NEAR_M);
        }
        // (whichcar.rs) The game may have chosen another one: the one the character is at, once it stands there.
        let tries = self.tool.tries();
        self.cars_near = whichcar::near((press || self.way_in.on() || tries) && !inside, now_us);
        let at_door =
            !press && !inside && self.way_in.on() && (tries || pedask::ENTERING.yes(now_us));
        let other = if at_door {
            // SAFETY: inside the hook; the live local player ped (checked by the caller).
            let (root, body) = unsafe { (engine::position(t.ped), engine::heading(t.ped)) };
            self.which
                .step(&self.cars_near, self.way_veh, root, body, now_us)
        } else {
            self.which = whichcar::Pick::NEW;
            None
        };
        if other.is_some() {
            self.way_veh = other;
            self.soon_veh = self.soon_veh.and(other);
            self.door_veh = self.door_veh.and(other);
        }
        let (x, y) = stick_now();
        let mut seen = locked::Seen {
            pressed,
            inside,
            busy,
            asks: self.entry_arms.asks(),
            veh: 0,
            lock: None,
            free: None,
            door: 0.0,
            stick: libm::sqrtf(x * x + y * y),
        };
        if let Some((veh, _)) = self.way_veh.filter(|(veh, slot)| {
            !inside && (press || self.way_in.on()) && Pool::Vehicles.slot_of(*veh) == Some(*slot)
        }) {
            seen.veh = seat_key(veh);
            // SAFETY: inside the hook; a live vehicle (its pool slot is the one it had at the press).
            unsafe {
                seen.lock = locked::LOCKS.number(veh);
                seen.door = doors_open(veh);
                if press || other.is_some() {
                    let mut a = Args::new();
                    a.push_slots(&engine::script_handle(veh));
                    // IS_VEHICLE_SEAT_FREE is `(Handle, i32) -> bool`, -1 the driver's: whether
                    // there is such a seat with nobody in it.
                    a.i32(-1);
                    seen.free = Some(raw::call(&cmd::IS_VEHICLE_SEAT_FREE, &a, 1).bool());
                }
            }
        }
        if other.is_some() && seen.veh != 0 {
            self.way_in.is_at(&seen, now_us);
            self.car_say(alloc::format!(
                "vr car: the character is at another vehicle than the one nearest at the button: that one counts from now on (lock state {}, {})",
                seen.lock.map_or(String::from("?"), |l| alloc::format!("{l}")),
                if seen.free == Some(true) { "nobody at the wheel" } else { "its wheel taken, or not known" }
            ));
        }
        // (minigame.rs) At the door of a vehicle still locked: its interface is the host's to leave whole,
        // from the button on and for as long as the phone is at work there.
        let trying = self
            .way_veh
            .filter(|_| seen.veh != 0 && locked::shut(seen.lock));
        let door = self.way_door.at(trying, inside, now_us);
        let (mut key, mut signs) = (false, [false; 2]);
        if let Some((veh, _)) =
            door.filter(|(veh, slot)| Pool::Vehicles.slot_of(*veh) == Some(*slot))
        {
            // SAFETY: inside the hook; the live local player ped (checked by the caller), and a live
            // vehicle (its pool slot is the one it had at the button).
            unsafe {
                if trying.is_some() || locked::shut(locked::LOCKS.number(veh)) {
                    let far = (engine::position(veh) - engine::position(t.ped)).length();
                    let runs = |task| pedask::task_active(t.ped, task) == Some(true);
                    let sign = minigame::Sign {
                        held_up: runs(pedask::TASK_HELD_UP),
                        task_298: runs(pedask::TASK_KEY),
                    };
                    key = self.way_door.told(trying.is_some(), far, sign, now_us);
                    signs = [sign.held_up, sign.task_298].map(|s| s && key);
                }
            }
        }
        let really = self.way_in.step(seen, now_us);
        // (A try at the other one's lock begins as it is known.)
        let begins = press || (other.is_some() && !tries);
        self.tool_now(t, (begins, really, key, signs, inside), &seen, now_us);
        // (toolwatch.rs) At a locked door: what the game does there, for the log.
        let at = self.way_veh.zip(seen.lock);
        let at = at.filter(|_| self.way_in.on() && !inside && seen.veh != 0);
        // (Nor is it known yet how the game shows that the character is at a safe.)
        let knelt = self.safe.kneels().then_some(toolwatch::KNELT);
        // SAFETY: inside the hook; the live local player ped (checked by the caller).
        let line = unsafe {
            let turn = self.view_yaw.unwrap_or(0.0) - engine::heading(t.ped);
            let eyes = (self.applied_off.unwrap_or(t.base), turn);
            let at = at.map(|((veh, _), lock)| (veh, lock)).or(knelt);
            self.tool_tasks.step(now_us, t.ped, at, eyes)
        };
        if let Some(line) = line {
            self.car_say(line);
        }
        if let Some(told) = self.way_in.take() {
            self.car_say(told.line());
        }
        if !self.way_in.on() {
            self.way_veh = None;
        }
        really
    }

    /// (tool.rs) One hook call, for the vehicle that is tried: whether its lock is opened with a slim jim,
    /// or its key copied with the phone, and where the eyes go meanwhile (`veh_tool_view`).
    /// `now`: the button went down, the character really gets in, the phone is at work at the door, and by which
    /// of its signs, it is in a vehicle.
    fn tool_now(
        &mut self,
        t: Target,
        now: (bool, bool, bool, [bool; 2], bool),
        seen: &locked::Seen,
        now_us: u64,
    ) {
        use viper_rt::engine::{self, Pool};
        let (press, really, key, signs, inside) = now;
        self.tool_held = false;
        let shut = locked::shut(seen.lock);
        if press && shut {
            (self.keyed_veh, self.jim_veh) = (0, 0);
        }
        if !self.tool.tries() && !(press && shut) {
            // (Nothing is looked for.)
            let _ = tool::thing(false, now_us);
            self.key_hand = keyhand::Hand::NEW;
            return;
        }
        let Some((veh, _)) = self
            .way_veh
            .filter(|(v, slot)| Pool::Vehicles.slot_of(*v) == Some(*slot))
        else {
            self.tool = tool::Hold::NEW;
            self.key_hand = keyhand::Hand::NEW;
            return;
        };
        if really && self.tool.copied() && self.keyed_veh == 0 {
            self.keyed_veh = seat_key(veh);
            self.car_say(String::from(
                "vr tool: the key of this car was copied: no wires are waited for in the seat",
            ));
        }
        // SAFETY: inside the hook; the live local player ped (checked by the caller) and a live vehicle
        // (its pool slot is the one it had at the button).
        let (root, b, body, car) = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::heading(t.ped),
                (engine::position(veh), engine::basis(veh)),
            )
        };
        // SAFETY: as above.
        let handle = unsafe { pedask::task_active(t.ped, tool::HANDLE) } == Some(true);
        let thing = tool::thing(true, now_us);
        let entering = pedask::ENTERING.yes(now_us);
        let runs = key && !entering && !really && !inside && t.on_foot;
        let mut s = tool::Seen {
            set: self.config.veh_tool_view != tool::OFF && t.on_foot && self.glide_may(t),
            press,
            shut,
            on: self.way_in.on() && !inside,
            really,
            free: self.way_in.free(),
            entering,
            handle,
            key,
            by_hand: false,
            aims: phoneaim::line(now_us).is_some(),
            stick: seen.stick,
            root,
            body,
            eyes: root + car::in_frame(b, self.applied_off.unwrap_or(t.base)),
            car,
            near: self.cars_near,
            veh,
            seat: None,
            look: [self.view_yaw.unwrap_or(body), self.view_pitch],
            thing,
        };
        // (The door's heading, and not the character's, which is some degrees off: the hand's ways are across it.)
        s.by_hand = self.key_now(runs, signs, tool::door_heading(&s), thing, now_us);
        if s.by_hand && self.tool.hand_faces().is_none() {
            s.seat = self.seat_ahead(veh);
        }
        self.tool.step(&s, now_us);
        // (wires.rs) A slim jim makes no key: this one wants its wires.
        if self.tool.jim() {
            self.jim_veh = seat_key(veh);
        }
        self.tool_held = !really
            && !inside
            && match thing {
                Some((tool::Thing::Jim, _)) => true,
                Some((tool::Thing::Phone, _)) => runs && self.tool.copies(),
                None => false,
            };
        while let Some(line) = self.tool.line() {
            self.car_say(line);
        }
    }

    /// (safe.rs) One hook call: whether the character is knelt at something by itself.
    fn safe_now(&mut self, t: Target, inside: bool, now_us: u64) {
        use viper_rt::engine;
        let may = t.on_foot
            && !inside
            && !t.armed
            && !control::gamepad()
            && !self.third
            && self.wheel == wheel::Phase::Off
            && !self.tool.tries()
            && !phone::out(now_us)
            && !pedask::SWIMMING.yes(now_us)
            && !pedask::LADDER.yes(now_us)
            && !ride::chute(now_us)
            && !self.to_vehicle(now_us)
            && !self.follower.fallen(ARMS_FALL_STREAK);
        // SAFETY: inside the hook; the live local player ped (checked by the caller).
        let (root, b, body, speed, posture) = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::heading(t.ped),
                engine::velocity(t.ped).map_or(f32::INFINITY, |v| v.length()),
                sidestep::posture(t.ped).map(|p| p.0),
            )
        };
        // (A practice run: thrown out of a truck, the character getting up was taken for one at a safe.)
        if inside || self.dark.on() || self.follower.fallen(ARMS_FALL_STREAK) || lead::lying(b[2].z)
        {
            self.safe_not_us = now_us + safe::AFTER_FALL_US;
        }
        let may = may && now_us >= self.safe_not_us;
        let (forward, up) = self.config.eye_offset_for(true);
        let eyes = self.last_head.map(|h| lead::eye_point(h, forward, up));
        let eyes = eyes.or(self.applied_off).unwrap_or(t.base);
        let hands = pose::own_hands();
        let s = safe::Seen {
            may,
            set: safe::on() && self.glide_may(t),
            head: self.last_head.map(|h| h.z),
            posture,
            speed,
            root,
            body,
            eyes: root + car::in_frame(b, eyes),
            hands: [0, 1].map(|k: usize| {
                let own = pose::own_hand_now(k, now_us) && hands[k].is_finite();
                own.then(|| root + car::in_frame(b, hands[k]))
            }),
            view: self.view_yaw.unwrap_or(body),
        };
        self.safe.step(&s, now_us);
        if self.safe.kneels() {
            minigame::at_safe(now_us);
        }
        if let Some(line) = self.safe.line() {
            self.car_say(line);
        }
    }

    /// (`key_by_hand`) How far ahead of this vehicle's middle the eyes in its seat are (m), if its model's seat is
    /// known: the eyes stand level with them before the door.
    fn seat_ahead(&mut self, veh: usize) -> Option<f32> {
        self.seat_kept(veh);
        let sat = self.seat_known(veh).or(self.sat_in.of(seat_key(veh)))?;
        let (forward, up) = self.config.eye_offset_for(false);
        let root = self.seat_roots.of(ride::model(veh))?;
        let y = root.y + lead::eye_point(sat, forward, up).y;
        y.is_finite().then_some(y)
    }

    /// (`wires_by_hand`, wires.rs) One hook call: whether the hands hold the wires of a hotwire, and so whether the
    /// arms are the controllers' though the character still gets in (`busy`). `task`: the game still takes it in.
    fn wires_now(&mut self, t: Target, inside: bool, busy: bool, task: bool, now_us: u64) {
        let veh = if inside { self.ride_veh } else { 0 };
        let sign = minigame::wires_on(now_us);
        if veh == 0 && !self.wires.on() {
            (self.wires_arms, self.game.wires) = (false, None);
            self.wires_seat = false;
            self.wires.step(&wires::Seen::default(), now_us);
            let has = [(false, "the character in its vehicle")];
            if let Some(line) = self.wires_why.step(0, wires::on() && sign, has, now_us) {
                self.car_say(line);
            }
            return;
        }
        // (Run 66: twice no wires in a vehicle without doors, for which `drives` is never true. So whoever is at the
        // wheel may; but what is no sign of the game's own counts only in a car with doors.)
        let seat = [
            (veh != 0, "a vehicle"),
            (
                self.config.arms && self.config.arms_in_vehicle,
                "arms and arms_in_vehicle",
            ),
            (t.at_wheel && !t.on_foot, "the driver's seat"),
            (
                self.ride == ride::Ride::Other,
                "a vehicle that is no motorbike and no aircraft",
            ),
            (!control::gamepad(), "motion controllers (not Gamepad mode)"),
            (!self.third, "first person"),
            (self.game.takes_wires(), "a host that knows the wires"),
        ];
        let free = [
            (!t.armed, "hands without a weapon"),
            (self.wheel == wheel::Phase::Off, "a closed weapon wheel"),
            (!vrmenu::is_open(), "a closed VR menu"),
            (!phone::out(now_us), "the phone put away"),
        ];
        self.wires_seat = wires::on() && seat.iter().all(|(is, _)| *is);
        let may = self.wires_seat && free.iter().all(|(is, _)| *is);
        let ms = now_us / 1000;
        let placed = self.link.read(ms).filter(|p| p.flags & FLAG_POSITION != 0);
        let hands = placed
            .filter(|_| may || self.wires.on())
            .and_then(|_| self.hands.read(ms))
            .and_then(|h| Some([h.pos[0]?, h.pos[1]?]));
        let seen = wires::Seen {
            veh,
            may,
            game: sign,
            jim: t.drives && self.jim_veh != 0 && self.jim_veh == seat_key(veh),
            task,
            engine: car::engine_on(),
            hands,
            held: self.wires_ends.both(),
            ends: self.wires_ends.apart(),
        };
        let (push, line) = self.wires.step(&seen, now_us);
        self.game.wires = push;
        let waits = wires::on() && sign && !self.wires.on();
        let last = [
            (!seen.engine, "an engine that is off"),
            (!may || hands.is_some(), "both hands placed by the headset"),
        ];
        let has = seat.into_iter().chain(free).chain(last);
        if let Some(line) = self.wires_why.step(veh, waits, has, now_us) {
            self.car_say(line);
        }
        if inside && seen.engine {
            // (It runs: this car's wires are joined.)
            self.jim_veh = 0;
        }
        if let Some(line) = line {
            self.car_say(line);
            if !self.wires.on() {
                let ends = core::mem::replace(&mut self.wires_ends, wires::Ends::NEW);
                self.car_say(alloc::format!(
                    "vr wires: the hands took a wire {} times, {} slipped out of one pulled too far",
                    ends.taken,
                    ends.slipped
                ));
            }
        }
        // (After it the hands stay the controllers' until the character sits up: only they are seen.)
        self.wires_arms = self.wires.on() || (self.wires_bare_us != 0 && busy);
    }

    /// (`wires_by_hand`) The character is not drawn now, its hands neither.
    fn wires_undrawn(&self, now_us: u64) -> bool {
        !wires::shown(now_us) && (car::entry_unseen(now_us) || doorway::unseen(now_us))
    }

    /// (`wires_by_hand`) The middle between the wires' hanging ends now (the character's axes, `axes` in the world).
    /// Once the view is at rest in the seat they are there, and until a hand has taken one they go along with the
    /// seat's own eye point (where the view goes, not the headset's own moves), and with the wheel if this model's is
    /// known. From then on they are fixed to the car. `None`: not yet. `eyes`: the picture's, for the log.
    fn wires_place(&mut self, t: Target, axes: [Vec3; 3], eyes: Vec3, now_us: u64) -> Option<Vec3> {
        use viper_rt::engine;
        let veh = self.ride_veh;
        if !engine::plausible(veh) {
            return None;
        }
        // SAFETY: inside the hook; the live local player ped (checked by the caller) and the vehicle the game gave as
        // the player's on this call (`cockpit_frame`).
        let (b, from) = unsafe {
            (
                engine::basis(veh),
                engine::position(t.ped) - engine::position(veh),
            )
        };
        let (set, fixed) = (self.wires_hang.is_set(), self.wires_hang.is_fixed());
        let since = self.wires.since(now_us);
        let rests = self.entry.is_none_or(|e| e.there())
            && (!self.glide.on() || self.glide.away() < wires::RESTS_M)
            && self.glide.left() < wires::RESTS_M;
        if !set && !rests && since < wires::WAITS_US {
            return None;
        }
        // (Not looked for any more once they are fixed.)
        let (seat, hub) = if fixed {
            (eyes, None)
        } else {
            let (forward, up) = self.eye_offset(false);
            let seat = self
                .entry_anchor
                .filter(|_| self.entry.is_some())
                .or(self.eye.anchor)
                .map_or(eyes, |a| a + Vec3::new(0.0, forward, up));
            let top = self.keep.of(seatkeep::model(veh)).and_then(|k| k.wheel);
            let hub = wires::hub(
                rim::middle(ride::model(veh)),
                top.and_then(|w| Some((w.ahead?, w.rim))),
            );
            (seat, hub)
        };
        let to = car::to_frame(b, from + car::in_frame(axes, wires::place(seat, hub)));
        let taken = self.wires_ends.taken > 0;
        let mid = self.wires_hang.step(to, taken, now_us)?;
        let at = car::to_frame(axes, car::in_frame(b, mid) - from);
        if !set {
            let (d, e) = (at - seat, at - eyes);
            let hands = if self.wires_undrawn(now_us) {
                "NOT drawn: rings stand for them"
            } else {
                "drawn"
            };
            self.car_say(alloc::format!(
                "vr wires: they hang at ({:.2}, {:.2}, {:.2}) from the seat's eye point, ({:.2}, {:.2}, {:.2}) from the eyes now, {} ms after they were due, {}{}; the hands are {hands}",
                d.x,
                d.y,
                d.z,
                e.x,
                e.y,
                e.z,
                since / 1000,
                if hub.is_some() {
                    "by this model's wheel"
                } else {
                    "by the eyes alone (the wheel is not known)"
                },
                if rests { "" } else { ", the view NOT at rest" }
            ));
        } else if !fixed && self.wires_hang.is_fixed() {
            let (d, went) = (at - eyes, self.wires_hang.went);
            self.car_say(alloc::format!(
                "vr wires: a hand took one {} ms after they were due: fixed to the car from now on, at ({:.2}, {:.2}, {:.2}) from the eyes; they had gone {:.0} cm along with the seat's eye point",
                since / 1000,
                d.x,
                d.y,
                d.z,
                went * 100.0
            ));
        }
        at.is_finite().then_some(at)
    }

    /// (`wires_by_hand`) One hook call: whether only the hands are drawn for the wires. It begins where the character
    /// is not drawn at all (getting in, `veh_entry_unseen`), so no arm goes before the player's eyes; it is
    /// over once the character is drawn again by itself.
    fn bare_now(&mut self, inside: bool, now_us: u64) {
        let hidden = car::entry_unseen(now_us) || doorway::unseen(now_us);
        if !inside || self.third || self.leave.hides() {
            self.wires_bare_us = 0;
        } else if self.wires_bare_us == 0 {
            if self.wires.on() && hidden {
                self.wires_bare_us = now_us.max(1);
                self.car_say(String::from(
                    "vr wires: the character is not drawn now: only its hands come, with the wires",
                ));
            }
        } else if !self.wires.on() && !hidden {
            self.wires_bare_us = 0;
        }
    }

    /// (`veh_tool_hands_only`, onlyhands.rs) One hook call: whether only the hands are drawn, for the timer.
    fn alone_now(&mut self, inside: bool, now_us: u64) {
        self.bare_now(inside, now_us);
        let bare = self.wires_bare_us != 0;
        let may = (onlyhands::on() || bare) && !control::gamepad() && !self.third;
        let seen = onlyhands::Seen {
            may,
            tool: self.tool_held || self.key_hand.on() || bare || self.safe.eye().is_some(),
            held: self.tool.eye().is_some(),
            unseen: car::entry_unseen(now_us),
        };
        let on = self.alone.step(&seen, now_us);
        onlyhands::tell(on, now_us);
        let before = now_us.saturating_sub(self.wires_bare_us) < wires::BEFORE_US;
        // (Clothes the hands cannot be told from: then the character stays undrawn, not whole and bent over.)
        wires::show(bare && on && !before && handsonly::hands_alone(), now_us);
        if on != self.alone_on {
            self.alone_on = on;
            self.car_say(alloc::format!(
                "vr tool: veh_tool_hands_only: {} (the slim jim, the phone, a wire or a safe {}; the character is {})",
                if on { "only the hands are drawn from now on" } else { "the body is as body_shown has it again" },
                if seen.tool { "is in the hand" } else { "is away" },
                if seen.unseen { "not drawn at all now" } else { "drawn now" }
            ));
        }
        if self.key_hand.on() || (bare && self.wires_arms) {
            // (Before the door the hands are at the controllers wherever the character is, pose.rs. So at the
            // wires, where it is bent down.)
            pose::free_arms(now_us);
        }
    }

    /// (`key_by_hand`, keyhand.rs) One hook call at a locked door: whether the phone that copies its key is in the
    /// player's own hand. `runs`: the game has the key copied now, by these `signs`; `door`: the
    /// heading towards the door. Whatever is not known leaves all of it to the game.
    fn key_now(
        &mut self,
        runs: bool,
        signs: [bool; 2],
        door: f32,
        thing: Option<(tool::Thing, Vec3)>,
        now_us: u64,
    ) -> bool {
        let phone = thing
            .filter(|(what, _)| *what == tool::Thing::Phone)
            .map(|(_, at)| at);
        let was = self.key_hand.on();
        let may = runs
            && keyhand::on()
            && self.config.arms
            && !control::gamepad()
            && !self.third
            && self.wheel == wheel::Phase::Off
            && !vrmenu::is_open()
            && self.game.takes_key()
            && phoneaim::line(now_us).is_none()
            && (was
                || (self.tool.copies()
                    && keyhand::begins(
                        signs,
                        self.tool.jim(),
                        phone.is_some() && phone::out(now_us),
                    )));
        let ms = now_us / 1000;
        let placed = self.link.read(ms).filter(|p| p.flags & FLAG_POSITION != 0);
        let hand = placed.and_then(|_| self.hands.read(ms)?.pos[1]);
        // (Only as the player holds it: the game's own reading has this push in it.)
        let stick = self.hands.right_stick_held(ms);
        let stick = stick.map_or(0.0, |[x, y]| libm::hypotf(x, y));
        // (Where the eyes go to, not where they are on their way there.)
        let lean = if self.glide.kind() == doorway::Kind::Tool {
            self.glide.lean(&doorway::Axes::WORLD)
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        let seen = keyhand::Seen {
            may: may && placed.is_some(),
            hand,
            head: placed.map_or([0.0; 3], |p| p.pos),
            door,
            dial: self.tool.dial(lean),
            stick: if stick.is_nan() { 0.0 } else { stick },
        };
        // (The view goes to face the door: the hand's ways are seen as from there at once.)
        let yaw = self.tool.hand_faces().unwrap_or(self.hands_yaw);
        let centre = self.center_yaw;
        let (push, line) =
            self.key_hand
                .step(&seen, |v| headset_to_world(v, yaw, 0.0, centre), now_us);
        self.game.key = push;
        let by_hand = self.key_hand.on();
        if by_hand && !was {
            self.car_say(String::from(
                "vr key: key_by_hand: the phone is in the player's own hand now: where it is seen on the door, from a fixed place there, is the right stick",
            ));
        }
        let stuck =
            line.or_else(
                || match phone.filter(|_| runs && !by_hand && self.tool.placed()) {
                    Some(at) => {
                        self.key_follow.see(self.key_stick, at, door);
                        None
                    }
                    None if !runs => self.key_follow.take(),
                    None => None,
                },
            );
        if let Some(line) = stuck {
            self.car_say(line);
        }
        by_hand
    }

    /// (`veh_entry_soon`) How much nearer to the vehicle the view is than the character's eyes at
    /// `eye` (world), both ways in the world's axes. Nothing once that vehicle is gone.
    fn soon_towards(&self, eye: Vec3, busy: bool, now_us: u64) -> Vec3 {
        use viper_rt::engine::{self, Pool};
        let Some((veh, _)) = self
            .soon_veh
            .filter(|(v, slot)| Pool::Vehicles.slot_of(*v) == Some(*slot))
        else {
            return Vec3::new(0.0, 0.0, 0.0);
        };
        // SAFETY: inside the hook; a live vehicle (its pool slot is the one it had at the press).
        let (at, b) = unsafe { (engine::position(veh), engine::basis(veh)) };
        let by = doorway::towards(car::to_frame(b, eye - at), self.glide.since(now_us), busy);
        let by = car::in_frame(b, by);
        if by.is_finite() {
            by
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        }
    }

    /// (`veh_entry_arms`, car.rs `EntryArms`) One hook call: whether the character is getting
    /// into a vehicle, its arms busy with it (control.rs holds the hands off meanwhile, as from
    /// behind: the arms go over to the game's and back by degrees, pose.rs). The enter button is
    /// read on foot only, and the game's task asked ten times a second only after a press.
    fn entry_arms_now(&mut self, now_us: u64) {
        let cfg = self.config;
        (self.game.key, self.game.wires) = (None, None);
        let Some(t) = self.target.filter(|t| {
            (cfg.veh_entry_arms || cfg.veh_entry_unseen)
                && viper_rt::engine::local_ped() == t.ped
                && viper_rt::engine::plausible(t.ped)
        }) else {
            self.entry_arms = car::EntryArms::NEW;
            (self.soon, self.soon_veh) = (doorway::Soon::NEW, None);
            self.way_in.stop();
            self.way_veh = None;
            self.tool = tool::Hold::NEW;
            self.safe = safe::Kneel::NEW;
            self.key_hand = keyhand::Hand::NEW;
            (self.alone, self.alone_on) = (onlyhands::Alone::NEW, false);
            onlyhands::tell(false, now_us);
            (self.wires, self.wires_arms) = (wires::Wires::NEW, false);
            self.wires_ends = wires::Ends::NEW;
            self.wires_seat = false;
            self.wires_bare_us = 0;
            wires::show(false, now_us);
            control::set_busy(false);
            car::set_entry_unseen(false, now_us);
            return;
        };
        let inside = self.car.is_inside();
        if self.entry_arms.asks() {
            // SAFETY: inside the hook; the local player's ped, checked to read as an entity.
            unsafe { pedask::ENTERING.look(t.ped, now_us) };
        }
        self.safe_now(t, inside, now_us);
        // (tool.rs: a key is copied outside of that task, before it or after it.)
        let task = self.entry_arms.asks()
            && (pedask::ENTERING.yes(now_us) || (!inside && self.tool.waits()));
        let sign = if now_us.saturating_sub(self.seat_sign_us) < TRUNK_TOLD_US {
            self.seat_sign_now
        } else {
            (false, false)
        };
        let seen = car::ArmsSeen {
            // (At a safe the same button is the safe's, and a car behind the wall is none to get into.)
            pressed: !inside && !self.safe.on() && control_now(viper::controls::ENTER) >= 0.5,
            inside,
            task,
            // (Run 41) Sitting is the character's own sign (car.rs `SeatSign`), engine on
            // or off, once the task of getting in is over; not known, the time limits end it.
            // (Run 44: nor for the task, where no hotwire can come.)
            settled: sign.0 && (!task || self.seat_sign.quick),
            low: sign.1
                && !car::engine_on()
                && !(self.keyed_veh != 0 && self.keyed_veh == seat_key(self.ride_veh)),
            engine: car::engine_on(),
            upright: sign.0,
            // (Run 43) The player drives already: the game's task, or a head that is not still
            // yet, holds nothing back; only a body still bent or on its way in does.
            drives: inside
                && t.drives
                && self.entry_arms.asks()
                && car::engine_on()
                && now_us.saturating_sub(self.seat_sign_us) < TRUNK_TOLD_US
                && self.seat_sign.clear()
                && self.drives_now(t),
        };
        let busy = self.entry_arms.step(seen, now_us);
        // (`key_by_hand`) The phone is in the player's own hand while the key is copied. (`wires_by_hand`) So are
        // the wires of a hotwire.
        self.wires_now(t, inside, busy, task, now_us);
        let own = self.key_hand.on() || self.wires_arms;
        control::set_busy((busy && cfg.veh_entry_arms && !own) || self.safe.on());
        // (`veh_entry_unseen`) The same time, with the player's own eyes: the character is not
        // drawn (the timer does it, with the game's own alpha; from behind it is seen). Only when
        // it really gets in: the game's task runs for a locked door too (locked.rs).
        let really = self.way_in_now(t, seen.pressed, inside, busy, now_us);
        let leaves = self.third_leaves();
        // (Leaning over to push somebody out it is seen: its arms, from the seat's own eye point.)
        let arms = matches!(
            cfg.body_shown,
            pose::SHOW_HANDS | pose::SHOW_FOREARMS | pose::SHOW_ARMS
        );
        let left = if self.glide.on() {
            self.glide.away()
        } else if self.entry.is_some() {
            f32::INFINITY
        } else {
            self.glide.left()
        };
        let may = (arms, car::engine_on());
        let shown = self.leans.step(busy, inside, may, task, left, now_us);
        let unseen = busy && really && !shown && cfg.veh_entry_unseen && (!self.third || leaves);
        car::set_entry_unseen(unseen, now_us);
        self.alone_now(inside, now_us);
        self.soon_now(seen.pressed, inside, busy, really, now_us);
        // (A note for the timer: nothing is written here.)
        let key = seat_key(self.ride_veh);
        if inside && self.entry_arms.bent_again() {
            self.sat_in.forget(key);
        }
        if let Some((us, end)) = self.entry_arms.take() {
            // Sat there with the engine off and no wires: this vehicle needs none the next time.
            let place = self.seat_sign.told().1.filter(|p| car::seat_sane(*p));
            if let Some(p) = place.filter(|_| {
                end == car::ARMS_SEATED
                    && inside
                    && !car::engine_on()
                    && self.ride == ride::Ride::Other
            }) {
                self.sat_in.learn(key, p);
            }
            if self.entry_arms_lines < 24 {
                self.entry_arms_lines += 1;
                let (head, seat) = self.seat_sign.told();
                let seat = seat.map_or(String::from("no seat's place known"), |p| {
                    alloc::format!("the seat's place ({:.2}, {:.2}, {:.2})", p.x, p.y, p.z)
                });
                let wait = |w: Option<u64>| {
                    w.map_or(String::from("not by then"), |us| {
                        alloc::format!("{:.1} s", us as f32 / 1e6)
                    })
                };
                let [up, task, drove] = self.entry_arms.waits().map(wait);
                self.car_say(alloc::format!(
                    "getting in, counted from the character being in: its head upright after {up}, the game's task of getting in over after {task}, the player driving after {drove}"
                ));
                self.car_say(alloc::format!(
                    "getting in took {:.1} s, from its first sign {} (veh_entry_arms: the arms are the game's own meanwhile; veh_entry_unseen: the character is not drawn); the head at ({:.2}, {:.2}, {:.2}), {seat}, the engine {}",
                    us as f32 / 1e6,
                    car::arms_end_word(end),
                    head.x,
                    head.y,
                    head.z,
                    if car::engine_on() { "on" } else { "off" }
                ));
            }
        }
    }

    /// (`veh_entry_view`) One hook call: the tasks that run in the seat with the engine off are
    /// followed from the getting in until the engine has been on for a moment, and then told in
    /// the log (pedask.rs `SeatWatch`): which of them is a hotwire's is read from those lines.
    fn seat_watch_now(&mut self, t: Target, inside: bool, engine: bool, now_us: u64) {
        if self.seat_in_us == 0 {
            return;
        }
        if engine && self.seat_engine_us == 0 {
            self.seat_engine_us = now_us.max(1);
        }
        let since = now_us.saturating_sub(self.seat_in_us);
        let over = !inside
            || since > SEAT_MOST_US
            || (self.seat_engine_us != 0
                && now_us.saturating_sub(self.seat_engine_us) > SEAT_AFTER_US)
            || !viper_rt::engine::plausible(t.ped);
        if over {
            let engine = match self.seat_engine_us {
                0 => String::from("the engine did not start"),
                e => alloc::format!(
                    "the engine was on {:.1} s after getting in",
                    e.saturating_sub(self.seat_in_us) as f32 / 1e6
                ),
            };
            self.car_say(alloc::format!(
                "vr car: in the seat: {engine} (watched {:.1} s{}) | {}",
                since as f32 / 1e6,
                if inside {
                    ""
                } else {
                    ", until the character was out"
                },
                self.seat_watch.line()
            ));
            self.seat_in_us = 0;
            return;
        }
        if !engine {
            // What else runs in the seat with the engine off (a hotwire's task).
            // SAFETY: inside the hook; the local player's ped (checked by the caller), plausible.
            unsafe { self.tasks_seat.step(t.ped, 40) };
            if self.tasks_seat.passes != self.seat_passes {
                self.seat_passes = self.tasks_seat.passes;
                let mut only = [0u16; pedask::WATCHED];
                let n = self.tasks_seat.only_here(&self.tasks_foot, &mut only);
                for task in &only[..n.min(only.len())] {
                    self.seat_watch.add(*task);
                }
            }
        }
        // SAFETY: as above.
        unsafe {
            self.seat_watch.step(
                t.ped,
                engine,
                (since / 1000).min(u64::from(u32::MAX)) as u32,
            )
        };
    }

    /// (`third_place`) The game's own camera from the character's eyes (world axes, m): it goes
    /// on behind the character or the vehicle while the mod's camera is on the screen. `None`:
    /// not asked for, the weapon wheel is open (the game's camera is on the screen then, and is
    /// ours), or numbers that do not read.
    fn game_cam_from(&self, t: Target) -> Option<Vec3> {
        if !clearway::game()
            || self.wheel != wheel::Phase::Off
            || !viper_rt::engine::plausible(t.ped)
        {
            return None;
        }
        // SAFETY: GET_GAMEPLAY_CAM_COORD takes no arguments and returns a Vec3 (two result
        // slots), as GET_GAMEPLAY_CAM_ROT read at every call; inside the hook. `t.ped` is the
        // local player's ped (checked by the callers), plausible.
        let (cam, at) = unsafe {
            (
                raw::call(&cmd::GET_GAMEPLAY_CAM_COORD, &Args::new(), 2).vec3(),
                viper_rt::engine::position(t.ped),
            )
        };
        let v = cam - at - Vec3::new(0.0, 0.0, t.base.z);
        v.is_finite().then_some(v)
    }

    /// The view from behind as the settings place it (third.rs), with the view's heading
    /// `heading` and the character at `at`: the pivot it hangs from (over the character on foot,
    /// over the vehicle's place seated), from the character's own place, and the view from the
    /// pivot (world axes, m).
    fn third_own(&self, t: Target, heading: f32, at: Vec3) -> (Vec3, Vec3) {
        let cfg = self.config;
        if t.on_foot {
            let pivot = Vec3::new(0.0, 0.0, t.base.z);
            return (
                pivot,
                third::anchor(heading, t.base.z, cfg.third_shape()) - pivot,
            );
        }
        let veh = self.ride_veh;
        let from = if veh != 0 && viper_rt::engine::plausible(veh) {
            // SAFETY: the vehicle the game gave as the player's on this call (`cockpit_frame`),
            // checked to read as an entity.
            unsafe { viper_rt::engine::position(veh) - at }
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        // (Too far for the arm, a ship's wheel, or not the player's vehicle: the view is behind
        // the character's own place then.)
        let from = if from.is_finite() && from.length() < third::VEHICLE_MOST_M {
            from
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        let pivot = from + Vec3::new(0.0, 0.0, cfg.third_veh_height);
        let view =
            third::anchor_vehicle(from, heading, cfg.third_veh_distance, cfg.third_veh_height);
        (pivot, view - pivot)
    }

    /// (`third_place`, `third_walls`) Whether a view from behind for a getting in or out has a
    /// place that is known to be free now: the game's camera reads as one from behind, or the
    /// script's look found room for the settings' place. While none is known yet, no; once it is
    /// known that there is none, no for all of this getting in or out (said in the log once).
    fn entry_place_ok(&mut self, t: Target, now_us: u64) -> bool {
        let seated = !t.on_foot;
        let going = self.entry_view_on;
        let game = self.game_cam_from(t);
        let start = !(going && self.third_src == 1);
        // (The heading the view looks along is made later in the call: the last call's.)
        if game.is_some_and(|v| clearway::sane(v, seated, start, self.place_heading)) {
            return true;
        }
        if let Some(v) = game {
            self.entry_cam.game_bad = Some(v.length());
        }
        if !clearway::on() {
            // (As it was before these settings: the settings' place, whatever is there.)
            return true;
        }
        // (A look that is late, the script stopped for a moment, is not an answer: the view is
        // held, then the player's own eyes until one comes. Only "no way has room" ends it.)
        let waited = (self.third_lost_us != 0).then(|| now_us.saturating_sub(self.third_lost_us));
        match clearway::verdict(clearway::room(now_us), seated, going, waited) {
            clearway::Verdict::Free => true,
            clearway::Verdict::Wait => false,
            clearway::Verdict::NoRoom => {
                self.entry_no_room = true;
                self.entry_cam.no_room = true;
                self.car_say(String::from(
                    "vr car: veh_entry_view: no free place for a view from behind here (the game's camera does not read as one behind the view, and the mod's look found no room behind or to the sides): this one is seen with the player's own eyes",
                ));
                false
            }
        }
    }

    /// (`veh_entry_view = "third"`) One hook call of the part at the door (car.rs `EntryDoor`):
    /// the enter button, the vehicle nearest at its press and that vehicle's doors, whether the
    /// character moves without the stick, and the game's on-foot task. The vehicles are gone
    /// through once a press (not at every call); its doors are asked only from the press until
    /// the character is in or it is given up.
    fn entry_door_now(
        &mut self,
        set: bool,
        t: Target,
        inside: bool,
        busy: bool,
        now_us: u64,
    ) -> bool {
        use viper_rt::engine::{self, Pool};
        let mut seen = car::DoorSeen {
            pressed: false,
            inside,
            near: None,
            door: 0.0,
            stick: 0.0,
            speed: 0.0,
            task_gone: false,
            entering: false,
            busy,
        };
        if !set || !engine::plausible(t.ped) {
            self.door_veh = None;
            return self.entry_door.step(false, seen, now_us);
        }
        seen.pressed = control_now(viper::controls::ENTER) >= 0.5;
        // SAFETY: inside the hook; the local player's ped (checked by the caller), plausible.
        let at = unsafe { engine::position(t.ped) };
        let press = self.entry_door.press_now(seen.pressed, inside);
        if press {
            // A new press on foot: the nearest vehicle, and a new page for the log.
            self.door_veh = nearest_vehicle(at, car::DOOR_NEAR_M);
            self.entry_log = EntryLog {
                press_us: now_us.max(1),
                near: self.door_veh.is_some(),
                ..EntryLog::NEW
            };
            self.tasks_door = pedask::Sweep::NEW;
        }
        if let Some((veh, _)) = self.door_veh.filter(|(veh, slot)| {
            (press || self.entry_door.watches()) && Pool::Vehicles.slot_of(*veh) == Some(*slot)
        }) {
            // SAFETY: a live vehicle (its pool slot is the one it had at the press).
            let vp = unsafe { engine::position(veh) };
            let d = (at - vp).length();
            seen.near = d.is_finite().then_some(d);
            // SAFETY: as above.
            seen.door = unsafe { doors_open(veh) };
            let (x, y) = stick_now();
            let stick = libm::sqrtf(x * x + y * y);
            seen.stick = if stick.is_finite() { stick } else { 1.0 };
            // SAFETY: as above.
            seen.speed = unsafe { engine::velocity(t.ped) }
                .map(|v| libm::sqrtf(v.x * v.x + v.y * v.y))
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            seen.task_gone = !inside && pedask::ROAMING.just_no();
            // SAFETY: as above. (Asked at every call from the press until in or given up.)
            seen.entering = !inside && unsafe { pedask::ENTERING.now(t.ped, now_us) } == Some(true);
            if seen.task_gone && self.entry_log.task_gone_us == 0 {
                self.entry_log.task_gone_us = now_us.max(1);
            }
        } else {
            // (Gone, or nothing is going on: not looked at again.)
            self.door_veh = None;
        }
        let on = self.entry_door.step(true, seen, now_us);
        if on && !inside {
            // What runs at the door, for the log (40 of the 800 a call: all in under a second).
            // SAFETY: as above.
            unsafe { self.tasks_door.step(t.ped, 40) };
        } else if !self.entry_door.watches()
            && !inside
            && t.on_foot
            && self.tasks_foot.passes < FOOT_SWEEPS
            && pedask::ROAMING.yes(now_us)
        {
            // What runs on foot as always, to tell it from that (8 a call, a few times a session).
            // SAFETY: as above.
            unsafe { self.tasks_foot.step(t.ped, 8) };
        }
        if let Some(times) = self.entry_door.take() {
            self.entry_log.door = Some(times);
        }
        on
    }

    /// The log's line of one getting in, when the view is the player's own again: how long after
    /// the press the first sign came and which, when the character was in, when the view came
    /// back, when the on-foot task went, and the tasks that ran at the door only. Once for each.
    fn entry_told(&mut self, now_us: u64) {
        let log = core::mem::replace(&mut self.entry_log, EntryLog::NEW);
        if log.door.is_none() && log.in_us == 0 {
            // (A getting out: no line, and its view's place is not the next getting in's.)
            self.entry_cam = EntryCam::NEW;
            return;
        }
        let ms = |us: u64| us.saturating_sub(log.press_us) / 1000;
        let mut line = String::from("vr car: entry: ");
        if log.press_us == 0 {
            line += "no press of the enter button was seen on foot";
        } else if let Some(d) = log.door {
            line += &alloc::format!(
                "first sign {} ms after the press ({}), {} +{} ms",
                ms(d.first_us),
                car::sign_word(d.why),
                car::end_word(d.end),
                ms(d.end_us)
            );
        } else {
            line += &alloc::format!(
                "no sign at the door after the press ({})",
                if log.near {
                    "a vehicle was near"
                } else {
                    "no vehicle within 8 m of it"
                }
            );
        }
        if log.press_us != 0 {
            if log.in_us != 0 && log.door.is_none_or(|d| d.end != car::END_IN) {
                line += &alloc::format!(", in the vehicle +{} ms", ms(log.in_us));
            }
            line += &alloc::format!(", the view back +{} ms", ms(now_us));
            line += &match log.task_gone_us {
                0 => String::from(" | on-foot task 14 never seen gone at the door"),
                t => alloc::format!(" | on-foot task 14 gone +{} ms", ms(t)),
            };
        }
        let mut only = [0u16; 24];
        let n = self.tasks_door.only_here(&self.tasks_foot, &mut only);
        line += " | tasks on at the door and not on foot before:";
        for task in &only[..n.min(only.len())] {
            line += &alloc::format!(" {task}");
        }
        line += &alloc::format!(
            " ({n}; asked {} times at the door, {} on foot)",
            self.tasks_door.passes,
            self.tasks_foot.passes
        );
        let n = self.tasks_seat.only_here(&self.tasks_foot, &mut only);
        line += " | in the seat with the engine off:";
        for task in &only[..n.min(only.len())] {
            line += &alloc::format!(" {task}");
        }
        line += &alloc::format!(" ({n}; asked {} times)", self.tasks_seat.passes);
        line += &core::mem::replace(&mut self.entry_cam, EntryCam::NEW).line();
        self.car_say(line);
    }

    /// (`attach_smooth`) Nothing is between the camera's place and the picture's.
    fn eye_forget(&mut self) {
        self.eye_at = None;
        self.attach_rest = Vec3::new(0.0, 0.0, 0.0);
    }

    /// (`attach_smooth`) `attach_rest` in world axes, for the viewport.
    fn rest_world(&self, t: Target) -> Vec3 {
        let zero = Vec3::new(0.0, 0.0, 0.0);
        if self.attach_rest == zero || !viper_rt::engine::plausible(t.ped) {
            return zero;
        }
        // SAFETY: `t.ped` is the live local player ped (checked by the callers).
        let w = car::in_frame(unsafe { viper_rt::engine::basis(t.ped) }, self.attach_rest);
        if w.is_finite() && w.length() < 1.5 {
            w
        } else {
            zero
        }
    }

    /// On foot, on the way into a vehicle: the game's task for it runs (asked by `entry_arms`
    /// after the press), or the character is no longer drawn for it.
    fn to_vehicle(&self, now_us: u64) -> bool {
        pedask::ENTERING.yes(now_us) || car::entry_unseen(now_us)
    }

    /// (jumps.rs) The end of a hook call: the parts of the view's place are added to this call's
    /// sample, and it is held against the one before. On foot with the camera attached only
    /// (placed in the world at every call, `head_move = "coord"`, its place is another sum).
    fn jump_seen(&mut self, now_us: u64) {
        use viper_rt::engine;
        let target = self.target.filter(|t| {
            t.on_foot
                && self.config.head_move != HeadMove::Coord
                && engine::local_ped() == t.ped
                && engine::plausible(t.ped)
        });
        let (Some(t), Some(a)) = (target, self.applied_off) else {
            if target.is_none() {
                self.eye_forget();
            }
            jumps::see(None);
            return;
        };
        // SAFETY: inside the hook; the local player's ped (just checked), plausible.
        let (at, [r, f, u], vel) = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::velocity(t.ped),
            )
        };
        let mut s = self.jump;
        s.ped = at;
        s.vel = vel
            .filter(|v| v.is_finite())
            .unwrap_or(Vec3::new(0.0, 0.0, 0.0));
        s.heading = heading_of(Vec3::new(f.x, f.y, 0.0));
        s.attach = a;
        s.attach_w = r * a.x + f * a.y + u * a.z;
        let o = viewport::offset();
        s.offset = Vec3::new(o[0], o[1], o[2]);
        s.wall = self.wall.now() + self.ground_by;
        for (on, bit) in [
            (o != [0.0; 3], jumps::F_OFFSET_ON),
            (self.car_following, jumps::F_FOLLOWING),
            (body::holds_head(now_us), jumps::F_BODY_HELD),
            (
                roomstep::walking_now() || self.follow_room.walking(now_us),
                jumps::F_ROOM_WALK,
            ),
            // (From the press on: the game moves the character before its task is seen to run.)
            (
                self.entry_arms.asks() || self.to_vehicle(now_us),
                jumps::F_ENTERING,
            ),
        ] {
            if on {
                s.flags |= bit;
            }
        }
        jumps::see(Some(s));
    }

    /// (doorway.rs) Whether the picture can have a place of its own now.
    fn glide_may(&self, t: Target) -> bool {
        let cfg = &self.config;
        cfg.head_position
            && cfg.camera_lead
            && cfg.veh_cockpit
            && !cfg.larpvr_view
            && !self.third
            && self.verify.ok()
            && self.wheel == wheel::Phase::Off
            && !(t.on_foot && cfg.head_move == HeadMove::Coord)
            && viper_rt::engine::plausible(t.ped)
    }

    /// (`veh_entry_path`) Getting in, the view goes its own way from the door on.
    fn glide_in(&self) -> bool {
        let cfg = &self.config;
        cfg.veh_entry_path && cfg.veh_entry_unseen && cfg.veh_calm_entry && !self.third
    }

    /// (`veh_exit_unseen`, doorway.rs `Leave`) One hook call: whether the character gets out of a
    /// car by the player's button, and is not drawn for it. As it begins to move, the view's
    /// heading is put facing out of its door, once.
    fn leave_now(&mut self, now_us: u64) {
        use viper_rt::engine;
        let inside = self.car.is_inside();
        let veh = if inside { self.ride_veh } else { 0 };
        let may = self.target.filter(|t| {
            self.config.exits_unseen() && engine::local_ped() == t.ped && self.glide_may(*t)
        });
        let pressed = inside && may.is_some() && control_now(viper::controls::ENTER) >= 0.5;
        let mut seen = doorway::LeaveSeen {
            set: may.is_some(),
            pressed,
            veh,
            ..doorway::LeaveSeen::NONE
        };
        let mut facing = None;
        let asks = self.leave.asks(pressed) && (!inside || engine::plausible(veh));
        if let Some(t) = may.filter(|_| asks) {
            // SAFETY: inside the hook; the live local player ped and the vehicle the game gave as
            // its own on this call (`cockpit_frame`), both plausible.
            let (at, b, vel) = unsafe {
                (
                    engine::position(t.ped),
                    engine::basis(t.ped),
                    engine::velocity(t.ped),
                )
            };
            seen.speed = vel.map_or(0.0, |v| v.length());
            let head = self.last_head.map(|h| at + car::in_frame(b, h));
            let fallen = self.follower.fallen(LEAVE_FALL_STREAK);
            if inside {
                // SAFETY: as above.
                let (vp, vb) = unsafe { (engine::position(veh), engine::basis(veh)) };
                seen.root = car::to_frame(vb, at - vp);
                seen.head = head.map(|h| car::to_frame(vb, h - vp));
                seen.turn = wrap_angle(car::heading(b) - car::heading(vb));
                // SAFETY: as above.
                let (out, moves) = unsafe {
                    (
                        exit_side(t.ped, veh, self.ride, true, false),
                        engine::velocity(veh).map_or(0.0, |v| v.length()),
                    )
                };
                // (Seated, the character's own speed may read 0.)
                seen.speed = seen.speed.max(moves);
                seen.fits = out.is_ok();
                facing = out.ok().map(|out| wrap_angle(out - car::heading(vb)));
                seen.bad = fallen;
            } else {
                seen.root = at;
                seen.head = head;
                seen.bad = fallen
                    || pedask::SWIMMING.yes(now_us)
                    || ride::chute(now_us)
                    || lying_down(t.ped, true, now_us);
                seen.entering = car::entry_unseen(now_us)
                    || (!self.config.veh_entry_unseen && self.entry_arms.asks());
                let (x, y) = stick_now();
                seen.stick = libm::hypotf(x, y) > 0.5;
                // SAFETY: as above. 14: see `pedask::ROAMING`.
                seen.roams = unsafe { pedask::task_active(t.ped, 14) };
            }
        }
        let was = self.leave.going();
        self.leave.step(seen, now_us);
        if !self.leave.going() {
            self.left_facing = None;
        } else if let Some(off) = facing.filter(|_| !was) {
            self.car_say(alloc::format!(
                "vr car: veh_exit_unseen: the character gets out: the view turns to face out of its door ({:.0} deg, once; veh_exit_turn = {:.2})",
                wrap_angle(off - self.car_off).to_degrees(),
                self.config.veh_exit_turn
            ));
            if self.config.veh_exit_turn > 0.0 {
                self.face
                    .begin(wrap_angle(off - self.car_off), self.config.veh_exit_turn);
            } else {
                self.car_off = off;
            }
        }
        // (Over at this call: whether the view is at its place is known once `glide_view` was asked. Run 54:
        // the character was drawn for one picture, 36 ms, and then not again.)
        let mut ends = false;
        if let Some((end, us)) = self.leave.take() {
            ends = end.calm() && self.glide.kind() == doorway::Kind::Out;
            if !inside {
                self.exit_done_for = self.car.outs;
                // (Run 61: out again 4.5 s after the button, the view began to get in once more for one call,
                // and the character was drawn with 95 cm to go.)
                self.entry_stale = true;
            }
            self.leave_end = Some(end);
            if !end.calm() {
                self.face.stop();
            }
            self.car_say(alloc::format!(
                "vr car: veh_exit_unseen: over after {} ms: {}",
                us / 1000,
                end.word()
            ));
        }
        // (`veh_tool_hands_only`: its hands are seen, and nothing else of it.)
        let bare = self.config.veh_tool_view == tool::BARE
            && !(self.alone_on && handsonly::hands_alone())
            && self.tool.shows()
            && self.glide.kind() == doorway::Kind::Tool;
        // (Getting in: hidden once, from the first sign until the view is there and the hands hold the wheel.)
        let wheel = self.config.veh_hands_hold
            && self.config.arms_in_vehicle
            && self.ride == ride::Ride::Other
            && self.target.is_some_and(|t| t.drives);
        let left = match self.glide.kind() {
            _ if self.leans.shown() => 0.0,
            doorway::Kind::Back => self.glide.left(),
            doorway::Kind::In => self.glide.away(),
            _ => 0.0,
        };
        let busy = car::entry_unseen(now_us) || self.leave.hides();
        let hands = !wheel || self.leans.shown() || rim::held(now_us) == [true; 2];
        let unseen = self.entry_unseen.step(busy, inside, left, hands, now_us);
        let on_way = if inside {
            unseen
        } else {
            self.glide.hides(now_us)
        };
        let hides = self.leave.hides() || on_way || bare || ends;
        doorway::set_last_way(!self.leave.hides());
        doorway::set_unseen(hides && !self.third, now_us);
    }

    /// (`veh_out_dark`, outdark.rs) One hook call: whether the picture is to be black now, for the host.
    fn dark_now(&mut self, now_us: u64) {
        use viper_rt::engine;
        let veh = self.ride_veh;
        let inside = self.car.is_inside();
        let here = self
            .target
            .filter(|t| engine::local_ped() == t.ped && engine::plausible(t.ped))
            .filter(|_| !inside || engine::plausible(veh));
        let mut seen = outdark::Seen {
            set: self.config.veh_out_dark
                && here.is_some()
                && !self.third
                && !self.config.larpvr_view
                && self.wheel == wheel::Phase::Off
                && !vrmenu::on_screen()
                && !(inside && self.ride == ride::Ride::Flying)
                && self.game.takes_dark(),
            inside,
            ..outdark::Seen::NONE
        };
        if let Some(t) = here.filter(|_| seen.set) {
            // SAFETY: inside the hook; the live local player ped (just checked).
            let (at, b) = unsafe { (engine::position(t.ped), engine::basis(t.ped)) };
            let mps = |v: Option<Vec3>| v.map_or(f32::NAN, |v| v.length());
            seen.height = at.z;
            if inside {
                // SAFETY: the vehicle the game gave as the player's on this call (`cockpit_frame`).
                let (vp, vb, v) = unsafe {
                    (
                        engine::position(veh),
                        engine::basis(veh),
                        engine::velocity(veh),
                    )
                };
                seen.up = vb[2].z;
                seen.speed = mps(v);
                seen.root = car::to_frame(vb, at - vp);
                seen.pressed = control_now(viper::controls::ENTER) >= 0.5;
                seen.leaves = self.car.seat_pending();
            } else {
                // SAFETY: as above.
                seen.speed = mps(unsafe { engine::velocity(t.ped) });
                seen.free = pedask::SWIMMING.yes(now_us) || ride::chute(now_us);
                seen.fallen = self.follower.fallen(ARMS_FALL_STREAK) || lead::lying(b[2].z);
                seen.stands = !seen.fallen && self.last_head.is_some_and(|h| h.z > DARK_STANDS_M);
                let (x, y) = stick_now();
                seen.stick = libm::hypotf(x, y) > 0.5;
                seen.shoots = control_now(viper::controls::AIM) >= AIM_HELD
                    || control_now(viper::controls::ATTACK) >= AIM_HELD;
            }
        }
        let was = self.dark.on();
        self.dark.step(seen, now_us);
        viewport::set_dark(self.dark.on(), now_us);
        if (self.dark.on() || self.dark.lit()) && !inside {
            // Nor is the head followed when the light is back (it would be for 2.5 s after getting out).
            self.exit_done_for = self.car.outs;
        }
        if let Some((end, us)) = self.dark.take() {
            let (up, down) = self.dark.climb(seen.height);
            self.car_say(alloc::format!(
                "vr car: veh_out_dark: the light comes back after {:.1} s: {} (it climbed {:.2} m and came down {:.2} m from there)",
                us as f32 / 1e6,
                end.word(),
                up,
                down
            ));
        }
        if self.dark.on() && !was {
            self.car_say(alloc::format!(
                "vr car: veh_out_dark: the picture goes black: {} (its up at {:.2}, {:.1} m/s)",
                self.dark.why().word(),
                seen.up,
                seen.speed
            ));
        }
    }

    /// (doorway.rs) One hook call: the picture's place from where the camera is attached (world
    /// axes). `own`: as the rest of the mod has it, of which `lean` is the headset's part. While
    /// the character gets in or out undrawn the view goes its own way instead, and what is left
    /// between the two afterwards goes away by degrees. The headset's movement is on it in full at
    /// every call. `way`: the heading and pitch the room is turned by.
    fn glide_view(
        &mut self,
        now_us: u64,
        t: Target,
        own: Vec3,
        lean: Option<Vec3>,
        way: (f32, f32),
        placed: Option<Pose>,
    ) -> Vec3 {
        use doorway::{Axes, Kind};
        use viper_rt::engine;
        self.glide_from = None;
        self.height_from = None;
        self.held_eye = None;
        let end = self.leave_end.take();
        let busy = car::entry_unseen(now_us);
        self.entry_stale &= busy && !self.car.is_inside();
        let busy = busy && !self.entry_stale;
        let Some(a) = self.applied_off.filter(|_| self.glide_may(t)) else {
            self.glide.forget();
            return own;
        };
        if self.glide.stale(now_us) {
            self.glide.forget();
        }
        let goes_in = self.glide_in();
        // (`veh_entry_soon`) The button went down by a vehicle: on its way already.
        let soon = goes_in && self.soon.on();
        // (`veh_tool_view`) Held before the slim jim, or the phone, at a locked door.
        // (`safe_view`) Or before the hands at a safe.
        let tool = self.tool.eye().or(self.safe.eye());
        if self.glide.kind() == Kind::Off
            && !self.leave.going()
            && !(goes_in && (busy || soon))
            && tool.is_none()
        {
            self.at_door = doorway::AtDoor::NEW;
            return own;
        }
        // SAFETY: inside the hook; the live local player ped (checked by the callers), plausible.
        let (at, b, speed) = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::velocity(t.ped).map_or(0.0, |v| v.length()),
            )
        };
        let cam = at + car::in_frame(b, a);
        let veh = self.ride_veh;
        let inside = self.car.is_inside() && engine::plausible(veh);
        let mut moves = speed;
        let ax = if inside {
            // SAFETY: as above; the vehicle the game gave as the player's on this call.
            unsafe {
                moves = moves.max(engine::velocity(veh).map_or(0.0, |v| v.length()));
                Axes {
                    id: veh,
                    at: engine::position(veh),
                    b: engine::basis(veh),
                }
            }
        } else {
            Axes::WORLD
        };
        self.glide.frame(ax);
        // (A place from where the camera was when this call was made holds only while it stands.)
        let stands = moves < GLIDE_STANDS_MPS;
        // It begins, where the picture is.
        let door = self
            .at_door
            .step(goes_in && busy && !inside, at, speed, now_us)
            || (!inside && (soon || (goes_in && busy)) && self.soon_veh.is_some());
        let kind = self.glide.kind();
        let begins = if self.leave.going() {
            (kind != Kind::Out).then_some(Kind::Out)
        } else if goes_in
            && (door || (busy && kind == Kind::Tool) || (inside && busy && self.entry.is_some()))
        {
            (kind != Kind::In).then_some(Kind::In)
        } else if tool.is_some() && !inside {
            (kind != Kind::Tool).then_some(Kind::Tool)
        } else {
            None
        };
        let zero = Vec3::new(0.0, 0.0, 0.0);
        if let Some(new) = begins {
            let view = if self.glide.on() {
                self.glide.view()
            } else {
                cam + own + self.glide.rest(now_us)
            };
            self.glide
                .begin(new, view, lean.unwrap_or(zero), at, ax, now_us);
            self.way_lead = entryway::Lead::NEW;
            self.way_lean = None;
        }
        // (The headset's movement at the call it ends with too.)
        self.glide.beside(cam + own - lean.unwrap_or(zero), now_us);
        if self.glide.on() {
            let scale = if t.on_foot { self.scales().0 } else { 1.0 };
            let centre = self.center_yaw;
            self.glide.head(
                placed.map(|p| p.pos),
                |d| headset_to_world(d, way.0, way.1, centre) * scale,
                lean,
            );
        }
        let goes = match self.glide.kind() {
            Kind::In => {
                goes_in
                    && if inside {
                        self.entry.is_some()
                    } else {
                        busy || soon
                    }
            }
            Kind::Out => self.leave.going(),
            Kind::Tool => tool.is_some() && !inside,
            _ => false,
        };
        if self.glide.on() && !goes {
            let out = self.glide.kind() == Kind::Out;
            let was = match self.glide.kind() {
                Kind::Out => "getting out",
                Kind::Tool => "at a locked door, or a safe",
                _ => "getting in",
            };
            let calm = end.is_none_or(doorway::End::calm);
            let (x, y) = stick_now();
            let walks = !out && !inside && libm::sqrtf(x * x + y * y) >= AIM_HELD;
            let quick = !calm || walks;
            // (Given up on foot: the character is there again at once, behind the view.)
            let hide = calm && (out || inside);
            let told = self.glide.release(cam + own, quick, hide, now_us);
            if end == Some(doorway::End::Walks) {
                self.glide.follow();
            }
            self.car_say(alloc::format!(
                "vr car: {was}: the view went by itself: {} movement{}, {:.0} cm in {} ms, at most {:.2} m/s and {:.1} m/s2 (the character itself: up to {:.1} m/s); {:.0} cm left to the mod's own view, which goes at {:.2} m/s itself; {} pictures held at their place so far",
                told.moves,
                if told.moves == 1 { "" } else { "s" },
                told.path * 100.0,
                told.us / 1000,
                told.speed,
                told.accel,
                told.root_speed,
                self.glide.left() * 100.0,
                self.glide.other_speed(),
                viewport::held()
            ));
        }
        if !self.glide.on() {
            if self.glide.kind() == Kind::Back && stands {
                self.glide_from = Some(cam);
            }
            self.glide.pace(speed);
            let out = own + self.glide.rest(now_us);
            if self.wires_arms {
                self.held_eye = Some((a + car::to_frame(b, out), now_us));
            }
            return out;
        }
        if busy {
            self.glide.busy(now_us);
        }
        let walks = self.glide.kind() == Kind::In
            && !inside
            && self.soon_veh.is_some()
            && !self.way_lead.goes()
            && self.glide.walk_with(at, speed, now_us);
        let eye = match self.glide.kind() {
            Kind::Out => {
                // (The eyes of a character that stands, a little ahead of it; the last
                // centimetres are the mod's own view's.)
                let up = self.config.offset_for(false).z;
                let stand = turn(way.0, Vec3::new(0.0, 0.1, up));
                self.glide.eye_out(at, stand)
            }
            Kind::Tool => tool.unwrap_or(cam),
            _ if inside => match self.opening.filter(|o| o.0 == seat_key(veh)) {
                Some((_, o, _)) => {
                    let (q, root) = (self.glide.eye(&ax).0, ax.to(at));
                    let sure = self.entry.is_none_or(|e| !e.climbs)
                        || root.x.abs() < CAR_SEAT_MOST_M
                        || self.seat_roots.of(ride::model(veh)).is_some();
                    let hurry = self.way_lead.step(true, true, root, q, self.entry_goal);
                    self.glide.hurry(hurry);
                    o.way(q, self.entry_goal, sure, true)
                }
                None => self.glide.under_roof(self.entry_goal),
            },
            _ => {
                // (The world's axes: on foot.)
                let eye = self.glide.eye_in(at);
                let eye = eye + self.soon_towards(eye, busy, now_us);
                self.by_the_door(at, eye, busy)
            }
        };
        let still = inside || walks || self.way_lead.goes() || self.glide.kind() == Kind::Tool;
        self.glide
            .step(eye, if still { 0.0 } else { speed }, at, now_us);
        let mut out = self.glide.view() - cam;
        let far = out.length();
        if !out.is_finite() {
            self.glide.forget();
            return own;
        }
        // (Further the viewport does not move a picture: it would jump back to the camera.)
        if far > GLIDE_MOST_M {
            out = out * (GLIDE_MOST_M / far);
            self.glide.put(cam + out);
        }
        if stands {
            self.glide_from = Some(cam);
        }
        if self.glide.kind() == Kind::Tool || self.wires_arms {
            self.held_eye = Some((a + car::to_frame(b, out), now_us));
        }
        out
    }

    /// (entryway.rs `Opening`) Getting in, on foot yet: where the view goes on its way to `eye`, so that it
    /// goes in through the door and not over the roof. `root`: the character's place (both world).
    fn by_the_door(&mut self, root: Vec3, eye: Vec3, busy: bool) -> Vec3 {
        use viper_rt::engine::{self, Pool};
        let Some((veh, _)) = self
            .soon_veh
            .or(self.way_veh)
            .filter(|(v, slot)| Pool::Vehicles.slot_of(*v) == Some(*slot))
        else {
            return eye;
        };
        // SAFETY: inside the hook; a live vehicle (its pool slot is the one it had at the press).
        let (at, b) = unsafe { (engine::position(veh), engine::basis(veh)) };
        let key = seat_key(veh);
        // (Once for each, again once the home thread has read its box, and as it stands at the open door.)
        let opened = busy && self.way_in.opened();
        let has = self.opening.filter(|o| o.0 == key);
        let near = self.cars_near.iter().flatten().find(|c| c.veh.0 == veh);
        let knows = match near {
            Some(_) if opened => 2,
            Some(_) => 1,
            None => 0,
        };
        if has.is_none_or(|o| o.2 < knows) {
            let (lo, hi) = near.map_or((whichcar::CAR_LO, whichcar::CAR_HI), |c| (c.lo, c.hi));
            if near.is_some() {
                self.seat_hold.see_box(key, hi.z);
            }
            let model = ride::model(veh);
            let near = near.copied();
            self.seat_kept(veh);
            // (With what this car's own wheel adds, as it will be in the seat.)
            let (forward, up) = self.config.eye_offset_for(false);
            let sat = self.seat_known(veh).or(self.sat_in.of(key));
            let sat = lead::eye_point(sat.unwrap_or(car::SEAT_USUAL), forward, up);
            let seat = self.seat_roots.of(model).map(|r| r + sat);
            let stands = car::to_frame(b, root - at);
            let door = entryway::Opening::of(lo, hi, stands, seat);
            self.opening = door.map(|o| (key, o, knows));
            let lean = self.glide.lean(&doorway::Axes { id: veh, at, b });
            if let Some(o) = door {
                self.car_say(alloc::format!(
                    "vr car: getting in: the view goes down to {:.2} m beside the car ({:.2} m from its middle line) and in by the door, {:.2} m ahead of the car's middle: the seat's eyes are {} (the box of the vehicle {}: its top at {:.2} m); the player's own head is ({:.2}, {:.2}, {:.2}) m from where the view counts it from (right, ahead, up of the car)",
                    o.seat.z,
                    o.beside,
                    o.seat.y,
                    if o.known {
                        "known from an earlier ride in this model"
                    } else {
                        "reckoned from the top of its box"
                    },
                    if near.is_some() { "read" } else { "not read yet, a usual one" },
                    hi.z,
                    lean.x,
                    lean.y,
                    lean.z
                ));
            }
        }
        let Some((_, o, _)) = self.opening else {
            return eye;
        };
        let axes = doorway::Axes { id: veh, at, b };
        let (q, eye) = (self.glide.eye(&axes).0, axes.to(eye));
        // (`Lead`) The door opens: into the seat by itself, as fast as the character's own way there asks for.
        let Some(seat) = o.place(q) else {
            return axes.from(o.way(q, eye, false, busy));
        };
        let free = self.way_in.free();
        let own = self
            .way_lean
            .filter(|_| self.way_lead.goes())
            .unwrap_or(Vec3::new(0.0, 0.0, 0.0));
        let hurry = self
            .way_lead
            .step(opened, free, axes.to(root), q + own, seat);
        self.glide.hurry(hurry);
        if self.way_lead.goes() {
            let lean = *self.way_lean.get_or_insert(self.glide.lean(&axes));
            return axes.from(o.way_of(q, lean, seat, busy));
        }
        self.way_lean = None;
        let mut to = o.way(q, eye, false, busy);
        if !opened {
            // (Not forward along the side yet: the door is still to swing out there.)
            to.y = eye.y;
        }
        axes.from(to)
    }

    /// Behind the character, inside a vehicle now that is not seen from behind: the view is to be its own.
    fn third_leaves(&self) -> bool {
        let inside = self.car.is_inside() || self.target.is_some_and(|t| !t.on_foot);
        self.third && !self.config.veh_third && !self.entry_view_on && inside
    }

    /// (doorway.rs) After the picture's offset was given: where it counts from.
    fn hold_offset(&self) {
        if let Some(c) = self.glide_from {
            viewport::set_offset_from([c.x, c.y, c.z]);
        } else if let Some(z) = self.height_from {
            viewport::set_offset_height(z);
        }
    }

    /// (`veh_exit_out`) The heading that faces away from the vehicle just left, on the
    /// character's side of it (car.rs `exit_outward`), or why the view is left as it was.
    fn exit_heading(&self, now_us: u64) -> core::result::Result<f32, &'static str> {
        use viper_rt::engine::{self, Pool};
        let Some(t) = self
            .target
            .filter(|t| engine::local_ped() == t.ped && engine::plausible(t.ped))
        else {
            return Err("no player");
        };
        let Some((veh, slot, kind, _)) = self
            .left_veh
            .filter(|l| now_us.saturating_sub(l.3) < EXIT_FRESH_US)
        else {
            return Err("the vehicle that was left is not known");
        };
        if Pool::Vehicles.slot_of(veh) != Some(slot) {
            return Err("the vehicle is gone");
        }
        let asked = |at: u64| at != 0 && now_us.saturating_sub(at) < EXIT_ASKED_US;
        let asked = self.leave.going() || asked(self.door_us) || asked(self.exit_press_us);
        let fallen = self.follower.fallen(ARMS_FALL_STREAK);
        // SAFETY: inside the hook; a live vehicle (its pool slot is the one it had) and the
        // local player's ped.
        unsafe { exit_side(t.ped, veh, kind, asked, fallen) }
    }

    /// One hook call: whether the view is from behind the character (`camera = "third"`, on foot)
    /// or the vehicle (`veh_camera = "third"`, seated), with all it needs: the camera attached to
    /// the character, and the picture's frames known to be the camera's (lead.rs), where the arm
    /// goes. Else it is the first-person one. Getting in or out with both, it stays on.
    /// Once behind, a check that stops passing takes the view back only if it goes on failing
    /// (`third::held`); the arm still goes on no frame of another field of view meanwhile.
    fn third_decide(&mut self, now_us: u64) {
        use third::{State, Why};
        let cfg = self.config;
        let entry = self.entry_view_now(now_us);
        self.entry_arms_now(now_us);
        let waits = self.door_cut.step(
            self.third_leaves(),
            car::entry_unseen(now_us),
            UNDRAWN.load(Ordering::Relaxed),
            now_us,
        );
        if let Some(t) = self.target.as_mut().filter(|_| waits) {
            // (Behind it as on foot until then, and not further off behind the vehicle for a picture.)
            t.on_foot = true;
        }
        let inside = self.car.is_inside();
        let was = self.third;
        let state = if !cfg.third && !cfg.veh_third && !entry {
            State::Off
        } else {
            match self.target {
                Some(t) if viper_rt::engine::local_ped() == t.ped => {
                    // (The timer's word comes a call after the character is in.)
                    let on_foot = t.on_foot && (cfg.veh_third || !inside);
                    if !third::wanted(cfg.third, cfg.veh_third, on_foot) && !entry && !waits {
                        State::Off
                    } else if cfg.larpvr_view {
                        State::Not(Why::LarpVr)
                    } else if !cfg.camera_lead || !cfg.head_position {
                        State::Not(Why::Settings)
                    } else if t.on_foot && cfg.head_move == HeadMove::Coord {
                        // (In a vehicle the camera is attached whatever head_move says.)
                        State::Not(Why::Placed)
                    } else if !viewport::hooked() {
                        State::Not(Why::NoHook)
                    } else if self.verify.ok()
                        || (self.third && third::held(false, &mut self.third_failing_us, now_us))
                    {
                        if self.verify.ok() {
                            self.third_failing_us = 0;
                        }
                        State::On
                    } else {
                        State::Not(Why::Unchecked)
                    }
                }
                _ => State::Not(Why::NoPed),
            }
        };
        self.third_set(state, now_us);
        // From behind to the character's own eyes at a vehicle: a cut, which the host dims (blink.rs).
        if was && !self.third && (inside || (cfg.veh_third && !cfg.third)) {
            self.cut_us = now_us;
            if cfg.veh_third_dim {
                car::start_fade(now_us);
            }
        }
    }

    /// The camera for the view from behind (third.rs): attached to the character once, over its
    /// middle at the height of the settings' eye point, and left there (each new attachment smears
    /// a picture). The view itself is taken out on the viewport ([`Self::third_tick`]).
    fn third_camera(&mut self, cam: Camera, t: Target, now_us: u64) {
        // Nothing follows the head bone meanwhile: all of it is taken anew back in first person.
        // (Nor does a getting in go on: back in first person the view is where the head is.)
        self.entry = None;
        self.entry_eye = None;
        self.glide.forget();
        self.eye.forget();
        self.duck.forget();
        self.eye_head = None;
        self.car_following = false;
        self.car_follow_eye = None;
        self.ducking = false;
        self.entry_hides = car::EntryHide::NEW;
        car::set_entry_hide(false, now_us);
        self.follow_us = now_us;
        self.crouch = pose::Crouch::NEW;
        pose::set_crouched(false);
        let off = Vec3::new(0.0, 0.0, t.base.z);
        if !off.is_finite() || self.applied_off == Some(off) {
            return;
        }
        self.attach_us = now_us;
        let mut a = Args::new();
        a.i32(cam.id()).handle(t.handle).vec3(off).bool(true);
        // SAFETY: ATTACH_CAM_TO_ENTITY is `(i32 cam, Handle entity, Vec3 offset, bool relative)`;
        // called inside the hook with VR live (the camera was just turned, so it exists).
        unsafe { raw::call(&cmd::ATTACH_CAM_TO_ENTITY, &a, 0) };
        self.applied_off = Some(off);
        self.cam_off = Some(off);
        self.note_offset(off);
    }

    /// One hook call with the view from behind the character or the vehicle (third.rs): the arm
    /// from where the camera is to the view, on the picture. `heading` is the view's without the
    /// head (on foot the right stick and the snap turn; seated the vehicle's own, or the game's
    /// camera with `veh_cockpit` off): the head's turn never takes the view round the character.
    fn third_tick(
        &mut self,
        now_us: u64,
        t: Target,
        heading: f32,
        body_pitch: f32,
        placed: Option<Pose>,
    ) {
        // As in a vehicle: no steps in the room, no lean of the body, no camera on the eyes.
        self.room.cut(now_us);
        self.follow_room.cut();
        self.follow_ped = None;
        self.game.step = None;
        self.lean = Vec3::new(0.0, 0.0, 0.0);
        self.lean_ped = Vec3::new(0.0, 0.0, 0.0);
        self.eye_follow.forget();
        self.eye_follow_us = 0;
        self.eye_shift = Vec3::new(0.0, 0.0, 0.0);
        // The head is the game's own, and drawn; the radar stays on the panel; nothing of the
        // headset's place in a cabin.
        lead::set_head(None, false, 0);
        seat::publish(None);
        eyewheel::rest();
        viewport::set_offset(None);
        self.seat_ref = None;
        self.car_lean = Vec3::new(0.0, 0.0, 0.0);
        // Looking back from a vehicle (the right stick pulled): the view is in front of it,
        // looking at it; the headset's movement goes by the way the view looks.
        let heading = if self.back && !t.on_foot {
            wrap_angle(heading + core::f32::consts::PI)
        } else {
            heading
        };
        // Got in or out with the view behind both: a line for it (`third_set`, when one may go).
        if core::mem::replace(&mut self.third_seated, !t.on_foot) == t.on_foot {
            self.third_owed = true;
        }
        // (Not with the weapon wheel open: the game's camera is not ours then.)
        if self.wheel == wheel::Phase::Off {
            // SAFETY: GET_FINAL_RENDERED_CAM_COORD takes no arguments and returns a Vec3.
            let drawn =
                unsafe { raw::call(&cmd::GET_FINAL_RENDERED_CAM_COORD, &Args::new(), 2) }.vec3();
            self.verify
                .sample(viewport::seen().0, viewport::seen_moved(), drawn);
        }
        // The headset's movement from where it was, one to one (kept while it gives no place).
        if let Some(p) = placed {
            let r0 = *self.third_ref.get_or_insert(p.pos);
            let raw = [p.pos[0] - r0[0], p.pos[1] - r0[1], p.pos[2] - r0[2]];
            self.third_moved =
                third::moved(headset_to_world(raw, heading, body_pitch, self.center_yaw));
        }
        let dt = if self.third_us == 0 {
            0.0
        } else {
            (now_us.saturating_sub(self.third_us) as f32 / 1_000_000.0).min(MAX_DT)
        };
        self.third_us = now_us;
        // SAFETY: `t.ped` is the live local player ped (checked by the caller).
        let (at, [r, f, u]) = unsafe {
            (
                viper_rt::engine::position(t.ped),
                viper_rt::engine::basis(t.ped),
            )
        };
        let lift = self.third_z.step(at.z, dt);
        let seated = !t.on_foot;
        let eyes = Vec3::new(0.0, 0.0, t.base.z);
        // Where the view is, from the character's own place.
        // (`third_place`) The game's own camera's place, while it reads as a camera from behind:
        // the game keeps it out of walls. Only its place; nearer at once, further away slowly.
        // And only while it is behind by the heading the view looks along (turned round when
        // looking back from a vehicle): the view does not turn to where the game's looks.
        self.place_heading = heading;
        // (`third_stick`) On foot the view is straight behind by its own heading whatever the game's camera
        // turns by itself: that one's place is taken turned round the character with it, as far as it still
        // tells of walls there. Further apart, the view stays as far off and as high as it was.
        let round = !seated && self.config.third;
        let apart = if round { self.third_apart } else { 0.0 };
        let game = self.game_cam_from(t).map(|v| clearway::turned(v, apart));
        // (minigame.rs) The stick turns that camera and is the small game's now: on foot the view stays as far off
        // as it was (`third_kept`), behind a vehicle it stays where that camera was.
        let game = match (seated, self.sticks.games()) {
            (true, true) => {
                self.third_rests = self.third_rests.or(game);
                self.third_rests
            }
            (false, true) => None,
            _ => {
                self.third_rests = game.filter(|_| seated);
                game
            }
        };
        let on = self.third_src == 1;
        let taken = game.filter(|v| {
            (!round || thirdstick::near(apart, on)) && clearway::sane(*v, seated, !on, heading)
        });
        let shape = self.config.third_shape();
        let smooth = round && self.config.third_stick == thirdstick::Mode::Smooth;
        let (high, far) = if smooth {
            self.third_orbit.level(shape)
        } else {
            (shape.height, shape.distance)
        };
        let taken = match taken {
            Some(v) if round => Some(thirdstick::level(v, high, far)),
            v => v,
        };
        let had = self.third_view;
        if !self.third_orbits {
            self.third_reach = orbit::Reach::NEW;
        }
        let (view, lift) = if self.third_orbits && round {
            // (`third_stick = "smooth"`, orbit.rs) On its path round the character, as far off as that and the settings
            // say: only a wall takes it in. That is the script's look's to say, for that one way; without
            // one the game's camera's, if it is behind the view.
            self.third_game.forget();
            self.third_held.forget();
            self.third_lost_us = 0;
            self.third_src = 2;
            let goal = self.third_orbit.place(heading, shape);
            let full = goal.length();
            let free = if clearway::on() {
                clearway::set_want(
                    Some(clearway::Want {
                        from: at + eyes,
                        goal,
                        seated,
                        only: true,
                    }),
                    now_us,
                );
                clearway::room(now_us)
                    .filter(|r| !r.seated && r.way == 0)
                    .map(|r| r.free)
                    .or(taken.map(|v| v.length()))
            } else {
                None
            };
            let len = self
                .third_reach
                .step(now_us, full, free.unwrap_or(full), dt);
            // (Getting in or out, the anchor goes over in a moment, as below.)
            let place = eyes + goal * (len / full.max(0.1));
            (Some(self.third_glide.step(seated, place, dt)), lift)
        } else if let Some(v) = taken {
            self.third_src = 1;
            self.third_lost_us = 0;
            self.third_held.forget();
            self.third_glide = third::Glide::NEW;
            let v = self.third_game.step(v, dt);
            if round && !smooth {
                self.third_kept.put(v, heading);
            }
            (Some(eyes + v), 0.0)
        } else {
            if let (Some(v), true) = (game, self.entry_view_on) {
                self.entry_cam.game_bad = Some(v.length());
            }
            self.third_game.forget();
            // The settings' place: behind the character on foot, behind the vehicle's place
            // seated. (`third_walls`) As far along it as the script's last look found free.
            let kept = self
                .third_kept
                .at(heading)
                .filter(|_| round && clearway::game());
            let kept = if smooth {
                Some(self.third_orbit.place(heading, shape))
            } else {
                kept
            };
            let (pivot, goal) = match kept {
                Some(v) => (eyes, v),
                None => self.third_own(t, heading, at),
            };
            let lift = if kept.is_some() { 0.0 } else { lift };
            let walls = clearway::on();
            let room = if walls {
                clearway::set_want(
                    Some(clearway::Want {
                        from: at + pivot,
                        goal,
                        seated,
                        only: false,
                    }),
                    now_us,
                );
                clearway::room(now_us).filter(|r| r.seated == seated)
            } else {
                None
            };
            let place = match room {
                Some(r) => {
                    self.third_src = 2;
                    Some(pivot + self.third_held.step(goal, r, dt))
                }
                None if !walls => {
                    self.third_src = 3;
                    Some(pivot + goal)
                }
                None => None,
            };
            let view = match place {
                Some(p) => {
                    self.third_lost_us = 0;
                    // Getting in or out, the anchor goes over in a moment (only its place).
                    Some(self.third_glide.step(seated, p, dt))
                }
                None => {
                    // No look for this place (yet): the view stays where it was. If none comes,
                    // a getting in or out goes back to the player's own eyes (`entry_place_ok`);
                    // the view chosen in the settings is where they put it, unchecked.
                    if self.third_lost_us == 0 {
                        self.third_lost_us = now_us.max(1);
                    }
                    let waited = now_us.saturating_sub(self.third_lost_us);
                    match self.third_view {
                        Some(v) if self.entry_view_on || waited < clearway::ROOM_FRESH_US => {
                            Some(v)
                        }
                        _ => {
                            self.third_src = 3;
                            Some(self.third_glide.step(seated, pivot + goal, dt))
                        }
                    }
                }
            };
            (view, lift)
        };
        // From the game's place to the settings' own or back in mid-view: a glide, never a jump.
        // (While the view is held for want of a look, it is where it was: no change of place.)
        let view = match view {
            Some(v) if view != had || had.is_none() => {
                Some(self.third_swap.step(self.third_src == 1, v, had, dt))
            }
            v => v,
        };
        self.third_view = view;
        if let (Some(v), true) = (view, self.entry_view_on) {
            let d = (v - eyes).length();
            if d.is_finite() {
                let c = &mut self.entry_cam;
                match self.third_src {
                    1 => c.game = c.game.saturating_add(1),
                    2 => c.own = c.own.saturating_add(1),
                    _ => c.unchecked = c.unchecked.saturating_add(1),
                }
                c.near = c.near.min(d);
                c.far = c.far.max(d);
            }
        }
        let arm = self.applied_off.zip(view).and_then(|(o, view)| {
            third::arm_to(view, r * o.x + f * o.y + u * o.z, lift, self.third_moved)
        });
        viewport::set_arm(arm.map(|v| ([v.x, v.y, v.z], self.applied_fov)));
        // Once each time the view goes behind: the first frame the arm is on, or that it is on
        // none (a log line the timer writes; nothing while the last one waits).
        if !self.third_said && self.third_note.is_none() {
            let (done, refused) = viewport::arm_counts();
            let (done0, refused0) = self.third_from;
            if let (Some(v), true) = (arm, done > done0) {
                self.third_said = true;
                self.third_note = Some(alloc::format!(
                    "vr third: the arm is on the picture: ({:.2}, {:.2}, {:.2}) m from the camera, which is {:.2} m over the character's middle (frames moved {}, left alone {})",
                    v.x, v.y, v.z, t.base.z, done - done0, refused - refused0
                ));
            } else if refused.saturating_sub(refused0) >= THIRD_REFUSED_SAID {
                self.third_said = true;
                self.third_note = Some(alloc::format!(
                    "vr third: the arm is NOT on the picture: {} frames left alone and none moved (no camera's frame, or its field of view {:.1} is not ours, {:.1}): the view stays inside the character",
                    refused - refused0,
                    viewport::drawn_fov().0,
                    self.applied_fov
                ));
            }
        }
    }

    /// The camera no longer leads: nothing on the viewport, the head back to the game.
    fn lead_off(&mut self) {
        viewport::set_offset(None);
        viewport::set_arm(None);
        self.room.cut(viper_rt::sys::now_us());
        self.follow_room.cut();
        self.follow_ped = None;
        self.game.step = None;
        lead::set_head(None, false, 0);
        self.lean = Vec3::new(0.0, 0.0, 0.0);
        self.lean_ped = Vec3::new(0.0, 0.0, 0.0);
        self.eye_follow.forget();
        self.eye_follow_us = 0;
        self.eye_shift = Vec3::new(0.0, 0.0, 0.0);
    }

    /// One hook call with the camera turned to `rot`: the calibration under way, the headset's
    /// movement on the picture, and the head turned with the view (lead.rs).
    fn lead_tick(
        &mut self,
        now_us: u64,
        body_yaw: f32,
        body_pitch: f32,
        pose: Option<Pose>,
        rot: Option<Rotation>,
    ) {
        let cfg = self.config;
        let placed = pose.filter(|p| p.flags & FLAG_POSITION != 0);
        // The calibration: wait, then average the headset and both grips for a moment.
        if self.calib_at != 0 {
            let since = now_us.saturating_sub(self.calib_at);
            if since >= lead::CALIB_WAIT_US {
                let hands = self.hands.read(now_us / 1000);
                if let (Some(p), Some([Some(l), Some(r)])) = (placed, hands.map(|h| h.pos)) {
                    for (sum, v) in self.calib_sum.iter_mut().zip([p.pos, l, r]) {
                        for k in 0..3 {
                            sum[k] += v[k];
                        }
                    }
                    self.calib_n += 1;
                }
                if since >= lead::CALIB_WAIT_US + lead::CALIB_MEASURE_US {
                    self.calib_at = 0;
                    let n = self.calib_n.max(1) as f32;
                    let [h, l, r] = self.calib_sum.map(|v| v.map(|x| x / n));
                    let got = if self.calib_n < 5 {
                        Err(alloc::format!(
                            "only {} readings with the headset and both controllers",
                            self.calib_n
                        ))
                    } else {
                        lead::calibrate(h, l, r)
                    };
                    match got {
                        Ok(c) => {
                            self.calib = Some(c);
                            // Where the neck was, at the height measured (standing straight).
                            let y = c.stand[1] - NECK_TO_EYES[1];
                            self.stand_ref =
                                Some(placed.map_or([c.stand[0], y, c.stand[2]], |p| {
                                    let n = neck_of(&p);
                                    [n[0], y, n[2]]
                                }));
                            self.lead_note = Some(alloc::format!(
                                "vr lead: calibrated: height {:.2} m, eyes {:.2} m, arm {:.2} m (put player_height = {:.2} and arm_length = {:.2} in vivr.toml to keep it)",
                                c.height, c.eyes, c.arm, c.height, c.arm
                            ));
                            self.calib_msg = Some(alloc::format!(
                                "VR: calibrated. Height {:.2} m, arm {:.2} m",
                                c.height,
                                c.arm
                            ));
                        }
                        Err(e) => {
                            self.lead_note =
                                Some(alloc::format!("vr lead: calibration failed: {e}"));
                            self.calib_msg = Some(String::from(
                                "VR: calibration failed. Stand straight, arms out to the sides, and try again",
                            ));
                        }
                    }
                }
            }
        }
        self.wall_ped = Vec3::new(0.0, 0.0, 0.0);
        let Some(t) = self
            .target
            .filter(|t| cfg.camera_lead && viper_rt::engine::local_ped() == t.ped)
        else {
            self.lead_off();
            return;
        };
        // From behind the character or the vehicle (third.rs): the head is the game's and is
        // drawn, and nothing of the room is the character's; no seat, no lean in the cabin.
        if self.third {
            self.third_tick(now_us, t, body_yaw, body_pitch, placed);
            return;
        }
        // (`third_walls`) A view from behind may come soon: the script looks at its place now,
        // unless the game's camera gives one.
        // (The heading a view from behind would look along: turned round when looking back from
        // a vehicle, as `third_tick` has it.)
        let behind_yaw = if self.back && !t.on_foot {
            wrap_angle(body_yaw + core::f32::consts::PI)
        } else {
            body_yaw
        };
        self.place_heading = behind_yaw;
        if self.room_soon
            && viper_rt::engine::plausible(t.ped)
            && !self
                .game_cam_from(t)
                .is_some_and(|v| clearway::sane(v, !t.on_foot, true, behind_yaw))
        {
            // SAFETY: `t.ped` is the live local player ped (checked above), plausible.
            let at = unsafe { viper_rt::engine::position(t.ped) };
            let (pivot, goal) = self.third_own(t, behind_yaw, at);
            clearway::set_want(
                Some(clearway::Want {
                    from: at + pivot,
                    goal,
                    seated: !t.on_foot,
                    only: false,
                }),
                now_us,
            );
        }
        if !t.on_foot {
            self.room.cut(now_us);
            self.follow_room.cut();
            self.follow_ped = None;
            self.game.step = None;
            // In a vehicle the camera stays at its seat eye point, but the head still turns
            // with the view and stays hidden: braking and speeding up throw it into the view.
            self.lean = Vec3::new(0.0, 0.0, 0.0);
            self.lean_ped = Vec3::new(0.0, 0.0, 0.0);
            // The camera on the eyes is for on foot: taken anew (at once) when out again.
            self.eye_follow.forget();
            self.eye_follow_us = 0;
            self.eye_shift = Vec3::new(0.0, 0.0, 0.0);
            match rot {
                Some(r) => {
                    let (rel, pitch) = match self.seen_frame() {
                        Some(b) => {
                            let (y, p) = car::turn_in(b, r);
                            (wrap_angle(y + self.car_off), p)
                        }
                        None => {
                            // SAFETY: `t.ped` is the live local player ped (checked above).
                            let heading = unsafe { viper_rt::engine::heading(t.ped) };
                            (wrap_angle(r.yaw - heading), r.pitch)
                        }
                    };
                    let hide = cfg.head_hide != lead::HeadHide::Off;
                    lead::set_head(Some(lead::view_turn(rel, pitch)), hide, now_us);
                }
                None => lead::set_head(None, false, 0),
            }
            if cfg.veh_cockpit {
                self.car_tick(now_us, placed, t, body_yaw);
            } else {
                viewport::set_offset(None);
                seat::publish(None);
                eyewheel::rest();
            }
            return;
        }
        // SAFETY: `t.ped` is the live local player ped (checked above).
        let heading = unsafe { viper_rt::engine::heading(t.ped) };
        // The head turned with the view, and hidden.
        let view = match rot {
            Some(r) => {
                let rel = wrap_angle(r.yaw - heading);
                let q = lead::view_turn(rel, r.pitch);
                lead::set_head(Some(q), cfg.head_hide != lead::HeadHide::Off, now_us);
                Some(q)
            }
            None => {
                lead::set_head(None, false, 0);
                None
            }
        };
        // The camera on the eyes (eyes.rs): from the eye point the camera is attached at to the
        // eyes of the head bone, turned to the view (world axes; nothing when off).
        let shift = self.eye_step(now_us, heading, view);
        // The headset's movement from where it stood, scaled to the character, on the picture
        // once the viewport's frame is known to be the camera's.
        // Measured at the neck: looking down is not crouching. The headset taken off (no place
        // for a while): where the player stands is taken again sideways when it gives one (the
        // height kept).
        match placed {
            None => {
                if self.pos_lost_us == 0 {
                    self.pos_lost_us = now_us.max(1);
                }
            }
            Some(p) => {
                if self.pos_lost_us != 0
                    && now_us.saturating_sub(self.pos_lost_us) >= POSITION_LOST_US
                {
                    if let Some(r0) = self.stand_ref {
                        let n = neck_of(&p);
                        // 0.9.168: its height too, unless calibrated: it was off the head.
                        let y = lead::stand_height(self.calib.map(|_| r0[1]), n[1], lead::seated());
                        self.stand_ref = Some([n[0], y, n[2]]);
                        self.lead_note = Some(alloc::format!(
                            "vr lead: the headset gives its place again: where you stand is taken again (height moved {:.2} m)",
                            y - r0[1]
                        ));
                    }
                }
                self.pos_lost_us = 0;
            }
        }
        if self.stand_ref.is_none() {
            self.stand_ref = placed.map(|p| neck_of(&p));
        }
        // (0.9.174) Sat down to play, or up again (`seated`): the height now is the one that counts.
        if let (Some(p), true) = (placed, lead::seated() != self.was_seated) {
            self.was_seated = lead::seated();
            if let Some(r) = self.stand_ref.as_mut() {
                let (was, now) = (r[1], neck_of(&p)[1]);
                r[1] = now;
                self.rise_since = 0;
                self.settle.reset();
                self.lead_note = Some(alloc::format!(
                    "vr lead: play seated {}: your height now is standing straight (moved {:.2} m)",
                    if self.was_seated { "on" } else { "off" },
                    now - was
                ));
            }
        }
        // Standing straight is the highest the headset stays: one that stays above the reference
        // raises it (lead.rs). On foot only (the vehicle branch returned above); not with the
        // simulated head.
        if let (Some(p), Some(r0), true) = (placed, self.stand_ref, self.head_kind == 2) {
            let up = neck_of(&p)[1] - r0[1];
            self.crouch_up = Some(up);
            if let Some(rise) =
                lead::stand_rise(&mut self.rise_since, &mut self.rise_least, up, now_us)
            {
                self.stand_ref = Some([r0[0], r0[1] + rise, r0[2]]);
                self.stand_rises += 1;
                self.lead_note = Some(alloc::format!(
                    "vr lead: the headset stays {:.2} m above where you stood straight: that height is now standing straight (rise {})",
                    rise, self.stand_rises
                ));
            }
            if self.calib.is_none() || lead::seated() {
                if let Some(r) = self.stand_ref.as_mut() {
                    let was = self.settle.going();
                    let d = self.settle.step(neck_of(&p)[1], r[1], now_us);
                    r[1] -= d;
                    if d > 0.0 && !was {
                        self.lead_note = Some(alloc::format!(
                            "vr lead: the headset rests {:.2} m below where you stood straight: that height comes down to it",
                            r[1] + d - neck_of(&p)[1]
                        ));
                    }
                }
            }
        } else {
            self.rise_since = 0;
            self.settle.reset();
        }
        // Real steps in the room (roomstep.rs): what the character walked for the room comes off
        // the headset's offset every call, so the camera stays and the body comes in under it.
        if !cfg.room_follow {
            // SAFETY: `t.ped` is the live local player ped (checked above).
            let at = unsafe { viper_rt::engine::position(t.ped) };
            let d = self.room.follow([at.x, at.y, at.z]);
            if let (true, Some(r0)) = (d[0] != 0.0 || d[1] != 0.0, self.stand_ref) {
                let back = world_to_headset(
                    Vec3::new(d[0], d[1], 0.0),
                    body_yaw,
                    body_pitch,
                    self.center_yaw,
                );
                let k = 1.0 / self.scales().0.max(0.05);
                self.stand_ref = Some([r0[0] + back[0] * k, r0[1], r0[2] + back[2] * k]);
            }
        }
        let (Some(p), Some(r0)) = (placed, self.stand_ref) else {
            self.room.cut(now_us);
            self.follow_room.cut();
            self.follow_ped = None;
            self.game.step = None;
            self.lean = Vec3::new(0.0, 0.0, 0.0);
            self.lean_ped = Vec3::new(0.0, 0.0, 0.0);
            // No place from the headset: the camera still goes on the eyes.
            if cfg.head_position && self.verify.ok() {
                let shift = shift + self.rest_world(t);
                let out = shift + self.wall_step(now_us, t, shift);
                let plain = out;
                let out = self.glide_view(now_us, t, out, None, (body_yaw, body_pitch), None);
                let out = out + self.ground_step(now_us, t, out);
                doorway::set_off_head((out - plain).length(), now_us);
                viewport::set_offset((out.length() > 0.0005).then_some([out.x, out.y, out.z]));
                self.hold_offset();
            } else {
                viewport::set_offset(None);
                self.eye_shift = Vec3::new(0.0, 0.0, 0.0);
            }
            return;
        };
        let n = neck_of(&p);
        let raw = [n[0] - r0[0], n[1] - r0[1], n[2] - r0[2]];
        let scale = self.scales().0;
        self.jump.raw = raw;
        self.jump.scale = scale;
        let world = headset_to_world(raw, body_yaw, body_pitch, self.center_yaw) * scale;
        let world = if cfg.room_follow {
            self.follow_tick(now_us, t, world, (body_yaw, body_pitch), scale)
        } else {
            world
        };
        self.lean = lead::clamp_lean(world);
        // The headset farther than the body can lean: the character walks there (roomstep.rs).
        if !cfg.room_follow {
            // SAFETY: `t.ped` is the live local player ped (checked above).
            let speed = unsafe { viper_rt::engine::velocity(t.ped) }
                .map_or(0.0, |v| libm::sqrtf(v.x * v.x + v.y * v.y));
            let (lr, ud) = stick_now();
            let seen = roomstep::Seen {
                head: [world.x, world.y, world.z],
                speed,
                cam_yaw: gameplay_rotation().yaw,
                stick: [lr, -ud],
                allowed: cfg.room_step
                    && cfg.head_position
                    && self.verify.ok()
                    && !vrmenu::is_open()
                    && !ride::chute(now_us)
                    && !pedask::LADDER.yes(now_us)
                    && !self.key_hand.on(),
            };
            let tune = roomstep::Tune {
                start: cfg.room_step_start,
                ..roomstep::Tune::default()
            };
            self.game.step = self
                .room
                .decide(seen, &tune, now_us)
                .map(roomstep::to_xinput);
            // Small gaps (and what a walk left) are slid exactly (roomstep.rs, 0.9.114).
            if let Some(d) = self.room.slide {
                // SAFETY: `t.ped` is the live local player ped (checked above).
                unsafe {
                    let at = viper_rt::engine::position(t.ped);
                    viper_rt::engine::set_ped_position(
                        t.ped,
                        Vec3::new(at.x + d[0], at.y + d[1], at.z),
                        false,
                    );
                }
            }
            if let Some(n) = self.room.take_note() {
                let line = alloc::format!("vr room step: {} | {}", n, self.room.line());
                self.lead_note = Some(match self.lead_note.take() {
                    Some(b) => alloc::format!("{b} || {line}"),
                    None => line,
                });
            }
        }
        // The eyes on the picture: the neck's movement and the eyes round it. With the camera
        // on the eyes the head bone, turned to the view, already swings them round the neck.
        let eyes = if cfg.eye_follow {
            self.lean + shift
        } else {
            let swing =
                headset_to_world(eyes_from_level(&p), body_yaw, body_pitch, self.center_yaw)
                    * scale;
            self.lean + swing
        };
        // (Not with the weapon wheel open: the game's camera is not ours then.)
        if cfg.head_position && self.wheel == wheel::Phase::Off {
            // SAFETY: GET_FINAL_RENDERED_CAM_COORD takes no arguments and returns a Vec3.
            let drawn =
                unsafe { raw::call(&cmd::GET_FINAL_RENDERED_CAM_COORD, &Args::new(), 2) }.vec3();
            // The frame's place as the game made it (before this mod's offset) against where the
            // game says its camera is: the same, if the frame is the camera's.
            self.verify
                .sample(viewport::seen().0, viewport::seen_moved(), drawn);
            let following = self.car_following;
            self.car.note_eye(eye_on_ped(t.ped, drawn), following);
        }
        if cfg.head_position && self.verify.ok() {
            let fol = self.follow_world(t);
            // (`attach_smooth`) From where the camera is attached to the eye point, by degrees.
            let out = eyes + fol + self.rest_world(t);
            self.jump.headset = eyes;
            self.jump.follow = fol;
            let out = out + self.wall_step(now_us, t, out);
            let way = (body_yaw, body_pitch);
            let seen = self.glide_view(now_us, t, out, Some(eyes), way, placed);
            self.jump.follow = fol + (seen - out);
            // (The last word on the picture's place: whatever put it there.)
            let seen = seen + self.ground_step(now_us, t, seen);
            doorway::set_off_head((seen - out).length(), now_us);
            let out = seen;
            viewport::set_offset(Some([out.x, out.y, out.z]));
            self.hold_offset();
            let [r, f, u] = basis(heading);
            let w = self.wall.now() + self.ground_by;
            self.wall_ped = Vec3::new(w.dot(r), w.dot(f), w.dot(u));
            self.lean_ped = Vec3::new(self.lean.dot(r), self.lean.dot(f), self.lean.dot(u));
        } else {
            viewport::set_offset(None);
            self.lean_ped = Vec3::new(0.0, 0.0, 0.0);
            self.eye_shift = Vec3::new(0.0, 0.0, 0.0);
        }
    }

    /// The eyes `off` (world axes, m) from where the camera is attached: how far a wall moves them
    /// (wall.rs), and where they are for the script's next look.
    fn wall_step(&mut self, now_us: u64, t: Target, off: Vec3) -> Vec3 {
        let dt = now_us.saturating_sub(core::mem::replace(&mut self.wall_us, now_us));
        let eye = self
            .applied_off
            .filter(|_| {
                wall::on()
                    && !self.car_following
                    && self.entry.is_none()
                    && !self.glide.on()
                    && !ride::chute(now_us)
                    && !pedask::LADDER.yes(now_us)
            })
            .map(|a| {
                // SAFETY: `t.ped` is the live local player ped (checked by the caller).
                let (at, b) = unsafe {
                    (
                        viper_rt::engine::position(t.ped),
                        viper_rt::engine::basis(t.ped),
                    )
                };
                at + car::in_frame(b, a) + off
            });
        wall::set_eye(eye, now_us);
        if dt > 500_000 {
            // A long pause (a menu): nothing to ease from.
            self.wall.forget();
        }
        let goal = eye.map_or(Vec3::new(0.0, 0.0, 0.0), |e| {
            wall::push(&wall::walls(now_us), e)
        });
        self.wall.step(goal, (dt as f32 / 1e6).min(0.1))
    }

    /// (ground.rs) The eyes `off` (world axes, m) from where the camera is attached, with all that is
    /// on them: what to move them by so that they are never under the ground nor right on it
    /// (`eye_ground`), and go down calmly with a character that is knocked down (`fall_calm`). Only
    /// ever their height. And where they are, for the script's next look at the ground.
    fn ground_step(&mut self, now_us: u64, t: Target, off: Vec3) -> Vec3 {
        use viper_rt::engine;
        let zero = Vec3::new(0.0, 0.0, 0.0);
        self.ground_by = zero;
        let dt = now_us.saturating_sub(core::mem::replace(&mut self.ground_us, now_us));
        if dt > 500_000 {
            // A long pause (a menu, a vehicle): nothing to ease from.
            self.ground.forget(now_us);
            self.fall.forget(now_us);
        }
        let dt = (dt as f32 / 1e6).min(0.1);
        let Some(a) = self.applied_off.filter(|_| {
            t.on_foot
                && engine::plausible(t.ped)
                && !pedask::SWIMMING.yes(now_us)
                && !ride::chute(now_us)
        }) else {
            self.ground.forget(now_us);
            self.fall.forget(now_us);
            ground::set_eye(None, 1.0, 0.0, None, now_us);
            return zero;
        };
        // SAFETY: `t.ped` is the live local player ped (checked by the caller), plausible.
        let (at, b, vel) = unsafe {
            (
                engine::position(t.ped),
                engine::basis(t.ped),
                engine::velocity(t.ped),
            )
        };
        let vel = vel
            .filter(|v| v.is_finite() && v.length() < 50.0)
            .unwrap_or(zero);
        // Where the camera is when the picture is drawn: the character goes on for a frame (the
        // camera was drawn where it had been put, 0.01 m off at 3.6 m/s: run 66).
        let cam = at + car::in_frame(b, a) + vel * dt;
        let mut by = zero;
        // (The view's own way in and out of a vehicle, at a door or a safe is calm already.)
        let own_way = self.glide.on()
            || self.glide_from.is_some()
            || self.car_following
            || self.entry.is_some();
        if self.config.fall_calm && !own_way {
            let own = car::in_frame(b, a + self.attach_rest).z;
            by.z = self.fall.step(own, lead::lying(b[2].z), dt, now_us);
            if self.fall.on() {
                // The camera hangs on the body that tumbles: by the time of the picture it is
                // higher or lower, so the picture's height counts from here. (Its height alone.)
                self.height_from = Some(cam.z);
            }
        } else {
            self.fall.forget(now_us);
        }
        let eye = self.glide_from.unwrap_or(cam) + off + by;
        if !ground::on() || !eye.is_finite() {
            self.ground.forget(now_us);
            ground::set_eye(None, 1.0, 0.0, None, now_us);
            self.ground_by = by;
            return by;
        }
        let floor = ground::floor(eye, now_us);
        ground::set_eye(Some(eye), b[2].z, vel.z, floor, now_us);
        let out_lately =
            !self.car.is_inside() && now_us.saturating_sub(self.car.changed_us) < GROUND_OUT_US;
        let state = if out_lately && self.car.outs > 0 {
            ground::State::Out
        } else if lead::lying(b[2].z) {
            ground::State::Lying
        } else if self.follower.fallen(ARMS_FALL_STREAK) {
            ground::State::Down
        } else if self.crouch_was {
            ground::State::Crouched
        } else {
            ground::State::Upright
        };
        let seen = ground::Seen {
            floor,
            eye,
            ped_z: at.z,
            state,
        };
        by.z += self.ground.step(seen, dt, now_us);
        self.ground_by = by;
        by
    }

    /// The camera on the eyes (eyes.rs), on foot: the shift from where the camera is attached
    /// (the eye point) to the eyes of the game's head bone turned by `view` (lead.rs
    /// `view_turn`), followed slowly up and to the sides and fast ahead; kept in the ped's axes
    /// for the hands, returned in world axes for the picture. Nothing when off or not known.
    fn eye_step(&mut self, now_us: u64, heading: f32, view: Option<[f32; 4]>) -> Vec3 {
        let zero = Vec3::new(0.0, 0.0, 0.0);
        let cfg = self.config;
        let goal = match (cfg.eye_follow, self.eye_head, self.applied_off, view) {
            (true, Some(h), Some(a), Some(q)) if a.is_finite() => {
                let (forward, up) = cfg.eye_offset_for(true);
                let e = eyes::turned_eye([h.x, h.y, h.z], q, forward, up);
                Some([e[0] - a.x, e[1] - a.y, e[2] - a.z])
            }
            _ => None,
        };
        let Some(goal) = goal else {
            self.eye_follow.forget();
            self.eye_follow_us = 0;
            self.eye_shift = zero;
            return zero;
        };
        let dt = if self.eye_follow_us == 0 {
            0.0
        } else {
            now_us.saturating_sub(self.eye_follow_us) as f32 / 1_000_000.0
        };
        self.eye_follow_us = now_us;
        // A new stance: the eye point jumped with it, the shift is taken anew at once.
        let snap = self.eye.relevels != self.eye_relevels;
        self.eye_relevels = self.eye.relevels;
        let s = self.eye_follow.step(
            goal,
            dt,
            [cfg.eye_follow_side, cfg.eye_follow_fwd, cfg.eye_follow_up],
            snap,
        );
        let s = Vec3::new(s[0], s[1], s[2]);
        if !s.is_finite() {
            self.eye_follow.forget();
            self.eye_shift = zero;
            return zero;
        }
        self.eye_shift = s;
        let [r, f, u] = basis(heading);
        r * s.x + f * s.y + u * s.z
    }

    /// The character under the headset (follow.rs): `world` is the headset from over the body;
    /// what the character is moved now is taken off it, and off where the player stands, at once.
    /// Returns what is left.
    fn follow_tick(
        &mut self,
        now_us: u64,
        t: Target,
        world: Vec3,
        (yaw, pitch): (f32, f32),
        scale: f32,
    ) -> Vec3 {
        let cfg = self.config;
        // SAFETY: `t.ped` is the live local player ped (checked by the caller).
        let at = unsafe { viper_rt::engine::position(t.ped) };
        // What the game's own walk moved while it played for the room.
        let walked = match self.follow_ped {
            Some(l) if self.follow_room.walking(now_us) => {
                let d = [at.x - l[0], at.y - l[1]];
                if libm::hypotf(d[0], d[1]) < 1.0 {
                    d
                } else {
                    [0.0; 2]
                }
            }
            _ => [0.0; 2],
        };
        let world = world - Vec3::new(walked[0], walked[1], 0.0);
        let (lr, ud) = stick_now();
        let (d, push) = self.follow_room.step(
            follow::Seen {
                head: [world.x, world.y, world.z],
                walked,
                ped: [at.x, at.y],
                cam_yaw: gameplay_rotation().yaw,
                stick: [lr, -ud],
                allowed: cfg.room_step
                    && cfg.head_position
                    && self.verify.ok()
                    && !vrmenu::is_open()
                    && !ride::chute(now_us)
                    && !pedask::LADDER.yes(now_us)
                    && !self.key_hand.on(),
            },
            &follow::around(),
            now_us,
        );
        self.game.step = push.map(roomstep::to_xinput);
        roomstep::set_walking(self.follow_room.walking(now_us));
        if d != [0.0; 2] {
            // SAFETY: as above.
            unsafe {
                viper_rt::engine::set_ped_position(
                    t.ped,
                    Vec3::new(at.x + d[0], at.y + d[1], at.z),
                    false,
                );
            }
        }
        self.follow_ped = Some([at.x + d[0], at.y + d[1]]);
        let off = Vec3::new(walked[0] + d[0], walked[1] + d[1], 0.0);
        if let (true, Some(r0)) = (off.length() > 0.0, self.stand_ref) {
            let back = world_to_headset(off, yaw, pitch, self.center_yaw);
            let k = 1.0 / scale.max(0.05);
            self.stand_ref = Some([r0[0] + back[0] * k, r0[1], r0[2] + back[2] * k]);
        }
        // The game's walk goes on by about as much before this picture is drawn, and the camera hangs
        // on the character: taken off beforehand (it is counted for real on the next call).
        world - Vec3::new(d[0] + walked[0], d[1] + walked[1], 0.0)
    }

    /// Standing still, the body turns to where the player looks once that is far to a side
    /// (`turn_body`): a little every frame, and round the eyes, so the picture does not move.
    /// (The script alone did it before 0.9.158, about six times per second: steps of up to 20
    /// degrees, each moving the camera, which hangs on the body, some 5 cm at once.)
    fn turn_body_tick(&mut self, now_us: u64) {
        let cfg = self.config;
        let ok = TURN_OK_US.load(Ordering::Acquire);
        let may = cfg.turn_body
            && cfg.turn_smooth
            && ok != 0
            && now_us.saturating_sub(ok) < TURN_OK_FOR_US
            && !self.third
            && !(cfg.crouch_free && self.stance.free(now_us).is_some())
            && !roomstep::walking_now();
        let target = self
            .target
            .filter(|t| may && t.on_foot && viper_rt::engine::local_ped() == t.ped);
        let (Some(t), Some(view)) = (target, self.view_yaw) else {
            self.turning = false;
            self.turn_us = 0;
            return;
        };
        let dt = if self.turn_us == 0 {
            0.0
        } else {
            (now_us.saturating_sub(self.turn_us) as f32 / 1_000_000.0).min(0.1)
        };
        self.turn_us = now_us;
        if let Some(o) = self.applied_off {
            TURN_EYE[0].store(o.x.to_bits(), Ordering::Relaxed);
            TURN_EYE[1].store(o.y.to_bits(), Ordering::Relaxed);
        }
        // SAFETY: `t.ped` is the live local player ped (checked above).
        let (heading, vel) = unsafe {
            (
                viper_rt::engine::heading(t.ped),
                viper_rt::engine::velocity(t.ped),
            )
        };
        let speed = vel.map_or(f32::INFINITY, |v| v.length());
        let (turning, step) = body_turn(
            self.turning,
            view - heading,
            speed,
            dt,
            stand_turn(&cfg).0,
            // Behind a view turned round the body comes at once, or the arms would reach back.
            if self.round_us != 0 && now_us.saturating_sub(self.round_us) < lookback::BODY_US {
                lookback::body_rate(wrap_angle(view - heading), stand_turn(&cfg).1)
            } else {
                stand_turn(&cfg).1
            },
        );
        self.turning = turning;
        let Some(step) = step.filter(|s| s.is_finite()) else {
            return;
        };
        // SAFETY: as above.
        if !unsafe { viper_rt::engine::set_entity_heading(t.ped, wrap_angle(heading + step)) } {
            return;
        }
        let Some(off) = self
            .applied_off
            .filter(|_| TURN_ROOM.load(Ordering::Relaxed))
        else {
            return;
        };
        let d = turn_round(off, heading, step);
        if d[0].is_finite() && d[1].is_finite() && libm::hypotf(d[0], d[1]) < 0.3 {
            // SAFETY: as above.
            unsafe {
                let at = viper_rt::engine::position(t.ped);
                viper_rt::engine::set_ped_position(
                    t.ped,
                    Vec3::new(at.x + d[0], at.y + d[1], at.z),
                    false,
                );
            }
        }
    }

    /// For the report: the camera leading.
    fn lead_line(&self) -> String {
        if !self.config.camera_lead {
            return String::from("lead off");
        }
        let (sh, sa) = self.scales();
        let (c_eyes, c_arm) = lead::character(self.applied_off.map_or(0.0, |o| o.z));
        alloc::format!(
            "lead: eye point {} (stance changes {}); body {}; character eyes {:.2} arm {:.2}; scales head {:.2} arms {:.2}; headset moved ({:.2}, {:.2}, {:.2}); viewport check {} good {} bad; {}; lens: {}; {}; frames stamped for the host {}; {} | eyes: follow {}, shift ({:.2}, {:.2}, {:.2}), snaps {} | screen kept {} | {} | {}",
            self.eye.anchor.map_or(String::from("-"), |a| alloc::format!("({:.2}, {:.2}, {:.2})", a.x, a.y, a.z)),
            self.eye.relevels,
            self.body().map_or(String::from("not measured"), |c| alloc::format!("{:.2} m, arm {:.2}", c.height, c.arm)),
            c_eyes,
            c_arm,
            sh,
            sa,
            self.lean.x,
            self.lean.y,
            self.lean.z,
            self.verify.good,
            self.verify.bad,
            viewport::offset_note(),
            lens::note(),
            lead::head_note(),
            viewport::stamps(),
            body::note(),
            if self.config.eye_follow { "on" } else { "off" },
            self.eye_shift.x,
            self.eye_shift.y,
            self.eye_shift.z,
            self.eye_follow.snaps,
            screen::kept(),
            self.follow_room.line(),
            format_args!(
                "{} | {} | view from behind: taken in by a wall {} times, another way than behind {} times, looks with no answer {} | third: {:?}, changes {} ({} of them with no line of their own)",
                self.wall.line(),
                self.ground.line(),
                self.third_held.times,
                self.third_held.ways,
                clearway::unknown(),
                self.third_state,
                self.third_changes,
                self.third_quiet
            )
        )
    }

    /// For the report: one more placing of the camera, at `off` from the ped.
    fn note_offset(&mut self, off: Vec3) {
        self.attaches += 1;
        let min = |a: Vec3, b: Vec3| Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z));
        let max = |a: Vec3, b: Vec3| Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z));
        self.off_range = Some(match self.off_range {
            Some((lo, hi)) => (min(lo, off), max(hi, off)),
            None => (off, off),
        });
    }

    /// One hook call (any thread), with the lock held. Returns the log lines owed.
    fn on_call(&mut self, now_us: u64, thread: u32) -> u8 {
        if !self.live {
            return 0;
        }
        let d = &mut self.diag;
        if d.nthreads < MAX_THREADS && !d.threads[..d.nthreads].contains(&thread) {
            d.threads[d.nthreads] = thread;
            d.nthreads += 1;
        }
        if thread == d.home_thread {
            d.home_calls += 1;
        }
        if !self.config.every_call {
            // The timer turns the camera (as before): only count the calls.
            self.diag.calls.note(now_us, None);
            return 0;
        }
        let gp = gameplay_rotation();
        let diag = self.config.diag;
        // The game's recoil on its camera, at every call (agarre7; the timer alone saw 2 looks a shot).
        recoil::tick(now_us, gp.yaw, gp.pitch, pose::shots_mine());
        // giro1: the body's turn on a shot.
        {
            let ped = viper_rt::engine::local_ped();
            if viper_rt::engine::plausible(ped) {
                // SAFETY: `ped` is the local player's ped right now.
                let h = unsafe { viper_rt::engine::heading(ped) };
                recoil::body_tick(
                    now_us,
                    pose::shots_mine(),
                    h,
                    self.view_yaw,
                    gp.yaw,
                    HOLD.load(Ordering::Acquire),
                );
            }
        }
        if diag {
            // One more command per call, only for the report: calls in the same game frame.
            let game_ms = game_timer();
            let d = &mut self.diag;
            match d.last_game_ms {
                Some(prev) if prev == game_ms => d.same_frame += 1,
                Some(prev) => {
                    d.new_frames += 1;
                    postfx::FRAMES.fetch_add(1, Ordering::Relaxed);
                    d.game_ms += u64::from(game_ms.wrapping_sub(prev));
                }
                None => {}
            }
            d.last_game_ms = Some(game_ms);
        }
        // Counted with or without the report: the timer's safety net reads the last call's time.
        self.diag.calls.note(now_us, Some(gp));
        self.update(now_us, gp);
        if diag {
            let cost = viper_rt::sys::now_us().saturating_sub(now_us);
            self.diag.cost_sum_us += cost;
            self.diag.cost_max_us = self.diag.cost_max_us.max(cost);
        }
        core::mem::take(&mut self.events)
    }

    /// One run of VIper's timer (home thread), with the lock held: the report when due, and the
    /// log lines owed.
    fn on_timer(&mut self, now_us: u64, thread: u32, gp: Rotation) -> (Option<String>, u8) {
        self.diag.home_thread = thread;
        self.diag.timer.note(now_us, Some(gp));
        // The timer turns the camera when `every_call` is off, and as a safety net when no hook
        // call did lately (none would if `register!` stopped evaluating its argument per call).
        if !self.config.every_call || now_us.saturating_sub(self.diag.calls.last_us) > FALLBACK_US {
            self.diag.timer_writes += 1;
            self.update(now_us, gp);
        }
        (
            self.report(now_us, false),
            core::mem::take(&mut self.events),
        )
    }

    /// The rate report, once every [`DIAG_US`] (then a new window); with `last` (VR being turned
    /// off), now, for the window so far if it is at least [`DIAG_FINAL_MIN_US`] long.
    fn report(&mut self, now_us: u64, last: bool) -> Option<String> {
        let span = now_us.saturating_sub(self.diag.since_us);
        if !self.config.diag || span < if last { DIAG_FINAL_MIN_US } else { DIAG_US } {
            return None;
        }
        let secs = span as f32 / 1_000_000.0;
        let moving = alloc::format!(
            "{} lead {:.2} frames",
            self.mv.describe(),
            self.lead.unwrap_or(self.config.lead_frames)
        );
        let car_line = self.car_line();
        let d = &self.diag;
        let ms_per_frame = if d.new_frames > 0 {
            d.game_ms as f32 / d.new_frames as f32
        } else {
            0.0
        };
        let cost_avg = d.cost_sum_us.checked_div(u64::from(d.calls.n)).unwrap_or(0);
        let head = match self.head_kind {
            2 => "headset",
            1 if self.sim_move_from_us != 0 => "simulated+moving",
            1 => "simulated",
            _ => "none",
        };
        let line = alloc::format!(
            "vr diag {secs:.1}s{} rotation_by={} | calls {} threads={} on_home={} skipped={} same_frame={} game_ms/frame={ms_per_frame:.1} cost_us avg/max={cost_avg}/{} gone={} | timer {} timer_writes={} | head={head} | follow {}/{} read well, {}; camera offset {} times, x/y/z {} | {} | last {} | {}",
            if last { " (vr off)" } else { "" },
            if self.config.every_call { "every_call" } else { "timer" },
            d.calls.describe(secs),
            d.nthreads,
            d.home_calls,
            SKIPPED.swap(0, Ordering::Relaxed),
            d.same_frame,
            d.cost_max_us,
            d.gone,
            d.timer.describe(secs),
            d.timer_writes,
            self.follower.good,
            self.follower.samples,
            if self.follower.trusted { "trusted" } else { "not trusted" },
            self.attaches,
            self.off_range.map_or(String::from("-"), |(lo, hi)| alloc::format!(
                "{:.2}..{:.2}/{:.2}..{:.2}/{:.2}..{:.2}",
                lo.x, hi.x, lo.y, hi.y, lo.z, hi.z
            )),
            moving,
            head_line(&self.follower),
            alloc::format!("{} | {} | {}", self.lead_line(), self.room.line(), car_line),
        );
        // The reach measure (pose.rs; its counts go back to 0 here, once a diag).
        let line = if self.config.arms {
            alloc::format!("{line} | {}{}", pose::reach_note(), pose::slide_note())
        } else {
            line
        };
        self.diag.next_window(now_us);
        self.off_range = None;
        self.attaches = 0;
        self.mv = Moving::NONE;
        Some(line)
    }
}

/// The pistol the tests draw (Ctrl+Num9): the player's first one, a Girardi ES9.
const TEST_PISTOL: viper::Weapon = viper::Weapon::from_hash(0x362C_337E);

/// The gameplay camera's rotation (radians), from its command: what `Game::gameplay_camera` reads,
/// without a `Game` (and without its position and fov, which aren't used).
fn gameplay_rotation() -> Rotation {
    let mut a = Args::new();
    a.u32(ROT_ORDER);
    // SAFETY: GET_GAMEPLAY_CAM_ROT is `(i32 order) -> Vec3` (two result slots); called inside the
    // hook, after VIper set the mod up (from the timer, or with LIVE set).
    let v = unsafe { raw::call(&cmd::GET_GAMEPLAY_CAM_ROT, &a, 2) }.vec3();
    Rotation {
        pitch: v.x,
        roll: v.y,
        yaw: v.z,
    }
}

/// The movement stick as the game reads it now (`viper::controls::value` without a `Game`):
/// left/right (-1 to 1) and ahead/back (-1 ahead to 1 back).
fn stick_now() -> (f32, f32) {
    (
        control_now(viper::controls::MOVE_LR),
        control_now(viper::controls::MOVE_UD),
    )
}

/// One of the game's inputs as it reads it now (`viper::controls::value` without a `Game`).
/// Whether the player holds the aim now (home thread).
fn aims_now() -> bool {
    control_now(viper::controls::AIM) >= AIM_HELD
}

/// The brake in a vehicle, by the name beside the gas's (`INPUT_VEH_ACCELERATE`, which VIper has).
/// Not seen in the game yet: a name the game does not know reads 0, and the gas, the steering and
/// the speed still tell.
const VEH_BRAKE: viper::controls::Control = viper::controls::Control::named("INPUT_VEH_BRAKE");

fn control_now(c: viper::controls::Control) -> f32 {
    let mut a = Args::new();
    a.i32(0).u32(c.hash());
    // SAFETY: GET_CONTROL_NORMAL is `(i32 pad, u32 control) -> f32`; called inside the hook, with
    // LIVE set. It only reads the game's last input update.
    unsafe { raw::call(&cmd::GET_CONTROL_NORMAL, &a, 1) }.f32()
}

/// Keeps one of the game's inputs from it until its next input update (`viper::controls::disable`
/// without a `Game`): asked at every hook call for as long as it is to last, as VIper does for the
/// controls its menu is in the way of.
fn control_off(c: viper::controls::Control) {
    let mut a = Args::new();
    a.i32(0).u32(c.hash()).bool(false);
    // SAFETY: DISABLE_CONTROL_ACTION is `(i32 pad, u32 control, bool)`; called inside the hook, with
    // LIVE set. It takes the game's own locks (VIper's controls.rs), from any of its threads.
    unsafe { raw::call(&cmd::DISABLE_CONTROL_ACTION, &a, 0) };
}

/// Milliseconds of game time (`viper::commands::game_timer` without a `Game`). It moves once per
/// game frame, so two hook calls that read the same value ran in the same frame.
fn game_timer() -> u32 {
    // SAFETY: GET_GAME_TIMER is `() -> i32`; called inside the hook, after VIper set the mod up
    // (from an action or the timer, or with LIVE set).
    unsafe { raw::call(&cmd::GET_GAME_TIMER, &Args::new(), 1) }.u32()
}

// --- The dot where the bullet will hit (0.9.16 to 0.9.20) -------------------------------------
//
// 0.9.16 to 0.9.18 tried the game's particle effects for it: none shows as a dot (0.9.18's
// captures: from the eyes, nothing at all). Since 0.9.19 the dot is a small picture made here
// (`Game::create_texture`) that the game's own UI shows (`Game::show_image`) where the place the
// gun's line meets is on screen, worked out from the view the last frame was drawn from. The
// headset shows the game's picture, so the dot is in it too.
//
// With a host that takes the interface off the picture and shows it on a panel, the dot went with it
// to where the panel is: for a shot straight ahead 9 degrees too low, and for one 20 degrees to the
// side 17 from it. On foot the host draws it in the world now (aimdot.rs); this one is left for an
// older host, vehicles, Gamepad mode and the view from behind.

/// The ids of the dot's two images on screen: the dot, and the mark on the muzzle (hands test).
const DOT_IMAGE: u32 = 0x5644_0001;
/// The side of the dot's picture (pixels) and of the dot on the UI's 1920 x 1080 screen at size 1.
const DOT_PX: u32 = 32;
const DOT_SIDE: f32 = 14.0;
/// The UI's own pixels for one of the 1920 x 1080 used here: this game's UI is 3840 x 2160
/// whatever the window's size (0.9.19's captures: everything at half the place and half the size).
const DOT_UI: f32 = 2.0;
/// The sizes Shift+NumMenos goes through (times `aim_dot_scale`).
const DOT_SIZES: [f32; 4] = [1.0, 1.6, 2.5, 0.6];
/// Whether the dot is on (the setting `aim_dot`, then Ctrl+Num0).
static DOT_ON: AtomicBool = AtomicBool::new(true);
/// Which of [`DOT_SIZES`] the dot has (Shift+NumMenos adds one).
static DOT_PICK: AtomicU32 = AtomicU32::new(0);
static DOT_SCALE: AtomicU32 = AtomicU32::new(0x3F80_0000);
static DOT_FAR: AtomicU32 = AtomicU32::new(0x437A_0000);
/// How solid the dot is painted (`aim_dot_alpha` as 51 to 255; 255: as before).
static DOT_ALPHA: AtomicU32 = AtomicU32::new(255);
/// Whether the dot's task runs.
static DOT_TASK: AtomicBool = AtomicBool::new(false);
/// Where the two images are on screen now (0: not shown; see [`dot_pack`]).
static DOT_SHOWN: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Counts for the log: runs with a gun line, lines that met something, runs with the dot on
/// screen, the last distance (bits of an f32, metres).
static DOT_RUNS: AtomicU32 = AtomicU32::new(0);
static DOT_HITS: AtomicU32 = AtomicU32::new(0);
static DOT_DRAWN: AtomicU32 = AtomicU32::new(0);
static DOT_LAST_M: AtomicU32 = AtomicU32::new(0);

/// One of the dot's pictures: asked of the game, then ready (its dictionary and name hash).
#[derive(Default)]
struct DotPicture {
    asked: Option<(viper::textures::RuntimeTexture, u32)>,
    ready: Option<(viper::textures::TextureDict, u32)>,
    failed: bool,
    /// How solid it was painted ([`DOT_ALPHA`]; 0: not asked yet).
    alpha: u8,
}

/// `aim_dot_alpha` (0.2 to 1.0) as the most solid a pixel of the dot is.
fn dot_alpha(setting: f32) -> u8 {
    if setting.is_finite() {
        (setting.clamp(0.2, 1.0) * 255.0 + 0.5) as u8
    } else {
        255
    }
}

/// (`veh_seat_keep`) The kept seats into their file, if a change waits for it: once the vehicle stands
/// or the player is out of it, or `now`.
fn seats_write(g: &Game<'_>, now: bool) {
    if !seatkeep::waits() {
        return;
    }
    let due = FRAME.with(|f| f.keep.due(viper_rt::sys::now_us(), now));
    if let Some(cars) = due.flatten() {
        let build = viper_rt::link::game_timestamp();
        viper::log!("{}", seatkeep::write(g, &cars, build));
    }
}

/// Starts the dot's task (once per copy of the mod): it runs at every hook call from then on.
fn start_dot(g: &Game<'_>) {
    if DOT_TASK.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut pictures = [DotPicture::default(), DotPicture::default()];
    let mut phone_watch = phoneaim::Watch::default();
    let mut tool_watch = toolwatch::Watch::default();
    let _ = g.every(toolwatch::TICK_MS, move |_| {
        whichcar::find(viper_rt::sys::now_us());
        tool::find(viper_rt::sys::now_us());
        tool_watch.run(viper_rt::sys::now_us());
        Ok(Flow::Continue)
    });
    // (`veh_seat_keep`) The seats' file, after a change only.
    let _ = g.every(1000, |g| {
        seats_write(g, false);
        Ok(Flow::Continue)
    });
    let mut game_watch = minigame::Watch::default();
    let mut offer_watch = offers::Watch::default();
    let _ = g.every(1, move |g| {
        let now_us = viper_rt::sys::now_us();
        phone_watch.run(g, now_us);
        game_watch.run(g, now_us);
        offer_watch.run(g, now_us);
        match phoneaim::line(now_us) {
            Some((start, dir)) => phone_dot(g, &mut pictures, now_us, start, dir),
            None => dot_tick(g, &mut pictures),
        }
    });
    viper::log!("vr dot: task started");
}

/// The dot's picture: a disc of `rgb` with a dark rim, clear around it (RGBA, rows top down).
/// `alpha`: how solid the disc is (255: nothing seen through it), and the rim by as much.
fn dot_pixels(rgb: [u8; 3], alpha: u8) -> alloc::vec::Vec<u8> {
    let rim = (220 * u32::from(alpha) / 255) as u8;
    let mut px = alloc::vec::Vec::with_capacity((DOT_PX * DOT_PX * 4) as usize);
    let mid = (DOT_PX as f32 - 1.0) * 0.5;
    for y in 0..DOT_PX {
        for x in 0..DOT_PX {
            let (dx, dy) = (x as f32 - mid, y as f32 - mid);
            let r = libm::sqrtf(dx * dx + dy * dy);
            px.extend_from_slice(&if r <= 10.5 {
                [rgb[0], rgb[1], rgb[2], alpha]
            } else if r <= 14.5 {
                [0, 0, 0, rim]
            } else {
                [0, 0, 0, 0]
            });
        }
    }
    px
}

/// The picture `which` (0 the red dot, 1 the green mark) once the game has made it.
fn dot_picture(
    g: &Game<'_>,
    p: &mut DotPicture,
    which: usize,
) -> Option<(viper::textures::TextureDict, u32)> {
    // Painted for another `aim_dot_alpha` (changed in the settings): off the screen, let go of, and
    // made anew below. Never while the game is still making it.
    let alpha = DOT_ALPHA.load(Ordering::Relaxed).clamp(51, 255) as u8;
    if p.alpha != alpha && (p.ready.is_some() || p.failed) {
        if DOT_SHOWN[which].swap(0, Ordering::Relaxed) != 0 {
            g.hide_image(DOT_IMAGE + which as u32);
        }
        if let Some((tex, _)) = p.asked.take() {
            tex.release(g);
        }
        *p = DotPicture::default();
        return None;
    }
    if p.ready.is_some() || p.failed {
        return p.ready;
    }
    let Some((tex, hash)) = p.asked else {
        // A name of its own per copy of the mod: the one before may still be loaded.
        let name = alloc::format!("vivr_dot{which}_{:x}", game_timer());
        match g.create_texture(
            &name,
            DOT_PX,
            DOT_PX,
            &dot_pixels([[255, 30, 20], [40, 255, 60]][which], alpha),
        ) {
            Ok(tex) => {
                p.asked = Some((tex, viper::textures::hash(&name)));
                p.alpha = alpha;
            }
            Err(e) => {
                p.failed = true;
                p.alpha = alpha;
                viper::log!("vr dot: picture {which}: the game did not take it: {e}");
            }
        }
        return None;
    };
    if tex.failed(g) {
        p.failed = true;
        viper::log!("vr dot: picture {which}: the game could not make it");
    } else if let Some(dict) = tex.dict(g) {
        p.ready = Some((dict, hash));
        viper::log!(
            "vr dot: picture {which} ready (aim_dot_alpha {:.2})",
            f32::from(p.alpha) / 255.0
        );
    }
    p.ready
}

/// The axes right, forward, up of a view turned by `r` (yaw first, then pitch, then roll: what
/// `rotation_of` reads back).
fn dot_axes(r: Rotation) -> [Vec3; 3] {
    let fwd = viper_rt::math::look_direction(r);
    let right0 = Vec3::new(libm::cosf(r.yaw), libm::sinf(r.yaw), 0.0);
    let up0 = Vec3::new(
        right0.y * fwd.z - right0.z * fwd.y,
        right0.z * fwd.x - right0.x * fwd.z,
        right0.x * fwd.y - right0.y * fwd.x,
    );
    let (s, c) = (libm::sinf(r.roll), libm::cosf(r.roll));
    [right0 * c - up0 * s, fwd, up0 * c + right0 * s]
}

/// Where a place of the world is on the UI's 1920 x 1080 screen, seen from `view` (its fov is the
/// vertical one, degrees; the picture is 16:9: the host asks for a narrower view, viewport.rs, only
/// with the interface out of the picture). `None` behind the eyes or outside the picture.
fn dot_screen(view: &viper::CameraView, place: Vec3) -> Option<(f32, f32)> {
    let [right, fwd, up] = dot_axes(view.rotation);
    let d = place - view.position;
    let depth = d.dot(fwd);
    let t = libm::tanf(view.fov.to_radians() * 0.5);
    let seen = depth > 0.2 && t > 0.01 && t < 50.0;
    if !seen {
        return None;
    }
    let (x, y) = (
        d.dot(right) / (depth * t * (16.0 / 9.0)),
        d.dot(up) / (depth * t),
    );
    (x.abs() <= 1.0 && y.abs() <= 1.0).then_some((960.0 + 960.0 * x, 540.0 - 540.0 * y))
}

/// An image's place and side as one number (never 0), to tell when it moved.
fn dot_pack(x: f32, y: f32, side: f32) -> u64 {
    (1 << 63) | ((x as u64 & 0xFFFF) << 32) | ((y as u64 & 0xFFFF) << 16) | (side as u64 & 0xFFFF)
}

/// Puts image `which` with its middle at `at` (whole pixels), or takes it away (`None`).
fn dot_put(g: &Game<'_>, p: &mut DotPicture, which: usize, at: Option<(f32, f32)>, side: f32) {
    let shown = &DOT_SHOWN[which];
    let Some(((x, y), (dict, hash))) = at.zip(dot_picture(g, p, which)) else {
        if shown.swap(0, Ordering::Relaxed) != 0 {
            g.hide_image(DOT_IMAGE + which as u32);
        }
        return;
    };
    let (x, y) = (libm::roundf(x), libm::roundf(y));
    let pack = dot_pack(x, y, side);
    if shown.swap(pack, Ordering::Relaxed) != pack {
        let rect = viper::textures::ImageRect {
            x: (x - side * 0.5) * DOT_UI,
            y: (y - side * 0.5) * DOT_UI,
            width: side * DOT_UI,
            height: side * DOT_UI,
        };
        if let Err(e) = g.show_image(DOT_IMAGE + which as u32, dict, hash, rect) {
            viper::log!("vr dot: image {which} not shown: {e}");
        }
    }
}

/// Takes the dot's images off the screen (the dot off, no gun line, the arms no longer posed).
fn dot_hide(g: &Game<'_>) {
    for (which, shown) in DOT_SHOWN.iter().enumerate() {
        if shown.swap(0, Ordering::Relaxed) != 0 {
            g.hide_image(DOT_IMAGE + which as u32);
        }
    }
}

/// The dot's side on screen now (UI pixels).
fn dot_side() -> f32 {
    let pick = DOT_PICK.load(Ordering::Relaxed) as usize % DOT_SIZES.len();
    (DOT_SIDE * DOT_SIZES[pick] * f32::from_bits(DOT_SCALE.load(Ordering::Relaxed)))
        .clamp(2.0, 400.0)
}

/// Ctrl+Num0: the dot on or off.
fn dot_switch(g: &Game<'_>) -> Result<()> {
    let on = !DOT_ON.load(Ordering::Relaxed);
    DOT_ON.store(on, Ordering::Relaxed);
    start_dot(g);
    if !on {
        dot_hide(g);
    }
    viper::log!(
        "vr dot: {} from now | {}",
        if on { "on" } else { "off" },
        dot_note()
    );
    g.notify(if on {
        "VR: aim dot ON"
    } else {
        "VR: aim dot OFF"
    })
}

/// Shift+NumMenos: the dot's next size (and the dot on).
fn dot_next(g: &Game<'_>) -> Result<()> {
    DOT_PICK.store(
        (DOT_PICK.load(Ordering::Relaxed) + 1) % DOT_SIZES.len() as u32,
        Ordering::Relaxed,
    );
    DOT_ON.store(true, Ordering::Relaxed);
    start_dot(g);
    viper::log!(
        "vr dot: side {:.0} of the screen's 1920 from now | {}",
        dot_side(),
        dot_note()
    );
    g.notify(&alloc::format!("VR: aim dot: size {:.0}", dot_side()))
}

/// For the log: what the dot did so far.
fn dot_note() -> String {
    let at = |n: u64| {
        if n == 0 {
            String::from("not shown")
        } else {
            alloc::format!("at [{}, {}]", (n >> 32) & 0xFFFF, (n >> 16) & 0xFFFF)
        }
    };
    alloc::format!(
        "dot: {}, side {:.0}, {} runs with a gun line, {} lines met something, {} runs with the dot on screen, last {:.2} m ahead, dot {}, muzzle mark {}",
        if DOT_ON.load(Ordering::Relaxed) { "on" } else { "off" },
        dot_side(),
        DOT_RUNS.load(Ordering::Relaxed),
        DOT_HITS.load(Ordering::Relaxed),
        DOT_DRAWN.load(Ordering::Relaxed),
        f32::from_bits(DOT_LAST_M.load(Ordering::Relaxed)),
        at(DOT_SHOWN[0].load(Ordering::Relaxed)),
        at(DOT_SHOWN[1].load(Ordering::Relaxed))
    )
}

/// How far each side of the character is free (follow.rs), from `at` (its middle).
fn look_around(g: &Game<'_>, at: Vec3, now_us: u64) -> Option<follow::Around> {
    let from = at - Vec3::new(0.0, 0.0, TURN_LOOK_DOWN_M);
    if !from.is_finite() {
        return None;
    }
    let me = g.player().ok().map(|p| p.entity());
    let hits = viper::query::Hits::MAP
        | viper::query::Hits::VEHICLES
        | viper::query::Hits::PEDS
        | viper::query::Hits::OBJECTS;
    let free = core::array::from_fn(|k| {
        let n = follow::side(k);
        let to = from + Vec3::new(n[0], n[1], 0.0) * follow::LOOK_M;
        match g.raycast(from, to, hits, me.as_ref()) {
            Ok(None) => follow::LOOK_M,
            Ok(Some(h)) => (h.position - from).length().min(follow::LOOK_M - 0.01),
            Err(_) => 0.0,
        }
    });
    Some(follow::Around {
        from: [at.x, at.y],
        free,
        at_us: now_us.max(1),
    })
}

/// The walls between the character (its middle at `at`) and its eyes (wall.rs): what stands still,
/// and doors, moving or not (`eye_doors`). Not people, who walk about, nor loose things, as the gun
/// in the hands may be one; and a vehicle that moves (a boat with the player on board) is somewhere
/// else by the next frame.
fn look_ahead(g: &Game<'_>, at: Vec3, eye: Vec3) -> [Option<wall::Wall>; 2] {
    const STILL_MPS: f32 = 0.3;
    let me = g.player().ok().map(|p| p.entity());
    let hits = viper::query::Hits::MAP | viper::query::Hits::VEHICLES;
    let still = |a: Vec3, b: Vec3| {
        let hit = g.raycast(a, b, hits, me.as_ref()).ok().flatten()?;
        let speed = hit.entity.as_ref().and_then(|e| e.speed().ok());
        speed
            .is_none_or(|v| v < STILL_MPS)
            .then_some((hit.position, hit.normal))
    };
    // A ray of their own: the gun in the hands would hide the wall behind it from the other.
    let door = |a: Vec3, b: Vec3| {
        wall::past_loose(a, b, |a, b| {
            let hit = g
                .raycast(a, b, viper::query::Hits::OBJECTS, me.as_ref())
                .ok()
                .flatten()?;
            let size = hit.entity.as_ref().and_then(grab::standing_box);
            let counts = size.is_some_and(|(lo, hi)| wall::like_a_door(lo, hi));
            if let (true, Some((lo, hi))) = (counts, size) {
                let n = wall::met_door();
                if n < 6 {
                    let d = hi - lo;
                    viper::log!(
                        "vr eyes: a door before them, {:.2} x {:.2} x {:.2} m, {:.2} m from the body",
                        d.x, d.y, d.z, (hit.position - a).length()
                    );
                }
            }
            Some((hit.position, hit.normal, counts))
        })
    };
    let doors = wall::doors();
    wall::look(at, eye, |a, b| {
        wall::first(a, still(a, b), if doors { door(a, b) } else { None })
    })
}

/// The ground under the character (its middle at `at`) and its eyes (ground.rs): the map only, not
/// people, loose things or vehicles, which are gone by the next frame.
fn look_down(g: &Game<'_>, at: Vec3, up_z: f32, eye: Vec3) -> Option<ground::Floor> {
    let me = g.player().ok().map(|p| p.entity());
    ground::look(at, up_z, eye, |a, b| {
        let hit = g
            .raycast(a, b, viper::query::Hits::MAP, me.as_ref())
            .ok()
            .flatten()?;
        Some((hit.position, hit.normal))
    })
}

/// (clearway.rs) How far the way to a view from behind is free: the map, vehicles that stand
/// still (not the player's own when seated), and doors (`eye_doors`). `None`: the game gave no
/// answer.
fn look_behind(g: &Game<'_>, want: clearway::Want, kept: Option<u8>) -> Option<clearway::Room> {
    const STILL_MPS: f32 = 0.3;
    let player = g.player().ok()?;
    let own = if want.seated {
        player.vehicle().ok().flatten().map(|v| v.entity())
    } else {
        None
    };
    let skip = own.unwrap_or_else(|| player.entity());
    let hits = viper::query::Hits::MAP | viper::query::Hits::VEHICLES;
    let doors = wall::doors();
    clearway::look(want, kept, |a, b| {
        let hit = g.raycast(a, b, hits, Some(&skip)).map_err(|_| ())?;
        let still = hit.filter(|h| {
            let speed = h.entity.as_ref().and_then(|e| e.speed().ok());
            speed.is_none_or(|v| v < STILL_MPS)
        });
        let mut met = still.map(|h| (h.position - a).length());
        if doors {
            let door = wall::past_loose(a, b, |a, b| {
                let hit = g
                    .raycast(a, b, viper::query::Hits::OBJECTS, Some(&skip))
                    .ok()
                    .flatten()?;
                let size = hit.entity.as_ref().and_then(grab::standing_box);
                let counts = size.is_some_and(|(lo, hi)| wall::like_a_door(lo, hi));
                Some((hit.position, hit.normal, counts))
            });
            if let Some((at, _)) = door {
                let d = (at - a).length();
                met = Some(met.map_or(d, |m| m.min(d)));
            }
        }
        Ok(met)
    })
}

/// Whether the body can go round the eyes from `at` (its middle) facing `heading`: nothing solid
/// within its reach on any of eight sides of the eye point.
fn room_to_turn(g: &Game<'_>, at: Vec3, heading: f32) -> bool {
    let [x, y] = [0, 1].map(|k| f32::from_bits(TURN_EYE[k].load(Ordering::Relaxed)));
    let eye = at + turn(heading, Vec3::new(x, y, -TURN_LOOK_DOWN_M));
    let far = libm::hypotf(x, y) + TURN_BODY_M;
    if !eye.is_finite() || !(far < 1.5) {
        return false;
    }
    let me = g.player().ok().map(|p| p.entity());
    let hits = viper::query::Hits::MAP
        | viper::query::Hits::VEHICLES
        | viper::query::Hits::PEDS
        | viper::query::Hits::OBJECTS;
    (0..8).all(|k| {
        let to = eye
            + turn(
                k as f32 * core::f32::consts::FRAC_PI_4,
                Vec3::new(0.0, far, 0.0),
            );
        matches!(g.raycast(eye, to, hits, me.as_ref()), Ok(None))
    })
}

/// The line the dot is put along: where it starts and where it points (world).
struct AimLine {
    start: Vec3,
    dir: Vec3,
}

/// Gamepad mode (control.rs): the game aims its shots with its own camera (the right stick), which
/// is not the one drawn: the view is the head's. With VR on and a weapon in the hand, the line
/// that camera looks along, so the dot shows in the view where the game's aim is. `None`: no weapon
/// in the hand, VR off, the VR menu open, or the camera's place does not read.
fn pad_aim_line(g: &Game<'_>) -> Option<AimLine> {
    let armed = reload::armed(viper_rt::sys::now_us());
    if !armed || !LIVE.load(Ordering::Acquire) || vrmenu::is_open() {
        return None;
    }
    let cam = g.gameplay_camera();
    let dir = viper_rt::math::look_direction(cam.rotation);
    (cam.position.is_finite() && dir.is_finite()).then_some(AimLine {
        start: cam.position,
        dir,
    })
}

/// One run of the dot's task while the phone aims (phoneaim.rs), whatever `aim_dot` says: the phone's
/// line is followed. Its end is marked in the world by the host; only with a host that cannot, here in
/// the interface: red, and green on a vehicle that RB scans now.
fn phone_dot(
    g: &Game<'_>,
    pictures: &mut [DotPicture; 2],
    now_us: u64,
    start: Vec3,
    dir: Vec3,
) -> Result<Flow> {
    let (ahead, vehicle) = phoneaim::follow(g, now_us, start, dir);
    if guide::has_aim() {
        dot_hide(g);
        return Ok(Flow::Continue);
    }
    let at = dot_screen(&g.rendered_camera(), start + dir * ahead);
    let side = dot_side();
    let [red, green] = pictures;
    dot_put(g, red, 0, at.filter(|_| !vehicle), side);
    dot_put(g, green, 1, at.filter(|_| vehicle), side);
    Ok(Flow::Continue)
}

/// One run of the dot: with a gun in the hands posed here, the dot where the first thing the
/// gun's line meets is on screen (the end of the line while it meets nothing). In the hands test
/// a second, green mark goes on the muzzle: it shows in the captures whether the places on screen
/// are worked out right.
fn dot_tick(g: &Game<'_>, pictures: &mut [DotPicture; 2]) -> Result<Flow> {
    // Gamepad mode, or the view from behind (control.rs): the dot is the game's own aim, where
    // its camera looks.
    let line = if control::hands_off() {
        pad_aim_line(g)
    } else {
        pose::gun_line()
            .filter(|_| DOT_ON.load(Ordering::Relaxed) && pose::hand_aim())
            .map(|l| AimLine {
                start: l.start,
                dir: l.dir,
            })
    };
    let Some(l) = line else {
        dot_hide(g);
        return Ok(Flow::Continue);
    };
    let runs = DOT_RUNS.fetch_add(1, Ordering::Relaxed);
    let far = f32::from_bits(DOT_FAR.load(Ordering::Relaxed));
    let me = g.player().ok().map(|p| p.entity());
    let hits = viper::query::Hits::MAP
        | viper::query::Hits::VEHICLES
        | viper::query::Hits::PEDS
        | viper::query::Hits::OBJECTS;
    let ahead = match g.raycast(
        l.start + l.dir * 0.3,
        l.start + l.dir * far,
        hits,
        me.as_ref(),
    ) {
        Ok(Some(hit)) => {
            DOT_HITS.fetch_add(1, Ordering::Relaxed);
            within((hit.position - l.start).length(), 0.3, far)
        }
        _ => far,
    };
    DOT_LAST_M.store(ahead.to_bits(), Ordering::Relaxed);
    let now_us = viper_rt::sys::now_us();
    aimdot::met(now_us, ahead);
    // The host draws it in the world.
    if !control::hands_off() && aimdot::is_placed(now_us) {
        dot_hide(g);
        DOT_DRAWN.fetch_add(1, Ordering::Relaxed);
        if runs.is_multiple_of(300) {
            viper::log!("vr dot: {} | {}", aimdot::note(), dot_note());
        }
        return Ok(Flow::Continue);
    }
    let view = g.rendered_camera();
    let side = dot_side();
    let [dot, mark] = pictures;
    let at = dot_screen(&view, l.start + l.dir * ahead);
    dot_put(g, dot, 0, at, side);
    let test = pose::mode() == pose::SIM;
    dot_put(
        g,
        mark,
        1,
        dot_screen(&view, l.start).filter(|_| test),
        libm::roundf(side * 0.6).max(2.0),
    );
    if at.is_some() {
        DOT_DRAWN.fetch_add(1, Ordering::Relaxed);
    }
    if runs.is_multiple_of(60) {
        viper::log!(
            "vr dot: fov {:.1}, eyes [{:.2}, {:.2}, {:.2}], muzzle [{:.2}, {:.2}, {:.2}] | {}",
            view.fov,
            view.position.x,
            view.position.y,
            view.position.z,
            l.start.x,
            l.start.y,
            l.start.z,
            dot_note()
        );
    }
    Ok(Flow::Continue)
}

/// [`FRAME`] could not be taken in time (a hook call that holds it is stuck): nothing changed. Says
/// so on screen, as the other refusals do (VIper's own text for `Error::Busy` blames another mod).
fn busy(g: &Game<'_>) -> Error {
    let _ = g.notify("VR: busy, press again");
    Error::Refused("the VR camera was busy; nothing changed")
}

/// Runs on every call of VIper's hook entry (see `register!` above), on whatever worker thread the
/// game ran the cheat-input job, before VIper's dispatcher. Never waits: while the home thread
/// holds [`FRAME`], this call is skipped (counted in the report).
fn on_hook_call() {
    // The first hook call of a copy comes before VIper's dispatcher has put the link in, and
    // everything below (the clock first of all) goes through the link.
    if !viper_rt::link::is_linked() {
        return;
    }
    let now_us = viper_rt::sys::now_us();
    // The settings menu's input (vrmenu.rs).
    vrmenu::on_hook_call(now_us);
    // What is pressed while the phone is out (phonewatch.rs, the log only).
    phonewatch::on_hook_call(now_us);
    // The game's own arm solver: a block bit left set is cleared once the arms stop.
    // SAFETY: inside the hook; the local player's ped right now (checked there).
    unsafe { pose::block_tick(viper_rt::engine::local_ped(), now_us) };
    // The game's idle gestures are blocked for the player while the arms are posed here.
    // SAFETY: inside the hook; the local player's ped right now (checked there).
    unsafe { pose::idle_tick(viper_rt::engine::local_ped(), now_us) };
    // The timer of the weapon in the hand (cadence.rs).
    cadence::tick();
    memok::report(now_us);
    probe::tick(now_us);
    // The game's own first-person view, held while switched on (camfind.rs).
    camfind::hold();
    // The game's own camera, kept while it is recorded (camrec.rs).
    camrec::tick();
    for line in force::tick(now_us, force_sample) {
        viper::log!("{line}");
    }
    for line in sidestep::tick(now_us, sidestep_sample) {
        viper::log!("{line}");
    }
    if let Some(line) = pose::shot_line() {
        viper::log!("{line}");
    }
    // The search for the game's other copy of the arm (0.9.23): its report, once done.
    if let Some(report) = scan::take_report() {
        for line in report.lines() {
            viper::log!("{line}");
        }
    }
    // The search for the game's first-person camera (0.9.56): its report, once done.
    if let Some(report) = camfind::take_report() {
        for line in report.lines() {
            viper::log!("{line}");
        }
    }
    // The frame the main viewport is made from (0.9.57): the copy asked for, once taken.
    if let Some(report) = viewport::take_dump() {
        for line in report.lines() {
            viper::log!("{line}");
        }
    }
    // The sleeve's diagnosis: the arms' gap to the game's own, four times a second.
    if pose::gap_on() {
        let at = GAP_REPORT_US.load(Ordering::Relaxed);
        if now_us >= at
            && GAP_REPORT_US
                .compare_exchange(at, now_us + 250_000, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            if let Some(note) = pose::gap_note(now_us) {
                viper::log!("vr gap: {note}");
            }
        }
    }
    if pose::mode() == pose::SIM {
        // SAFETY: inside the hook; the local player's ped right now.
        if let Some(line) = unsafe { pose::prepare(viper_rt::engine::local_ped()) } {
            viper::log!("{line}");
        }
        // The counts once, a few seconds into the test (0.9.6's never reached the log: the game
        // closed before the test went off).
        let at = ARM_REPORT_US.load(Ordering::Relaxed);
        if at != 0
            && now_us >= at
            && ARM_REPORT_US
                .compare_exchange(at, 0, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            viper::log!("vr arms: 5 s into the test | {}", pose::describe());
        }
    }
    let in_scene = scene::live();
    if !in_scene && !LIVE.load(Ordering::Acquire) {
        return;
    }
    let thread = viper_rt::sys::thread_id();
    gate::wait(game_timer);
    let now_us = viper_rt::sys::now_us();
    match FRAME.try_with(thread, |f| {
        if in_scene {
            f.on_scene(now_us)
        } else {
            f.on_call(now_us, thread)
        }
    }) {
        Some(events) => log_events(events),
        None => {
            SKIPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

// --- Registration and actions ----------------------------------------------------------------------

#[cfg_attr(test, allow(dead_code))]
fn register(m: &mut Mod) {
    m.author("Axel")
        .description("VR: first-person camera that follows your head");
    let config = Config::from_mod(m);
    viewport::set_global_cam(config.global_cam);
    synced::set_wanted(config.synced_eyes && !config.larpvr_view);
    viewport::set_alternate(config.alternate_eyes && !config.larpvr_view);
    viewport::set_external(config.larpvr_view);
    if config.larpvr_view {
        viper::log!("vr: larpvr_view = true: larp-vr turns the view by the head and moves it (6DoF, eyes); this camera keeps the body's heading");
    }
    viper::log!(
        "vr: settings global_cam={} synced_eyes={} alternate_eyes={}",
        config.global_cam,
        config.synced_eyes,
        config.alternate_eyes
    );
    viper::log!(
        "vr: settings camera={} third_distance={} third_height={} third_side={} veh_camera={} third_veh_distance={} third_veh_height={} crash_cinematic={} veh_entry_hide={} veh_ride={} veh_entry_view={} veh_exit_out={} veh_exit_unseen={} pad_look={} veh_calm_entry={} body_with_view={} crouch_free={} veh_entry_soon={} veh_phone_hand={} veh_tool_view={} veh_calm_view={} veh_out_dark={} fall_calm={} eye_ground={}",
        third::word(config.third),
        config.third_distance,
        config.third_height,
        config.third_side,
        third::word(config.veh_third),
        config.third_veh_distance,
        config.third_veh_height,
        slowmo::word(config.crash_show),
        config.veh_entry_hide,
        bumps::word(config.veh_ride),
        third::word(config.veh_entry_third),
        config.veh_exit_out,
        config.veh_exit_unseen,
        config.pad_look,
        config.veh_calm_entry,
        match config.body_with_view {
            None => "auto",
            Some(true) => "true",
            Some(false) => "false",
        },
        config.crouch_free,
        config.veh_entry_soon,
        config.veh_phone_hand,
        tool::word(config.veh_tool_view),
        config.veh_calm_view,
        config.veh_out_dark,
        config.fall_calm,
        bool_setting(m, "eye_ground", true)
    );
    // How the game is played (control.rs): over every gesture's own setting below.
    let controls = m
        .setting("control_mode")
        .and_then(control::parse)
        .unwrap_or(control::Mode::Motion);
    control::set(controls);
    viper::log!("vr controls: {}", control::line(controls));
    holster::configure(
        bool_setting(m, "holster", true),
        bool_setting(m, "holster_instant", true),
        f32_setting(m, "holster_size", 1.0, 0.5, 2.0),
    );
    holster::configure_all(bool_setting(m, "instant_draw", false));
    holster::set_drop_failed(bool_setting(m, "holster_drop_failed", true));
    holster::configure_car(
        bool_setting(m, "veh_draw", true),
        bool_setting(m, "veh_gun_stays", true),
    );
    viper::log!("vr: settings {}", holster::settings_line());
    // The settings in effect (viper.toml's `[mod]` wins over viper_vr.toml; a value that doesn't
    // read is the default), so a test log says what was tested.
    viper::log!(
        "vr: settings fov={} fov_from_headset={} mouse_pitch={} invert_roll={} foot={}/{} veh={}/{} near_clip={} veh_near_clip={} every_call={} diag={} hide_body={} hide_on_fall={} follow_head={} eye={}/{} veh_eye={}/{} head_smooth={} turn_body={} turn={}/{} head_move={} run_forward={} lead_frames={} auto_lead={} head_root={} arms={} arms_in_vehicle={} arms_on_fall={} strafe={} sidestep={} sidestep_armed={} hand_turn={} hand={}/{} hand_tune={}/{}/{} shoulder_follow={} clothes_follow={} arm_frame={} body_follow={} twin_follow={} arm_follow={} arm_model={} hand_aim={} hand_move={} aim_record={} aim_dot={} dot={}/{} arm_gap={} arm_early={} arm_early_layers={} arm_hinge={} arm_game_solver={} arm_game_idles={} snap_turn={} sharp={} postfx={} rt_ab={}x{} camera_lead={} head_position={} head_hide={} body_lean={} body_test_s={} body_layers={} eye_follow={} player_height={} arm_length={}",
        config.fov,
        config.fov_from_headset,
        config.mouse_pitch,
        config.invert_roll,
        config.foot_height,
        config.foot_forward,
        config.veh_height,
        config.veh_forward,
        config.near_clip,
        config.veh_near_clip,
        config.every_call,
        config.diag,
        config.hide_body,
        config.hide_on_fall,
        config.follow_head,
        config.eye_forward,
        config.eye_up,
        config.veh_eye_forward,
        config.veh_eye_up,
        config.head_smooth,
        config.turn_body,
        config.turn_angle,
        config.turn_speed,
        match config.head_move {
            HeadMove::Attach => "attach",
            HeadMove::Coord => "coord",
            HeadMove::Rare => "raro",
        },
        config.run_forward,
        config.lead_frames,
        config.auto_lead,
        config.head_root,
        config.arms,
        config.arms_in_vehicle,
        config.arms_on_fall,
        config.strafe,
        config.sidestep.map_or_else(|| String::from("off"), sidestep::Method::name),
        config.sidestep_armed,
        config.hand_turn,
        config.hand_back,
        config.hand_depth,
        config.hand_tune[0],
        config.hand_tune[1],
        config.hand_tune[2],
        config.shoulder_follow,
        config.clothes_follow,
        config.arm_frame,
        config.body_follow,
        config.twin_follow,
        config.arm_follow,
        config.arm_model.map_or("off", model_word),
        config.hand_aim,
        config.hand_move,
        ["off", "watch", "fake"][config.aim_record.unwrap_or(0).min(2) as usize],
        match config.aim_dot {
            None => String::from("off"),
            Some(0) => String::from("auto"),
            Some(h) => alloc::format!("{h:#x}"),
        },
        config.aim_dot_scale,
        config.aim_dot_far,
        config.arm_gap,
        config.arm_early,
        config.arm_early_layers,
        config.arm_hinge,
        config.arm_game_solver,
        config.arm_game_idles,
        config.snap_turn,
        config.sharp,
        config.postfx,
        config.rt_ab,
        config.rt_ab_rounds,
        config.camera_lead,
        config.head_position,
        config.head_hide.word(),
        config.body_lean,
        config.body_test_s,
        config.body_layers,
        config.eye_follow,
        config.player_height,
        config.arm_length
    );
    viper::log!(
        "vr eyes: eye_follow={} (camera on the eyes of the head bone, turned to the view; on foot, with camera_lead={}), followed up {:.2} s, side {:.2} s, ahead {:.2} s, taken at once past {:.1} m; run_forward {} while on",
        config.eye_follow,
        config.camera_lead,
        config.eye_follow_up,
        config.eye_follow_side,
        config.eye_follow_fwd,
        eyes::SNAP_M,
        if config.eye_follow && config.camera_lead { "not used" } else { "used" }
    );
    viper::log!(
        "vr car: settings veh_cockpit={} veh_tilt={} veh_lean={} veh_follow={} veh_fade={} veh_keep_view={} veh_turn_gain={} veh_sit_turn={}",
        config.veh_cockpit,
        config.veh_tilt,
        config.veh_lean,
        config.veh_follow,
        config.veh_fade,
        config.veh_keep_view,
        config.veh_turn_gain,
        config.veh_sit_turn
    );
    viper::log!("vr aim hold: aim_hold={}", config.aim_hold);
    viper::log!(
        "vr: steady_view={} (on foot the view turns only with the head and the right stick), turn_rate={} deg a second (0: the game's own)",
        config.steady_view,
        config.turn_rate
    );
    viper::log!(
        "vr third stick: third_stick={} (on foot from behind; steps: a flick turns the view {:.0} deg round the character, pulled back it goes behind it; smooth: the view goes round, over and under it as the stick is pushed, like the game's camera, third_updown={}, third_turn_rate={} deg a second at the stick's end (0: as the game), third_curve={} of its ball, tilted by third_tilt={} of it, {} deg at most; while the character moves it goes back behind them by itself, third_come_most={} deg a second at the most)",
        config.third_stick.word(),
        thirdstick::STEP.to_degrees(),
        if config.third_updown_game {
            "game (ahead looks up, the view goes down)"
        } else {
            "over (ahead goes up over the character)"
        },
        config.third_turn_rate,
        config.third_curve,
        config.third_tilt,
        config.third_tilt_most,
        config.third_come_most
    );
    DOT_ON.store(config.aim_dot.is_some(), Ordering::Relaxed);
    DOT_SCALE.store(config.aim_dot_scale.to_bits(), Ordering::Relaxed);
    DOT_FAR.store(config.aim_dot_far.to_bits(), Ordering::Relaxed);
    DOT_ALPHA.store(
        u32::from(dot_alpha(config.aim_dot_alpha)),
        Ordering::Relaxed,
    );
    pose::set_shoulder_follow(config.shoulder_follow);
    pose::set_clothes_follow(config.clothes_follow);
    pose::set_frame_write(config.arm_frame);
    pose::set_body_follow(config.body_follow);
    pose::set_twin_follow(config.twin_follow);
    pose::set_arm_follow(config.arm_follow);
    pose::set_gap(config.arm_gap);
    pose::set_early_wanted(config.arm_early, config.arm_early_layers);
    pose::set_hinge(config.arm_hinge);
    fingers::set_on(config.fingers);
    fingers::set_flip(config.finger_flip);
    viper::log!(
        "vr: fists={} (empty hands on foot: the triggers make fists, a fast swing punches; host 0.5.23 or puente.3)",
        config.fists
    );
    pose::set_game_solver(config.arm_game_solver);
    pose::set_game_idles(config.arm_game_idles);
    pose::set_model_mode(
        config.arm_model.unwrap_or(pose::MODEL_LEAVE),
        config.arm_model.is_some(),
    );
    pose::set_hand_aim(config.hand_aim);
    // Two-handed weapons (twohand.rs): on unless `two_hand = false`.
    twohand::set_palm(config.hand_back, config.hand_depth);
    reload::set_on(bool_setting(m, "reload_hand", true));
    // Shots kick the gun in the hands (kick.rs), the magazine in the left hand (magazine.rs) and
    // its fingers on each gun (arsenal.rs), from larp-vr 0.9.34.
    kick::set(f32_setting(m, "gun_kick", 1.0, 0.0, 2.0));
    kick::set_rumble(bool_setting(m, "gun_rumble", true));
    magazine::set_show(bool_setting(m, "mag_show", true));
    magazine::set_sounds(bool_setting(m, "reload_sounds", true));
    magazine::set_only_hand(bool_setting(m, "reload_only_hand", false));
    action::set_slide(bool_setting(m, "rack_slide", true));
    action::set_pump(bool_setting(m, "pump_shots", true));
    action::set_loose(bool_setting(m, "loose_rounds", true));
    blade::set_on(bool_setting(m, "blade_swing", true));
    barrels::set_on(bool_setting(m, "break_open", true));
    action::set_bolt(bool_setting(m, "pull_bolt", true));
    magazine::set_drops(bool_setting(m, "mag_drops", true));
    offhand::set_on(bool_setting(m, "gun_on_back", true));
    handback::set_steal(f32_setting(m, "fingers_back_test", 0.0, 0.0, 1.0));
    handback::set(
        bool_setting(m, "fingers_back", true),
        f32_setting(m, "fingers_back_after", 0.0, 0.0, 600.0),
    );
    climb::set_on(bool_setting(m, "climb_hands", true));
    gate::set_on(bool_setting(m, "early_wait", true));
    grab::set_on(bool_setting(m, "hand_grab", true));
    door::set_on(bool_setting(m, "hand_doors", true));
    carhandle::set(
        m.setting("grab_by_hand")
            .and_then(carhandle::parse)
            .unwrap_or(1.0),
    );
    touch::set(
        m.setting("touch_people")
            .and_then(touch::parse)
            .unwrap_or(0.0),
    );
    phoneaim::set_on(bool_setting(m, "phone_aim", true));
    phoneaim::set_far(bool_setting(m, "phone_aim_far", true));
    phoneaim::set_world(bool_setting(m, "phone_aim_world", true));
    phoneready::set_on(bool_setting(m, "phone_aim_ready", true));
    offers::set_log(bool_setting(m, "offers_log", true));
    offers::set_mark(bool_setting(m, "offers_mark", false));
    phonehand::set_on(bool_setting(m, "phone_hand_calm", true));
    phoneleave::set_on(bool_setting(m, "phone_no_crouch", true));
    breathless::set_on(bool_setting(m, "no_breathless_blur", true));
    phoneblack::set(
        m.setting("phone_no_black")
            .and_then(phoneblack::parse)
            .unwrap_or(0.0),
    );
    guide::set_on(bool_setting(m, "guides", true));
    scope::set_on(bool_setting(m, "scope", true));
    scope::set_zoom(f32_setting(
        m,
        "scope_zoom",
        4.0,
        scope::ZOOM_MIN,
        scope::ZOOM_MAX,
    ));
    // The timers once a frame, whatever thread the game gives us (0.9.180; before, on the one frame
    // in four or five that came on the same thread: doors and things in the hands went in jerks).
    viper::set_home_stale_ms(if bool_setting(m, "every_frame", true) {
        8
    } else {
        500
    });
    ride::set_chute_turns(bool_setting(m, "chute_turns", true));
    throw::set_on(bool_setting(m, "hand_throw", true));
    firstshot::set_on(bool_setting(m, "first_shot_fast", true));
    keyhand::set_on(bool_setting(m, "key_by_hand", false));
    safe::set_on(bool_setting(m, "safe_view", true));
    wires::set_on(bool_setting(m, "wires_by_hand", false));
    onlyhands::set_on(bool_setting(m, "veh_tool_hands_only", true));
    firstshot::set_log(bool_setting(m, "first_shot_log", true));
    lead::set_seated(bool_setting(m, "seated", false));
    fingers::set_gun_poses(bool_setting(m, "gun_fingers", true));
    wheel::set_on(bool_setting(m, "wheel_3d", true));
    scene::set_on(bool_setting(m, "scenes_3d", true));
    scene::set_tilt(bool_setting(m, "scenes_tilt", false));
    bodysize::set_on(bool_setting(m, "drawn_size", true));
    scene::set_trace(bool_setting(m, "scene_trace", false));
    lookback::set_on(bool_setting(m, "look_back", true));
    wall::set_on(bool_setting(m, "eye_walls", true));
    wall::set_doors(bool_setting(m, "eye_doors", true));
    ground::set_on(bool_setting(m, "eye_ground", true));
    // (`test_time`, `test_weather`, samelight.rs) The same light at every launch.
    match samelight::parse_time(m.setting("test_time").unwrap_or("")) {
        Some(time) => samelight::set_time(time),
        None => viper::log!(
            "vr light: test_time = {} is no time of day (\"HH:MM\", or \"\" for off): nothing is done",
            m.setting("test_time").unwrap_or("")
        ),
    }
    match samelight::parse_weather(m.setting("test_weather").unwrap_or("")) {
        Ok(weather) => samelight::set_weather(weather.map(|w| w.0)),
        Err(()) => viper::log!(
            "vr light: test_weather = {} is no weather VIper knows ({}; \"\" for off): nothing is done",
            m.setting("test_weather").unwrap_or(""),
            samelight::names()
        ),
    }
    // (`detail_distance`, detail.rs) How far away trees and houses keep their detail.
    match m.setting("detail_distance").map(detail::parse) {
        Some(Some(scale)) => detail::set(scale),
        Some(None) => viper::log!(
            "vr detail: detail_distance = {} is no number (0, or 0.3 to 2.0): nothing is done",
            m.setting("detail_distance").unwrap_or("")
        ),
        None => {}
    }
    // (`traffic`, traffic.rs) Less traffic, to compare speed on one spot.
    match m.setting("traffic").map(traffic::parse) {
        Some(Some(part)) => traffic::set(part),
        Some(None) => viper::log!(
            "vr traffic: traffic = {} is no part of 1 (0.0 to 1.0, or a percentage): nothing is done",
            m.setting("traffic").unwrap_or("")
        ),
        None => {}
    }
    clearway::set_on(bool_setting(m, "third_walls", true));
    clearway::set_game(
        m.setting("third_place")
            .and_then(clearway::parse)
            .unwrap_or(true),
    );
    stock::set_level(f32_setting(
        m,
        "virtual_stock",
        stock::DEFAULT as f32,
        0.0,
        3.0,
    ));
    pose::set_grip_game(bool_setting(m, "grip_game", true));
    recoil::set_on(bool_setting(m, "recoil_off", true));
    recoil::set_early(bool_setting(m, "shake_early", true));
    spread::set_mode(f32_setting(m, "no_spread", spread::NONE as f32, 0.0, 2.0) as u32);
    // Weapons as fast as they should at every frame rate (cadence.rs, from Fire Rate Fix by lagman).
    let fire_rate = bool_setting(m, "fire_rate", true);
    cadence::set_on(fire_rate);
    memok::configure(
        bool_setting(m, "fast_checks", true),
        bool_setting(m, "checks_ab", false),
    );
    viper::log!("vr: fire_rate={fire_rate}");
    twohand::set_mode(if bool_setting(m, "two_hand", true) {
        twohand::ON
    } else {
        twohand::OFF
    });
    pose::set_hand_move(config.hand_move);
    pose::set_record_mode(config.aim_record.unwrap_or(0));
    if let Some(raw) = m.setting("sidestep") {
        let word = raw.trim().trim_matches('"').to_ascii_lowercase();
        if config.sidestep.is_none() && !matches!(word.as_str(), "" | "off" | "no" | "false" | "0")
        {
            viper::log!("vr: sidestep = '{word}' not understood (words joined by +, as in property+body): off");
        }
    }
    body::set_layers(config.body_layers);
    body::set_reach(config.reach_help);
    body::set_follow(config.body_lean);
    body::set_test(config.body_test_s);
    let _ = FRAME.with(|f| f.config = config);
    let shared: Shared = Rc::new(RefCell::new(State {
        config,
        enabled: false,
        paused_for_cutscene: false,
        other_view: OtherView::default(),
        other_from: None,
        cam: None,
        tick: None,
        attached: None,
        clip_third: false,
        clock: slowmo::Clock::NEW,
        cine: false,
        cancel: slowmo::Cancel::NEW,
        engine: car::Engine::NEW,
        seat: minigame::Seat::NEW,
        evidence: slowmo::Evidence::NEW,
        slow_kind: None,
        hidden: None,
        hidden_was: 255,
        handsonly: handsonly::State::new(),
        bodydata: bodydata::State::new(),
        strands: strands::State::new(),
        seen_on_screen: false,
        ever_seen: false,
        rendered_at: 0,
        refused_at: None,
        pending_off: false,
        wheel: false,
        wheel_since: 0,
        turning: false,
        turn_us: 0,
        turns: 0,
    }));

    // The settings menu (vrmenu.rs): Ctrl+Alt+M or both thumbsticks held in.
    vrmenu::register(m, shared.clone());
    // The VR menu as an app on the game's phone (phoneapp.rs), and how that phone works, for the log
    // (phonewatch.rs): only with the app, so that without it nothing of the two is in the game.
    let phone_app = bool_setting(m, "phone_app", true);
    phonewatch::register(m, phone_app && bool_setting(m, "phone_watch", true));
    phoneapp::register(m, phone_app);

    let s = shared.clone();
    m.action("toggle", Key::Numpad0, move |g| vron::pressed(g, &s));
    m.action("recenter", Key::Numpad5, |g| {
        FRAME
            .with(|f| f.want_recenter = true)
            .ok_or_else(|| busy(g))?;
        scene::restart();
        g.notify("VR: recentered")
    });
    m.action("simulate", Chord::new(Key::Numpad5).ctrl(), |g| {
        let (on, was_moving) = FRAME
            .with(|f| {
                f.simulate = !f.simulate;
                f.sim = [0.0; 3];
                f.want_recenter = true;
                scene::restart();
                // The simulated headset movement goes with the simulated head.
                let was_moving = f.sim_move_from_us != 0;
                f.sim_move_from_us = 0;
                (f.simulate, was_moving)
            })
            .ok_or_else(|| busy(g))?;
        viper::log!("vr: simulated head {}", if on { "on" } else { "off" });
        if was_moving {
            viper::log!("vr: simulated headset movement off");
        }
        g.notify(if on {
            "VR: simulated head ON (Num 4/6 turn, 8/2 up/down, 7/9 tilt)"
        } else {
            "VR: simulated head OFF"
        })
    });
    // With the simulated head on: a scripted headset movement (8 s rounds: down 0.45 m, forward
    // 0.25 m, right 0.20 m) fed in where a real headset's place comes in.
    m.action("simulate_move", Chord::new(Key::N).alt().ctrl(), |g| {
        let now = viper_rt::sys::now_us();
        let on = FRAME
            .with(|f| {
                f.sim_walk = false;
                f.sim_move_toggle(now)
            })
            .ok_or_else(|| busy(g))?;
        match on {
            Some(on) => {
                viper::log!(
                    "vr: simulated headset movement {}",
                    if on { "on" } else { "off" }
                );
                g.notify(if on {
                    "VR: simulated headset movement ON (crouch, forward, right; 8 s)"
                } else {
                    "VR: simulated headset movement OFF"
                })
            }
            None => {
                viper::log!(
                    "vr: simulated headset movement: the simulated head is off (Ctrl+Num5 first)"
                );
                g.notify("VR: turn on the simulated head first (Ctrl+Num5)")
            }
        }
    });

    // With the simulated head on: the simulated room walk (roomstep.rs `sim_walk`: a square of
    // 1.0 m ahead, 0.8 m right, back and left, 20 s a round), for the real steps in the room.
    m.action("simulate_walk", Chord::new(Key::L).alt().ctrl(), |g| {
        let now = viper_rt::sys::now_us();
        let on = FRAME
            .with(|f| {
                if f.sim_move_from_us != 0 && !f.sim_walk {
                    f.sim_move_toggle(now);
                }
                f.sim_walk = true;
                let r = f.sim_move_toggle(now);
                if r != Some(true) {
                    f.sim_walk = false;
                }
                r
            })
            .ok_or_else(|| busy(g))?;
        match on {
            Some(on) => {
                viper::log!("vr: simulated room walk {}", if on { "on" } else { "off" });
                g.notify(if on {
                    "VR: simulated walk ON (1 m forward, right, back, left; 20 s)"
                } else {
                    "VR: simulated walk OFF"
                })
            }
            None => {
                viper::log!("vr: simulated room walk: the simulated head is off (Ctrl+Num5 first)");
                g.notify("VR: turn on the simulated head first (Ctrl+Num5)")
            }
        }
    });

    // Tests without anyone at the controls: the player runs (Ctrl+Num1) or sprints (Ctrl+Num3)
    // 25 m towards where the camera looks, and Ctrl+Num2 stops it.
    m.action("test_run", Chord::new(Key::Numpad1).ctrl(), |g| {
        test_run(g, viper::Gait::Run)
    });
    m.action("test_sprint", Chord::new(Key::Numpad3).ctrl(), |g| {
        test_run(g, viper::Gait::Sprint)
    });
    // The lead by hand (auto_lead then leaves it alone): the report of the runs so far goes to
    // the log first, so each lead gets its own numbers.
    m.action("lead_less", Chord::new(Key::NumpadSubtract).ctrl(), |g| {
        set_lead(g, -1.0)
    });
    m.action("lead_more", Chord::new(Key::NumpadAdd).ctrl(), |g| {
        set_lead(g, 1.0)
    });
    // (alc1) The arms' test (Ctrl+Num* first) with the hands far ahead: Ctrl+Alt+Num-, each press the next step:
    // the right hand past the arm's reach, both hands, the right hand with the reach help off,
    // as it was. The log gets the reach measure of the step that ends.
    m.action(
        "arm_reach",
        Chord::new(Key::NumpadSubtract).ctrl().alt(),
        |g| {
            let step = (pose::sim_far() + 1) % 4;
            pose::set_sim_far(step);
            body::set_reach_test_off(step == 3);
            viper::log!(
                "vr reach: test step {step}; before it: {}",
                pose::reach_note()
            );
            g.notify(match step {
                1 => "VR: reach TEST 1: right hand far",
                2 => "VR: reach TEST 2: both hands far",
                3 => "VR: reach TEST 3: right hand far WITHOUT chest and shoulder help",
                _ => "VR: reach test OFF",
            })
        },
    );
    // A test of the arms without a headset (see pose.rs): both hands circle, at the sides and
    // in front of the chest. On/off; the counts go to the log each time.
    m.action("arm_test", Chord::new(Key::NumpadMultiply).ctrl(), |g| {
        if pose::mode() == pose::SIM {
            viper::log!("vr arms: test off | {}", pose::describe());
            ARM_REPORT_US.store(0, Ordering::Relaxed);
            pose::set_mode(pose::OFF);
            if !LIVE.load(Ordering::Acquire) {
                dot_hide(g);
                pose::unload();
            }
            return g.notify("VR: arms test OFF");
        }
        // SAFETY: on the home thread; patches the game's pose function the first time.
        match unsafe { pose::start() } {
            Ok(how) => {
                pose::reset_counts();
                pose::set_mode(pose::SIM);
                ARM_REPORT_US.store(viper_rt::sys::now_us() + 5_000_000, Ordering::Relaxed);
                viper::log!("vr arms: test on ({how})");
                // SAFETY: on the home thread; patches the game's model function the first time.
                viper::log!("vr arms: model detour: {}", unsafe { pose::start_model() });
                // SAFETY: on the home thread; patches the game's context set-up the first time.
                viper::log!("vr early: {}", unsafe { pose::start_early() });
                // SAFETY: on the home thread; patches the game's shot function the first time.
                viper::log!(
                    "vr aim: shot detour: {}; muzzle detour: {}",
                    unsafe { pose::start_vector() },
                    unsafe { pose::start_record() }
                );
                // SAFETY: on the home thread; patches the game's functions the first time.
                viper::log!("vr magazine: {}", unsafe { magazine::start() });
                viper::log!(
                    "vr bullets: spread detour: {}; camera shake detour: {}",
                    unsafe { spread::start() },
                    unsafe { recoil::start() }
                );
                start_dot(g);
                g.notify("VR: arms test ON")
            }
            Err(e) => {
                viper::log!("vr arms: test not started: {e}");
                g.notify("VR: the arms test could not start (see the log)")
            }
        }
    });
    // Experiment: who writes and reads the right upper arm (hardware breakpoints, see watch.rs).
    // With the arms on (the test or the controllers), three presses: the arm's rotation in the
    // animation's frame; then its object entry in the skeleton's bones; then off. Each press
    // logs what the watch before it caught. Without the arms: the bone's local entry, on/off.
    m.action("bone_watch", Chord::new(Key::NumpadDivide).ctrl(), |g| {
        static STAGE: AtomicU32 = AtomicU32::new(0);
        const NAMES: [&str; 4] = ["", "the rotation in the frame", "the object entry", "the local entry"];
        let base = viper_rt::link::game_base();
        let was = STAGE.swap(0, Ordering::AcqRel);
        if was != 0 {
            // SAFETY: clears what `set(Some)` set.
            let r = unsafe { watch::set(None) };
            viper::log!("vr bone watch: {} off ({:?} threads) | {}", NAMES[was as usize], r, watch::report(base));
        }
        // SAFETY: the player's skeleton, on the home thread.
        let places = unsafe { pose::watch_places() };
        let next = match (was, places) {
            (0, Some((dof, _))) => Some((1, dof)),
            (1, Some((_, object))) => Some((2, object)),
            // SAFETY: the local player's ped, on the home thread.
            (0, None) => match unsafe { head::upper_arm_addr(viper_rt::engine::local_ped()) } {
                Ok(a) => Some((3, a)),
                Err(e) => {
                    viper::log!("vr bone watch: not started: {e}");
                    None
                }
            },
            _ => None,
        };
        let Some((stage, at)) = next else { return g.notify("VR: bone watch OFF") };
        // SAFETY: an experiment the player starts; see watch.rs.
        let r = unsafe { watch::set(Some(at)) };
        if r.is_ok() {
            STAGE.store(stage, Ordering::Release);
        }
        viper::log!("vr bone watch: {} on at {at:#x} ({:?} threads), game base {base:#x}, this mod's code near {:#x}", NAMES[stage as usize], r, pose::watch_places as *const () as usize);
        g.notify("VR: bone watch ON")
    });
    // Experiment (Shift+Num/): which code writes and reads the bytes that follow the aim only
    // with a weapon (probe.rs, Ctrl+Num4 first)? Each press stops the watch on the field before
    // (its writers and readers go to the log as game RVAs) and starts it on the next field, from
    // `watch_fields` (names apart by commas, as the force sweep logs them) or else every field
    // the probe kept. The code that writes them decides "aiming"; somewhere near it the game
    // checks for a weapon.
    let watch_list: alloc::vec::Vec<String> = m
        .setting("watch_fields")
        .map(|v| {
            v.split(',')
                .map(|n| String::from(n.trim()))
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default();
    m.action("aim_watch", Chord::new(Key::NumpadDivide).shift(), move |g| {
        static ON: AtomicBool = AtomicBool::new(false);
        static NEXT: AtomicU32 = AtomicU32::new(0);
        static CUR: AtomicU32 = AtomicU32::new(0);
        let base = viper_rt::link::game_base();
        if ON.swap(false, Ordering::AcqRel) {
            // SAFETY: clears what `set(Some)` set.
            let r = unsafe { watch::set(None) };
            viper::log!("vr aim watch: #{} off ({:?} threads) | {}", CUR.load(Ordering::Relaxed), r, watch::report(base));
        }
        let hits = match probe::candidates() {
            Ok(h) => h,
            Err(e) => {
                viper::log!("vr aim watch: no fields: {e}");
                return g.notify("VR: run the armed probe first (Ctrl+Num4)");
            }
        };
        let fields: alloc::vec::Vec<force::Field> = force::fields(&hits)
            .into_iter()
            .filter(|f| !f.pointer)
            .filter(|f| watch_list.is_empty() || watch_list.iter().any(|n| *n == f.name()))
            .collect();
        if fields.is_empty() {
            viper::log!("vr aim watch: no fields (list {:?}, {} probe bytes)", watch_list, hits.len());
            return g.notify("VR: no fields to watch");
        }
        let i = NEXT.fetch_add(1, Ordering::Relaxed) as usize % fields.len();
        let f = &fields[i];
        let at = f.addr & !3;
        // SAFETY: an experiment the player starts; see watch.rs.
        let r = unsafe { watch::set(Some(at)) };
        if r.is_ok() {
            ON.store(true, Ordering::Release);
            CUR.store(i as u32, Ordering::Relaxed);
        }
        viper::log!(
            "vr aim watch: #{i} of {} {} at {at:#x} (idle {:02x?} aim {:02x?}) on ({:?} threads), game base {base:#x}",
            fields.len(),
            f.name(),
            &f.idle[..f.len],
            &f.aim[..f.len],
            r
        );
        g.notify("VR: field watch ON")
    });
    // A probe of how the player moves (Ctrl+Num7): four lines a second in the log, to learn in
    // which of the game's states the body keeps facing the view while it walks back or sideways.
    m.action("move_probe", Chord::new(Key::Numpad7).ctrl(), |g| {
        static RUN: AtomicU32 = AtomicU32::new(0);
        // Odd while on; each start has its own number, so a timer of an earlier start ends.
        let run = RUN.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let on = run & 1 == 1;
        viper::log!("vr move: probe {}", if on { "on" } else { "off" });
        if on {
            g.every(250, move |g| {
                if RUN.load(Ordering::Acquire) != run {
                    return Ok(Flow::Stop);
                }
                viper::log!("{}", move_line(g));
                Ok(Flow::Continue)
            });
        }
        g.notify(if on {
            "VR: movement probe ON"
        } else {
            "VR: movement probe OFF"
        })
    });
    // Tests of the walking sideways and backwards (strafe.rs) without a headset, with Darner's
    // keyboard and mouse on: Ctrl+Num8 lets the mod hold the right mouse button (the aim) itself.
    m.action("strafe_mouse", Chord::new(Key::Numpad8).ctrl(), |g| {
        let on = !strafe::mouse();
        if !on {
            // Let a held button go before the path closes.
            strafe::stop();
        }
        strafe::set_mouse(on);
        viper::log!(
            "vr strafe: the mod holds the right mouse button itself: {}",
            if on { "on" } else { "off" }
        );
        g.notify(if on {
            "VR: sidestep with the mouse ON"
        } else {
            "VR: sidestep with the mouse OFF"
        })
    });
    // Ctrl+Num4: what changes inside the player's ped while it aims (probe.rs). The list goes
    // to the log, a few lines at a time.
    m.action("aim_probe", Chord::new(Key::Numpad4).ctrl(), |g| {
        if force::active() || sidestep::active() {
            viper::log!("vr probe: not started: another test is on");
            return g.notify("VR: another test is running");
        }
        let armed = g.player().ok().and_then(|p| p.is_armed().ok());
        match probe::start(viper_rt::sys::now_us(), armed.unwrap_or(false)) {
            Ok(what) => {
                viper::log!(
                    "vr probe: started, armed {}: {what}",
                    armed.map_or("?", |a| if a { "yes" } else { "no" })
                );
                g.every(200, |_| {
                    let (lines, over) = probe::drain(40);
                    for line in lines {
                        viper::log!("{line}");
                    }
                    Ok(if over { Flow::Stop } else { Flow::Continue })
                });
                g.notify("VR: aim probe running (10 s, don't touch anything)")
            }
            Err(e) => {
                viper::log!("vr probe: not started: {e}");
                g.notify("VR: the aim probe could not start (see the log)")
            }
        }
    });
    // Ctrl+Num6: with empty hands, forces what the probe runs found to follow the aim only with
    // a weapon, to find what makes the ped walk sideways facing the view (force.rs). Again: stop.
    let force_options = force::Options::parse(
        m.setting("force_from"),
        m.setting("force_skip"),
        m.setting("force_aim"),
    );
    m.action("force_sweep", Chord::new(Key::Numpad6).ctrl(), move |g| {
        if force::active() {
            for line in force::stop(force_sample) {
                viper::log!("{line}");
            }
            return g.notify("VR: force test stopped");
        }
        if sidestep::active() || probe::active() {
            viper::log!("vr force: not started: another test is on");
            return g.notify("VR: another test is running");
        }
        let armed = g.player()?.is_armed()?;
        match force::start(viper_rt::sys::now_us(), armed, &force_options) {
            Ok(what) => {
                viper::log!(
                    "vr force: started: {what}; from '{}', skip {:?}, rounds {:?}",
                    force_options.from,
                    force_options.skip,
                    force_options.rounds
                );
                g.notify("VR: force test running (don't touch anything)")
            }
            Err(e) => {
                viper::log!("vr force: not started: {e}");
                g.notify("VR: the force test could not start (see the log)")
            }
        }
    });
    // Shift+Num*: the sidestep test (sidestep.rs). With empty hands: nothing, the two detours,
    // the command, and a detour with the command, each to the left, to the right and back. With a
    // weapon in the hands: the game's own aim, then a detour without the aim. Again: stop.
    // What the models' detour does for the player (see pose.rs): feed, skip, leave, in turn.
    // The counts so far go to the log first, so each way gets its own numbers.
    // The dot where the bullet will hit: on/off, and its next size.
    m.action("aim_dot", Chord::new(Key::Numpad0).ctrl(), dot_switch);
    m.action(
        "aim_dot_next",
        Chord::new(Key::NumpadSubtract).shift(),
        dot_next,
    );
    m.action(
        "model_mode",
        Chord::new(Key::NumpadSubtract).shift().ctrl(),
        |g| {
            let next = match pose::model_mode() {
                pose::MODEL_FEED => pose::MODEL_SKIP,
                pose::MODEL_SKIP => pose::MODEL_LEAVE,
                _ => pose::MODEL_FEED,
            };
            viper::log!(
                "vr arms: model mode {} from now | until now: {}",
                model_word(next),
                pose::describe()
            );
            pose::reset_model_counts();
            pose::set_model_mode(next, pose::model_allowed());
            g.notify(match next {
                pose::MODEL_FEED => "VR: clothing models: with the mod's arm",
                pose::MODEL_SKIP => "VR: clothing models: off",
                _ => "VR: clothing models: as the game",
            })
        },
    );
    // The player's shots from the gun in the hand, or from the camera as the game has them. The
    // counts so far go to the log first.
    // Two-handed weapons: on, on with the hands test holding the gun in both hands (Ctrl+Num*
    // runs the hands test), off. The counts so far go to the log first.
    m.action("two_hand", Chord::new(Key::D).alt().ctrl().shift(), |g| {
        let next = match twohand::mode() {
            twohand::ON => twohand::TEST,
            twohand::TEST => twohand::OFF,
            _ => twohand::ON,
        };
        viper::log!(
            "vr two hands: {} from now | until now:{}",
            match next {
                twohand::TEST => "on, the hands test holds the gun in both hands",
                twohand::OFF => "off",
                _ => "on",
            },
            twohand::note() + &reload::note()
        );
        twohand::reset_counts();
        twohand::set_mode(next);
        // The test wants a long gun in the hands: one the player carries (dosmanos2: the game's
        // list has none of the rifle groups loaded, and the GTA V hashes are not weapons here).
        if next == twohand::TEST {
            let me = g.player()?;
            let all = g.weapons();
            viper::log!(
                "vr two hands: weapons the game lists (carried marked *): {}",
                all.iter()
                    .map(|m| alloc::format!(
                        "{}{} ({}, {:#010x})",
                        if me.has_weapon(m.weapon).unwrap_or(false) {
                            "*"
                        } else {
                            ""
                        },
                        m.label(),
                        m.group,
                        m.weapon.hash()
                    ))
                    .collect::<alloc::vec::Vec<_>>()
                    .join(", ")
            );
            // The game's list gives no groups (dosmanos3), so the long guns by their hashes:
            // the assault rifle, else the shotgun, given with 60 rounds and drawn.
            for w in [0xE33B_F980_u32, 0xA13B_CF8E].map(viper::Weapon::from_hash) {
                let r = me.give_weapon(w, 60);
                top_up_ammo(&me, w, "vr two hands");
                viper::log!("vr two hands: long gun {:#010x} given: {:?}", w.hash(), r);
                if r.is_ok() {
                    break;
                }
            }
        }
        g.notify(match next {
            twohand::TEST => "VR: two hands: test (Ctrl+Num* with a weapon in hand)",
            twohand::OFF => "VR: two hands: off",
            _ => "VR: two hands: on",
        })
    });
    m.action("hand_aim", Chord::new(Key::NumpadAdd).shift(), |g| {
        // Three ways in turn: from the gun with its muzzle record made as the game wants it (the
        // game fires wherever the hand points; the shot gets the gun's real line), from the gun
        // with the record left alone (the game fires only while the gun points about where it
        // aims), from the camera.
        let (on, fake) = match (pose::hand_aim(), pose::record_mode() == pose::RECORD_FAKE) {
            (true, true) => (true, false),
            (true, false) => (false, true),
            (false, _) => (true, true),
        };
        viper::log!(
            "vr aim: hand aim {} from now | until now: {}",
            if !on {
                "off"
            } else if fake {
                "on"
            } else {
                "on with the record left alone"
            },
            pose::describe()
        );
        pose::reset_vector_counts();
        pose::set_hand_aim(on);
        if pose::record_mode() != 0 {
            pose::set_record_mode(if fake {
                pose::RECORD_FAKE
            } else {
                pose::RECORD_WATCH
            });
        }
        g.notify(if !on {
            "VR: shots come from the camera (game)"
        } else if fake {
            "VR: shots come from the gun in your hand"
        } else {
            "VR: shots come from the gun in your hand (only when it aims where the game does)"
        })
    });
    // The search for where else the game keeps the player's arm (0.9.23): needs the arms posed
    // here (the hands test or VR); the report goes to the log when the search is done.
    m.action("arm_scan", Chord::new(Key::Y).alt().ctrl(), |g| {
        let ped = viper_rt::engine::local_ped();
        if !viper_rt::engine::plausible(ped) {
            viper::log!("vr scan: no player ped");
            return Ok(());
        }
        // SAFETY: the local player's ped, live now.
        let (ped_at, ped_axes) = unsafe {
            (
                viper_rt::engine::position(ped),
                viper_rt::engine::basis(ped),
            )
        };
        let said = scan::start(scan::Frames {
            ped_at,
            ped_axes,
            camera_at: g.rendered_camera().position,
        });
        viper::log!("vr scan: {said}");
        g.notify("VR: arm search")
    });
    // The game's own first-person view on/off (0.9.56, camfind.rs).
    m.action("native_fp", Chord::new(Key::F).alt().ctrl(), |g| {
        let said = camfind::set_native(!camfind::native());
        viper::log!("vr camfind: {said}; {}", camfind::mode_note());
        g.notify(if camfind::native() {
            "VR: game's first person ON"
        } else {
            "VR: game's first person OFF"
        })
    });
    // The search for where the game keeps its drawn camera (0.9.56): VR off, the player still.
    m.action("camfind", Chord::new(Key::K).alt().ctrl(), |g| {
        if LIVE.load(Ordering::Acquire) {
            viper::log!("vr camfind: turn VR off first (the drawn camera must be the game's)");
            return g.notify("VR: turn VR off to search for the game's camera");
        }
        let view = g.rendered_camera();
        let fwd = viper_rt::math::look_direction(view.rotation);
        let said = camfind::start(camfind::Want {
            at: view.position,
            fwd,
            fov: view.fov,
        });
        viper::log!("vr camfind: {said}; {}", camfind::mode_note());
        g.notify("VR: searching for the game's camera")
    });
    // The frame the game makes its main viewport from (0.9.57, viewport.rs): the hook in (the
    // first time) and the next frame copied for the log, next to the camera the game reports.
    m.action("viewport_dump", Chord::new(Key::J).alt().ctrl(), |g| {
        let view = g.rendered_camera();
        let fwd = viper_rt::math::look_direction(view.rotation);
        let said = viewport::dump();
        viper::log!(
            "vr viewport: {said}; the game's camera now at [{:.3}, {:.3}, {:.3}] rot p/r/y [{:.2}, {:.2}, {:.2}] fwd [{:.4}, {:.4}, {:.4}] fov {:.2}; {}",
            view.position.x, view.position.y, view.position.z,
            view.rotation.pitch, view.rotation.roll, view.rotation.yaw,
            fwd.x, fwd.y, fwd.z,
            view.fov,
            camfind::mode_note()
        );
        g.notify("VR: camera framing copied")
    });
    // A test on that frame (0.9.57): turned 30 degrees, lifted half a metre, off.
    // Calibration (0.9.58, lead.rs): stand straight with both arms stretched out to the sides;
    // the mod measures after 4 s.
    // The body's crouch and lean (body.rs): follows the headset, test, off.
    m.action("body", Chord::new(Key::B).alt().ctrl(), |g| {
        let said = body::cycle(viper_rt::sys::now_us());
        viper::log!("vr body: {said}");
        // The body goes into the game's animation frame through the solvers' detour (0.9.80).
        viper::log!("vr early (body): {}", unsafe { pose::start_early() });
        g.notify(said)
    });
    // The game's solver of type 3 blocked while the arms are posed (0.9.86, pose.rs): on / off.
    m.action("arm_block3", Chord::new(Key::G).alt().ctrl(), |g| {
        let on = !pose::block3_on();
        pose::set_block3(on);
        viper::log!(
            "vr arms: game solver type 3 {}",
            if on { "blocked" } else { "allowed" }
        );
        g.notify(if on {
            "VR: game solver 3 blocked"
        } else {
            "VR: game solver 3 allowed"
        })
    });
    // The forearms' roll (0.9.84, pose.rs): on / off, to compare the sleeve behind the cuff.
    m.action("arm_roll", Chord::new(Key::R).alt().ctrl().shift(), |g| {
        let on = !pose::roll_on();
        pose::set_roll(on);
        viper::log!("vr arms: forearm roll {}", if on { "on" } else { "off" });
        g.notify(if on {
            "VR: forearm twist on"
        } else {
            "VR: forearm twist off"
        })
    });
    m.action("calibrate", Chord::new(Key::C).alt().ctrl(), |g| {
        FRAME
            .with(|f| {
                f.calib_at = viper_rt::sys::now_us().max(1);
                f.calib_sum = [[0.0; 3]; 3];
                f.calib_n = 0;
            })
            .ok_or_else(|| busy(g))?;
        viper::log!("vr lead: calibration asked: measuring in 4 s");
        g.notify("VR: calibrating. Stand straight with your arms out to the sides (4 s)")
    });
    m.action(
        "viewport_test",
        Chord::new(Key::V).alt().ctrl().shift(),
        |g| {
            let (t, said) = viewport::next_test();
            viper::log!("vr viewport: {said}");
            g.notify(match t {
                viewport::TEST_TURN => "VR: framing test turned 30",
                viewport::TEST_LIFT => "VR: framing test raised 0.5 m",
                viewport::TEST_SWING => "VR: alternate eyes test +-32 mm",
                _ => "VR: framing test OFF",
            })
        },
    );
    // The early feed on/off (0.9.37; the key was the arm watch's, 0.9.25 to 0.9.36): the arm
    // posed here also goes into the animation's frame before the game's own pose solvers read
    // it, so that what the game works out from the arm before the pose function (the sleeve?)
    // gets this arm. Needs the arms posed here (the hands test or VR).
    m.action("arm_early", Chord::new(Key::U).alt().ctrl(), |g| {
        let next = pose::early_next(pose::early_kind());
        // SAFETY: on the home thread; patches the game's context set-up the first time.
        let said = unsafe { pose::set_early(next) };
        viper::log!("vr early: {said}");
        g.notify(match pose::early_kind() {
            pose::EARLY_ALL => "VR: arm in the animation ON (all layers)",
            pose::EARLY_MAIN => "VR: arm in the animation ON (main layer only)",
            _ => "VR: arm in the animation OFF",
        })
    });
    // The sleeve's diagnosis on/off: the gap between the arms posed here and the game's own.
    m.action(
        "arm_gap",
        Chord::new(Key::NumpadMultiply).shift().ctrl(),
        |g| {
            let on = !pose::gap_on();
            pose::set_gap(on);
            viper::log!("vr gap: {} from now", if on { "on" } else { "off" });
            g.notify(if on {
                "VR: sleeve measure ON"
            } else {
                "VR: sleeve measure OFF"
            })
        },
    );
    m.action(
        "sidestep_test",
        Chord::new(Key::NumpadMultiply).shift(),
        |g| {
            if sidestep::active() {
                for line in sidestep::stop_test(sidestep_sample) {
                    viper::log!("{line}");
                }
                return g.notify("VR: sidestep test stopped");
            }
            if force::active() || probe::active() {
                viper::log!("vr sidestep: not started: another test is on");
                return g.notify("VR: another test is running");
            }
            let armed = g.player()?.is_armed()?;
            // SAFETY: on the home thread; patches the game's two strafing functions the first time.
            match unsafe { sidestep::start_test(viper_rt::sys::now_us(), armed) } {
                Ok(what) => {
                    // With VR on the camera is the mod's and the host may press the aim: said, so
                    // that a log tells under what it was made.
                    viper::log!(
                        "vr sidestep: started: {what}; VR {}, the mod's own right mouse button {}",
                        if LIVE.load(Ordering::Acquire) {
                            "on"
                        } else {
                            "off"
                        },
                        if strafe::mouse() { "on" } else { "off" }
                    );
                    g.notify("VR: sidestep test running (don't touch anything)")
                }
                Err(e) => {
                    viper::log!("vr sidestep: not started: {e}");
                    g.notify("VR: the sidestep test could not start (see the log)")
                }
            }
        },
    );
    // Ctrl+Num9 puts the weapon away, or with empty hands draws one again: the one this key put
    // away, else a pistol the player carries, else any other gun (the same tests with and
    // without a weapon).
    m.action("holster", Chord::new(Key::Numpad9).ctrl(), |g| {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let me = g.player()?;
        if let Some(w) = me.weapon_in_hand()? {
            LAST.store(w.hash(), Ordering::Relaxed);
            let r = me.holster_weapon();
            viper::log!("vr strafe: weapon put away: {:?}", r);
            return g.notify(if r.is_ok() {
                "VR: weapon put away"
            } else {
                "VR: the weapon could not be put away"
            });
        }
        let last = Some(LAST.load(Ordering::Relaxed))
            .filter(|h| *h != 0)
            .map(viper::Weapon::from_hash);
        let carried = || {
            let all = g.weapons();
            let has = |m: &&viper::WeaponModel| me.has_weapon(m.weapon).unwrap_or(false);
            // The game's list leaves out a weapon whose data is not loaded yet (one not drawn
            // since the game started), so the pistol of the story's start is asked for by its
            // hash first.
            Some(TEST_PISTOL)
                .filter(|w| me.has_weapon(*w).unwrap_or(false))
                .or_else(|| {
                    all.iter()
                        .filter(|m| m.group.contains("istol"))
                        .find(has)
                        .map(|m| m.weapon)
                })
                .or_else(|| {
                    all.iter()
                        .filter(|m| !m.group.is_empty() && !m.group.contains("elee"))
                        .find(has)
                        .map(|m| m.weapon)
                })
        };
        match last.or_else(carried) {
            Some(w) => {
                let r = me.select_weapon(w);
                viper::log!("vr strafe: weapon {:#x} drawn: {:?}", w.hash(), r);
                g.notify(if r.is_ok() {
                    "VR: weapon in hand"
                } else {
                    "VR: the weapon could not be drawn"
                })
            }
            None => {
                viper::log!("vr strafe: no gun to draw");
                g.notify("VR: you carry no firearm")
            }
        }
    });
    // Grip check (pose.rs): how the hands hold each weapon, measured only. Each press logs the
    // last weapon's report and draws the next (pistol, shotgun, assault rifle, knife) with both
    // hands in the test (two hands on its test); the press after the last ends it.
    m.action("grip_check", Chord::new(Key::NumpadDivide).ctrl().alt(), |g| {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        const LIST: [(u32, &str); 3] = [
            (0x362C_337E, "pistol"),
            (0xE33B_F980, "shotgun"),
            (0xA13B_CF8E, "assault rifle"),
        ];
        if let Some(line) = pose::grip_report() {
            viper::log!("vr grip: {line}");
        }
        let i = NEXT.fetch_add(1, Ordering::Relaxed) as usize;
        if i >= LIST.len() {
            NEXT.store(0, Ordering::Relaxed);
            pose::grip_start(None);
            twohand::set_mode(twohand::ON);
            viper::log!("vr grip: check over");
            return g.notify("VR: grip check finished");
        }
        let (hash, name) = LIST[i];
        let me = g.player()?;
        let w = viper::Weapon::from_hash(hash);
        let given = me.give_weapon(w, 60);
        top_up_ammo(&me, w, "vr grip");
        let drawn = me.select_weapon(w);
        twohand::set_mode(twohand::TEST);
        pose::grip_start(Some(name));
        viper::log!("vr grip: {name} ({hash:#010x}) given {given:?}, drawn {drawn:?}; two hands on its test");
        g.notify(&alloc::format!("VR: grip: {name}"))
    });
    // The weapon held as the game holds it, or as the rest pose has it (agarre3): to compare.
    m.action(
        "grip_game",
        Chord::new(Key::NumpadMultiply).ctrl().alt(),
        |g| {
            let on = pose::flip_grip_game();
            viper::log!(
                "vr grip: as the game holds it {}{}",
                if on { "ON" } else { "OFF (rest pose)" },
                pose::gh_note()
            );
            g.notify(if on {
                "VR: weapon as the game holds it"
            } else {
                "VR: weapon as at rest"
            })
        },
    );
    // What the player carries and what hangs near the hands (carry.rs, holsters thread).
    m.action("carry_probe", Chord::new(Key::O).ctrl().alt(), |g| {
        viper::log!("{}", carry::items_line(g));
        viper::log!(
            "vr carry: {}",
            pose::near_hands_note()
                .unwrap_or_else(|| alloc::string::String::from("no skeleton yet"))
        );
        g.notify("VR: inventory and bones near the hands (log)")
    });
    m.action("holster_test", Chord::new(Key::H).ctrl().alt(), |g| {
        holster::start(g);
        let place = holster::test_grab(viper_rt::sys::now_us());
        viper::log!("vr holster: test grab at the {}", place.name());
        g.notify(&alloc::format!("VR: holster test: {}", place.nombre()))
    });
    m.action("test_stop", Chord::new(Key::Numpad2).ctrl(), |g| {
        let me = g.player()?;
        // In a vehicle: drive to where it is (it brakes and the task ends); clearing the tasks
        // at once could throw the ped off.
        match me.vehicle()? {
            Some(v) => me.drive_to(&v, me.position()?, 1.0, viper::DrivingStyle::NORMAL, 1000.0)?,
            None => me.clear_tasks()?,
        }
        viper::log!("vr test: stopped");
        Ok(())
    });

    let s = shared.clone();
    m.on_game_event(move |g, ev| {
        if let GameEvent::PlayerDied = ev {
            if s.borrow().enabled {
                deactivate(g, &s, false);
                viper::log!("vr: player died, camera released");
                if s.borrow().config.back_on_respawn {
                    back_after_death(g, &s);
                }
            }
        }
        Ok(())
    });

    // A copy of this mod stopped without its unload hooks (a hot reload that had to cut it off)
    // may have left the player invisible, and nothing else would ever show it again. (Right after
    // a clean reload the alpha may also still read 0 for a frame: the old copy's reset shows from
    // the next frame. Resetting again is harmless; the log line names no cause.)
    m.on_start(|g| {
        // (`veh_seat_keep`) The seats kept from other days, before any ride.
        let file = g.read_mod_file(seatkeep::FILE).ok();
        let build = viper_rt::link::game_timestamp();
        if let Some(line) = FRAME.with(|f| f.keep.load(file.as_deref(), build)) {
            viper::log!("{line}");
        }
        // Reload by hand and the game's reload control in the log (reload.rs).
        reload::start(g);
        holster::start(g);
        let me = g.player()?;
        let body = me.entity();
        if matches!(body.alpha(), Ok(0)) {
            body.reset_alpha()?;
            viper::log!("vr: the player's alpha read 0 when the mod started; reset");
        }
        Ok(())
    });

    let s = shared.clone();
    m.on_unload(move |g| {
        for line in force::stop(force_sample) {
            viper::log!("{line}");
        }
        for line in sidestep::stop_test(sidestep_sample) {
            viper::log!("{line}");
        }
        sidestep::unload();
        screen::unload();
        spread::unload();
        recoil::unload();
        probe::stop();
        // SAFETY: on the home thread; clears what a watch left on the threads.
        if let Some(note) = unsafe { watch::unload() } {
            viper::log!("vr: {note}");
        }
        dot_hide(g);
        viewport::unload();
        handsonly::unload();
        strands::unload();
        pose::unload();
        deactivate(g, &s, true);
        phoneblack::unload();
        sharp::unload(g);
        postfx::unload();
        Ok(())
    });
}

/// The game's own settings back after VR (postfx.rs): again every 100 ms, for up to 10 s, until
/// done (VR on again meanwhile: the timer has them).
fn postfx_back(g: &Game<'_>) {
    if !postfx::keep(false, false, 0, 0, viper_rt::sys::now_us()) {
        POSTFX_TRIES.store(0, Ordering::Relaxed);
        postfx_retry(g);
    }
}

static POSTFX_TRIES: AtomicU32 = AtomicU32::new(0);

fn postfx_retry(g: &Game<'_>) {
    g.after(100, |g| {
        // VR on again: the timer has the settings.
        if LIVE.load(Ordering::Acquire) {
            return Ok(());
        }
        if postfx::keep(false, false, 0, 0, viper_rt::sys::now_us()) {
            return Ok(());
        }
        if POSTFX_TRIES.fetch_add(1, Ordering::Relaxed) < 100 {
            postfx_retry(g);
        } else {
            viper::log!("vr postfx: the game's settings manager stayed busy: its own values were not put back");
        }
        Ok(())
    });
}

/// 0.9.151 (`back_on_respawn`): VR went off because the player died. Once the player is alive again,
/// with no scene nor another script's camera on screen for two seconds, it goes on by itself: with
/// the headset on, nobody reaches for the keyboard. Gives up after two minutes, or if VR is on.
fn back_after_death(g: &Game<'_>, shared: &Shared) {
    const EVERY_MS: u64 = 250;
    let s = shared.clone();
    let (mut runs, mut good) = (0u32, 0u32);
    let _ = g.every(EVERY_MS, move |g| {
        runs += 1;
        if s.borrow().enabled || runs > 480 {
            return Ok(Flow::Stop);
        }
        let alive = g
            .player()
            .and_then(|p| p.death_state())
            .is_ok_and(|d| !d.is_dead());
        let free =
            alive && !g.cutscene_active() && !g.cameras_rendering() && !s.borrow().pending_off;
        good = if free { good + 1 } else { 0 };
        if good < 8 {
            return Ok(Flow::Continue);
        }
        good = 0;
        match toggle(g, &s) {
            Ok(()) => viper::log!("vr: back on after the respawn"),
            Err(e) => viper::log!("vr: not back on yet after the respawn: {e}"),
        }
        Ok(Flow::Continue)
    });
}

fn toggle(g: &Game<'_>, shared: &Shared) -> Result<()> {
    if shared.borrow().enabled {
        deactivate(g, shared, false);
        viper::log!("vr: off (Numpad0)");
        return g.notify("VR: OFF");
    }
    // Refusals say why on screen too: VIper only logs a failed action.
    if shared.borrow().pending_off {
        let _ = g.notify("VR: turning off, press again in a moment");
        return Err(Error::Refused("VR is still turning off"));
    }
    if g.cutscene_active() {
        let _ = g.notify("VR: not possible during a cutscene");
        return Err(Error::Refused("not possible during a cutscene"));
    }
    if g.player()?.death_state().is_ok_and(|d| d.is_dead()) {
        let _ = g.notify("VR: wait until you respawn");
        return Err(Error::Refused("the player is dead"));
    }
    if g.cameras_rendering() {
        let now = g.now_ms();
        let second = {
            let mut st = shared.borrow_mut();
            let second = st
                .refused_at
                .is_some_and(|t| now.saturating_sub(t) <= FORCE_WINDOW_MS);
            st.refused_at = if second { None } else { Some(now) };
            second
        };
        if !second {
            // Forcing takes the screen from a mission's or a shop's own shot: the hint says when to.
            let _ = g.notify("VR: another camera is active (scene or shop). If there is none, choose VR on once more");
            return Err(Error::Refused("another script camera is active"));
        }
        // A second press soon after: switch script cameras off (a mission's shot, or a camera left
        // frozen on screen by a copy of this mod stopped without its unload) and turn VR on.
        let _ = g.stop_rendering_cameras(0);
        viper::log!("vr: pressed once more: script cameras switched off to turn VR on");
    }
    shared.borrow_mut().refused_at = None;
    let cam = create_camera(g, shared)?;
    if let Err(e) = g.render_cameras(&cam, 0) {
        cam.destroy();
        return Err(e);
    }
    let cfg = shared.borrow().config;
    if cfg.arms {
        // SAFETY: on the home thread; patches the game's pose function the first time.
        match unsafe { pose::start() } {
            Ok(how) => {
                if pose::mode() != pose::SIM {
                    pose::reset_counts();
                }
                viper::log!("vr arms: ready ({how}); the hands follow the controllers once the host says where they are");
                // SAFETY: on the home thread; patches the game's model function the first time.
                viper::log!("vr arms: model detour: {}", unsafe { pose::start_model() });
                // SAFETY: on the home thread; patches the game's context set-up the first time.
                viper::log!("vr early: {}", unsafe { pose::start_early() });
                // SAFETY: on the home thread; patches the game's shot function the first time.
                viper::log!(
                    "vr aim: shot detour: {}; muzzle detour: {}",
                    unsafe { pose::start_vector() },
                    unsafe { pose::start_record() }
                );
                // SAFETY: on the home thread; patches the game's functions the first time.
                viper::log!("vr magazine: {}", unsafe { magazine::start() });
                viper::log!(
                    "vr bullets: spread detour: {}; camera shake detour: {}",
                    unsafe { spread::start() },
                    unsafe { recoil::start() }
                );
                start_dot(g);
            }
            Err(e) => viper::log!("vr arms: off: {e}"),
        }
    }
    if let Some(method) = cfg.sidestep {
        // SAFETY: on the home thread; patches the strafing functions the method uses, the first
        // time.
        let (how, all) = unsafe { sidestep::start(method) };
        viper::log!(
            "vr sidestep: {} ({how}), method {}",
            if all { "ready" } else { "NOT ready" },
            method.name()
        );
    }
    let now_us = viper_rt::sys::now_us();
    let Some(headset) = FRAME.with(|f| {
        f.arm_goals = [0; 2];
        f.start(now_us);
        f.publish(cam, cfg.fov);
        f.link.read(now_us / 1000).is_some()
    }) else {
        release(g, cam);
        return Err(busy(g));
    };
    let shown_at = game_timer();
    {
        let mut st = shared.borrow_mut();
        st.enabled = true;
        st.paused_for_cutscene = false;
        st.other_view = OtherView::default();
        st.clock = slowmo::Clock::NEW;
        st.cancel = slowmo::Cancel::NEW;
        st.evidence = slowmo::Evidence::NEW;
        st.slow_kind = None;
        st.cine = false;
        st.turning = false;
        st.turn_us = 0;
        st.turns = 0;
        st.cam = Some(cam);
        st.seen_on_screen = false;
        st.rendered_at = shown_at;
        if let Some(t) = st.tick.take() {
            g.cancel(t);
        }
    }
    let s = shared.clone();
    let task = g.every(1, move |g| tick(g, &s));
    shared.borrow_mut().tick = Some(task);
    if cfg.hide_body {
        hide_player_now(g, shared);
    }
    viper::log!(
        "vr: enabled (rotation written {}; rate report {}; body {})",
        if cfg.every_call {
            "on every hook call, any thread"
        } else {
            "by the timer only"
        },
        if cfg.diag {
            "every 30 s and when VR goes off"
        } else {
            "off"
        },
        if cfg.hide_body { "hidden" } else { "shown" }
    );
    g.notify(if headset {
        "VR: on. Both sticks pressed in for half a second: VR menu (Recenter is there)"
    } else {
        "VR: on, but no headset was found"
    })
}

/// What [`move_line`] says of one sample: the speed over the ground, where the ped moves to
/// measured from where its body faces, and where its body faces measured from the view (degrees,
/// 0 ahead, positive to the left, 180 behind). `None` for the direction while it hardly moves.
fn move_angles(heading: f32, view: f32, vel: Vec3) -> (f32, Option<f32>, f32) {
    let speed = libm::sqrtf(vel.x * vel.x + vel.y * vel.y);
    let to = (speed > 0.3).then(|| wrap_angle(heading_of(vel) - heading).to_degrees());
    (speed, to, wrap_angle(heading - view).to_degrees())
}

/// The ped's movement now, for the sweep of force.rs (inside the hook, once an action started it).
fn force_sample() -> Option<force::Sample> {
    let ped = viper_rt::engine::local_ped();
    if !viper_rt::engine::plausible(ped) {
        return None;
    }
    // SAFETY: `ped` is the local player's ped right now.
    let (heading, vel) = unsafe {
        (
            viper_rt::engine::heading(ped),
            viper_rt::engine::velocity(ped),
        )
    };
    let (speed, to, body) = move_angles(heading, gameplay_rotation().yaw, vel?);
    Some(force::Sample { speed, body, to })
}

/// The ped's movement now, for the test of sidestep.rs (inside the hook, once an action started
/// it): as [`force_sample`], with the two directions themselves (degrees in the world).
fn sidestep_sample() -> Option<sidestep::Sample> {
    let ped = viper_rt::engine::local_ped();
    if !viper_rt::engine::plausible(ped) {
        return None;
    }
    // SAFETY: `ped` is the local player's ped right now.
    let (heading, vel) = unsafe {
        (
            viper_rt::engine::heading(ped),
            viper_rt::engine::velocity(ped),
        )
    };
    let view = gameplay_rotation().yaw;
    let (speed, to, body) = move_angles(heading, view, vel?);
    Some(sidestep::Sample {
        speed,
        body,
        to,
        heading: heading.to_degrees(),
        view: view.to_degrees(),
    })
}

/// One line of the movement probe.
fn move_line(g: &Game<'_>) -> String {
    use viper::controls;
    let ped = viper_rt::engine::local_ped();
    if !viper_rt::engine::plausible(ped) {
        return String::from("vr move: no player ped");
    }
    // SAFETY: on the home thread, `ped` is the local player's ped right now.
    let (heading, vel) = unsafe {
        (
            viper_rt::engine::heading(ped),
            viper_rt::engine::velocity(ped),
        )
    };
    let view = gameplay_rotation().yaw;
    let (speed, to, body) = move_angles(heading, view, vel.unwrap_or(Vec3::new(0.0, 0.0, 0.0)));
    // SAFETY: IS_AIM_CAM_ACTIVE takes no arguments and returns a bool.
    let aim_cam = unsafe { raw::call(&cmd::IS_AIM_CAM_ACTIVE, &Args::new(), 1) }.bool();
    let armed = g.player().ok().and_then(|p| p.is_armed().ok());
    // With the VR on: where the head looks from the stick's view, and the body from the head.
    let head = FRAME
        .with(|f| f.view_yaw)
        .flatten()
        .map_or_else(String::new, |v| {
            alloc::format!(
                " | head {:.0} deg from the stick's view, body {:.0} deg from the head, held: {}",
                wrap_angle(v - view).to_degrees(),
                wrap_angle(heading - v).to_degrees(),
                ["no", "step", "standing"][HOLD.load(Ordering::Acquire).min(2) as usize]
            )
        });
    alloc::format!(
        "vr move: speed {:.2} m/s, moving {} from the body, body {:.0} deg from the view | stick lr {:.2} ud {:.2}, aim {:.2}, sprint {:.2} | aim camera {}, armed {}, strafe {}{head}",
        speed,
        to.map_or(String::from("-"), |a| alloc::format!("{a:.0} deg")),
        body,
        controls::value(g, controls::MOVE_LR),
        controls::value(g, controls::MOVE_UD),
        controls::value(g, controls::AIM),
        controls::value(g, controls::SPRINT),
        aim_cam,
        armed.map_or("?", |a| if a { "yes" } else { "no" }),
        if strafe::now() { "yes" } else { "no" }
    )
}

/// The player runs (or sprints) 25 m towards where the camera looks (a test without anyone at
/// the controls).
fn set_lead(g: &Game<'_>, step: f32) -> Result<()> {
    let (was, now, runs) = FRAME
        .with(|f| {
            let was = f.lead.unwrap_or(f.config.lead_frames);
            let now = (libm::roundf(was) + step).clamp(0.0, MAX_LEAD_FRAMES);
            let runs = f.mv.describe();
            f.mv = Moving::NONE;
            f.lead = Some(now);
            f.lead_fixed = true;
            (was, now, runs)
        })
        .ok_or_else(|| busy(g))?;
    viper::log!(
        "vr: lead {:.2} -> {:.0} frames (fixed) | before: {}",
        was,
        now,
        runs
    );
    g.notify(&alloc::format!("VR: lead {now:.0} frames"))
}

fn test_run(g: &Game<'_>, gait: viper::Gait) -> Result<()> {
    let me = g.player()?;
    let yaw = FRAME
        .with(|f| f.view_yaw)
        .flatten()
        .unwrap_or_else(|| gameplay_rotation().yaw);
    let from = me.position()?;
    // In a vehicle (a bike too) the ped drives 60 m that way, at 6 m/s (Run) or 10 m/s (Sprint).
    if let Some(v) = me.vehicle()? {
        let to = from + basis(yaw)[1] * 60.0;
        let speed = if gait == viper::Gait::Sprint {
            10.0
        } else {
            6.0
        };
        me.drive_to(&v, to, speed, viper::DrivingStyle::NORMAL, 3.0)?;
        viper::log!(
            "vr test: drive at {:.0} m/s from ({:.1}, {:.1}, {:.1}) to ({:.1}, {:.1}, {:.1})",
            speed,
            from.x,
            from.y,
            from.z,
            to.x,
            to.y,
            to.z
        );
        return Ok(());
    }
    let to = from + basis(yaw)[1] * 25.0;
    me.go_to(to, gait)?;
    viper::log!(
        "vr test: {:?} from ({:.1}, {:.1}, {:.1}) to ({:.1}, {:.1}, {:.1})",
        gait,
        from.x,
        from.y,
        from.z,
        to.x,
        to.y,
        to.z
    );
    Ok(())
}

fn create_camera(g: &Game<'_>, shared: &Shared) -> Result<Camera> {
    let me = g.player()?;
    let cfg = shared.borrow().config;
    let in_vehicle = me.vehicle()?.is_some();
    let offset = cfg.offset_for(in_vehicle);
    let gp = g.gameplay_camera();
    let cam = g.create_camera(
        me.position()? + Vec3::new(0.0, 0.0, offset.z),
        Rotation {
            pitch: 0.0,
            roll: 0.0,
            yaw: gp.rotation.yaw,
        },
        cfg.fov,
    )?;
    let _ = cam.set_clip(
        cfg.near_clip_for(in_vehicle),
        g.rendered_clip().1.max(MIN_FAR_CLIP),
    );
    if let Err(e) = cam.attach_to(&me.entity(), offset) {
        cam.destroy();
        return Err(e);
    }
    shared.borrow_mut().attached = Some((me.entity().address(), me.entity().slot(), in_vehicle));
    Ok(cam)
}

fn release(g: &Game<'_>, cam: Camera) {
    let _ = g.stop_rendering_cameras(0);
    cam.destroy();
}

/// Draws the player's ped invisible (`hide_body`, `hide_on_fall`, or `veh_entry_unseen` while it
/// gets into a vehicle), and keeps it so: the game may reset the alpha (a respawn, a cutscene,
/// another character), so the timer calls this every run. If the player is now another ped, the
/// one hidden before is shown again first. The alpha it had is read before the first change and
/// kept for [`show_player`]. When it has just been hidden: the alpha before, and what reads back.
fn hide_player_now(g: &Game<'_>, shared: &Shared) -> Option<(u8, Option<u8>)> {
    let me = g.player().ok()?;
    let body = me.entity();
    let h = body.handle().ok()?;
    let before = shared.borrow().hidden;
    let mut first = None;
    if before != Some(h) {
        if let Some(old) = before {
            let _ = show_ped(g, old);
        }
        let was = own_alpha(body.alpha().ok());
        let mut st = shared.borrow_mut();
        st.hidden = Some(h);
        st.hidden_was = was;
        first = Some(was);
    }
    if !matches!(body.alpha(), Ok(0)) {
        let _ = body.set_alpha(0);
    }
    UNDRAWN.store(true, Ordering::Relaxed);
    first.map(|was| (was, body.alpha().ok()))
}

/// Shows the ped hidden by [`hide_player_now`] again, if any, as it was before. Every way back
/// comes through here (the end of getting in, the view from behind, the game's menu, a scene,
/// death, VR off, the mod unloaded), so the line of `veh_entry_unseen` is written here.
fn show_player(g: &Game<'_>, shared: &Shared) {
    let (hidden, was) = {
        let mut st = shared.borrow_mut();
        (
            st.hidden.take(),
            core::mem::replace(&mut st.hidden_was, 255),
        )
    };
    UNDRAWN.store(false, Ordering::Relaxed);
    let Some(h) = hidden else { return };
    let reads = show_ped(g, h);
    if UNSEEN_HID.swap(false, Ordering::Relaxed) {
        unseen_said(false, was, reads);
    }
}

/// The character is hidden now, whatever for (`hide_body` too): the cut at a vehicle's door waits for no more.
static UNDRAWN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// (`veh_entry_unseen`) The character was last hidden for getting into a vehicle.
static UNSEEN_HID: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// ... or for getting out (`veh_exit_unseen`).
static UNSEEN_OUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The ped is drawn again the game's own way, whatever its alpha was before it was hidden (a number between 0
/// and 255 is a fade of the game's caught half-way, which it finishes itself: kept, it would leave the
/// character half seen for good; a 0 may be this mod's own, [`own_alpha`]). What reads back.
fn show_ped(g: &Game<'_>, h: ScriptHandle) -> Option<u8> {
    let p = g.ped_from_handle(h)?;
    let body = p.entity();
    let _ = body.reset_alpha();
    body.alpha().ok()
}

/// (`veh_entry_unseen`) For the log, a few times a session: the character's alpha as it is
/// hidden for getting into a vehicle and as it is given back.
fn unseen_said(hidden: bool, was: u8, reads: Option<u8>) {
    static LINES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    if LINES.fetch_add(1, Ordering::Relaxed) >= 48 {
        return;
    }
    let (what, way) = if !UNSEEN_OUT.load(Ordering::Relaxed) {
        ("veh_entry_unseen", "while it gets in")
    } else if doorway::last_way() {
        // (Run 48: told as a getting out, with the player at the wheel at 16 m/s.)
        (
            "veh_entry_path",
            "until the view is at its place (nobody gets out)",
        )
    } else {
        ("veh_exit_unseen", "while it gets out")
    };
    let reads = reads.map_or(String::from("cannot be read"), |a| {
        alloc::format!("reads {a}")
    });
    if hidden {
        viper::log!(
            "vr car: {what}: the character is not drawn {way} (its alpha was {was}, set to 0, {reads} now)"
        );
    } else {
        viper::log!(
            "vr car: {what}: the character is drawn again (its alpha was {was} before: reset to the game's own; {reads} now)"
        );
    }
}

/// Turns VR off: the camera goes and the body shows. `unloading`: called from `on_unload`, after
/// which no timer of this copy ever runs, so nothing may be left for later.
fn deactivate(g: &Game<'_>, shared: &Shared, unloading: bool) {
    // From here on no hook call starts turning the camera.
    LIVE.store(false, Ordering::Release);
    pose::set_trunk_away(false, 0);
    handsonly::off();
    screen::keep(false);
    // A queued retry (`pending_off`) still owes the session's last report.
    let was_on = {
        let st = shared.borrow();
        st.enabled || st.pending_off
    };
    let now_us = viper_rt::sys::now_us();
    let mut keep_cam = false;
    // Take the camera away from the per-call update (this waits for one in flight on another
    // thread), so no hook call touches it once it is destroyed; and the last rate report.
    match FRAME.with(|f| {
        let line = if was_on { f.report(now_us, true) } else { None };
        f.unpublish();
        (
            line,
            f.lost.take(),
            f.arm_goals,
            f.arm_paused,
            f.config.arms,
        )
    }) {
        Some((line, lost, goals, paused, arms)) => {
            if arms && was_on {
                viper::log!(
                    "vr arms: goals given L {} R {}, paused veh {} fallen {} | {}",
                    goals[0],
                    goals[1],
                    paused[0],
                    paused[1],
                    pose::describe()
                );
            }
            if was_on {
                bodysize::tell();
                viper::log!("vr strafe: {}", strafe::describe());
            }
            if let Some(lost) = lost {
                forget_camera(shared, lost);
            }
            if let Some(line) = line {
                viper::log!("{line}");
            }
        }
        None if !unloading => {
            // A hook call that holds the camera is stuck, or is this thread's own further up the
            // stack: the timer stops, and the camera goes on the next run, once that one is over.
            // Until then VR is not turned on again (`pending_off`).
            {
                let mut st = shared.borrow_mut();
                st.enabled = false;
                st.pending_off = true;
            }
            let s = shared.clone();
            g.after(1, move |g| {
                deactivate(g, &s, false);
                Ok(())
            });
            return;
        }
        None => {
            // No later run would come, and the hook call that holds the camera may be between a
            // command's DOES_CAM_EXIST check and the command itself: switch script cameras off and
            // show the body now, but leave the camera in place rather than destroy it under that
            // call (one camera, not shown, stays in the game).
            viper::log!(
                "vr: unloading while a hook call holds the camera; view switched off, camera left"
            );
            keep_cam = true;
        }
    }
    let (cam, tick) = {
        let mut st = shared.borrow_mut();
        st.enabled = false;
        st.pending_off = false;
        st.paused_for_cutscene = false;
        st.other_view = OtherView::default();
        st.clock = slowmo::Clock::NEW;
        st.cancel = slowmo::Cancel::NEW;
        st.evidence = slowmo::Evidence::NEW;
        st.slow_kind = None;
        st.cine = false;
        st.attached = None;
        (st.cam.take(), st.tick.take())
    };
    if let Some(t) = tick {
        g.cancel(t);
    }
    if let Some(cam) = cam {
        if keep_cam {
            let _ = g.stop_rendering_cameras(0);
        } else {
            release(g, cam);
        }
    }
    show_player(g, shared);
    sharp::release(g);
    // (`test_time`, `test_weather`) The clock and the weather are the game's again.
    samelight::release(g);
    // (`traffic`) And the game's own amount of vehicles.
    traffic::release(g);
    // The game's own settings back (postfx.rs), retried while its settings manager is busy (at
    // unload, postfx::unload tries once: no task may outlive this copy of the mod).
    if !unloading {
        postfx_back(g);
    }
    // The arms: nothing more to pose, unless the test is on.
    if pose::mode() != pose::SIM {
        dot_hide(g);
        pose::unload();
    }
    // The strafing detours: out of the game's way, unless their test is on.
    sidestep::idle();
}

/// The weapon wheel in the 3D view (wheel.rs), one run of the timer. Whether the wheel has to go
/// on the flat screen; `None`: [`FRAME`] was taken. (0.9.196) The same for the markers in the
/// world (`map`), which are taken to be there while its button is held.
fn wheel_step(
    g: &Game<'_>,
    shared: &Shared,
    cam: Option<Camera>,
    (held, long, map): (bool, bool, bool),
    now_us: u64,
) -> Option<bool> {
    let phase = FRAME.with(|f| f.wheel)?;
    if !held && phase == wheel::Phase::Off {
        return Some(false);
    }
    let open = phase.open();
    let shown = if map {
        Some(true)
    } else if open || long && phase == wheel::Phase::Off {
        wheel::shown()
    } else {
        None
    };
    let other = open && g.cameras_rendering();
    let (before, what) = FRAME.with(|f| {
        let seen = wheel::Seen {
            held,
            long,
            able: wheel::on() && cam.is_some() && f.can_keep_view() && !vrmenu::is_open(),
            shown,
            other,
            same: viewport::own_same(),
        };
        let before = f.wheel;
        // The camera went meanwhile: the timer makes a new one.
        if before != wheel::Phase::Off && (cam.is_none() || f.lost.is_some()) {
            f.wheel_over();
            return (before, wheel::Do::Nothing);
        }
        let what = f.wheel.step(seen, now_us);
        match what {
            wheel::Do::Start => {
                screen::keep(false);
                viewport::own_restart();
                wheel::tell(true);
            }
            wheel::Do::End => f.wheel_over(),
            // The timer gives the view up right after; until then no picture is the headset's.
            wheel::Do::Flat(_) => {
                f.wheel_over();
                viewport::set_applied_seq(0);
            }
            _ => {}
        }
        (before, what)
    })?;
    let (deg, far, n) = viewport::own_off();
    if let (wheel::Phase::Open { since, seen: 0, .. }, Some(true), false) = (before, shown, map) {
        viper::log!(
            "vr wheel: the game shows the weapon wheel, {} ms after our camera was switched off",
            now_us.saturating_sub(since) / 1000
        );
    }
    match what {
        wheel::Do::Nothing | wheel::Do::Start => {}
        wheel::Do::CameraOff => {
            let _ = g.stop_rendering_cameras(0);
            viper::log!(
                "vr wheel: our own view is on the picture ({deg:.1} deg and {far:.3} m from the camera's); the camera is off for the {}",
                if map { "markers" } else { "wheel" }
            );
        }
        wheel::Do::CameraOn => {
            viewport::own_restart();
            let back = cam.is_some_and(|c| g.render_cameras(&c, 0).is_ok());
            let shown_at = game_timer();
            let mut st = shared.borrow_mut();
            st.rendered_at = shown_at;
            st.seen_on_screen = false;
            if held {
                // Closed with its button still down: no other until that is let go.
                st.wheel_since = u64::MAX;
            }
            drop(st);
            viper::log!(
                "vr wheel: closed: the camera {} the screen again; the wheel was {}, {n} pictures from our own view so far",
                if back { "gets" } else { "did NOT get" },
                match before {
                    wheel::Phase::Open { seen: 0, .. } => "not seen",
                    _ => "seen",
                }
            );
        }
        wheel::Do::End => {
            if let wheel::Phase::Back(at) = before {
                viper::log!(
                    "vr wheel: the camera has the picture again after {} ms ({deg:.1} deg and {far:.3} m from our own view)",
                    now_us.saturating_sub(at) / 1000
                );
            } else if before.open() {
                shared.borrow_mut().wheel_since = u64::MAX;
                viper::log!(
                    "vr wheel: another script's camera took the screen: it has the picture"
                );
            }
        }
        wheel::Do::Flat(why) => {
            if wheel::on() {
                viper::log!(
                    "vr wheel: not in the view: {why} (last seen {deg:.1} deg and {far:.3} m apart): the flat screen"
                );
            }
            return Some(true);
        }
    }
    Some(false)
}

/// For the log, as another script's camera takes the screen (a few a session): what it looks at, from the character.
/// (Run 65, at the safe: one picture of a camera with a field of view of 18 degrees.)
fn lost_screen_line(g: &Game<'_>, ped: usize, lost: bool) {
    static WAS: AtomicBool = AtomicBool::new(false);
    static LINES: AtomicU32 = AtomicU32::new(0);
    if WAS.swap(lost, Ordering::Relaxed) || !lost || LINES.fetch_add(1, Ordering::Relaxed) >= 20 {
        return;
    }
    let cam = g.rendered_camera();
    if !viper_rt::engine::plausible(ped) {
        return;
    }
    // SAFETY: on the home thread; the player's live ped, checked to read as an entity.
    let (at, b) = unsafe {
        (
            viper_rt::engine::position(ped),
            viper_rt::engine::basis(ped),
        )
    };
    let d = car::to_frame(b, cam.position - at);
    viper::log!(
        "vr: another camera has the screen: field of view {:.0}, at ({:.2}, {:.2}, {:.2}) from the character (right, ahead, up, m), its heading {:.0} deg to the left of the character's, {:.0} deg up",
        cam.fov,
        d.x,
        d.y,
        d.z,
        wrap_angle(cam.rotation.yaw - car::heading(b)).to_degrees(),
        cam.rotation.pitch.to_degrees()
    );
}

/// Forgets `lost` if it is our camera: the per-call update found it destroyed, and a camera with
/// its id may now be another script's, which we must neither turn, show nor destroy.
fn forget_camera(shared: &Shared, lost: Camera) {
    let mut st = shared.borrow_mut();
    if st.cam == Some(lost) {
        st.cam = None;
        st.attached = None;
    }
}

/// In a cutscene, with our camera given up: the view goes on around the head (scene.rs), if that is
/// wanted and can be.
fn scene_live(shared: &Shared) {
    if !scene::on() || scene::live() || shared.borrow().config.larpvr_view || !viewport::hooked() {
        return;
    }
    scene::set_live(true);
    viper::log!("vr scene: drawn around the head");
}

/// VIper's timer, on its home thread: everything but turning the camera (unless `every_call` is
/// off), plus the rate report. Never returns an error: that would stop it for good.
fn tick(g: &Game<'_>, shared: &Shared) -> Result<Flow> {
    if !shared.borrow().enabled {
        return Ok(Flow::Stop);
    }
    if let Some(lost) = FRAME.with(|f| f.lost.take()).flatten() {
        forget_camera(shared, lost);
    }
    let in_scene = g.cutscene_active();
    // (`test_time`, `test_weather`) The same light at every launch, once the character is there.
    let there = g.player().is_ok_and(|p| p.is_alive());
    samelight::step(g, there, in_scene, viper_rt::sys::now_us());
    // (`traffic`) Less traffic while playing (nothing is called while it is 1.0).
    traffic::step(g, there, in_scene, viper_rt::sys::now_us());
    // (`detail_distance`) Asked for anew each frame (nothing is called while it is 0).
    detail::step(g, there, in_scene, viper_rt::sys::now_us());
    scene::traced(|line| viper::log!("{line}"));
    // 0.9.200 (`scenes_3d`): it is drawn around the head (scene.rs), not on the flat screen.
    // (`None`: a hook call holds the view right now: on the next run.)
    if scene::live() && !(in_scene && scene::on()) {
        let (frames, shots) = scene::counts();
        if FRAME.with(|f| f.unpublish()).is_none() {
            return Ok(Flow::Continue);
        }
        viper::log!("vr scene: over: {frames} pictures from the head, in {shots} shots");
    }
    if in_scene {
        if shared.borrow().paused_for_cutscene {
            scene_live(shared);
            return Ok(Flow::Continue);
        }
        let Some(lost) = FRAME.with(|f| {
            f.unpublish();
            f.lost.take()
        }) else {
            return Ok(Flow::Continue);
        };
        if let Some(lost) = lost {
            forget_camera(shared, lost);
        }
        let cam = {
            let mut st = shared.borrow_mut();
            st.paused_for_cutscene = true;
            st.attached = None;
            st.cam.take()
        };
        if let Some(cam) = cam {
            release(g, cam);
            viper::log!("vr: paused for cutscene");
            if scene::on() && !viewport::hooked() {
                viper::log!("vr scene: on the flat screen: the picture's hook is not in (it needs camera_lead and head_position)");
            }
        }
        handsonly::off();
        show_player(g, shared);
        sharp::release(g);
        scene_live(shared);
        return Ok(Flow::Continue);
    }
    // 0.9.177: the game opened no weapon wheel with our camera on the screen (tried in the game).
    // 0.9.188 (`wheel_3d`): while its button is held only the camera is given up, and the view goes
    // on without it (wheel.rs). Without the setting, or if anything there is not as expected, the
    // view is given up too, as in a cutscene: the host shows the flat screen, with the wheel on it.
    let now_us = viper_rt::sys::now_us();
    // 0.9.196: the same with the markers in the world (down held on the direction pad): under a
    // script camera the game does not offer all that goes with them.
    let (held, map) = FRAME
        .with(|f| {
            let wheel = f.hands.wheel();
            (wheel, !wheel && f.hands.map() && !phone::out(now_us))
        })
        .unwrap_or((false, false));
    let held = held || map;
    // 0.9.187: nor does the game show its big map while the view is ours: only the marks on it.
    let menu = viewport::paused();
    // The game's slow motion after a crash (slowmo.rs): seen by the game's clock, seated in a
    // vehicle and alive, with no menu and no weapon wheel (which slows the clock itself).
    // `crash_cinematic` on: the view is given up while it lasts, as for the menu below. Off:
    // first person stays and the game is asked for its normal speed meanwhile.
    let cine = {
        // (The vehicle's velocity and the sticks, for what a slow clock is: a crash's or the
        // player's own slow motion, which is left alone.)
        let (seated, velocity) = g.player().map_or((false, None), |me| {
            let veh = me.vehicle().ok().flatten();
            (
                veh.is_some() && !me.death_state().is_ok_and(|d| d.is_dead()),
                veh.and_then(|v| v.velocity().ok()).map(|v| [v.x, v.y, v.z]),
            )
        });
        // (A real pad's weapon wheel slows the clock as the sticks do: the player's own too.)
        let (sticks, pad_wheel) = FRAME
            .with(|f| (f.hands.sticks_both(), f.hands.pad_wheel()))
            .unwrap_or((false, false));
        let show = shared.borrow().config.crash_show;
        let (news, crash, kind, (ask, say)) = {
            let mut st = shared.borrow_mut();
            st.evidence
                .sample(now_us, velocity.filter(|_| seated), sticks || pad_wheel);
            let counts = seated && !menu && !held && !pad_wheel && (!st.wheel || st.cine);
            let news = st.clock.step(now_us, game_timer(), counts);
            // Judged once, when the clock goes slow, and kept until it runs as usual again.
            match news {
                Some(slowmo::News::Began { .. }) => {
                    st.slow_kind = Some(st.evidence.judge(now_us));
                }
                Some(slowmo::News::Over { .. }) => st.slow_kind = None,
                None => {}
            }
            if !st.clock.slow() {
                st.slow_kind = None;
            }
            let kind = st.slow_kind;
            let crash = kind.is_some_and(|k| k.is_crash());
            let ask = st.cancel.step(now_us, crash, counts && !show, sticks);
            (news, crash, kind, ask)
        };
        match (news, kind) {
            (
                Some(slowmo::News::Began { rate, usual }),
                Some(slowmo::Kind::Crash { before, after, ms }),
            ) => viper::log!(
                "vr slowmo: in a vehicle the game's clock runs at {rate:.2} of the real one (usually {usual:.2}): judged a crash (the vehicle went from {before:.1} to {after:.1} m/s at once {ms} ms before, and the sticks were not pressed): {} (script cameras kept on or taken back {} times so far)",
                if show {
                    "the game's own shot is shown, flat, until it is over (crash_cinematic = true)"
                } else {
                    "first person stays and the game is asked for its normal speed (crash_cinematic = false)"
                },
                screen::kept()
            ),
            (
                Some(slowmo::News::Began { rate, usual }),
                Some(slowmo::Kind::Players { sticks_ms, speed }),
            ) => viper::log!(
                "vr slowmo: in a vehicle the game's clock runs at {rate:.2} of the real one (usually {usual:.2}): judged the player's own slow motion ({}; the vehicle at {speed:.1} m/s): the VR view stays and the game's speed is left alone until the clock runs as usual again",
                match sticks_ms {
                    Some(ms) => alloc::format!("both sticks pressed, or a real pad's LB held, {ms} ms before"),
                    None => String::from(
                        "no sudden change of the vehicle's velocity in the 2 s before, sticks not seen pressed"
                    ),
                }
            ),
            _ => {}
        }
        if let Some(slowmo::News::Over { ms }) = news {
            viper::log!(
                "vr slowmo: the game's clock runs as usual again, {ms} ms after it was seen slow"
            );
        }
        // Normal speed, by VIper's own call for it (the script time scale back to 1.0; nothing
        // is held by it). Only while the clock was just seen slow: never else.
        let refused = ask && g.set_slow_motion(None).is_err();
        match say {
            Some(slowmo::Say::Asks) => viper::log!(
                "vr slowmo: asking the game for normal speed{}",
                if refused {
                    ": refused, the game is controlling time itself right now (asked again every frame)"
                } else {
                    ""
                }
            ),
            Some(slowmo::Say::Back { ms }) => viper::log!(
                "vr slowmo: WORKS: the clock was back at its usual rate {ms} ms after asking; asked on for a moment, then left alone"
            ),
            Some(slowmo::Say::Still) => viper::log!(
                "vr slowmo: DOES NOT WORK: the clock is still slow a second after asking: this slow motion is not the script's time scale (or the game refuses); nothing more is asked while it lasts"
            ),
            None => {}
        }
        show && crash
    };
    let (long, was, cam, blocked) = {
        let mut st = shared.borrow_mut();
        if !held {
            st.wheel_since = 0;
        } else if st.wheel_since == 0 {
            st.wheel_since = now_us.max(1);
        }
        (
            held && now_us.saturating_sub(st.wheel_since) >= WHEEL_AFTER_US,
            st.wheel,
            st.cam.filter(|c| c.exists()),
            st.other_view.on || st.paused_for_cutscene,
        )
    };
    let wheel = if menu || cine || was {
        menu || cine || long
    } else {
        // `None`: a hook call holds the camera right now: on the next run.
        let Some(flat) = wheel_step(
            g,
            shared,
            cam.filter(|_| !blocked),
            (held, long, map),
            now_us,
        ) else {
            return Ok(Flow::Continue);
        };
        flat
    };
    {
        let mut st = shared.borrow_mut();
        st.wheel = wheel;
        // (Kept while it is why the view is flat: the clock goes on being looked at.)
        st.cine = wheel && (cine || (st.cine && was));
    }
    if wheel {
        if was {
            return Ok(Flow::Continue);
        }
        let Some(lost) = FRAME.with(|f| {
            // (Not while getting in: the eye point is still the one on foot.)
            let sat = f.ride_veh != 0 && !f.car_following && f.entry.is_none();
            let getting_in = f.ride_veh != 0 && (f.car_following || f.entry.is_some());
            let seat = f.eye.kept().filter(|_| sat).map(|e| (f.ride_veh, e));
            // (Getting in goes on after the menu, from where the view was: its clock stands
            // still meanwhile, below.)
            let entry = f.entry.take();
            f.unpublish();
            f.entry = entry;
            f.seat_eye = seat;
            if getting_in {
                f.seat_paused = viper_rt::sys::now_us();
            }
            f.lost.take()
        }) else {
            let mut st = shared.borrow_mut();
            st.wheel = false;
            st.cine = false;
            return Ok(Flow::Continue);
        };
        if let Some(lost) = lost {
            forget_camera(shared, lost);
        }
        let cam = {
            let mut st = shared.borrow_mut();
            st.attached = None;
            st.cam.take()
        };
        if let Some(cam) = cam {
            release(g, cam);
            viper::log!(
                "vr: {}: flat while it is open",
                if menu {
                    "the game's menu"
                } else if cine {
                    "the game's slow-motion shot"
                } else if map {
                    "the markers"
                } else {
                    "the weapon wheel"
                }
            );
        }
        handsonly::off();
        show_player(g, shared);
        sharp::release(g);
        return Ok(Flow::Continue);
    }
    if was {
        FRAME.with(|f| {
            f.steady_resume = true;
            let at = core::mem::take(&mut f.seat_paused);
            if at != 0 {
                let us = viper_rt::sys::now_us().saturating_sub(at);
                f.car.stood_still(us);
                if let Some(e) = f.entry.as_mut() {
                    e.paused(us);
                    f.entry_us += us;
                }
            }
        });
        viper::log!("vr: the menu or the weapon wheel is closed: the VR view goes on");
    }
    let Ok(me) = g.player() else {
        return Ok(Flow::Continue);
    };
    if me.death_state().is_ok_and(|d| d.is_dead()) {
        deactivate(g, shared, false);
        viper::log!("vr: the player is dead, camera released");
        // 0.9.152: this run may see the death before the game's event comes (which then finds VR
        // off and does nothing): VR comes back from here too.
        if shared.borrow().config.back_on_respawn {
            back_after_death(g, shared);
        }
        return Ok(Flow::Stop);
    }

    // (Re)create the camera after a cutscene or if something destroyed it. While no camera of ours
    // is on screen, the body is shown.
    let cam = match shared.borrow().cam {
        Some(c) if c.exists() => Some(c),
        _ => None,
    };
    let mut fresh = false;
    let cam = match cam {
        Some(c) => c,
        None => {
            if g.cameras_rendering() {
                // Another script's camera is on screen: the player shows in it.
                handsonly::off();
                show_player(g, shared);
                sharp::release(g);
                return Ok(Flow::Continue);
            }
            let Ok(c) = create_camera(g, shared) else {
                handsonly::off();
                show_player(g, shared);
                return Ok(Flow::Continue);
            };
            if g.render_cameras(&c, 0).is_err() {
                c.destroy();
                handsonly::off();
                show_player(g, shared);
                return Ok(Flow::Continue);
            }
            fresh = true;
            let shown_at = game_timer();
            let mut st = shared.borrow_mut();
            st.cam = Some(c);
            st.seen_on_screen = false;
            st.rendered_at = shown_at;
            if st.paused_for_cutscene {
                st.paused_for_cutscene = false;
                viper::log!("vr: resumed after cutscene");
            }
            c
        }
    };

    let cfg = shared.borrow().config;
    let in_vehicle = me.vehicle().ok().flatten().is_some();
    let key = (me.entity().address(), me.entity().slot(), in_vehicle);
    // (From behind a vehicle, third.rs, the camera is not in its cabin: the near plane on foot.)
    let behind = third::active();
    let rekey = shared.borrow().attached != Some(key);
    if rekey || shared.borrow().clip_third != behind {
        shared.borrow_mut().clip_third = behind;
        let _ = cam.set_clip(
            cfg.near_clip_for(in_vehicle && !behind),
            g.rendered_clip().1.max(MIN_FAR_CLIP),
        );
    }
    if rekey {
        if in_vehicle || cfg.head_move != HeadMove::Coord {
            let _ = cam.attach_to(&me.entity(), cfg.offset_for(in_vehicle));
        } else {
            // On foot the per-call update places it (see `Frame::follow_head`).
            let _ = cam.detach();
        }
        shared.borrow_mut().attached = Some(key);
    }

    // Script cameras switched off under ours (another script ended its shot, which takes the screen
    // from every script camera): ours takes the screen back, with the per-call update held off
    // meanwhile. Logged only when ours had been seen on screen, so a script that keeps switching
    // them off doesn't fill the log. Not a camera a hook call found destroyed since this run began
    // (its id may be another script's now).
    // Nor while the weapon wheel is open in the view: it was us (wheel.rs).
    // (A hook call that holds the camera right now: nothing is decided on this run.)
    let wheel_open = FRAME.with(|f| f.wheel.open()).unwrap_or(true);
    if !wheel_open
        && !g.cameras_rendering()
        && FRAME
            .with(|f| (f.lost != Some(cam)).then(|| g.render_cameras(&cam, 0)))
            .flatten()
            .is_some_and(|r| r.is_ok())
    {
        let shown_at = game_timer();
        let mut st = shared.borrow_mut();
        if st.seen_on_screen {
            viper::log!(
                "vr: script cameras were switched off; the VR camera takes the screen back"
            );
        }
        st.seen_on_screen = false;
        st.rendered_at = shown_at;
    }
    // The body is hidden only while ours is the camera on screen: when another script's camera has
    // the screen (a shop, a mission shot), the player shows in it, and is hidden again once ours is
    // back. Right after ours was put on screen, "not rendering" may be the report's lag; once the
    // game has shown it reports our cameras, it is trusted after SCREEN_GRACE_MS even if no run saw
    // ours on screen in between (a mission shot that starts right after ours took the screen back).
    let rendering = wheel_open || cam.is_rendering();
    let settled = game_timer().wrapping_sub(shared.borrow().rendered_at) > SCREEN_GRACE_MS;
    let (lost_screen, first_seen) = {
        let mut st = shared.borrow_mut();
        let first_seen = rendering && !st.ever_seen;
        st.ever_seen |= rendering;
        // Only a report taken SCREEN_GRACE_MS after ours was put on screen counts as "seen": one
        // taken sooner may still describe the frames before (ours, just before another script
        // switched script cameras off), and the next run's lagged "not rendering" would then show
        // the body inside the head.
        st.seen_on_screen |= rendering && settled;
        (
            !rendering && (st.seen_on_screen || (st.ever_seen && settled)),
            first_seen,
        )
    };
    if first_seen {
        viper::log!("vr: the game reports the VR camera on screen");
    }
    lost_screen_line(g, me.entity().address(), lost_screen);
    // 0.9.152: a camera of the game's own drawn over ours (`OtherView`). Ours stays below it: once
    // the frames have our field of view again, the view goes on.
    let ours = FRAME.with(|f| f.applied_fov).unwrap_or(0.0);
    let (was, other) = {
        let mut st = shared.borrow_mut();
        let was = st.other_view.on;
        let now_us = viper_rt::sys::now_us();
        (
            was,
            st.other_view
                .step(now_us, viewport::drawn_fov(), ours, cfg.fov),
        )
    };
    if other {
        if !was {
            // A hook call holds the camera right now: on the next run.
            if FRAME.with(|f| f.unpublish()).is_none() {
                shared.borrow_mut().other_view.on = false;
                return Ok(Flow::Continue);
            }
            viper::log!(
                "vr: the game draws a camera of its own (field of view {:.0}, ours {ours:.0}): flat until it ends",
                viewport::drawn_fov().0
            );
            shared.borrow_mut().other_from = me
                .entity()
                .position()
                .ok()
                .map(|p| (p, viper_rt::sys::now_us()));
            handsonly::off();
            show_player(g, shared);
            sharp::release(g);
        }
        return Ok(Flow::Continue);
    }
    if was {
        // Still where they were: the view goes on looking where it did, not where the game's
        // camera was left. Taken elsewhere (an arrest, a respawn): the game's heading.
        let from = shared.borrow_mut().other_from.take();
        let stayed = match (from, me.entity().position().ok()) {
            (Some((a, at)), Some(b)) => {
                (a - b).length() < OTHER_STAYED_M
                    && viper_rt::sys::now_us().saturating_sub(at) < OTHER_SHORT_US
            }
            _ => false,
        };
        FRAME.with(|f| f.steady_resume = stayed);
        viper::log!(
            "vr: the game's own camera is over: the VR view goes on{}",
            if stayed { ", looking where it did" } else { "" }
        );
    }
    // (Seen from behind, third.rs, the whole character is drawn, its head and clothes too.)
    let third = third::active();
    // (Read once for this run: the hook may change it before the end, and a character shown and hidden in one
    // run was kept as one the game itself had invisible.)
    let getting_in = car::entry_unseen(viper_rt::sys::now_us());
    if shows_early(lost_screen, third, getting_in) {
        show_player(g, shared);
    } else if cfg.hide_body {
        hide_player_now(g, shared);
    }
    // (`veh_entry_unseen` is decided further down, with the rest: it is shown again there.)

    // Hand the camera to the per-call update (again, if it found it gone), count this run, and
    // turn the camera here only when `every_call` is off.
    let now_us = viper_rt::sys::now_us();
    let thread = viper_rt::sys::thread_id();
    let gp = gameplay_rotation();
    recoil::tick(now_us, gp.yaw, gp.pitch, pose::shots_mine());
    let vehicle = me.vehicle().ok().flatten();
    // The engine starts with the player seated (a car hot-wired: the character sits up from
    // under the wheel): the seat's eye point goes up with the head (`Frame::follow_head`).
    {
        let seen = vehicle
            .as_ref()
            .map_or((0, None), |v| (v.address(), v.is_engine_on().ok()));
        car::set_engine_on(seen.1 == Some(true));
        viewport::set_engine(seen.1 == Some(true));
        if seen.0 != 0 && seen.1 != Some(true) {
            // SAFETY: the timer, on the home thread; the player's live ped and its vehicle.
            unsafe { minigame::ask_wires(me.address(), seen.0, now_us) };
        }
        shared.borrow_mut().seat.now(seen.0, seen.1, now_us);
        if shared.borrow_mut().engine.step(seen.0, seen.1) {
            car::engine_started(viper_rt::sys::now_us());
        }
    }
    let cabin = vehicle
        .as_ref()
        .is_some_and(|v| v.door_count().is_ok_and(|n| n > 0));
    let at_wheel = vehicle
        .and_then(|v| v.driver().ok().flatten())
        .is_some_and(|d| d.entity().address() == me.entity().address());
    let target = me.entity().handle().ok().map(|handle| Target {
        ped: me.entity().address(),
        handle,
        base: cfg.offset_for(in_vehicle),
        on_foot: !in_vehicle,
        armed: me.is_armed().unwrap_or(false),
        cabin,
        drives: cabin && at_wheel,
        at_wheel,
    });
    let Some((report, events, note, view_yaw, fallen, calib_msg)) = FRAME.with(|f| {
        if fresh {
            // A new camera, made with `cfg.fov`: the game may give it the id of the one that is
            // gone, so the fov applied to that one must not carry over, and that id, ours again,
            // must not be forgotten as lost.
            f.cam = None;
            f.lost = None;
            f.applied_off = None;
        }
        f.set_target(target);
        // Unless a hook call found it destroyed since this run began: the next run sees to that.
        if f.lost != Some(cam) {
            f.publish(cam, cfg.fov);
        }
        let (report, events) = f.on_timer(now_us, thread, gp);
        (
            report,
            events,
            f.note
                .take()
                .or_else(|| f.snap_note.take())
                .or_else(|| f.stance_note.take())
                .or_else(|| f.walk_note.take())
                .or_else(|| f.arm_note.take())
                .or_else(|| f.lead_note.take())
                .or_else(|| f.third_note.take())
                .or_else(|| f.car_note.take())
                .or_else(|| f.ground.said())
                .or_else(|| f.fall.said()),
            f.view_yaw,
            f.follower.fallen(ARMS_FALL_STREAK)
                || f.target.is_some_and(|t| {
                    viper_rt::engine::local_ped() == t.ped && lying_down(t.ped, t.on_foot, now_us)
                }),
            f.calib_msg.take(),
        )
    }) else {
        return Ok(Flow::Continue);
    };
    if let Some(msg) = calib_msg {
        let _ = g.notify(&msg);
    }
    // The game's own switching off of script cameras (screen.rs): its hook, once.
    if cfg.keep_screen && !SCREEN_HOOK.swap(true, Ordering::AcqRel) {
        // SAFETY: a script run, the game's code as loaded.
        match unsafe { screen::install() } {
            Ok(how) => viper::log!("vr screen: hook {how}: scripts that switch the cameras off no longer take the screen from the VR camera"),
            Err(e) => viper::log!("vr screen: no hook ({e}): the screen is taken back a frame later"),
        }
    }
    // The picture's hook (viewport.rs), once, whatever the settings say: every frame the game
    // builds is stamped there with the head pose it was drawn with, and the host shows each
    // picture by that pose. Without it the host guesses the pose by `delay_frames` and the picture
    // shakes as the head turns (it was only put in with `camera_lead` and `head_position`, so
    // "Crouch and lean" off shook the view from the next start). The headset's movement goes on
    // the frames only with those two on (lead.rs, `set_offset`).
    if !LEAD_HOOK.swap(true, Ordering::AcqRel) {
        let moves = picture_moves(cfg.camera_lead, cfg.head_position);
        match viewport::ensure() {
            Ok(how) => viper::log!(
                "vr lead: viewport hook {how}: each frame carries its head pose for the host; {}",
                if moves {
                    "the headset's movement can go on the picture once the frame is checked"
                } else {
                    "the headset's movement does not go on the picture (camera_lead or head_position is off)"
                }
            ),
            Err(e) => viper::log!("vr lead: no viewport hook ({e}): the frames carry no head pose (the host goes by delay_frames: the picture may shake as the head turns) and the camera stays at the eye point, without the headset's movement"),
        }
    }
    // The view as wide as the headset sees (viewport.rs): its hook, once the headset asks for it.
    if viewport::shape_wanted() && !SHAPE_HOOK.swap(true, Ordering::AcqRel) {
        // SAFETY: a script run, the game's code as loaded.
        match unsafe { viewport::install_shape() } {
            Ok(how) => viper::log!("vr shape: hook {how}: {}", viewport::shape_note()),
            Err(e) => viper::log!("vr shape: no hook ({e}): the picture stays 16:9"),
        }
    }
    // Each eye only what it sees (lens.rs): the game's code that would not know of it, once.
    if lens::wanted() && !LENS_HOOKS.swap(true, Ordering::AcqRel) {
        // SAFETY: a script run, the game's code as loaded.
        let how = unsafe { lens::install() };
        viper::log!("vr lens: {}; the game's code: {how}", lens::note());
    }
    // (`drawn_size`, bodysize.rs) Once: the model's number was no size, and is not used.
    if let Some(line) = bodysize::odd_line() {
        viper::log!("{line}");
    }
    // (jumps.rs) Jumps of the whole view on foot, each with its parts (a few a minute).
    jumps::tell();
    // A sharp picture while our camera has the screen (sharp.rs).
    sharp::keep(g, cfg.sharp && !lost_screen);
    // And which of the game's own screen effects, which that does not reach, were on: for the log (fxwatch.rs).
    // SAFETY: a script run, the player's own character.
    let line = unsafe {
        fxwatch::tick(
            cfg.sharp && !lost_screen,
            me.entity().address(),
            viper_rt::sys::now_us(),
        )
    };
    if let Some(line) = line {
        viper::log!("vr effects: {line}");
    }
    // (`no_breathless_blur`, breathless.rs) The one for no stamina left is not started in the VR view.
    // SAFETY: as above.
    let line =
        unsafe { breathless::tick(!lost_screen, me.entity().address(), viper_rt::sys::now_us()) };
    if let Some(line) = line {
        viper::log!("vr breath: {line}");
    }
    // No black picture as the phone comes out or goes away (phoneblack.rs).
    phoneblack::tell(viper_rt::sys::now_us());
    // And the right hand's steps then (phonehand.rs).
    phonehand::tell(viper_rt::sys::now_us());
    // The game's motion blur off by its own settings while VR is on (postfx.rs).
    postfx::keep(
        true,
        cfg.postfx,
        cfg.rt_ab,
        cfg.rt_ab_rounds,
        viper_rt::sys::now_us(),
    );
    // Nor the driver's body in the look back from between the seats: turned to it, the player would
    // see their own open neck from beside it.
    let from_beside = in_vehicle && lookback::beside(viper_rt::sys::now_us());
    // (`veh_entry_hide`) While the character gets in and the view is not at its head yet: only its
    // arms, if more than that is shown. All of it shown, that is done with its bones (pose.rs).
    // (Not the legs kept: seen in a headset, the clothes were drawn out. The trunk and all the
    // clothes' own bones go to the shoulders, so what is shared between a leg that stays and the
    // hips or the trousers' bones reached from the legs up to the shoulders. With the arms only,
    // the one seam is where everything goes.)
    let trunk_away = in_vehicle
        && matches!(cfg.body_shown, pose::SHOW_TORSO | pose::SHOW_FULL)
        && cfg.veh_entry_hide
        && car::entry_hides(viper_rt::sys::now_us());
    pose::set_trunk_away(
        trunk_away && cfg.body_shown == pose::SHOW_FULL && !lost_screen && !third,
        viper_rt::sys::now_us(),
    );
    // (`body_shown`) Less than all of it: the other parts of the character are left out of the
    // main view's drawing, clothes and all (handsonly.rs). (`head_hide`) The head too, whatever is
    // shown; in a vehicle, and on the way in and out, by its bone as well: there it was seen all the
    // same (run 54), by something that is not the drawing of the parts.
    {
        let mut h = core::mem::replace(&mut shared.borrow_mut().handsonly, handsonly::State::new());
        let want = match cfg.body_shown {
            _ if lost_screen || third || g.cutscene_active() => None,
            pose::SHOW_HANDS => Some(handsonly::Mode::Hands),
            pose::SHOW_FOREARMS => Some(handsonly::Mode::Forearms),
            pose::SHOW_ARMS => Some(handsonly::Mode::Arms),
            pose::SHOW_TORSO if trunk_away => Some(handsonly::Mode::Arms),
            pose::SHOW_TORSO => Some(handsonly::Mode::Torso),
            pose::SHOW_FULL => Some(handsonly::Mode::Full),
            _ => None,
        };
        // (`veh_tool_hands_only`) At a locked door only the hands, and then the player's own choice again.
        let own = want;
        let want = own.map(|own| {
            if onlyhands::now(viper_rt::sys::now_us()) {
                handsonly::Mode::Hands
            } else {
                own
            }
        });
        let head = handsonly::Head {
            parts: cfg.head_hide == lead::HeadHide::Parts && cfg.camera_lead,
            bone: in_vehicle
                || pedask::ENTERING.yes(viper_rt::sys::now_us())
                || doorway::unseen(viper_rt::sys::now_us())
                // (At a lock or a safe the eyes are behind its face: its glasses were seen.)
                || doorway::off_head(viper_rt::sys::now_us()),
        };
        handsonly::set_way(cfg.body_shown_way);
        handsonly::set_probe(cfg.body_shown_probe);
        // SAFETY: a script run, the game's code as loaded, the player's own character.
        let line = unsafe {
            handsonly::tick(
                &mut h,
                want,
                own,
                head,
                me.entity().address(),
                viper_rt::sys::now_us(),
            )
        };
        shared.borrow_mut().handsonly = h;
        if let Some(line) = line {
            viper::log!("vr body parts: {line}");
        }
        // Whether the game gives the character other render data, with the phone out: for the log (bodydata.rs).
        if want.is_some() {
            // SAFETY: as above; it only reads.
            let data = unsafe { handsonly::who(me.entity().address()) };
            let data = data.ok().map(|(h, [made, drawn], _)| [h, made, drawn]);
            let now = viper_rt::sys::now_us();
            let line = shared
                .borrow_mut()
                .bodydata
                .tick(data, phone::out(now), now);
            if let Some(line) = line {
                viper::log!("vr body data: {line}");
            }
        }
        // The strands of hair, which are drawn past all that (strands.rs).
        let mut s = core::mem::replace(&mut shared.borrow_mut().strands, strands::State::new());
        // SAFETY: a script run, the game's code as loaded, the player's own character.
        let line = unsafe {
            strands::keep(
                &mut s,
                !(lost_screen || third || g.cutscene_active()),
                want,
                cfg.head_hide != lead::HeadHide::Off && cfg.camera_lead,
                me.entity().address(),
                viper_rt::sys::now_us(),
            )
        };
        shared.borrow_mut().strands = s;
        if let Some(line) = line {
            viper::log!("vr body parts: {line}");
        }
    }
    {
        // Once each time it changes, for the log.
        static SAID: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(u8::MAX);
        if SAID.swap(cfg.body_shown, Ordering::Relaxed) != cfg.body_shown {
            viper::log!(
                "vr body shown: {}",
                ["none", "hands", "arms", "torso", "full", "forearms"]
                    [usize::from(cfg.body_shown.min(5))]
            );
        }
    }
    // (`veh_entry_unseen`) Getting into a vehicle in first person the whole character is not
    // drawn, clothes and hair with it (the hook says while that lasts, car.rs `entry_unseen`:
    // it lapses by itself when the hook's calls stop). From behind it is drawn as ever.
    // (`veh_exit_unseen`, doorway.rs) The same getting out, until the player can walk; and a
    // moment longer both ways if the view is not there yet.
    let now = viper_rt::sys::now_us();
    // (`wires_by_hand`, wires.rs) But for its hands, which hold the wires of a hotwire.
    let hands = wires::shown(now);
    let getting_in = getting_in && !hands;
    let unseen = !lost_screen && (getting_in || (!third && !hands && doorway::unseen(now)));
    let hides = should_hide_body(
        cfg.hide_body || from_beside || unseen,
        cfg.hide_on_fall,
        lost_screen,
        fallen,
    );
    if hides_late(third, getting_in, hides) {
        if let Some((was, reads)) = hide_player_now(g, shared).filter(|_| unseen) {
            UNSEEN_HID.store(true, Ordering::Relaxed);
            UNSEEN_OUT.store(!getting_in, Ordering::Relaxed);
            unseen_said(true, was, reads);
        }
    } else {
        show_player(g, shared);
    }
    // Standing still, the body turns to where the player looks once that is far to a side (the
    // stick turning the view, or the head): else the camera, ahead of the head in the view,
    // looks at the body from in front of it, or back over its shoulder.
    // Not while aiming: the game turns the body to the aim itself.
    let may_follow =
        cfg.room_step && cfg.room_follow && !in_vehicle && !lost_screen && !fallen && !third;
    follow::set_around(
        me.position()
            .ok()
            .filter(|_| may_follow)
            .and_then(|at| look_around(g, at, now_us)),
    );
    // What is solid before the eyes (wall.rs).
    let now_us = viper_rt::sys::now_us();
    if wall::due(now_us) {
        let on = wall::on() && !in_vehicle && !lost_screen && !fallen && !third;
        wall::set_walls(
            wall::eye(now_us)
                .filter(|_| on)
                .zip(me.position().ok())
                .map_or([None; 2], |(eye, at)| look_ahead(g, at, eye)),
            now_us,
        );
    }
    // The ground under the eyes (ground.rs), lying or not.
    if ground::on() && !in_vehicle && !lost_screen && !third {
        if let (Some((eye, up_z)), Ok(at)) = (ground::due(now_us), me.position()) {
            ground::set_floor(look_down(g, at, up_z, eye), now_us);
        }
    }
    // What is solid behind, where the view from behind is or is about to be (clearway.rs).
    if let Some(want) = clearway::want(now_us) {
        let kept = clearway::room(now_us)
            .filter(|r| r.seated == want.seated)
            .map(|r| r.way);
        clearway::set_room(look_behind(g, want, kept), now_us);
    }
    let may_turn =
        cfg.turn_body && !in_vehicle && !lost_screen && !fallen && !third && !g.is_aiming();
    let by_frame = cfg.turn_smooth && cfg.every_call;
    if may_turn && by_frame {
        if let (Some(view), Ok(body), Ok(at)) = (view_yaw, me.heading(), me.position()) {
            // About to turn: whether there is room to do it round the eyes.
            if wrap_angle(view - body).abs() > stand_turn(&cfg).0 * 0.5 {
                TURN_ROOM.store(room_to_turn(g, at, body), Ordering::Relaxed);
            }
        }
    }
    TURN_OK_US.store(
        if may_turn && by_frame {
            now_us.max(1)
        } else {
            0
        },
        Ordering::Release,
    );
    if may_turn && !by_frame {
        if let (Some(view), Ok(body)) = (view_yaw, me.heading()) {
            let speed = me.entity().speed().unwrap_or(f32::INFINITY);
            let mut st = shared.borrow_mut();
            let dt = if st.turn_us == 0 {
                0.0
            } else {
                (now_us.saturating_sub(st.turn_us) as f32 / 1_000_000.0).min(0.1)
            };
            st.turn_us = now_us;
            let (turning, step) = body_turn(
                st.turning,
                view - body,
                speed,
                dt,
                cfg.turn_angle.to_radians(),
                cfg.turn_speed.to_radians(),
            );
            if turning && !st.turning {
                st.turns += 1;
                if st.turns == 1 {
                    viper::log!("vr: the body turns to the view (standing still, looking {:.0} degrees away)", wrap_angle(view - body).to_degrees());
                }
            }
            st.turning = turning;
            drop(st);
            if let Some(step) = step {
                let _ = me.set_heading(body + step);
            }
        }
    } else {
        let mut st = shared.borrow_mut();
        st.turning = false;
        st.turn_us = 0;
    }
    log_events(events);
    if let Some(line) = note {
        viper::log!("{line}");
    }
    if let Some(line) = report {
        viper::log!("{line}");
    }
    Ok(Flow::Continue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_hands_are_held_to_the_view_only_where_an_armed_body_would_be() {
        // As it comes: on in Gamepad mode, off in Motion mode. What the player set wins.
        let cfg = Config::DEFAULT;
        // (The crouch's line names the button, or that there was none.)
        let l = crouch_line(
            true,
            -0.02,
            [Some(460), Some(90_040)],
            Some(-0.01),
            false,
            Some(1340),
            Some(2260),
        );
        assert!(l.contains(
            "went into a crouch (head bone at -0.02; the bone itself was last up 1.3 s before)"
        ));
        assert!(
            l.contains("B on the right controller was down 0.5 s before"),
            "{l}"
        );
        assert!(l.contains(
            "a stick's click was last down 90.0 s before; the VR menu was last open 2.3 s before; the headset is 0.01 m below"
        ));
        assert!(l.ends_with("leaves the body to the game") && !l.contains("no button"));
        let l = crouch_line(true, 0.1, [None, Some(8000)], Some(0.03), true, None, None);
        assert!(l.contains("was never down") && l.contains("(no button of the controllers"));
        assert!(l.contains("the VR menu was never open") && l.contains("not seen on the other"));
        assert!(l.contains("0.03 m above") && l.ends_with("bent with the headset"));
        let l = crouch_line(false, 0.5, [None; 2], None, false, Some(900), Some(0));
        assert!(l.contains("is up again") && l.contains("was last down 0.9 s before"));
        assert!(l.contains("the VR menu is open"));
        assert!(cfg.body_with_view.is_none());
        assert!(cfg.body_with_view_in(true) && !cfg.body_with_view_in(false));
        for set in [true, false] {
            let cfg = Config {
                body_with_view: Some(set),
                ..Config::DEFAULT
            };
            assert!(cfg.body_with_view_in(true) == set && cfg.body_with_view_in(false) == set);
        }
        assert!(!body_with_view_now(false, false, true, false, false));
        // On: empty hands, the stick pushed.
        assert!(body_with_view_now(true, false, true, false, false));
        // Not at rest (standing has its own turn), not armed (its own hold), not sprinting, not
        // where the body is the game's.
        assert!(!body_with_view_now(true, false, false, false, false));
        assert!(!body_with_view_now(true, true, true, false, false));
        assert!(!body_with_view_now(true, false, true, true, false));
        assert!(!body_with_view_now(true, false, true, false, true));
        // Switched on in mid-walk with the body 80 degrees from the view: the body comes round
        // by degrees from where it faces (the view is not in this at all), never past it.
        let (mut at, face) = (0.0f32, 80.0f32.to_radians());
        let mut now = 10_000_000u64;
        EASE_US.store(now, Ordering::Relaxed);
        let mut most = 0.0f32;
        for _ in 0..60 {
            now += 35_000;
            let next = torso_ease(at, face, now);
            most = most.max(wrap_angle(next - at).abs());
            assert!(wrap_angle(face - next).abs() <= wrap_angle(face - at).abs());
            at = next;
        }
        assert!(
            most < 30.0f32.to_radians() && wrap_angle(face - at).abs() < 0.02,
            "{most} {at}"
        );
    }

    #[test]
    fn gamepad_and_motion_walk_the_same_way_as_they_come() {
        // `pad_look` is off as it comes: nothing of Gamepad's own is in the walk.
        let cfg = Config::DEFAULT;
        assert!(!cfg.pad_look);
        // Standing, the body turns to the view from the same angle at the same speed.
        assert_eq!(stand_turn_in(&cfg, false), stand_turn_in(&cfg, true));
        assert_eq!(
            stand_turn_in(&cfg, true),
            (cfg.turn_angle.to_radians(), cfg.turn_speed.to_radians())
        );
        // The same head, body and stick give the same heading to hold the body to.
        for (stand, follow, heading, face) in [
            (None, false, 0.3f32, 0.5f32),
            (Some(0.2), false, 0.3, 1.4),
            (Some(0.2), true, 0.3, 0.9),
        ] {
            let at = |pad| {
                let turn = cfg.turn_body.then(|| stand_turn_in(&cfg, pad).0);
                stand_direction(stand, follow, heading, face, turn)
            };
            assert_eq!(at(false), at(true));
        }
        for (lr, ud) in [(0.0f32, -1.0f32), (1.0, 0.0), (-0.6, 0.6), (0.1, 0.1)] {
            // (The stick is not turned: `Travel` is not stepped, its angle is 0.)
            assert_eq!(padwalk::unturned(lr, ud, 0.0), (lr, ud));
        }
        // To the host: the same but for what the hands ask.
        let all = GAME_HEAD_DRIVEN | GAME_ON_FOOT | GAME_STRAFE | GAME_SNAP | GAME_ROOM_STEP;
        for flags in [all, all | GAME_GESTURES, GAME_ON_FOOT | GAME_FISTS] {
            let (motion, pad) = (told_in(flags, false), told_in(flags, true));
            assert_eq!((motion ^ pad) & !GAME_GESTURES, 0);
            assert_eq!(pad & GAME_GESTURES, 0);
            assert_eq!(pad & all, flags & all);
        }
        // With the setting on, only Gamepad changes.
        let on = Config {
            pad_look: true,
            ..Config::DEFAULT
        };
        assert_eq!(stand_turn_in(&on, false), stand_turn_in(&cfg, false));
        assert!(stand_turn_in(&on, true).0 < stand_turn_in(&cfg, true).0);
    }

    #[test]
    fn dot_screen_places() {
        // The axes are the ones the rotation is read back from.
        for r in [
            Rotation {
                pitch: 0.3,
                roll: -0.4,
                yaw: 1.1,
            },
            Rotation {
                pitch: -0.7,
                roll: 0.9,
                yaw: -2.5,
            },
        ] {
            let back = rotation_of(dot_axes(r));
            assert!(
                (back.pitch - r.pitch).abs() < 1e-4
                    && (back.roll - r.roll).abs() < 1e-4
                    && (back.yaw - r.yaw).abs() < 1e-4,
                "{back:?}"
            );
        }
        let mut view = viper::CameraView {
            position: Vec3::new(10.0, 20.0, 5.0),
            rotation: Rotation {
                pitch: 0.2,
                roll: 0.3,
                yaw: 0.7,
            },
            fov: 60.0,
        };
        let fwd = dot_axes(view.rotation)[1];
        let (x, y) = dot_screen(&view, view.position + fwd * 30.0).unwrap();
        assert!((x - 960.0).abs() < 0.01 && (y - 540.0).abs() < 0.01);
        assert!(dot_screen(&view, view.position - fwd * 30.0).is_none());
        // Level, looking along +y: half way up to the top edge, and the same angle to the right.
        view.rotation = Rotation::default();
        let half = 10.0 * libm::tanf(30f32.to_radians()) * 0.5;
        let (x, y) = dot_screen(&view, view.position + Vec3::new(0.0, 10.0, half)).unwrap();
        assert!(
            (x - 960.0).abs() < 0.01 && (y - 270.0).abs() < 0.01,
            "{x} {y}"
        );
        let (x, y) = dot_screen(&view, view.position + Vec3::new(half, 10.0, 0.0)).unwrap();
        assert!(
            (x - 1230.0).abs() < 0.01 && (y - 540.0).abs() < 0.01,
            "{x} {y}"
        );
        assert!(dot_screen(&view, view.position + Vec3::new(0.0, 10.0, half * 2.1)).is_none());
        // The head tilted right side down: what is above goes to the left of the picture.
        view.rotation.roll = core::f32::consts::FRAC_PI_2;
        let (x, y) = dot_screen(&view, view.position + Vec3::new(0.0, 10.0, half)).unwrap();
        assert!(x < 960.0 && (y - 540.0).abs() < 0.01, "{x} {y}");
        assert_ne!(dot_pack(0.0, 0.0, 2.0), 0);
        assert_ne!(dot_pack(700.0, 300.0, 14.0), dot_pack(701.0, 300.0, 14.0));
    }

    #[test]
    fn the_pictures_eye_slides_to_the_eye_point() {
        let at = Vec3::new(0.0, 0.14, 0.62);
        // The push of a run, 13 cm ahead: 1.5 m/s at most, so 4.5 cm in a call of 30 ms.
        let want = Vec3::new(0.0, 0.27, 0.62);
        let mut eye = Some(at);
        let mut most = 0.0f32;
        for _ in 0..10 {
            let next = eye_slide(eye, want, 0.03, false);
            most = most.max((next - eye.unwrap()).length());
            eye = Some(next);
        }
        assert!(most < 0.0451, "{most}");
        assert_eq!(eye, Some(want));
        // Nothing to slide from, no time, or far away (another body): at once.
        assert_eq!(eye_slide(None, want, 0.03, false), want);
        assert_eq!(eye_slide(Some(at), want, 0.0, false), want);
        let fell = Vec3::new(0.0, 1.2, 0.1);
        assert_eq!(eye_slide(Some(at), fell, 0.03, false), fell);
        // The camera under it: running, not for 13 cm ahead (it was, a second after the last
        // time: the jump); standing, as before; for the height, as before; far away, anyway.
        assert!(smooth_reattach(None, want, 0, true));
        assert!(!smooth_reattach(Some(at), want, 5_000_000, true));
        assert!(should_reattach(Some(at), want, 5_000_000, true, true));
        assert!(smooth_reattach(Some(at), want, 5_000_000, false));
        assert!(!smooth_reattach(Some(at), want, 500_000, false));
        let low = Vec3::new(0.0, 0.14, 0.40);
        assert!(smooth_reattach(Some(at), low, 200_000, true));
        assert!(smooth_reattach(
            Some(at),
            Vec3::new(0.0, 0.60, 0.62),
            1_000_000,
            true
        ));
        assert!(!smooth_reattach(
            Some(at),
            Vec3::new(f32::NAN, 0.0, 0.0),
            9_000_000,
            false
        ));
    }

    #[test]
    fn the_dot_is_as_solid_as_asked() {
        // As before at 1.0: a solid disc, the rim at 220, clear corners.
        let side = DOT_PX as usize;
        let at = |px: &[u8], x: usize, y: usize| px[(y * side + x) * 4 + 3];
        let solid = dot_pixels([255, 30, 20], dot_alpha(1.0));
        assert_eq!(solid.len(), side * side * 4);
        assert_eq!(
            (at(&solid, 16, 16), at(&solid, 16, 3), at(&solid, 0, 0)),
            (255, 220, 0)
        );
        assert_eq!(&solid[(16 * side + 16) * 4..][..3], &[255, 30, 20]);
        // Half: the disc and the rim by as much, the colour as it was.
        let half = dot_pixels([255, 30, 20], dot_alpha(0.5));
        assert_eq!(
            (at(&half, 16, 16), at(&half, 16, 3), at(&half, 0, 0)),
            (128, 110, 0)
        );
        assert_eq!(&half[(16 * side + 16) * 4..][..3], &[255, 30, 20]);
        // Never clearer than 0.2, and a number that is none is solid.
        assert_eq!(
            (dot_alpha(0.0), dot_alpha(0.2), dot_alpha(7.0)),
            (51, 51, 255)
        );
        assert_eq!(dot_alpha(f32::NAN), 255);
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_lead_grows_while_the_camera_is_drawn_behind() {
        // 0.2 m a frame; the camera drawn 0.15 m behind: more lead, by a fraction of a frame.
        let l = next_lead(2.0, -0.15, 0.2);
        assert!(l > 2.0 && l < 2.1, "{l}");
        // Drawn well ahead: less lead; never below 0 or past the most.
        assert!(next_lead(2.0, 0.6, 0.2) < 2.0);
        assert_eq!(next_lead(0.0, 50.0, 0.2), 0.0);
        assert_eq!(next_lead(MAX_LEAD_FRAMES, -50.0, 0.2), MAX_LEAD_FRAMES);
        // Standing still: unchanged.
        assert_eq!(next_lead(2.0, -1.0, 0.0), 2.0);
    }

    #[test]
    fn eyes_go_towards_the_view() {
        use core::f32::consts::{FRAC_PI_2, PI};
        let ahead = eye_direction(1.0, 1.0);
        assert!(close(ahead.x, 0.0) && close(ahead.y, 1.0));
        // Looking left of the body (heading grows counter-clockwise): the eyes go to its left.
        let left = eye_direction(FRAC_PI_2, 0.0);
        assert!(close(left.x, -1.0) && close(left.y, 0.0), "{left:?}");
        // Looking back over the shoulder: behind the head, which then stays out of the view.
        let back = eye_direction(PI - 0.01 + 3.0, 3.0);
        assert!(back.y < -0.99, "{back:?}");
    }

    #[test]
    fn a_controller_says_where_the_fingers_and_the_thumb_point() {
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0e-4);
        // A controller held level (the grip's axes are the headset's): fingers along -Y, thumb -Z.
        let (a, t) = grip_directions([0.0, 0.0, 0.0, 1.0], true, [0.0; 3]).unwrap();
        assert!(
            near(a, [0.0, -1.0, 0.0]) && near(t, [0.0, 0.0, -1.0]),
            "{a:?} {t:?}"
        );
        // Turned a quarter around X (as a controller held upright is): fingers ahead (-Z), thumb up (+Y).
        let h = core::f32::consts::FRAC_1_SQRT_2;
        let (a, t) = grip_directions([h, 0.0, 0.0, h], true, [0.0; 3]).unwrap();
        assert!(
            near(a, [0.0, 0.0, -1.0]) && near(t, [0.0, 1.0, 0.0]),
            "{a:?} {t:?}"
        );
        // Bent 90 degrees towards the back of the hand (a right hand's back is +X here).
        let (a, t) = grip_directions([0.0, 0.0, 0.0, 1.0], true, [0.0, 0.0, 90.0]).unwrap();
        assert!(
            near(a, [1.0, 0.0, 0.0]) && near(t, [0.0, 0.0, -1.0]),
            "{a:?} {t:?}"
        );
        // A left hand's back is the other way.
        let (a, _) = grip_directions([0.0, 0.0, 0.0, 1.0], false, [0.0, 0.0, 90.0]).unwrap();
        assert!(near(a, [-1.0, 0.0, 0.0]), "{a:?}");
        // Swung 90 degrees towards the thumb: the fingers where the thumb was.
        let (a, _) = grip_directions([0.0, 0.0, 0.0, 1.0], true, [0.0, 90.0, 0.0]).unwrap();
        assert!(near(a, [0.0, 0.0, -1.0]), "{a:?}");
        let (a, _) = grip_directions([0.0, 0.0, 0.0, 1.0], false, [0.0, 90.0, 0.0]).unwrap();
        assert!(near(a, [0.0, 0.0, -1.0]), "{a:?}");
        // Rolled 90 degrees: the thumb towards the back of the hand.
        let (a, t) = grip_directions([0.0, 0.0, 0.0, 1.0], true, [90.0, 0.0, 0.0]).unwrap();
        assert!(
            near(a, [0.0, -1.0, 0.0]) && near(t, [1.0, 0.0, 0.0]),
            "{a:?} {t:?}"
        );
        let (_, t) = grip_directions([0.0, 0.0, 0.0, 1.0], false, [90.0, 0.0, 0.0]).unwrap();
        assert!(near(t, [-1.0, 0.0, 0.0]), "{t:?}");
    }

    #[test]
    fn the_wrist_is_behind_the_grip() {
        let grip = Vec3::new(0.2, 0.4, -0.3);
        assert_eq!(wrist_from_grip(grip, None, true, 0.08, 0.02), grip);
        // Fingers ahead, thumb up: a right hand's back is to the right, a left hand's to the left.
        let turn = Some((Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)));
        let w = wrist_from_grip(grip, turn, true, 0.08, 0.02);
        assert!((w - Vec3::new(0.22, 0.32, -0.3)).length() < 1.0e-5, "{w:?}");
        let w = wrist_from_grip(grip, turn, false, 0.08, 0.02);
        assert!((w - Vec3::new(0.18, 0.32, -0.3)).length() < 1.0e-5, "{w:?}");
    }

    #[test]
    fn a_standing_body_stays_until_the_head_looks_far_to_a_side() {
        let turn = Some(45f32.to_radians());
        // It just stopped: held where it faces; a head a little to a side changes nothing.
        assert_eq!(stand_direction(None, false, 1.0, 1.3, turn), (1.0, false));
        // After a step to a side: held where the step left it, while the body is near the head.
        assert_eq!(
            stand_direction(Some(0.5), false, 0.9, 0.6, turn),
            (0.5, false)
        );
        // The body itself far from the head (the game turned it away): it comes round.
        assert_eq!(
            stand_direction(Some(0.5), false, 2.0, 0.6, turn),
            (0.6, true)
        );
        // The head far to a side: held to the head, coming round until the body is there.
        assert_eq!(
            stand_direction(Some(0.5), false, 0.5, 1.5, turn),
            (1.5, true)
        );
        assert_eq!(
            stand_direction(Some(1.5), true, 1.0, 1.6, turn),
            (1.6, true)
        );
        assert_eq!(
            stand_direction(Some(1.6), true, 1.58, 1.6, turn),
            (1.6, false)
        );
        // Across the back the short way round counts: 3.0 and -3.0 are 0.28 apart.
        assert_eq!(
            stand_direction(Some(3.0), false, 3.0, -3.0, turn),
            (3.0, false)
        );
        // `turn_body` off: never comes round.
        assert_eq!(
            stand_direction(Some(0.5), false, 0.5, 3.0, None),
            (0.5, false)
        );
        // A head that cannot be read: stays.
        assert_eq!(
            stand_direction(Some(0.5), true, 0.5, f32::NAN, turn),
            (0.5, false)
        );
    }

    #[test]
    fn turning_round_the_eyes_keeps_them_in_place() {
        let off = Vec3::new(0.05, 0.28, 0.66);
        for (h, step) in [(0.0f32, 0.12f32), (2.9, 0.4), (-1.3, -0.35)] {
            let d = turn_round(off, h, step);
            let was = turn(h, off);
            let is = turn(h + step, off) + Vec3::new(d[0], d[1], 0.0);
            assert!(close(was.x, is.x) && close(was.y, is.y) && close(was.z, is.z));
        }
        assert_eq!(turn_round(off, 1.0, 0.0), [0.0, 0.0]);
    }

    #[test]
    fn body_turns_only_standing_still_and_past_the_angle() {
        let (start, rate) = (45f32.to_radians(), 200f32.to_radians());
        // A small look to a side: nothing.
        assert_eq!(body_turn(false, 0.5, 0.0, 0.05, start, rate), (false, None));
        // Moving: nothing, and a turn under way stops.
        assert_eq!(body_turn(true, 1.5, 2.0, 0.05, start, rate), (false, None));
        // Far to the left: turns left by rate * dt, and goes on.
        let (turning, step) = body_turn(false, 1.5, 0.0, 0.05, start, rate);
        assert!(turning && close(step.unwrap(), rate * 0.05));
        // Under way it goes on below the starting angle, and ends at the view, not past it.
        let (turning, step) = body_turn(true, -0.1, 0.0, 0.05, start, rate);
        assert!(!turning && close(step.unwrap(), -0.1));
        // Across the back the short way round.
        let (_, step) = body_turn(false, 5.0, 0.0, 0.05, start, rate);
        assert!(step.unwrap() < 0.0);
    }

    #[test]
    fn a_hand_ahead_of_the_head_is_ahead_of_the_eyes_whatever_the_heading() {
        let eyes = Vec3::new(0.0, 0.1, 0.66);
        for yaw in [0.0f32, 1.2, -2.5] {
            // 0.3 m ahead, 0.2 m to the right, 0.25 m down, from the headset (OpenXR: -z ahead).
            let from_head = headset_to_world([0.2, -0.25, -0.3], yaw, 0.0, 0.0);
            let g = hand_goal(eyes, from_head, basis(yaw)).unwrap();
            assert!(
                close(g.x, 0.2) && close(g.y, 0.4) && close(g.z, 0.41),
                "{yaw}: {g:?}"
            );
        }
        // Looking to the left of the body, the hand goes with the view.
        let from_head = headset_to_world([0.0, 0.0, -0.3], core::f32::consts::FRAC_PI_2, 0.0, 0.0);
        let g = hand_goal(eyes, from_head, basis(0.0)).unwrap();
        assert!(close(g.y, 0.1) && close(g.x.abs(), 0.3), "{g:?}");
        // A controller left on a table two metres away is no hand.
        assert!(hand_goal(eyes, Vec3::new(0.0, 2.0, 0.0), basis(0.0)).is_none());
    }

    #[test]
    fn the_probe_tells_walking_back_from_turning_round() {
        // Body facing the view (heading 0.5), moving the opposite way: strafing backwards.
        let back = basis(0.5)[1] * -1.2;
        let (speed, to, body) = move_angles(0.5, 0.5, back);
        assert!(close(speed, 1.2) && close(to.unwrap().abs(), 180.0) && close(body, 0.0));
        // Body turned round and walking ahead of itself.
        let (_, to, body) = move_angles(0.5 + core::f32::consts::PI, 0.5, back);
        assert!(to.unwrap().abs() < 0.01 && close(body.abs(), 180.0));
        // Standing: no direction.
        assert!(move_angles(0.0, 0.0, Vec3::new(0.0, 0.1, 0.0)).1.is_none());
    }

    #[test]
    fn identity_head_looks_ahead() {
        let h = head_basis([0.0, 0.0, 0.0, 1.0]).unwrap();
        assert!(close(h[1].y, 1.0) && close(h[0].x, 1.0) && close(h[2].z, 1.0));
        let r = compose(0.0, 0.0, h, 0.0, false);
        assert!(close(r.yaw, 0.0) && close(r.pitch, 0.0) && close(r.roll, 0.0));
    }

    #[test]
    fn head_yaw_left_adds_to_body() {
        let h = head_basis(axis_quat(1, 0.5)).unwrap();
        let r = compose(1.0, 0.0, h, 0.0, false);
        assert!(close(r.yaw, 1.5), "{r:?}");
    }

    #[test]
    fn a_tipped_view_is_level_from_side_to_side_and_the_head_turns_on_it() {
        // (`third_tilt`) Looking ahead: down by the tilt, no roll; the head's own pitch is on top of it.
        let (down, yaw) = (-0.2, 1.0);
        let ahead = compose(
            yaw,
            down,
            head_basis(axis_quat(0, 0.0)).unwrap(),
            0.0,
            false,
        );
        assert!(
            close(ahead.pitch, down) && close(ahead.yaw, yaw),
            "{ahead:?}"
        );
        assert!(close(ahead.roll, 0.0), "{ahead:?}");
        let up = compose(
            yaw,
            down,
            head_basis(axis_quat(0, 0.3)).unwrap(),
            0.0,
            false,
        );
        assert!(close(up.pitch, 0.1) && close(up.roll, 0.0), "{up:?}");
        // In a vehicle's frame the same.
        let seat = tipped(basis(yaw), down);
        let h = head_basis(axis_quat(1, 0.5)).unwrap();
        let (a, b) = (
            car::compose_in(seat, h, 0.0, false),
            compose(yaw, down, h, 0.0, false),
        );
        assert!(close(a.pitch, b.pitch) && close(a.yaw, b.yaw) && close(a.roll, b.roll));
    }

    #[test]
    fn head_pitch_up() {
        let h = head_basis(axis_quat(0, 0.3)).unwrap();
        let r = compose(2.0, 0.0, h, 0.0, false);
        assert!(close(r.pitch, 0.3) && close(r.yaw, 2.0), "{r:?}");
    }

    #[test]
    fn the_camera_coming_round_leaves_the_view_still() {
        let (mut gp, mut off) = (3.0f32, 0.0f32);
        for _ in 0..200 {
            gp = wrap_angle(gp + 0.02);
            off = steady(off, 0.02);
            assert!(wrap_angle(gp + off - 3.0).abs() < 1e-3);
        }
        assert_eq!(steady(0.5, 2.0), 0.5);
        assert_eq!(steady(0.5, f32::NAN), 0.5);
    }

    #[test]
    fn the_games_camera_cut_to_the_look_is_told_from_other_cuts() {
        let rad = f32::to_radians;
        // As logged: the head 98.7 deg from the game's camera, and a cut of 97.1.
        assert!(cut_to_look(rad(0.0), rad(97.1), rad(98.7)));
        assert!(cut_to_look(
            rad(150.0),
            rad(150.0 + 76.3 - 360.0),
            rad(229.7)
        ));
        // A scene that faces somewhere else, a turn away from the look, one from it to it.
        assert!(!cut_to_look(rad(0.0), rad(140.0), rad(20.0)));
        assert!(!cut_to_look(rad(20.0), rad(-80.0), rad(20.0)));
        assert!(!cut_to_look(rad(20.0), rad(25.0), rad(20.0)));
        assert!(!cut_to_look(0.0, f32::NAN, 0.0) && !cut_to_look(0.0, 1.5, f32::NAN));
    }

    #[test]
    fn recenter_removes_head_yaw() {
        let h = head_basis(axis_quat(1, 0.7)).unwrap();
        let c = heading_of(Vec3::new(h[1].x, h[1].y, 0.0));
        let r = compose(0.2, 0.0, h, c, false);
        assert!(close(r.yaw, 0.2), "{r:?}");
    }

    #[test]
    fn rate_counts_gaps_and_turns() {
        let rot = |yaw: f32| Rotation {
            pitch: 0.0,
            roll: 0.0,
            yaw,
        };
        let mut r = Rate::new();
        r.note(1_000_000, Some(rot(0.0)));
        r.note(1_033_000, Some(rot(0.0)));
        r.note(1_100_000, Some(rot(0.5)));
        assert_eq!(
            (r.n, r.gaps, r.min_us, r.max_us, r.sum_us),
            (3, 2, 33_000, 67_000, 100_000)
        );
        assert_eq!((r.gp_seen, r.gp_changed), (2, 1));
        let next = r.carry();
        assert_eq!(
            (next.n, next.last_us, next.min_us),
            (0, 1_100_000, u64::MAX)
        );
        assert!(
            r.describe(1.0)
                .starts_with("3.0/s n=3 gap_us min/avg/max=33000/50000/67000 gp_changed=1/2"),
            "{}",
            r.describe(1.0)
        );
    }

    #[test]
    fn report_every_window() {
        let rot = |yaw: f32| Rotation {
            pitch: 0.0,
            roll: 0.0,
            yaw,
        };
        let mut f = Frame::new();
        f.start(10_000_000);
        // 30 s of calls, one every 33 333 us.
        for i in 0..900u64 {
            f.diag
                .calls
                .note(10_000_000 + i * 33_333, Some(rot(i as f32 * 0.01)));
        }
        f.diag.timer.note(10_100_000, Some(rot(0.0)));
        f.diag.timer.note(10_700_000, Some(rot(1.0)));
        assert!(f.report(39_999_999, false).is_none());
        let line = f.report(40_000_000, false).unwrap();
        assert!(line.starts_with("vr diag 30.0s rotation_by=every_call | calls 30.0/s n=900 gap_us min/avg/max=33333/33333/33333 gp_changed=899/899"), "{line}");
        assert!(
            line.contains(
                "| timer 0.1/s n=2 gap_us min/avg/max=600000/600000/600000 gp_changed=1/1"
            ),
            "{line}"
        );
        // A new window: counts start over, the last samples stay.
        assert_eq!(
            (f.diag.calls.n, f.diag.since_us, f.diag.calls.last_us),
            (0, 40_000_000, 10_000_000 + 899 * 33_333)
        );
        std::println!("{line}");
    }

    #[test]
    fn last_report_when_vr_goes_off() {
        let rot = |yaw: f32| Rotation {
            pitch: 0.0,
            roll: 0.0,
            yaw,
        };
        let mut f = Frame::new();
        f.start(10_000_000);
        for i in 0..60u64 {
            f.diag.calls.note(10_000_000 + i * 33_333, Some(rot(0.0)));
        }
        // Too short a window: nothing.
        assert!(f.report(10_999_999, true).is_none());
        let line = f.report(12_000_000, true).unwrap();
        assert!(
            line.starts_with("vr diag 2.0s (vr off) rotation_by=every_call | calls 30.0/s n=60"),
            "{line}"
        );
        // Off in the settings: never.
        let mut g = Frame::new();
        g.config.diag = false;
        g.start(10_000_000);
        assert!(g.report(50_000_000, true).is_none() && g.report(50_000_000, false).is_none());
    }

    #[test]
    fn arms_pause_in_vehicle_and_when_fallen_unless_overridden() {
        assert_eq!(
            arm_pause(true, false, false, false, false),
            ArmPause::Active
        );
        assert_eq!(
            arm_pause(false, false, false, false, false),
            ArmPause::Vehicle
        );
        assert_eq!(
            arm_pause(false, true, false, false, false),
            ArmPause::Active
        );
        assert_eq!(
            arm_pause(false, false, false, true, false),
            ArmPause::Active
        );
        assert_eq!(arm_pause(true, false, true, false, false), ArmPause::Fallen);
        assert_eq!(arm_pause(true, false, true, false, true), ArmPause::Active);
        assert_eq!(arm_pause(false, true, true, false, false), ArmPause::Fallen);
        // Vehicle check wins over fallen when unarmed and neither override is set.
        assert_eq!(
            arm_pause(false, false, true, false, false),
            ArmPause::Vehicle
        );
        // Even with arms_in_vehicle enabled, fallen still pauses unless arms_on_fall is set.
        assert_eq!(arm_pause(false, false, true, true, false), ArmPause::Fallen);
    }

    #[test]
    fn a_lasting_other_fov_is_another_camera() {
        let mut o = OtherView::default();
        // Ours; then a short switch-off (0.5 s of the game's 50 degrees): nothing.
        assert!(!o.step(1_000_000, (99.0, 1), 99.0, 90.0));
        assert!(!o.step(2_000_000, (50.0, 2), 99.0, 90.0));
        assert!(!o.step(2_500_000, (50.0, 3), 99.0, 90.0));
        assert!(!o.step(2_600_000, (99.0, 4), 99.0, 90.0));
        // The shot after an arrest: held while it lasts, loading frames or not.
        assert!(!o.step(3_000_000, (38.2, 5), 99.0, 90.0));
        assert!(!o.step(3_700_000, (38.2, 5), 99.0, 90.0));
        assert!(o.step(3_800_000, (38.2, 6), 99.0, 90.0));
        assert!(o.step(60_000_000, (38.2, 6), 99.0, 90.0));
        assert!(o.step(60_100_000, (f32::NAN, 7), 99.0, 90.0));
        // Over at the first frame of ours.
        assert!(!o.step(60_200_000, (99.0, 8), 99.0, 90.0));
        assert!(!o.step(60_300_000, (50.0, 9), 99.0, 90.0));
        // Our fov not known yet: never.
        assert!(!o.step(70_000_000, (50.0, 10), 0.0, 90.0));
        // After a respawn: ours is a new camera, still with the fov it was made with.
        let mut o = OtherView::default();
        assert!(!o.step(1_000_000, (39.0, 1), 99.0, 90.0));
        assert!(o.step(1_700_000, (39.0, 2), 99.0, 90.0));
        assert!(!o.step(1_800_000, (90.0, 3), 99.0, 90.0));
    }

    /// One run of the timer: whether the character is hidden after it. Shown and hidden again in the same run
    /// is what must not be.
    fn timer_run(was: bool, [lost, third, getting_in, hide_body, fallen]: [bool; 5]) -> bool {
        let mut hidden = was;
        let shown = shows_early(lost, third, getting_in);
        if shown {
            hidden = false;
        } else if hide_body {
            hidden = true;
        }
        let unseen = !lost && getting_in;
        let hides = should_hide_body(hide_body || unseen, true, lost, fallen);
        if hides_late(third, getting_in, hides) {
            assert!(!shown, "{lost} {third} {getting_in} {hide_body} {fallen}");
            hidden = true;
        } else {
            hidden = false;
        }
        hidden
    }

    #[test]
    fn the_character_is_not_hidden_in_the_run_it_was_shown_in_nor_kept_invisible() {
        for k in 0..64u32 {
            let bit = |b: u32| k & (1 << b) != 0;
            timer_run(bit(5), [bit(0), bit(1), bit(2), bit(3), bit(4)]);
        }
        // Read twice, with the hook's word in between, it was: then the alpha still reads this mod's own 0.
        assert!(shows_early(false, true, false) && hides_late(true, true, true));
        assert_eq!(own_alpha(Some(0)), 255);
        assert_eq!(own_alpha(None), 255);
        assert_eq!(own_alpha(Some(255)), 255);
        assert_eq!(own_alpha(Some(120)), 120);
    }

    #[test]
    fn the_cut_at_the_door_does_not_wait_for_a_character_hidden_by_hide_body() {
        // From behind, and then the game takes the character in: the calls until the view is its own.
        let calls = |hide_body: bool| {
            let mut cut = entryway::Cut::NEW;
            let mut hidden = timer_run(false, [false, true, false, hide_body, false]);
            let (mut now, mut n) = (1_000_000u64, 0);
            while cut.step(true, true, hidden, now) {
                n += 1;
                now += 36_000;
                hidden = timer_run(hidden, [false, true, true, hide_body, false]);
            }
            n
        };
        assert_eq!((calls(true), calls(false)), (1, 1));
        // What tells it is that the character is hidden, and not what for.
        UNDRAWN.store(true, Ordering::Relaxed);
        let told = UNDRAWN.load(Ordering::Relaxed) && !UNSEEN_HID.load(Ordering::Relaxed);
        assert!(told && !entryway::Cut::NEW.step(true, true, told, 5));
        UNDRAWN.store(false, Ordering::Relaxed);
    }

    #[test]
    fn hide_body_during_fall_unless_disabled_or_lost_screen() {
        assert!(!should_hide_body(false, true, false, false));
        assert!(should_hide_body(false, true, false, true));
        assert!(!should_hide_body(false, false, false, true));
        assert!(should_hide_body(true, false, false, false));
        assert!(!should_hide_body(true, true, true, true));
    }

    #[test]
    fn urgent_reattach_fires_on_large_posture_shifts() {
        let base = Vec3::new(0.0, 0.10, 0.65);
        // First attach always runs.
        assert!(should_reattach(None, base, 0, true, true));
        // Tiny move (< 2 mm) never reattaches.
        assert!(!should_reattach(
            Some(base),
            base + Vec3::new(0.0, 0.0, 0.001),
            5_000_000,
            true,
            true
        ));
        // Normal bob (12 cm on foot) waits for the 1 s cooldown in rare mode.
        let bob = base + Vec3::new(0.0, 0.0, 0.12);
        assert!(!should_reattach(Some(base), bob, 300_000, true, true));
        assert!(should_reattach(
            Some(base),
            bob,
            FOOT_REATTACH_US,
            true,
            true
        ));
        // Large shift (25 cm, e.g. ducking into a car) reattaches after the short urgent cooldown.
        let duck = base - Vec3::new(0.0, 0.0, 0.25);
        assert!(!should_reattach(Some(base), duck, 50_000, true, true));
        assert!(should_reattach(
            Some(base),
            duck,
            REATTACH_URGENT_US,
            true,
            true
        ));
        // Non-rare (Attach) mode always reattaches past 2 mm.
        assert!(should_reattach(
            Some(base),
            base + Vec3::new(0.0, 0.0, 0.01),
            0,
            true,
            false
        ));
    }

    #[test]
    fn a_small_change_of_the_seats_eye_point_is_seen_at_once() {
        let at = Vec3::new(0.0, 0.08, 0.48);
        let up = |m: f32| at + Vec3::new(0.0, 0.0, m);
        // Seat height a few centimetres up in the menu: nothing was attached anew for it.
        assert!(!should_reattach(Some(at), up(0.04), 9_000_000, false, true));
        for m in [0.0, 0.01, 0.04, 0.14] {
            let (way, anew) = seat_way(Some(at), up(m), 9_000_000, true);
            assert!((way.z - m).abs() < 1e-5 && way.y == 0.0 && !anew);
        }
        // Far away the camera goes there itself; until it may, the picture is there already.
        let (way, anew) = seat_way(Some(at), up(0.3), 9_000_000, true);
        assert!(way.length() == 0.0 && anew);
        let (way, anew) = seat_way(Some(at), up(0.3), 1_000, true);
        assert!((way.z - 0.3).abs() < 1e-5 && !anew);
        // Not attached yet, or something else has the picture's place: as before.
        assert!(seat_way(None, at, 0, true).1);
        let (way, anew) = seat_way(Some(at), up(0.06), 9_000_000, false);
        assert!(way.length() == 0.0 && anew);
        assert!(!seat_way(Some(at), up(f32::NAN), 9_000_000, true).1);
    }

    #[test]
    fn vehicle_uses_closer_clip_and_lower_eyes() {
        let cfg = Config::DEFAULT;
        assert!(cfg.near_clip_for(true) < cfg.near_clip_for(false));
        assert!(cfg.eye_offset_for(false).1 < cfg.eye_offset_for(true).1);
    }
}

#[cfg(test)]
mod aim_keeps_tests {
    use super::{aim_keeps, AIM_JUMP_US};

    #[test]
    fn cuts_after_a_shot_never_reach_the_view() {
        // Inside the first second, stick at rest: of any size.
        assert!(aim_keeps(0.01, true, true, 100_000, 0.0));
        assert!(aim_keeps(-2.5, true, true, 100_000, 0.0));
        // The two seen: after the window, and with the stick just let go.
        assert!(aim_keeps(1.96, false, true, 1_200_000, -2.36));
        assert!(aim_keeps(1.20, true, false, 400_000, 1.0));
    }

    #[test]
    fn the_players_own_turns_stay() {
        assert!(!aim_keeps(0.05, true, false, 100_000, 0.0));
        assert!(!aim_keeps(0.05, false, true, 2_000_000, 1.0));
        // Long after a shot with nothing kept: the game's own new heading (a scene, a teleport).
        assert!(!aim_keeps(2.0, false, true, AIM_JUMP_US, 0.0));
        assert!(!aim_keeps(f32::NAN, true, true, 0, 0.0));
    }
}

#[cfg(test)]
mod exit_tests {
    use super::*;

    #[test]
    fn the_unseen_way_out_is_not_begun_where_another_view_takes_over() {
        let but = |f: fn(&mut Config)| {
            let mut c = Config::DEFAULT;
            f(&mut c);
            c.exits_unseen()
        };
        assert!(Config::DEFAULT.exits_unseen());
        assert!(!but(|c| c.veh_exit_unseen = false));
        // On foot from behind, or getting out seen from behind: cut short at the first call out.
        assert!(!but(|c| c.third = true));
        assert!(!but(|c| (c.veh_entry_third, c.veh_exit_out) = (true, false)));
        // (`veh_exit_out`, as it comes: getting out is the own eyes' then.)
        assert!(but(|c| (c.veh_entry_third, c.veh_exit_out) = (true, true)));
        assert!(!but(|c| c.head_move = HeadMove::Coord));
        assert!(!but(|c| c.veh_fade = true));
    }
}

#[cfg(test)]
mod within_tests {
    use super::within;

    #[test]
    fn crossed_limits_never_panic() {
        assert_eq!(within(5.0, 0.0, 1.0), 1.0);
        // The limits that closed the game at an arrest.
        assert_eq!(within(0.5, 0.105_561_89, 0.104_461_886), 0.105_561_89);
        assert_eq!(within(0.5, f32::NAN, 1.0), 0.0);
        assert_eq!(within(0.5, 0.2, f32::NAN), 0.2);
    }

    #[test]
    fn a_leg_with_the_foot_on_the_knee_is_left_alone() {
        use viper::Vec3;
        let leg = crate::body::Leg {
            hip: Vec3::new(0.0, 0.0, 0.9),
            knee: Vec3::new(0.0, 0.1, 0.87),
            foot: Vec3::new(0.0, 0.1, 0.87),
        };
        assert!(crate::body::knee_for(leg, Vec3::new(0.0, 0.0, 0.8)).is_none());
    }
}
