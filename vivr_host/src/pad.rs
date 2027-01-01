//! The Touch controllers as the game's pad: hooks on the program's `XInputGetState` and
//! `XInputSetState` imports (Darner polls XInput through them: `darner-hle`, `gameinput.rs`).
//!
//! The headset thread writes the pad it made of the controllers ([`set`]); the hooks add it to
//! slot 0. With an Xbox pad plugged in both work at once (buttons of either, the deeper trigger,
//! the stick pushed further); without one, slot 0 reads as a pad that is plugged in while the
//! controllers are in use. The game's rumble on slot 0 is kept for the headset thread, which
//! passes it on to the controllers ([`rumble`]).
//!
//! The hook also holds the left trigger (the aim) while the mod asks for it in the shared game
//! block (`GAME_STRAFE`): aiming is the game's only way of walking back and sideways with the
//! body facing the view. That needs a pad in slot 0, the controllers' or a real one.
//!
//! And while the mod turns the view in steps (`GAME_SNAP`, snap turn) the right stick's sideways
//! push is the one the mod asks for (`turn_rx`), not the stick's own: the mod reads the stick in
//! the hands block and pushes it itself, the whole step at once.
//!
//! A pad sent over the network by the headset (`net_pad`, netpad.rs) is a real pad here in every
//! way: added to XInput's own, and alone when XInput has none.
//!
//! On foot (`GAME_ON_FOOT`, mod 0.9.87) with `move_dir = hand`, the controllers' left stick is
//! turned by the left hand's heading from the head's: the game takes the stick from the camera,
//! which the head turns, so pushing ahead walks where the left hand points.
//!
//! In Gamepad mode the mod gives an angle itself (`shm::WALK_TAG`), and the left stick of any pad is
//! turned by it: a run keeps its path while the head looks around.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::padmap::Pad;
use crate::wheel::Steer;
use crate::{guarded, log};

/// How long the left trigger is let go before a hold's RT (the game draws a gun otherwise).
const HOLD_AFTER: Duration = Duration::from_millis(250);

const ERROR_SUCCESS: u32 = 0;

/// The mod's wish to strafe counts while its hook calls go on: one that stopped (a menu, a
/// load, the mod cut off) must not leave the trigger held.
const STRAFE_STALE: Duration = Duration::from_millis(300);

/// `XINPUT_GAMEPAD`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Gamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

/// `XINPUT_STATE`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct State {
    packet: u32,
    pad: Gamepad,
}

/// `XINPUT_VIBRATION`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vibration {
    low: u16,
    high: u16,
}

type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;
type SetState = unsafe extern "system" fn(u32, *const Vibration) -> u32;

static ORIG_GET: AtomicUsize = AtomicUsize::new(0);
static ORIG_SET: AtomicUsize = AtomicUsize::new(0);

/// The game's rumble on slot 0: low-frequency (left) motor in the high half, high-frequency
/// (right) in the low half.
static RUMBLE: AtomicU32 = AtomicU32::new(0);

/// (0.5.18) The player holds the aim (the pad's left trigger, on foot, the mod's menu closed;
/// not the mod's own hold for walking sideways). For `aim_eye`.
static AIMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn aiming() -> bool {
    AIMING.load(Ordering::Relaxed)
}

struct Shared {
    /// B on foot is bullet time now (logged when it starts).
    focused: bool,
    /// The phone is out, and the direction the right stick gives it.
    phone: bool,
    phone_dpad: u16,
    /// B with the phone out; and one held on as the phone goes: the game sees no more of it.
    phone_b: crate::phoneb::PhoneB,
    b_eaten: bool,
    /// In a vehicle the controllers drive with the left stick (logged when it changes).
    driving: bool,
    /// (0.5.40) In an aircraft (logged when it changes); the grips closed as the game's menu
    /// opened; and whether the B held now was pressed with the player crouched by the game.
    flying: bool,
    menu_held: Option<u16>,
    /// (0.5.40) Bare hands: since when the left trigger and the right grip ask for a hold.
    hold_since: Option<Instant>,
    b_stands: Option<bool>,
    /// The controllers are in use (the headset session runs and they have been seen).
    active: bool,
    pad: Pad,
    /// What slot 0 last read as, and its packet number (bumped when it changes).
    last: Option<Pad>,
    packet: u32,
    /// For the log: whether the game has asked yet.
    polled: bool,
    /// The controllers' pad is the Steam Frame layout's (padmap.rs `map_frame`), and whether
    /// that was said in the log.
    frame: bool,
    frame_said: bool,
    /// The mod's count of hook calls as last seen, and when it last moved.
    game_calls: u32,
    game_at: Option<Instant>,
    /// A real pad alone had the trigger added once: its packet numbers are ours from then on.
    own_packets: bool,
    /// For the log: the trigger was held for the mod.
    strafed: bool,
    /// For the log: the right stick was given to the mod's snap turn.
    snapped: bool,
    /// The mod's settings menu: its heartbeat as last seen, when it last moved, and (for the
    /// log) whether the pad is being kept at rest for it.
    menu_beat: u32,
    menu_at: Option<Instant>,
    menu_rest: bool,
    /// The left hand's heading from the head's (radians, positive to the left), from the
    /// headset thread's newest frame where both poses were good, and when it came.
    hand_turn: Option<(f32, Instant)>,
    /// (0.5.41) The wheel in the hands (wheel.rs): the stick's push it stands for, and when.
    wheel: Option<(Steer, Instant)>,
    /// (0.5.63) The left grip is the wheel's (also in a menu, until it opens): not the gun's.
    left_steers: bool,
    /// For the log: the room step's push was given (mod 0.9.107).
    stepped: bool,
    /// For the log: the left stick was turned for the mod.
    walk_turned: bool,
    /// For the log: the stick walks where the left hand points, and when that was last logged.
    hand_walk: bool,
    hand_walk_logged: Option<Instant>,
    /// A real pad's right stick as the game last read it (x right, y forward, -1 to 1), and when.
    real_stick: Option<([f32; 2], Instant)>,
    /// For the log: a real pad is plugged in (`None`: the game has not asked yet).
    real_said: Option<bool>,
    /// A real pad in the mod's menu (padmap.rs `NAV_*`) as the game last read it, and when.
    real_nav: Option<(u32, Instant)>,
    /// A real pad's both sticks pressed (the mod's menu; padmap.rs), the clock it counts on, and
    /// (for the log) whether a hold is the menu's now.
    both: crate::padmap::BothSticks,
    /// (0.5.124) The buttons down as the mod's menu closed: hidden from the game until let go
    /// (padmap.rs `MenuGuard`), and whether that was said in the log.
    menu_guard: crate::padmap::MenuGuard,
    menu_kept_said: bool,
    /// (vivr `wheel_horn`) The hand that sounds the horn now, until when each controller buzzes
    /// for it, and whether the log has its line.
    horn: Option<usize>,
    horn_buzz: [Option<Instant>; 2],
    horn_said: bool,
    born: Option<Instant>,
    both_said: bool,
}

impl Shared {
    /// The mod's settings menu is open (its heartbeat moved less than 300 ms ago).
    fn menu_open(&mut self) -> bool {
        let beat = crate::shm::game_menu_beat();
        let now = Instant::now();
        if beat != self.menu_beat {
            self.menu_beat = beat;
            self.menu_at = Some(now);
        }
        self.menu_at
            .is_some_and(|t| now.duration_since(t) < STRAFE_STALE)
    }

    /// What the mod asks for now, while its hook calls go on: the aim that keeps the body facing
    /// the view, and the right stick's sideways push for its snap turn.
    /// And (mod 0.9.87) whether the player is on foot with VR on and the mod's menu closed.
    fn mod_now(&mut self) -> (bool, Option<i16>, bool) {
        self.mod_now_step().0
    }

    /// [`Shared::mod_now`], (mod 0.9.107) the room step's push for the left stick, and the angle the
    /// mod wants that stick turned by (on foot).
    #[allow(clippy::type_complexity)]
    fn mod_now_step(&mut self) -> ((bool, Option<i16>, bool), Option<[i16; 2]>, Option<f32>) {
        let Some(g) = crate::shm::game_state() else {
            return ((false, None, false), None, None);
        };
        let now = Instant::now();
        if g.calls != self.game_calls {
            self.game_calls = g.calls;
            self.game_at = Some(now);
        }
        if !self
            .game_at
            .is_some_and(|t| now.duration_since(t) < STRAFE_STALE)
        {
            return ((false, None, false), None, None);
        }
        (
            (
                g.flags & crate::shm::GAME_STRAFE != 0,
                (g.flags & crate::shm::GAME_SNAP != 0).then_some(g.turn_rx),
                g.flags & crate::shm::GAME_ON_FOOT != 0,
            ),
            (g.flags & crate::shm::GAME_ROOM_STEP != 0).then_some(g.step),
            g.walk_turn
                .filter(|_| g.flags & crate::shm::GAME_ON_FOOT != 0),
        )
    }

    /// The mod says (fresh) that VR is on and the player sits in a vehicle: its flag
    /// `GAME_IN_VEHICLE`, or (a mod without that flag) the camera turned with the headset while
    /// the player is not on foot. The menu is checked by the caller.
    fn seated(&self) -> bool {
        let fresh = self
            .game_at
            .is_some_and(|t| Instant::now().duration_since(t) < STRAFE_STALE);
        fresh
            && crate::shm::game_state().is_some_and(|g| {
                g.flags & crate::shm::GAME_IN_VEHICLE != 0
                    || (g.flags & crate::shm::GAME_SEAT_TOLD == 0
                        && g.flags & crate::shm::GAME_HEAD_DRIVEN != 0
                        && g.flags & crate::shm::GAME_ON_FOOT == 0)
            })
    }

    /// The mod says this now (fresh).
    fn told(&self, flag: u32) -> bool {
        self.game_at
            .is_some_and(|t| Instant::now().duration_since(t) < STRAFE_STALE)
            && crate::shm::game_state().is_some_and(|g| g.flags & flag != 0)
    }

    /// The turn for the controllers' left stick now: `move_dir = hand`, on foot (the mod's flag,
    /// fresh) and both poses good in a recent headset frame. Logs a change (once a second at
    /// most).
    fn walk_turn(&mut self, on_foot: bool, menu: bool) -> Option<f32> {
        let now = Instant::now();
        let turn = self
            .hand_turn
            .filter(|(_, at)| now.duration_since(*at) < STRAFE_STALE)
            .map(|(d, _)| d)
            .filter(|_| {
                self.active
                    && on_foot
                    && !menu
                    && crate::config::get().move_dir == crate::config::MoveDir::Hand
            });
        if turn.is_some() != self.hand_walk
            && !self
                .hand_walk_logged
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1))
        {
            self.hand_walk = turn.is_some();
            self.hand_walk_logged = Some(now);
            log!(
                "walk: the hand's direction is {} (d = {:.0} degrees)",
                if self.hand_walk { "on" } else { "off" },
                self.hand_turn.map_or(0.0, |(d, _)| d.to_degrees())
            );
        }
        turn
    }
}

/// The left hand's heading from the head's this headset frame (`None`: a pose is not good).
pub(crate) fn set_hand_turn(d: Option<f32>) {
    let mut s = shared();
    s.hand_turn = d.filter(|d| d.is_finite()).map(|d| (d, Instant::now()));
}

/// The controllers drive a vehicle now.
pub(crate) fn driving() -> bool {
    shared().driving
}

/// The mod says the player sits in a vehicle (VR on, its menu closed).
pub(crate) fn in_vehicle() -> bool {
    shared().told(crate::shm::GAME_IN_VEHICLE)
}

/// (0.5.48) The left hand is on foot, away from the holsters and the gun, with nothing to take: its
/// grip held on is the weapon wheel (`grip_wheel`).
pub(crate) fn left_free() -> bool {
    if !crate::config::get().grip_wheel || crate::shm::game_paused() {
        return false;
    }
    use crate::shm::{GAME_CHUTE, GAME_LEFT_BUSY, GAME_ON_FOOT, GAME_PHONE, GAME_USING};
    let s = shared();
    let busy =
        crate::holster::GAME_HOLSTER_L | GAME_LEFT_BUSY | GAME_PHONE | GAME_USING | GAME_CHUTE;
    s.told(GAME_ON_FOOT) && !s.told(busy)
}

/// The left hand is at the belt with a gun in the other: its grip may close on a magazine.
pub(crate) fn at_belt() -> bool {
    shared().told(crate::shm::GAME_AT_BELT)
}

/// The weapon wheel is open over the 3D view: the middle of the interface is part of it.
pub(crate) fn weapon_wheel() -> bool {
    shared().told(crate::shm::GAME_WHEEL)
}

/// (0.5.63) The left hand is at the steering wheel of the car the player drives.
pub(crate) fn at_wheel() -> bool {
    shared().told(crate::shm::GAME_AT_WHEEL)
}

/// The wheel held in the hands (`None`: let go of), and whether the closed left grip is its own.
pub(crate) fn set_wheel(x: Option<Steer>, left: bool) {
    let mut s = shared();
    s.left_steers = left;
    let held = x.map_or([false; 2], |x| x.hands);
    if held != s.wheel.map_or([false; 2], |(x, _)| x.hands) {
        log!(
            "pad: the wheel is held by {}",
            match held {
                [false, false] => "no hand",
                [true, false] => "the left hand",
                [false, true] => "the right hand",
                [true, true] => "both hands",
            }
        );
    }
    s.wheel = x.map(|x| (x, Instant::now()));
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    active: false,
    pad: Pad {
        buttons: 0,
        lt: 0,
        rt: 0,
        lx: 0,
        ly: 0,
        rx: 0,
        ry: 0,
        focus: false,
        chord: 0,
        bumpers: 0,
    },
    last: None,
    packet: 0,
    polled: false,
    frame: false,
    frame_said: false,
    game_calls: 0,
    game_at: None,
    own_packets: false,
    strafed: false,
    snapped: false,
    menu_beat: 0,
    menu_at: None,
    menu_rest: false,
    hand_turn: None,
    wheel: None,
    left_steers: false,
    stepped: false,
    walk_turned: false,
    hand_walk: false,
    hand_walk_logged: None,
    real_stick: None,
    real_said: None,
    real_nav: None,
    both: crate::padmap::BothSticks::NEW,
    menu_guard: crate::padmap::MenuGuard::NEW,
    menu_kept_said: false,
    horn: None,
    horn_buzz: [None; 2],
    horn_said: false,
    born: None,
    both_said: false,
    focused: false,
    phone: false,
    phone_dpad: 0,
    phone_b: crate::phoneb::PhoneB::NEW,
    b_eaten: false,
    driving: false,
    flying: false,
    menu_held: None,
    hold_since: None,
    b_stands: None,
});

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The buzz in the hand that starts the horn: strength (0 to 1) and length.
const HORN_BUZZ: f32 = 0.35;
const HORN_BUZZ_FOR: Duration = Duration::from_millis(45);

/// In the headset's loop (xr_input.rs `vibrate`): the controllers' rumble (left, right) with the
/// horn's buzz added.
pub(crate) fn with_horn_buzz(strength: [f32; 2]) -> [f32; 2] {
    let until = shared().horn_buzz;
    if until == [None; 2] {
        return strength;
    }
    let now = Instant::now();
    [0, 1].map(|k| {
        if until[k].is_some_and(|t| now < t) {
            strength[k].max(HORN_BUZZ)
        } else {
            strength[k]
        }
    })
}

/// The pad of the controllers now; `None`: they are not in use (slot 0 is the real pad's alone).
pub(crate) fn set(pad: Option<Pad>, frame: bool) {
    let mut s = shared();
    s.active = pad.is_some();
    s.pad = pad.unwrap_or_default();
    s.frame = frame && s.active;
}

/// A real pad's right stick now (x right, y forward, -1 to 1); `None`: none is plugged in, or the
/// game has not read it for a moment. For what the mod is told in Gamepad mode (xr.rs).
pub(crate) fn real_right_stick() -> Option<[f32; 2]> {
    shared()
        .real_stick
        .filter(|(_, at)| at.elapsed() < STRAFE_STALE)
        .map(|(s, _)| s)
}

/// What a real pad does in the mod's menu now (padmap.rs `NAV_*`: left stick or direction pad, A,
/// B, both sticks pressed); 0: none is plugged in, or the game has not read it for a moment.
pub(crate) fn menu_nav() -> u32 {
    shared()
        .real_nav
        .filter(|(_, at)| at.elapsed() < STRAFE_STALE)
        .map_or(0, |(n, _)| n)
}

/// The game's rumble on slot 0 now, 0 to 1: (left motor, right motor).
pub(crate) fn rumble() -> (f32, f32) {
    let r = RUMBLE.load(Ordering::Relaxed);
    ((r >> 16) as f32 / 65535.0, (r & 0xFFFF) as f32 / 65535.0)
}

/// Whether the game reads the pad through the hooks (both imports were found).
pub(crate) fn hooked() -> bool {
    ORIG_GET.load(Ordering::Relaxed) != 0
}

pub(crate) fn install() {
    // SAFETY: the program's own import table, as in `hooks::install`.
    unsafe {
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let Some(get) = crate::hooks::patch_import(
                dll,
                "XInputGetState",
                hook_get_state as *const () as usize,
            ) else {
                continue;
            };
            ORIG_GET.store(get, Ordering::SeqCst);
            match crate::hooks::patch_import(dll, "XInputSetState", hook_set_state as *const () as usize) {
                Some(set) => ORIG_SET.store(set, Ordering::SeqCst),
                None => log!("pad: the program does not import {dll}!XInputSetState: no rumble in the controllers"),
            }
            log!("hook: the program's import {dll}!XInputGetState (the Quest controllers become pad 1)");
            return;
        }
        log!("pad: the program imports no XInputGetState: the Quest controllers cannot act as the pad");
    }
}

fn to_pad(g: &Gamepad) -> Pad {
    Pad {
        buttons: g.buttons,
        lt: g.left_trigger,
        rt: g.right_trigger,
        lx: g.lx,
        ly: g.ly,
        rx: g.rx,
        ry: g.ry,
        focus: false,
        chord: 0,
        bumpers: 0,
    }
}

fn to_gamepad(p: &Pad) -> Gamepad {
    Gamepad {
        buttons: p.buttons,
        left_trigger: p.lt,
        right_trigger: p.rt,
        lx: p.lx,
        ly: p.ly,
        rx: p.rx,
        ry: p.ry,
    }
}

unsafe extern "system" fn hook_get_state(slot: u32, state: *mut State) -> u32 {
    let orig = ORIG_GET.load(Ordering::SeqCst);
    if orig == 0 {
        return 1167; // ERROR_DEVICE_NOT_CONNECTED: cannot happen (stored before the patch)
    }
    let orig: GetState = std::mem::transmute(orig);
    let r = orig(slot, state);
    if slot != 0 || state.is_null() || crate::DISABLED.load(Ordering::Relaxed) {
        return r;
    }
    let mut out = r;
    guarded("the pad hook", || {
        let mut s = shared();
        let ((strafe, turn_rx, on_foot), step, walk) = s.mod_now_step();
        // (0.5.42) In the game's menu the sticks and the triggers are the menu's: nothing the mod
        // asks for, no turn to the hand, no phone.
        let paused = crate::shm::game_paused();
        let (strafe, turn_rx, step, walk) = if paused {
            (false, None, None, None)
        } else {
            (strafe, turn_rx, step, walk)
        };
        // The real pad: XInput's, the one the headset sends over the network, or both together.
        let net = crate::netpad::latest();
        let plugged = (r == ERROR_SUCCESS).then(|| to_pad(&(*state).pad));
        let seen = match (plugged, net) {
            (Some(p), Some(n)) => Some(p.merged(n)),
            (p, n) => p.or(n),
        };
        let real_pad = seen.is_some();
        let seen = seen.unwrap_or_default();
        let cfg = crate::config::get();
        // Gamepad mode: the pad is a pad, the controllers' or a real one (config.rs `played`).
        let gamepad = cfg.gamepad();
        s.real_stick = real_pad.then(|| {
            (
                crate::padmap::pad_stick(seen.rx, seen.ry, cfg.dead_zone),
                Instant::now(),
            )
        });
        // A real pad moves the mod's menu as the controllers do: told to the mod as it is read
        // here (xr.rs), before anything is taken from the game.
        s.real_nav = real_pad.then(|| (crate::padmap::menu_nav(seen), Instant::now()));
        // Both sticks pressed on it open and close that menu: kept from the game (its bullet time)
        // while held, and a short press is given when it ends (padmap.rs `BothSticks`). Only while
        // the mod is there (its hook calls go on, or its menu is open).
        let menu_early = s.menu_open();
        let mod_there = menu_early
            || s.game_at
                .is_some_and(|t| Instant::now().duration_since(t) < STRAFE_STALE);
        let real_buttons = seen.buttons;
        let now_ms = s
            .born
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_millis() as u64;
        let seen_buttons = s.both.step(real_buttons, real_pad && mod_there, now_ms);
        let both_held = s.both.held_on(now_ms);
        if both_held != s.both_said {
            s.both_said = both_held;
            if both_held {
                log!("pad: both sticks held on the real pad: the mod's menu opens or closes, the game does not see them");
            }
        }
        // (The network's pad says so itself, from its own thread.)
        if s.real_said != Some(plugged.is_some()) {
            s.real_said = Some(plugged.is_some());
            log!(
                "pad: a real pad in slot 1: {}",
                if plugged.is_some() {
                    "yes (it plays together with the controllers: the buttons of either, the deeper trigger, the stick pushed further)"
                } else {
                    "none"
                }
            );
        }
        if !s.active {
            // No controllers: a real pad stays as it is, but for the aim the mod asks for and the
            // turn of its left stick (Gamepad mode). The
            // room step's push (a test with the simulated head and no pad) is given as a pad.
            // (Nor while the mod's menu is open, when the game gets the pad at rest, or both
            // sticks pressed are kept from the game.)
            let ours = net.is_some()
                || strafe
                || s.own_packets
                || step.is_some()
                || walk.is_some()
                || menu_early
                || s.menu_guard.busy(now_ms)
                || seen_buttons != real_buttons;
            if !((real_pad || step.is_some()) && ours) {
                AIMING.store(on_foot && real_pad && seen.lt > 128, Ordering::Relaxed);
                s.last = None;
                return;
            }
            s.own_packets = true;
        }
        if strafe && !s.strafed {
            s.strafed = true;
            log!("pad: the left trigger is held while the mod asks for it (walking back or sideways facing the view)");
        }
        if s.active && !s.polled {
            s.polled = true;
            log!(
                "pad: the game reads the Quest controllers as pad 1 (a real pad in slot 1: {})",
                if r == ERROR_SUCCESS {
                    "yes, both work"
                } else {
                    "none"
                }
            );
        }
        let real = if real_pad {
            Pad {
                buttons: seen_buttons,
                ..seen
            }
        } else {
            Pad::default()
        };
        // On foot with `move_dir = hand`: the controllers' left stick (only theirs; a real pad
        // is left alone) walks where the left hand points, not where the head looks.
        let mut quest = s.pad;
        let menu_now = s.menu_open();
        // The Steam Frame layout (padmap.rs `map_frame`): the controllers are a pad button for
        // button, so nothing below that makes a grip, a stick or B something else is done. The
        // grips are the hands': what they hold (the steering wheel) is added further down.
        let frame = s.active && s.frame;
        if frame != s.frame_said {
            s.frame_said = frame;
            s.driving = false;
            s.flying = false;
            s.focused = false;
            if frame {
                log!("pad: the Steam Frame layout: sticks, triggers, bumpers, A B X Y, direction pad, View and Menu go to the game as they are; the grips are the hands' (holsters, things to take, the steering wheel)");
            } else {
                log!("pad: the Touch layout again");
            }
        }
        // Nor on a ladder, using something or under the parachute, whose stick is not the view's.
        let own_stick = paused || crate::fist::using() || s.told(crate::shm::GAME_CHUTE);
        if let Some(d) = s.walk_turn(on_foot && !own_stick, menu_now) {
            (quest.lx, quest.ly) = crate::padmap::turn_stick(quest.lx, quest.ly, d);
        }
        // (0.5.44) A gun with no round in its chamber.
        // (0.5.111) Not a knife or a bat: where its swings do not count (climbing, using something, the
        // parachute) the trigger stays the game's; where they do, fist.rs keeps it below.
        if on_foot && !paused && s.told(crate::shm::GAME_NO_FIRE) && !crate::fist::blade() {
            quest.rt = 0;
        }
        // (0.5.32) With the phone out the right stick is the direction pad, all the phone listens to.
        // (Not on the Steam Frame, which has a direction pad.)
        let phone = s.active
            && !frame
            && !menu_now
            && !paused
            && crate::config::get().phone_stick
            && crate::fist::phone_out();
        if phone != s.phone {
            s.phone = phone;
            s.phone_dpad = 0;
            log!(
                "pad: {}",
                if phone {
                    "the phone is out: the right stick = direction pad, B = back"
                } else {
                    "the phone is put away"
                }
            );
        }
        if phone {
            s.phone_dpad = crate::padmap::stick_dpad(quest.rx, quest.ry, s.phone_dpad);
            quest.buttons |= s.phone_dpad;
            (quest.rx, quest.ry) = (0, 0);
        }
        // (0.5.36) B while the phone goes away would crouch the player (phoneb.rs).
        let b = quest.buttons & crate::padmap::B != 0;
        let calling = phone && on_foot;
        s.b_eaten = b && s.active && !frame && !menu_now && (s.b_eaten || calling);
        if calling {
            if s.phone_b
                .step(b, !crate::fist::no_b(), std::time::Instant::now())
            {
                quest.buttons |= crate::padmap::B;
            } else {
                quest.buttons &= !crate::padmap::B;
            }
        } else if s.b_eaten {
            quest.buttons &= !crate::padmap::B;
            quest.focus = false;
        }
        let mut merged = if s.active { real.merged(quest) } else { real };
        // A grip pressed with the hand in one of the mod's holsters is not LB/RB for the game
        // (holster.rs); a real pad's own LB/RB are left alone.
        if frame {
            // The Steam Frame layout. Seated in a vehicle the steering wheel held by a grip
            // (`wheel_hand`, wheel.rs) is the left stick's push to a side; the stick, the triggers
            // and the buttons drive as on a pad.
            let flying = !on_foot && !paused && s.told(crate::shm::GAME_FLYING);
            s.flying = flying;
            let chute = on_foot && !menu_now && !paused && s.told(crate::shm::GAME_CHUTE);
            let driving = !on_foot && !menu_now && !paused && !flying && s.seated();
            if driving {
                if let Some((x, _)) = s.wheel.filter(|(_, at)| at.elapsed() < STRAFE_STALE) {
                    merged.lx = crate::padmap::steer(merged.lx, x.push);
                }
                // On a bike the mod sends the body's lean, for a stick that is not pushed further.
                if let Some([_, lean]) = step {
                    if i32::from(lean).abs() > i32::from(merged.ly).abs() {
                        merged.ly = lean;
                    }
                }
            }
            // Fists (the mod's `GAME_FISTS`, fist.rs), for who has them on: the triggers close the
            // hands and a punch is X for the game.
            if !driving && !menu_now && !paused && !chute && crate::fist::wanted() {
                let (lt, rt) = crate::fist::game_triggers(s.pad.lt, s.pad.rt);
                merged.lt = real.lt.max(lt);
                merged.rt = real.rt.max(rt);
                if crate::fist::punching() {
                    merged.buttons |= crate::padmap::X;
                }
            }
            if driving != s.driving {
                s.driving = driving;
                log!(
                    "pad: {}",
                    if driving {
                        "in a vehicle: the pad drives as it is (triggers, left stick); a grip closed on the wheel steers it by hand"
                    } else {
                        "out of the vehicle"
                    }
                );
            }
        } else if s.active {
            // (Gamepad mode: no holsters, the grips are the game's from the first moment.)
            let mut keep = if gamepad {
                0
            } else {
                crate::holster::keep_from_game(s.pad.buttons)
            };
            // `right_grip = false`: the right grip is RB (take cover) for no one but the mod.
            // (0.5.33) But RB dives in the water and eats what is in the hand, and (0.5.34) while
            // the player uses something the buttons are the game's own.
            let using = crate::fist::using();
            if !crate::config::get().right_grip && !using && !crate::fist::wants_rb() {
                keep |= crate::padmap::RIGHT_SHOULDER;
            }
            // `left_grip = false`: the left grip is LB (weapon) for no one but the mod.
            if !crate::config::get().left_grip {
                keep |= crate::padmap::LEFT_SHOULDER;
            }
            // (0.5.40) In an aircraft the left stick flies and the triggers give power, as on a pad,
            // and the right grip is RB, which shoots.
            let flying = !on_foot && !paused && s.told(crate::shm::GAME_FLYING);
            if flying != s.flying {
                s.flying = flying;
                log!(
                    "pad: {}",
                    if flying {
                        "in an aircraft: left stick = fly, triggers = power, right grip = RB (shoot), X and B = turn"
                    } else {
                        "out of the aircraft"
                    }
                );
            }
            // With the parachute open too the right grip shoots; the triggers are its two brakes.
            let chute = on_foot && !menu_now && !paused && s.told(crate::shm::GAME_CHUTE);
            // In the weapon wheel it is RB, which changes to the items.
            let wheel = (quest.chord | quest.bumpers) & crate::padmap::LEFT_SHOULDER != 0;
            if flying || chute || wheel {
                keep &= !crate::padmap::RIGHT_SHOULDER;
            }
            // In the game's menu the grips change its tabs.
            let grips = s.pad.buttons;
            let held = crate::padmap::menu_grips(&mut s.menu_held, paused, grips);
            if paused {
                keep = held;
                merged.buttons |=
                    s.pad.buttons & (crate::padmap::LEFT_SHOULDER | crate::padmap::RIGHT_SHOULDER);
            }
            // With the right stick pressed a grip is the game's wherever the hand is.
            keep &= !quest.chord;
            merged.buttons &= !(keep & !real.buttons);
            // `b_bullet_time` (default): on foot (the mod's flag, fresh) the controllers' B
            // alone is the game's Focus / Special, L3+R3 (bullet time), not B (crouch: in VR
            // the body crouches). In a car, in the mod's menu or with a real pad's B, B stays B.
            // (0.5.40) No button crouches: without `b_bullet_time` B does nothing there. Only when
            // the game itself has the player crouched is it B, which stands up.
            if quest.focus {
                let ducked = s.told(crate::shm::GAME_DUCKED);
                s.b_stands.get_or_insert(ducked);
            } else {
                s.b_stands = None;
            }
            // (Gamepad mode: B is B, the game's crouch.)
            let no_b = quest.focus
                && !gamepad
                && on_foot
                && !menu_now
                && !phone
                && !using
                && !paused
                && s.b_stands != Some(true);
            let focus = no_b && crate::config::get().b_bullet_time;
            if no_b && real.buttons & crate::padmap::B == 0 {
                merged.buttons &= !crate::padmap::B;
                if focus {
                    merged.buttons |= crate::padmap::LEFT_THUMB | crate::padmap::RIGHT_THUMB;
                }
            }
            if focus != s.focused {
                s.focused = focus;
                if focus {
                    log!("pad: B on foot = L3+R3 for the game (bullet time)");
                }
            }
            // `stick_drive` (default): in a vehicle the controllers' left stick drives (ahead
            // gas, back brake), the left grip takes the gun, the left trigger shoots, the right one
            // is the handbrake.
            let driving = !on_foot
                && !menu_now
                && !paused
                && !flying
                && crate::config::get().stick_drive
                && s.seated();
            if driving {
                let wheel = s.wheel.filter(|(_, at)| at.elapsed() < STRAFE_STALE);
                let hands = if s.left_steers {
                    crate::padmap::no_gun(quest)
                } else {
                    quest
                };
                merged = crate::padmap::drive(merged, hands, real, wheel.map(|(x, _)| x.push));
                // (0.5.40) LB and RB asked for with the right stick pressed.
                merged.buttons |= quest.chord;
                // On a bike the mod sends the body's lean: the stick's ahead and back are free.
                if let Some([_, lean]) = step {
                    if i32::from(lean).abs() > i32::from(merged.ly).abs() {
                        merged.ly = lean;
                    }
                }
            }
            // (0.5.23) Fists (the mod's `GAME_FISTS`, fist.rs): the controllers' triggers are the
            // fists; a real pad's stay its own. (0.5.24) A punch is X for the game.
            if !driving && !menu_now && !paused && !chute && crate::fist::wanted() {
                let (lt, rt) = crate::fist::game_triggers(s.pad.lt, s.pad.rt);
                merged.lt = real.lt.max(lt);
                merged.rt = real.rt.max(rt);
                if crate::fist::punching() {
                    merged.buttons |= crate::padmap::X;
                }
                // (0.5.40) Bare hands: the left trigger (the one in front) and the right grip take
                // hold of someone, the game's RT there.
                // RT comes a moment after LT is let go: with LT down first the game draws a gun.
                // (Not with a knife or a bat in the hand, 0.5.111.)
                if s.pad.lt > 128
                    && !crate::fist::blade()
                    && s.pad.rt < 64
                    && s.pad.buttons & crate::padmap::RIGHT_SHOULDER != 0
                {
                    let since = *s.hold_since.get_or_insert_with(Instant::now);
                    merged.lt = real.lt;
                    if since.elapsed() >= HOLD_AFTER {
                        merged.rt = u8::MAX;
                    }
                } else {
                    s.hold_since = None;
                }
            }
            if driving != s.driving {
                s.driving = driving;
                log!(
                    "pad: {}",
                    if driving {
                        "in a vehicle: the left stick drives (ahead gas, back brake), left grip = the gun (the mod) or, at the wheel, the wheel, left trigger = RB (shoot), right trigger = A (handbrake)"
                    } else {
                        "out of the vehicle: the triggers and grips are as on foot again"
                    }
                );
            }
        }
        // A real bumper (Steam Frame, `frame_controller`) is the game's LB or RB wherever the hand
        // is and whatever the grips are kept for: added after all that was decided about them.
        if s.active {
            merged.buttons |= quest.bumpers;
        }
        // The mod's settings menu is open: the controllers move in the menu, not the player.
        let menu = menu_now;
        if menu != s.menu_rest {
            s.menu_rest = menu;
            log!(
                "pad: {}",
                if menu {
                    "the mod's menu is open: the game gets the pad at rest"
                } else {
                    "the mod's menu closed: the pad goes to the game again"
                }
            );
        }
        // (0.5.124) The button that closed it (B, or the sticks' clicks), still down or pressed
        // once more right after, is not the game's until it is let go: B crouched the player.
        merged.buttons = s.menu_guard.step(merged.buttons, menu, now_ms);
        let kept = s.menu_guard.kept();
        if (kept != 0 && !menu) != s.menu_kept_said {
            s.menu_kept_said = kept != 0 && !menu;
            if s.menu_kept_said {
                log!(
                    "pad: down as the mod's menu closed, or pressed right after: kept from the game until let go (buttons 0x{kept:04x}: A 0x1000, B 0x2000, stick clicks 0x0040 0x0080)"
                );
            }
        }
        if menu {
            merged = Pad::default();
        }
        // (vivr `wheel_horn`, VRG1 version 3) A hand pushed onto the middle of the steering
        // wheel: the game's horn, its left stick's click, for as long as the mod asks for it.
        // Only with the controllers in Motion mode, the mod's calls still coming and the player
        // in a vehicle that is no aircraft (its flags, fresh); not in the mod's menu (nor right
        // after it), not in the game's; not from a hand that holds the wheel; and never beside
        // the right stick's click (padmap.rs `horn`). It is added here, after the menu's steps:
        // what opens the mod's menu is read from the controllers and the real pad, not from this.
        let asked = crate::shm::game_horn().filter(|&k| {
            s.active
                && !gamepad
                && !menu
                && !paused
                && !s.menu_guard.busy(now_ms)
                && s.told(crate::shm::GAME_IN_VEHICLE)
                && !s.told(crate::shm::GAME_FLYING)
                && !s
                    .wheel
                    .is_some_and(|(x, at)| at.elapsed() < STRAFE_STALE && x.hands[k])
        });
        let (buttons, sounds) = crate::padmap::horn(merged.buttons, asked.is_some());
        merged.buttons = buttons;
        let horn = asked.filter(|_| sounds);
        if horn != s.horn {
            s.horn = horn;
            if let Some(k) = horn {
                s.horn_buzz[k] = Some(Instant::now() + HORN_BUZZ_FOR);
                if !s.horn_said {
                    s.horn_said = true;
                    log!(
                        "pad: the horn: the {} hand pushed the middle of the steering wheel (the mod's wheel_horn): the left stick's click for the game while it stays",
                        if k == 0 { "left" } else { "right" }
                    );
                }
            }
        }
        // Gamepad mode: the run's own heading (the mod's padwalk.rs), for any pad's left stick. (On
        // foot, fresh and not paused already: `mod_now_step`, above. `s.driving` is not asked: it is
        // only kept up to date with the controllers in use.)
        if let Some(d) = walk.filter(|_| !menu) {
            if !s.walk_turned {
                s.walk_turned = true;
                log!("pad: the left stick is turned for the mod (Gamepad mode: a run keeps its path while the head looks around)");
            }
            (merged.lx, merged.ly) = crate::padmap::turn_stick(merged.lx, merged.ly, d);
        }
        // Real steps in the room (mod 0.9.107): the mod's push on the left stick while the
        // player's own left stick (controllers' and a real pad's) is at rest.
        const REST: i32 = 32767 * 15 / 100;
        let at_rest = |x: i16, y: i16| i32::from(x).abs() < REST && i32::from(y).abs() < REST;
        if let Some([sx, sy]) =
            step.filter(|_| !menu && !s.driving && at_rest(merged.lx, merged.ly))
        {
            if !s.stepped {
                s.stepped = true;
                log!("pad: the mod walks the player for the real steps in the room (left stick pushed by the mod while the player's is at rest)");
            }
            merged.lx = sx;
            merged.ly = sy;
        }
        AIMING.store(on_foot && !menu && merged.lt > 128, Ordering::Relaxed);
        if strafe && !menu {
            merged.lt = u8::MAX;
        }
        // The snap turn only takes the controllers' stick: a real pad alone stays as it is.
        if let Some(rx) = turn_rx.filter(|_| s.active && !menu && !phone) {
            if !s.snapped {
                s.snapped = true;
                log!("pad: the right stick turns the view in steps (the mod's snap turn): the game sees the mod's push sideways");
            }
            merged.rx = rx;
        }
        if s.last != Some(merged) {
            s.last = Some(merged);
            s.packet = s.packet.wrapping_add(1);
        }
        *state = State {
            packet: s.packet,
            pad: to_gamepad(&merged),
        };
        out = ERROR_SUCCESS;
    });
    out
}

unsafe extern "system" fn hook_set_state(slot: u32, vibration: *const Vibration) -> u32 {
    let orig = ORIG_SET.load(Ordering::SeqCst);
    if slot == 0 && !vibration.is_null() {
        let v = *vibration;
        RUMBLE.store(
            u32::from(v.low) << 16 | u32::from(v.high),
            Ordering::Relaxed,
        );
    }
    let r = if orig == 0 {
        1167
    } else {
        let orig: SetState = std::mem::transmute(orig);
        orig(slot, vibration)
    };
    // Without a real pad the rumble still went somewhere: the controllers, or the headset's pad
    // (netpad.rs sends it there).
    if slot == 0 && r != ERROR_SUCCESS && (crate::netpad::latest().is_some() || shared().active) {
        return ERROR_SUCCESS;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netpad::put_for_test;
    use crate::padmap::{A, B, LEFT_THUMB, NAV_BOTH, NAV_SELECT, NAV_UP, RIGHT_THUMB, X};

    /// The hook's state is the whole program's: one test at a time.
    static ONE: Mutex<()> = Mutex::new(());
    const NONE: u32 = 1167;
    static XINPUT: Mutex<Option<Gamepad>> = Mutex::new(None);

    unsafe extern "system" fn fake_get(_: u32, state: *mut State) -> u32 {
        match *XINPUT.lock().unwrap() {
            Some(pad) => {
                *state = State { packet: 1, pad };
                ERROR_SUCCESS
            }
            None => NONE,
        }
    }

    fn read() -> (u32, Pad) {
        let mut s = State::default();
        // SAFETY: a state of our own; the hook calls `fake_get`.
        let r = unsafe { hook_get_state(0, &mut s) };
        (r, to_pad(&s.pad))
    }

    #[test]
    fn the_mod_turns_the_left_stick_of_any_pad() {
        use crate::shm::{
            put_game_for_test as put, GAME_IN_VEHICLE, GAME_ON_FOOT, GAME_ROOM_STEP, WALK_TAG,
        };
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let mut calls = 1000;
        // One call of the mod (the count moves), then what the game reads.
        let mut mod_says = |flags: u32, turn: f32, tag: u32| {
            calls += 1;
            put(12, flags);
            put(44, turn.to_bits());
            put(48, tag);
            put(20, calls);
        };
        let quarter = std::f32::consts::FRAC_PI_2;
        let ahead = Pad {
            ly: 20000,
            ..Pad::default()
        };
        let left = (-20000, 0);
        let stick = || {
            let (r, p) = read();
            assert_eq!(r, ERROR_SUCCESS);
            (p.lx, p.ly)
        };

        // The network's pad, an XInput pad alone, and the controllers: a quarter turn to the left.
        put_for_test(Some(ahead), 0);
        mod_says(GAME_ON_FOOT, quarter, WALK_TAG);
        assert_eq!(stick(), left);
        put_for_test(None, 0);
        *XINPUT.lock().unwrap() = Some(to_gamepad(&ahead));
        assert_eq!(stick(), left);
        *XINPUT.lock().unwrap() = None;
        set(Some(ahead), true);
        assert_eq!(stick(), left);
        set(None, false);
        put_for_test(Some(ahead), 0);
        assert_eq!(stick(), left);

        let same = (ahead.lx, ahead.ly);
        // Not a number, no tag (a mod before this), in a vehicle, not on foot.
        for (flags, turn, tag) in [
            (GAME_ON_FOOT, f32::NAN, WALK_TAG),
            (GAME_ON_FOOT, f32::INFINITY, WALK_TAG),
            (GAME_ON_FOOT, quarter, 0),
            (GAME_IN_VEHICLE, quarter, WALK_TAG),
            (0, quarter, WALK_TAG),
        ] {
            mod_says(flags, turn, tag);
            assert_eq!(stick(), same, "{flags} {turn} {tag}");
        }
        // The two fields as a room step's push (the player's stick is not at rest).
        mod_says(GAME_ON_FOOT | GAME_ROOM_STEP, quarter, WALK_TAG);
        assert_eq!(stick(), same);
        // The last shot's count and the eye's stamp are not this.
        mod_says(GAME_ON_FOOT | 1 << 16 | 3 << 19, 0.0, 0);
        put(52, quarter.to_bits());
        assert_eq!(stick(), same);
        put(52, 0);

        // The game's own menu or map.
        put(56, 1);
        mod_says(GAME_ON_FOOT, quarter, WALK_TAG);
        assert_eq!(stick(), same);
        put(56, 0);
        assert_eq!(stick(), left);
        // The mod's menu: at rest.
        put(60, 7);
        assert_eq!(stick(), (0, 0));
        shared().menu_at = None;
        assert_eq!(stick(), left);
        // The mod has gone quiet: as the player holds it.
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        put_for_test(Some(ahead), 0);
        assert_eq!(stick(), same);

        put_for_test(None, 0);
        put(60, 0);
        read();
        (shared().menu_at, shared().own_packets) = (None, false);
        // (The guard after the menu would hide the next test's buttons for a moment.)
        shared().menu_guard = crate::padmap::MenuGuard::NEW;
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    #[test]
    fn the_horn_sounds_only_while_the_mod_asks_and_it_may() {
        use crate::shm::{put_game_for_test as put, GAME_FLYING, GAME_IN_VEHICLE, GAME_ON_FOOT};
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let mut calls = 5000;
        // One call of the mod (the count moves): its flags, and the word at offset 56.
        let mut mod_says = |flags: u32, word: u32| {
            calls += 1;
            put(12, flags);
            put(56, word);
            put(20, calls);
        };
        let buttons = || {
            let (r, p) = read();
            assert_eq!(r, ERROR_SUCCESS);
            p.buttons
        };
        const RIGHT_HAND: u32 = 0x200;
        const LEFT_HAND: u32 = 0x100;
        // The controllers, nothing pressed, driving.
        set(Some(Pad::default()), false);
        mod_says(GAME_IN_VEHICLE, 0);
        assert_eq!(buttons(), 0);
        // The right hand pushes the wheel's middle: the left stick's click, and a buzz there.
        mod_says(GAME_IN_VEHICLE, RIGHT_HAND);
        assert_eq!(buttons(), LEFT_THUMB);
        assert_eq!(with_horn_buzz([0.0; 2]), [0.0, HORN_BUZZ]);
        // For as long as it is asked, and let go at once when it is not.
        mod_says(GAME_IN_VEHICLE, RIGHT_HAND);
        assert_eq!(buttons(), LEFT_THUMB);
        mod_says(GAME_IN_VEHICLE, 0);
        assert_eq!(buttons(), 0);
        mod_says(GAME_IN_VEHICLE, LEFT_HAND);
        assert_eq!(buttons(), LEFT_THUMB);
        assert!(with_horn_buzz([0.0; 2])[0] == HORN_BUZZ);
        // The right stick is pressed: never both clicks for the game (its bullet time).
        set(
            Some(Pad {
                buttons: RIGHT_THUMB,
                ..Pad::default()
            }),
            false,
        );
        assert_eq!(buttons() & (LEFT_THUMB | RIGHT_THUMB), RIGHT_THUMB);
        set(Some(Pad::default()), false);
        assert_eq!(buttons(), LEFT_THUMB);
        // The game's own menu or map: the pause is its bit alone, and there is no horn in it.
        mod_says(GAME_IN_VEHICLE, LEFT_HAND | 1);
        assert!(crate::shm::game_paused());
        assert_eq!(buttons(), 0);
        // The horn's bits are never the pause; a mod before the horn pauses with 1 as ever.
        mod_says(GAME_IN_VEHICLE, LEFT_HAND);
        assert!(!crate::shm::game_paused());
        mod_says(GAME_IN_VEHICLE, 1);
        assert!(crate::shm::game_paused());
        mod_says(GAME_IN_VEHICLE, 0);
        assert!(!crate::shm::game_paused());
        // On foot, in an aircraft: no horn.
        for flags in [GAME_ON_FOOT, 0, GAME_IN_VEHICLE | GAME_FLYING] {
            mod_says(flags, RIGHT_HAND);
            assert_eq!(buttons() & LEFT_THUMB, 0, "{flags}");
        }
        // The hand holds the wheel (wheel.rs): not that hand; the other one may.
        let steer = |hands| Steer { push: 0, hands };
        shared().wheel = Some((steer([false, true]), Instant::now()));
        mod_says(GAME_IN_VEHICLE, RIGHT_HAND);
        assert_eq!(buttons() & LEFT_THUMB, 0);
        mod_says(GAME_IN_VEHICLE, LEFT_HAND);
        assert_eq!(buttons() & LEFT_THUMB, LEFT_THUMB);
        shared().wheel = None;
        // The mod's menu opens: the pad is at rest at once, and the horn with it.
        mod_says(GAME_IN_VEHICLE, RIGHT_HAND);
        assert_eq!(buttons(), LEFT_THUMB);
        put(60, 9);
        assert_eq!(buttons(), 0);
        shared().menu_at = None;
        // (Right after the menu the guard still holds: no horn for that moment either.)
        assert_eq!(buttons(), 0);
        shared().menu_guard = crate::padmap::MenuGuard::NEW;
        assert_eq!(buttons(), LEFT_THUMB);
        // The mod's calls stop (VR off, the mod gone) with the horn still in the block: let go.
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        assert_eq!(buttons(), 0);
        // No controllers (a real pad alone), or Gamepad mode's pad: the horn is not theirs.
        mod_says(GAME_IN_VEHICLE, RIGHT_HAND);
        assert_eq!(buttons(), LEFT_THUMB);
        set(None, false);
        *XINPUT.lock().unwrap() = Some(Gamepad::default());
        mod_says(GAME_IN_VEHICLE, RIGHT_HAND);
        assert_eq!(read().1.buttons & LEFT_THUMB, 0);
        *XINPUT.lock().unwrap() = None;

        mod_says(0, 0);
        put(60, 0);
        read();
        {
            let mut s = shared();
            (s.menu_at, s.own_packets, s.horn, s.horn_buzz) = (None, false, None, [None; 2]);
            s.menu_guard = crate::padmap::MenuGuard::NEW;
            s.driving = false;
            // (The mod is gone for the next test: a real pad's both sticks are the game's again.)
            s.game_at = None;
        }
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    #[test]
    fn the_networks_pad_is_a_real_pad() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        assert_eq!(read().0, NONE);
        assert!(real_right_stick().is_none() && menu_nav() == 0);

        // Alone, with no XInput pad and no controllers.
        let net = Pad {
            buttons: A | LEFT_THUMB | RIGHT_THUMB,
            lt: 40,
            ly: 32767,
            rx: 32767,
            ..Pad::default()
        };
        put_for_test(Some(net), 0);
        assert_eq!(read(), (ERROR_SUCCESS, net));
        assert!(real_right_stick().is_some_and(|s| s[0] > 0.99));
        assert_eq!(menu_nav(), NAV_BOTH | NAV_SELECT | NAV_UP);
        // The game's rumble is kept for the network's pad, and taken as if by a pad.
        for (low, high) in [(65535, 0), (0, 0)] {
            // SAFETY: a vibration of our own; there is no original to call.
            let shake = unsafe { hook_set_state(0, &Vibration { low, high }) };
            assert_eq!(shake, ERROR_SUCCESS);
            assert_eq!(rumble(), (f32::from(low) / 65535.0, 0.0));
        }

        // Beside an XInput pad.
        *XINPUT.lock().unwrap() = Some(Gamepad {
            buttons: X,
            left_trigger: 90,
            ..Gamepad::default()
        });
        let (r, p) = read();
        assert_eq!((r, p.buttons, p.lt, p.ly), (0, net.buttons | X, 90, 32767));
        *XINPUT.lock().unwrap() = None;

        // Beside the VR controllers.
        set(
            Some(Pad {
                buttons: B,
                rt: 200,
                lx: -9000,
                ..Pad::default()
            }),
            true,
        );
        let (r, p) = read();
        assert_eq!((r, p.buttons, p.lt, p.rt), (0, net.buttons | B, 40, 200));
        assert_eq!((p.lx, p.ly), (0, 32767));
        set(None, false);

        // Quiet for a moment: still there, all let go. For longer: no pad, as XInput says.
        put_for_test(Some(net), 1000);
        assert_eq!(read(), (ERROR_SUCCESS, Pad::default()));
        assert_eq!(menu_nav(), 0);
        put_for_test(Some(net), 10_000);
        assert_eq!(read().0, NONE);
        put_for_test(None, 0);
        assert_eq!(read().0, NONE);
        ORIG_GET.store(0, Ordering::SeqCst);
    }
}
