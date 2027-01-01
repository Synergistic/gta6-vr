//! The Touch controllers through OpenXR actions: made once per instance ([`Input::new`]),
//! attached to each session ([`Input::attach`]), read every headset frame ([`Input::read`]),
//! and the game's rumble played on them ([`Input::vibrate`]). Where each controller is (its grip
//! pose) comes from a pose action: a space per hand and session ([`Input::spaces`]), located
//! every frame ([`Input::locate`]).
//!
//! The Steam Frame controllers (`frame_controller` in the settings): SteamVR gives them to a game
//! that only knows the Touch pair too, remapped, but then their direction pad, bumpers and View
//! button are only stand-ins for Touch buttons. With `XR_VALVE_frame_controller_interaction`
//! enabled (xr.rs) their own profile is suggested as well, and those buttons get actions of
//! their own ([`Frame`]). The Touch suggestion is the same with or without it.

use std::ffi::CStr;
use std::time::{Duration, Instant};

use openxr_sys as xr;
use xr::Handle as _;

use super::{check, fixed_name, Api};
use crate::log;
use crate::padmap::Touch;

const PROFILE: &CStr = c"/interaction_profiles/oculus/touch_controller";

/// The extension that makes [`FRAME_PROFILE`] known to the runtime, and the profile. Both names,
/// and every `/input/...` path suggested for it below, are as Valve's "Steam Frame Input" page
/// gives them (partner.steamgames.com/doc/steamhardware/steamframe/input). Left hand: direction
/// pad, View, bumper. Right hand: A B X Y, Menu, bumper. Both: stick, trigger, squeeze, grip pose,
/// haptic. No thumb rest.
pub(super) const FRAME_EXTENSION: &CStr = c"XR_VALVE_frame_controller_interaction";
const FRAME_PROFILE: &CStr = c"/interaction_profiles/valve/frame_controller_valve";

pub(super) struct Input {
    set: xr::ActionSet,
    hands: [xr::Path; 2],
    stick: xr::Action,
    trigger: xr::Action,
    grip: xr::Action,
    stick_click: xr::Action,
    a: xr::Action,
    b: xr::Action,
    x: xr::Action,
    y: xr::Action,
    menu: xr::Action,
    haptic: xr::Action,
    pose: xr::Action,
    /// Touches (capacitive), for the fingers and the menu: none when the runtime refused them.
    touches: Option<Touches>,
    /// The Steam Frame controllers' own buttons: none without `frame_controller`, without the
    /// runtime's extension, or when the runtime refused their bindings.
    frame: Option<Frame>,
}

/// What the Steam Frame controllers have and the Touch pair has not. Bound in their profile
/// only, so these are active exactly while that profile is the one in use.
#[derive(Clone, Copy)]
struct Frame {
    /// Per hand.
    bumper: xr::Action,
    /// Left hand: up, down, left, right.
    dpad: [xr::Action; 4],
    /// Left hand.
    view: xr::Action,
    /// The thumb rests on the direction pad (any of its four).
    touch_dpad: xr::Action,
}

/// The touch sensors' actions (per hand where both hands have one).
#[derive(Clone, Copy)]
struct Touches {
    trigger: xr::Action,
    stick: xr::Action,
    rest: xr::Action,
    a: xr::Action,
    b: xr::Action,
    x: xr::Action,
    y: xr::Action,
}

/// What is remembered of the rumble sent to each hand.
#[derive(Clone, Copy)]
pub(super) struct Buzz {
    amplitude: f32,
    at: Instant,
}

impl Buzz {
    pub(super) fn new() -> [Buzz; 2] {
        [Buzz {
            amplitude: 0.0,
            at: Instant::now(),
        }; 2]
    }
}

/// A rumble sent lasts this long; it is sent again before it ends while the game asks for it.
const BUZZ_LENGTH: Duration = Duration::from_millis(100);
const BUZZ_AGAIN: Duration = Duration::from_millis(60);
static HAPTIC_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The Steam Frame controllers' own layout was seen in use (said once).
static FRAME_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) unsafe fn path(api: &Api, text: &CStr) -> Result<xr::Path, String> {
    let mut p = xr::Path::NULL;
    check(
        &format!("xrStringToPath({})", text.to_string_lossy()),
        (api.string_to_path)(api.instance, text.as_ptr(), &mut p),
    )?;
    Ok(p)
}

pub(super) unsafe fn attach(
    api: &Api,
    session: xr::Session,
    sets: &[xr::ActionSet],
) -> Result<(), String> {
    let info = xr::SessionActionSetsAttachInfo {
        ty: xr::StructureType::SESSION_ACTION_SETS_ATTACH_INFO,
        next: std::ptr::null(),
        count_action_sets: sets.len() as u32,
        action_sets: sets.as_ptr(),
    };
    check(
        "xrAttachSessionActionSets",
        (api.attach_session_action_sets)(session, &info),
    )
    .map(|_| ())
}

impl Input {
    /// The action set, its actions and the bindings the game suggests for the Touch controllers.
    /// `frame`: the runtime has the Steam Frame controllers' extension enabled, and their own
    /// bindings are suggested too.
    pub(super) unsafe fn new(api: &Api, frame: bool) -> Result<Input, String> {
        let info = xr::ActionSetCreateInfo {
            ty: xr::StructureType::ACTION_SET_CREATE_INFO,
            next: std::ptr::null(),
            action_set_name: fixed_name("gamepad"),
            localized_action_set_name: fixed_name("Game pad"),
            priority: 0,
        };
        let mut set = xr::ActionSet::NULL;
        check(
            "xrCreateActionSet",
            (api.create_action_set)(api.instance, &info, &mut set),
        )?;
        // From here a failure destroys the set (and its actions with it).
        let made = Self::fill(api, set, frame);
        if made.is_err() {
            (api.destroy_action_set)(set);
        }
        made
    }

    unsafe fn fill(api: &Api, set: xr::ActionSet, frame: bool) -> Result<Input, String> {
        let hands = [
            path(api, c"/user/hand/left")?,
            path(api, c"/user/hand/right")?,
        ];
        let action = |name: &str,
                      label: &str,
                      kind: xr::ActionType,
                      both: bool|
         -> Result<xr::Action, String> {
            let info = xr::ActionCreateInfo {
                ty: xr::StructureType::ACTION_CREATE_INFO,
                next: std::ptr::null(),
                action_name: fixed_name(name),
                action_type: kind,
                count_subaction_paths: if both { 2 } else { 0 },
                subaction_paths: if both {
                    hands.as_ptr()
                } else {
                    std::ptr::null()
                },
                localized_action_name: fixed_name(label),
            };
            let mut a = xr::Action::NULL;
            check(
                &format!("xrCreateAction({name})"),
                (api.create_action)(set, &info, &mut a),
            )?;
            Ok(a)
        };
        let input = Input {
            set,
            hands,
            stick: action("stick", "Stick", xr::ActionType::VECTOR2F_INPUT, true)?,
            trigger: action("trigger", "Trigger", xr::ActionType::FLOAT_INPUT, true)?,
            grip: action("grip", "Grip", xr::ActionType::FLOAT_INPUT, true)?,
            stick_click: action(
                "stick_click",
                "Stick press",
                xr::ActionType::BOOLEAN_INPUT,
                true,
            )?,
            a: action("a", "A", xr::ActionType::BOOLEAN_INPUT, false)?,
            b: action("b", "B", xr::ActionType::BOOLEAN_INPUT, false)?,
            x: action("x", "X", xr::ActionType::BOOLEAN_INPUT, false)?,
            y: action("y", "Y", xr::ActionType::BOOLEAN_INPUT, false)?,
            menu: action("menu", "Menu", xr::ActionType::BOOLEAN_INPUT, false)?,
            haptic: action(
                "rumble",
                "Vibration",
                xr::ActionType::VIBRATION_OUTPUT,
                true,
            )?,
            pose: action("hand_pose", "Hand pose", xr::ActionType::POSE_INPUT, true)?,
            touches: Some(Touches {
                trigger: action(
                    "touch_trigger",
                    "Trigger touch",
                    xr::ActionType::BOOLEAN_INPUT,
                    true,
                )?,
                stick: action(
                    "touch_stick",
                    "Stick touch",
                    xr::ActionType::BOOLEAN_INPUT,
                    true,
                )?,
                rest: action(
                    "touch_rest",
                    "Thumb rest touch",
                    xr::ActionType::BOOLEAN_INPUT,
                    true,
                )?,
                a: action("touch_a", "A touch", xr::ActionType::BOOLEAN_INPUT, false)?,
                b: action("touch_b", "B touch", xr::ActionType::BOOLEAN_INPUT, false)?,
                x: action("touch_x", "X touch", xr::ActionType::BOOLEAN_INPUT, false)?,
                y: action("touch_y", "Y touch", xr::ActionType::BOOLEAN_INPUT, false)?,
            }),
            frame: None,
        };
        // Made before any binding is suggested; without `frame` no action more than before.
        let frame_actions = if frame {
            let button = |name: &str, label: &str, both: bool| {
                action(name, label, xr::ActionType::BOOLEAN_INPUT, both)
            };
            Some(Frame {
                bumper: button("bumper", "Bumper", true)?,
                dpad: [
                    button("dpad_up", "Direction pad up", false)?,
                    button("dpad_down", "Direction pad down", false)?,
                    button("dpad_left", "Direction pad left", false)?,
                    button("dpad_right", "Direction pad right", false)?,
                ],
                view: button("view", "View", false)?,
                touch_dpad: button("touch_dpad", "Direction pad touch", false)?,
            })
        } else {
            None
        };
        let mut input = input;
        let mut bindings = Vec::new();
        for (action, binding) in [
            (input.stick, c"/user/hand/left/input/thumbstick"),
            (input.stick, c"/user/hand/right/input/thumbstick"),
            (input.trigger, c"/user/hand/left/input/trigger/value"),
            (input.trigger, c"/user/hand/right/input/trigger/value"),
            (input.grip, c"/user/hand/left/input/squeeze/value"),
            (input.grip, c"/user/hand/right/input/squeeze/value"),
            (input.stick_click, c"/user/hand/left/input/thumbstick/click"),
            (
                input.stick_click,
                c"/user/hand/right/input/thumbstick/click",
            ),
            (input.a, c"/user/hand/right/input/a/click"),
            (input.b, c"/user/hand/right/input/b/click"),
            (input.x, c"/user/hand/left/input/x/click"),
            (input.y, c"/user/hand/left/input/y/click"),
            (input.menu, c"/user/hand/left/input/menu/click"),
            (input.haptic, c"/user/hand/left/output/haptic"),
            (input.haptic, c"/user/hand/right/output/haptic"),
            (input.pose, c"/user/hand/left/input/grip/pose"),
            (input.pose, c"/user/hand/right/input/grip/pose"),
        ] {
            bindings.push(xr::ActionSuggestedBinding {
                action,
                binding: path(api, binding)?,
            });
        }
        // The touches go in the same list; a runtime that refuses them gets the list without them
        // (the controllers then work as before, and the fingers follow the trigger and grip only).
        let plain = bindings.len();
        if let Some(t) = input.touches {
            for (action, binding) in [
                (t.trigger, c"/user/hand/left/input/trigger/touch"),
                (t.trigger, c"/user/hand/right/input/trigger/touch"),
                (t.stick, c"/user/hand/left/input/thumbstick/touch"),
                (t.stick, c"/user/hand/right/input/thumbstick/touch"),
                (t.rest, c"/user/hand/left/input/thumbrest/touch"),
                (t.rest, c"/user/hand/right/input/thumbrest/touch"),
                (t.a, c"/user/hand/right/input/a/touch"),
                (t.b, c"/user/hand/right/input/b/touch"),
                (t.x, c"/user/hand/left/input/x/touch"),
                (t.y, c"/user/hand/left/input/y/touch"),
            ] {
                bindings.push(xr::ActionSuggestedBinding {
                    action,
                    binding: path(api, binding)?,
                });
            }
        }
        let profile = path(api, PROFILE)?;
        let suggest = |list: &[xr::ActionSuggestedBinding]| {
            let suggested = xr::InteractionProfileSuggestedBinding {
                ty: xr::StructureType::INTERACTION_PROFILE_SUGGESTED_BINDING,
                next: std::ptr::null(),
                interaction_profile: profile,
                count_suggested_bindings: list.len() as u32,
                suggested_bindings: list.as_ptr(),
            };
            check(
                "xrSuggestInteractionProfileBindings(oculus/touch_controller)",
                (api.suggest_interaction_profile_bindings)(api.instance, &suggested),
            )
        };
        if let Err(e) = suggest(&bindings) {
            if input.touches.is_none() {
                return Err(e);
            }
            log!("headset: the runtime refused the controllers' touches ({e}); without them the fingers follow only the trigger and the grip");
            input.touches = None;
            suggest(&bindings[..plain])?;
        } else if input.touches.is_some() {
            log!("headset: the controllers' touches are bound (fingers and menu)");
        }
        // The Steam Frame controllers' own profile, beside the Touch one. Whatever goes wrong
        // here leaves the Touch bindings, which SteamVR remaps to them, as they were.
        if let Some(f) = frame_actions {
            match Self::suggest_frame(api, &input, &f) {
                Ok(touches) => {
                    input.frame = Some(f);
                    log!(
                        "headset: the Steam Frame controllers' own bindings are suggested (direction pad, bumpers = LB / RB, View = Back{})",
                        if touches { ", touches" } else { "; without touches" }
                    );
                }
                Err(e) => log!(
                    "headset: the runtime refused the Steam Frame controllers' bindings ({e}): the Touch bindings alone are used"
                ),
            }
        }
        Ok(input)
    }

    /// Suggests the bindings of [`FRAME_PROFILE`]. `Ok(true)`: with the touches; `Ok(false)`:
    /// the runtime took them only without.
    unsafe fn suggest_frame(api: &Api, input: &Input, f: &Frame) -> Result<bool, String> {
        let mut bindings = Vec::new();
        for (action, binding) in [
            (input.stick, c"/user/hand/left/input/thumbstick"),
            (input.stick, c"/user/hand/right/input/thumbstick"),
            (input.trigger, c"/user/hand/left/input/trigger/value"),
            (input.trigger, c"/user/hand/right/input/trigger/value"),
            (input.grip, c"/user/hand/left/input/squeeze/value"),
            (input.grip, c"/user/hand/right/input/squeeze/value"),
            (input.stick_click, c"/user/hand/left/input/thumbstick/click"),
            (
                input.stick_click,
                c"/user/hand/right/input/thumbstick/click",
            ),
            // All four are on the right hand here.
            (input.a, c"/user/hand/right/input/a/click"),
            (input.b, c"/user/hand/right/input/b/click"),
            (input.x, c"/user/hand/right/input/x/click"),
            (input.y, c"/user/hand/right/input/y/click"),
            (input.menu, c"/user/hand/right/input/menu/click"),
            (input.haptic, c"/user/hand/left/output/haptic"),
            (input.haptic, c"/user/hand/right/output/haptic"),
            (input.pose, c"/user/hand/left/input/grip/pose"),
            (input.pose, c"/user/hand/right/input/grip/pose"),
            (f.bumper, c"/user/hand/left/input/bumper/click"),
            (f.bumper, c"/user/hand/right/input/bumper/click"),
            (f.dpad[0], c"/user/hand/left/input/dpad_up/click"),
            (f.dpad[1], c"/user/hand/left/input/dpad_down/click"),
            (f.dpad[2], c"/user/hand/left/input/dpad_left/click"),
            (f.dpad[3], c"/user/hand/left/input/dpad_right/click"),
            (f.view, c"/user/hand/left/input/view/click"),
        ] {
            bindings.push(xr::ActionSuggestedBinding {
                action,
                binding: path(api, binding)?,
            });
        }
        let plain = bindings.len();
        if let Some(t) = input.touches {
            for (action, binding) in [
                (t.trigger, c"/user/hand/left/input/trigger/touch"),
                (t.trigger, c"/user/hand/right/input/trigger/touch"),
                (t.stick, c"/user/hand/left/input/thumbstick/touch"),
                (t.stick, c"/user/hand/right/input/thumbstick/touch"),
                (t.a, c"/user/hand/right/input/a/touch"),
                (t.b, c"/user/hand/right/input/b/touch"),
                (t.x, c"/user/hand/right/input/x/touch"),
                (t.y, c"/user/hand/right/input/y/touch"),
                (f.touch_dpad, c"/user/hand/left/input/dpad_up/touch"),
                (f.touch_dpad, c"/user/hand/left/input/dpad_down/touch"),
                (f.touch_dpad, c"/user/hand/left/input/dpad_left/touch"),
                (f.touch_dpad, c"/user/hand/left/input/dpad_right/touch"),
            ] {
                bindings.push(xr::ActionSuggestedBinding {
                    action,
                    binding: path(api, binding)?,
                });
            }
        }
        let profile = path(api, FRAME_PROFILE)?;
        let suggest = |list: &[xr::ActionSuggestedBinding]| {
            let suggested = xr::InteractionProfileSuggestedBinding {
                ty: xr::StructureType::INTERACTION_PROFILE_SUGGESTED_BINDING,
                next: std::ptr::null(),
                interaction_profile: profile,
                count_suggested_bindings: list.len() as u32,
                suggested_bindings: list.as_ptr(),
            };
            check(
                "xrSuggestInteractionProfileBindings(valve/frame_controller_valve)",
                (api.suggest_interaction_profile_bindings)(api.instance, &suggested),
            )
        };
        if bindings.len() == plain {
            return suggest(&bindings).map(|_| false);
        }
        match suggest(&bindings) {
            Ok(_) => Ok(true),
            Err(_) => suggest(&bindings[..plain]).map(|_| false),
        }
    }

    pub(super) unsafe fn destroy(&self, api: &Api) {
        (api.destroy_action_set)(self.set);
    }

    /// Before the session's first frame, with the set of the eyes when there is one (a session takes its sets
    /// all at once). Whether that one was taken too.
    pub(super) unsafe fn attach(
        &self,
        api: &Api,
        session: xr::Session,
        eyes: Option<xr::ActionSet>,
    ) -> Result<bool, String> {
        if let Some(eyes) = eyes {
            match attach(api, session, &[self.set, eyes]) {
                Ok(()) => return Ok(true),
                Err(e) => log!("headset: the eyes' actions are left out of this session: {e}"),
            }
        }
        attach(api, session, &[self.set]).map(|_| false)
    }

    /// A space per hand (left, right) that follows the controller's grip, for this session. The
    /// session destroys them with itself; [`destroy_space`](Api) may do it sooner.
    pub(super) unsafe fn spaces(
        &self,
        api: &Api,
        session: xr::Session,
    ) -> Result<[xr::Space; 2], String> {
        let mut out = [xr::Space::NULL; 2];
        for (i, hand) in self.hands.iter().enumerate() {
            let info = xr::ActionSpaceCreateInfo {
                ty: xr::StructureType::ACTION_SPACE_CREATE_INFO,
                next: std::ptr::null(),
                action: self.pose,
                subaction_path: *hand,
                pose_in_action_space: super::IDENTITY,
            };
            if let Err(e) = check(
                "xrCreateActionSpace",
                (api.create_action_space)(session, &info, &mut out[i]),
            ) {
                for space in out {
                    if space != xr::Space::NULL {
                        (api.destroy_space)(space);
                    }
                }
                return Err(e);
            }
        }
        Ok(out)
    }

    /// Where the two controllers are at `time`, in `base` (after [`Input::read`] in the same
    /// frame). A hand the runtime cannot place has no flags.
    pub(super) unsafe fn locate(
        &self,
        api: &Api,
        spaces: &[xr::Space; 2],
        base: xr::Space,
        time: xr::Time,
    ) -> [crate::shm::Hand; 2] {
        use crate::shm::{Hand, HAND_ORIENTATION, HAND_POSITION, HAND_TRACKED};
        let mut out = [Hand::default(); 2];
        for (i, space) in spaces.iter().enumerate() {
            let mut location = xr::SpaceLocation {
                ty: xr::StructureType::SPACE_LOCATION,
                next: std::ptr::null_mut(),
                location_flags: xr::SpaceLocationFlags::EMPTY,
                pose: super::IDENTITY,
            };
            if (api.locate_space)(*space, base, time, &mut location).into_raw() < 0 {
                continue;
            }
            let flags = location.location_flags.into_raw();
            let has = |f: xr::SpaceLocationFlags| flags & f.into_raw() != 0;
            let pose = super::from_xr(location.pose);
            let oriented =
                has(xr::SpaceLocationFlags::ORIENTATION_VALID) && crate::math::is_unit(pose.q);
            let placed =
                has(xr::SpaceLocationFlags::POSITION_VALID) && pose.p.iter().all(|v| v.is_finite());
            if !oriented {
                continue;
            }
            let mut f = HAND_ORIENTATION;
            if placed {
                f |= HAND_POSITION;
            }
            if has(xr::SpaceLocationFlags::ORIENTATION_TRACKED)
                && has(xr::SpaceLocationFlags::POSITION_TRACKED)
            {
                f |= HAND_TRACKED;
            }
            out[i] = Hand {
                flags: f,
                orient: pose.q,
                pos: if placed { pose.p } else { [0.0; 3] },
                trigger: 0.0,
                grip: 0.0,
                buttons: 0,
            };
        }
        out
    }

    /// The interaction profile the runtime uses for the left hand ("" while none).
    pub(super) unsafe fn profile(&self, api: &Api, session: xr::Session) -> String {
        let mut state = xr::InteractionProfileState {
            ty: xr::StructureType::INTERACTION_PROFILE_STATE,
            next: std::ptr::null_mut(),
            interaction_profile: xr::Path::NULL,
        };
        if (api.get_current_interaction_profile)(session, self.hands[0], &mut state).into_raw() < 0
            || state.interaction_profile == xr::Path::NULL
        {
            return String::new();
        }
        let mut buf = [0 as std::ffi::c_char; xr::MAX_PATH_LENGTH];
        let mut n = 0u32;
        if (api.path_to_string)(
            api.instance,
            state.interaction_profile,
            buf.len() as u32,
            &mut n,
            buf.as_mut_ptr(),
        )
        .into_raw()
            < 0
        {
            return "?".into();
        }
        super::c_name(&buf)
    }

    /// What the controllers say now; `None` while the runtime gives them to no one (the session
    /// is not in front, or the controllers are off). Call once per frame, focused or not. `eyes`: their set, to
    /// be brought up to date with this one; `None` after it was refused.
    pub(super) unsafe fn read(
        &self,
        api: &Api,
        session: xr::Session,
        eyes: &mut Option<xr::ActionSet>,
    ) -> Result<Option<Touch>, String> {
        let active = [self.set, eyes.unwrap_or(self.set)].map(|action_set| xr::ActiveActionSet {
            action_set,
            subaction_path: xr::Path::NULL,
        });
        let mut info = xr::ActionsSyncInfo {
            ty: xr::StructureType::ACTIONS_SYNC_INFO,
            next: std::ptr::null(),
            count_active_action_sets: if eyes.is_some() { 2 } else { 1 },
            active_action_sets: active.as_ptr(),
        };
        let mut synced = (api.sync_actions)(session, &info);
        if eyes.is_some() && synced.into_raw() < 0 {
            // (The controllers must not pay for the eyes.)
            *eyes = None;
            info.count_active_action_sets = 1;
            synced = (api.sync_actions)(session, &info);
        }
        if check("xrSyncActions", synced)? == xr::Result::SESSION_NOT_FOCUSED {
            return Ok(None);
        }
        let get = |action: xr::Action, hand: xr::Path| xr::ActionStateGetInfo {
            ty: xr::StructureType::ACTION_STATE_GET_INFO,
            next: std::ptr::null(),
            action,
            subaction_path: hand,
        };
        let mut any = false;
        let mut boolean = |action: xr::Action, hand: xr::Path| -> Result<bool, String> {
            let mut s = xr::ActionStateBoolean {
                ty: xr::StructureType::ACTION_STATE_BOOLEAN,
                next: std::ptr::null_mut(),
                current_state: xr::FALSE,
                changed_since_last_sync: xr::FALSE,
                last_change_time: xr::Time::from_nanos(0),
                is_active: xr::FALSE,
            };
            check(
                "xrGetActionStateBoolean",
                (api.get_action_state_boolean)(session, &get(action, hand), &mut s),
            )?;
            any |= bool::from(s.is_active);
            Ok(bool::from(s.is_active) && bool::from(s.current_state))
        };
        let [left, right] = self.hands;
        let none = xr::Path::NULL;
        let (a, b, x, y, menu) = (
            boolean(self.a, none)?,
            boolean(self.b, none)?,
            boolean(self.x, none)?,
            boolean(self.y, none)?,
            boolean(self.menu, none)?,
        );
        let (left_click, right_click) = (
            boolean(self.stick_click, left)?,
            boolean(self.stick_click, right)?,
        );
        // The buttons' bits per hand (shm.rs `BTN_*`): pressed, then touched.
        use crate::shm::{
            BTN_FACE1, BTN_FACE2, BTN_MENU, BTN_STICK, TOUCH_FACE1, TOUCH_FACE2, TOUCH_REST,
            TOUCH_STICK, TOUCH_TRIGGER,
        };
        let bit = |on: bool, b: u32| if on { b } else { 0 };
        let mut buttons = [
            bit(x, BTN_FACE1)
                | bit(y, BTN_FACE2)
                | bit(left_click, BTN_STICK)
                | bit(menu, BTN_MENU),
            bit(a, BTN_FACE1) | bit(b, BTN_FACE2) | bit(right_click, BTN_STICK),
        ];
        // X and Y touched: the left hand's on Touch.
        let mut touch_xy = [false; 2];
        if let Some(t) = self.touches {
            for (i, hand) in [left, right].into_iter().enumerate() {
                buttons[i] |= bit(boolean(t.trigger, hand)?, TOUCH_TRIGGER)
                    | bit(boolean(t.stick, hand)?, TOUCH_STICK)
                    | bit(boolean(t.rest, hand)?, TOUCH_REST);
            }
            touch_xy = [boolean(t.x, none)?, boolean(t.y, none)?];
            buttons[0] |= bit(touch_xy[0], TOUCH_FACE1) | bit(touch_xy[1], TOUCH_FACE2);
            buttons[1] |=
                bit(boolean(t.a, none)?, TOUCH_FACE1) | bit(boolean(t.b, none)?, TOUCH_FACE2);
        }
        // The Steam Frame controllers' own buttons. Their actions are bound in that profile
        // only: one of them active means it is the layout in the hands now.
        let (mut dpad, mut view, mut bumpers) = (0u16, false, [false; 2]);
        let mut frame = false;
        if let Some(f) = self.frame {
            let mut in_use = false;
            let mut button = |action: xr::Action, hand: xr::Path| -> Result<bool, String> {
                let mut s = xr::ActionStateBoolean {
                    ty: xr::StructureType::ACTION_STATE_BOOLEAN,
                    next: std::ptr::null_mut(),
                    current_state: xr::FALSE,
                    changed_since_last_sync: xr::FALSE,
                    last_change_time: xr::Time::from_nanos(0),
                    is_active: xr::FALSE,
                };
                check(
                    "xrGetActionStateBoolean",
                    (api.get_action_state_boolean)(session, &get(action, hand), &mut s),
                )?;
                in_use |= bool::from(s.is_active);
                Ok(bool::from(s.is_active) && bool::from(s.current_state))
            };
            bumpers = [button(f.bumper, left)?, button(f.bumper, right)?];
            for (action, pad_bit) in f.dpad.into_iter().zip([
                crate::padmap::DPAD_UP,
                crate::padmap::DPAD_DOWN,
                crate::padmap::DPAD_LEFT,
                crate::padmap::DPAD_RIGHT,
            ]) {
                if button(action, none)? {
                    dpad |= pad_bit;
                }
            }
            view = button(f.view, none)?;
            let on_dpad = self.touches.is_some() && button(f.touch_dpad, none)?;
            if in_use {
                any = true;
                frame = true;
                // The mod reads the pressed bits by what they mean (X and Y in the left hand's
                // word, A and B in the right one's), so those stay where they are, though all
                // four buttons are under the right thumb here. What only poses the thumbs goes
                // by the hand it is in: Menu is the right hand's and View the left one's, and so
                // are the touches (the left thumb rests on the direction pad).
                buttons[0] = (buttons[0] & !(BTN_MENU | TOUCH_FACE1 | TOUCH_FACE2))
                    | bit(view, BTN_MENU)
                    | bit(on_dpad || dpad != 0, TOUCH_FACE1)
                    | (u32::from(dpad & 0xF) << crate::shm::BTN_DPAD_SHIFT);
                buttons[1] |= bit(menu, BTN_MENU)
                    | bit(touch_xy[0], TOUCH_FACE1)
                    | bit(touch_xy[1], TOUCH_FACE2);
                if !FRAME_SEEN.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    log!("headset: the Steam Frame controllers' own layout is in use: direction pad, bumpers = LB / RB, View = Back, Menu = Start");
                }
            }
        }
        let mut float = |action: xr::Action, hand: xr::Path| -> Result<f32, String> {
            let mut s = xr::ActionStateFloat {
                ty: xr::StructureType::ACTION_STATE_FLOAT,
                next: std::ptr::null_mut(),
                current_state: 0.0,
                changed_since_last_sync: xr::FALSE,
                last_change_time: xr::Time::from_nanos(0),
                is_active: xr::FALSE,
            };
            check(
                "xrGetActionStateFloat",
                (api.get_action_state_float)(session, &get(action, hand), &mut s),
            )?;
            any |= bool::from(s.is_active);
            Ok(if bool::from(s.is_active) {
                s.current_state
            } else {
                0.0
            })
        };
        let (left_trigger, right_trigger) =
            (float(self.trigger, left)?, float(self.trigger, right)?);
        let (left_grip, right_grip) = (float(self.grip, left)?, float(self.grip, right)?);
        let mut vector = |hand: xr::Path| -> Result<[f32; 2], String> {
            let mut s = xr::ActionStateVector2f {
                ty: xr::StructureType::ACTION_STATE_VECTOR2F,
                next: std::ptr::null_mut(),
                current_state: xr::Vector2f { x: 0.0, y: 0.0 },
                changed_since_last_sync: xr::FALSE,
                last_change_time: xr::Time::from_nanos(0),
                is_active: xr::FALSE,
            };
            check(
                "xrGetActionStateVector2f",
                (api.get_action_state_vector2f)(session, &get(self.stick, hand), &mut s),
            )?;
            any |= bool::from(s.is_active);
            Ok(if bool::from(s.is_active) {
                [s.current_state.x, s.current_state.y]
            } else {
                [0.0; 2]
            })
        };
        let (left_stick, right_stick) = (vector(left)?, vector(right)?);
        Ok(any.then_some(Touch {
            left_stick,
            right_stick,
            left_trigger,
            right_trigger,
            left_grip,
            right_grip,
            a,
            b,
            x,
            y,
            menu,
            left_click,
            right_click,
            left_free: false,
            at_belt: false,
            buttons,
            dpad,
            view,
            bumpers,
            frame,
        }))
    }

    /// Plays `strength` (0 to 1, left hand then right) on the controllers. Failures are ignored:
    /// a rumble that does not happen breaks nothing.
    pub(super) unsafe fn vibrate(
        &self,
        api: &Api,
        session: xr::Session,
        strength: [f32; 2],
        sent: &mut [Buzz; 2],
    ) {
        // (vivr `wheel_horn`) The hand that starts the horn feels it (pad.rs).
        let strength = crate::pad::with_horn_buzz(strength);
        let now = Instant::now();
        for (i, hand) in self.hands.iter().enumerate() {
            let amplitude = if strength[i].is_finite() {
                strength[i].clamp(0.0, 1.0)
            } else {
                0.0
            };
            let info = xr::HapticActionInfo {
                ty: xr::StructureType::HAPTIC_ACTION_INFO,
                next: std::ptr::null(),
                action: self.haptic,
                subaction_path: *hand,
            };
            let last = sent[i];
            if amplitude < 0.02 {
                if last.amplitude > 0.0 {
                    (api.stop_haptic_feedback)(session, &info);
                    sent[i] = Buzz {
                        amplitude: 0.0,
                        at: now,
                    };
                }
                continue;
            }
            if (amplitude - last.amplitude).abs() < 0.03 && now.duration_since(last.at) < BUZZ_AGAIN
            {
                continue;
            }
            let buzz = xr::HapticVibration {
                ty: xr::StructureType::HAPTIC_VIBRATION,
                next: std::ptr::null(),
                duration: xr::Duration::from_nanos(BUZZ_LENGTH.as_nanos() as i64),
                frequency: xr::FREQUENCY_UNSPECIFIED,
                amplitude,
            };
            let r = (api.apply_haptic_feedback)(
                session,
                &info,
                (&buzz as *const xr::HapticVibration).cast(),
            );
            if r.into_raw() < 0 && !HAPTIC_FAILED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                log!("headset: xrApplyHapticFeedback: {r:?} (said once: the controllers will not rumble)");
            }
            sent[i] = Buzz { amplitude, at: now };
        }
    }
}
