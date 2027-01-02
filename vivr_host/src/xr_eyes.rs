//! Where the eyes look, through `XR_EXT_eye_gaze_interaction`: one pose action in a set of its own, so the
//! controllers' set, its bindings and what it says are the same with it or without it. Only for
//! `dlss_center_follow = "eyes"` (`gaze.rs`, which also says what may be done with it).

use openxr_sys as xr;
use std::ffi::CStr;
use xr::Handle as _;

use super::{check, fixed_name, Api};

/// The player turns on that the runtime may give the gaze to games; there is nothing to ask for here.
pub(super) const EXTENSION: &CStr = c"XR_EXT_eye_gaze_interaction";
const PROFILE: &CStr = c"/interaction_profiles/ext/eye_gaze_interaction";
const GAZE: &CStr = c"/user/eyes_ext/input/gaze_ext/pose";

/// A sample this much older than the time asked for (ns) is still asked for at its own time.
const OLDEST: i64 = 300_000_000;

pub(super) struct Eyes {
    pub(super) set: xr::ActionSet,
    action: xr::Action,
}

impl Eyes {
    pub(super) unsafe fn new(api: &Api) -> Result<Eyes, String> {
        let info = xr::ActionSetCreateInfo {
            ty: xr::StructureType::ACTION_SET_CREATE_INFO,
            next: std::ptr::null(),
            action_set_name: fixed_name("eyes"),
            localized_action_set_name: fixed_name("Eyes"),
            priority: 0,
        };
        let mut set = xr::ActionSet::NULL;
        check(
            "xrCreateActionSet(eyes)",
            (api.create_action_set)(api.instance, &info, &mut set),
        )?;
        let made = Self::fill(api, set);
        if made.is_err() {
            (api.destroy_action_set)(set);
        }
        made
    }

    unsafe fn fill(api: &Api, set: xr::ActionSet) -> Result<Eyes, String> {
        let info = xr::ActionCreateInfo {
            ty: xr::StructureType::ACTION_CREATE_INFO,
            next: std::ptr::null(),
            action_name: fixed_name("gaze"),
            action_type: xr::ActionType::POSE_INPUT,
            count_subaction_paths: 0,
            subaction_paths: std::ptr::null(),
            localized_action_name: fixed_name("Gaze"),
        };
        let mut action = xr::Action::NULL;
        check(
            "xrCreateAction(gaze)",
            (api.create_action)(set, &info, &mut action),
        )?;
        let binding = xr::ActionSuggestedBinding {
            action,
            binding: super::input::path(api, GAZE)?,
        };
        let suggested = xr::InteractionProfileSuggestedBinding {
            ty: xr::StructureType::INTERACTION_PROFILE_SUGGESTED_BINDING,
            next: std::ptr::null(),
            interaction_profile: super::input::path(api, PROFILE)?,
            count_suggested_bindings: 1,
            suggested_bindings: &binding,
        };
        check(
            "xrSuggestInteractionProfileBindings(ext/eye_gaze_interaction)",
            (api.suggest_interaction_profile_bindings)(api.instance, &suggested),
        )?;
        Ok(Eyes { set, action })
    }

    pub(super) unsafe fn destroy(&self, api: &Api) {
        (api.destroy_action_set)(self.set);
    }

    /// The space that looks where the eyes do (along -Z), for one session.
    pub(super) unsafe fn space(
        &self,
        api: &Api,
        session: xr::Session,
    ) -> Result<xr::Space, String> {
        let info = xr::ActionSpaceCreateInfo {
            ty: xr::StructureType::ACTION_SPACE_CREATE_INFO,
            next: std::ptr::null(),
            action: self.action,
            subaction_path: xr::Path::NULL,
            pose_in_action_space: super::IDENTITY,
        };
        let mut space = xr::Space::NULL;
        check(
            "xrCreateActionSpace(gaze)",
            (api.create_action_space)(session, &info, &mut space),
        )?;
        Ok(space)
    }
}

/// Whether the headset now connected gives the gaze, as the runtime says (`None`: it does not say).
pub(super) unsafe fn offered(
    get: Option<xr::pfn::GetSystemProperties>,
    instance: xr::Instance,
    system: xr::SystemId,
) -> Option<bool> {
    let get = get?;
    let mut gaze = xr::SystemEyeGazeInteractionPropertiesEXT {
        ty: xr::SystemEyeGazeInteractionPropertiesEXT::TYPE,
        next: std::ptr::null_mut(),
        supports_eye_gaze_interaction: xr::FALSE,
    };
    let mut all = xr::SystemProperties {
        ty: xr::SystemProperties::TYPE,
        next: std::ptr::from_mut(&mut gaze).cast(),
        system_id: system,
        vendor_id: 0,
        system_name: [0; xr::MAX_SYSTEM_NAME_SIZE],
        graphics_properties: Default::default(),
        tracking_properties: Default::default(),
    };
    (get(instance, system, &mut all).into_raw() >= 0)
        .then(|| bool::from(gaze.supports_eye_gaze_interaction))
}

/// Only the eyes' set (the controllers' is not read, or refused).
pub(super) unsafe fn sync(api: &Api, session: xr::Session, set: xr::ActionSet) -> bool {
    let active = xr::ActiveActionSet {
        action_set: set,
        subaction_path: xr::Path::NULL,
    };
    let info = xr::ActionsSyncInfo {
        ty: xr::StructureType::ACTIONS_SYNC_INFO,
        next: std::ptr::null(),
        count_active_action_sets: 1,
        active_action_sets: &active,
    };
    (api.sync_actions)(session, &info).into_raw() >= 0
}

/// Where the eyes look in `base` (a unit vector) and when they were seen to (0: the runtime does not say), after
/// the sets were synced. `None`: they are not being seen.
pub(super) unsafe fn look(
    api: &Api,
    space: xr::Space,
    base: xr::Space,
    time: xr::Time,
) -> Option<([f32; 3], i64)> {
    let at = |time: xr::Time| {
        let mut sample = xr::EyeGazeSampleTimeEXT {
            ty: xr::EyeGazeSampleTimeEXT::TYPE,
            next: std::ptr::null_mut(),
            time: xr::Time::from_nanos(0),
        };
        let mut location = xr::SpaceLocation {
            ty: xr::StructureType::SPACE_LOCATION,
            next: std::ptr::from_mut(&mut sample).cast(),
            location_flags: xr::SpaceLocationFlags::EMPTY,
            pose: super::IDENTITY,
        };
        if (api.locate_space)(space, base, time, &mut location).into_raw() < 0 {
            return None;
        }
        let flags = location.location_flags.into_raw();
        let has = |f: xr::SpaceLocationFlags| flags & f.into_raw() != 0;
        let q = super::from_xr(location.pose).q;
        // (Valid and not tracked: a guess, or the last one before the eyes were lost.)
        (has(xr::SpaceLocationFlags::ORIENTATION_VALID)
            && has(xr::SpaceLocationFlags::ORIENTATION_TRACKED)
            && crate::math::is_unit(q))
        .then(|| {
            (
                crate::math::rotate(q, [0.0, 0.0, -1.0]),
                sample.time.as_nanos(),
            )
        })
    };
    let (dir, seen) = at(time)?;
    // While the head turns, the eyes as they were then go with the head as it was then, not with the one that
    // is foreseen for `time`: what they look at stays in its place in the room.
    if seen > 0 && (1..OLDEST).contains(&(time.as_nanos() - seen)) {
        if let Some((then, _)) = at(xr::Time::from_nanos(seen)) {
            return Some((then, seen));
        }
    }
    Some((dir, seen))
}
