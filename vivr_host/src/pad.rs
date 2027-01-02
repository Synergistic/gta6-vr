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

use crate::padmap::{Claim, MenuPress, Pad};
use crate::wheel::Steer;
use crate::{guarded, log};

/// How long the left trigger is let go before a hold's RT (the game draws a gun otherwise).
const HOLD_AFTER: Duration = Duration::from_millis(250);

/// While the mod says one of these the right trigger is no gun's, or not surely: it goes to the game as it
/// is, whatever `first_shot_fast` says.
const NO_LIGHT_PULL: u32 = crate::shm::GAME_FISTS
    | crate::shm::GAME_PHONE
    | crate::shm::GAME_RB
    | crate::shm::GAME_USING
    | crate::shm::GAME_FLYING
    | crate::shm::GAME_CHUTE
    | crate::shm::GAME_WHEEL
    | crate::shm::GAME_SCENE
    | crate::shm::GAME_IN_VEHICLE;

const ERROR_SUCCESS: u32 = 0;

/// The mod's wish to strafe counts while its hook calls go on: one that stopped (a menu, a
/// load, the mod cut off) must not leave the trigger held.
const STRAFE_STALE: Duration = Duration::from_millis(300);

/// (`key_by_hand`) The real right stick is pushed this far: it is the game's, and not the hand's way (the
/// mod's keyhand.rs has the same).
const KEY_REAL: f32 = 0.25;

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
/// not the mod's own hold for walking sideways). For `aim_eye` and `stereo_held`.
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
    /// (`grab_by_hand`) The press for getting into a vehicle.
    enter: crate::phoneb::Pulse,
    b_eaten: bool,
    /// In a vehicle the controllers drive with the left stick (logged when it changes).
    driving: bool,
    /// (0.5.40) In an aircraft (logged when it changes); the grips closed as the game's menu
    /// opened; and whether the B held now was pressed with the player crouched by the game.
    flying: bool,
    /// (`steer_calm`) The stick's steering, and when it was last asked for.
    steer: (crate::padmap::SteerCalm, Option<Instant>),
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
    /// (`first_shot_fast`) The right trigger with a gun in the hand, and whether that was said in the log.
    light: crate::padmap::LightPull,
    /// (`first_shot_fast`) A tap held for the game until its shot.
    tap: crate::padmap::Tap,
    light_said: bool,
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
    /// For the log: the hand with the phone is the right stick.
    key_said: bool,
    wires_said: bool,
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
    both: crate::padmap::MenuPress,
    /// The same for the controllers in the Steam Frame layout.
    both_hands: crate::padmap::MenuPress,
    /// The Menu button (Start) held: a real pad's, and the controllers' in either layout.
    button: crate::padmap::MenuPress,
    button_hands: crate::padmap::MenuPress,
    /// When the headset's thread last asked what to tell the mod ([`menu_nav`]).
    nav_asked: Option<Instant>,
    /// (0.5.124) The buttons down as the mod's menu closed: hidden from the game until let go
    /// (padmap.rs `MenuGuard`), and whether that was said in the log.
    menu_guard: crate::padmap::MenuGuard,
    menu_kept_said: bool,
    born: Option<Instant>,
    both_said: bool,
    /// (Run 39) The last changes of the buttons the game was given (padmap.rs `Given`), whether
    /// the mod said the player was crouched at the last read, and the lines written of that.
    given: crate::padmap::Given,
    ducked: bool,
    duck_lines: u32,
}

impl Shared {
    /// The mod's settings menu is open (its heartbeat moved less than 300 ms ago).
    fn menu_open(&mut self) -> bool {
        self.menu_seen().0
    }

    /// [`Shared::menu_open`], and whether its heartbeat moved since the last look.
    fn menu_seen(&mut self) -> (bool, bool) {
        let beat = crate::shm::game_menu_beat();
        let now = Instant::now();
        let moved = beat != self.menu_beat;
        if moved {
            self.menu_beat = beat;
            self.menu_at = Some(now);
        }
        let open = self
            .menu_at
            .is_some_and(|t| now.duration_since(t) < STRAFE_STALE);
        (open, moved)
    }

    /// The clock of the presses (ms since the first look at it).
    fn now_ms(&mut self) -> u64 {
        self.born
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_millis() as u64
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

    /// (`key_by_hand`, the mod's keyhand.rs) The right stick's push that the phone in the player's hand stands for,
    /// while the mod's hook calls go on. (Asked after [`Shared::mod_now_step`], which sees to that.)
    fn key_push(&self) -> Option<[i16; 2]> {
        self.game_at.filter(|t| t.elapsed() < STRAFE_STALE)?;
        let g = crate::shm::game_state()?;
        g.key.filter(|_| g.flags & crate::shm::GAME_ON_FOOT != 0)
    }

    /// (`wires_by_hand`, the mod's wires.rs) The right stick's push while the two wires of a hotwire are held together
    /// in the seat, as [`Self::key_push`].
    fn wires_push(&self) -> Option<[i16; 2]> {
        self.game_at.filter(|t| t.elapsed() < STRAFE_STALE)?;
        let g = crate::shm::game_state()?;
        g.wires.filter(|_| g.flags & crate::shm::GAME_ON_FOOT == 0)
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

    /// (Run 39: a crouch with no B.) One read of the pad: the buttons the game is given are kept
    /// as they change, and when the mod says the game has the player crouched on foot (its head
    /// bone is low: a moment after the button that did it) the last of them are written, once
    /// for each crouch and 30 times a session at most. Nothing is written or made at any other
    /// read.
    fn crouch_seen(&mut self, buttons: u16, on_foot: bool, now_ms: u64) {
        self.given.note(buttons, now_ms);
        let ducked = on_foot && self.told(crate::shm::GAME_DUCKED);
        if ducked == self.ducked {
            return;
        }
        self.ducked = ducked;
        if ducked && self.duck_lines < 30 {
            self.duck_lines += 1;
            log!(
                "pad: the mod says the game has the player crouched. The buttons the game was given before ({}): {}",
                if !self.active {
                    "a real pad only"
                } else if self.frame {
                    "the Steam Frame layout: B is the game's B"
                } else {
                    "the Touch layout: B alone is kept from the game on foot"
                },
                self.given.line(now_ms)
            );
        }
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

/// What the mod says of the gun in the hand (on foot; `shm::gun`), while it says anything.
pub(crate) fn gun() -> crate::shm::Gun {
    let fresh = shared()
        .game_at
        .is_some_and(|t| Instant::now().duration_since(t) < STRAFE_STALE);
    if fresh {
        crate::shm::gun()
    } else {
        Default::default()
    }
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
    light: crate::padmap::LightPull::Rest,
    tap: crate::padmap::Tap::NEW,
    light_said: false,
    snapped: false,
    menu_beat: 0,
    menu_at: None,
    menu_rest: false,
    hand_turn: None,
    wheel: None,
    left_steers: false,
    stepped: false,
    walk_turned: false,
    key_said: false,
    wires_said: false,
    hand_walk: false,
    hand_walk_logged: None,
    real_stick: None,
    real_said: None,
    real_nav: None,
    both: crate::padmap::MenuPress::STICKS,
    both_hands: crate::padmap::MenuPress::STICKS,
    button: crate::padmap::MenuPress::BUTTON,
    button_hands: crate::padmap::MenuPress::BUTTON,
    nav_asked: None,
    menu_guard: crate::padmap::MenuGuard::NEW,
    menu_kept_said: false,
    born: None,
    both_said: false,
    given: crate::padmap::Given::NEW,
    ducked: false,
    duck_lines: 0,
    focused: false,
    phone: false,
    phone_dpad: 0,
    phone_b: crate::phoneb::PhoneB::NEW,
    enter: crate::phoneb::Pulse::NEW,
    b_eaten: false,
    driving: false,
    flying: false,
    steer: (crate::padmap::SteerCalm::NEW, None),
    menu_held: None,
    hold_since: None,
    b_stands: None,
});

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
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
/// B, both sticks pressed; none of them when none is plugged in, or the game has not read it for a
/// moment), and by what the menu opens (`menu_open`): the Menu button held, the controllers' too,
/// whether it was held for the menu ([`NAV_HELD`](crate::padmap::NAV_HELD)), and whether the sticks
/// do not.
pub(crate) fn menu_nav() -> u32 {
    use crate::padmap::{NAV_DPAD, NAV_HELD, NAV_MENU, NAV_NO_STICKS, START};
    let by = crate::config::get().menu_open;
    let mut s = shared();
    s.nav_asked = Some(Instant::now());
    let now_ms = s.now_ms();
    let mut nav = s
        .real_nav
        .filter(|(_, at)| at.elapsed() < STRAFE_STALE)
        .map_or(0, |(n, _)| n);
    // (Controllers without one, or one that is not told, keep the left stick for the menu; a real
    // pad beside them does not change that.)
    let real = s
        .real_nav
        .is_some_and(|(_, at)| at.elapsed() < STRAFE_STALE);
    if s.active && s.frame || !s.active && real {
        nav |= NAV_DPAD;
    }
    if s.pad.buttons & START != 0 {
        nav |= NAV_MENU;
    }
    if s.button.told(now_ms) || s.button_hands.told(now_ms) {
        nav |= NAV_HELD;
    }
    if !by.button() {
        nav &= !(NAV_MENU | NAV_HELD);
    }
    if !by.sticks() {
        nav |= NAV_NO_STICKS;
    }
    nav
}

/// Down on the direction pad is the mod's menu's: it is open, or was closed with it held. (No
/// markers then: moving down in the menu had the game's view made ready for them, and the pictures
/// in between held still.)
pub(crate) fn down_is_menus() -> bool {
    let s = shared();
    // (Not `menu_open`: a beat that is looked at here is not news any more where the pad is read.)
    s.menu_at.is_some_and(|t| t.elapsed() < STRAFE_STALE)
        || s.menu_guard.kept() & crate::padmap::DPAD_DOWN != 0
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

/// (minilog.rs) What the game gets, for the log of its small games at a vehicle.
fn minigame_seen(pad: &Pad, on_foot: bool, now_ms: u64) {
    let rumble = RUMBLE.load(Ordering::Relaxed);
    let place = crate::minilog::Place {
        wires: !on_foot && crate::shm::engine_off(),
        phone: crate::fist::phone_out(),
    };
    let rumble = [(rumble >> 16) as u16, rumble as u16];
    crate::minilog::given(pad, rumble, place, now_ms);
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
        // The Menu button or both sticks (`menu_open`) open and close that menu: kept from the game
        // while held, and a short press is given when it ends (padmap.rs `MenuPress`). Only while
        // the mod is there: its hook calls go on with VR on, its menu is open, or it says that its
        // menu listens, which it does before VR too (run 47: the game's pause at once, and the
        // mod's menu behind it half a second later) and the headset's thread is there to tell it.
        // In the game's own menu a press is the game's (it closes it), and no menu comes over it.
        let (menu_early, menu_moved) = s.menu_seen();
        // A real pad moves the mod's menu as the controllers do: told to the mod as it is read
        // here (xr.rs), before anything is taken from the game.
        // (`menu_walk`: its left stick is the game's then. Controllers without a direction pad, whose
        // stick the menu needs, have the whole pad kept for it as before, whatever the mod says.)
        let menu_walks =
            menu_early && crate::shm::menu_walks() && !paused && (!s.active || s.frame);
        let (lx, ly) = if menu_walks {
            (0, 0)
        } else {
            (seen.lx, seen.ly)
        };
        let of_menu = Pad { lx, ly, ..seen };
        s.real_nav = real_pad.then(|| (crate::padmap::menu_nav(of_menu), Instant::now()));
        let fresh = |at: Option<Instant>| at.is_some_and(|t| t.elapsed() < STRAFE_STALE);
        let mod_there = menu_early
            || !paused && (fresh(s.game_at) || crate::shm::menu_listens() && fresh(s.nav_asked));
        let claim = if menu_moved || paused {
            Claim::Yes
        } else if menu_early {
            Claim::Maybe
        } else {
            Claim::No
        };
        let real_buttons = seen.buttons;
        let now_ms = s.now_ms();
        let (sticks, button) = (cfg.menu_open.sticks(), cfg.menu_open.button());
        // (No pad, or the setting is off: what was held is forgotten.)
        if !(real_pad && sticks) {
            s.both = MenuPress::STICKS;
        }
        if !(real_pad && button) {
            s.button = MenuPress::BUTTON;
        }
        let real_on = real_pad && mod_there;
        let seen_buttons = s.both.step(real_buttons, real_on && sticks, claim, now_ms);
        let seen_buttons = s
            .button
            .step(seen_buttons, real_on && button, claim, now_ms);
        // The controllers as the Steam Frame's pad: theirs too (runs 43 to 45: each opening of the
        // menu gave the game both clicks for the 0.5 s before, and 15 s of slow motion began). The
        // mod reads the controllers themselves for its menu, not this pad. (In the Touch layout the
        // right click is a shift: the game never gets it held.)
        let hands_on = s.active && mod_there;
        let frame = s.frame;
        let hand_buttons = s.pad.buttons;
        if !(s.active && frame && sticks) {
            s.both_hands = MenuPress::STICKS;
        }
        if !(s.active && button) {
            s.button_hands = MenuPress::BUTTON;
        }
        let hand_buttons =
            s.both_hands
                .step(hand_buttons, hands_on && frame && sticks, claim, now_ms);
        // (In the Touch layout the Menu button with the right stick pressed is the map, which comes
        // at once: a press that turned into it is no pause.)
        let map = !frame && hand_buttons & crate::padmap::BACK != 0;
        let claim = if map { Claim::Yes } else { claim };
        let hand_buttons = s
            .button_hands
            .step(hand_buttons, hands_on && button, claim, now_ms);
        let both_held = [s.both, s.both_hands, s.button, s.button_hands]
            .iter()
            .any(|p| p.held_on(now_ms));
        if both_held != s.both_said {
            s.both_said = both_held;
            if both_held {
                log!("pad: the Menu button or both sticks held: the mod's menu opens or closes, the game does not see it");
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
            // (Nor while the mod's menu is open, when the game gets the pad at rest, or the Menu
            // button or both sticks are kept from the game.)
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
                // (The real pad as it is: the game has it from the call above.)
                s.crouch_seen(if real_pad { seen.buttons } else { 0 }, on_foot, now_ms);
                minigame_seen(&seen, on_foot, now_ms);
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
        let mut quest = Pad {
            buttons: hand_buttons,
            ..s.pad
        };
        let menu_now = s.menu_open();
        // The game has nothing of the pad while it is open, or (`menu_walk`) all but the menu's buttons.
        let rest = menu_now && !menu_walks;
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
        if let Some(d) = s.walk_turn(on_foot && !own_stick, rest) {
            (quest.lx, quest.ly) = crate::padmap::turn_stick(quest.lx, quest.ly, d);
        }
        // (0.5.44) A gun with no round in its chamber.
        // (0.5.111) Not a knife or a bat: where its swings do not count (climbing, using something, the
        // parachute) the trigger stays the game's; where they do, fist.rs keeps it below.
        let no_fire = s.told(crate::shm::GAME_NO_FIRE);
        // (`first_shot_fast`, the mod's setting; padmap.rs `LightPull`) A small pull is a full one where the
        // mod says that a gun is ready in the hand, and nothing else is going on that has the trigger.
        let lb = quest.chord | quest.bumpers | if frame { quest.buttons } else { 0 };
        let light = s.active
            && !gamepad
            && on_foot
            && !paused
            && !menu_now
            && !no_fire
            && crate::shm::light_pull()
            && !crate::shm::minigame()
            && lb & crate::padmap::LEFT_SHOULDER == 0
            && !s.told(NO_LIGHT_PULL);
        // (Also with no round in the chamber: what is held then is no new pull once there is one.)
        let pulled = s.light.step(quest.rt, light);
        if light && s.light == crate::padmap::LightPull::Light && !s.light_said {
            s.light_said = true;
            log!("pad: first_shot_fast: a small pull of the right trigger (from a fifth of the way) is a full one for the game, on foot with a gun in the hand");
        }
        let now_ms = s.now_ms();
        quest.rt = s.tap.step(now_ms, pulled, light, crate::shm::shot_odd());
        if on_foot && !paused && no_fire && !crate::fist::blade() {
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
        // (0.5.36) B while the phone goes away would crouch the player (phoneb.rs): it is the game's at
        // once while the phone stays, and never once it goes. On the Steam Frame too, though its B is
        // the game's B otherwise and its sticks stay sticks.
        let b = quest.buttons & crate::padmap::B != 0;
        let calling =
            on_foot && (phone || frame && !menu_now && !paused && crate::fist::phone_out());
        s.b_eaten = b && s.active && !menu_now && (s.b_eaten || calling);
        if calling {
            if s.phone_b
                .step(b, !crate::fist::no_b(), std::time::Instant::now())
            {
                quest.buttons |= crate::padmap::B;
            } else {
                quest.buttons &= !crate::padmap::B;
            }
        } else {
            if s.b_eaten {
                quest.buttons &= !crate::padmap::B;
                quest.focus = false;
            }
            if let Some(line) = s.phone_b.over(Instant::now()) {
                log!("{line}");
            }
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
            let chute = on_foot && !rest && !paused && s.told(crate::shm::GAME_CHUTE);
            let driving = !on_foot && !rest && !paused && !flying && s.seated();
            if driving {
                // (`steer_calm`) The stick only; the wheel turned by hand is the hand's.
                let now = Instant::now();
                let dt = match s.steer.1 {
                    Some(t) => now.saturating_duration_since(t).as_secs_f32(),
                    None => 0.0,
                };
                s.steer.1 = Some(now);
                // (With the engine off it steers nothing: a hotwire needs the sticks as they are pushed.)
                let level = if crate::shm::engine_off() {
                    0
                } else {
                    cfg.steer_calm
                };
                merged.lx = s.steer.0.step(level, merged.lx, dt);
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
            if !driving && !rest && !paused && !chute && crate::fist::wanted() {
                let (lt, rt) = crate::fist::game_triggers(s.pad.lt, s.pad.rt);
                merged.lt = real.lt.max(lt);
                merged.rt = real.rt.max(rt);
                if crate::fist::punching() {
                    merged.buttons |= crate::padmap::X;
                }
            }
            if !driving {
                s.steer = (crate::padmap::SteerCalm::NEW, None);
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
        // The mod's settings menu is open: the controllers move in the menu, not the player. (With
        // `menu_walk` the direction pad does, and the rest goes on.)
        if menu_now != s.menu_rest {
            s.menu_rest = menu_now;
            log!(
                "pad: {}",
                if menu_walks {
                    "the mod's menu is open: the direction pad, A, B, Menu and View are kept for it, the game gets the rest (menu_walk)"
                } else if menu_now {
                    "the mod's menu is open: the game gets the pad at rest"
                } else {
                    "the mod's menu closed: the pad goes to the game again"
                }
            );
        }
        // (0.5.124) The button that closed it (B, or the sticks' clicks), still down or pressed
        // once more right after, is not the game's until it is let go: B crouched the player.
        if menu_now {
            s.menu_guard.walks(menu_walks);
        }
        merged.buttons = s.menu_guard.step(merged.buttons, menu_now, now_ms);
        let kept = s.menu_guard.kept();
        if (kept != 0 && !menu_now) != s.menu_kept_said {
            s.menu_kept_said = kept != 0 && !menu_now;
            if s.menu_kept_said {
                log!(
                    "pad: down as the mod's menu closed, or pressed right after: kept from the game until let go (buttons 0x{kept:04x}: A 0x1000, B 0x2000, stick clicks 0x0040 0x0080, direction pad 0x000f)"
                );
            }
        }
        if rest {
            merged = Pad::default();
        }
        // Gamepad mode: the run's own heading (the mod's padwalk.rs), for any pad's left stick. (On
        // foot, fresh and not paused already: `mod_now_step`, above. `s.driving` is not asked: it is
        // only kept up to date with the controllers in use.)
        if let Some(d) = walk.filter(|_| !rest) {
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
            step.filter(|_| !rest && !s.driving && at_rest(merged.lx, merged.ly))
        {
            if !s.stepped {
                s.stepped = true;
                log!("pad: the mod walks the player for the real steps in the room (left stick pushed by the mod while the player's is at rest)");
            }
            merged.lx = sx;
            merged.ly = sy;
        }
        AIMING.store(on_foot && !rest && merged.lt > 128, Ordering::Relaxed);
        if strafe && !rest {
            merged.lt = u8::MAX;
        }
        // The snap turn (and `turn_rate`) only takes the controllers' stick: a real pad alone stays as it is.
        if let Some(rx) = turn_rx.filter(|_| s.active && !rest && !phone) {
            if !s.snapped {
                s.snapped = true;
                log!("pad: the mod turns the view itself (in steps, at its own speed, or after a vehicle): meanwhile the game sees the mod's push sideways, not the right stick's");
            }
            merged.rx = rx;
        }
        // (`key_by_hand`) The phone goes round a car's lock in the player's hand: that is the right stick, unless
        // a real one is pushed.
        let key = s.key_push().filter(|_| s.active && !rest && !paused);
        if let Some(push) = key {
            let pushed = |p: &Pad| {
                let (x, y) = (f32::from(p.rx), f32::from(p.ry));
                x.hypot(y) >= KEY_REAL * 32767.0
            };
            if ![&merged, &s.pad, &real].into_iter().any(pushed) {
                [merged.rx, merged.ry] = push;
            }
        }
        if key.is_some() != s.key_said {
            s.key_said = key.is_some();
            log!(
                "pad: {}",
                if key.is_some() {
                    "key_by_hand: the phone in the hand is the right stick for the game (a real one that is pushed wins)"
                } else {
                    "key_by_hand: the right stick is the controllers' again"
                }
            );
        }
        // (`wires_by_hand`) The two wires of a hotwire are held together: both sticks go towards each other, unless
        // a real one is pushed.
        let wires = s.wires_push().filter(|_| s.active && !rest && !paused);
        if let Some([x, y]) = wires {
            let pushed = |p: &Pad| {
                [(p.lx, p.ly), (p.rx, p.ry)]
                    .into_iter()
                    .any(|(x, y)| f32::from(x).hypot(f32::from(y)) >= KEY_REAL * 32767.0)
            };
            if ![&s.pad, &real].into_iter().any(pushed) {
                [merged.rx, merged.ry] = [x, y];
                [merged.lx, merged.ly] = [-x.max(-32767), y];
            }
        }
        if wires.is_some() != s.wires_said {
            s.wires_said = wires.is_some();
            log!(
                "pad: {}",
                if wires.is_some() {
                    "wires_by_hand: the wires are held together: both sticks go towards each other for the game (a real one that is pushed wins)"
                } else {
                    "wires_by_hand: the sticks are the controllers' again"
                }
            );
        }
        // (phoneb.rs) The crouch of a B that came as the phone went away, taken back.
        let asked = s.active && on_foot && !rest && !paused && crate::shm::stand_up();
        let (stands, begins) = s.phone_b.stand(asked, Instant::now());
        if begins {
            log!("pad: one press of B for the game: the mod says it wants a crouch for a B of the phone's");
        }
        if stands && on_foot && !rest && !paused {
            merged.buttons |= crate::padmap::B;
        }
        // (`grab_by_hand`) A car's door handle is in the hand: the game's button for getting in, once.
        let asked = s.active && on_foot && !rest && !paused && crate::shm::enter();
        let (enters, begins) = s.enter.step(asked, Instant::now());
        if begins {
            log!("pad: one press of Y for the game: a car's door handle was taken by hand");
        }
        if enters && on_foot && !rest && !paused {
            merged.buttons |= crate::padmap::Y;
        }
        s.crouch_seen(merged.buttons, on_foot, now_ms);
        minigame_seen(&merged, on_foot, now_ms);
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
        crate::minilog::rumble(v.low, v.high);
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
    use crate::padmap::{A, B, LEFT_THUMB, NAV_BOTH, NAV_DPAD, NAV_SELECT, NAV_UP, RIGHT_THUMB, X};

    /// The hook's state is the whole program's: one test at a time.
    static ONE: Mutex<()> = Mutex::new(());

    /// This test's turn, with no pad nor menu left by one that failed half way.
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *XINPUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        put_for_test(None, 0);
        set(None, false);
        let mut s = shared();
        (s.menu_at, s.own_packets) = (None, false);
        s.menu_guard = crate::padmap::MenuGuard::NEW;
        one
    }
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
        let _one = alone();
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

    /// (`key_by_hand`) The mod's push is the game's right stick, until a real one is pushed.
    #[test]
    fn the_phone_in_the_hand_is_the_right_stick_and_a_real_one_wins() {
        use crate::shm::{
            put_game_for_test as put, GAME_IN_VEHICLE, GAME_ON_FOOT, GAME_ROOM_STEP, KEY_TAG,
        };
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let mut calls = 40_000;
        let mut mod_says = |flags: u32, [x, y]: [i16; 2], tag: u32| {
            calls += 1;
            put(12, flags);
            put(44, u32::from(x as u16) | u32::from(y as u16) << 16);
            put(48, tag);
            put(20, calls);
        };
        let hand = |rx: i16, ry: i16| Pad {
            rx,
            ry,
            ..Pad::default()
        };
        let sticks = || {
            let p = read().1;
            [[p.lx, p.ly], [p.rx, p.ry]]
        };
        set(Some(hand(900, -700)), true);
        for push in [[30_000, -12_000], [-30_000, 5], [0, 32_767]] {
            mod_says(GAME_ON_FOOT, push, KEY_TAG);
            assert_eq!(sticks(), [[0, 0], push]);
        }
        // The hand in the middle is a stick at rest.
        mod_says(GAME_ON_FOOT, [0, 0], KEY_TAG);
        assert_eq!(sticks(), [[0, 0], [0, 0]]);
        // No tag (an older mod), a room step, or in a vehicle: the stick as it is held.
        let push = [0, 30_000];
        for (flags, tag) in [(GAME_ON_FOOT, 0), (GAME_IN_VEHICLE, KEY_TAG)] {
            mod_says(flags, push, tag);
            assert_eq!(sticks()[1], [900, -700], "{flags} {tag:x}");
        }
        mod_says(GAME_ON_FOOT | GAME_ROOM_STEP, push, KEY_TAG);
        assert_eq!(sticks()[1], [900, -700]);
        // The real stick, and the game's own menu.
        mod_says(GAME_ON_FOOT, push, KEY_TAG);
        set(Some(hand(-9000, 2000)), true);
        assert_eq!(sticks()[1], [-9000, 2000]);
        set(Some(hand(900, -700)), true);
        assert_eq!(sticks()[1], push);
        put(56, 1);
        assert_eq!(sticks()[1], [900, -700]);
        put(56, 0);
        // The mod has gone quiet.
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        assert_eq!(sticks()[1], [900, -700]);

        set(None, false);
        read();
        (shared().own_packets, shared().key_said) = (false, false);
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    /// (`wires_by_hand`) The mod's push is both sticks in the seat, one the other's mirror, until a real one is pushed.
    #[test]
    fn the_wires_in_the_hands_are_both_sticks_and_a_real_one_wins() {
        use crate::shm::{
            put_game_for_test as put, GAME_IN_VEHICLE, GAME_ON_FOOT, GAME_ROOM_STEP, KEY_TAG,
            WIRE_TAG,
        };
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let mut calls = 50_000;
        let mut mod_says = |flags: u32, [x, y]: [i16; 2], tag: u32| {
            calls += 1;
            put(12, flags);
            put(44, u32::from(x as u16) | u32::from(y as u16) << 16);
            put(48, tag);
            put(20, calls);
        };
        let held = |lx: i16, rx: i16| Pad {
            lx,
            rx,
            ..Pad::default()
        };
        let sticks = || {
            let p = read().1;
            [[p.lx, p.ly], [p.rx, p.ry]]
        };
        set(Some(held(900, -700)), true);
        // As the three hotwires of run 63 had them: towards each other, a little up or down.
        for [x, y] in [[-32_000, -4_500], [-31_800, 7_900], [-26_800, -18_800]] {
            for flags in [GAME_IN_VEHICLE, 0] {
                mod_says(flags, [x, y], WIRE_TAG);
                assert_eq!(sticks(), [[-x, y], [x, y]]);
            }
        }
        // On foot, a room step, the key's tag: the sticks as they are held.
        for (flags, tag) in [
            (GAME_ON_FOOT, WIRE_TAG),
            (GAME_ROOM_STEP, WIRE_TAG),
            (GAME_IN_VEHICLE, KEY_TAG),
        ] {
            mod_says(flags, [-32_000, 0], tag);
            assert_eq!(sticks()[1], [-700, 0], "{flags} {tag:x}");
        }
        // Either real stick, and the game's own menu.
        mod_says(GAME_IN_VEHICLE, [-32_000, 0], WIRE_TAG);
        for (lx, rx) in [(20_000, 0), (0, 20_000)] {
            set(Some(held(lx, rx)), true);
            assert_eq!(sticks()[1], [rx, 0]);
        }
        set(Some(held(0, 0)), true);
        assert_eq!(sticks(), [[32_000, 0], [-32_000, 0]]);
        put(56, 1);
        assert_eq!(sticks(), [[0, 0], [0, 0]]);
        put(56, 0);
        // The mod has gone quiet.
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        assert_eq!(sticks(), [[0, 0], [0, 0]]);

        set(None, false);
        read();
        (shared().own_packets, shared().wires_said) = (false, false);
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    /// The phone goes away on foot (run 58): three Bs in a row, one still held as it is away, the first
    /// one after it, and the press the mod asks for.
    #[test]
    fn a_b_as_the_phone_goes_away_is_never_the_games() {
        use crate::shm::{
            put_game_for_test as put, GAME_NO_B, GAME_ON_FOOT, GAME_PHONE, STAND_UP_BIT,
        };
        const OUT: u32 = GAME_ON_FOOT | GAME_PHONE;
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        shared().menu_guard = crate::padmap::MenuGuard::NEW;
        let mut calls = 20_000;
        let mut b = |flags: u32, down: bool| {
            calls += 1;
            put(12, flags);
            put(20, calls);
            let buttons = if down { B } else { 0 };
            let pad = Pad {
                buttons,
                ..Pad::default()
            };
            set(Some(pad), true);
            read().1.buttons == B
        };
        // While the phone stays every B is the game's as it is pressed.
        for _ in 0..3 {
            assert!(b(OUT, true) && !b(OUT, false));
        }
        // It goes: none is, and none comes later.
        for _ in 0..3 {
            assert!(!b(OUT | GAME_NO_B, true) && !b(OUT | GAME_NO_B, false));
        }
        assert!(!b(OUT | GAME_NO_B, true) && !b(GAME_ON_FOOT, true));
        for _ in 0..3 {
            assert!(!b(GAME_ON_FOOT, false));
        }
        assert!(b(GAME_ON_FOOT, true) && !b(GAME_ON_FOOT, false));
        // The mod's press: one, and over by itself.
        put(56, STAND_UP_BIT);
        assert!(b(GAME_ON_FOOT, false));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!b(GAME_ON_FOOT, false));
        put(56, 0);
        assert!(!b(GAME_ON_FOOT, false));

        set(None, false);
        read();
        // (The next test starts without the mod.)
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    /// (`grab_by_hand`) One press of Y for a handle taken by hand: on foot, and not in the game's menu.
    #[test]
    fn a_cars_handle_in_the_hand_is_one_press_of_y() {
        use crate::shm::{put_game_for_test as put, ENTER_BIT, GAME_IN_VEHICLE, GAME_ON_FOOT};
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        shared().menu_guard = crate::padmap::MenuGuard::NEW;
        shared().enter = crate::phoneb::Pulse::NEW;
        let mut calls = 30_000;
        let mut y = |flags: u32, word: u32| {
            calls += 1;
            put(12, flags);
            put(20, calls);
            put(56, word);
            set(Some(Pad::default()), true);
            read().1.buttons == crate::padmap::Y
        };
        assert!(!y(GAME_ON_FOOT, 0));
        assert!(y(GAME_ON_FOOT, ENTER_BIT));
        std::thread::sleep(Duration::from_millis(150));
        // (Still asked for: no second one.)
        assert!(!y(GAME_ON_FOOT, ENTER_BIT) && !y(GAME_ON_FOOT, 0));
        assert!(!y(GAME_IN_VEHICLE, ENTER_BIT) && !y(GAME_IN_VEHICLE, 0));
        assert!(!y(GAME_ON_FOOT, ENTER_BIT | 1) && !y(GAME_ON_FOOT, 0));

        put(56, 0);
        set(None, false);
        read();
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    /// (`first_shot_fast`) With the gun ready a small pull is a full one; nowhere else.
    #[test]
    fn a_small_pull_is_full_only_with_a_gun_ready_in_the_hand() {
        use crate::padmap::LEFT_SHOULDER;
        use crate::shm::{
            put_game_for_test as put, GAME_NO_FIRE, GAME_ON_FOOT, LIGHT_PULL_BIT, MENU_WALKS_BIT,
        };
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let (mut calls, mut beat) = (40_000, 900);
        const SMALL: u8 = 77; // 0.3
        let mut play = |rt: u8, buttons: u16, flags: u32, word: u32, menu: bool| {
            calls += 1;
            put(12, flags);
            put(20, calls);
            put(56, word);
            if menu {
                beat += 1;
                put(60, beat);
            }
            let pad = Pad {
                buttons,
                rt,
                ..Pad::default()
            };
            set(Some(pad), true);
            read().1.rt
        };
        let ready = LIGHT_PULL_BIT;
        // A new pull each time: let go of first.
        for (buttons, flags, word, menu, got) in [
            (0, GAME_ON_FOOT, ready, false, 255),
            (0, GAME_ON_FOOT, 0, false, SMALL),
            (0, 0, ready, false, SMALL),
            (0, crate::shm::GAME_IN_VEHICLE, ready, false, SMALL),
            (0, GAME_ON_FOOT, ready | 1, false, SMALL),
            (0, GAME_ON_FOOT, ready | 1 << 17, false, SMALL),
            (LEFT_SHOULDER, GAME_ON_FOOT, ready, false, SMALL),
            (0, GAME_ON_FOOT | GAME_NO_FIRE, ready, false, 0),
            (
                0,
                GAME_ON_FOOT | crate::shm::GAME_PHONE,
                ready,
                false,
                SMALL,
            ),
            (
                0,
                GAME_ON_FOOT | crate::shm::GAME_USING,
                ready,
                false,
                SMALL,
            ),
            (0, GAME_ON_FOOT | crate::shm::GAME_RB, ready, false, SMALL),
            (
                0,
                GAME_ON_FOOT | crate::shm::GAME_WHEEL,
                ready,
                false,
                SMALL,
            ),
            // (Last: the mod's menu, with the game going on behind it.)
            (0, GAME_ON_FOOT, ready | MENU_WALKS_BIT, true, SMALL),
        ] {
            play(0, 0, GAME_ON_FOOT, ready, false);
            let rt = play(SMALL, buttons, flags, word, menu);
            assert_eq!(rt, got, "{buttons:#x} {flags:#x} {word:#x} {menu}");
        }
        {
            let mut s = shared();
            (s.menu_at, s.menu_guard) = (None, crate::padmap::MenuGuard::NEW);
        }
        // What was held as the round came into the chamber is no new pull.
        play(0, 0, GAME_ON_FOOT, ready, false);
        play(SMALL, 0, GAME_ON_FOOT | GAME_NO_FIRE, ready, false);
        assert_eq!(play(SMALL, 0, GAME_ON_FOOT, ready, false), 0);
        // A real pad's trigger is left as it is.
        set(None, false);
        let real = Pad {
            rt: SMALL,
            ..Pad::default()
        };
        put_for_test(Some(real), 0);
        assert_eq!(read().1.rt, SMALL);

        put_for_test(None, 0);
        put(56, 0);
        put(60, 0);
        read();
        {
            let mut s = shared();
            (s.menu_at, s.own_packets) = (None, false);
            s.game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
            s.menu_guard = crate::padmap::MenuGuard::NEW;
        }
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    #[test]
    fn with_menu_walk_the_game_has_the_pad_but_for_the_menus_buttons() {
        use crate::padmap::{BACK, DPAD_DOWN, DPAD_UP, LEFT_SHOULDER, NAV_BACK, NAV_DOWN, Y};
        use crate::shm::{put_game_for_test as put, GAME_ON_FOOT, MENU_WALKS_BIT};
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let (mut calls, mut beat) = (30_000, 500);
        // `who`: 0 the Steam Frame controllers, 1 the Touch layout, 2 a real pad. `word`: the mod's.
        let mut play = |who: u8, buttons: u16, menu: bool, word: u32| {
            calls += 1;
            put(12, GAME_ON_FOOT);
            put(20, calls);
            put(56, word);
            if menu {
                beat += 1;
                put(60, beat);
            }
            let pad = Pad {
                buttons,
                ly: 32767,
                rx: 20000,
                lt: 200,
                rt: 250,
                ..Pad::default()
            };
            if who == 2 {
                put_for_test(Some(pad), 0);
            } else {
                set(Some(pad), who == 0);
            }
            (read().1, menu_nav())
        };
        let games = X | Y | LEFT_SHOULDER | LEFT_THUMB;
        for who in [0, 2, 1] {
            {
                let mut s = shared();
                (s.menu_at, s.own_packets) = (None, false);
                s.menu_guard = crate::padmap::MenuGuard::NEW;
            }
            let (_, nav) = play(who, 0, false, 0);
            assert_eq!(nav & NAV_DPAD != 0, who != 1, "{who}");
            let (p, nav) = play(who, games | A | B | DPAD_DOWN | BACK, true, MENU_WALKS_BIT);
            if who == 1 {
                // No direction pad: the whole pad is the menu's, whatever the mod says.
                assert_eq!(p, Pad::default());
            } else {
                assert_eq!((p.buttons, p.ly, p.rx), (games, 32767, 20000), "{who}");
                assert_eq!((p.lt, p.rt), (200, 250));
                assert!(aiming() && down_is_menus());
            }
            if who == 2 {
                // The stick pushed ahead is not "up" in the menu.
                let menus = NAV_UP | NAV_DOWN | NAV_SELECT | NAV_BACK;
                assert_eq!(nav & menus, NAV_DOWN | NAV_SELECT | NAV_BACK);
            }
            // The game's own menu over it, the menu on the phone, or an older mod: at rest.
            assert_eq!(play(who, games, true, 0).0, Pad::default());
            if who != 1 {
                // Just closed, and not known here yet: nothing of the game's stops for that moment.
                play(who, games, true, MENU_WALKS_BIT);
                let (p, _) = play(who, games, false, MENU_WALKS_BIT);
                assert_eq!((p.buttons, p.ly, p.rt), (games, 32767, 250));
                // Closed with B and up still down: neither is the game's until let go.
                play(who, games | B, true, MENU_WALKS_BIT);
                shared().menu_at = None;
                let given = play(who, games | B | DPAD_UP, false, 0).0;
                assert_eq!(given.buttons, games);
                assert_eq!(play(who, games, false, 0).0.buttons, games);
                // Both sticks held close it: never both for the game, nor after it closed.
                let both = LEFT_THUMB | RIGHT_THUMB;
                play(who, 0, true, MENU_WALKS_BIT);
                assert_eq!(play(who, both, true, MENU_WALKS_BIT).0.buttons, 0);
                shared().menu_at = None;
                assert_eq!(play(who, both, false, 0).0.buttons, 0);
                assert_eq!(play(who, 0, false, 0).0.buttons, 0);
            }
            set(None, false);
            put_for_test(None, 0);
            read();
        }
        put(56, 0);
        put(60, 0);
        read();
        {
            let mut s = shared();
            (s.menu_at, s.own_packets) = (None, false);
            s.game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
            s.menu_guard = crate::padmap::MenuGuard::NEW;
            (s.both, s.both_hands) = (MenuPress::STICKS, MenuPress::STICKS);
        }
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    #[test]
    fn both_sticks_of_the_frame_controllers_open_the_menu_unseen_by_the_game() {
        use crate::shm::{put_game_for_test as put, GAME_ON_FOOT};
        const BOTH: u16 = LEFT_THUMB | RIGHT_THUMB;
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let mut calls = 5000;
        let mut press = |buttons: u16| {
            calls += 1;
            put(12, GAME_ON_FOOT);
            put(20, calls);
            set(
                Some(Pad {
                    buttons,
                    ..Pad::default()
                }),
                true,
            );
            read().1.buttons
        };
        let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
        press(0);
        // One stick goes straight through, with what else is pressed.
        assert_eq!(press(LEFT_THUMB | X), LEFT_THUMB | X);
        assert_eq!(press(0), 0);
        // A tap of both: the game gets it as it ends (bullet time).
        assert_eq!(press(BOTH | X), X);
        assert_eq!(press(0), BOTH);
        wait(200);
        assert_eq!(press(0), 0);
        // Held for the menu: never, nor the stick let go last.
        assert_eq!(press(BOTH), 0);
        wait(300);
        assert_eq!(press(BOTH), 0);
        wait(300);
        assert_eq!(press(BOTH), 0);
        assert!(shared().both_hands.held_on(u64::MAX));
        assert_eq!(press(RIGHT_THUMB), 0);
        assert_eq!(press(0), 0);
        assert_eq!(press(RIGHT_THUMB), RIGHT_THUMB);
        // Without the mod there is no menu to open: the game's at once.
        press(0);
        shared().game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        set(
            Some(Pad {
                buttons: BOTH,
                ..Pad::default()
            }),
            true,
        );
        assert_eq!(read().1.buttons, BOTH);

        set(None, false);
        read();
        shared().both_hands = crate::padmap::MenuPress::STICKS;
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    #[test]
    fn the_menu_button_is_told_to_the_mod_and_given_to_the_game_when_let_go() {
        use crate::padmap::{NAV_MENU, START};
        use crate::shm::{put_game_for_test as put, GAME_ON_FOOT};
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        let mut calls = 9000;
        let mut beat = 100;
        // `who`: 0 the Steam Frame controllers, 1 the Touch layout, 2 a real pad.
        let mut press = |who: u8, buttons: u16, menu: bool| {
            calls += 1;
            put(12, GAME_ON_FOOT);
            put(20, calls);
            if menu {
                beat += 1;
                put(60, beat);
            }
            let pad = Pad {
                buttons,
                ..Pad::default()
            };
            if who == 2 {
                put_for_test(Some(pad), 0);
            } else {
                set(Some(pad), who == 0);
            }
            let given = read().1.buttons;
            (given, menu_nav() & !NAV_DPAD)
        };
        let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
        for who in 0..3 {
            assert_eq!(press(who, 0, false), (0, 0), "{who}");
            assert_eq!(press(who, START | X, false), (X, NAV_MENU), "{who}");
            assert_eq!(press(who, 0, false), (START, 0), "{who}");
            wait(200);
            assert_eq!(press(who, 0, false), (0, 0), "{who}");
            // Held on: never the game's.
            press(who, START, false);
            wait(280);
            assert_eq!(press(who, START, false).0, 0, "{who}");
            wait(280);
            assert_eq!(press(who, START, false).0, 0, "{who}");
            // The menu opens; a short press closes it: no pause from that either.
            assert_eq!(press(who, 0, true).0, 0, "{who}");
            assert_eq!(press(who, START, true).0, 0, "{who}");
            shared().menu_at = None;
            assert_eq!(press(who, START, false).0, 0, "{who}");
            assert_eq!(press(who, 0, false).0, 0, "{who}");
            set(None, false);
            put_for_test(None, 0);
            wait(20);
        }
        put(60, 0);
        read();
        {
            let mut s = shared();
            (s.menu_at, s.own_packets) = (None, false);
            (s.button, s.button_hands) = (MenuPress::BUTTON, MenuPress::BUTTON);
            s.menu_guard = crate::padmap::MenuGuard::NEW;
            // The next test starts without the mod.
            s.game_at = Instant::now().checked_sub(STRAFE_STALE * 2);
        }
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    /// Before VR is on the mod writes no calls, but its menu listens already: the game must not get
    /// the press that opens it. And in the game's own menu the press is the game's.
    #[test]
    fn before_vr_a_hold_is_the_menus_and_in_the_games_menu_it_is_the_games() {
        use crate::padmap::{NAV_HELD, NAV_MENU, START};
        use crate::shm::{put_game_for_test as put, LISTENS_BIT};
        let _one = alone();
        ORIG_GET.store(fake_get as *const () as usize, Ordering::SeqCst);
        crate::shm::game_block_for_test(true);
        put(60, 0);
        let wait = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
        let quiet = || Instant::now().checked_sub(STRAFE_STALE * 2);
        // `who`: as in the test above. What the game gets, and what the mod is told.
        let press = |who: u8, buttons: u16| {
            // (VR is off: the mod's count of calls stands still.)
            shared().game_at = quiet();
            let pad = Pad {
                buttons,
                ..Pad::default()
            };
            if who == 2 {
                put_for_test(Some(pad), 0);
            } else {
                set(Some(pad), who == 0);
            }
            let given = read().1.buttons;
            (given, menu_nav() & !NAV_DPAD)
        };
        for who in 0..3 {
            {
                let mut s = shared();
                (s.button, s.button_hands) = (MenuPress::BUTTON, MenuPress::BUTTON);
            }
            put(56, LISTENS_BIT);
            assert_eq!(press(who, 0), (0, 0), "{who}");
            // Short: the pause, as it ends.
            assert_eq!(press(who, START), (0, NAV_MENU), "{who}");
            assert_eq!(press(who, 0), (START, 0), "{who}");
            wait(200);
            assert_eq!(press(who, 0), (0, 0), "{who}");
            // Held: the mod is told once it was long enough, and the game gets nothing.
            assert_eq!(press(who, START), (0, NAV_MENU), "{who}");
            wait(520);
            assert_eq!(press(who, START), (0, NAV_MENU | NAV_HELD), "{who}");
            assert_eq!(press(who, 0), (0, NAV_HELD), "{who}");
            // The game's own menu or map is open: the press is the game's, held on or not.
            put(56, LISTENS_BIT | 1);
            assert_eq!(press(who, START).0, START, "{who}");
            wait(520);
            assert_eq!(press(who, START).0, START, "{who}");
            put(56, LISTENS_BIT);
            assert_eq!(press(who, START), (START, NAV_MENU), "{who}");
            assert_eq!(press(who, 0), (0, 0), "{who}");
            // No menu that listens (an older mod, `own_menu = false`), or no headset to tell it.
            put(56, 0);
            assert_eq!(press(who, START).0, START, "{who}");
            press(who, 0);
            put(56, LISTENS_BIT);
            shared().nav_asked = quiet();
            assert_eq!(press(who, START).0, START, "{who}");
            press(who, 0);
            set(None, false);
            put_for_test(None, 0);
        }
        put(56, 0);
        read();
        {
            let mut s = shared();
            (s.menu_at, s.own_packets) = (None, false);
            (s.button, s.button_hands) = (MenuPress::BUTTON, MenuPress::BUTTON);
        }
        crate::shm::game_block_for_test(false);
        ORIG_GET.store(0, Ordering::SeqCst);
    }

    #[test]
    fn the_networks_pad_is_a_real_pad() {
        let _one = alone();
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
        assert_eq!(menu_nav(), NAV_BOTH | NAV_SELECT | NAV_UP | NAV_DPAD);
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
        assert_eq!(menu_nav(), NAV_DPAD);
        put_for_test(Some(net), 10_000);
        assert_eq!(read().0, NONE);
        put_for_test(None, 0);
        assert_eq!(read().0, NONE);
        ORIG_GET.store(0, Ordering::SeqCst);
    }
}
