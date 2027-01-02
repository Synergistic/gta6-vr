//! Settings: `viper_vr_host.toml` (plain `key = value` lines, `#` comments), read at start and
//! again whenever the file changes. Missing or unreadable values keep their defaults.

use crate::ahead::Corners;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::SystemTime;

/// What is shown in the headset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The game's picture around the head while the mod turns the game camera with the head, a
    /// flat screen in front otherwise (menus, VR off in the game).
    Auto,
    /// Always the flat screen.
    Screen,
    /// Always around the head (for tests).
    Vr,
}

/// Where the controllers' left stick walks to (`move_dir`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MoveDir {
    /// Where the left hand points (on foot, with the mod's flag): the stick is turned by the
    /// hand's heading from the head's.
    Hand,
    /// Where the head looks (the game takes the stick from the camera, which the head turns).
    Head,
}

/// What the box of `dlss_center` is round (`dlss_center_follow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CenterFollow {
    /// Straight ahead to a small part of the view: it stays put until that is well off.
    Off,
    /// Straight ahead, exactly (`view_top` and `lens_view` put it off the picture's middle).
    Ahead,
    /// What the eyes look at, when the headset gives that; else straight ahead.
    Eyes,
}

/// (0.5.132) What is sharp while the eyes are not seen, though they were (`dlss_center_lost`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CenterLost {
    /// All of it: the game's own DLSS makes the whole picture.
    Whole,
    /// What they last looked at: the box stays there.
    Stay,
    /// Straight ahead: the box goes back there.
    Ahead,
}

/// (0.5.125) What a headset frame without a new picture of the game does (`move_between`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MoveBetween {
    /// Nothing: the headset turns the last picture with the head.
    Off,
    /// The last picture is drawn again as it was, to measure what that costs.
    Redraw,
    /// The last picture is drawn as it would look by then (ahead.rs), what is near and moves by itself held.
    On,
    /// The same, and the near things (arms, gun, the car round the player) go on too.
    All,
    /// As `All`, and the world is shown about two thirds of a picture late: what is made then lies between two
    /// pictures the game drew, and is no guess of what comes next. Where: `move_wait`.
    Wait,
    /// The same everywhere, whatever `move_wait` says.
    WaitAlways,
}

/// (0.5.129) Where `move_between = "wait"` waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MoveWait {
    /// While the player drives; elsewhere it is as `"all"`.
    Driving,
    Always,
}

impl MoveBetween {
    /// The last picture is moved on.
    pub(crate) fn moves(self) -> bool {
        !matches!(self, MoveBetween::Off | MoveBetween::Redraw)
    }
}

/// `head_lead`: what of the head is given to the game for when its picture is really seen (headlead.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeadLead {
    Off,
    /// Not that, but `move_between` draws for the head's place in the headset frame itself.
    Place,
    /// The head's turn.
    Turn,
    Both,
}

impl HeadLead {
    pub(crate) fn turn(self) -> bool {
        matches!(self, HeadLead::Turn | HeadLead::Both)
    }

    pub(crate) fn place(self) -> bool {
        matches!(self, HeadLead::Place | HeadLead::Both)
    }
}

fn parse_lead(v: &str) -> Option<HeadLead> {
    Some(match v.to_ascii_lowercase().as_str() {
        "off" | "false" => HeadLead::Off,
        "place" => HeadLead::Place,
        "turn" => HeadLead::Turn,
        "both" | "true" => HeadLead::Both,
        _ => return None,
    })
}

/// `stereo_held`: the 3D depth of the gun, the hands and the arms, on foot with a gun in the hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeldDepth {
    /// As everything else.
    Full,
    /// None: both eyes see them where the game drew them.
    Flat,
    /// The same, and `move_between` leaves them as the game drew them too.
    Still,
    /// As `Full`, and while the player aims nothing has any: both eyes see the game's picture. They are left
    /// as drawn then, as with `Still`.
    Aim,
}

fn parse_corners(v: &str) -> Option<Corners> {
    if v.eq_ignore_ascii_case("car") {
        return Some(Corners::Car);
    }
    parse_bool(v).map(|on| if on { Corners::On } else { Corners::Off })
}

fn parse_held(v: &str) -> Option<HeldDepth> {
    Some(match v.to_ascii_lowercase().as_str() {
        "full" => HeldDepth::Full,
        "flat" => HeldDepth::Flat,
        "still" => HeldDepth::Still,
        "aim" => HeldDepth::Aim,
        _ => return None,
    })
}

/// `ui_games`: the panel while the player is at a vehicle's lock or wires, or copies its key with the
/// phone (the mod says when).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiGames {
    /// Cut as always: a hole over the crosshair, and the radar's corner on the dash.
    Off,
    /// Whole.
    Whole,
    /// Whole, and its middle also while the phone aims for WAiNK (the app's own aimer shows then).
    Phone,
}

impl UiGames {
    /// The radar's corner stays on the panel.
    pub(crate) fn corner_stays(self, minigame: bool) -> bool {
        minigame && self != UiGames::Off
    }

    /// The middle of the panel stays as the game draws it.
    pub(crate) fn middle_stays(self, minigame: bool, phone_aims: bool) -> bool {
        self.corner_stays(minigame) || phone_aims && self == UiGames::Phone
    }
}

fn parse_games(v: &str) -> Option<UiGames> {
    Some(match v.to_ascii_lowercase().as_str() {
        "off" | "false" | "0" | "no" => UiGames::Off,
        "whole" | "on" | "true" | "1" | "yes" | "si" => UiGames::Whole,
        "phone" => UiGames::Phone,
        _ => return None,
    })
}

/// How the game is played (`control_mode`; the mod has the same setting, control.rs there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlMode {
    /// With the hands, as ever: every gesture as its own setting says.
    Motion,
    /// As a pad game seen in VR, on the controllers held as a pad or on a real pad: the gestures
    /// read as off whatever their own settings say ([`Config::played`]).
    Gamepad,
}

/// What opens and closes the mod's VR menu when it is held (`menu_open`). Only the host has this
/// setting: it tells the mod with the presses (pad.rs `menu_nav`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuOpen {
    /// Either of the two below.
    Both,
    /// The Menu button (Start) alone: both sticks are the game's at once.
    Button,
    /// Both sticks pressed alone: the Menu button is the game's at once.
    Sticks,
}

impl MenuOpen {
    pub(crate) fn button(self) -> bool {
        self != MenuOpen::Sticks
    }

    pub(crate) fn sticks(self) -> bool {
        self != MenuOpen::Button
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Config {
    pub enabled: bool,
    pub mode: Mode,
    /// How many presented frames ago the game applied the head pose a presented picture was drawn
    /// with (the title's and Darner's pipeline).
    pub delay_frames: u32,
    /// (0.5.51) The game's view as wide as the eyes see, not as its 16:9 picture: all of its pixels
    /// on what is seen (needs vivr 0.9.190, and the interface on its own panel).
    pub square_view: bool,
    /// How much wider than that (1: just that), for the head's turns.
    pub square_margin: f32,
    /// (0.5.107) With `square_view` and pure alternate eyes made by `own_other_eye`: the game draws for
    /// each eye only what that eye sees (an eye sees further out than towards the nose, and
    /// further down than up). Needs vivr 0.9.203.
    pub lens_view: bool,
    /// (0.5.52) In a turn of the head to a side, wider still: by what the head turns in this long
    /// (ms, about what a picture takes to the eyes). 0: never.
    pub square_turn_ms: f32,
    /// (0.5.118) That only in turns that need it, and for no longer than pictures are really seen
    /// (`square_turn_ms`: the most). false: in every turn, as before. turnwide.rs.
    pub square_turn_need: bool,
    /// Vertical field of view asked of the game, degrees; 0: the headset's, times `fov_margin`.
    pub fov_v_deg: f32,
    pub fov_margin: f32,
    /// (0.5.119) The part of the view's height above the middle that is drawn (1: all of it): less is cut
    /// from the top alone, and the pixels go to the rest. Needs `square_view` and a vivr that shifts a
    /// picture made for both eyes.
    pub view_top: f32,
    /// Multiplies the size the picture is shown at (1: as the field of view says).
    pub image_scale: f32,
    /// The game's field-of-view number is the horizontal one (false: vertical).
    pub fov_horizontal: bool,
    /// The flat screen: metres in front, and its width in metres.
    pub screen_distance: f32,
    pub screen_width: f32,
    /// The head pose given to the game is predicted this many ms past the next displayed frame.
    pub predict_ms: f32,
    /// The head's turn for as long as pictures really take, and its place as it is when they are shown. headlead.rs.
    pub head_lead: HeadLead,
    /// (0.5.127) The hands given to the game keep still when the player's do (0: as the runtime says them, to
    /// 1). steady.rs.
    pub hand_steady: f32,
    /// A line of counters in the log every 10 s.
    pub stats: bool,
    /// Ctrl+Alt+PageUp/PageDown (delay), Left/Right (size), Home (screen in front again),
    /// End (mode).
    pub hotkeys: bool,
    /// The Quest controllers act as the game's pad (read at the game's start for the hooks).
    pub controllers: bool,
    /// The sticks' dead zone (0 to 0.5 of the throw).
    pub dead_zone: f32,
    /// What opens the VR menu.
    pub menu_open: MenuOpen,
    /// The left stick's steering made gentler in a vehicle (padmap.rs `SteerCalm`): 0 off to 3.
    pub steer_calm: u32,
    /// The game's rumble in the controllers, 0 (off) to 1.
    pub vibration: f32,
    /// (0.5.17) The game's presents held to 1/N of the headset's refresh (0: off; 2: half,
    /// 3: a third). pace.rs.
    pub fps_lock: u32,
    /// (0.5.22) The lock counts the headset's own frames (xrWaitFrame) instead of a clock.
    pub fps_lock_sync: bool,
    /// (0.5.22) Texture samplers that already filter anisotropically are raised to 16x (sharper
    /// roads and walls at an angle; read at start). hooks.rs.
    pub aniso16: bool,
    /// (0.5.17) The picture fades to black over this part of its size at the edges (0: off,
    /// up to 0.1). render.rs.
    pub edge_fade: f32,
    /// (0.5.18) The head pose given to the game is smoothed (One-Euro: still when the head is
    /// still, no lag when it moves); the runtime still turns the picture to the real head.
    /// headfilter.rs.
    pub head_filter: bool,
    /// (0.5.18) With `head_filter`: the position given to the game moves only once the head is
    /// this far (metres, 0 to 0.05) from it (0: off).
    pub head_dead_zone: f32,
    /// (0.5.18) Each controller also gets this part of the other motor's rumble (0: as before,
    /// left = low motor, right = high motor).
    pub vibration_mix: f32,
    /// (0.5.28) A rumble the game never takes back is silenced (rumble.rs).
    pub vibration_limit: bool,
    /// (0.5.38) What the driver is told of the headset's queue (oob.rs): 0 or 2, or nothing.
    pub reflex_queue: Option<u32>,
    /// (0.5.116) The headset's queue is made with D3D12's high priority, so that the card takes
    /// its few draws before the game's many (render.rs). Read when the game starts.
    pub queue_high: bool,
    /// (0.5.116) A new picture goes to the headset once the card has finished copying it; until
    /// then the one before it stays (xr.rs, `pick`). Off: it is handed over at once, and the
    /// headset waits for the card behind the game's own frame.
    pub ready_pictures: bool,
    /// (0.5.116) Depth stereo in a vehicle: what is farther than this (metres) is shown without
    /// depth of its own, fading from half of it (0: off). What lies on the glass (rain, dirt) has
    /// no depth: it is moved with the scenery behind it, torn where that changes. render.rs.
    pub stereo_car_far: f32,
    /// (0.5.116) Depth stereo: near things up to twice this many points of the depth across (a
    /// wire, a drop on the glass, the dots of a dithered edge) have no depth of their own: they
    /// move with what is behind them and are not torn (0: off, up to 8). render.rs, `ps_thin`.
    pub stereo_thin: u32,
    /// (0.5.134) With `stereo_thin` and `stereo_smooth`: a solid thin thing (a post, a mast, a sign's pole) keeps all
    /// its depth, and where `stereo_thin` takes some, how much changes calmly. render.rs, `ps_smooth`.
    pub stereo_posts: bool,
    /// (0.5.136) With `move_glass`, while it works: in the picture made for the other eye, bullet holes and cracks in the
    /// windows of the car you drive lie on the street behind them, whole (`ahead.rs`). Read live.
    pub stereo_glass: bool,
    /// (0.5.123) Depth stereo: over this many points of the depth the move sideways goes from a near
    /// thing's to that of what is behind it, which is stretched there and not torn (0: off, up to 8; 3 was
    /// the best in recorded pictures). `stereo_thin` then works by degrees. render.rs, `ps_smooth`.
    pub stereo_smooth: u32,
    /// (0.5.124) With `stereo_smooth`: how much of the last picture's moves sideways is kept in the next
    /// one's, so that the bend beside an edge does not tremble (0: off, up to 0.95; 0.85 was the best in
    /// recorded and made-up pictures). The picture itself is never blended. render.rs, `ps_steady`.
    pub stereo_steady: f32,
    /// With `stereo_steady`: also over a change of the view's width (`square_turn_ms`), where it began anew before.
    /// render.rs, `Remembered::leads_to`.
    pub stereo_steady_wide: bool,
    /// (0.5.126) Depth stereo, in place of `stereo_smooth` and `stereo_steady`: nothing beside a near thing
    /// is bent. What is behind it is shown as it is up to its edge, and only the strip one eye would see
    /// past it, which the game did not draw, is filled: 1 mirrored, 2 a band beside it stretched, 3 as the
    /// `stereo_fill` settings say (0: off). (0.5.130) 4: mirrored softly, and the soft rim of the near thing no
    /// longer carries the old background along with it. render.rs, `both_sides` and `edge_by`.
    pub stereo_whole: u32,
    /// (0.5.18) Depth stereo: the nearest depth of the 2 x 2 around each point (steadier edges
    /// with the game's jittered depth). render.rs.
    pub stereo_depth_nearest: bool,
    /// (0.5.18) The picture is read with Catmull-Rom, or averaged over the source pixels that
    /// fall in one headset pixel when it is made smaller. render.rs. (0.5.103) With `own_other_eye`,
    /// the made eye's last picture too (othereye.hlsl, `old_sharp`); there it is read live.
    pub fine_filter: bool,
    /// (0.5.18) Sharpening (CAS), 0 (off) to 1. render.rs.
    pub sharpen: f32,
    /// (0.5.19) With pure alternate eyes: the eye the game did not draw this frame for gets a
    /// picture made by PureDark's AFW plugin (PDAFWPlugin.dll, UEVR AFW beta 6, downloaded by the
    /// player into mods\) from this frame's picture, depth, motion vectors and camera (needs vivr
    /// 0.9.143 or later for the camera). Off: its own last picture, as before. Read at start.
    pub puredark: bool,
    /// (0.5.19) The distance between the two cameras for PureDark, in metres (0: the headset's
    /// IPD).
    pub puredark_baseline: f32,
    /// (0.5.27) Each picture's label (its eye and pose) is taken when it is upscaled, not when it
    /// is presented (`capture::label`).
    pub label_by_draw: bool,
    /// (0.5.18) Depth stereo, while aiming (the pad's left trigger, on foot): this eye (1 right,
    /// -1 left) sees the game's picture unmoved, the other the whole parallax (0: off).
    pub aim_eye: i32,
    /// Depth stereo, all the time: this eye (1 right, -1 left) sees the game's picture unmoved, and
    /// the other the whole parallax with every fault of the moving (0: both share it).
    pub clean_eye: i32,
    /// The depth of what is in the hands, or of everything while aiming. Read live.
    pub stereo_held: HeldDepth,
    /// With `stereo_held` flat or still: how far off (m) everything has its whole depth again.
    pub stereo_held_far: f32,
    /// The right grip reaches the game as RB (take cover); false: only the mod gets it.
    pub right_grip: bool,
    /// The left grip reaches the game as LB (weapon); false: only the mod gets it.
    pub left_grip: bool,
    /// On foot the controllers' B is the game's L3+R3 (bullet time) instead of B (crouch).
    pub b_bullet_time: bool,
    /// With the phone out the controllers' right stick is the direction pad and B is B (back).
    pub phone_stick: bool,
    /// In a vehicle the controllers' left stick drives (ahead = RT, back = LT), the right grip
    /// aims (LB), the right trigger shoots (RB) and the left trigger is the handbrake (RB).
    pub stick_drive: bool,
    /// (0.5.41) In a vehicle the right grip takes hold of the wheel and the hand turns it (wheel.rs).
    pub wheel_hand: bool,
    /// (0.5.63) In a car the left grip takes hold of the wheel too, with the hand at it; anywhere
    /// else it takes the gun (needs `wheel_hand` and the mod 0.9.192).
    pub wheel_two_hands: bool,
    /// (0.5.48) On foot the left grip held on, with nothing to take, opens the weapon wheel.
    pub grip_wheel: bool,
    /// With a runtime that has `XR_VALVE_frame_controller_interaction` (SteamVR), the Steam
    /// Frame controllers' own bindings are suggested beside the Touch ones: a real direction
    /// pad, the bumpers as LB / RB, View as Back (xr_input.rs, padmap.rs). Read at the start.
    pub frame_controller: bool,
    /// Where the controllers' left stick walks to on foot (`move_dir` / `direccion_paso`).
    pub move_dir: MoveDir,
    /// How the game is played. [`get`] gives the settings as they count in this mode.
    pub control_mode: ControlMode,
    /// A picture for each eye, made from the game's picture and its depth (needs DLSS as the
    /// upscaler: the depth is taken where DLSS is given it).
    pub stereo: bool,
    /// Multiplies how far apart the two pictures are drawn (1: as the eyes are; 0: flat).
    pub stereo_strength: f32,
    /// The game camera's near plane, metres (the mod's `near_clip`): what the depth is counted from.
    pub stereo_near: f32,
    /// The most anything moves sideways for one eye, as a part of the picture's width (nearer
    /// things are shown as if at that distance).
    pub stereo_max: f32,
    /// Places along the row looked at for each point (more: finer, slower).
    pub stereo_steps: u32,
    /// (0.5.117) No more places along the row than the largest move crosses points of the depth
    /// (and at most `stereo_steps`): the same picture for less of the card. render.rs, `steps_for`.
    pub stereo_steps_auto: bool,
    /// (0.5.118) The same picture for each eye with fewer reads. render.rs, `Renderer::quicken`.
    pub stereo_quick: bool,
    /// More depth far away ([`Config::depth_in_use`]): the strength in use is twice the set one
    /// and the most a close thing moves is small, so people, cars and streets get more depth
    /// and the hands about what they had. The set values are not changed.
    pub stereo_far_depth: bool,
    /// The widest each eye's picture is made, pixels (0: as wide as the game's).
    pub stereo_width: u32,
    /// Show the depth instead of the picture (to check it).
    pub stereo_show_depth: bool,
    /// (0.5.24) With PureDark, what is nearer than this (metres; 0: off) is not made from the other
    /// eye's frame: it comes from this eye's own last picture (larp-vr's "Disable AFW up close").
    pub puredark_near: f32,
    /// (0.5.30) On foot, while a hand moves fast, `puredark_near` is left alone and the near things
    /// come from the other eye's fresh frame too: both eyes see the hand in the same place (this
    /// eye's last picture has it a frame behind).
    pub puredark_fast_hand: bool,
    /// (0.5.43) Then what the plugin tears of a near hand or gun is put back from the frame.
    pub puredark_near_fix: bool,
    /// The black bar the game leaves at each side of its picture, as a part of the picture's
    /// width (the depth covers only what lies between the two). It was 49 of 3840 pixels under
    /// larp 1.2.6; under VODKA 0.9.2 there is none (checked with the near depth painted red).
    pub stereo_bars: f32,
    /// What fills the gap an eye sees past the rim of something nearer: 1 the far side mirrored
    /// at the rim (as before), 0 the far side by the rim repeated across the gap.
    pub stereo_fill: f32,
    /// The gap's fill taken this many pixels (of the eye's picture) past the rim.
    pub stereo_fill_margin: f32,
    /// The gap's fill blurred over places this many pixels apart (0: not blurred).
    pub stereo_fill_blur: f32,
    /// (0.5.117) The gap is filled with the far side beside it stretched over it: what lies within
    /// this many widths of the gap past the rim is spread over the gap and itself, with no seam and
    /// no blur (0: off, the three settings above; 1 to 4). render.rs.
    pub stereo_fill_wide: f32,
    /// (0.5.117) The move sideways comes to `stereo_max` softly over this part of it (0: cut off at
    /// it, and all that is nearer than one distance is seen flat there; 1: softly all the way).
    pub stereo_knee: f32,
    /// The hooks that find the depth are installed at the game's start (read then only).
    pub stereo_hooks: bool,
    /// Alternate-eye stereo: while the mod moves the game's camera to the left and the right eye
    /// by turns (it says which in each frame), the eye a picture was drawn for shows it as it is,
    /// and the other eye's gap beside near things is filled from that eye's own last picture.
    pub stereo_alternate: bool,
    /// (0.5.12) With `stereo_alternate`: pure alternate eyes. Each eye shows its OWN newest
    /// picture as it is, with the head pose that picture was drawn with (the runtime turns it to
    /// the head now); nothing is moved by depth, so there is no gap and no fill at all.
    pub stereo_alternate_pure: bool,
    /// (0.5.60) With `stereo_alternate`: each eye's pictures go through a DLSS of their own
    /// (`eyedlss.rs`), so what DLSS keeps from picture to picture is always of the same eye.
    pub dlss_per_eye: bool,
    /// (0.5.112) DLSS at full quality only on a box in the middle of the view this wide and high (parts of
    /// it; 0: on all of it); the edges are made `dlss_center_edges` times the size the game draws at.
    /// `dlss_center_show` tints them. center.rs.
    pub dlss_center: f32,
    pub dlss_center_edges: f32,
    pub dlss_center_show: bool,
    /// Thin things stay whole at the edges, and the order of the pixels they get is a longer one (center.rs, `CHOOSE`,
    /// `picked`).
    pub dlss_center_thin: bool,
    /// (0.5.121) Where the box lies (gaze.rs).
    pub dlss_center_follow: CenterFollow,
    /// (0.5.124) The eyes' box jumps to what they have just gone to, also when it is near, and its steps
    /// are longer (gaze.rs, `Follow::go`).
    pub dlss_center_follow_fast: bool,
    /// (0.5.132) Without a gaze where there was one (the headset's own menu is open): center.rs, `gaze::Away`.
    pub dlss_center_lost: CenterLost,
    /// (0.5.136) Degrees right and up added to the gaze for the box, as the VR menu's "Line up sharp spot" found
    /// them (lineup.rs).
    pub dlss_center_eyes_offset: [f32; 2],
    /// (0.5.112) Measures on the card what the upscaling takes (in the log's stats).
    pub dlss_timing: bool,
    /// (0.5.117) Measures on the card what this DLL's own work takes: the copies of each picture and
    /// of its depth, the eyes' pictures (in the log's stats). cardtime.rs.
    pub host_timing: bool,
    /// Changes to the game's code, made once when it is loaded (gamefix.rs): its own masks for glass
    /// and particles, and the sun's shadow on hair.
    pub game_masks: bool,
    pub hair_sun_shadow: bool,
    /// (0.5.125) xr_between.rs. Read live.
    pub move_between: MoveBetween,
    pub move_wait: MoveWait,
    /// (0.5.131) While it waits, what the newest picture hides is taken from the one before (`ahead.rs`). Read live.
    pub wait_older: bool,
    /// (0.5.131) While it waits, a picture that came early is kept for its time, and how late the world is shown comes
    /// back fast after a menu (`Clock`). Read live.
    pub wait_even: bool,
    /// With `move_between`, shadows go with what throws them, and a wheel with its car (`ahead.rs`).
    pub move_shadows: bool,
    /// With `move_shadows`, a shadow goes as far over the ground as what throws it does (`ahead.rs`). Read live.
    pub shadows_on_road: bool,
    /// With `move_between`, loose hair goes on as one thing (`ahead.rs`).
    pub move_hair: bool,
    /// With `move_between`, a camera that turns goes on in its circle, and what comes out from behind somebody is
    /// what was seen there before (`ahead.rs`).
    pub move_round: bool,
    /// With `move_between`, what fills the gap beside a near thing is told by what lands at both ends of the gap,
    /// and what lies well behind somebody who walks by is what was seen there before (`ahead.rs`).
    pub move_corners: Corners,
    /// (0.5.131) With `move_between` while it waits, and `wait_older`: bullet holes and cracks in the windows of the car
    /// you drive go with that car, not as the game's motion says (`ahead.rs`). Read live.
    pub move_glass: bool,
    /// (0.5.133) With `move_between` while it waits, and `wait_older`: the street right beside somebody does not go along
    /// with them (`ahead.rs`). Read live.
    pub move_outlines: bool,
    /// (0.5.134) With `move_between` while it waits, and `wait_older`: beside somebody's outline what was seen is taken
    /// before a guess (`ahead.rs`). Read live.
    pub move_again: bool,
    /// (0.5.134) With `move_between`: near things that go by very fast, as posts beside a car, are in the pictures between
    /// too (`ahead.rs`). Read live.
    pub move_passing: bool,
    /// (0.5.135) With `move_between`: how sharply the pictures between are read from the game's, 0.5 to 1 (`ahead.rs`).
    /// Read live.
    pub move_crisp: f32,
    /// With `move_shadows`, your own shadow goes along with you (`ahead.rs`). Read live.
    pub shadows_own: bool,
    /// (0.5.62) With pure alternate eyes: the other eye of every frame is made by us (othereye.rs)
    /// and not by PureDark's add-on, which is then only for what this cannot do. Read live.
    pub own_other_eye: bool,
    /// The game's interface (HUD, menus, map) on a panel of its own, sharp, while the picture is
    /// around the head (needs larp with `LARP_VR_UI=1`; without it nothing changes).
    pub ui_panel: bool,
    /// (0.5.14) Without larp's patch: this DLL takes the HUD itself (`titleui`), on any
    /// larp-based runtime (VODKA...). false = off (the HUD stays in the picture).
    pub ui_capture: bool,
    /// (0.5.61, 0.5.70) Two faults of the runtime and of the game that close it now and then as it
    /// starts are kept from happening (`patcher.rs`, `loadscreen.rs`). Read at the start.
    pub start_fixes: bool,
    /// (0.5.113) The runtime is told to draw without HDR (`LARP_HDR=0`), whatever its own settings
    /// say: see [`hdr_off`]. Read at the start.
    pub hdr_off: bool,
    /// The panel: metres in front of the head, its width in metres, metres up (negative: down)
    /// from the eyes' height.
    pub ui_distance: f32,
    pub ui_width: f32,
    pub ui_height: f32,
    /// The radar and the ammunition on the back of the left wrist too, when it is looked at.
    pub ui_wrist: bool,
    /// In a vehicle the radar leaves the panel and is shown on the dash: a quad fixed in the
    /// cabin, `ui_dash_right`, `ui_dash_up` and `ui_dash_ahead` metres from where the head was
    /// when the player sat down, `ui_dash_width` wide (xr.rs, seat.rs). Needs a mod that says
    /// where the seat is.
    pub ui_dash: bool,
    pub ui_dash_right: f32,
    pub ui_dash_up: f32,
    pub ui_dash_ahead: f32,
    pub ui_dash_width: f32,
    /// The rings of light at places for a hand, and a hotwire's wires, are drawn into the eyes' pictures, where what is
    /// nearer covers them (render.rs, `ps_mark`); else they are a layer over the picture, as always without 3D depth.
    pub marks_behind: bool,
    /// (0.5.86) The game's markers (down held on the direction pad) are shown over their places in
    /// the world, not on the panel.
    pub markers_in_world: bool,
    /// The panel stays where it is until the head looks this far away from it (degrees, sideways
    /// and up or down), then glides back in front (0: it always follows the head).
    pub ui_follow_deg: f32,
    /// With `ui_follow_deg` 0: how long the panel takes after the head's small moves, seconds (0: none).
    pub ui_calm: f32,
    /// How wide the panel's picture is made, pixels (the game's interface is resized to it).
    pub ui_pixels: u32,
    /// How the interface's alpha is read: 0 colour already multiplied by it (the title's), 1 not,
    /// 2 alpha counts the other way.
    pub ui_alpha: u32,
    /// Multiplies the interface's brightness on the panel.
    pub ui_brightness: f32,
    /// (0.5.16) The game's centre reticle is left out of the panel (Ctrl+Alt+Num0), as a round
    /// hole of `ui_reticle_size` (radius, in heights of the picture) in its middle.
    pub ui_hide_reticle: bool,
    pub ui_reticle_size: f32,
    /// The panel at a vehicle's lock or wires.
    pub ui_games: UiGames,
    /// What the pad and the rumble did at a vehicle's lock, key or wires, in the log as it is over
    /// (minilog.rs).
    pub minigame_log: bool,
    /// A pad sent over the home network by `tools/headset_pad` plays as pad 1 (netpad.rs), on this
    /// UDP port. Its key is [`net_pad_key`]. Read live.
    pub net_pad: bool,
    pub net_pad_port: u16,
    /// How strong the game's rumble is on that pad, 0 (not sent) to 1. Read live.
    pub net_pad_rumble: f32,
}

impl Config {
    pub(crate) const DEFAULT: Config = Config {
        enabled: true,
        mode: Mode::Auto,
        delay_frames: 1,
        fov_v_deg: 0.0,
        square_view: true,
        square_margin: 1.2,
        lens_view: false,
        square_turn_ms: 120.0,
        square_turn_need: true,
        fov_margin: 1.10,
        view_top: 1.0,
        image_scale: 1.0,
        fov_horizontal: false,
        screen_distance: 2.2,
        screen_width: 3.2,
        predict_ms: 25.0,
        head_lead: HeadLead::Off,
        hand_steady: 0.75,
        stats: true,
        hotkeys: true,
        controllers: true,
        dead_zone: 0.12,
        menu_open: MenuOpen::Both,
        steer_calm: 2,
        vibration: 1.0,
        fps_lock: 0,
        fps_lock_sync: true,
        aniso16: true,
        edge_fade: 0.0,
        head_filter: true,
        head_dead_zone: 0.01,
        vibration_mix: 0.65,
        vibration_limit: true,
        reflex_queue: Some(2),
        queue_high: false,
        ready_pictures: false,
        stereo_car_far: 0.0,
        stereo_thin: 2,
        stereo_posts: true,
        stereo_glass: true,
        stereo_smooth: 3,
        stereo_steady: 0.85,
        stereo_steady_wide: true,
        stereo_whole: 0,
        stereo_depth_nearest: true,
        fine_filter: true,
        sharpen: 0.3,
        puredark: false,
        puredark_baseline: 0.0,
        label_by_draw: true,
        aim_eye: 0,
        clean_eye: 0,
        stereo_held: HeldDepth::Aim,
        stereo_held_far: 3.0,
        right_grip: true,
        left_grip: true,
        b_bullet_time: true,
        phone_stick: true,
        stick_drive: true,
        wheel_hand: true,
        wheel_two_hands: true,
        grip_wheel: true,
        frame_controller: true,
        move_dir: MoveDir::Hand,
        control_mode: ControlMode::Motion,
        stereo: true,
        stereo_strength: 0.4,
        stereo_near: 0.12,
        stereo_max: 0.015,
        stereo_steps: 48,
        stereo_steps_auto: true,
        stereo_quick: true,
        stereo_far_depth: true,
        stereo_width: 0,
        stereo_show_depth: false,
        puredark_near: 0.75,
        puredark_fast_hand: true,
        puredark_near_fix: true,
        stereo_bars: 0.0,
        stereo_fill: 1.0,
        stereo_fill_margin: 0.0,
        stereo_fill_blur: 0.0,
        stereo_fill_wide: 2.0,
        stereo_knee: 1.0,
        stereo_hooks: true,
        stereo_alternate: false,
        stereo_alternate_pure: false,
        dlss_per_eye: false,
        dlss_center: 0.0,
        dlss_center_edges: 1.0,
        dlss_center_show: false,
        dlss_center_thin: true,
        dlss_center_follow: CenterFollow::Eyes,
        dlss_center_follow_fast: false,
        dlss_center_lost: CenterLost::Whole,
        dlss_center_eyes_offset: [0.0; 2],
        dlss_timing: false,
        host_timing: false,
        game_masks: false,
        hair_sun_shadow: false,
        move_between: MoveBetween::WaitAlways,
        move_wait: MoveWait::Driving,
        wait_older: true,
        wait_even: true,
        move_shadows: true,
        shadows_on_road: true,
        move_hair: true,
        move_round: true,
        move_corners: Corners::On,
        move_glass: true,
        move_outlines: true,
        move_again: true,
        move_passing: true,
        move_crisp: 0.5,
        shadows_own: true,
        own_other_eye: false,
        ui_panel: true,
        ui_capture: true,
        start_fixes: true,
        hdr_off: true,
        ui_distance: 1.5,
        ui_width: 1.4,
        ui_height: -0.05,
        ui_wrist: true,
        ui_dash: false,
        ui_dash_right: 0.30,
        ui_dash_up: -0.32,
        ui_dash_ahead: 0.62,
        ui_dash_width: 0.20,
        marks_behind: true,
        markers_in_world: true,
        ui_follow_deg: 0.0,
        ui_calm: 0.35,
        ui_pixels: 1920,
        ui_alpha: 0,
        ui_brightness: 1.0,
        ui_hide_reticle: true,
        ui_reticle_size: 0.03,
        ui_games: UiGames::Whole,
        minigame_log: true,
        net_pad: false,
        net_pad_port: 28771,
        net_pad_rumble: 1.0,
    };
}

/// `stereo_far_depth`: the most a close thing moves (a part of the picture's width), and how
/// softly it comes to that when `stereo_knee` is not set.
pub(crate) const FAR_DEPTH_MAX: f32 = 0.004;
pub(crate) const FAR_DEPTH_KNEE: f32 = 1.0;

impl Config {
    /// (0.5.125) What this DLL does on the card is measured: asked for, or to say what `move_between` costs.
    pub(crate) fn times_card(&self) -> bool {
        self.host_timing || self.move_between != MoveBetween::Off
    }

    /// (0.5.129) The pictures between are made late, from both sides (`driving`: the player drives now).
    pub(crate) fn waits(&self, driving: bool) -> bool {
        match self.move_between {
            MoveBetween::Wait => driving || self.move_wait == MoveWait::Always,
            MoveBetween::WaitAlways => true,
            _ => false,
        }
    }

    /// The depth's strength, the most a close thing moves and the knee, as the eyes' pictures
    /// are made with them: the set ones, or with `stereo_far_depth` twice the strength (1 at
    /// most, and never less than the set one), no more than [`FAR_DEPTH_MAX`], and the knee on.
    /// A strength of 0 stays 0: no difference between the eyes.
    pub(crate) fn depth_in_use(&self) -> (f32, f32, f32) {
        if !self.stereo_far_depth {
            return (self.stereo_strength, self.stereo_max, self.stereo_knee);
        }
        (
            (self.stereo_strength * 2.0)
                .min(1.0)
                .max(self.stereo_strength),
            self.stereo_max.min(FAR_DEPTH_MAX),
            if self.stereo_knee > 0.0 {
                self.stereo_knee
            } else {
                FAR_DEPTH_KNEE
            },
        )
    }

    /// Gamepad mode is on.
    pub(crate) fn gamepad(&self) -> bool {
        self.control_mode == ControlMode::Gamepad
    }

    /// The settings as they count now. In Gamepad mode what a hand does in place of a pad's control
    /// is off and the controllers are a pad as it is, whatever the lines of those settings say:
    /// no steering by hand, the grips are LB and RB, B is B, the triggers and the left stick drive
    /// as on a pad, and the left stick walks from the view. The settings themselves are not
    /// changed: back in Motion each is as the player left it.
    pub(crate) fn played(mut self) -> Config {
        if self.gamepad() {
            self.wheel_hand = false;
            self.wheel_two_hands = false;
            self.grip_wheel = false;
            self.stick_drive = false;
            self.b_bullet_time = false;
            self.right_grip = true;
            self.left_grip = true;
            self.move_dir = MoveDir::Head;
        }
        self
    }
}

static CONFIG: RwLock<Config> = RwLock::new(Config::DEFAULT);
/// `delay_frames`, for the present hook (read without a lock).
static DELAY: AtomicU32 = AtomicU32::new(Config::DEFAULT.delay_frames);
static STAMP: Mutex<Option<SystemTime>> = Mutex::new(None);
/// `runtime_json`: the manifest of the OpenXR runtime to use instead of the system's active one.
static RUNTIME_JSON: RwLock<String> = RwLock::new(String::new());
/// `net_pad_key`: what the network pad's sender must know. Never written to the log.
static NET_PAD_KEY: RwLock<String> = RwLock::new(String::new());

pub(crate) const MAX_DELAY: u32 = 8;

/// The settings as they count now ([`Config::played`]: Gamepad mode is over the gestures' own).
pub(crate) fn get() -> Config {
    CONFIG
        .read()
        .map(|c| *c)
        .unwrap_or(Config::DEFAULT)
        .played()
}

/// The OpenXR runtime manifest the settings name ("": the system's active runtime).
pub(crate) fn runtime_json() -> String {
    RUNTIME_JSON.read().map(|s| s.clone()).unwrap_or_default()
}

/// The key of the network's pad ("": none, so nothing is listened to).
pub(crate) fn net_pad_key() -> String {
    NET_PAD_KEY.read().map(|s| s.clone()).unwrap_or_default()
}

/// The `net_pad_key` line of a settings file (the last one, as with every setting).
fn parse_net_pad_key(text: &str) -> String {
    text.lines()
        .filter_map(|l| l.trim().trim_start_matches('\u{feff}').split_once('='))
        .rfind(|(k, _)| k.trim().eq_ignore_ascii_case("net_pad_key"))
        .map(|(_, v)| {
            let v = v.split('#').next().unwrap_or("").trim();
            v.trim_matches('"').trim().to_string()
        })
        .unwrap_or_default()
}

pub(crate) fn delay_frames() -> u32 {
    DELAY.load(Ordering::Relaxed)
}

/// Changes settings at run time (hotkeys); the file is not written.
pub(crate) fn update(f: impl FnOnce(&mut Config)) -> Config {
    let mut c = match CONFIG.write() {
        Ok(c) => c,
        Err(e) => e.into_inner(),
    };
    f(&mut c);
    c.delay_frames = c.delay_frames.min(MAX_DELAY);
    c.image_scale = c.image_scale.clamp(0.5, 2.0);
    c.stereo_strength = c.stereo_strength.clamp(0.0, 3.0);
    c.ui_distance = c.ui_distance.clamp(0.4, 5.0);
    c.ui_width = c.ui_width.clamp(0.2, 6.0);
    DELAY.store(c.delay_frames, Ordering::Relaxed);
    *c
}

/// One eye of the two: 1 right, -1 left, 0 neither.
fn parse_eye(v: &str) -> Option<i32> {
    match v.to_ascii_lowercase().as_str() {
        "off" | "no" | "false" | "0" => Some(0),
        "right" | "derecho" => Some(1),
        "left" | "izquierdo" => Some(-1),
        _ => None,
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "1" | "si" | "sí" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_f32(v: &str, min: f32, max: f32) -> Option<f32> {
    v.replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite())
        .map(|x| x.clamp(min, max))
}

/// `dlss_center_lost`.
fn parse_lost(v: &str) -> Option<CenterLost> {
    match v.to_ascii_lowercase().as_str() {
        "whole" | "todo" => Some(CenterLost::Whole),
        "stay" | "quieto" => Some(CenterLost::Stay),
        "ahead" | "frente" => Some(CenterLost::Ahead),
        _ => None,
    }
}

/// `dlss_center_eyes_offset`: two numbers with a space between them, or 0 for none.
fn parse_offset(v: &str) -> Option<[f32; 2]> {
    let mut each = v.split_whitespace().map(|n| parse_f32(n, -90.0, 90.0));
    let by = match (each.next()?, each.next(), each.next()) {
        (Some(right), Some(Some(up)), None) => [right, up],
        (Some(0.0), None, None) => [0.0; 2],
        _ => return None,
    };
    Some(crate::lineup::limited(by).0)
}

/// `dlss_center`: 0 (or "off") for the whole view, else a part of it (a larger one takes as long as all of it).
fn parse_center(v: &str) -> Option<f32> {
    if parse_bool(v) == Some(false) {
        return Some(0.0);
    }
    parse_f32(v, 0.0, 0.7).map(|x| if x > 0.0 { x.max(0.3) } else { 0.0 })
}

pub(crate) fn parse(text: &str) -> (Config, String, Vec<String>) {
    let mut c = Config::DEFAULT;
    let mut runtime = String::new();
    let mut bad = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            bad.push(format!("line {}: expected `key = value`", i + 1));
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        // A trailing comment, then quotes.
        let v = v
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .trim();
        let ok = match k.as_str() {
            "enabled" => parse_bool(v).map(|x| c.enabled = x).is_some(),
            "mode" => match v.to_ascii_lowercase().as_str() {
                "auto" => {
                    c.mode = Mode::Auto;
                    true
                }
                "screen" | "pantalla" => {
                    c.mode = Mode::Screen;
                    true
                }
                "vr" => {
                    c.mode = Mode::Vr;
                    true
                }
                _ => false,
            },
            "delay_frames" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.delay_frames = x.min(MAX_DELAY))
                .is_some(),
            "fov_v_deg" => parse_f32(v, 0.0, 120.0).map(|x| c.fov_v_deg = x).is_some(),
            "square_view" | "vista_cuadrada" => parse_bool(v).map(|x| c.square_view = x).is_some(),
            "square_margin" => parse_f32(v, 0.5, 1.5)
                .map(|x| c.square_margin = x)
                .is_some(),
            "square_turn_need" => parse_bool(v).map(|x| c.square_turn_need = x).is_some(),
            "square_turn_ms" => parse_f32(v, 0.0, 200.0)
                .map(|x| c.square_turn_ms = x)
                .is_some(),
            "fov_margin" => parse_f32(v, 0.8, 1.5).map(|x| c.fov_margin = x).is_some(),
            "view_top" | "vista_arriba" => parse_f32(v, 0.4, 1.0).map(|x| c.view_top = x).is_some(),
            "image_scale" => parse_f32(v, 0.5, 2.0).map(|x| c.image_scale = x).is_some(),
            "fov_horizontal" => parse_bool(v).map(|x| c.fov_horizontal = x).is_some(),
            "screen_distance" => parse_f32(v, 0.5, 10.0)
                .map(|x| c.screen_distance = x)
                .is_some(),
            "screen_width" => parse_f32(v, 0.5, 20.0)
                .map(|x| c.screen_width = x)
                .is_some(),
            "predict_ms" => parse_f32(v, 0.0, 200.0).map(|x| c.predict_ms = x).is_some(),
            "head_lead" => parse_lead(v).map(|x| c.head_lead = x).is_some(),
            "hand_steady" => parse_f32(v, 0.0, 1.0).map(|x| c.hand_steady = x).is_some(),
            "stats" => parse_bool(v).map(|x| c.stats = x).is_some(),
            "hotkeys" => parse_bool(v).map(|x| c.hotkeys = x).is_some(),
            "controllers" | "mandos" => parse_bool(v).map(|x| c.controllers = x).is_some(),
            "menu_open" => match v.trim_matches('"').to_ascii_lowercase().as_str() {
                "both" => Some(MenuOpen::Both),
                "button" => Some(MenuOpen::Button),
                "sticks" => Some(MenuOpen::Sticks),
                _ => None,
            }
            .map(|x| c.menu_open = x)
            .is_some(),
            "steer_calm" => match v.trim_matches('"').to_ascii_lowercase().as_str() {
                "off" | "false" | "no" | "0" => Some(0),
                "low" | "1" => Some(1),
                "medium" | "true" | "2" => Some(2),
                "high" | "3" => Some(3),
                _ => None,
            }
            .map(|x| c.steer_calm = x)
            .is_some(),
            "dead_zone" => parse_f32(v, 0.0, 0.5).map(|x| c.dead_zone = x).is_some(),
            "vibration" => match parse_bool(v) {
                Some(x) => {
                    c.vibration = if x { 1.0 } else { 0.0 };
                    true
                }
                None => parse_f32(v, 0.0, 1.0).map(|x| c.vibration = x).is_some(),
            },
            "edge_fade" | "borde_suave" => {
                parse_f32(v, 0.0, 0.1).map(|x| c.edge_fade = x).is_some()
            }
            "head_filter" | "filtro_cabeza" => parse_bool(v).map(|x| c.head_filter = x).is_some(),
            "head_dead_zone" | "zona_muerta_cabeza" => parse_f32(v, 0.0, 0.05)
                .map(|x| c.head_dead_zone = x)
                .is_some(),
            "reflex_queue" => {
                let v = match v.to_ascii_lowercase().as_str() {
                    "off" => Some(None),
                    "render" => Some(Some(0)),
                    "ignore" => Some(Some(2)),
                    _ => None,
                };
                v.map(|x| c.reflex_queue = x).is_some()
            }
            "queue_high" | "cola_alta" => parse_bool(v).map(|x| c.queue_high = x).is_some(),
            "stereo_car_far" | "estereo_coche_lejos" => parse_f32(v, 0.0, 100.0)
                .map(|x| c.stereo_car_far = x)
                .is_some(),
            "stereo_thin" | "estereo_fino" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.stereo_thin = x.min(crate::render::THIN_MOST))
                .is_some(),
            "stereo_posts" => parse_bool(v).map(|x| c.stereo_posts = x).is_some(),
            "stereo_steady_wide" => parse_bool(v).map(|x| c.stereo_steady_wide = x).is_some(),
            "stereo_glass" => parse_bool(v).map(|x| c.stereo_glass = x).is_some(),
            "stereo_smooth" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.stereo_smooth = x.min(crate::render::SMOOTH_MOST))
                .is_some(),
            "stereo_steady" => parse_f32(v, 0.0, crate::render::STEADY_MOST)
                .map(|x| c.stereo_steady = x)
                .is_some(),
            "stereo_whole" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.stereo_whole = x.min(4))
                .is_some(),
            "ready_pictures" | "imagenes_listas" => {
                parse_bool(v).map(|x| c.ready_pictures = x).is_some()
            }
            "vibration_limit" | "limite_vibracion" => {
                parse_bool(v).map(|x| c.vibration_limit = x).is_some()
            }
            "vibration_mix" | "mezcla_vibracion" => parse_f32(v, 0.0, 1.0)
                .map(|x| c.vibration_mix = x)
                .is_some(),
            "stereo_depth_nearest" | "profundidad_cercana" => {
                parse_bool(v).map(|x| c.stereo_depth_nearest = x).is_some()
            }
            "fine_filter" | "filtro_fino" => parse_bool(v).map(|x| c.fine_filter = x).is_some(),
            "sharpen" | "nitidez" => parse_f32(v, 0.0, 1.0).map(|x| c.sharpen = x).is_some(),
            "puredark" | "afw" => parse_bool(v).map(|x| c.puredark = x).is_some(),
            "label_by_draw" | "etiqueta_al_dibujar" => {
                parse_bool(v).map(|x| c.label_by_draw = x).is_some()
            }
            "puredark_baseline" | "puredark_separacion" => parse_f32(v, 0.0, 0.2)
                .map(|x| c.puredark_baseline = x)
                .is_some(),
            "aim_eye" | "ojo_apuntar" => parse_eye(v).map(|x| c.aim_eye = x).is_some(),
            "clean_eye" | "ojo_limpio" => parse_eye(v).map(|x| c.clean_eye = x).is_some(),
            "stereo_held_far" => parse_f32(v, 1.0, 50.0)
                .map(|x| c.stereo_held_far = x)
                .is_some(),
            "stereo_held" => parse_held(v).map(|x| c.stereo_held = x).is_some(),
            "fps_lock" | "bloqueo_fps" => match v.to_ascii_lowercase().as_str() {
                "off" | "no" | "false" | "0" | "1" => {
                    c.fps_lock = 0;
                    true
                }
                "half" | "mitad" | "2" => {
                    c.fps_lock = 2;
                    true
                }
                "third" | "tercio" | "3" => {
                    c.fps_lock = 3;
                    true
                }
                "4" => {
                    c.fps_lock = 4;
                    true
                }
                _ => false,
            },
            "fps_lock_sync" | "bloqueo_fps_casco" => {
                parse_bool(v).map(|x| c.fps_lock_sync = x).is_some()
            }
            "aniso16" | "anisotropico16" => parse_bool(v).map(|x| c.aniso16 = x).is_some(),
            "right_grip" | "agarre_derecho" => parse_bool(v).map(|x| c.right_grip = x).is_some(),
            "left_grip" | "agarre_izquierdo" => parse_bool(v).map(|x| c.left_grip = x).is_some(),
            "b_bullet_time" | "b_tiempo_bala" => {
                parse_bool(v).map(|x| c.b_bullet_time = x).is_some()
            }
            "phone_stick" | "palanca_movil" => parse_bool(v).map(|x| c.phone_stick = x).is_some(),
            "wheel_hand" | "volante_mano" => parse_bool(v).map(|x| c.wheel_hand = x).is_some(),
            "wheel_two_hands" | "volante_dos_manos" => {
                parse_bool(v).map(|x| c.wheel_two_hands = x).is_some()
            }
            "grip_wheel" | "rueda_agarre" => parse_bool(v).map(|x| c.grip_wheel = x).is_some(),
            "frame_controller" | "mando_frame" => {
                parse_bool(v).map(|x| c.frame_controller = x).is_some()
            }
            // (Once a setting of this fork; the Steam Frame layout is the only one now.)
            "gamepad_plain" | "mando_simple" => parse_bool(v).is_some(),
            "stick_drive" | "conducir_palanca" => {
                parse_bool(v).map(|x| c.stick_drive = x).is_some()
            }
            "control_mode" | "modo_control" => match v.to_ascii_lowercase().as_str() {
                "motion" | "movimiento" | "hands" | "manos" => {
                    c.control_mode = ControlMode::Motion;
                    true
                }
                "gamepad" | "pad" | "mando" => {
                    c.control_mode = ControlMode::Gamepad;
                    true
                }
                _ => false,
            },
            "move_dir" | "direccion_paso" => match v.to_ascii_lowercase().as_str() {
                "hand" | "mando" | "mano" => {
                    c.move_dir = MoveDir::Hand;
                    true
                }
                "head" | "cabeza" => {
                    c.move_dir = MoveDir::Head;
                    true
                }
                _ => false,
            },
            "stereo" | "estereo" | "3d" => parse_bool(v).map(|x| c.stereo = x).is_some(),
            "stereo_strength" => parse_f32(v, 0.0, 3.0)
                .map(|x| c.stereo_strength = x)
                .is_some(),
            "stereo_near" => parse_f32(v, 0.01, 2.0).map(|x| c.stereo_near = x).is_some(),
            "stereo_max" => parse_f32(v, 0.002, 0.08)
                .map(|x| c.stereo_max = x)
                .is_some(),
            "stereo_steps" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.stereo_steps = x.clamp(8, 160))
                .is_some(),
            "stereo_steps_auto" => parse_bool(v).map(|x| c.stereo_steps_auto = x).is_some(),
            "stereo_quick" => parse_bool(v).map(|x| c.stereo_quick = x).is_some(),
            "stereo_far_depth" => parse_bool(v).map(|x| c.stereo_far_depth = x).is_some(),
            "stereo_width" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.stereo_width = if x == 0 { 0 } else { x.clamp(640, 8192) })
                .is_some(),
            "puredark_fast_hand" => parse_bool(v).map(|x| c.puredark_fast_hand = x).is_some(),
            "puredark_near_fix" => parse_bool(v).map(|x| c.puredark_near_fix = x).is_some(),
            "puredark_near" => parse_f32(v, 0.0, 1.5)
                .map(|x| c.puredark_near = x)
                .is_some(),
            "stereo_show_depth" => parse_bool(v).map(|x| c.stereo_show_depth = x).is_some(),
            "stereo_bars" => parse_f32(v, 0.0, 0.2).map(|x| c.stereo_bars = x).is_some(),
            "stereo_hooks" => parse_bool(v).map(|x| c.stereo_hooks = x).is_some(),
            "stereo_alternate" | "ojos_alternos" => {
                parse_bool(v).map(|x| c.stereo_alternate = x).is_some()
            }
            "stereo_alternate_pure" | "ojos_alternos_puros" => {
                parse_bool(v).map(|x| c.stereo_alternate_pure = x).is_some()
            }
            "lens_view" => parse_bool(v).map(|x| c.lens_view = x).is_some(),
            "own_other_eye" => parse_bool(v).map(|x| c.own_other_eye = x).is_some(),
            "dlss_per_eye" | "dlss_por_ojo" => parse_bool(v).map(|x| c.dlss_per_eye = x).is_some(),
            "dlss_center" | "dlss_centro" => parse_center(v).map(|x| c.dlss_center = x).is_some(),
            "dlss_center_edges" => parse_f32(v, 0.5, 1.0)
                .map(|x| c.dlss_center_edges = x)
                .is_some(),
            "dlss_center_show" => parse_bool(v).map(|x| c.dlss_center_show = x).is_some(),
            "dlss_center_thin" => parse_bool(v).map(|x| c.dlss_center_thin = x).is_some(),
            "dlss_center_follow_fast" => parse_bool(v)
                .map(|x| c.dlss_center_follow_fast = x)
                .is_some(),
            "dlss_center_eyes_offset" => parse_offset(v)
                .map(|x| c.dlss_center_eyes_offset = x)
                .is_some(),
            "dlss_center_lost" => parse_lost(v).map(|x| c.dlss_center_lost = x).is_some(),
            "dlss_center_follow" => match v.to_ascii_lowercase().as_str() {
                "ahead" | "frente" => {
                    c.dlss_center_follow = CenterFollow::Ahead;
                    true
                }
                "eyes" | "ojos" => {
                    c.dlss_center_follow = CenterFollow::Eyes;
                    true
                }
                _ => {
                    let off = parse_bool(v) == Some(false);
                    if off {
                        c.dlss_center_follow = CenterFollow::Off;
                    }
                    off
                }
            },
            "dlss_timing" => parse_bool(v).map(|x| c.dlss_timing = x).is_some(),
            "host_timing" => parse_bool(v).map(|x| c.host_timing = x).is_some(),
            "game_masks" => parse_bool(v).map(|x| c.game_masks = x).is_some(),
            "hair_sun_shadow" => parse_bool(v).map(|x| c.hair_sun_shadow = x).is_some(),
            "move_between" => match (v.to_ascii_lowercase().as_str(), parse_bool(v)) {
                ("redraw", _) => {
                    c.move_between = MoveBetween::Redraw;
                    true
                }
                ("all", _) => {
                    c.move_between = MoveBetween::All;
                    true
                }
                ("wait", _) => {
                    c.move_between = MoveBetween::Wait;
                    true
                }
                ("wait_always", _) => {
                    c.move_between = MoveBetween::WaitAlways;
                    true
                }
                (_, Some(on)) => {
                    c.move_between = if on {
                        MoveBetween::On
                    } else {
                        MoveBetween::Off
                    };
                    true
                }
                _ => false,
            },
            "move_wait" => match v.to_ascii_lowercase().as_str() {
                "driving" => {
                    c.move_wait = MoveWait::Driving;
                    true
                }
                "always" => {
                    c.move_wait = MoveWait::Always;
                    true
                }
                _ => false,
            },
            "wait_older" => parse_bool(v).map(|x| c.wait_older = x).is_some(),
            "wait_even" => parse_bool(v).map(|x| c.wait_even = x).is_some(),
            "move_shadows" => parse_bool(v).map(|x| c.move_shadows = x).is_some(),
            "shadows_on_road" => parse_bool(v).map(|x| c.shadows_on_road = x).is_some(),
            "move_hair" => parse_bool(v).map(|x| c.move_hair = x).is_some(),
            "move_round" => parse_bool(v).map(|x| c.move_round = x).is_some(),
            "move_corners" => parse_corners(v).map(|x| c.move_corners = x).is_some(),
            "move_glass" => parse_bool(v).map(|x| c.move_glass = x).is_some(),
            "move_outlines" => parse_bool(v).map(|x| c.move_outlines = x).is_some(),
            "move_again" => parse_bool(v).map(|x| c.move_again = x).is_some(),
            "move_passing" => parse_bool(v).map(|x| c.move_passing = x).is_some(),
            "move_crisp" => parse_f32(v, 0.5, 1.0).map(|x| c.move_crisp = x).is_some(),
            "shadows_own" => parse_bool(v).map(|x| c.shadows_own = x).is_some(),
            "stereo_fill" => parse_f32(v, 0.0, 1.0).map(|x| c.stereo_fill = x).is_some(),
            "stereo_fill_margin" => parse_f32(v, 0.0, 16.0)
                .map(|x| c.stereo_fill_margin = x)
                .is_some(),
            "stereo_fill_blur" => parse_f32(v, 0.0, 32.0)
                .map(|x| c.stereo_fill_blur = x)
                .is_some(),
            "stereo_fill_wide" => parse_f32(v, 0.0, 4.0)
                .map(|x| c.stereo_fill_wide = x)
                .is_some(),
            "stereo_knee" => parse_f32(v, 0.0, 1.0).map(|x| c.stereo_knee = x).is_some(),
            "ui_panel" | "panel_hud" => parse_bool(v).map(|x| c.ui_panel = x).is_some(),
            "ui_capture" | "hud_propio" => parse_bool(v).map(|x| c.ui_capture = x).is_some(),
            "start_fixes" => parse_bool(v).map(|x| c.start_fixes = x).is_some(),
            "hdr_off" => parse_bool(v).map(|x| c.hdr_off = x).is_some(),
            "ui_distance" => parse_f32(v, 0.4, 5.0).map(|x| c.ui_distance = x).is_some(),
            "ui_width" => parse_f32(v, 0.2, 6.0).map(|x| c.ui_width = x).is_some(),
            "ui_wrist" => parse_bool(v).map(|x| c.ui_wrist = x).is_some(),
            "marks_behind" => parse_bool(v).map(|x| c.marks_behind = x).is_some(),
            "ui_dash" => parse_bool(v).map(|x| c.ui_dash = x).is_some(),
            "ui_dash_right" => parse_f32(v, -1.0, 1.0)
                .map(|x| c.ui_dash_right = x)
                .is_some(),
            "ui_dash_up" => parse_f32(v, -1.0, 1.0).map(|x| c.ui_dash_up = x).is_some(),
            "ui_dash_ahead" => parse_f32(v, 0.2, 2.0)
                .map(|x| c.ui_dash_ahead = x)
                .is_some(),
            "ui_dash_width" => parse_f32(v, 0.05, 1.0)
                .map(|x| c.ui_dash_width = x)
                .is_some(),
            "markers_in_world" => parse_bool(v).map(|x| c.markers_in_world = x).is_some(),
            "ui_height" => parse_f32(v, -2.0, 2.0).map(|x| c.ui_height = x).is_some(),
            "ui_follow_deg" => parse_f32(v, 0.0, 90.0)
                .map(|x| c.ui_follow_deg = x)
                .is_some(),
            "ui_games" => parse_games(v).map(|x| c.ui_games = x).is_some(),
            "minigame_log" => parse_bool(v).map(|x| c.minigame_log = x).is_some(),
            "ui_calm" => parse_f32(v, 0.0, 1.0).map(|x| c.ui_calm = x).is_some(),
            "ui_alpha" => match v.to_ascii_lowercase().as_str() {
                "0" | "premultiplied" | "premultiplicado" => {
                    c.ui_alpha = 0;
                    true
                }
                "1" | "straight" | "normal" => {
                    c.ui_alpha = 1;
                    true
                }
                "2" | "inverted" | "invertido" => {
                    c.ui_alpha = 2;
                    true
                }
                _ => false,
            },
            "ui_brightness" => parse_f32(v, 0.2, 3.0)
                .map(|x| c.ui_brightness = x)
                .is_some(),
            "ui_hide_reticle" => parse_bool(v).map(|x| c.ui_hide_reticle = x).is_some(),
            "ui_reticle_size" => parse_f32(v, 0.0, 0.2)
                .map(|x| c.ui_reticle_size = x)
                .is_some(),
            "ui_pixels" => v
                .parse::<u32>()
                .ok()
                .map(|x| c.ui_pixels = x.clamp(640, 4096))
                .is_some(),
            "net_pad" => parse_bool(v).map(|x| c.net_pad = x).is_some(),
            "net_pad_port" => v
                .parse::<u16>()
                .ok()
                .filter(|x| *x >= 1024)
                .map(|x| c.net_pad_port = x)
                .is_some(),
            "net_pad_rumble" => match parse_bool(v) {
                Some(x) => {
                    c.net_pad_rumble = if x { 1.0 } else { 0.0 };
                    true
                }
                None => parse_f32(v, 0.0, 1.0)
                    .map(|x| c.net_pad_rumble = x)
                    .is_some(),
            },
            // Kept apart (`parse_net_pad_key`): not part of what is copied and logged.
            "net_pad_key" => true,
            "runtime_json" => {
                // A Windows path: taken whole (a `#` in it is not a comment).
                runtime = line
                    .split_once('=')
                    .map(|(_, v)| v.trim().trim_matches('"').trim().to_string())
                    .unwrap_or_default();
                true
            }
            _ => false,
        };
        if !ok && (k.contains("key") || k.contains("pad")) {
            // It may be `net_pad_key` misspelt: its value stays out of the log.
            bad.push(format!("line {}: `{k} = ...` not understood", i + 1));
        } else if !ok {
            bad.push(format!("line {}: `{}` not understood", i + 1, line));
        }
    }
    (c, runtime, bad)
}

/// Reads the settings file if it is new or has changed. `first`: log the settings even when
/// there is no file.
pub(crate) fn load(first: bool) {
    // `vivr_host.toml`; the old name `viper_vr_host.toml` is still read when the new file is missing.
    let dir = crate::logger::dir();
    let new = dir.join("vivr_host.toml");
    let old = dir.join("viper_vr_host.toml");
    let path = if !new.exists() && old.exists() {
        old
    } else {
        new
    };
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    {
        let Ok(mut last) = STAMP.lock() else { return };
        if !first && *last == stamp {
            return;
        }
        *last = stamp;
    }
    let (c, runtime, bad) = match std::fs::read_to_string(&path) {
        Ok(text) => {
            if let Ok(mut k) = NET_PAD_KEY.write() {
                *k = parse_net_pad_key(&text);
            }
            parse(&text)
        }
        Err(_) => (Config::DEFAULT, String::new(), Vec::new()),
    };
    if let Ok(mut r) = RUNTIME_JSON.write() {
        *r = runtime.clone();
    }
    for b in bad {
        crate::log!("settings: {b}");
    }
    let c = update(|cur| *cur = c);
    crate::log!(
        "settings ({}): enabled={} mode={:?} delay_frames={} fov_v_deg={} fov_margin={} image_scale={} fov_horizontal={} screen={}m at {}m predict_ms={} stats={} hotkeys={} controllers={} dead_zone={} vibration={} right_grip={} left_grip={} b_bullet_time={} phone_stick={} stick_drive={} wheel_hand={} move_dir={:?} stereo={} (strength {} near {} max {} steps {} width {} show_depth {} bars {} hooks {} fill {} fill_margin {}px fill_blur {}px alternate {} pure {}) ui_panel={} ({}m wide at {}m, {}m up, follows past {} deg, {} px, alpha {}, brightness {}, reticle hidden {} size {}) runtime_json={}",
        if stamp.is_some() { "vivr_host.toml" } else { "defaults, no vivr_host.toml" },
        c.enabled,
        c.mode,
        c.delay_frames,
        c.fov_v_deg,
        c.fov_margin,
        c.image_scale,
        c.fov_horizontal,
        c.screen_width,
        c.screen_distance,
        c.predict_ms,
        c.stats,
        c.hotkeys,
        c.controllers,
        c.dead_zone,
        c.vibration,
        c.right_grip,
        c.left_grip,
        c.b_bullet_time,
        c.phone_stick,
        c.stick_drive,
        c.wheel_hand,
        c.move_dir,
        c.stereo,
        c.stereo_strength,
        c.stereo_near,
        c.stereo_max,
        c.stereo_steps,
        c.stereo_width,
        c.stereo_show_depth,
        c.stereo_bars,
        c.stereo_hooks,
        c.stereo_fill,
        c.stereo_fill_margin,
        c.stereo_fill_blur,
        c.stereo_alternate,
        c.stereo_alternate_pure,
        c.ui_panel,
        c.ui_width,
        c.ui_distance,
        c.ui_height,
        c.ui_follow_deg,
        c.ui_pixels,
        c.ui_alpha,
        c.ui_brightness,
        c.ui_hide_reticle,
        c.ui_reticle_size,
        if runtime.is_empty() { "(the system's)" } else { runtime.as_str() }
    );
    crate::log!(
        "settings (0.5.52): square_view={} square_margin={} square_turn_ms={}",
        c.square_view,
        c.square_margin,
        c.square_turn_ms
    );
    crate::log!("settings (0.5.107): lens_view={}", c.lens_view);
    crate::log!("settings (0.5.60): dlss_per_eye={}", c.dlss_per_eye);
    crate::log!(
        "settings (0.5.112): dlss_center={} dlss_center_edges={} dlss_center_show={} dlss_timing={}",
        c.dlss_center,
        c.dlss_center_edges,
        c.dlss_center_show,
        c.dlss_timing
    );
    crate::log!(
        "settings (0.5.121): dlss_center_follow={:?} dlss_center_follow_fast={} dlss_center_lost={:?}",
        c.dlss_center_follow,
        c.dlss_center_follow_fast,
        c.dlss_center_lost
    );
    crate::log!("settings: dlss_center_thin={}", c.dlss_center_thin);
    // (What it is comes from the eyes: only whether there is one.)
    crate::log!(
        "settings (0.5.136): dlss_center_eyes_offset {}",
        if c.dlss_center_eyes_offset == [0.0; 2] {
            "= 0: the sharp spot is where the headset says that you look"
        } else {
            "is set: the sharp spot was lined up"
        }
    );
    crate::log!("settings (0.5.62): own_other_eye={}", c.own_other_eye);
    crate::log!("settings (0.5.63): wheel_two_hands={}", c.wheel_two_hands);
    crate::log!("settings (0.5.70): start_fixes={}", c.start_fixes);
    crate::log!("settings (0.5.113): hdr_off={}", c.hdr_off);
    crate::log!(
        "settings (0.5.116): queue_high={} ready_pictures={} stereo_car_far={}",
        c.queue_high,
        c.ready_pictures,
        c.stereo_car_far
    );
    crate::log!(
        "settings: stereo_thin={} stereo_posts={} stereo_glass={}",
        c.stereo_thin,
        c.stereo_posts,
        c.stereo_glass
    );
    crate::log!(
        "settings: stereo_held={:?} stereo_held_far={}",
        c.stereo_held,
        c.stereo_held_far
    );
    crate::log!(
        "settings: ui_calm={} ui_games={:?} minigame_log={}",
        c.ui_calm,
        c.ui_games,
        c.minigame_log
    );
    crate::log!("settings (0.5.123): stereo_smooth={}", c.stereo_smooth);
    crate::log!(
        "settings (0.5.124): stereo_steady={} stereo_steady_wide={}",
        c.stereo_steady,
        c.stereo_steady_wide
    );
    crate::log!(
        "settings (0.5.126): stereo_whole={} steer_calm={} menu_open={:?}",
        c.stereo_whole,
        c.steer_calm,
        c.menu_open
    );
    crate::log!(
        "settings (0.5.117): stereo_fill_wide={} stereo_knee={} stereo_steps_auto={} host_timing={}",
        c.stereo_fill_wide,
        c.stereo_knee,
        c.stereo_steps_auto,
        c.host_timing
    );
    crate::log!(
        "settings (0.5.125): move_between={:?} move_wait={:?} wait_older={} wait_even={} move_shadows={} shadows_on_road={} move_hair={} move_round={} move_corners={:?} move_glass={} move_outlines={} move_again={} move_passing={} move_crisp={}",
        c.move_between,
        c.move_wait,
        c.wait_older,
        c.wait_even,
        c.move_shadows,
        c.shadows_on_road,
        c.move_hair,
        c.move_round,
        c.move_corners,
        c.move_glass,
        c.move_outlines,
        c.move_again,
        c.move_passing,
        c.move_crisp
    );
    crate::log!("settings: shadows_own={}", c.shadows_own);
    crate::log!("settings (0.5.127): hand_steady={}", c.hand_steady);
    crate::log!("settings: head_lead={:?}", c.head_lead);
    crate::log!(
        "settings: game_masks={} hair_sun_shadow={} (read when the game starts)",
        c.game_masks,
        c.hair_sun_shadow
    );
    crate::log!(
        "settings (0.5.118): stereo_quick={} square_turn_need={}",
        c.stereo_quick,
        c.square_turn_need
    );
    crate::log!("settings (0.5.119): view_top={}", c.view_top);
    {
        let (strength, max, knee) = c.depth_in_use();
        crate::log!(
            "settings: stereo_far_depth={} (in use: stereo_strength {strength}, stereo_max {max}, stereo_knee {knee})",
            c.stereo_far_depth
        );
    }
    crate::log!("settings: frame_controller={}", c.frame_controller);
    crate::log!(
        "settings: control_mode={}",
        match c.control_mode {
            ControlMode::Motion => "motion (the hands play: every gesture as its own setting says)",
            ControlMode::Gamepad =>
                "gamepad (the pad as in the flat game, the controllers' or a real one: wheel_hand, wheel_two_hands, grip_wheel, stick_drive and b_bullet_time read as off, the grips are LB and RB, B is B, move_dir is head)",
        }
    );
    crate::log!(
        "settings: marks_behind={} ui_dash={} ui_dash_right={} ui_dash_up={} ui_dash_ahead={} ui_dash_width={}",
        c.marks_behind,
        c.ui_dash,
        c.ui_dash_right,
        c.ui_dash_up,
        c.ui_dash_ahead,
        c.ui_dash_width
    );
    crate::log!("settings (0.5.19): puredark={} puredark_baseline={} (0 = the headset's IPD) puredark_near={} puredark_fast_hand={}", c.puredark, c.puredark_baseline, c.puredark_near, c.puredark_fast_hand);
    crate::log!(
        "settings: net_pad={} net_pad_port={} net_pad_rumble={} net_pad_key {}",
        c.net_pad,
        c.net_pad_port,
        c.net_pad_rumble,
        if net_pad_key().is_empty() {
            "empty"
        } else {
            "set"
        }
    );
    crate::netpad::settings_read();
}

/// (0.5.113) From `DllMain`, before the runtime reads its settings (the mods are loaded first).
///
/// With HDR on in the runtime's settings the game's picture is HDR10 (format 24, PQ), which the
/// headset shows as it comes: grey and dull. The game then also puts its HUD on with other shaders,
/// which `titleui` does not know: the HUD stayed in the picture of each eye and flickered. The
/// runtime's environment variables win over its settings file, which stays as the player has it.
pub(crate) fn hdr_off() {
    let c = get();
    if c.enabled && c.hdr_off {
        // `SetEnvironmentVariableW`: allowed under the loader lock.
        std::env::set_var("LARP_HDR", "0");
        crate::log!("HDR off for this run (LARP_HDR=0): the headset has no HDR (hdr_off)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_eye_can_be_left_as_it_is() {
        for (word, eye) in [("left", -1), ("right", 1), ("off", 0), ("derecho", 1)] {
            let (c, _, bad) = parse(&format!("clean_eye = \"{word}\"\naim_eye = \"right\""));
            assert_eq!((c.clean_eye, c.aim_eye), (eye, 1), "{bad:?}");
        }
        assert_eq!(parse("clean_eye = \"both\"").0.clean_eye, 0);
    }

    #[test]
    fn the_head_is_led_only_when_asked() {
        assert_eq!(Config::DEFAULT.head_lead, HeadLead::Off);
        for (word, how, turn, place) in [
            ("off", HeadLead::Off, false, false),
            ("place", HeadLead::Place, false, true),
            ("turn", HeadLead::Turn, true, false),
            ("both", HeadLead::Both, true, true),
        ] {
            let (c, _, bad) = parse(&format!("head_lead = \"{word}\""));
            assert!(c.head_lead == how && bad.is_empty(), "{word}: {bad:?}");
            assert_eq!((how.turn(), how.place()), (turn, place));
        }
        assert_eq!(parse("head_lead = 3").2.len(), 1);
    }

    #[test]
    fn what_is_held_has_its_own_depth() {
        assert_eq!(Config::DEFAULT.stereo_held, HeldDepth::Aim);
        for (word, how) in [
            ("full", HeldDepth::Full),
            ("flat", HeldDepth::Flat),
            ("still", HeldDepth::Still),
            ("aim", HeldDepth::Aim),
        ] {
            let (c, _, bad) = parse(&format!("stereo_held = \"{word}\""));
            assert!(c.stereo_held == how && bad.is_empty(), "{word}: {bad:?}");
        }
        let (c, _, bad) = parse("stereo_held_far = 10");
        assert!(c.stereo_held_far == 10.0 && bad.is_empty());
        for (word, how) in [
            ("off", UiGames::Off),
            ("whole", UiGames::Whole),
            ("phone", UiGames::Phone),
        ] {
            let (c, _, bad) = parse(&format!("ui_games = \"{word}\""));
            assert!(c.ui_games == how && bad.is_empty(), "{word}: {bad:?}");
        }
        // At a lock or the wires nothing is cut; the phone's aimer alone only if asked for.
        let (off, whole, phone) = (UiGames::Off, UiGames::Whole, UiGames::Phone);
        assert!(!off.corner_stays(true) && !off.middle_stays(true, true));
        assert!(whole.corner_stays(true) && whole.middle_stays(true, true));
        assert!(!whole.corner_stays(false) && !whole.middle_stays(false, true));
        assert!(!phone.corner_stays(false) && phone.middle_stays(false, true));
        let (c, _, bad) = parse("stereo_held = 0.5");
        assert!(c.stereo_held == HeldDepth::Aim && bad.len() == 1);
    }

    #[test]
    fn reads_values_and_reports_bad_lines() {
        let text = "\u{feff}# VR\nenabled = si\nmode = \"pantalla\"   # flat\ndelay_frames = 99\nimage_scale = 1,25\nfov_v_deg = abc\nnonsense\nruntime_json = \"C:\\Program Files\\X #1\\rt.json\"\n";
        let (c, runtime, bad) = parse(text);
        assert!(c.enabled);
        assert_eq!(c.mode, Mode::Screen);
        assert_eq!(c.delay_frames, MAX_DELAY);
        assert!((c.image_scale - 1.25).abs() < 1e-6);
        assert_eq!(c.fov_v_deg, 0.0);
        assert_eq!(runtime, "C:\\Program Files\\X #1\\rt.json");
        assert_eq!(bad.len(), 2, "{bad:?}");
        let (c, _, bad) = parse("mandos = no\ndead_zone = 0,2\nvibration = 0.5\n");
        assert!(!c.controllers && bad.is_empty());
        assert!((c.dead_zone - 0.2).abs() < 1e-6 && (c.vibration - 0.5).abs() < 1e-6);
        assert_eq!(parse("vibration = off").0.vibration, 0.0);
        let (c, _, bad) = parse("puredark = si\npuredark_baseline = 0,064\n");
        assert!(c.puredark && (c.puredark_baseline - 0.064).abs() < 1e-6 && bad.is_empty());
        assert!(parse("own_other_eye = true\n").0.own_other_eye && !parse("").0.own_other_eye);
        assert!(parse("lens_view = true\n").0.lens_view && !parse("").0.lens_view);
        assert!(parse("dlss_per_eye = true\n").0.dlss_per_eye && !parse("").0.dlss_per_eye);
        let center = |v: &str| parse(&format!("dlss_center = {v}\n")).0.dlss_center;
        assert_eq!(
            [
                center("0.5"),
                center("0"),
                center("off"),
                center("0,1"),
                center("3")
            ],
            [0.5, 0.0, 0.0, 0.3, 0.7]
        );
        let c = parse("").0;
        assert!(c.dlss_center == 0.0 && !c.dlss_timing && !c.dlss_center_show);
        // (0.5.121) What the box is round, once there is one: where the eyes look.
        assert_eq!(c.dlss_center_follow, CenterFollow::Eyes);
        for (v, want) in [
            ("ahead", CenterFollow::Ahead),
            ("\"Eyes\"", CenterFollow::Eyes),
            ("ojos", CenterFollow::Eyes),
            ("off", CenterFollow::Off),
        ] {
            let (c, _, bad) = parse(&format!("dlss_center_follow = {v}\n"));
            assert!(c.dlss_center_follow == want && bad.is_empty(), "{v}");
        }
        assert_eq!(parse("dlss_center_follow = nose\n").2.len(), 1);
        let thin = |v: &str| parse(v).0.dlss_center_thin;
        assert!(!thin("dlss_center_thin = false\n") && thin(""));
        let fast = |v: &str| parse(v).0.dlss_center_follow_fast;
        assert!(fast("dlss_center_follow_fast = true\n") && !fast(""));
        let lost = |v: &str| {
            parse(&format!("dlss_center_lost = {v}\n"))
                .0
                .dlss_center_lost
        };
        assert_eq!(lost("\"stay\""), CenterLost::Stay);
        assert_eq!(lost("Ahead"), CenterLost::Ahead);
        assert!(lost("whole") == CenterLost::Whole && lost("nose") == CenterLost::Whole);
        // Two numbers, or none; no further than its limit, and nothing else.
        let offset = |v: &str| {
            let (c, _, bad) = parse(&format!("dlss_center_eyes_offset = {v}\n"));
            (c.dlss_center_eyes_offset, bad.len())
        };
        assert_eq!(offset("\"-3.5 2\"  # right, up"), ([-3.5, 2.0], 0));
        assert_eq!(offset("0"), ([0.0; 2], 0));
        assert!(offset("\"40 0\"").0[0] <= crate::lineup::MOST + 1e-3);
        for v in ["3", "\"1 2 3\"", "\"1 x\"", "left", "\"nan 1\""] {
            assert_eq!(offset(v), ([0.0; 2], 1), "{v}");
        }
        let side = |v: &str| parse(&format!("square_margin = {v}\n")).0.square_margin;
        assert_eq!([side("0.5"), side("0.1"), side("9")], [0.5, 0.5, 1.5]);
        assert!(!parse("start_fixes = false\n").0.start_fixes && parse("").0.start_fixes);
        let thin = |v: &str| parse(&format!("stereo_thin = {v}\n")).0.stereo_thin;
        assert_eq!(
            [thin("2"), thin("99"), thin("x"), parse("").0.stereo_thin],
            [2, 8, 2, 2]
        );
        assert!(!parse("stereo_posts = false\n").0.stereo_posts && parse("").0.stereo_posts);
        let wide = |v: &str| parse(v).0.stereo_steady_wide;
        assert!(wide("") && !wide("stereo_steady_wide = false\n"));
        assert!(!parse("stereo_glass = false\n").0.stereo_glass && parse("").0.stereo_glass);
        assert!(!parse("marks_behind = false\n").0.marks_behind && parse("").0.marks_behind);
        let smooth = |v: &str| parse(&format!("stereo_smooth = {v}\n")).0.stereo_smooth;
        assert_eq!(
            [
                smooth("3"),
                smooth("99"),
                smooth("x"),
                parse("").0.stereo_smooth
            ],
            [3, 8, 3, 3]
        );
        let opens = |v: &str| {
            let c = parse(&format!("menu_open = {v}\n")).0.menu_open;
            (c.button(), c.sticks())
        };
        assert_eq!(opens("\"button\""), (true, false));
        assert_eq!(opens("Sticks"), (false, true));
        // A way in is never lost: what is not known is both.
        assert!(["both", "none", "\"\""].map(opens) == [(true, true); 3]);
        assert_eq!(parse("").0.menu_open, MenuOpen::Both);
        let calm = |v: &str| parse(&format!("steer_calm = {v}\n")).0.steer_calm;
        assert_eq!(["off", "low", "\"medium\"", "high"].map(calm), [0, 1, 2, 3]);
        let whole = |v: &str| parse(&format!("stereo_whole = {v}\n")).0.stereo_whole;
        assert!(whole("1") == 1 && whole("4") == 4 && whole("9") == 4 && whole("x") == 0);
        assert!(parse("").0.stereo_whole == 0);
        let hands = |v: &str| parse(&format!("hand_steady = {v}\n")).0.hand_steady;
        assert_eq!(
            ["0", "0.5", "1", "-1", "7", "x"].map(hands),
            [0.0, 0.5, 1.0, 0.0, 1.0, 0.75]
        );
        let steady = |v: &str| parse(&format!("stereo_steady = {v}\n")).0.stereo_steady;
        assert_eq!([steady("0.5"), steady("9"), steady("x")], [0.5, 0.95, 0.85]);
        assert!(!parse("hdr_off = false\n").0.hdr_off && parse("").0.hdr_off);
        // (0.5.117) On as they come, but for the measuring, and kept in their ranges.
        let c = parse("").0;
        assert!(c.stereo_fill_wide == 2.0 && c.stereo_knee == 1.0);
        assert!(c.stereo_steps_auto && !c.host_timing);
        assert!(!parse("stereo_steps_auto = false").0.stereo_steps_auto);
        // (0.5.125) It waits everywhere as it comes; its draws are always measured.
        let between = |v: &str| parse(&format!("move_between = {v}\n"));
        assert!(c.move_between == MoveBetween::WaitAlways && c.times_card());
        assert!(!between("false").0.times_card());
        let (redraw, _, bad) = between("\"redraw\"");
        assert!(redraw.move_between == MoveBetween::Redraw && redraw.times_card());
        assert!(bad.is_empty() && between("false").2.is_empty());
        assert_eq!(between("false").0.move_between, MoveBetween::Off);
        assert_eq!(between("sideways").2.len(), 1);
        assert_eq!(between("true").0.move_between, MoveBetween::On);
        let all = between("\"all\"").0.move_between;
        assert!(all == MoveBetween::All && all.moves() && !MoveBetween::Redraw.moves());
        // (0.5.129) Waiting: everywhere as it comes; "wait" in cars alone unless asked for on foot too.
        assert_eq!(c.move_wait, MoveWait::Driving);
        for (text, on_foot, in_car) in [
            ("", true, true),
            ("move_between = \"wait\"", false, true),
            (
                "move_between = \"wait\"\nmove_wait = \"always\"",
                true,
                true,
            ),
            (
                "move_wait = \"driving\"\nmove_between = \"wait_always\"",
                true,
                true,
            ),
            (
                "move_between = \"all\"\nmove_wait = \"always\"",
                false,
                false,
            ),
            (
                "move_between = \"redraw\"\nmove_wait = \"always\"",
                false,
                false,
            ),
        ] {
            let (c, _, bad) = parse(text);
            assert!(bad.is_empty(), "{text}");
            assert_eq!([c.waits(false), c.waits(true)], [on_foot, in_car], "{text}");
        }
        assert!(between("\"wait\"").0.move_between.moves());
        assert_eq!(parse("move_wait = sometimes\n").2.len(), 1);
        assert!(c.wait_older && !parse("wait_older = false\n").0.wait_older);
        assert!(c.wait_even && !parse("wait_even = false\n").0.wait_even);
        let shadows = |v: &str| parse(&format!("move_shadows = {v}\n")).0.move_shadows;
        assert!(c.move_shadows && shadows("true") && !shadows("false"));
        let road = |v: &str| parse(&format!("shadows_on_road = {v}\n")).0.shadows_on_road;
        assert!(c.shadows_on_road && road("true") && !road("false"));
        let hair = |v: &str| parse(&format!("move_hair = {v}\n")).0.move_hair;
        assert!(c.move_hair && hair("true") && !hair("false"));
        let round = |v: &str| parse(&format!("move_round = {v}\n")).0.move_round;
        assert!(c.move_round && round("true") && !round("false"));
        assert!(c.move_glass && !parse("move_glass = false\n").0.move_glass);
        let outlines = |v: &str| parse(&format!("move_outlines = {v}\n")).0.move_outlines;
        assert!(c.move_outlines && outlines("true") && !outlines("false"));
        assert!(c.move_again && !parse("move_again = false\n").0.move_again);
        assert!(c.move_crisp == 0.5 && parse("move_crisp = 0.75\n").0.move_crisp == 0.75);
        assert!(c.move_passing && !parse("move_passing = false\n").0.move_passing);
        assert!(c.shadows_own && !parse("shadows_own = false\n").0.shadows_own);
        let corners = |v: &str| parse(&format!("move_corners = {v}\n")).0.move_corners;
        assert_eq!(c.move_corners, Corners::On);
        assert_eq!(
            ["true", "false", "\"car\"", "x"].map(corners),
            [Corners::On, Corners::Off, Corners::Car, Corners::On]
        );
        // (0.5.118) On unless turned off: the picture is the same.
        assert!(c.stereo_quick && !parse("stereo_quick = false").0.stereo_quick);
        assert!(c.square_turn_need && !parse("square_turn_need = false").0.square_turn_need);
        // (0.5.119) The whole height unless asked for, and kept in its range.
        let top = |v: &str| parse(&format!("view_top = {v}\n")).0.view_top;
        assert_eq!(
            [top("0,8"), top("0.1"), top("2"), top("x"), c.view_top],
            [0.8, 0.4, 1.0, 1.0, 1.0]
        );
        let (c, _, bad) = parse(
            "stereo_fill_wide = 9\nstereo_knee = 0,5\nstereo_steps_auto = true\nhost_timing = true\n",
        );
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.stereo_fill_wide == 4.0 && c.stereo_knee == 0.5);
        assert!(c.stereo_steps_auto && c.host_timing);
        assert_eq!(parse("").0.move_dir, MoveDir::Hand);
        assert_eq!(
            parse("direccion_paso = \"cabeza\"").0.move_dir,
            MoveDir::Head
        );
        assert_eq!(parse("move_dir = mando").0.move_dir, MoveDir::Hand);
        assert_eq!(parse("move_dir = sideways").2.len(), 1);
    }

    #[test]
    fn more_depth_far_away_changes_what_is_used_and_not_what_is_set() {
        // On, as it comes. Off: exactly the set values.
        assert!(Config::DEFAULT.stereo_far_depth);
        let off = "stereo_far_depth = false\nstereo_knee = 0\n";
        let (c, _, bad) = parse(&format!("{off}stereo_strength = 0.2\nstereo_max = 0.015\n"));
        assert!(bad.is_empty() && !c.stereo_far_depth);
        assert_eq!(c.depth_in_use(), (0.2, 0.015, 0.0));
        // On: twice the strength, a small most, the knee on. The lines stay as they were.
        let (c, _, bad) = parse(
            "stereo_strength = 0.2\nstereo_max = 0.015\nstereo_knee = 0\nstereo_far_depth = true\n",
        );
        assert!(bad.is_empty() && c.stereo_far_depth);
        let (s, m, k) = c.depth_in_use();
        assert!((s - 0.4).abs() < 1e-6 && m == FAR_DEPTH_MAX && k == FAR_DEPTH_KNEE);
        assert!(c.stereo_strength == 0.2 && c.stereo_max == 0.015 && c.stereo_knee == 0.0);
        // No more than 1, never less than set, a smaller most and a set knee kept; 0 stays 0.
        let with = |text: &str| {
            parse(&format!("stereo_far_depth = true\n{text}"))
                .0
                .depth_in_use()
        };
        assert_eq!(with("stereo_strength = 0.8").0, 1.0);
        assert_eq!(with("stereo_strength = 1.5").0, 1.5);
        assert_eq!(with("stereo_strength = 0").0, 0.0);
        assert_eq!(with("stereo_max = 0.003").1, 0.003);
        assert_eq!(with("stereo_knee = 0.5").2, 0.5);
    }

    #[test]
    fn gamepad_mode_is_over_the_gestures_and_changes_none() {
        // Nothing said: Motion, and every setting as its own line says.
        let (c, _, bad) = parse("wheel_hand = true\nright_grip = false\nmove_dir = hand\n");
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(c.control_mode, ControlMode::Motion);
        let p = c.played();
        assert!(p.wheel_hand && p.wheel_two_hands && p.grip_wheel && p.stick_drive);
        assert!(p.b_bullet_time && !p.right_grip && p.left_grip);
        assert_eq!(p.move_dir, MoveDir::Hand);
        // Gamepad: the gestures read as off and the pad is a pad, whatever their lines say.
        let text = "control_mode = \"Gamepad\"\nwheel_hand = true\nwheel_two_hands = true\ngrip_wheel = true\nright_grip = false\nleft_grip = false\nmove_dir = hand\n";
        let (c, _, bad) = parse(text);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.gamepad());
        let p = c.played();
        assert!(!p.wheel_hand && !p.wheel_two_hands && !p.grip_wheel && !p.stick_drive);
        assert!(!p.b_bullet_time && p.right_grip && p.left_grip);
        assert_eq!(p.move_dir, MoveDir::Head);
        // What is not a gesture stays the player's.
        assert!(p.phone_stick && p.controllers && p.dead_zone == c.dead_zone);
        // The lines themselves are kept: back in Motion each is as it was.
        assert!(c.wheel_hand && c.grip_wheel && !c.right_grip && !c.left_grip);
        let back = Config {
            control_mode: ControlMode::Motion,
            ..c
        }
        .played();
        assert!(back.wheel_hand && back.wheel_two_hands && back.grip_wheel && back.stick_drive);
        assert!(!back.right_grip && !back.left_grip && back.move_dir == MoveDir::Hand);
        // The words, and one that is none.
        assert!(parse("modo_control = mando").0.gamepad());
        assert!(!parse("control_mode = motion").0.gamepad());
        assert_eq!(parse("control_mode = keyboard").2.len(), 1);
    }

    #[test]
    fn reads_the_stereo_settings() {
        let (c, _, bad) = parse("estereo = si\nstereo_strength = 1,5\nstereo_near = 0.15\nstereo_max = 0.5\nstereo_steps = 4\nstereo_width = 0\nstereo_hooks = no\n");
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.stereo && !c.stereo_hooks && c.stereo_width == 0 && c.stereo_steps == 8);
        assert!(
            (c.stereo_strength - 1.5).abs() < 1e-6
                && (c.stereo_near - 0.15).abs() < 1e-6
                && (c.stereo_max - 0.08).abs() < 1e-6
        );
        assert!(Config::DEFAULT.stereo && Config::DEFAULT.stereo_hooks);
        assert!(!parse("stereo = false").0.stereo);
    }

    #[test]
    fn the_network_pad_is_off_and_its_key_stays_out_of_the_log() {
        let (c, _, bad) = parse("");
        assert!(!c.net_pad && c.net_pad_port == 28771 && bad.is_empty());
        let text =
            "net_pad = true\nnet_pad_port = 30000\nnet_pad_key = \"some-secret-words\" # mine\n";
        let (c, _, bad) = parse(text);
        assert!(c.net_pad && c.net_pad_port == 30000 && bad.is_empty());
        assert_eq!(parse_net_pad_key(text), "some-secret-words");
        assert_eq!(parse_net_pad_key("net_pad = true\n#net_pad_key = x\n"), "");
        assert_eq!(parse("net_pad_port = 80\n").2.len(), 1);
        let rumble = |v: &str| parse(&format!("net_pad_rumble = {v}\n")).0.net_pad_rumble;
        assert_eq!(
            [rumble("false"), rumble("0,5"), rumble("true"), rumble("9")],
            [0.0, 0.5, 1.0, 1.0]
        );
        assert_eq!(parse("").0.net_pad_rumble, 1.0);
        for wrong in [
            "net_pad_kye = secret",
            "netpadkey = secret",
            "net_pad_key secret",
        ] {
            let bad = parse(wrong).2;
            assert!(bad.len() == 1 && !bad[0].contains("secret"), "{bad:?}");
        }
    }

    #[test]
    fn reads_the_panel_settings() {
        let (c, _, bad) = parse("ui_panel = no\nui_distance = 1,2\nui_width = 9\nui_height = -0.1\nui_follow_deg = 0\nui_calm = 0.15\nui_pixels = 100\n");
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!c.ui_panel && c.ui_pixels == 640 && c.ui_follow_deg == 0.0);
        assert!(c.ui_calm == 0.15 && Config::DEFAULT.ui_calm == 0.35);
        assert!(
            (c.ui_distance - 1.2).abs() < 1e-6
                && (c.ui_width - 6.0).abs() < 1e-6
                && (c.ui_height + 0.1).abs() < 1e-6
        );
        assert!(Config::DEFAULT.ui_panel);
    }

    #[test]
    fn empty_text_is_the_defaults() {
        let (c, runtime, bad) = parse("");
        assert_eq!(c.delay_frames, Config::DEFAULT.delay_frames);
        assert_eq!(c.mode, Mode::Auto);
        assert!(runtime.is_empty() && bad.is_empty());
    }
}
