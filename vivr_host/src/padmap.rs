//! From the two Touch controllers to an Xbox pad (no Windows, no OpenXR here: plain numbers).
//!
//! The Touch pair has every analog control of an Xbox pad but fewer buttons: no direction pad
//! and one menu button instead of two. The layout:
//!
//! | Xbox pad            | Touch                                                    |
//! |---------------------|----------------------------------------------------------|
//! | left / right stick  | left / right stick                                       |
//! | LT / RT             | left / right trigger                                     |
//! | LB / RB             | left / right grip                                        |
//! | A B / X Y           | A B (right hand) / X Y (left hand)                       |
//! | L3                  | press the left stick                                     |
//! | R3                  | press the right stick briefly and let go                 |
//! | Start (Menu)        | the left hand's menu button                              |
//! | direction pad       | press the right stick and tilt it                        |
//! | LB / RB for sure    | hold the right stick pressed and press that grip         |
//! | Back (View)         | hold the right stick pressed and press the menu button   |
//!
//! B also sets [`Pad::focus`]: on foot pad.rs makes it the game's L3+R3 (bullet time) instead of
//! B (crouch, which in VR is the body's own). B with the right stick held is nothing (0.5.40).
//!
//! The right stick's press is the "shift" of this layout: while it is held its own tilt is the
//! direction pad (0.5.40; it does not turn the view, and the left stick goes on walking or
//! driving), a grip pressed then is LB or RB whatever pad.rs keeps for the mod ([`Pad::chord`]),
//! and only a short press with nothing else is passed on as R3, when it is let go. While that LB
//! (the weapon wheel) is held the right stick is the stick again: it picks in the wheel.
//!
//! The Steam Frame controllers (`frame_controller` in the settings, xr_input.rs) have the buttons
//! the Touch pair lacks, and those go straight to the pad. All of the above stays as it is:
//!
//! | Xbox pad            | Steam Frame                                              |
//! |---------------------|----------------------------------------------------------|
//! | direction pad       | the left hand's direction pad                            |
//! | LB / RB             | the bumpers (always the game's; the grips are as above)  |
//! | Back (View)         | the left hand's View button                              |
//! | Start (Menu)        | the right hand's Menu button                             |
//! | A B X Y             | all four on the right hand                               |
//!
//! The Steam Frame controllers have every control of a pad, so theirs is another layout
//! ([`Mapper::map_frame`]) with none of the above: every control is the pad's control of the same
//! name (the right stick's press is R3, the bumpers LB / RB), and the grips are only ever the
//! hands' (holsters, things to take, the steering wheel).

pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const START: u16 = 0x0010;
pub const BACK: u16 = 0x0020;
pub const LEFT_THUMB: u16 = 0x0040;
pub const RIGHT_THUMB: u16 = 0x0080;
pub const LEFT_SHOULDER: u16 = 0x0100;
pub const RIGHT_SHOULDER: u16 = 0x0200;
pub const A: u16 = 0x1000;
pub const B: u16 = 0x2000;
pub const X: u16 = 0x4000;
pub const Y: u16 = 0x8000;

/// A grip counts as pressed from here, and as let go below [`GRIP_OFF`].
const GRIP_ON: f32 = 0.6;
const GRIP_OFF: f32 = 0.4;
/// The left stick counts as a direction of the direction pad from here (and no longer below
/// [`DPAD_OFF`]), while the shift is held.
const DPAD_ON: f32 = 0.55;
const DPAD_OFF: f32 = 0.35;
/// A press of the right stick shorter than this, with nothing else, is an R3 press.
const TAP_MS: u64 = 400;
/// How long that R3 press lasts for the game.
const PULSE_MS: u64 = 150;

/// What the two controllers say at one moment. Sticks: x to the right, y forward, -1 to 1.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Touch {
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_grip: f32,
    pub right_grip: f32,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub menu: bool,
    pub left_click: bool,
    pub right_click: bool,
    /// The left hand is free (pad.rs): its grip held on opens the weapon wheel.
    pub left_free: bool,
    /// That hand is, or was a moment ago, at the belt a magazine is taken from.
    pub at_belt: bool,
    /// Per hand (left, right) the VRH1 buttons' bits (see shm.rs `BTN_*`): pressed and touched.
    pub buttons: [u32; 2],
    /// A real direction pad (Steam Frame, left hand), as the pad's `DPAD_*` bits. 0 on Touch.
    pub dpad: u16,
    /// A real View button (Steam Frame, left hand): the pad's Back. Never on Touch.
    pub view: bool,
    /// Per hand (left, right) a real bumper (Steam Frame): the pad's LB / RB. Never on Touch.
    pub bumpers: [bool; 2],
    /// The Steam Frame controllers' own layout is the one in use (xr_input.rs).
    pub frame: bool,
}

/// An Xbox pad as XInput gives it.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Pad {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
    /// The controllers' B pressed without the shift (the right stick held): bullet time on
    /// foot (pad.rs). Not an XInput button: never reaches the game as it is.
    pub focus: bool,
    /// LB / RB pressed as a grip with the right stick held: the game's, never the mod's.
    pub chord: u16,
    /// LB / RB pressed on a controller's own bumper (Steam Frame). Kept apart from `buttons`,
    /// where LB / RB are the grips (hands that close, for the mod and pad.rs): these are only
    /// ever the game's, and pad.rs adds them last.
    pub bumpers: u16,
}

/// In a vehicle (pad.rs, `stick_drive`): the pad the game gets from `merged` (both pads, after
/// the grips the game must not see were taken out), where the controllers' own part `quest`
/// drives with the left stick and the left hand holds the gun. A real pad's (`real`) own
/// buttons, triggers and stick are left as they are.
///
/// `wheel` (0.5.41, wheel.rs): the push of the steering wheel held by hand. The stick is the pedals
/// then, and steers only by what it is pushed more to a side than ahead or back, when that is
/// further than the wheel is turned.
pub fn drive(merged: Pad, quest: Pad, real: Pad, wheel: Option<i16>) -> Pad {
    let mut out = merged;
    // The left stick's ahead and back are the pedals; the stick itself only steers.
    let pedal = |v: i32| -> u8 { ((v * 255) / 32767).clamp(0, 255) as u8 };
    // With the gun in the left hand (its grip held) the right stick, the wheel hand's, drives too
    // (the one pushed further), so the thumb does not move the aim; it does not turn the view then.
    let gun = quest.buttons & LEFT_SHOULDER != 0;
    let (lx, ly) = if gun {
        (out.rx, out.ry) = (real.rx, real.ry);
        further((quest.lx, quest.ly), (quest.rx, quest.ry))
    } else {
        (quest.lx, quest.ly)
    };
    let y = i32::from(ly);
    let lx = match wheel {
        Some(push) => {
            let x = i32::from(lx);
            let past = (x.abs() - y.abs()).max(0);
            if past > i32::from(push).abs() {
                (past * x.signum()) as i16
            } else {
                push
            }
        }
        None => lx,
    };
    out.rt = real.rt.max(pedal(y));
    out.lt = real.lt.max(pedal(-y));
    out.ly = real.ly;
    out.lx = if i32::from(lx).abs() >= i32::from(real.lx).abs() {
        lx
    } else {
        real.lx
    };
    // The grips and the triggers of the controllers.
    // (0.5.29) The game holds the gun in the left hand (the window's), so that controller shoots
    // and the right one, at the wheel, has the handbrake (A; it was RB before, which shoots).
    // The left grip is the mod's (it takes the gun in the hand, holster.rs): LB, the game's aim,
    // keeps the game from shooting while it is held.
    let fire = quest.lt > 128;
    let handbrake = quest.rt > 128;
    let shoulders = LEFT_SHOULDER | RIGHT_SHOULDER;
    out.buttons = (out.buttons & !shoulders) | (real.buttons & shoulders);
    if fire {
        out.buttons |= RIGHT_SHOULDER;
    }
    if handbrake {
        out.buttons |= A;
    }
    out
}

/// (Steam Frame layout) The left stick's sideways push with the steering wheel held by hand
/// (wheel.rs): the wheel's turn, unless the stick itself is pushed further to that side or the other.
pub fn steer(stick: i16, wheel: i16) -> i16 {
    if i32::from(stick).abs() > i32::from(wheel).abs() {
        stick
    } else {
        wheel
    }
}

/// (`steer_calm`) The stick's steering made gentler: a curve that keeps small pushes small, and a
/// limit on how fast the wheel goes out; back to the middle it goes twice as fast. All the way
/// pushed it still gets all the way.
#[derive(Clone, Copy, Debug, Default)]
pub struct SteerCalm {
    at: f32,
}

impl SteerCalm {
    pub const NEW: Self = Self { at: 0.0 };

    /// The curve's share (0: straight) and the speed out (full locks a second) of a level.
    fn level(level: u32) -> Option<(f32, f32)> {
        match level {
            1 => Some((0.35, 6.0)),
            2 => Some((0.6, 3.5)),
            3 => Some((0.75, 2.2)),
            _ => None,
        }
    }

    /// The push for the game, `dt` seconds after the last one.
    pub fn step(&mut self, level: u32, stick: i16, dt: f32) -> i16 {
        let x = (f32::from(stick) / 32767.0).clamp(-1.0, 1.0);
        let Some((share, out)) = Self::level(level) else {
            self.at = x;
            return stick;
        };
        let want = x * (1.0 - share + share * x * x);
        let mut left = dt.clamp(0.0, 0.1);
        // Towards the middle first, when the push is to the other side or smaller.
        let same = want * self.at > 0.0;
        let back = if same { want.abs() } else { 0.0 };
        if self.at.abs() > back {
            let way = self.at.abs() - back;
            let gone = way.min(2.0 * out * left);
            left -= gone / (2.0 * out);
            self.at = (self.at.abs() - gone).copysign(self.at);
        }
        if left > 0.0 && (self.at == 0.0 || want * self.at > 0.0) && want.abs() > self.at.abs() {
            self.at = (self.at.abs() + out * left).min(want.abs()).copysign(want);
        }
        (self.at * 32767.0) as i16
    }
}

/// (0.5.63) The controllers' pad while the left grip is the steering wheel's (wheel.rs): that hand
/// holds no gun, and its trigger does not shoot.
pub fn no_gun(mut quest: Pad) -> Pad {
    quest.buttons &= !LEFT_SHOULDER;
    quest.lt = 0;
    quest
}

/// With the phone out: the direction pad's bit for a stick (only the way it is pushed most);
/// `held` is the bit it gave last (its hysteresis).
pub fn stick_dpad(x: i16, y: i16, held: u16) -> u16 {
    let (ax, ay) = (i32::from(x).abs(), i32::from(y).abs());
    let bit = match (ax > ay, x > 0, y > 0) {
        (true, true, _) => DPAD_RIGHT,
        (true, false, _) => DPAD_LEFT,
        (false, _, true) => DPAD_UP,
        (false, _, false) => DPAD_DOWN,
    };
    let need = if held == bit { DPAD_OFF } else { DPAD_ON };
    if ax.max(ay) as f32 >= need * 32767.0 {
        bit
    } else {
        0
    }
}

/// A real pad's stick as the controllers' are told to the mod (x to the right, y forward, -1 to
/// 1), with the same round dead zone taken out.
pub fn pad_stick(x: i16, y: i16, dead: f32) -> [f32; 2] {
    let (x, y) = stick([f32::from(x) / 32767.0, f32::from(y) / 32767.0], dead);
    [f32::from(x) / 32767.0, f32::from(y) / 32767.0]
}

/// Of the controllers' stick and a real pad's (`None`: none plugged in), the one pushed further:
/// what the mod is told the right stick does in Gamepad mode (xr.rs), where either pad may turn
/// the view.
pub fn either_stick(controllers: [f32; 2], real: Option<[f32; 2]>) -> [f32; 2] {
    let m = |s: [f32; 2]| s[0] * s[0] + s[1] * s[1];
    match real.filter(|r| r.iter().all(|v| v.is_finite())) {
        Some(r) if m(r) > m(controllers) => r,
        _ => controllers,
    }
}

/// What a real pad does in the mod's menu, as the mod is told it (VRH1 flags, bits 22 to 31): the
/// left stick or the direction pad moves, A chooses, B goes back, and both sticks pressed (L3+R3)
/// held on open or close it, as with the controllers.
pub const NAV_UP: u32 = 1 << 22;
pub const NAV_DOWN: u32 = 1 << 23;
pub const NAV_LEFT: u32 = 1 << 24;
pub const NAV_RIGHT: u32 = 1 << 25;
pub const NAV_SELECT: u32 = 1 << 26;
pub const NAV_BACK: u32 = 1 << 27;
pub const NAV_BOTH: u32 = 1 << 28;
/// The left bumper is held: the game's weapon wheel, whose slow clock is no crash (vivr's slowmo.rs).
pub const NAV_LB: u32 = 1 << 29;
/// The Menu button (Start) is held, the controllers' or a real pad's, and opens and closes the menu
/// (`menu_open`; pad.rs `menu_nav` leaves it out when it does not).
pub const NAV_MENU: u32 = 1 << 30;
/// Both sticks pressed do not open the menu (`menu_open = "button"`), whoever presses them.
pub const NAV_NO_STICKS: u32 = 1 << 31;
/// (VRH1 version 2) The Menu button was held for the menu: this host has taken the press from the
/// game, and the mod opens its menu, with no clock of its own. (A bit of the left hand's byte that
/// no hand uses.)
pub const NAV_HELD: u32 = 1 << 7;
/// What is in the player's hands has a direction pad (the Steam Frame's controllers in their own
/// layout, or a real pad with no other controllers in use): the menu can do without the left stick
/// (`menu_walk`, the mod's setting). Also of the left hand's byte; an older host never says it, and
/// then the menu keeps the whole pad as it did.
pub const NAV_DPAD: u32 = 1 << 6;
pub const NAV_MASK: u32 = 0x3FF << 22 | NAV_HELD | NAV_DPAD;
/// The left stick counts as a direction in the menu from here (the mod's own `STICK_ON` for the
/// controllers' stick).
const NAV_STICK_ON: i32 = 32767 * 6 / 10;

/// The `NAV_*` bits of a real pad as XInput gives it (before anything is taken from the game).
pub fn menu_nav(real: Pad) -> u32 {
    let bit = |on: bool, b: u32| if on { b } else { 0 };
    let has = |b: u16| real.buttons & b != 0;
    let (x, y) = (i32::from(real.lx), i32::from(real.ly));
    bit(y > NAV_STICK_ON || has(DPAD_UP), NAV_UP)
        | bit(y < -NAV_STICK_ON || has(DPAD_DOWN), NAV_DOWN)
        | bit(x < -NAV_STICK_ON || has(DPAD_LEFT), NAV_LEFT)
        | bit(x > NAV_STICK_ON || has(DPAD_RIGHT), NAV_RIGHT)
        | bit(has(A), NAV_SELECT)
        | bit(has(B), NAV_BACK)
        | bit(has(LEFT_THUMB) && has(RIGHT_THUMB), NAV_BOTH)
        | bit(has(LEFT_SHOULDER), NAV_LB)
        | bit(has(START), NAV_MENU)
}

/// The Menu button or both sticks held for this long are the menu's. For the button this is the only
/// clock: the mod is told ([`NAV_HELD`]). Both sticks the mod times itself (vivr vrmenu.rs
/// `COMBO_US`; it sees them no sooner than the pad does, so never for a shorter press).
const MENU_HOLD_MS: u64 = 500;
/// The mod is told of a hold for at least this long, also when the button is let go at once: its
/// hook calls stop for a moment now and then.
const MENU_TOLD_MS: u64 = 1000;

/// Whose a press is, besides the game's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Claim {
    #[default]
    No,
    /// The mod's menu was open a moment ago (its count has not moved since): a short press is not
    /// given to the game, and a hold opens the menu again.
    Maybe,
    /// The mod's menu is open and this press closes it, or it is something else's.
    Yes,
}

impl From<bool> for Claim {
    fn from(yes: bool) -> Self {
        if yes {
            Self::Yes
        } else {
            Self::No
        }
    }
}

/// What opens and closes the mod's menu when it is held (`menu_open`): the Menu button (Start), or
/// both sticks pressed, on a real pad or on the controllers. The game (whose pause menu and bullet
/// time they are) must not see that hold. So it sees nothing of it while it lasts; a press shorter
/// than [`MENU_HOLD_MS`] is given to the game when it ends, for [`PULSE_MS`] (pause and bullet time
/// still work, a moment later); a longer one is the menu's alone. A stick still pressed after the
/// other was let go stays hidden until it is let go too. One stick alone is never held back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuPress {
    /// The buttons that make it, all held together.
    of: u16,
    /// Since when they are held (`None`: they are not).
    since: Option<u64>,
    /// They were held and one of them is still pressed.
    taken: bool,
    /// This press was something else's at some moment: short or not, it is not given to the game.
    claimed: bool,
    maybe: bool,
    /// It began when the mod was not there, or in the game's own menu: the game's, as it is, until
    /// it is let go.
    passed: bool,
    /// When the last press became a hold for the menu (the Menu button only).
    decided: Option<u64>,
    pulse_until: u64,
}

impl MenuPress {
    pub const STICKS: Self = Self::of(LEFT_THUMB | RIGHT_THUMB);
    pub const BUTTON: Self = Self::of(START);

    const fn of(buttons: u16) -> Self {
        Self {
            of: buttons,
            since: None,
            taken: false,
            claimed: false,
            maybe: false,
            passed: false,
            decided: None,
            pulse_until: 0,
        }
    }

    /// The pad's `buttons` as the game is to see them at `now_ms` (any clock that only goes
    /// forward). `on`: the mod is there to open its menu by this. Only the start of a press asks
    /// for it: a press is the game's or is kept from it, all of it, whatever stops meanwhile.
    /// `claimed`: the press is not the game's now (the mod's menu is open).
    pub fn step(&mut self, buttons: u16, on: bool, claimed: impl Into<Claim>, now_ms: u64) -> u16 {
        let claimed = claimed.into();
        let pressed = buttons & self.of;
        if pressed == self.of && !self.passed {
            if self.since.is_none() {
                if on {
                    // (The menu is about to open for the last hold: no pause over it.)
                    let soon = self.told(now_ms);
                    self.since = Some(now_ms);
                    (self.taken, self.claimed, self.maybe) = (true, false, soon);
                    self.decided = None;
                } else {
                    (self.passed, self.decided) = (true, None);
                }
            }
            self.claimed |= claimed == Claim::Yes;
            self.maybe |= claimed == Claim::Maybe;
            if self.timed_here() && self.decided.is_none() && !self.claimed && self.held_on(now_ms)
            {
                self.decided = Some(now_ms);
            }
        } else if pressed != self.of {
            if let Some(since) = self.since.take() {
                // The button: held to the end of its time as this read saw it, or a short press,
                // and nothing between the two. The sticks' hold the mod has timed itself.
                let long = if self.timed_here() {
                    self.decided.is_some()
                } else {
                    now_ms.saturating_sub(since) >= MENU_HOLD_MS
                };
                if !long && !self.claimed && !self.maybe && claimed == Claim::No {
                    self.pulse_until = now_ms + PULSE_MS;
                }
            }
            if pressed == 0 {
                (self.taken, self.passed) = (false, false);
            }
        }
        let mut out = buttons;
        if self.taken {
            out &= !self.of;
        }
        if now_ms < self.pulse_until {
            out |= self.of;
        }
        out
    }

    /// The Menu button's hold is decided here, and the mod told; the sticks' is not.
    fn timed_here(&self) -> bool {
        self.of == START
    }

    /// The mod is to open its menu: the press was held for it ([`NAV_HELD`]).
    pub fn told(&self, now_ms: u64) -> bool {
        self.decided
            .is_some_and(|at| self.since.is_some() || now_ms.saturating_sub(at) < MENU_TOLD_MS)
    }

    /// Held for longer than a short press: the hold is the menu's.
    pub fn held_on(&self, now_ms: u64) -> bool {
        self.since
            .is_some_and(|since| now_ms.saturating_sub(since) >= MENU_HOLD_MS)
    }
}

/// (Run 39: "i just had a random crouch", with no B and no stick's click of the controllers near
/// it.) The last changes of the buttons the game was given, whoever pressed them (the
/// controllers in either layout, a real pad, the mod's own asks), for one line of the log when
/// the mod says the game has the player crouched. Kept in place: nothing is made or written
/// while the pad is read.
pub const GIVEN_KEPT: usize = 12;

#[derive(Clone, Copy, Debug)]
pub struct Given {
    last: u16,
    /// When (ms), the buttons that went down and those that went up; `next` is the oldest.
    changes: [(u64, u16, u16); GIVEN_KEPT],
    next: usize,
    count: usize,
}

impl Given {
    pub const NEW: Self = Self {
        last: 0,
        changes: [(0, 0, 0); GIVEN_KEPT],
        next: 0,
        count: 0,
    };

    /// What the game is given at this read.
    pub fn note(&mut self, buttons: u16, now_ms: u64) {
        let changed = buttons ^ self.last;
        if changed == 0 {
            return;
        }
        self.changes[self.next] = (now_ms, buttons & changed, self.last & changed);
        self.next = (self.next + 1) % GIVEN_KEPT;
        self.count = (self.count + 1).min(GIVEN_KEPT);
        self.last = buttons;
    }

    /// For the log (not while nothing happens: it makes a text): the changes, oldest first,
    /// each with how long before `now_ms` it was, and what is down now.
    pub fn line(&self, now_ms: u64) -> String {
        let mut text = String::new();
        for i in 0..self.count {
            let (at, down, up) =
                self.changes[(self.next + GIVEN_KEPT - self.count + i) % GIVEN_KEPT];
            if !text.is_empty() {
                text += ", ";
            }
            text += &format!("{:.1} s before:", now_ms.saturating_sub(at) as f32 / 1000.0);
            if down != 0 {
                text += &format!(" {} down", button_names(down));
            }
            if up != 0 {
                text += &format!(" {} up", button_names(up));
            }
        }
        if text.is_empty() {
            text += "no button has changed yet";
        }
        text + &format!("; down now: {}", button_names(self.last))
    }
}

/// The names of the pad's buttons in `bits`, for the log.
pub fn button_names(bits: u16) -> String {
    const NAMES: [(u16, &str); 14] = [
        (A, "A"),
        (B, "B"),
        (X, "X"),
        (Y, "Y"),
        (LEFT_SHOULDER, "LB"),
        (RIGHT_SHOULDER, "RB"),
        (LEFT_THUMB, "L3"),
        (RIGHT_THUMB, "R3"),
        (DPAD_UP, "pad-up"),
        (DPAD_DOWN, "pad-down"),
        (DPAD_LEFT, "pad-left"),
        (DPAD_RIGHT, "pad-right"),
        (START, "Start"),
        (BACK, "Back"),
    ];
    let mut text = String::new();
    for (bit, name) in NAMES {
        if bits & bit != 0 {
            if !text.is_empty() {
                text += "+";
            }
            text += name;
        }
    }
    if text.is_empty() {
        text += "nothing";
    }
    text
}

/// The buttons the mod's menu is worked with, and that do something in the game at once: A and B
/// (select and back; B is the game's crouch), and the sticks' clicks (both open and close the
/// menu; together they are the game's bullet time).
pub const MENU_KEPT: u16 = A | B | LEFT_THUMB | RIGHT_THUMB;
/// The menu's buttons while the game has the rest of the pad (`menu_walk`): what moves in it,
/// chooses and goes back; and the game's own pause and map, which would come up under it. (Both
/// sticks' clicks are [`MenuPress`]'s, one alone is the game's.)
pub const WALK_KEPT: u16 = A | B | DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT | START | BACK;
/// One of them pressed within this long (ms) after the menu closed is still the menu's: one
/// press too many when backing out of it.
pub const MENU_GUARD_MS: u64 = 600;

/// (0.5.124) The mod's menu and the game: a button of [`MENU_KEPT`] that is down when the menu
/// closes (the B that closed it, the sticks' clicks that did), or pressed within
/// [`MENU_GUARD_MS`] after that, stays hidden from the game until it is let go. (Backing out of
/// the menu with B crouched the player.) For the pad as the game gets it, the controllers' and a
/// real one's alike. With `menu_walk` the same goes for [`WALK_KEPT`] ([`MenuGuard::walks`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MenuGuard {
    open: bool,
    /// The buttons that are the menu's, as it was last open.
    of: u16,
    held: u16,
    until: u64,
}

impl MenuGuard {
    pub const NEW: Self = Self {
        open: false,
        of: MENU_KEPT,
        held: 0,
        until: 0,
    };

    /// The menu is open, and the game has the rest of the pad meanwhile, or nothing of it.
    pub fn walks(&mut self, walks: bool) {
        self.of = if walks { WALK_KEPT } else { MENU_KEPT };
    }

    /// The pad's `buttons` as the game is to see them at `now_ms` (any clock that only goes
    /// forward), with the mod's menu open (`menu`) or not.
    pub fn step(&mut self, buttons: u16, menu: bool, now_ms: u64) -> u16 {
        let down = buttons & self.of;
        if menu {
            // (The game gets the pad at rest meanwhile, or the rest of it: pad.rs.)
            self.open = true;
            self.held = down;
            return buttons & !self.of;
        }
        if self.open {
            self.open = false;
            self.until = now_ms + MENU_GUARD_MS;
        }
        // Let go: the game's again. Pressed a moment after the menu closed: still the menu's.
        self.held &= down;
        if now_ms < self.until {
            // (The pause and the map are not pressed by backing out of the menu.)
            self.held |= down & !(START | BACK);
        }
        buttons & !self.held
    }

    /// The buttons kept from the game now.
    pub fn kept(&self) -> u16 {
        self.held
    }

    /// Whether the pad has to go through [`Self::step`] now: the menu was open at the last call,
    /// a button is kept, or one pressed now would be.
    pub fn busy(&self, now_ms: u64) -> bool {
        self.open || self.held != 0 || now_ms < self.until
    }
}

/// Of two sticks, the one pushed further.
fn further(a: (i16, i16), b: (i16, i16)) -> (i16, i16) {
    let m = |s: (i16, i16)| i64::from(s.0).pow(2) + i64::from(s.1).pow(2);
    if m(b) > m(a) {
        b
    } else {
        a
    }
}

impl Pad {
    /// Both pads at once: every button of either, the deeper trigger, the stick pushed further.
    pub fn merged(self, other: Pad) -> Pad {
        let (lx, ly) = further((self.lx, self.ly), (other.lx, other.ly));
        let (rx, ry) = further((self.rx, self.ry), (other.rx, other.ry));
        Pad {
            buttons: self.buttons | other.buttons,
            lt: self.lt.max(other.lt),
            rt: self.rt.max(other.rt),
            lx,
            ly,
            rx,
            ry,
            focus: self.focus || other.focus,
            chord: self.chord | other.chord,
            bumpers: self.bumpers | other.bumpers,
        }
    }
}

fn unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn trigger(v: f32) -> u8 {
    (unit(v).max(0.0) * 255.0).round() as u8
}

/// (`first_shot_fast`, the mod's setting) The right trigger with a gun in the hand, on foot: from a small
/// pull on the game gets a full one. In XInput's counts (0 to 255).
///
/// [`LIGHT_ON`] is a fifth of the way: a finger that only lies on the trigger is taken to stay under a
/// tenth (a guess; the mod's log tells how far it went), and half of a whole quick pull is still saved.
/// [`LIGHT_OFF`] is a tenth: between the two nothing changes, so it does not flutter.
const LIGHT_ON: u8 = 51;
const LIGHT_OFF: u8 = 26;
/// From here on it is a pull as without this (half way), and back under [`HALF_OFF`] it is let go of, as it
/// was before: who taps the trigger without letting it all the way out still fires each time.
const HALF: u8 = 128;
const HALF_OFF: u8 = 115;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LightPull {
    /// The finger is off it, or only lies on it.
    #[default]
    Rest,
    /// Pulled a little: the game has a full pull.
    Light,
    /// Pulled half way or more.
    Deep,
    /// This pull had its shot, or began with no gun to fire: nothing until it is let go of or pulled half way.
    Spent,
}

impl LightPull {
    /// One read of the pad: the trigger as it is, and whether a small pull counts now. What the game gets.
    pub fn step(&mut self, v: u8, wanted: bool) -> u8 {
        *self = match *self {
            _ if v >= HALF => Self::Deep,
            _ if v < LIGHT_OFF => Self::Rest,
            _ if !wanted => Self::Spent,
            Self::Rest if v >= LIGHT_ON => Self::Light,
            Self::Deep if v < HALF_OFF => Self::Spent,
            same => same,
        };
        match *self {
            _ if !wanted => v,
            Self::Light | Self::Deep => u8::MAX,
            Self::Spent => 0,
            Self::Rest => v,
        }
    }
}

/// (`first_shot_fast`) A quick tap of the trigger with a gun in the hand. After a pause the character takes up to
/// 0.28 s to raise the gun (measured: 264 and 276 ms, once 73), and a tap let go of before that gave no shot. So a
/// pull that began is held for the game until the shot, or for [`SHOT_WAIT_MS`]. It ends with the shot: a tap with an
/// automatic weapon is no burst.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tap {
    /// The pull that waits for its shot: since when (ms), and how the mod's word for a shot was then.
    waits: Option<(u64, bool)>,
    was: bool,
    /// Another pull began meanwhile: after the shot the game sees the trigger let go until then (ms), and then it.
    next: bool,
    gap: Option<u64>,
}

const SHOT_WAIT_MS: u64 = 350;
/// Let go for this long between two taps (ms): more than one picture of the game.
const TAP_GAP_MS: u64 = 50;

impl Tap {
    pub const NEW: Self = Self {
        waits: None,
        was: false,
        next: false,
        gap: None,
    };

    /// One read of the pad. `v`: what the game would get; `wanted`: a gun is ready and nothing else has the trigger;
    /// `shot`: changes with each shot. What the game gets.
    pub fn step(&mut self, now_ms: u64, v: u8, wanted: bool, shot: bool) -> u8 {
        let down = v >= HALF;
        let begins = down && !self.was;
        self.was = down;
        if !wanted {
            (self.waits, self.next, self.gap) = (None, false, None);
            return v;
        }
        if let Some(until) = self.gap {
            if now_ms < until {
                return 0;
            }
            (self.gap, self.waits) = (None, Some((now_ms, shot)));
        } else if begins && self.waits.is_some() {
            self.next = true;
        } else if begins {
            self.waits = Some((now_ms, shot));
        }
        if self.next && self.waits.is_some_and(|(_, before)| shot != before) {
            (self.next, self.waits) = (false, None);
            self.gap = Some(now_ms + TAP_GAP_MS);
            return 0;
        }
        match self.waits {
            Some((since, before))
                if shot == before && now_ms.saturating_sub(since) < SHOT_WAIT_MS =>
            {
                u8::MAX
            }
            _ => {
                (self.waits, self.next) = (None, false);
                v
            }
        }
    }
}

/// A stick as XInput counts it, with a round dead zone of `dead` taken out of the middle (what
/// is left is stretched over the whole range, so there is no jump at its edge).
fn stick(v: [f32; 2], dead: f32) -> (i16, i16) {
    let (x, y) = (unit(v[0]), unit(v[1]));
    let len = (x * x + y * y).sqrt();
    let dead = dead.clamp(0.0, 0.9);
    if len <= dead || len <= f32::EPSILON {
        return (0, 0);
    }
    let scale = ((len - dead) / (1.0 - dead)).min(1.0) / len;
    let to = |v: f32| (v * scale * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
    (to(x), to(y))
}

/// An angle (radians) wrapped to [-pi, pi].
pub fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut d = a % tau;
    if d > std::f32::consts::PI {
        d -= tau;
    } else if d < -std::f32::consts::PI {
        d += tau;
    }
    d
}

/// The turn from the head's heading to the hand's (radians, positive to the left seen from
/// above, as OpenXR turns about +Y), wrapped to [-pi, pi].
pub fn hand_turn(hand_yaw: f32, head_yaw: f32) -> f32 {
    wrap_angle(hand_yaw - head_yaw)
}

/// A stick (x to the right, y forward) turned by `d` (positive: to the left): pushed forward with
/// the hand turned 90 degrees to the left of the head, it points to the left.
pub fn turn_stick(x: i16, y: i16, d: f32) -> (i16, i16) {
    if !d.is_finite() {
        return (x, y);
    }
    let (s, c) = d.sin_cos();
    let (fx, fy) = (f32::from(x), f32::from(y));
    let to = |v: f32| v.round().clamp(-32767.0, 32767.0) as i16;
    (to(fx * c - fy * s), to(fx * s + fy * c))
}

/// The left grip held this long by a free hand opens the weapon wheel.
const WHEEL_MS: u64 = 250;
/// And this long at the belt with a gun in the other hand: it may be closing on a magazine.
const WHEEL_BELT_MS: u64 = 800;

/// The game's markers and its weapon wheel blur the picture, and for a moment after they were let go
/// too (seen: up to 450 ms).
const BLUR_FADE_MS: u64 = 600;

/// What is remembered from one moment to the next.
#[derive(Default)]
pub struct Mapper {
    lb: bool,
    rb: bool,
    /// Per grip (left, right): it was pressed with the right stick held, and still is.
    taken: [bool; 2],
    /// Since when the left grip is closed by a hand that was free all the time (milliseconds).
    held_since: Option<u64>,
    /// The direction the right stick gives while pressed.
    dpad: u16,
    /// The right stick gave a direction and has not come back to the middle yet: it turns nothing.
    away: bool,
    /// The right stick is not the view's now.
    stick_taken: bool,
    /// Since when the right stick is pressed (milliseconds).
    shift_since: Option<u64>,
    /// Something else was done while it was pressed: letting go is then no R3 press.
    chord: bool,
    /// (0.5.82) The right trigger was pulled with down held on the direction pad: it is R3 there
    /// ("Set destination" at the marker looked at), and no trigger until it is let go.
    pick: bool,
    rt_was: bool,
    /// The R3 press of a short press lasts until then.
    pulse_until: u64,
    /// (0.5.99) The game's markers or its wheel were asked for: its picture may be blurred until then.
    blur_until: u64,
    /// The real direction pad (Steam Frame) as it was last given.
    real_dpad: u16,
    /// The left bumper (Steam Frame) is held: LB, the weapon wheel, as `taken[0]` is for the grip.
    bumper_wheel: bool,
    /// Down is the mod's menu's now (pad.rs `down_is_menus`): no markers come of it.
    pub down_is_menus: bool,
}

impl Mapper {
    /// The pad for what the controllers say at `now_ms` (any clock that only goes forward).
    pub fn map(&mut self, t: &Touch, now_ms: u64, dead_zone: f32) -> Pad {
        let mut buttons = 0u16;
        let mut set = |on: bool, bit: u16| {
            if on {
                buttons |= bit;
            }
        };
        set(t.a, A);
        set(t.b && !t.right_click, B);
        set(t.x, X);
        set(t.y, Y);
        set(t.left_click, LEFT_THUMB);

        let was = [self.lb, self.rb];
        let had_wheel = self.taken[0] || self.bumper_wheel;
        self.bumper_wheel = t.bumpers[0];
        self.lb = unit(t.left_grip) >= if self.lb { GRIP_OFF } else { GRIP_ON };
        self.rb = unit(t.right_grip) >= if self.rb { GRIP_OFF } else { GRIP_ON };
        for (k, down) in [self.lb, self.rb].into_iter().enumerate() {
            let new = down && !was[k] && t.right_click;
            self.taken[k] = down && (self.taken[k] || new);
        }
        // (0.5.48) The left grip held on with a free hand: the weapon wheel, as LB on a pad.
        self.held_since = match self.held_since {
            _ if !self.lb || !t.left_free || self.taken[0] => None,
            None if !was[0] => Some(now_ms),
            since => since,
        };
        if self.held_since.is_some_and(|since| {
            now_ms.saturating_sub(since) >= if t.at_belt { WHEEL_BELT_MS } else { WHEEL_MS }
        }) {
            (self.taken[0], self.held_since) = (true, None);
        }
        let mut chorded = self.taken != [false; 2];
        set(self.lb, LEFT_SHOULDER);
        set(self.rb, RIGHT_SHOULDER);

        let (lx, ly) = stick(t.left_stick, dead_zone);
        let (mut rx, mut ry) = stick(t.right_stick, dead_zone);
        let (tilt_x, tilt_y) = stick(t.right_stick, 0.0);
        let wheel = self.taken[0] || self.bumper_wheel;

        if t.right_click {
            self.shift_since.get_or_insert(now_ms);
            self.dpad = if wheel {
                0
            } else {
                stick_dpad(tilt_x, tilt_y, self.dpad)
            };
            self.away |= self.dpad != 0;
            set(t.menu, BACK);
            chorded |= self.dpad != 0 || t.menu || t.b;
            self.chord |= chorded;
            buttons |= self.dpad;
        } else {
            if let Some(since) = self.shift_since.take() {
                if !self.chord && now_ms.saturating_sub(since) < TAP_MS {
                    self.pulse_until = now_ms + PULSE_MS;
                }
            }
            self.chord = false;
            self.dpad = 0;
            set(t.menu, START);
        }
        // A real direction pad and View button (Steam Frame): the pad's own, with or without the
        // shift.
        self.real_dpad = t.dpad & (DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT);
        buttons |= self.real_dpad;
        if t.view {
            buttons |= BACK;
        }
        let middle =
            i32::from(tilt_x).abs().max(i32::from(tilt_y).abs()) as f32 <= DPAD_OFF * 32767.0;
        // The stick that picked in the wheel turns nothing until it is back in the middle.
        self.away |= had_wheel && !wheel;
        self.away &= !middle || t.right_click;
        self.stick_taken = !wheel && (t.right_click || self.away);
        if self.stick_taken {
            (rx, ry) = (0, 0);
        }
        if now_ms < self.pulse_until {
            buttons |= RIGHT_THUMB;
        }
        let pulled = unit(t.right_trigger) >= if self.rt_was { GRIP_OFF } else { GRIP_ON };
        self.pick = pulled && (self.pick || !self.rt_was && self.map_held());
        self.rt_was = pulled;
        if self.pick && self.map_held() {
            buttons |= RIGHT_THUMB;
        }
        if self.map_held() || wheel {
            self.blur_until = now_ms + BLUR_FADE_MS;
        }

        Pad {
            buttons,
            lt: trigger(t.left_trigger),
            rt: if self.pick {
                0
            } else {
                trigger(t.right_trigger)
            },
            lx,
            ly,
            rx,
            ry,
            focus: t.b && !t.right_click,
            chord: if self.taken[0] { LEFT_SHOULDER } else { 0 }
                | if self.taken[1] { RIGHT_SHOULDER } else { 0 },
            bumpers: if t.bumpers[0] { LEFT_SHOULDER } else { 0 }
                | if t.bumpers[1] { RIGHT_SHOULDER } else { 0 },
        }
    }

    /// The Steam Frame controllers' layout (`Touch::frame`): the pad with every control as its
    /// own name says, as on an Xbox pad in the hands. No shift on the right stick (its press is R3
    /// for as long as it is held), B is B, LB / RB are the bumpers. The grips are not the game's
    /// at all: they are the hands that close, for the mod (holsters, things to take) and for the
    /// steering wheel (wheel.rs).
    pub fn map_frame(&mut self, t: &Touch, now_ms: u64, dead_zone: f32) -> Pad {
        let (lb, rb) = (t.bumpers[0], t.bumpers[1]);
        let real_dpad = t.dpad & (DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT);
        // Nothing of the other layout is left half done, and what the mod is told (the weapon
        // wheel is open, down is held on the direction pad) is said by the buttons themselves.
        *self = Mapper {
            lb,
            rb,
            real_dpad,
            bumper_wheel: lb,
            blur_until: self.blur_until,
            down_is_menus: self.down_is_menus,
            ..Mapper::default()
        };
        if self.map_held() || lb {
            self.blur_until = now_ms + BLUR_FADE_MS;
        }
        let mut buttons = real_dpad;
        for (on, bit) in [
            (t.a, A),
            (t.b, B),
            (t.x, X),
            (t.y, Y),
            (t.left_click, LEFT_THUMB),
            (t.right_click, RIGHT_THUMB),
            (t.menu, START),
            (t.view, BACK),
            (lb, LEFT_SHOULDER),
            (rb, RIGHT_SHOULDER),
        ] {
            if on {
                buttons |= bit;
            }
        }
        let (lx, ly) = stick(t.left_stick, dead_zone);
        let (rx, ry) = stick(t.right_stick, dead_zone);
        Pad {
            buttons,
            lt: trigger(t.left_trigger),
            rt: trigger(t.right_trigger),
            lx,
            ly,
            rx,
            ry,
            focus: false,
            chord: 0,
            bumpers: 0,
        }
    }

    /// LB is held for the game as the weapon wheel's button: the left grip taken for it, or the
    /// left bumper (Steam Frame).
    pub fn wheel_held(&self) -> bool {
        self.taken[0] || self.bumper_wheel
    }

    /// Per hand (left, right): its grip is LB or RB for the game now, not a hand that closes.
    pub fn grips_taken(&self) -> [bool; 2] {
        self.taken
    }

    /// The right stick is the direction pad (or on its way back): it does not turn the view.
    pub fn stick_taken(&self) -> bool {
        self.stick_taken
    }

    /// (0.5.82) Down is held on the direction pad: the radar, or held on, the markers in the world.
    pub fn map_held(&self) -> bool {
        !self.down_is_menus && (self.dpad == DPAD_DOWN || self.real_dpad == DPAD_DOWN)
    }

    /// (0.5.99) The markers are in the world (or, 0.5.101, the weapon wheel is open), or were a moment
    /// ago: the game blurs what it draws behind them, the gun past its own edge too.
    pub fn scene_blurs(&self, now_ms: u64) -> bool {
        now_ms < self.blur_until
    }
}

/// (0.5.40) The game's menu is open: the grips are LB and RB (its tabs), but not one that was
/// already closed as it opened (a gun held). `held` remembers those; what to keep back.
pub fn menu_grips(held: &mut Option<u16>, paused: bool, buttons: u16) -> u16 {
    let grips = buttons & (LEFT_SHOULDER | RIGHT_SHOULDER);
    if !paused {
        *held = None;
        return 0;
    }
    let left = held.unwrap_or(grips) & grips;
    *held = Some(left);
    left
}

#[cfg(test)]
mod given_tests {
    use super::*;

    #[test]
    fn the_last_changes_of_the_buttons_are_told_oldest_first() {
        let mut g = Given::NEW;
        assert_eq!(
            g.line(5_000),
            "no button has changed yet; down now: nothing"
        );
        // The same buttons read again are no change.
        for now in [1_000, 1_010, 1_020] {
            g.note(LEFT_THUMB | RIGHT_THUMB, now);
        }
        g.note(RIGHT_THUMB, 1_100);
        g.note(B | DPAD_DOWN, 3_000);
        assert_eq!(
            g.line(5_000),
            "4.0 s before: L3+R3 down, 3.9 s before: L3 up, 2.0 s before: B+pad-down down R3 up; down now: B+pad-down"
        );
        // Only the last twelve are kept.
        for i in 0..40u64 {
            g.note(if i % 2 == 0 { A } else { 0 }, 10_000 + i * 100);
        }
        let line = g.line(14_000);
        assert_eq!(line.matches(" s before:").count(), GIVEN_KEPT);
        assert!(
            line.starts_with("1.2 s before: A down, 1.1 s before: A up, "),
            "{line}"
        );
        assert!(
            line.ends_with("0.1 s before: A up; down now: nothing"),
            "{line}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEAD: f32 = 0.1;

    #[test]
    fn a_real_pads_stick_is_told_like_the_controllers() {
        // At rest, and within the dead zone: nothing.
        assert_eq!(pad_stick(0, 0, DEAD), [0.0, 0.0]);
        assert_eq!(pad_stick(2000, -1500, DEAD), [0.0, 0.0]);
        // Pushed all the way, either way.
        let [x, y] = pad_stick(32767, 0, DEAD);
        assert!((x - 1.0).abs() < 1e-3 && y == 0.0, "{x} {y}");
        let [x, _] = pad_stick(i16::MIN, 0, DEAD);
        assert!((x + 1.0).abs() < 1e-3, "{x}");
        // The one pushed further counts; no real pad, or one that reads badly, changes nothing.
        assert_eq!(either_stick([0.2, 0.0], Some([-0.9, 0.1])), [-0.9, 0.1]);
        assert_eq!(either_stick([0.8, 0.0], Some([0.1, 0.1])), [0.8, 0.0]);
        assert_eq!(either_stick([0.3, 0.0], None), [0.3, 0.0]);
        assert_eq!(either_stick([0.3, 0.0], Some([f32::NAN, 1.0])), [0.3, 0.0]);
    }

    #[test]
    fn plain_controls_map_one_to_one() {
        let mut m = Mapper::default();
        let t = Touch {
            left_stick: [0.0, 1.0],
            right_stick: [-1.0, 0.0],
            left_trigger: 1.0,
            right_trigger: 0.5,
            a: true,
            y: true,
            menu: true,
            left_click: true,
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        assert_eq!(p.buttons, A | Y | START | LEFT_THUMB);
        assert_eq!((p.lx, p.ly), (0, 32767));
        assert_eq!((p.rx, p.ry), (-32767, 0));
        assert_eq!((p.lt, p.rt), (255, 128));
    }

    #[test]
    fn the_phones_stick_is_one_direction_at_a_time() {
        assert_eq!(stick_dpad(0, 0, 0), 0);
        assert_eq!(stick_dpad(32767, 9000, 0), DPAD_RIGHT);
        assert_eq!(stick_dpad(-32767, 9000, 0), DPAD_LEFT);
        assert_eq!(stick_dpad(20000, 32767, 0), DPAD_UP);
        assert_eq!(stick_dpad(0, i16::MIN, 0), DPAD_DOWN);
        // It takes a clear push, and holds a little below it.
        let between = ((DPAD_ON + DPAD_OFF) * 0.5 * 32767.0) as i16;
        assert_eq!(stick_dpad(0, between, 0), 0);
        assert_eq!(stick_dpad(0, between, DPAD_UP), DPAD_UP);
    }

    #[test]
    fn dead_zone_and_bad_numbers() {
        assert_eq!(stick([0.05, -0.05], DEAD), (0, 0));
        assert_eq!(stick([f32::NAN, 0.0], DEAD), (0, 0));
        assert_eq!(stick([2.0, 0.0], DEAD), (32767, 0));
        // Just past the dead zone: small, no jump.
        let (x, _) = stick([0.11, 0.0], DEAD);
        assert!(x > 0 && x < 1000, "{x}");
        // A diagonal pushed to the corner does not overflow.
        let (x, y) = stick([1.0, 1.0], DEAD);
        assert!(x > 20000 && y > 20000, "{x} {y}");
        assert_eq!(trigger(f32::NAN), 0);
        assert_eq!(trigger(-1.0), 0);
    }

    #[test]
    fn grips_have_hysteresis() {
        let mut m = Mapper::default();
        let grip = |m: &mut Mapper, v: f32| {
            m.map(
                &Touch {
                    left_grip: v,
                    ..Touch::default()
                },
                0,
                DEAD,
            )
            .buttons
                & LEFT_SHOULDER
                != 0
        };
        assert!(!grip(&mut m, 0.5));
        assert!(grip(&mut m, 0.7));
        assert!(grip(&mut m, 0.5));
        assert!(!grip(&mut m, 0.3));
    }

    #[test]
    fn short_press_of_the_right_stick_is_r3_when_let_go() {
        let mut m = Mapper::default();
        let down = Touch {
            right_click: true,
            ..Touch::default()
        };
        let up = Touch::default();
        assert_eq!(m.map(&down, 1000, DEAD).buttons, 0);
        assert_eq!(m.map(&down, 1100, DEAD).buttons, 0);
        assert_eq!(m.map(&up, 1200, DEAD).buttons, RIGHT_THUMB);
        assert_eq!(m.map(&up, 1300, DEAD).buttons, RIGHT_THUMB);
        assert_eq!(m.map(&up, 1351, DEAD).buttons, 0);
    }

    #[test]
    fn long_press_alone_is_nothing() {
        let mut m = Mapper::default();
        let down = Touch {
            right_click: true,
            ..Touch::default()
        };
        m.map(&down, 0, DEAD);
        assert_eq!(m.map(&Touch::default(), 500, DEAD).buttons, 0);
    }

    #[test]
    fn the_right_stick_pressed_and_tilted_is_the_direction_pad() {
        let mut m = Mapper::default();
        let hold = |x: f32, y: f32| Touch {
            right_click: true,
            right_stick: [x, y],
            left_stick: [0.0, 1.0],
            ..Touch::default()
        };
        let p = m.map(&hold(0.0, 1.0), 0, DEAD);
        assert_eq!(p.buttons, DPAD_UP);
        // The view does not turn and the player goes on walking.
        assert_eq!((p.rx, p.ry, p.ly), (0, 0, 32767));
        assert!(m.stick_taken());
        // Hysteresis: still up at 0.4, gone at 0.3.
        assert_eq!(m.map(&hold(0.0, 0.4), 10, DEAD).buttons, DPAD_UP);
        assert_eq!(m.map(&hold(0.0, 0.3), 20, DEAD).buttons, 0);
        assert!(!m.map_held());
        assert_eq!(m.map(&hold(0.0, -1.0), 25, DEAD).buttons, DPAD_DOWN);
        assert!(m.map_held());
        assert!(m.scene_blurs(25));
        assert_eq!(m.map(&hold(-1.0, 0.0), 30, DEAD).buttons, DPAD_LEFT);
        assert!(!m.map_held());
        // The blur takes a moment to go.
        assert!(m.scene_blurs(30));
        assert!(!m.scene_blurs(25 + BLUR_FADE_MS));
        // Let go of the press with the stick still tilted: no R3, and the view waits for the middle.
        let up = |x: f32| Touch {
            right_stick: [x, 0.0],
            ..Touch::default()
        };
        let p = m.map(&up(-0.9), 50, DEAD);
        assert_eq!((p.buttons, p.rx), (0, 0));
        m.map(&up(-0.1), 60, DEAD);
        assert!(!m.stick_taken());
        assert_eq!(m.map(&up(-1.0), 70, DEAD).rx, -32767);
    }

    /// The pulls the game counts (from half way on) in a row of trigger places.
    fn pulls(l: &mut LightPull, wanted: bool, way: &[f32]) -> u32 {
        let (mut n, mut was) = (0, false);
        for v in way {
            let now = l.step(trigger(*v), wanted) >= 128;
            n += u32::from(now && !was);
            was = now;
        }
        n
    }

    #[test]
    fn a_small_pull_is_a_full_one_and_one_pull_is_one_shot() {
        let mut l = LightPull::default();
        // A finger that lies on it, and trembles there.
        for v in [0.0, 0.04, 0.09, 0.15, 0.19, 0.12, 0.19, 0.0] {
            assert_eq!(l.step(trigger(v), true), trigger(v));
        }
        // From a fifth on it is full, and stays so down to a tenth.
        assert_eq!(l.step(trigger(0.20), true), 255);
        for v in [0.19, 0.21, 0.12, 0.3, 0.11] {
            assert_eq!(l.step(trigger(v), true), 255, "{v}");
        }
        assert!(l.step(trigger(0.09), true) < 128);
        // All the way in and out, slowly, held and trembling: one.
        let mut way: Vec<f32> = (0..=100).map(|i| i as f32 / 100.0).collect();
        way.extend([0.9, 1.0, 0.6, 0.7]);
        way.extend((0..=100).rev().map(|i| i as f32 / 100.0));
        assert_eq!(pulls(&mut l, true, &way), 1);
        // A light one as well, twice.
        let tap = [0.0, 0.1, 0.22, 0.3, 0.22, 0.15, 0.05];
        assert_eq!(pulls(&mut l, true, &[tap, tap].concat()), 2);
    }

    #[test]
    fn quick_taps_that_do_not_let_go_fire_as_without_it() {
        let mut way = vec![0.0];
        for _ in 0..5 {
            way.extend([0.3, 0.7, 0.95, 0.6, 0.3]);
        }
        for wanted in [false, true] {
            assert_eq!(pulls(&mut LightPull::default(), wanted, &way), 5);
        }
    }

    #[test]
    fn a_tap_is_held_until_its_shot() {
        let mut t = Tap::default();
        assert_eq!(t.step(0, 0, true, false), 0);
        assert_eq!(t.step(10, 255, true, false), 255);
        // Let go of after 50 ms: held on, until the shot.
        for ms in [60, 150, 280] {
            assert_eq!(t.step(ms, 0, true, false), 255, "{ms}");
        }
        assert_eq!(t.step(290, 0, true, true), 0);
        assert_eq!(t.step(300, 0, true, true), 0);
        // The next: no shot comes, so it ends by itself, and does not begin again.
        assert_eq!(t.step(1000, 255, true, true), 255);
        assert_eq!(t.step(1349, 0, true, true), 255);
        assert_eq!(t.step(1350, 0, true, true), 0);
        assert_eq!(t.step(1400, 0, true, true), 0);
        // Held down by the player: as long as it is, whatever is shot.
        for (ms, shot) in [(2000, true), (2100, false), (2200, true), (2900, false)] {
            assert_eq!(t.step(ms, 255, true, shot), 255);
        }
        assert_eq!(t.step(2910, 0, true, false), 0);
    }

    #[test]
    fn two_quick_taps_are_two_shots() {
        let mut t = Tap::default();
        assert_eq!(t.step(0, 255, true, false), 255);
        assert_eq!(t.step(60, 0, true, false), 255);
        // The second one before the first has its shot, and let go of before it too.
        assert_eq!(t.step(150, 255, true, false), 255);
        assert_eq!(t.step(210, 0, true, false), 255);
        // The shot: let go of for the game, then pulled again until the next.
        assert_eq!(t.step(280, 0, true, true), 0);
        assert_eq!(t.step(310, 0, true, true), 0);
        assert_eq!(t.step(330, 0, true, true), 255);
        assert_eq!(t.step(360, 0, true, true), 255);
        assert_eq!(t.step(370, 0, true, false), 0);
        assert_eq!(t.step(900, 0, true, false), 0);
        // One pull held through its shot has no gap in it.
        for (ms, shot) in [(1000, false), (1280, true), (1350, false)] {
            assert_eq!(t.step(ms, 255, true, shot), 255);
        }
    }

    #[test]
    fn a_tap_ends_where_the_trigger_is_something_elses() {
        let mut t = Tap::default();
        assert_eq!(t.step(0, 255, true, false), 255);
        // A menu opens, or the clip is empty: let go of at once, and not taken up again after it.
        assert_eq!(t.step(50, 0, false, false), 0);
        assert_eq!(t.step(60, 0, true, false), 0);
        // One that began before the gun is no new pull.
        assert_eq!(t.step(100, 255, false, false), 255);
        assert_eq!(t.step(110, 255, true, false), 255);
        assert_eq!(t.step(120, 0, true, false), 0);
    }

    #[test]
    fn a_small_pull_from_before_the_gun_does_not_fire_it() {
        let mut l = LightPull::default();
        // No gun yet (or a menu, a vehicle, no round in the chamber): the trigger is as it is.
        for v in [0.0, 0.3, 0.45, 0.3] {
            assert_eq!(l.step(trigger(v), false), trigger(v));
        }
        for v in [0.3, 0.45, 0.15] {
            assert_eq!(l.step(trigger(v), true), 0);
        }
        // Let go of, or pulled half way: a pull again.
        assert_eq!(l.step(trigger(0.05), true), trigger(0.05));
        assert_eq!(l.step(trigger(0.25), true), 255);
        l.step(trigger(0.3), false);
        assert_eq!(l.step(trigger(0.5), true), 255);
        // One held half way from before goes on, as it does without this.
        assert_eq!(l.step(trigger(0.8), false), trigger(0.8));
        assert_eq!(l.step(trigger(0.8), true), 255);
    }

    #[test]
    fn with_the_markers_shown_the_right_trigger_sets_the_destination() {
        let mut m = Mapper::default();
        let t = |down: bool, trigger: f32| Touch {
            right_click: down,
            right_stick: [0.0, if down { -1.0 } else { 0.0 }],
            right_trigger: trigger,
            ..Touch::default()
        };
        assert_eq!(m.map(&t(true, 0.0), 0, DEAD).buttons, DPAD_DOWN);
        let p = m.map(&t(true, 1.0), 900, DEAD);
        assert_eq!((p.buttons, p.rt), (DPAD_DOWN | RIGHT_THUMB, 0));
        // The stick let go first: no shot, and no R3 press either.
        let p = m.map(&t(false, 1.0), 950, DEAD);
        assert_eq!((p.buttons, p.rt), (0, 0));
        assert_eq!(m.map(&t(false, 0.0), 1000, DEAD).rt, 0);
        assert_eq!(m.map(&t(false, 1.0), 1050, DEAD).rt, 255);
        // A trigger already pulled goes on being one.
        let p = m.map(&t(true, 1.0), 1100, DEAD);
        assert_eq!((p.buttons, p.rt), (DPAD_DOWN, 255));
    }

    #[test]
    fn a_grip_with_the_right_stick_pressed_is_the_games() {
        let mut m = Mapper::default();
        let t = Touch {
            right_click: true,
            right_grip: 1.0,
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        assert_eq!((p.buttons, p.chord), (RIGHT_SHOULDER, RIGHT_SHOULDER));
        assert_eq!(m.grips_taken(), [false, true]);
        // Until that grip opens, and no R3 press afterwards.
        let p = m.map(
            &Touch {
                right_grip: 1.0,
                ..Touch::default()
            },
            50,
            DEAD,
        );
        assert_eq!((p.buttons, p.chord), (RIGHT_SHOULDER, RIGHT_SHOULDER));
        let p = m.map(&Touch::default(), 60, DEAD);
        assert_eq!((p.buttons, p.chord), (0, 0));
        // One that was closed before (a gun held with it) stays the mod's.
        let mut m = Mapper::default();
        m.map(
            &Touch {
                right_grip: 1.0,
                ..Touch::default()
            },
            0,
            DEAD,
        );
        assert_eq!(m.map(&t, 10, DEAD).chord, 0);
    }

    #[test]
    fn the_partner_menu_and_its_change_of_character() {
        // Right held on the direction pad opens it, RB with it changes: both at once.
        let mut m = Mapper::default();
        let open = Touch {
            right_click: true,
            right_stick: [1.0, 0.0],
            ..Touch::default()
        };
        assert_eq!(m.map(&open, 0, DEAD).buttons, DPAD_RIGHT);
        let p = m.map(
            &Touch {
                right_grip: 1.0,
                ..open
            },
            500,
            DEAD,
        );
        assert_eq!(
            (p.buttons, p.chord),
            (DPAD_RIGHT | RIGHT_SHOULDER, RIGHT_SHOULDER)
        );
    }

    #[test]
    fn in_the_weapon_wheel_the_right_stick_picks() {
        let mut m = Mapper::default();
        let t = Touch {
            right_click: true,
            left_grip: 1.0,
            right_stick: [1.0, 0.0],
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        assert_eq!((p.buttons, p.rx), (LEFT_SHOULDER, 32767));
        assert!(!m.stick_taken());
        let p = m.map(
            &Touch {
                right_click: false,
                ..t
            },
            500,
            DEAD,
        );
        assert_eq!(
            (p.buttons, p.rx, p.chord),
            (LEFT_SHOULDER, 32767, LEFT_SHOULDER)
        );
        // Let go with the stick still out: the view waits for the middle.
        let out = Touch {
            right_stick: [1.0, 0.0],
            ..Touch::default()
        };
        assert_eq!(m.map(&out, 600, DEAD).rx, 0);
        m.map(&Touch::default(), 610, DEAD);
        assert_eq!(m.map(&out, 620, DEAD).rx, 32767);
    }

    #[test]
    fn the_left_grip_held_opens_the_wheel() {
        let mut m = Mapper::default();
        let t = Touch {
            left_grip: 1.0,
            left_free: true,
            right_stick: [1.0, 0.0],
            ..Touch::default()
        };
        assert_eq!(m.map(&t, 0, DEAD).chord, 0);
        assert_eq!(m.map(&t, 200, DEAD).chord, 0);
        assert!(!m.scene_blurs(200));
        let p = m.map(&t, 260, DEAD);
        assert_eq!((p.rx, p.chord), (32767, LEFT_SHOULDER));
        assert!(m.scene_blurs(260));
        // It stays until the hand opens, free or not.
        assert_eq!(
            m.map(
                &Touch {
                    left_free: false,
                    ..t
                },
                900,
                DEAD
            )
            .chord,
            LEFT_SHOULDER
        );
        assert_eq!(m.map(&Touch::default(), 1000, DEAD).chord, 0);
        assert!(m.scene_blurs(1000) && !m.scene_blurs(900 + BLUR_FADE_MS));
        // Closed on something: never, even once the hand is free again.
        m.map(
            &Touch {
                left_free: false,
                ..t
            },
            2000,
            DEAD,
        );
        assert_eq!(m.map(&t, 2100, DEAD).chord, 0);
        assert_eq!(m.map(&t, 3000, DEAD).chord, 0);
        // At the belt it may be closing on a magazine: later.
        m.map(&Touch::default(), 4000, DEAD);
        let belt = Touch { at_belt: true, ..t };
        m.map(&belt, 4100, DEAD);
        assert_eq!(m.map(&belt, 4800, DEAD).chord, 0);
        assert_eq!(m.map(&belt, 4950, DEAD).chord, LEFT_SHOULDER);
    }

    #[test]
    fn the_grips_are_the_menus_tabs() {
        // A grip closed as the menu opens waits to be pressed again; the other one works.
        let mut held = None;
        assert_eq!(menu_grips(&mut held, false, RIGHT_SHOULDER), 0);
        assert_eq!(menu_grips(&mut held, true, RIGHT_SHOULDER), RIGHT_SHOULDER);
        assert_eq!(
            menu_grips(&mut held, true, RIGHT_SHOULDER | LEFT_SHOULDER),
            RIGHT_SHOULDER
        );
        assert_eq!(menu_grips(&mut held, true, 0), 0);
        assert_eq!(menu_grips(&mut held, true, RIGHT_SHOULDER), 0);
    }

    #[test]
    fn shift_and_menu_is_back() {
        let mut m = Mapper::default();
        let p = m.map(
            &Touch {
                right_click: true,
                menu: true,
                ..Touch::default()
            },
            0,
            DEAD,
        );
        assert_eq!(p.buttons, BACK);
        assert_eq!(m.map(&Touch::default(), 100, DEAD).buttons, 0);
    }

    #[test]
    fn b_alone_is_focus_and_b_with_the_shift_is_nothing() {
        let mut m = Mapper::default();
        let p = m.map(
            &Touch {
                b: true,
                ..Touch::default()
            },
            0,
            DEAD,
        );
        assert_eq!(p.buttons, B);
        assert!(p.focus);
        let p = m.map(
            &Touch {
                b: true,
                right_click: true,
                ..Touch::default()
            },
            10,
            DEAD,
        );
        assert_eq!(p.buttons, 0);
        assert!(!p.focus);
        // Shift + B is a chord: letting go of the stick is no R3 press.
        assert_eq!(m.map(&Touch::default(), 100, DEAD).buttons, 0);
        assert!(!m.map(&Touch::default(), 110, DEAD).focus);
    }

    #[test]
    fn stick_follows_the_left_hand() {
        use std::f32::consts::{FRAC_PI_2, PI};
        // Hand turned 90 degrees to the left of the head, stick forward: the stick points left.
        let d = hand_turn(FRAC_PI_2, 0.0);
        assert_eq!(turn_stick(0, 32767, d), (-32767, 0));
        // To the right: right.
        assert_eq!(turn_stick(0, 32767, hand_turn(-FRAC_PI_2, 0.0)), (32767, 0));
        // Same heading: untouched; behind: reversed.
        assert_eq!(turn_stick(1000, 32767, 0.0), (1000, 32767));
        assert_eq!(turn_stick(0, 32767, PI), (0, -32767));
        // Wrapped across the back: 170 and -170 degrees are 20 degrees apart.
        let w = hand_turn(170f32.to_radians(), -170f32.to_radians());
        assert!((w - (-20f32).to_radians()).abs() < 1e-4, "{w}");
        // A diagonal is held at the stick's edge, not wrapped round.
        let (x, y) = turn_stick(32767, 32767, 0.3);
        assert!(x > 15000 && y == 32767, "{x} {y}");
        assert_eq!(turn_stick(5, 5, f32::NAN), (5, 5));
    }

    #[test]
    fn in_a_vehicle_the_left_stick_drives_and_the_right_hand_shoots() {
        let none = Pad::default();
        // Stick ahead: gas, no brake, the stick's ahead goes nowhere; sideways steers.
        let q = Pad {
            lx: -12000,
            ly: 32767,
            ..none
        };
        let d = drive(q, q, none, None);
        assert_eq!((d.rt, d.lt, d.ly, d.lx), (255, 0, 0, -12000));
        // Half back: brake.
        let q = Pad { ly: -16384, ..none };
        let d = drive(q, q, none, None);
        assert_eq!((d.rt, d.lt), (0, 127));
        // The triggers are not pedals any more: left trigger = RB (shoot), right = A (handbrake).
        let q = Pad { lt: 255, ..none };
        assert_eq!(drive(q, q, none, None).buttons, RIGHT_SHOULDER);
        assert_eq!(drive(q, q, none, None).lt, 0);
        let q = Pad { rt: 255, ..none };
        assert_eq!(drive(q, q, none, None).buttons, A);
        assert_eq!(drive(q, q, none, None).rt, 0);
        // The grips: nothing for the game, alone or with the triggers.
        let q = Pad {
            buttons: RIGHT_SHOULDER,
            ..none
        };
        assert_eq!(drive(q, q, none, None).buttons, 0);
        let q = Pad {
            buttons: RIGHT_SHOULDER,
            rt: 255,
            lt: 255,
            ..none
        };
        assert_eq!(drive(q, q, none, None).buttons, RIGHT_SHOULDER | A);
        // The left grip is nothing; other buttons stay.
        let q = Pad {
            buttons: LEFT_SHOULDER | A,
            ..none
        };
        assert_eq!(drive(q, q, none, None).buttons, A);
        // With the left grip held the right stick drives and does not turn the view.
        let q = Pad {
            buttons: LEFT_SHOULDER,
            rx: 9000,
            ry: 32767,
            ..none
        };
        let d = drive(q, q, none, None);
        assert_eq!((d.rt, d.lt, d.lx, d.rx, d.ry), (255, 0, 9000, 0, 0));
        let q = Pad {
            rx: 9000,
            ry: 32767,
            ..none
        };
        let d = drive(q, q, none, None);
        assert_eq!((d.rt, d.lx, d.rx), (0, 0, 9000));
        // A real pad keeps its own triggers, shoulders and stick.
        let real = Pad {
            buttons: LEFT_SHOULDER,
            lt: 90,
            rt: 200,
            ly: 5000,
            lx: 3000,
            ..none
        };
        let q = Pad { ly: 32767, ..none };
        let d = drive(real.merged(q), q, real, None);
        assert_eq!((d.rt, d.lt, d.ly, d.lx), (255, 90, 5000, 3000));
        assert_eq!(d.buttons, LEFT_SHOULDER);
    }

    #[test]
    fn with_the_wheel_in_the_hands_the_stick_is_the_pedals() {
        let none = Pad::default();
        // The thumb pushes ahead a little askew: gas, and the wheel steers alone.
        let q = Pad {
            lx: 6000,
            ly: 30000,
            ..none
        };
        let d = drive(q, q, none, Some(-2000));
        assert_eq!((d.lx, d.ly, d.lt), (-2000, 0, 0));
        assert!(d.rt > 230);
        assert_eq!(drive(q, q, none, Some(0)).lx, 0);
        // Pushed to a side it steers, further than the wheel is turned.
        let q = Pad { lx: 20000, ..none };
        assert_eq!(drive(q, q, none, Some(-9000)).lx, 20000);
        assert_eq!(drive(q, q, none, Some(-25000)).lx, -25000);
        // From the pedals to a side it steers little by little.
        for (lx, steers) in [
            (20000, -3000),
            (22900, -3000),
            (24000, 4000),
            (32000, 12000),
        ] {
            let q = Pad {
                lx,
                ly: 20000,
                ..none
            };
            assert_eq!(drive(q, q, none, Some(-3000)).lx, steers);
        }
        // The left hand on the wheel: no gun, so no shot, and the right stick turns the view.
        let q = Pad {
            buttons: LEFT_SHOULDER,
            lt: 255,
            rx: 9000,
            ry: 20000,
            ..none
        };
        let d = drive(q, no_gun(q), none, Some(500));
        assert_eq!(
            (d.buttons, d.lx, d.rx, d.ry, d.rt),
            (0, 500, 9000, 20000, 0)
        );
        // The right one alone on it, the gun in the left: it shoots, the right stick drives.
        let d = drive(q, q, none, Some(500));
        assert_eq!((d.buttons, d.lx, d.rx), (RIGHT_SHOULDER, 500, 0));
        assert!(d.rt > 150);
        // A real pad's stick pushed further still steers.
        let real = Pad { lx: -30000, ..none };
        let d = drive(real, none, real, Some(500));
        assert_eq!(d.lx, -30000);
    }

    #[test]
    fn the_frames_own_buttons_go_straight_to_the_pad() {
        let mut m = Mapper::default();
        // The direction pad, View and Menu, with no shift.
        let t = Touch {
            dpad: DPAD_UP | DPAD_LEFT,
            view: true,
            menu: true,
            right_stick: [1.0, 0.0],
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        assert_eq!(p.buttons, DPAD_UP | DPAD_LEFT | BACK | START);
        // The right stick is still the view's: nothing was shifted.
        assert_eq!((p.rx, p.ry), (32767, 0));
        assert!(!m.stick_taken() && !m.map_held());
        // Bits that are no direction are not passed on.
        let t = Touch {
            dpad: DPAD_RIGHT | A | START,
            ..Touch::default()
        };
        assert_eq!(m.map(&t, 10, DEAD).buttons, DPAD_RIGHT);
        // The shift's own direction pad still works, and both add up.
        let t = Touch {
            right_click: true,
            right_stick: [0.0, 1.0],
            dpad: DPAD_LEFT,
            ..Touch::default()
        };
        assert_eq!(m.map(&t, 20, DEAD).buttons, DPAD_UP | DPAD_LEFT);
        // Without them the pad is as before.
        assert_eq!(m.map(&Touch::default(), 30, DEAD), Pad::default());
    }

    #[test]
    fn the_frame_is_the_pad_button_for_button() {
        let mut m = Mapper::default();
        let t = Touch {
            frame: true,
            a: true,
            b: true,
            x: true,
            y: true,
            menu: true,
            view: true,
            left_click: true,
            right_click: true,
            bumpers: [true, true],
            dpad: DPAD_UP | DPAD_LEFT,
            left_trigger: 1.0,
            right_trigger: 0.5,
            left_stick: [1.0, 0.0],
            right_stick: [0.0, -1.0],
            ..Touch::default()
        };
        let p = m.map_frame(&t, 0, DEAD);
        assert_eq!(
            p.buttons,
            A | B
                | X
                | Y
                | START
                | BACK
                | LEFT_THUMB
                | RIGHT_THUMB
                | LEFT_SHOULDER
                | RIGHT_SHOULDER
                | DPAD_UP
                | DPAD_LEFT
        );
        assert_eq!((p.lt, p.rt), (255, 128));
        // The right stick held in is R3 and still the right stick: no shift, no direction pad.
        assert_eq!((p.lx, p.ly, p.rx, p.ry), (32767, 0, 0, -32767));
        // Nothing is kept from the game, and B is B.
        assert_eq!((p.focus, p.chord, p.bumpers), (false, 0, 0));
        assert_eq!(m.grips_taken(), [false; 2]);
        assert!(!m.stick_taken());
        // LB held is the weapon wheel for the mod; let go, it is not.
        assert!(m.wheel_held());
        let p = m.map_frame(
            &Touch {
                frame: true,
                ..Touch::default()
            },
            10,
            DEAD,
        );
        assert_eq!(p, Pad::default());
        assert!(!m.wheel_held() && !m.map_held());
    }

    #[test]
    fn calm_steering_is_gentle_goes_all_the_way_and_comes_back_faster() {
        let run = |c: &mut SteerCalm, level, stick, ms: u32| {
            (0..ms / 10).fold(0, |_, _| c.step(level, stick, 0.01))
        };
        // Off: as the stick is.
        assert_eq!(SteerCalm::default().step(0, 12345, 0.01), 12345);
        for level in 1..=3 {
            let mut c = SteerCalm::default();
            // Half a push steers less than half; the same to the other side.
            let half = run(&mut c, level, 16384, 1000);
            assert!((5000..13500).contains(&half), "{level}: {half}");
            let mut o = SteerCalm::default();
            assert_eq!(run(&mut o, level, -16384, 1000), -half);
            // Not at once, but all the way; and back in half that time.
            let mut c = SteerCalm::default();
            assert!(c.step(level, i16::MAX, 0.01) < 3000);
            assert!(run(&mut c, level, i16::MAX, 600) >= 32766);
            assert_eq!(run(&mut c, level, 0, 300), 0);
            // From one side to the other through the middle, never further out than asked.
            run(&mut c, level, i16::MAX, 600);
            let mut last = i16::MAX;
            for _ in 0..80 {
                let now = c.step(level, i16::MIN, 0.01);
                assert!(now <= last);
                last = now;
            }
            assert!(last <= -32766);
        }
        // Higher is calmer; a long gap between two calls is no jump.
        let at = |level| run(&mut SteerCalm::default(), level, 16384, 1000);
        assert!(at(1) > at(2) && at(2) > at(3));
        assert!(SteerCalm::default().step(2, i16::MAX, 9.0) < 12000);
    }

    #[test]
    fn the_wheel_in_the_hand_steers_unless_the_stick_is_pushed_further() {
        assert_eq!(steer(0, 20000), 20000);
        assert_eq!(steer(3000, -20000), -20000);
        assert_eq!(steer(-30000, 20000), -30000);
        assert_eq!(steer(0, 0), 0);
        assert_eq!(steer(i16::MIN, i16::MAX), i16::MIN);
    }

    #[test]
    fn the_frames_grips_are_no_button_of_the_games() {
        let mut m = Mapper::default();
        let squeezed = Touch {
            frame: true,
            left_grip: 1.0,
            right_grip: 1.0,
            ..Touch::default()
        };
        assert_eq!(m.map_frame(&squeezed, 0, DEAD), Pad::default());
        // They stay the hands' for the mod: none is taken for the game.
        assert_eq!(m.grips_taken(), [false; 2]);
        assert!(!m.wheel_held());
        // Down on the direction pad is told to the mod (the markers), with no R3 from the trigger.
        let t = Touch {
            frame: true,
            dpad: DPAD_DOWN,
            right_trigger: 1.0,
            ..Touch::default()
        };
        let p = m.map_frame(&t, 20, DEAD);
        assert_eq!((p.buttons, p.rt), (DPAD_DOWN, 255));
        assert!(m.map_held());
    }

    #[test]
    fn the_frame_after_the_other_layout_keeps_nothing_of_it() {
        let mut m = Mapper::default();
        // The right stick held in with a grip: LB taken for the game in the other layout.
        let t = Touch {
            right_click: true,
            left_grip: 1.0,
            ..Touch::default()
        };
        let _ = m.map(&t, 0, DEAD);
        assert_eq!(m.grips_taken(), [true, false]);
        let p = m.map_frame(
            &Touch {
                frame: true,
                ..Touch::default()
            },
            10,
            DEAD,
        );
        assert_eq!(p, Pad::default());
        assert_eq!(m.grips_taken(), [false; 2]);
        assert!(!m.wheel_held() && !m.stick_taken());
    }

    #[test]
    fn the_frames_bumpers_are_the_games_and_no_grips() {
        let mut m = Mapper::default();
        let t = Touch {
            bumpers: [true, false],
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        // Not in `buttons`, where LB / RB are the grips for pad.rs and the mod.
        assert_eq!((p.buttons, p.chord, p.bumpers), (0, 0, LEFT_SHOULDER));
        assert_eq!(m.grips_taken(), [false; 2]);
        // LB held is the weapon wheel: said to the mod, and the picture may blur.
        assert!(m.wheel_held() && m.scene_blurs(1));
        let t = Touch {
            bumpers: [false, true],
            ..Touch::default()
        };
        let p = m.map(&t, 10, DEAD);
        assert_eq!((p.buttons, p.bumpers), (0, RIGHT_SHOULDER));
        assert!(!m.wheel_held());
        // A grip beside a bumper stays a grip.
        let t = Touch {
            left_grip: 1.0,
            bumpers: [false, true],
            ..Touch::default()
        };
        let p = m.map(&t, 20, DEAD);
        assert_eq!((p.buttons, p.bumpers), (LEFT_SHOULDER, RIGHT_SHOULDER));
        assert_eq!(m.grips_taken(), [false; 2]);
        // Both pads at once keep them.
        assert_eq!(p.merged(Pad::default()).bumpers, RIGHT_SHOULDER);
    }

    #[test]
    fn in_the_wheel_opened_by_the_bumper_the_right_stick_picks() {
        let mut m = Mapper::default();
        // The left bumper held with the right stick pressed: the stick picks in the wheel, and
        // is no direction pad.
        let t = Touch {
            bumpers: [true, false],
            right_click: true,
            right_stick: [0.0, 1.0],
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        assert_eq!(
            p.buttons & (DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT),
            0
        );
        assert_eq!((p.rx, p.ry), (0, 32767));
        // Let go with the stick still pushed: it turns nothing until it is back in the middle.
        let t = Touch {
            right_stick: [0.0, 1.0],
            ..Touch::default()
        };
        assert_eq!(m.map(&t, 10, DEAD).ry, 0);
        assert!(m.stick_taken());
        m.map(&Touch::default(), 20, DEAD);
        assert_eq!(m.map(&t, 30, DEAD).ry, 32767);
    }

    #[test]
    fn down_on_the_frames_direction_pad_shows_the_markers() {
        let mut m = Mapper::default();
        let down = Touch {
            dpad: DPAD_DOWN,
            ..Touch::default()
        };
        assert_eq!(m.map(&down, 0, DEAD).buttons, DPAD_DOWN);
        assert!(m.map_held() && m.scene_blurs(1));
        // The right trigger pulled then sets the destination (R3), and is no trigger.
        let pick = Touch {
            right_trigger: 1.0,
            ..down
        };
        let p = m.map(&pick, 10, DEAD);
        assert_eq!((p.buttons, p.rt), (DPAD_DOWN | RIGHT_THUMB, 0));
        // Down with another direction is not "down held".
        let t = Touch {
            dpad: DPAD_DOWN | DPAD_LEFT,
            ..Touch::default()
        };
        m.map(&t, 20, DEAD);
        assert!(!m.map_held());
    }

    #[test]
    fn merged_takes_the_most_of_both() {
        let a = Pad {
            buttons: A,
            lt: 10,
            rt: 200,
            lx: 100,
            ly: 0,
            rx: 0,
            ry: -30000,
            focus: false,
            chord: 0,
            bumpers: LEFT_SHOULDER,
        };
        let b = Pad {
            buttons: START,
            lt: 50,
            rt: 0,
            lx: 0,
            ly: -20000,
            rx: 10,
            ry: 10,
            focus: true,
            chord: 0,
            bumpers: RIGHT_SHOULDER,
        };
        let m = a.merged(b);
        assert_eq!(m.buttons, A | START);
        assert_eq!(m.bumpers, LEFT_SHOULDER | RIGHT_SHOULDER);
        assert!(m.focus);
        assert_eq!((m.lt, m.rt), (50, 200));
        assert_eq!((m.lx, m.ly), (0, -20000));
        assert_eq!((m.rx, m.ry), (0, -30000));
        assert_eq!(a.merged(Pad::default()), a);
    }

    #[test]
    fn a_real_pad_moves_the_mods_menu() {
        let pad = |buttons: u16, lx: i16, ly: i16| Pad {
            buttons,
            lx,
            ly,
            ..Pad::default()
        };
        assert_eq!(menu_nav(Pad::default()), 0);
        // The left stick, past the same push as the controllers' stick; not a small one.
        assert_eq!(menu_nav(pad(0, 0, 30000)), NAV_UP);
        assert_eq!(menu_nav(pad(0, 0, i16::MIN)), NAV_DOWN);
        assert_eq!(menu_nav(pad(0, -25000, 0)), NAV_LEFT);
        assert_eq!(menu_nav(pad(0, 25000, 0)), NAV_RIGHT);
        assert_eq!(menu_nav(pad(0, 15000, -15000)), 0);
        // The direction pad, A, B; what the menu does not use is nothing.
        assert_eq!(menu_nav(pad(DPAD_UP, 0, 0)), NAV_UP);
        assert_eq!(menu_nav(pad(DPAD_DOWN | A, 0, 0)), NAV_DOWN | NAV_SELECT);
        assert_eq!(menu_nav(pad(DPAD_LEFT | B, 0, 0)), NAV_LEFT | NAV_BACK);
        assert_eq!(menu_nav(pad(DPAD_RIGHT, 0, 0)), NAV_RIGHT);
        assert_eq!(menu_nav(pad(X | Y | BACK, 0, 0)), 0);
        assert_eq!(menu_nav(pad(START | X, 0, 0)), NAV_MENU);
        // The left bumper (the weapon wheel) is told, but moves nothing in the menu.
        assert_eq!(menu_nav(pad(LEFT_SHOULDER, 0, 0)), NAV_LB);
        // Both sticks pressed, not one.
        assert_eq!(menu_nav(pad(LEFT_THUMB, 0, 0)), 0);
        assert_eq!(menu_nav(pad(LEFT_THUMB | RIGHT_THUMB, 0, 0)), NAV_BOTH);
        // The right stick and the triggers are not the menu's.
        let other = Pad {
            rx: 32767,
            ry: -32767,
            lt: 255,
            rt: 255,
            ..Pad::default()
        };
        assert_eq!(menu_nav(other), 0);
        // Every bit is inside the mask, and the mask is clear of the other VRH1 flags.
        let all = menu_nav(pad(
            A | B | LEFT_THUMB | RIGHT_THUMB | LEFT_SHOULDER | START | 0xF,
            0,
            0,
        ));
        assert_eq!(all & !NAV_MASK, 0);
        // (But for the one bit of the left hand's byte that no hand uses: shm.rs looks at that.)
        assert_eq!(NAV_MASK & 0x003F_FFFF, NAV_HELD | NAV_DPAD);
    }

    #[test]
    fn with_menu_walk_only_the_menus_buttons_are_kept() {
        const DPAD: u16 = DPAD_UP | DPAD_DOWN | DPAD_LEFT | DPAD_RIGHT;
        let games = X | Y | LEFT_SHOULDER | RIGHT_SHOULDER | LEFT_THUMB;
        let mut g = MenuGuard::NEW;
        g.walks(true);
        assert_eq!(
            g.step(games | A | B | DPAD | START | BACK, true, 1000),
            games
        );
        // It closes: what is still down stays hidden until it is let go, X was the game's all along.
        assert_eq!(g.step(X | B | DPAD_UP | BACK, false, 1100), X);
        assert_eq!(g.kept(), B | DPAD_UP | BACK);
        assert_eq!(g.step(X | DPAD_UP, false, 3000), X);
        assert_eq!(g.step(X, false, 3100), X);
        assert_eq!(g.step(DPAD_UP | B, false, 3200), DPAD_UP | B);
        // One press too many right after: no phone, no crouch. The pause and the clicks are meant.
        assert_eq!(g.step(0, true, 5000), 0);
        assert_eq!(
            g.step(DPAD_UP | B | START | LEFT_THUMB, false, 5100),
            START | LEFT_THUMB
        );
        // Without it, as it was.
        g.walks(false);
        assert_eq!(g.step(DPAD_UP | B | X, true, 9000), DPAD_UP | X);
    }

    #[test]
    fn down_in_the_mods_menu_brings_no_markers() {
        for frame in [false, true] {
            let mut m = Mapper {
                down_is_menus: true,
                ..Mapper::default()
            };
            let t = Touch {
                dpad: DPAD_DOWN,
                right_trigger: 1.0,
                ..Touch::default()
            };
            let go = |m: &mut Mapper, now| {
                if frame {
                    m.map_frame(&t, now, DEAD)
                } else {
                    m.map(&t, now, DEAD)
                }
            };
            // The button is still told, and the trigger shoots.
            let p = go(&mut m, 1);
            assert_eq!((p.buttons, p.rt), (DPAD_DOWN, 255));
            assert!(!m.map_held() && !m.scene_blurs(2));
            m.down_is_menus = false;
            go(&mut m, 3);
            assert!(m.map_held());
        }
    }

    #[test]
    fn the_button_that_closes_the_mods_menu_never_reaches_the_game() {
        let mut g = MenuGuard::NEW;
        // Before any menu nothing is changed.
        assert_eq!(g.step(B | X, false, 0), B | X);
        assert!(!g.busy(0));
        // The menu is open: B backs out of it (the game gets the pad at rest anyway).
        assert_eq!(g.step(0, true, 1000), 0);
        assert_eq!(g.step(B | X, true, 1100), X);
        // It closed with B still down: held for 300 ms, and the game never sees it.
        for t in (1150..1450).step_by(25) {
            assert_eq!(g.step(B | X, false, t), X, "{t}");
            assert_eq!(g.kept(), B);
        }
        assert_eq!(g.step(0, false, 1450), 0);
        assert_eq!(g.kept(), 0);
        // A fresh B a second later: the game's.
        assert!(!g.busy(2450));
        assert_eq!(g.step(B, false, 2450), B);
        assert_eq!(g.step(0, false, 2500), 0);
        // One press too many, 0.4 s after it closed: not the game's, until let go.
        assert_eq!(g.step(0, true, 5000), 0);
        assert_eq!(g.step(0, false, 5100), 0);
        assert!(g.busy(5100 + MENU_GUARD_MS - 1) && !g.busy(5100 + MENU_GUARD_MS));
        assert_eq!(g.step(B, false, 5500), 0);
        assert_eq!(g.step(B, false, 6500), 0);
        assert_eq!(g.step(0, false, 6600), 0);
        assert_eq!(g.step(B, false, 6700), B);
        // Both sticks' clicks close it (or B as the game's L3+R3 on foot): no bullet time, and
        // the one let go last stays hidden too. A, the triggers and the rest are never kept long.
        assert_eq!(g.step(LEFT_THUMB | RIGHT_THUMB, true, 8000), 0);
        assert_eq!(g.step(LEFT_THUMB | RIGHT_THUMB | Y, false, 8100), Y);
        assert_eq!(g.step(RIGHT_THUMB, false, 9000), 0);
        assert_eq!(g.step(0, false, 9100), 0);
        assert_eq!(
            g.step(LEFT_THUMB | RIGHT_THUMB, false, 9200),
            LEFT_THUMB | RIGHT_THUMB
        );
        // A that chose a row as the menu closed (Exit, VR off) is kept the same way.
        assert_eq!(g.step(A, true, 10_000), 0);
        assert_eq!(g.step(A, false, 10_100), 0);
        assert_eq!(g.step(0, false, 10_200), 0);
        assert_eq!(g.step(A, false, 10_900), A);
    }

    #[test]
    fn both_sticks_held_are_the_menus_and_a_short_press_the_games() {
        const BOTH: u16 = LEFT_THUMB | RIGHT_THUMB;
        // Without the mod nothing is changed.
        let mut c = MenuPress::STICKS;
        assert_eq!(c.step(BOTH | A, false, false, 0), BOTH | A);
        // One stick alone is the game's as ever.
        assert_eq!(c.step(LEFT_THUMB | A, true, false, 10), LEFT_THUMB | A);
        assert_eq!(c.step(0, true, false, 20), 0);
        // A short press of both: hidden while held, given when it ends, for a moment.
        assert_eq!(c.step(BOTH | A, true, false, 100), A);
        assert_eq!(c.step(BOTH, true, false, 300), 0);
        assert!(!c.held_on(300));
        assert_eq!(c.step(0, true, false, 350), BOTH);
        assert_eq!(c.step(X, true, false, 350 + PULSE_MS - 1), BOTH | X);
        assert_eq!(c.step(X, true, false, 350 + PULSE_MS), X);
        // A long hold (the menu): the game never sees it, nor the stick let go last.
        assert_eq!(c.step(BOTH, true, false, 1000), 0);
        assert_eq!(c.step(BOTH, true, false, 1000 + MENU_HOLD_MS), 0);
        assert!(!c.held_on(999 + MENU_HOLD_MS) && c.held_on(1000 + MENU_HOLD_MS));
        assert_eq!(c.step(RIGHT_THUMB, true, false, 1700), 0);
        assert!(!c.held_on(1700));
        assert_eq!(c.step(RIGHT_THUMB | B, true, false, 1900), B);
        assert_eq!(c.step(0, true, false, 2000), 0);
        // And after that a stick is the game's again.
        assert_eq!(c.step(RIGHT_THUMB, true, false, 2100), RIGHT_THUMB);
        // A short press whose second stick stays down: the game gets the press, then nothing
        // more of that stick until it is let go.
        assert_eq!(c.step(BOTH, true, false, 3000), 0);
        assert_eq!(c.step(LEFT_THUMB, true, false, 3100), BOTH);
        assert_eq!(c.step(LEFT_THUMB, true, false, 3100 + PULSE_MS), 0);
        assert_eq!(c.step(0, true, false, 3400), 0);
        // Just short of the menu's time it is still the game's: no press is lost between the two.
        assert_eq!(c.step(BOTH, true, false, 4000), 0);
        assert_eq!(c.step(0, true, false, 3999 + MENU_HOLD_MS), BOTH);
        assert_eq!(c.step(0, true, false, 3999 + MENU_HOLD_MS + PULSE_MS), 0);
    }

    #[test]
    fn the_menu_button_held_is_the_menus_and_a_short_press_the_games() {
        let mut c = MenuPress::BUTTON;
        let mut go = |b: u16, menu: bool, now: u64| c.step(b, true, menu, now);
        // Hidden from the first moment; a short press pauses the game as it ends, for long enough
        // at 20 fps (two calls and a bit).
        assert_eq!(go(START | A, false, 1000), A);
        assert_eq!(go(START, false, 1300), 0);
        assert_eq!(go(0, false, 1310), START);
        assert_eq!(go(0, false, 1310 + 110), START);
        assert_eq!(go(0, false, 1310 + PULSE_MS), 0);
        // Held: the menu opens, and the game never sees it.
        for t in (2000..2000 + MENU_HOLD_MS).step_by(20) {
            assert_eq!(go(START, false, t), 0);
        }
        assert_eq!(go(START, true, 2600), 0);
        assert_eq!(go(0, true, 2700), 0);
        // With the menu open a short press closes it: no pause, also when it ends after that.
        assert_eq!(go(START, true, 4000), 0);
        assert_eq!(go(START, false, 4100), 0);
        assert_eq!(go(0, false, 4200), 0);
        assert_eq!(go(0, false, 4250), 0);
        // The next one is the game's again. The sticks and the map's button are not this one's.
        const MORE: u16 = LEFT_THUMB | RIGHT_THUMB | BACK;
        assert_eq!(go(MORE, false, 5000), MORE);
        assert_eq!(go(START, false, 6000), 0);
        assert_eq!(go(0, false, 6100), START);
        // Off (`menu_open = "sticks"`, or no mod): at once.
        assert_eq!(c.step(START, false, false, 7000), START);
    }

    /// One press is the game's pause or the menu's hold, never both and never neither.
    #[test]
    fn a_press_of_the_menu_button_is_one_thing() {
        let game = |c: &mut MenuPress, b: u16, on: bool, now: u64| c.step(b, on, false, now);
        // Let go around the menu's time, however the reads fall: the mod is told, or the game gets it.
        for every in [7, 16, 33, 90] {
            for end in 440..620 {
                let mut c = MenuPress::BUTTON;
                let mut told = false;
                for t in (0..end).step_by(every) {
                    assert_eq!(game(&mut c, START, true, 1000 + t), 0);
                    told |= c.told(1000 + t);
                }
                let paused = game(&mut c, 0, true, 1000 + end) == START;
                assert!(told != paused, "{every} {end}");
                assert_eq!(c.told(1000 + end), told);
            }
        }
        // The mod's calls stop or come back in the middle of a press: it stays what it was.
        let mut c = MenuPress::BUTTON;
        assert_eq!(game(&mut c, START, true, 0), 0);
        assert_eq!(game(&mut c, START, false, 400), 0);
        assert_eq!(game(&mut c, START, false, 600), 0);
        assert!(c.told(600));
        assert_eq!(game(&mut c, 0, false, 700), 0);
        // (Told for a while yet; a press before the menu is up is no pause.)
        assert!(c.told(1500));
        assert_eq!(game(&mut c, START, true, 800), 0);
        assert_eq!(game(&mut c, 0, true, 900), 0);
        assert!(!c.told(900));
        assert_eq!(game(&mut c, START, false, 3000), START);
        assert_eq!(game(&mut c, START, true, 3200), START);
        assert_eq!(game(&mut c, START, true, 3900), START);
        assert!(!c.told(3900));
        assert_eq!(game(&mut c, 0, true, 4000), 0);
        // The pause given when it ends lasts, though the game's menu is open by then.
        assert_eq!(game(&mut c, START, true, 5000), 0);
        assert_eq!(game(&mut c, 0, true, 5100), START);
        assert_eq!(game(&mut c, 0, false, 5140), START);
        assert_eq!(game(&mut c, 0, false, 5100 + PULSE_MS), 0);
    }

    #[test]
    fn a_hold_right_after_the_menu_closed_opens_it_again() {
        let mut c = MenuPress::BUTTON;
        // The press that closes it, held on: nothing more.
        assert_eq!(c.step(START, true, Claim::Yes, 0), 0);
        assert_eq!(c.step(START, true, Claim::Maybe, 200), 0);
        assert_eq!(c.step(START, true, Claim::No, 900), 0);
        assert!(!c.told(900));
        assert_eq!(c.step(0, true, Claim::No, 950), 0);
        // Closed a moment ago: short, no pause; held, the menu.
        assert_eq!(c.step(START, true, Claim::Maybe, 2000), 0);
        assert_eq!(c.step(0, true, Claim::No, 2100), 0);
        assert_eq!(c.step(START, true, Claim::Maybe, 3000), 0);
        assert_eq!(c.step(START, true, Claim::No, 3000 + MENU_HOLD_MS), 0);
        assert!(c.told(3000 + MENU_HOLD_MS));
    }

    /// The Touch layout: the right stick with the Menu button is the map, at once.
    #[test]
    fn the_map_does_not_wait_for_the_menu_button() {
        let (mut m, mut c) = (Mapper::default(), MenuPress::BUTTON);
        let mut go = |right_click: bool, menu: bool, now: u64| {
            let t = Touch {
                right_click,
                menu,
                ..Touch::default()
            };
            let b = m.map(&t, now, 0.1).buttons;
            c.step(b, true, b & BACK != 0, now) & (START | BACK)
        };
        assert_eq!(go(true, false, 1000), 0);
        assert_eq!(go(true, true, 1050), BACK);
        assert_eq!(go(true, false, 1900), 0);
        assert_eq!(go(false, false, 2000), 0);
        // The button a moment before the stick: the map, and no pause with it.
        assert_eq!(go(false, true, 3000), 0);
        assert_eq!(go(true, true, 3050), BACK);
        assert_eq!(go(true, true, 3900), BACK);
        assert_eq!(go(false, false, 3950), 0);
    }
}
