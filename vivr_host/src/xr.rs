//! The headset thread: an OpenXR session on the game's Direct3D 12 device.
//!
//! Every headset frame (72 to 120 a second) it reads where the head will be when that frame is
//! shown, publishes it for the mod (`Local\ViperVrPose`), and hands the runtime the newest game
//! picture together with the head pose that picture was drawn with. The game draws far fewer
//! pictures than the headset shows; the runtime turns each one to where the head really is at
//! every refresh, so the world stays put while the head moves.
//!
//! While the mod is not turning the game camera with the head (menus, cutscenes, VR off in the
//! game) the picture is a flat screen hung in front instead.
//!
//! The runtime is loaded straight from its manifest (the registry's `ActiveRuntime`), as the
//! Khronos loader does, so no `openxr_loader.dll` has to be shipped; API layers are not loaded.

use std::ffi::{c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use openxr_sys as xr;
use xr::pfn;
use xr::Handle as _;

use windows::core::{s, w, Interface, HSTRING};
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Fence};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::capture::{self, Frame, SHARED, SLOTS};
use crate::config::{self, Config, Mode};
use crate::cut;
use crate::cuts;
use crate::math::{self, Pose};
use crate::padmap::{Mapper, Touch};
use crate::render::{Renderer, Stereo, UiLook};
use crate::{depth, larpui, log, manifest, pad, shm, DISABLED};

/// Head poses remembered by their sequence number (about 5 s at 90 a second).
const HISTORY: usize = 512;
/// The mod clamps the field of view it is asked for to this (degrees).
const GAME_FOV_MIN: f32 = 60.0;
const GAME_FOV_MAX: f32 = 120.0;
/// (0.5.119) `view_top`. The mod leaves out a shift under 0.01; and so many pictures in a row without the
/// shift asked for mean that the mod does not do it.
const TOP_LEAST: f32 = 0.012;
const TOP_WITHOUT_MOST: u32 = 60;
/// Pictures in a row that must agree before the view changes between VR and the flat screen.
const MODE_STREAK: u32 = 3;
const STATS_EVERY: Duration = Duration::from_secs(10);
/// The panel is shown while its last interface is this recent (the game draws one with every picture).
/// Where the game draws the radar and the gun with its rounds (left, top, right, bottom of its
/// interface, 0 to 1).
const WRIST_RADAR: [f32; 4] = [0.012, 0.750, 0.240, 0.985];
const WRIST_AMMO: [f32; 4] = [0.860, 0.010, 0.990, 0.120];
const UI_FRESH: Duration = Duration::from_millis(300);

static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the headset thread (once).
pub(crate) fn start() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("vivr_host headset".into())
        .spawn(|| {
            crate::guarded("the headset thread", run);
            capture::WANT_FRAMES.store(false, Ordering::SeqCst);
            shm::unpublish_pose();
            release_shared_reads();
            log!("headset: the thread has ended");
        });
    if let Err(e) = spawned {
        log!("headset: the thread could not be started: {e}");
    }
}

// --- The runtime ---------------------------------------------------------------------------------------

macro_rules! api {
    ($( $field:ident : $ty:ident = $name:literal ),* $(,)?) => {
        /// The runtime's functions, for one instance.
        struct Api {
            instance: xr::Instance,
            $( $field: pfn::$ty, )*
        }

        impl Api {
            unsafe fn load(gipa: pfn::GetInstanceProcAddr, instance: xr::Instance) -> Result<Api, String> {
                Ok(Api {
                    instance,
                    $( $field: {
                        let mut f: Option<pfn::VoidFunction> = None;
                        let r = gipa(instance, concat!($name, "\0").as_ptr().cast(), &mut f);
                        match f {
                            Some(f) if r == xr::Result::SUCCESS => std::mem::transmute::<pfn::VoidFunction, pfn::$ty>(f),
                            _ => return Err(format!("the runtime has no {} ({r:?})", $name)),
                        }
                    }, )*
                })
            }
        }
    };
}

api! {
    destroy_instance: DestroyInstance = "xrDestroyInstance",
    get_instance_properties: GetInstanceProperties = "xrGetInstanceProperties",
    poll_event: PollEvent = "xrPollEvent",
    get_system: GetSystem = "xrGetSystem",
    enumerate_view_configuration_views: EnumerateViewConfigurationViews = "xrEnumerateViewConfigurationViews",
    get_d3d12_graphics_requirements: GetD3D12GraphicsRequirementsKHR = "xrGetD3D12GraphicsRequirementsKHR",
    create_session: CreateSession = "xrCreateSession",
    destroy_session: DestroySession = "xrDestroySession",
    begin_session: BeginSession = "xrBeginSession",
    end_session: EndSession = "xrEndSession",
    create_reference_space: CreateReferenceSpace = "xrCreateReferenceSpace",
    destroy_space: DestroySpace = "xrDestroySpace",
    locate_space: LocateSpace = "xrLocateSpace",
    locate_views: LocateViews = "xrLocateViews",
    enumerate_swapchain_formats: EnumerateSwapchainFormats = "xrEnumerateSwapchainFormats",
    create_swapchain: CreateSwapchain = "xrCreateSwapchain",
    destroy_swapchain: DestroySwapchain = "xrDestroySwapchain",
    enumerate_swapchain_images: EnumerateSwapchainImages = "xrEnumerateSwapchainImages",
    acquire_swapchain_image: AcquireSwapchainImage = "xrAcquireSwapchainImage",
    wait_swapchain_image: WaitSwapchainImage = "xrWaitSwapchainImage",
    release_swapchain_image: ReleaseSwapchainImage = "xrReleaseSwapchainImage",
    wait_frame: WaitFrame = "xrWaitFrame",
    begin_frame: BeginFrame = "xrBeginFrame",
    end_frame: EndFrame = "xrEndFrame",
    string_to_path: StringToPath = "xrStringToPath",
    path_to_string: PathToString = "xrPathToString",
    create_action_set: CreateActionSet = "xrCreateActionSet",
    destroy_action_set: DestroyActionSet = "xrDestroyActionSet",
    create_action: CreateAction = "xrCreateAction",
    create_action_space: CreateActionSpace = "xrCreateActionSpace",
    suggest_interaction_profile_bindings: SuggestInteractionProfileBindings = "xrSuggestInteractionProfileBindings",
    attach_session_action_sets: AttachSessionActionSets = "xrAttachSessionActionSets",
    get_current_interaction_profile: GetCurrentInteractionProfile = "xrGetCurrentInteractionProfile",
    sync_actions: SyncActions = "xrSyncActions",
    get_action_state_boolean: GetActionStateBoolean = "xrGetActionStateBoolean",
    get_action_state_float: GetActionStateFloat = "xrGetActionStateFloat",
    get_action_state_vector2f: GetActionStateVector2f = "xrGetActionStateVector2f",
    apply_haptic_feedback: ApplyHapticFeedback = "xrApplyHapticFeedback",
    stop_haptic_feedback: StopHapticFeedback = "xrStopHapticFeedback",
}

#[path = "xr_between.rs"]
mod between;
#[path = "xr_eyes.rs"]
mod eyes;
#[path = "xr_held.rs"]
mod held;
#[path = "xr_input.rs"]
mod input;

/// An error result becomes an `Err` naming the call.
fn check(what: &str, r: xr::Result) -> Result<xr::Result, String> {
    if r.into_raw() < 0 {
        Err(format!("{what}: {r:?}"))
    } else {
        Ok(r)
    }
}

fn c_name(chars: &[c_char]) -> String {
    let bytes: Vec<u8> = chars
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn fixed_name<const N: usize>(text: &str) -> [c_char; N] {
    let mut out = [0 as c_char; N];
    for (o, b) in out.iter_mut().zip(text.bytes().take(N - 1)) {
        *o = b as c_char;
    }
    out
}

/// The manifest of the runtime to use: the settings' `runtime_json`, else `XR_RUNTIME_JSON`, else
/// the system's active runtime.
fn active_manifest() -> Option<PathBuf> {
    let named = config::runtime_json();
    if !named.is_empty() {
        return Some(PathBuf::from(named));
    }
    if let Some(env) = std::env::var_os("XR_RUNTIME_JSON").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(env));
    }
    let mut buf = vec![0u16; 2048];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: a buffer of the size given, in bytes.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Khronos\\OpenXR\\1"),
            w!("ActiveRuntime"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if r.is_err() {
        return None;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    let path = String::from_utf16_lossy(&buf[..len]);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// A loaded runtime with an instance on it.
struct Runtime {
    api: Api,
    manifest: PathBuf,
    name: String,
    /// The Touch controllers' actions (none: switched off, or the runtime refused them).
    input: Option<input::Input>,
    /// (0.5.121) The gaze's action, or why there is none.
    eyes: Result<eyes::Eyes, String>,
    /// (Not in `Api`: nothing else needs it.)
    system_properties: Option<pfn::GetSystemProperties>,
}

impl Runtime {
    unsafe fn open(manifest_path: &Path) -> Result<Runtime, String> {
        let text = std::fs::read_to_string(manifest_path).map_err(|e| {
            format!(
                "the runtime manifest {} cannot be read: {e}",
                manifest_path.display()
            )
        })?;
        let Some(library) = manifest::library_of(manifest_path, &text).filter(|l| l.is_absolute())
        else {
            return Err(format!(
                "the runtime manifest {} names no library",
                manifest_path.display()
            ));
        };
        let module = LoadLibraryExW(
            &HSTRING::from(library.as_os_str()),
            None,
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )
        .map_err(|e| {
            format!(
                "the runtime library {} did not load: {e}",
                library.display()
            )
        })?;
        let Some(negotiate) = GetProcAddress(module, s!("xrNegotiateLoaderRuntimeInterface"))
        else {
            return Err(format!(
                "{} is not an OpenXR runtime (no xrNegotiateLoaderRuntimeInterface)",
                library.display()
            ));
        };
        let negotiate: pfn::NegotiateLoaderRuntimeInterface = std::mem::transmute(negotiate);
        let info = xr::NegotiateLoaderInfo {
            struct_type: xr::NegotiateLoaderInfo::TYPE,
            struct_version: xr::NegotiateLoaderInfo::VERSION,
            struct_size: size_of::<xr::NegotiateLoaderInfo>(),
            min_interface_version: 1,
            max_interface_version: 1,
            min_api_version: xr::Version::new(1, 0, 0),
            max_api_version: xr::Version::new(1, 0x3ff, 0xfff),
        };
        let mut request = xr::NegotiateRuntimeRequest {
            struct_type: xr::NegotiateRuntimeRequest::TYPE,
            struct_version: xr::NegotiateRuntimeRequest::VERSION,
            struct_size: size_of::<xr::NegotiateRuntimeRequest>(),
            runtime_interface_version: 0,
            runtime_api_version: xr::Version::new(0, 0, 0),
            get_instance_proc_addr: None,
        };
        check(
            "xrNegotiateLoaderRuntimeInterface",
            negotiate(&info, &mut request),
        )?;
        let Some(gipa) = request.get_instance_proc_addr else {
            return Err("the runtime gave no xrGetInstanceProcAddr".into());
        };

        let global = |name: &'static [u8]| -> Result<pfn::VoidFunction, String> {
            let mut f: Option<pfn::VoidFunction> = None;
            let r = gipa(xr::Instance::NULL, name.as_ptr().cast(), &mut f);
            f.filter(|_| r == xr::Result::SUCCESS).ok_or_else(|| {
                format!(
                    "the runtime has no {} ({r:?})",
                    String::from_utf8_lossy(&name[..name.len() - 1])
                )
            })
        };
        let enumerate: pfn::EnumerateInstanceExtensionProperties =
            std::mem::transmute(global(b"xrEnumerateInstanceExtensionProperties\0")?);
        let create: pfn::CreateInstance = std::mem::transmute(global(b"xrCreateInstance\0")?);

        // Direct3D 12 is the one thing needed of it.
        let mut count = 0u32;
        check(
            "xrEnumerateInstanceExtensionProperties",
            enumerate(std::ptr::null(), 0, &mut count, std::ptr::null_mut()),
        )?;
        let mut extensions = vec![
            xr::ExtensionProperties {
                ty: xr::StructureType::EXTENSION_PROPERTIES,
                next: std::ptr::null_mut(),
                extension_name: [0; xr::MAX_EXTENSION_NAME_SIZE],
                extension_version: 0,
            };
            count as usize
        ];
        check(
            "xrEnumerateInstanceExtensionProperties",
            enumerate(std::ptr::null(), count, &mut count, extensions.as_mut_ptr()),
        )?;
        let d3d12 = "XR_KHR_D3D12_enable";
        if !extensions
            .iter()
            .take(count as usize)
            .any(|e| c_name(&e.extension_name) == d3d12)
        {
            return Err(format!(
                "the runtime of {} cannot work with Direct3D 12 (no {d3d12})",
                manifest_path.display()
            ));
        }

        // The Steam Frame controllers' own profile is behind an extension of SteamVR's. Asked for
        // only with `frame_controller` and when the runtime lists it; never needed.
        let frame_wanted = config::get().frame_controller && config::get().controllers;
        let frame_listed = extensions
            .iter()
            .take(count as usize)
            .any(|e| c_name(&e.extension_name).as_bytes() == input::FRAME_EXTENSION.to_bytes());
        if frame_wanted && !frame_listed {
            log!(
                "headset: frame_controller is on but the runtime has no {}: the Touch bindings alone are used",
                input::FRAME_EXTENSION.to_string_lossy()
            );
        }
        let mut frame = frame_wanted && frame_listed;
        // (0.5.121) Where the eyes look: asked for only when `dlss_center` uses it now, and the runtime has it.
        let mut eyes = if !crate::gaze::wanted(&config::get()) {
            log!("headset: eye tracking is not asked for (only with dlss_center over 0 and dlss_center_follow = \"eyes\" as the game starts)");
            Err("it was not asked for when the game started: start it again".to_string())
        } else if extensions
            .iter()
            .take(count as usize)
            .any(|e| c_name(&e.extension_name).as_bytes() == eyes::EXTENSION.to_bytes())
        {
            Ok(())
        } else {
            Err(format!(
                "the runtime has no {}",
                eyes::EXTENSION.to_string_lossy()
            ))
        };
        let mut names = vec![xr::KHR_D3D12_ENABLE_EXTENSION_NAME.as_ptr() as *const c_char];
        if frame {
            names.push(input::FRAME_EXTENSION.as_ptr());
        }
        if eyes.is_ok() {
            names.push(eyes::EXTENSION.as_ptr());
        }
        let mut create_info = xr::InstanceCreateInfo {
            ty: xr::StructureType::INSTANCE_CREATE_INFO,
            next: std::ptr::null(),
            create_flags: xr::InstanceCreateFlags::EMPTY,
            application_info: xr::ApplicationInfo {
                application_name: fixed_name("vivr_host"),
                application_version: 1,
                engine_name: fixed_name("vivr_host"),
                engine_version: 1,
                api_version: xr::Version::new(1, 0, 0),
            },
            enabled_api_layer_count: 0,
            enabled_api_layer_names: std::ptr::null(),
            enabled_extension_count: names.len() as u32,
            enabled_extension_names: names.as_ptr(),
        };
        let mut instance = xr::Instance::NULL;
        let mut made = create(&create_info, &mut instance);
        if eyes.is_ok() && made.into_raw() < 0 {
            let name = eyes::EXTENSION.to_string_lossy();
            log!("headset: xrCreateInstance with {name}: {made:?}; trying again without it");
            eyes = Err(format!("the runtime does not enable {name}"));
            // (The last one.)
            create_info.enabled_extension_count -= 1;
            instance = xr::Instance::NULL;
            made = create(&create_info, &mut instance);
        }
        if frame && made.into_raw() < 0 {
            // A listed extension that cannot be enabled must not cost the headset.
            log!(
                "headset: xrCreateInstance with {}: {made:?}; trying again without it",
                input::FRAME_EXTENSION.to_string_lossy()
            );
            frame = false;
            create_info.enabled_extension_count = 1;
            instance = xr::Instance::NULL;
            made = create(&create_info, &mut instance);
        }
        check("xrCreateInstance", made)?;
        if frame {
            log!(
                "headset: {} enabled (frame_controller)",
                input::FRAME_EXTENSION.to_string_lossy()
            );
        }
        let api = match Api::load(gipa, instance) {
            Ok(api) => api,
            Err(e) => {
                let mut f: Option<pfn::VoidFunction> = None;
                gipa(instance, c"xrDestroyInstance".as_ptr(), &mut f);
                if let Some(f) = f {
                    let destroy: pfn::DestroyInstance = std::mem::transmute(f);
                    destroy(instance);
                }
                return Err(e);
            }
        };
        let mut props = xr::InstanceProperties {
            ty: xr::StructureType::INSTANCE_PROPERTIES,
            next: std::ptr::null_mut(),
            runtime_version: xr::Version::new(0, 0, 0),
            runtime_name: [0; xr::MAX_RUNTIME_NAME_SIZE],
        };
        let name = if (api.get_instance_properties)(instance, &mut props).into_raw() >= 0 {
            let v = props.runtime_version;
            format!(
                "{} {}.{}.{}",
                c_name(&props.runtime_name),
                v.major(),
                v.minor(),
                v.patch()
            )
        } else {
            "?".into()
        };
        let input = if config::get().controllers && pad::hooked() {
            match input::Input::new(&api, frame) {
                Ok(i) => Some(i),
                Err(e) => {
                    log!("headset: the Quest controllers cannot be read: {e}");
                    None
                }
            }
        } else {
            None
        };
        let eyes = eyes.and_then(|()| eyes::Eyes::new(&api));
        let system_properties = eyes.is_ok().then(|| {
            let mut f: Option<pfn::VoidFunction> = None;
            let r = gipa(instance, c"xrGetSystemProperties".as_ptr(), &mut f);
            f.filter(|_| r == xr::Result::SUCCESS)
                .map(|f| std::mem::transmute::<pfn::VoidFunction, pfn::GetSystemProperties>(f))
        });
        Ok(Runtime {
            api,
            manifest: manifest_path.to_path_buf(),
            name,
            input,
            eyes,
            system_properties: system_properties.flatten(),
        })
    }

    /// The headset, when one is connected to this runtime.
    unsafe fn system(&self) -> Result<Option<xr::SystemId>, String> {
        let info = xr::SystemGetInfo {
            ty: xr::StructureType::SYSTEM_GET_INFO,
            next: std::ptr::null(),
            form_factor: xr::FormFactor::HEAD_MOUNTED_DISPLAY,
        };
        let mut id = xr::SystemId::NULL;
        match (self.api.get_system)(self.api.instance, &info, &mut id) {
            xr::Result::ERROR_FORM_FACTOR_UNAVAILABLE => Ok(None),
            r => check("xrGetSystem", r).map(|_| Some(id)),
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: the instance is ours and every session on it is gone (they borrow `self`).
        unsafe {
            if let Some(input) = self.input.take() {
                input.destroy(&self.api);
            }
            if let Ok(eyes) = &self.eyes {
                eyes.destroy(&self.api);
            }
            (self.api.destroy_instance)(self.api.instance);
        }
    }
}

/// What the log last said of the gaze.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GazeSaid {
    /// It is not asked for.
    Unasked,
    /// Asked for: nothing said yet.
    Nothing,
    /// There is none in this session.
    Never,
    /// It has been asked for, and has not come.
    Waiting,
    On,
    Lost,
}

/// A gaze that is away for this long is said to be (a blink is not).
const GAZE_AWAY: Duration = Duration::from_secs(3);
/// Lines about it in a session: eyes that come and go must not fill the log.
const GAZE_LINES: u32 = 20;

/// The gaze in one session.
struct Gaze {
    set: Option<xr::ActionSet>,
    space: Option<xr::Space>,
    /// The runtime's word for this headset.
    offered: Option<bool>,
    said: GazeSaid,
    lines: u32,
    /// The last time it was there (or was first asked for).
    there: Instant,
    /// (0.5.136) The sharp spot is being lined up: the dot is shown.
    lining: Option<crate::lineup::Run>,
}

// --- Hotkeys -------------------------------------------------------------------------------------------

const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_PRIOR: i32 = 0x21;
const VK_NEXT: i32 = 0x22;
const VK_END: i32 = 0x23;
const VK_HOME: i32 = 0x24;
const VK_LEFT: i32 = 0x25;
const VK_UP: i32 = 0x26;
const VK_RIGHT: i32 = 0x27;
const VK_DOWN: i32 = 0x28;
const VK_INSERT: i32 = 0x2D;
const VK_MULTIPLY: i32 = 0x6A;
const VK_ADD: i32 = 0x6B;
const VK_SUBTRACT: i32 = 0x6D;
const VK_NUMPAD0: i32 = 0x60;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    DelayUp,
    DelayDown,
    Smaller,
    Bigger,
    Recentre,
    NextMode,
    StereoToggle,
    StereoMore,
    StereoLess,
    PanelToggle,
    PanelBigger,
    PanelSmaller,
    ReticleToggle,
}

const KEYS: [(i32, Action, bool); 13] = [
    (VK_PRIOR, Action::DelayUp, false),
    (VK_NEXT, Action::DelayDown, false),
    (VK_LEFT, Action::Smaller, true),
    (VK_RIGHT, Action::Bigger, true),
    (VK_HOME, Action::Recentre, false),
    (VK_END, Action::NextMode, false),
    (VK_INSERT, Action::StereoToggle, false),
    (VK_UP, Action::StereoMore, true),
    (VK_DOWN, Action::StereoLess, true),
    (VK_MULTIPLY, Action::PanelToggle, false),
    (VK_ADD, Action::PanelBigger, true),
    (VK_SUBTRACT, Action::PanelSmaller, true),
    // The same chord as the HUD mod's reticle key: both hide it, both show it.
    (VK_NUMPAD0, Action::ReticleToggle, false),
];

struct Keys {
    held: [bool; KEYS.len()],
    next_repeat: Instant,
}

fn key_down(vk: i32) -> bool {
    // SAFETY: a plain call.
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

/// The window in front belongs to this process (the keys are for the game, not for another
/// program).
fn in_front() -> bool {
    // SAFETY: plain calls; a null window gives no process.
    unsafe {
        let window = GetForegroundWindow();
        if window.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

impl Keys {
    fn new() -> Keys {
        Keys {
            held: [false; KEYS.len()],
            next_repeat: Instant::now(),
        }
    }

    /// Ctrl+Alt+key presses since the last call (the size keys repeat while held).
    fn poll(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        let chord = key_down(VK_CONTROL) && key_down(VK_MENU) && in_front();
        let now = Instant::now();
        for (i, (vk, action, repeats)) in KEYS.iter().enumerate() {
            let down = chord && key_down(*vk);
            if down && !self.held[i] {
                out.push(*action);
                self.next_repeat = now + Duration::from_millis(400);
            } else if down && *repeats && now >= self.next_repeat {
                out.push(*action);
                self.next_repeat = now + Duration::from_millis(60);
            }
            self.held[i] = down;
        }
        out
    }
}

// --- The session ---------------------------------------------------------------------------------------

/// Why a session ended, and what to do next.
enum End {
    /// Try a session again on the same runtime after this long.
    Again(Duration),
    /// Let go of the runtime too, and start over after this long.
    Leave(Duration),
}

struct Chain {
    handle: xr::Swapchain,
    width: u32,
    height: u32,
    /// The size of the game pictures it was made for.
    source: (u32, u32),
    /// An image of it has been released: it may be shown.
    released: bool,
}

/// What the runtime says of the eyes: how far apart (m), how high they see (radians) and how far to
/// a side either does (a tangent); and each one's angles (left, right, up, down; radians).
#[derive(Clone, Copy)]
struct Eyes {
    ipd: f32,
    vertical: f32,
    side: f32,
    each: [[f32; 4]; 2],
}

/// The view a picture was drawn with: how high (degrees), its shape and its shift.
#[derive(Clone, Copy)]
struct Lens {
    fov_deg: f32,
    aspect: f32,
    shift: [f32; 2],
}

impl Lens {
    fn of(f: &Frame) -> Lens {
        Lens {
            fov_deg: f.fov_deg,
            aspect: f.aspect,
            shift: f.shift,
        }
    }
}

/// The picture in the headset's swapchain now.
#[derive(Clone, Copy)]
struct Shown {
    /// The head pose the game drew it with, when known.
    pose: Option<Pose>,
    fov_deg: f32,
    width: u32,
    height: u32,
    /// (0.5.51) The shape of the view in it (`Frame::aspect`).
    aspect: f32,
    /// (0.5.107) The view in each eye's picture (left, right; the same, in the one for both).
    lens: [Lens; 2],
    /// It is in the two eye swapchains (a picture for each eye), not in the one for both.
    stereo: bool,
    /// (0.5.12, pure alternate eyes) Each eye's picture is its own, drawn with its own head pose
    /// (left, right); None: both eyes take `pose`.
    eye_poses: Option<[Option<Pose>; 2]>,
    /// The VRP1 sequence of `pose`, for the marks of the same frame.
    pose_seq: u32,
    /// (`marks_behind`) The rings of light and the wires are in the two eyes' pictures, so they are no layer over them.
    rings_in: bool,
    /// (0.5.47) It is what is seen in a rifle's scope: where that is shown.
    scope: Option<crate::marks::Mark>,
}

#[derive(Default)]
struct Stats {
    /// `capture::FRAME_TAGGED` at the last report.
    frame_tagged: u64,
    frames: u32,
    rendered: u32,
    pictures: u32,
    /// Headset frames between the head pose a picture was built with and the picture reaching the
    /// headset loop: how many pictures, the sum and the most.
    age: [u32; 3],
    not_ready: u32,
    no_label: u32,
    vr_frames: u32,
    presents: u64,
    copies: u64,
    skipped: u64,
    /// Headset frames in which each hand (left, right) was placed.
    hands: [u32; 2],
    /// Pictures drawn for each eye apart, and the depth counters at the last report.
    stereo_pictures: u32,
    /// Of those, pictures the mod drew for one eye (alternate-eye stereo), and how many of them
    /// had the other eye's own last picture for its gaps.
    alternate_pictures: u32,
    alternate_with_own: u32,
    /// (0.5.12) Of those, drawn as pure alternate eyes (each eye its own picture).
    alternate_pure: u32,
    /// (0.5.19) Of those, with the other eye made by PureDark AFW.
    puredark: u32,
    flat_for_no_depth: u32,
    depth_copies: u64,
    depth_submitted: u64,
    evaluates: u64,
    /// Interfaces drawn into the panel, and headset frames that showed it.
    ui_pictures: u32,
    ui_frames: u32,
    ui_copies: u64,
    /// (0.5.116) Where the headset loop's time goes, each as a sum and the most (microseconds):
    /// waiting for the headset (xrWaitFrame), on the game's picture (`take_picture`) and in
    /// xrEndFrame; and the frames that came more than a period and a half after the one before.
    loop_wait: [u64; 2],
    loop_picture: [u64; 2],
    loop_end: [u64; 2],
    loop_long: u32,
    /// (0.5.116) `ready_pictures`: headset frames that kept the last picture because the card had
    /// not finished the new one; pictures shown one late (the one before the newest); and pictures
    /// taken unfinished after `READY_WAIT`.
    ready_waits: u32,
    ready_older: u32,
    ready_forced: u32,
}

/// (0.5.116) `ready_pictures`: a new picture the card has not finished is taken all the same once
/// no picture was shown for this long (a fence that never moves must not stop the pictures).
const READY_WAIT: Duration = Duration::from_millis(150);

/// What `pick` found.
enum Picked<'a> {
    /// The picture to show now, and whether it is the one before the newest.
    Show(&'a Frame, bool),
    /// A new picture is there, but the card has not finished it.
    NotYet,
    /// Nothing new.
    Nothing,
}

/// (0.5.116) The picture to show after the one with the serial `last`: the newest, or with
/// `ready` (`ready_pictures`) the newest whose copy the card has finished (`done`: how far the
/// present side's fence got). `force`: the newest even unfinished.
fn pick(shared: &capture::Shared, last: u64, ready: bool, done: u64, force: bool) -> Picked<'_> {
    let of = |f: &Option<Frame>| f.as_ref().map(|f| (f.serial, f.fence_value));
    let which = cuts::pick(
        of(&shared.latest),
        of(&shared.previous),
        last,
        ready,
        done,
        force,
    );
    match (which, shared.latest.as_ref(), shared.previous.as_ref()) {
        (cuts::Pick::Newest, Some(f), _) => Picked::Show(f, false),
        (cuts::Pick::Before, _, Some(f)) => Picked::Show(f, true),
        (cuts::Pick::NotYet, _, _) => Picked::NotYet,
        _ => Picked::Nothing,
    }
}

/// Adds `d` to a sum and keeps the most (microseconds).
fn timed(into: &mut [u64; 2], d: std::time::Duration) {
    let us = d.as_micros() as u64;
    into[0] += us;
    into[1] = into[1].max(us);
}

struct Session<'a> {
    rt: &'a Runtime,
    device: ID3D12Device,
    epoch: u64,
    handle: xr::Session,
    local: xr::Space,
    view: xr::Space,
    renderer: Renderer,
    formats: Vec<i64>,
    max_size: (u32, u32),
    state: xr::SessionState,
    /// A reference space changed (the runtime recentred): the head's position is not given to
    /// the mod until then (0.5.5).
    no_position_until: Option<Instant>,
    /// For the log: the head's position is being withheld (session not focused).
    position_held: bool,
    /// Short cuts of the picture: what is needed to log them and to ride them out (0.5.11).
    cuts: cuts::Cuts,
    running: bool,
    chain: Option<Chain>,
    /// The swapchains of the stereo picture (left, right), and what they were made for (the
    /// game picture's size and the settings' widest eye picture).
    eyes: Option<[Chain; 2]>,
    eye_key: (u32, u32, u32),
    /// The swapchain of the interface panel, and when an interface was last drawn into it.
    ui_chain: Option<Chain>,
    /// (0.5.86) Its images have rows for the markers' parts below; its last one has them drawn; and
    /// whether the markers are open.
    ui_room: u32,
    ui_markers: bool,
    markers: math::Markers,
    /// (0.5.95) The picture whose interface is in its last image: the game's next one may come
    /// without, and the markers are where they are for the picture they were drawn with.
    ui_of: Option<Shown>,
    ui_drawn_at: Option<Instant>,
    /// (0.5.53) Height over width of the picture that interface covers.
    ui_shape: f32,
    /// The left controller, for what is shown on the wrist, and whether it was shown.
    wrist_hand: Option<Pose>,
    /// (0.5.42) The rings of light (marks.rs): what the mod says, and their picture (made once;
    /// `marks_failed`: it cannot be).
    marks: crate::marks::Marks,
    marks_chain: Option<xr::Swapchain>,
    /// For the log: the last pictures of a ring.
    ring_ends: crate::marks::Ends,
    marks_failed: bool,
    /// (0.5.47) The scope's black frame with its cross, made the first time (`Some(None)`: it
    /// cannot be).
    scope_chain: Option<Option<xr::Swapchain>>,
    wrist_shown: bool,
    /// (`ui_dash`) The radar is on the dash, for the log.
    dash_shown: bool,
    /// (`ui_games`) The panel is whole for a lock or the wires, for the log.
    games_shown: bool,
    /// Where the panel floats (follows the head lazily), and when it was last placed.
    ui_follow: math::LazyFollow,
    ui_placed_at: Option<Instant>,
    /// The distance between the eyes, metres, as the runtime last said.
    ipd: f32,
    shown: Option<Shown>,
    /// (0.5.125) `move_between` (xr_between.rs).
    between: between::Between,
    blink: crate::blink::Blink,
    last_serial: u64,
    history: Vec<(u32, Pose)>,
    head: Option<Pose>,
    /// The vertical field of view asked of the game (degrees).
    game_fov_deg: f32,
    /// (0.5.51) The shape of the view last asked of the game (0: its picture's), for the log; and
    /// the picture is around the head with the interface out of it.
    square: f32,
    square_ok: bool,
    /// (0.5.107) Each eye's own view is asked for (`lens_view`), how many times that changed, and the
    /// last picture was drawn for one eye.
    lens: bool,
    lens_times: u32,
    turns: bool,
    /// (0.5.119) `view_top`: the shift up asked of the game now, the pictures in a row that came without
    /// it, the setting it was given up at, and that a picture came with it (for the log).
    top_asked: Option<f32>,
    top_without: u32,
    top_refused: Option<f32>,
    top_drawn: bool,
    /// (0.5.52) Wider while the head turns (`square_turn_ms`).
    turn_wide: crate::turnwide::TurnWide,
    /// `head_lead`, and how late the pictures are.
    lead: crate::headlead::Lead,
    pose_published: bool,
    last_head_seq: u32,
    /// (0.5.18) The head pose given to the game, smoothed (`head_filter`).
    head_filter: crate::headfilter::HeadFilter,
    /// (0.5.18) `aim_eye`: how far the parallax has moved to the other eye now (-1 to 1, slewed),
    /// and when it was last moved.
    aim_shift: f32,
    aim_at: Option<Instant>,
    /// `stereo_held`: what is done for the gun in the hand now, by degrees.
    held: held::HeldNow,
    frame_no: u32,
    /// Showing the picture around the head (else the flat screen), and for how many pictures in
    /// a row the mod has said otherwise.
    vr: bool,
    streak: u32,
    anchor: Option<Pose>,
    keys: Keys,
    /// The controllers: read in this session, their pad so far, seen once, rumble sent.
    controllers: bool,
    mapper: Mapper,
    wheel: crate::wheel::Wheel,
    /// The left hand's last good heading (`move_dir = hand`).
    hand_yaw: Option<f32>,
    controllers_seen: bool,
    buzz: [input::Buzz; 2],
    /// The limit on a rumble the game never takes back, and how often it acted.
    rumble_limit: crate::rumble::Limit,
    guns: crate::rumble::Guns,
    rumble_cuts: u32,
    /// The spaces that follow the two controllers (left, right), and whether the hands were
    /// published (to say once when they go).
    gaze: Gaze,
    hand_spaces: Option<[xr::Space; 2]>,
    /// (0.5.127) The hands given to the game, steadied (`hand_steady`).
    steady: crate::steady::Hands,
    hands_published: bool,
    hands_seen: bool,
    stats: Stats,
    stats_at: Instant,
    checked_at: Instant,
    manifest_checked_at: Instant,
    started: Instant,
}

const IDENTITY: xr::Posef = xr::Posef {
    orientation: xr::Quaternionf {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    },
    position: xr::Vector3f {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    },
};

fn to_xr(p: Pose) -> xr::Posef {
    xr::Posef {
        orientation: xr::Quaternionf {
            x: p.q[0],
            y: p.q[1],
            z: p.q[2],
            w: p.q[3],
        },
        position: xr::Vector3f {
            x: p.p[0],
            y: p.p[1],
            z: p.p[2],
        },
    }
}

fn from_xr(p: xr::Posef) -> Pose {
    Pose {
        q: [
            p.orientation.x,
            p.orientation.y,
            p.orientation.z,
            p.orientation.w,
        ],
        p: [p.position.x, p.position.y, p.position.z],
    }
}

/// The present side no longer waits for reads of the headset thread.
fn release_shared_reads() {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.read_fence = None;
    shared.busy_until = [0; SLOTS];
    shared.next_read = 0;
}

fn shared_device() -> Option<(ID3D12Device, u64)> {
    let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.device.clone().map(|d| (d, shared.epoch))
}

fn shared_epoch() -> u64 {
    SHARED.lock().unwrap_or_else(|e| e.into_inner()).epoch
}

impl<'a> Session<'a> {
    unsafe fn create(
        rt: &'a Runtime,
        system: xr::SystemId,
        device: &ID3D12Device,
        epoch: u64,
    ) -> Result<Session<'a>, String> {
        let api = &rt.api;

        let blank_view = xr::ViewConfigurationView {
            ty: xr::StructureType::VIEW_CONFIGURATION_VIEW,
            next: std::ptr::null_mut(),
            recommended_image_rect_width: 0,
            max_image_rect_width: 0,
            recommended_image_rect_height: 0,
            max_image_rect_height: 0,
            recommended_swapchain_sample_count: 0,
            max_swapchain_sample_count: 0,
        };
        let mut views = [blank_view, blank_view];
        let mut count = 0u32;
        check(
            "xrEnumerateViewConfigurationViews",
            (api.enumerate_view_configuration_views)(
                api.instance,
                system,
                xr::ViewConfigurationType::PRIMARY_STEREO,
                2,
                &mut count,
                views.as_mut_ptr(),
            ),
        )?;
        let max_size = (
            views[0].max_image_rect_width,
            views[0].max_image_rect_height,
        );

        let mut requirements = xr::GraphicsRequirementsD3D12KHR {
            ty: xr::StructureType::GRAPHICS_REQUIREMENTS_D3D12_KHR,
            next: std::ptr::null_mut(),
            adapter_luid: xr::platform::LUID {
                LowPart: 0,
                HighPart: 0,
            },
            min_feature_level: 0,
        };
        check(
            "xrGetD3D12GraphicsRequirementsKHR",
            (api.get_d3d12_graphics_requirements)(api.instance, system, &mut requirements),
        )?;
        let ours = device.GetAdapterLuid();
        let theirs = requirements.adapter_luid;
        if (ours.LowPart, ours.HighPart) != (theirs.LowPart, theirs.HighPart) {
            return Err(format!(
                "the headset is on another graphics card ({:08x}:{:08x}) than the game ({:08x}:{:08x}): both must use the same one",
                theirs.HighPart, theirs.LowPart, ours.HighPart, ours.LowPart
            ));
        }

        let renderer = Renderer::new(device)?;
        let binding = xr::GraphicsBindingD3D12KHR {
            ty: xr::StructureType::GRAPHICS_BINDING_D3D12_KHR,
            next: std::ptr::null(),
            device: device.as_raw(),
            queue: renderer.queue().as_raw(),
        };
        let info = xr::SessionCreateInfo {
            ty: xr::StructureType::SESSION_CREATE_INFO,
            next: (&binding as *const xr::GraphicsBindingD3D12KHR).cast(),
            create_flags: xr::SessionCreateFlags::EMPTY,
            system_id: system,
        };
        let mut handle = xr::Session::NULL;
        check(
            "xrCreateSession",
            (api.create_session)(api.instance, &info, &mut handle),
        )?;

        let now = Instant::now();
        // From here on `Drop` undoes whatever was made.
        let mut session = Session {
            rt,
            device: device.clone(),
            epoch,
            handle,
            local: xr::Space::NULL,
            view: xr::Space::NULL,
            renderer,
            formats: Vec::new(),
            max_size,
            state: xr::SessionState::UNKNOWN,
            no_position_until: None,
            position_held: false,
            cuts: cuts::Cuts::default(),
            running: false,
            chain: None,
            eyes: None,
            eye_key: (0, 0, 0),
            ui_chain: None,
            ui_room: 0,
            ui_markers: false,
            markers: math::Markers::default(),
            ui_of: None,
            ui_drawn_at: None,
            ui_shape: math::UI_SHAPE,
            wrist_hand: None,
            marks: Default::default(),
            marks_chain: None,
            ring_ends: Default::default(),
            marks_failed: false,
            scope_chain: None,
            wrist_shown: false,
            dash_shown: false,
            games_shown: false,
            ui_follow: math::LazyFollow::default(),
            ui_placed_at: None,
            ipd: 0.0,
            shown: None,
            between: Default::default(),
            blink: Default::default(),
            last_serial: 0,
            history: vec![(0, Pose::IDENTITY); HISTORY],
            head: None,
            game_fov_deg: 0.0,
            square: 0.0,
            square_ok: false,
            lens: false,
            lens_times: 0,
            turns: false,
            top_asked: None,
            top_without: 0,
            top_refused: None,
            top_drawn: false,
            turn_wide: crate::turnwide::TurnWide::default(),
            lead: crate::headlead::Lead::new(),
            pose_published: false,
            last_head_seq: 0,
            head_filter: crate::headfilter::HeadFilter::default(),
            aim_shift: 0.0,
            aim_at: None,
            held: held::HeldNow::default(),
            frame_no: 0,
            vr: false,
            streak: 0,
            anchor: None,
            keys: Keys::new(),
            controllers: false,
            mapper: Mapper::default(),
            wheel: Default::default(),
            hand_yaw: None,
            controllers_seen: false,
            buzz: input::Buzz::new(),
            rumble_limit: Default::default(),
            guns: Default::default(),
            rumble_cuts: 0,
            gaze: Gaze {
                set: None,
                space: None,
                offered: None,
                said: GazeSaid::Unasked,
                lines: 0,
                there: now,
                lining: None,
            },
            hand_spaces: None,
            steady: Default::default(),
            hands_published: false,
            hands_seen: false,
            stats: Stats::default(),
            stats_at: now,
            checked_at: now,
            manifest_checked_at: now,
            started: now,
        };
        for (kind, space) in [
            (xr::ReferenceSpaceType::LOCAL, &mut session.local),
            (xr::ReferenceSpaceType::VIEW, &mut session.view),
        ] {
            let info = xr::ReferenceSpaceCreateInfo {
                ty: xr::StructureType::REFERENCE_SPACE_CREATE_INFO,
                next: std::ptr::null(),
                reference_space_type: kind,
                pose_in_reference_space: IDENTITY,
            };
            check(
                "xrCreateReferenceSpace",
                (api.create_reference_space)(handle, &info, space),
            )?;
        }
        let mut count = 0u32;
        check(
            "xrEnumerateSwapchainFormats",
            (api.enumerate_swapchain_formats)(handle, 0, &mut count, std::ptr::null_mut()),
        )?;
        let mut formats = vec![0i64; count as usize];
        check(
            "xrEnumerateSwapchainFormats",
            (api.enumerate_swapchain_formats)(handle, count, &mut count, formats.as_mut_ptr()),
        )?;
        formats.truncate(count as usize);
        session.formats = formats;
        let eyes = rt.eyes.as_ref().ok();
        // (A session takes its action sets in one call, so the eyes' goes with the controllers'.)
        let mut attached = false;
        if let Some(input) = &rt.input {
            match input.attach(api, handle, eyes.map(|e| e.set)) {
                Ok(with_eyes) => {
                    attached = with_eyes;
                    session.controllers = true;
                    match input.spaces(api, handle) {
                        Ok(spaces) => session.hand_spaces = Some(spaces),
                        Err(e) => log!("headset: where the controllers are cannot be read in this session (the arms will not follow them): {e}"),
                    }
                }
                Err(e) => {
                    log!("headset: the Quest controllers cannot be read in this session: {e}")
                }
            }
        } else if let Some(e) = eyes {
            attached = input::attach(api, handle, &[e.set]).is_ok();
        }
        if let Some(e) = eyes.filter(|_| attached) {
            session.gaze.offered = eyes::offered(rt.system_properties, api.instance, system);
            match e.space(api, handle) {
                Ok(space) => (session.gaze.set, session.gaze.space) = (Some(e.set), Some(space)),
                Err(e) => log!("headset: the gaze cannot be placed in this session: {e}"),
            }
        }

        // The present side waits for this session's reads from now on.
        {
            let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            shared.read_fence = Some(session.renderer.read_fence().clone());
            shared.busy_until = [0; SLOTS];
            shared.next_read = 0;
        }
        log!(
            "headset: session made (pictures up to {}x{} per eye; swapchain formats {:?})",
            max_size.0,
            max_size.1,
            session.formats
        );
        Ok(session)
    }

    // --- Events ---

    unsafe fn poll_events(&mut self) -> Option<End> {
        let api = &self.rt.api;
        loop {
            let mut event = xr::EventDataBuffer {
                ty: xr::StructureType::EVENT_DATA_BUFFER,
                next: std::ptr::null(),
                varying: [0; 4000],
            };
            if (api.poll_event)(api.instance, &mut event) != xr::Result::SUCCESS {
                return None;
            }
            if event.ty == xr::StructureType::EVENT_DATA_INSTANCE_LOSS_PENDING {
                log!("headset: the runtime is going away");
                return Some(End::Leave(Duration::from_secs(5)));
            }
            if event.ty == xr::StructureType::EVENT_DATA_INTERACTION_PROFILE_CHANGED {
                if let (true, Some(input)) = (self.controllers, &self.rt.input) {
                    let profile = input.profile(api, self.handle);
                    log!(
                        "headset: controllers: {}",
                        if profile.is_empty() {
                            "none in use".to_string()
                        } else {
                            profile
                        }
                    );
                }
                continue;
            }
            if event.ty == xr::StructureType::EVENT_DATA_REFERENCE_SPACE_CHANGE_PENDING {
                let changed = &*(&event as *const xr::EventDataBuffer)
                    .cast::<xr::EventDataReferenceSpaceChangePending>();
                if changed.session.into_raw() == self.handle.into_raw() {
                    self.no_position_until = Some(Instant::now() + Duration::from_secs(1));
                    crate::gaze::forget();
                    log!(
                        "headset: the reference space changed (recentred): {:?}; the head's position is not given to the mod for 1 s",
                        changed.reference_space_type
                    );
                }
                continue;
            }
            if event.ty != xr::StructureType::EVENT_DATA_SESSION_STATE_CHANGED {
                continue;
            }
            let changed =
                &*(&event as *const xr::EventDataBuffer).cast::<xr::EventDataSessionStateChanged>();
            if changed.session.into_raw() != self.handle.into_raw() {
                continue;
            }
            let was = self.state;
            self.state = changed.state;
            log!("headset: session state {:?}", self.state);
            // A focus taken away for a moment (the runtime's own overlay) is a cut the player
            // may see: logged with the clock, and the head's place is still given for a while.
            let now = Instant::now();
            if was == xr::SessionState::FOCUSED && self.state != xr::SessionState::FOCUSED {
                self.cuts.unfocused_at = Some(now);
                cut!(
                    self.cuts,
                    "the headset takes the focus from the session (state {:?})",
                    self.state
                );
            } else if self.state == xr::SessionState::FOCUSED {
                if let Some(t) = self.cuts.unfocused_at.take() {
                    cut!(
                        self.cuts,
                        "the headset gives the focus back after {} ms",
                        now.duration_since(t).as_millis()
                    );
                }
            }
            match self.state {
                xr::SessionState::READY => {
                    let info = xr::SessionBeginInfo {
                        ty: xr::StructureType::SESSION_BEGIN_INFO,
                        next: std::ptr::null(),
                        primary_view_configuration_type: xr::ViewConfigurationType::PRIMARY_STEREO,
                    };
                    match check("xrBeginSession", (api.begin_session)(self.handle, &info)) {
                        Ok(_) => self.running = true,
                        Err(e) => {
                            log!("headset: {e}");
                            return Some(End::Again(Duration::from_secs(10)));
                        }
                    }
                }
                xr::SessionState::STOPPING => {
                    self.running = false;
                    self.idle();
                    if let Err(e) = check("xrEndSession", (api.end_session)(self.handle)) {
                        log!("headset: {e}");
                        return Some(End::Again(Duration::from_secs(10)));
                    }
                }
                xr::SessionState::EXITING => return Some(End::Again(Duration::from_secs(15))),
                xr::SessionState::LOSS_PENDING => return Some(End::Leave(Duration::from_secs(5))),
                _ => {}
            }
        }
    }

    /// No pictures are shown: none are asked of the present side, and the mod is told the head
    /// is gone.
    fn idle(&mut self) {
        capture::WANT_FRAMES.store(false, Ordering::Relaxed);
        depth::XR_WANTS.store(false, Ordering::Relaxed);
        crate::center::AROUND.store(false, Ordering::Relaxed);
        crate::gaze::forget();
        if self.pose_published {
            self.pose_published = false;
            shm::unpublish_pose();
        }
        if self.hands_published {
            self.hands_published = false;
            shm::unpublish_hands();
        }
    }

    /// Things looked at about once a second: the settings file, and reasons to end the session.
    fn housekeeping(&mut self) -> Option<End> {
        let now = Instant::now();
        if now.duration_since(self.checked_at) < Duration::from_secs(1) {
            return None;
        }
        self.checked_at = now;
        if DISABLED.load(Ordering::Relaxed) {
            return Some(End::Leave(Duration::ZERO));
        }
        config::load(false);
        if !config::get().enabled {
            log!("headset: switched off in the settings");
            return Some(End::Leave(Duration::from_secs(1)));
        }
        if shared_epoch() != self.epoch {
            log!("headset: the game has a new graphics device: the session is made again");
            return Some(End::Again(Duration::from_millis(500)));
        }
        if now.duration_since(self.manifest_checked_at) >= Duration::from_secs(10) {
            self.manifest_checked_at = now;
            if active_manifest().is_some_and(|m| m != self.rt.manifest) {
                log!("headset: the active OpenXR runtime has changed");
                return Some(End::Leave(Duration::from_secs(1)));
            }
        }
        None
    }

    // --- One headset frame ---

    unsafe fn locate_head(&self, time: xr::Time) -> Result<(Option<Pose>, bool), String> {
        self.locate_head_with(time, std::ptr::null_mut())
    }

    /// The same, and how the head turns then (radians a second, in the space of its poses), if the runtime says.
    unsafe fn locate_turning(
        &self,
        time: xr::Time,
    ) -> Result<(Option<Pose>, bool, Option<[f32; 3]>), String> {
        let mut speed = xr::SpaceVelocity {
            ty: xr::StructureType::SPACE_VELOCITY,
            next: std::ptr::null_mut(),
            velocity_flags: xr::SpaceVelocityFlags::EMPTY,
            linear_velocity: xr::Vector3f::default(),
            angular_velocity: xr::Vector3f::default(),
        };
        let (pose, placed) = self.locate_head_with(time, (&raw mut speed).cast())?;
        let valid =
            speed.velocity_flags.into_raw() & xr::SpaceVelocityFlags::ANGULAR_VALID.into_raw() != 0;
        let w = speed.angular_velocity;
        let turns = [w.x, w.y, w.z];
        Ok((
            pose,
            placed,
            (valid && turns.iter().all(|v| v.is_finite())).then_some(turns),
        ))
    }

    /// `next`: what else the runtime is to say of it (null, or a structure that lives for the call).
    unsafe fn locate_head_with(
        &self,
        time: xr::Time,
        next: *mut c_void,
    ) -> Result<(Option<Pose>, bool), String> {
        let mut location = xr::SpaceLocation {
            ty: xr::StructureType::SPACE_LOCATION,
            next,
            location_flags: xr::SpaceLocationFlags::EMPTY,
            pose: IDENTITY,
        };
        check(
            "xrLocateSpace",
            (self.rt.api.locate_space)(self.view, self.local, time, &mut location),
        )?;
        let flags = location.location_flags.into_raw();
        let pose = from_xr(location.pose);
        let oriented = flags & xr::SpaceLocationFlags::ORIENTATION_VALID.into_raw() != 0
            && math::is_unit(pose.q);
        let placed = flags & xr::SpaceLocationFlags::POSITION_VALID.into_raw() != 0
            && pose.p.iter().all(|v| v.is_finite());
        Ok((
            oriented.then_some(Pose {
                q: pose.q,
                p: if placed { pose.p } else { [0.0; 3] },
            }),
            placed,
        ))
    }

    /// The distance between the eyes, the headset's vertical field of view (radians) and how far
    /// to a side either eye sees (a tangent), when the runtime says.
    unsafe fn locate_eyes(&self, time: xr::Time) -> Option<Eyes> {
        let info = xr::ViewLocateInfo {
            ty: xr::StructureType::VIEW_LOCATE_INFO,
            next: std::ptr::null(),
            view_configuration_type: xr::ViewConfigurationType::PRIMARY_STEREO,
            display_time: time,
            space: self.view,
        };
        let mut state = xr::ViewState {
            ty: xr::StructureType::VIEW_STATE,
            next: std::ptr::null_mut(),
            view_state_flags: xr::ViewStateFlags::EMPTY,
        };
        let blank = xr::View {
            ty: xr::StructureType::VIEW,
            next: std::ptr::null_mut(),
            pose: IDENTITY,
            fov: xr::Fovf {
                angle_left: 0.0,
                angle_right: 0.0,
                angle_up: 0.0,
                angle_down: 0.0,
            },
        };
        let mut views = [blank, blank];
        let mut count = 0u32;
        let r = (self.rt.api.locate_views)(
            self.handle,
            &info,
            &mut state,
            2,
            &mut count,
            views.as_mut_ptr(),
        );
        if r.into_raw() < 0 || count < 2 {
            return None;
        }
        let (a, b) = (views[0].pose.position, views[1].pose.position);
        let ipd = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt();
        let vertical = views
            .iter()
            .map(|v| v.fov.angle_up - v.fov.angle_down)
            .fold(0.0f32, f32::max);
        let side = views
            .iter()
            .flat_map(|v| [-v.fov.angle_left, v.fov.angle_right])
            .fold(0.0f32, f32::max)
            .min(1.4)
            .tan();
        let angles = |f: &xr::Fovf| [f.angle_left, f.angle_right, f.angle_up, f.angle_down];
        let each = [angles(&views[0].fov), angles(&views[1].fov)];
        (ipd.is_finite() && vertical.is_finite() && vertical > 0.1).then_some(Eyes {
            ipd,
            vertical,
            side,
            each,
        })
    }

    /// Publishes the head for the mod and remembers it by its sequence number.
    fn publish(
        &mut self,
        cfg: &Config,
        head: Option<Pose>,
        placed: bool,
        eyes: Option<Eyes>,
        at: xr::Time,
    ) {
        let wanted = if cfg.fov_v_deg > 0.0 {
            cfg.fov_v_deg
        } else {
            match eyes {
                Some(e) => e.vertical.to_degrees() * cfg.fov_margin,
                None => 0.0,
            }
        };
        let mut flags = 0;
        let mut fov = [0.0f32; 4];
        if wanted > 0.0 {
            // What the mod will set: it clamps the same way.
            self.game_fov_deg = wanted.clamp(GAME_FOV_MIN, GAME_FOV_MAX);
            let mut half_v = self.game_fov_deg.to_radians() * 0.5;
            // (0.5.51) As wide as the eyes see (vivr 0.9.190 takes the shape from here). Only with
            // the picture around the head and the interface out of it (it is made for the whole
            // picture and would be squeezed): from when its panel is seen until the flat screen.
            let around = match cfg.mode {
                Mode::Screen => false,
                Mode::Vr => true,
                Mode::Auto => self.vr,
            };
            self.square_ok = around
                && cfg.ui_panel
                && (self.square_ok || crate::titleui::panel_shown())
                && crate::cam::ready();
            let shape_of = |tv: f32, widest: f32| {
                eyes.filter(|_| cfg.square_view && self.square_ok && !cfg.fov_horizontal)
                    .and_then(|e| math::square_aspect(e.side, tv, cfg.square_margin, widest))
            };
            // (0.5.119) Without the top of it (`view_top`): up, down, and the shape of what is left.
            let cut = if self.top_ok(cfg) {
                math::cut_top(half_v.tan(), cfg.view_top)
                    .filter(|(_, tv)| 2.0 * tv.atan().to_degrees() > GAME_FOV_MIN)
                    .and_then(|(up, tv)| {
                        shape_of(tv, math::WIDEST_CUT).map(|s| (up, half_v.tan(), tv, s))
                    })
            } else {
                None
            };
            let square = match cut {
                Some((_, _, tv, shape)) => {
                    half_v = tv.atan();
                    self.game_fov_deg = 2.0 * half_v.to_degrees();
                    Some(shape)
                }
                None => shape_of(half_v.tan(), 16.0 / 9.0),
            };
            if cfg.view_top >= 1.0 {
                (self.top_refused, self.top_drawn) = (None, false);
            }
            self.top_asked = cut.map(|(up, down, ..)| (up - down) / (up + down));
            if (square.unwrap_or(0.0) - self.square).abs() > 0.02 {
                self.square = square.unwrap_or(0.0);
                log!(
                    "headset: the game is asked for a view of shape {:.3} (the eyes see up to {:.3} to a side and {:.3} up, as tangents)",
                    square.unwrap_or(16.0 / 9.0),
                    eyes.map_or(0.0, |e| e.side),
                    half_v.tan()
                );
            }
            let lens = eyes
                .filter(|_| square.is_some() && self.lens_ok(cfg))
                .and_then(|e| math::EyeView::of(e.each[0], e.each[1]))
                .map(|v| v.times(cfg.square_margin, cfg.fov_margin))
                .map(|v| math::EyeView {
                    up: cut.map_or(v.up, |_| v.up * cfg.view_top),
                    ..v
                })
                .filter(|v| (GAME_FOV_MIN..GAME_FOV_MAX).contains(&v.fov_deg()));
            if lens.is_some() != self.lens {
                self.lens = lens.is_some();
                self.lens_times += 1;
                // (Off and on with the weapon wheel: not a line each time.)
                if self.lens_times <= 6 {
                    log!(
                        "headset: lens_view: {} (the eyes see, in degrees left, right, up, down: {:.1?} and {:.1?})",
                        match lens {
                            Some(v) => format!("the game is asked for each eye's own view, {v:.3?}"),
                            None => "the same view for both eyes".into(),
                        },
                        eyes.map_or([0.0; 4], |e| e.each[0].map(f32::to_degrees)),
                        eyes.map_or([0.0; 4], |e| e.each[1].map(f32::to_degrees)),
                    );
                }
            }
            // (0.5.52) Wider while the head turns: the picture must still cover the eyes when it
            // gets to them. (Not in the log above: it would be a line at each turn.)
            self.turn_wide.need = cfg.square_turn_need;
            let shape = match (square, eyes) {
                _ if lens.is_some() => 16.0 / 9.0,
                (Some(usual), Some(Eyes { side, .. })) => {
                    let tv = half_v.tan();
                    // (0.5.116) With a view narrower than the eyes' (`square_margin` under 1) a
                    // turn widens it by the turn alone, not out to all the eyes see: the edge of
                    // the picture stays where the player put it.
                    let shape = self.turn_wide.step(
                        head,
                        at.as_nanos(),
                        side.min(usual * tv),
                        usual * tv,
                        cfg.square_turn_ms,
                    ) / tv;
                    math::asked_shape(shape)
                }
                _ => {
                    self.turn_wide.reset();
                    16.0 / 9.0
                }
            };
            let half_h = (half_v.tan() * shape).atan();
            fov = match cut {
                Some((up, down, ..)) => [-half_h, half_h, up.atan(), -down.atan()],
                None => [-half_h, half_h, half_v, -half_v],
            };
            flags |= shm::FLAG_FOV;
            // (0.5.107) Of each eye, only what it sees.
            if let (Some(v), Some(Eyes { side, .. })) = (lens, eyes) {
                let tv = v.half().1;
                let v = v.turned(self.turn_wide.step(
                    head,
                    at.as_nanos(),
                    side,
                    v.out,
                    cfg.square_turn_ms,
                ));
                self.game_fov_deg = v.fov_deg();
                fov = v.angles(math::asked_shape(v.half().0 / tv));
            }
        }
        let mut pose = head.unwrap_or(Pose::IDENTITY);
        // Out of focus (headset off, the runtime's menu) or just after a recentre, the head's
        // position means nothing for the player: the orientation still goes, the position not
        // (0.5.5).
        let focused = self.state == xr::SessionState::FOCUSED;
        let recentring = self.no_position_until.is_some_and(|t| Instant::now() < t);
        // (0.5.11) A focus lost for a moment only (under cuts::FOCUS_GRACE) keeps the place.
        let hold = self.cuts.focus_withheld(focused, Instant::now()) || recentring;
        if hold != self.position_held {
            self.position_held = hold;
            log!(
                "headset: the head's position {} the mod ({})",
                if hold {
                    "is no longer given to"
                } else {
                    "is given again to"
                },
                if !focused {
                    "session not focused"
                } else if recentring {
                    "recentre"
                } else {
                    "focused"
                }
            );
        }
        if head.is_some() {
            flags |= shm::FLAG_ORIENTATION;
            if placed && !hold {
                flags |= shm::FLAG_POSITION;
            }
        }
        // (0.5.18) The pose given to the game (and remembered for its pictures) smoothed; the
        // picture is sent with it and the runtime turns it to the real head. Held or lost: the
        // filter starts again.
        if cfg.head_filter && head.is_some() && !hold {
            pose = self
                .head_filter
                .step(pose, placed, cfg.head_dead_zone, Instant::now());
        } else {
            self.head_filter.reset();
        }
        // `head_lead`: a turning head as it will be when the picture is seen. Remembered as the pose of the
        // picture too, so it is sent with the very pose it was drawn with. (With `head_filter` as well: what the
        // lead adds comes on top of the smoothed pose.)
        let plain = pose;
        let mut led = pose.q;
        if head.is_some() {
            led = self.lead.turn(pose.q);
        }
        if cfg.head_lead.turn() {
            pose.q = led;
        }
        self.frame_no = self.frame_no.wrapping_add(1);
        let seq = shm::publish_pose(&shm::PoseSample {
            flags,
            time_us: self.started.elapsed().as_micros() as u64,
            orient: pose.q,
            pos: pose.p,
            ipd: eyes.map_or(0.0, |e| e.ipd),
            fov,
            frame: self.frame_no,
        });
        self.pose_published = true;
        self.last_head_seq = seq;
        if seq != 0 && head.is_some() {
            self.history[(seq as usize >> 1) % HISTORY] = (seq, pose);
            self.lead
                .given(seq, plain, led, placed && !hold, Instant::now());
            crate::burst::head(seq, pose);
            if crate::gaze::wanted(cfg) {
                crate::gaze::head(seq, pose.q);
            }
        }
        self.head = head;
    }

    /// (0.5.107) The game can be asked for a view of its own for each eye now: every picture is drawn for
    /// one eye, and the other's is made by us or is its own last one; and the mod knows how. Not with
    /// the weapon wheel or the markers open: they are kept in the world from one picture to the next.
    fn lens_ok(&self, cfg: &Config) -> bool {
        cfg.lens_view
            && cfg.stereo
            && cfg.stereo_alternate
            && cfg.stereo_alternate_pure
            && cfg.own_other_eye
            && cfg.fov_v_deg <= 0.0
            && self.turns
            && crate::cam::knows_shift()
            && !crate::pad::weapon_wheel()
            && !self.markers.open()
    }

    /// (0.5.119) The top of the view can be left out now (`view_top`): the mod knows how. Not with the weapon
    /// wheel or the markers open, where the game goes by the picture's middle, nor in a scene or the
    /// game's menu, whose pictures are not the headset's own view and get no shift.
    fn top_ok(&self, cfg: &Config) -> bool {
        cfg.view_top < 1.0
            && self.top_refused != Some(cfg.view_top)
            && crate::cam::knows_shift()
            && !shm::scene()
            && !shm::game_paused()
            && !crate::pad::weapon_wheel()
            && !self.markers.open()
    }

    /// (0.5.119) What a picture of the headset's own view says of the shift asked for: a mod that knows
    /// of shifts but not of one for both eyes draws without, and then black shows at the bottom too.
    fn top_seen(&mut self, cfg: &Config, frame: &Frame) {
        let Some(asked) = self.top_asked.filter(|s| s.abs() > TOP_LEAST) else {
            self.top_without = 0;
            return;
        };
        let ours = frame.cam.is_some_and(|c| c.aspect > 0.0)
            && (frame.fov_deg - self.game_fov_deg).abs() < cuts::SAME_FOV_DEG;
        if !ours {
            return;
        }
        if (frame.shift[1] - asked).abs() < 0.01 {
            self.top_without = 0;
            if !self.top_drawn {
                self.top_drawn = true;
                log!(
                    "headset: view_top {}: the game draws without the top of the view (shift {:.3}, {:.1} degrees high, shape {:.3})",
                    cfg.view_top, frame.shift[1], frame.fov_deg, frame.aspect
                );
            }
        } else if frame.shift[1] == 0.0 {
            self.top_without += 1;
            if self.top_without >= TOP_WITHOUT_MOST {
                self.top_refused = Some(cfg.view_top);
                self.top_without = 0;
                log!("headset: view_top is not used: the pictures come without the shift (it needs a newer vivr.dll); the whole height is drawn again");
            }
        }
    }

    fn pose_of(&self, seq: u32) -> Option<Pose> {
        if seq == 0 {
            return None;
        }
        let (stored, pose) = self.history[(seq as usize >> 1) % HISTORY];
        (stored == seq).then_some(pose)
    }

    /// `head_lead` for the place: where the head is in this headset frame, if the headset knows.
    fn place_now(&self) -> Option<[f32; 3]> {
        self.lead
            .place()
            .filter(|_| config::get().head_lead.place())
    }

    fn hotkeys(&mut self, cfg: &Config) {
        if !cfg.hotkeys {
            return;
        }
        for action in self.keys.poll() {
            match action {
                Action::DelayUp | Action::DelayDown => {
                    let c = config::update(|c| {
                        c.delay_frames = if action == Action::DelayUp {
                            c.delay_frames + 1
                        } else {
                            c.delay_frames.saturating_sub(1)
                        }
                    });
                    log!(
                        "hotkey: delay_frames = {} (to keep it, write it in vivr_host.toml)",
                        c.delay_frames
                    );
                }
                Action::Smaller | Action::Bigger => {
                    let c = config::update(|c| {
                        c.image_scale += if action == Action::Bigger {
                            0.01
                        } else {
                            -0.01
                        }
                    });
                    log!(
                        "hotkey: image_scale = {:.2} (to keep it, write it in vivr_host.toml)",
                        c.image_scale
                    );
                }
                Action::Recentre => {
                    self.anchor = None;
                    log!("hotkey: the flat screen is hung in front again");
                }
                Action::NextMode => {
                    let c = config::update(|c| {
                        c.mode = match c.mode {
                            Mode::Auto => Mode::Screen,
                            Mode::Screen => Mode::Vr,
                            Mode::Vr => Mode::Auto,
                        }
                    });
                    log!("hotkey: mode = {:?}", c.mode);
                }
                Action::StereoToggle => {
                    let c = config::update(|c| c.stereo = !c.stereo);
                    log!(
                        "hotkey: stereo = {} (to keep it, write it in vivr_host.toml)",
                        c.stereo
                    );
                }
                Action::PanelToggle => {
                    let c = config::update(|c| c.ui_panel = !c.ui_panel);
                    log!(
                        "hotkey: ui_panel = {} (to keep it, write it in vivr_host.toml)",
                        c.ui_panel
                    );
                }
                Action::PanelBigger | Action::PanelSmaller => {
                    let c = config::update(|c| {
                        c.ui_width *= if action == Action::PanelBigger {
                            1.03
                        } else {
                            1.0 / 1.03
                        }
                    });
                    log!(
                        "hotkey: ui_width = {:.2} m (to keep it, write it in vivr_host.toml)",
                        c.ui_width
                    );
                }
                Action::ReticleToggle => {
                    let c = config::update(|c| c.ui_hide_reticle = !c.ui_hide_reticle);
                    log!(
                        "hotkey: ui_hide_reticle = {} (to keep it, write it in vivr_host.toml)",
                        c.ui_hide_reticle
                    );
                }
                Action::StereoMore | Action::StereoLess => {
                    let c = config::update(|c| {
                        c.stereo_strength += if action == Action::StereoMore {
                            0.1
                        } else {
                            -0.1
                        }
                    });
                    log!(
                        "hotkey: stereo_strength = {:.1} (to keep it, write it in vivr_host.toml)",
                        c.stereo_strength
                    );
                }
            }
        }
    }

    /// The controllers become the game's pad, and the game's rumble goes to them. Returns what
    /// they say now (`None`: the runtime gives them to no one).
    unsafe fn read_controllers(&mut self, cfg: &Config) -> Result<Option<Touch>, String> {
        let Some(input) = self.rt.input.as_ref().filter(|_| self.controllers) else {
            return Ok(None);
        };
        let api = &self.rt.api;
        let mut eyes = self.gaze.set.filter(|_| crate::gaze::wanted(cfg));
        let with_eyes = eyes.is_some();
        let touch = input.read(api, self.handle, &mut eyes)?;
        if with_eyes && eyes.is_none() {
            self.gaze.set = None;
        }
        if touch.is_some() && !self.controllers_seen {
            self.controllers_seen = true;
            log!("headset: the Quest controllers are in use: they now act as the game's pad 1");
        }
        if !self.controllers_seen {
            return Ok(touch);
        }
        // Once seen, the pad stays plugged in (still, while the controllers say nothing) until
        // the session ends: a pad that comes and goes would pause the game.
        let now_ms = self.started.elapsed().as_millis() as u64;
        let (left_free, at_belt) = (crate::pad::left_free(), crate::pad::at_belt());
        self.mapper.down_is_menus = crate::pad::down_is_menus();
        let mapped = touch
            .map(|t| crate::padmap::Touch {
                left_free: left_free && t.left_trigger < 0.3,
                at_belt,
                ..t
            })
            .map(|t| {
                // The Steam Frame controllers have a layout of their own (padmap.rs).
                if t.frame {
                    (self.mapper.map_frame(&t, now_ms, cfg.dead_zone), true)
                } else {
                    (self.mapper.map(&t, now_ms, cfg.dead_zone), false)
                }
            });
        pad::set(
            Some(mapped.map(|m| m.0).unwrap_or_default()),
            mapped.is_some_and(|m| m.1),
        );
        let (mut low, mut high) = pad::rumble();
        if cfg.vibration_limit {
            let on_foot =
                crate::shm::game_state().is_some_and(|g| g.flags & crate::shm::GAME_ON_FOOT != 0);
            let (out, cut) = self.rumble_limit.step((low, high), on_foot, Instant::now());
            if let Some(why) = cut {
                self.rumble_cuts += 1;
                if self.rumble_cuts <= 40 {
                    log!("headset: the game's rumble ({low:.2}, {high:.2}) did not stop ({why:?}, on foot {on_foot}): silenced ({} so far)", self.rumble_cuts);
                }
            }
            (low, high) = out;
        }
        // (0.5.18) `vibration_mix`: each hand also gets part of the other motor (idea from larp-vr's
        // rumble mix, GPL-3.0, github.com/egaliTechnology/larp-vr, crates/larp-gpu/src/vr/mod.rs).
        let m = cfg.vibration_mix;
        let (low, high) = (low.max(high * m), high.max(low * m));
        let strength = if touch.is_some() {
            [low * cfg.vibration, high * cfg.vibration]
        } else {
            [0.0; 2]
        };
        let flags = crate::shm::game_state().map_or(0, |g| g.flags);
        let strength = self.guns.step(
            flags,
            strength,
            if touch.is_some() { cfg.vibration } else { 0.0 },
            Instant::now(),
        );
        let strength = if cfg.vibration > 0.0 {
            self.wheel.with_buzz(strength, Instant::now())
        } else {
            strength
        };
        input.vibrate(
            api,
            self.handle,
            crate::fist::with_buzz(crate::holster::with_buzz(strength)),
            &mut self.buzz,
        );
        Ok(touch)
    }

    /// (0.5.136) While the player lines up the sharp spot (lineup.rs): reads the gaze in the head's own space, the
    /// head and the eyes of the same moment. After `read_gaze` in the same frame, which synced the action.
    unsafe fn line_up(&mut self, time: xr::Time) {
        use crate::lineup;
        if !lineup::busy() {
            self.gaze.lining = None;
            return;
        }
        let now = Instant::now();
        if lineup::begins(now) {
            self.ensure_marks();
            self.gaze.lining = Some(lineup::Run::new(now));
        }
        let focused = self.state == xr::SessionState::FOCUSED;
        let seen = (self.gaze.space.filter(|_| focused))
            .and_then(|space| eyes::look(&self.rt.api, space, self.view, time));
        let end = match &mut self.gaze.lining {
            Some(_) if self.marks_chain.is_none() => Some(lineup::End::NoDot),
            Some(run) => run.step(seen, now),
            // (Begun in a session that is over.)
            None => lineup::busy().then_some(lineup::End::NoDot),
        };
        if let Some(end) = end {
            self.gaze.lining = None;
            lineup::ends(end);
        }
    }

    /// (0.5.121) Reads where the eyes look, for the box of `dlss_center`, and says in the log whether it comes
    /// (never where to). After `read_controllers` in the same frame.
    unsafe fn read_gaze(&mut self, cfg: &Config, time: xr::Time) {
        use crate::gaze;
        let now = Instant::now();
        if !crate::gaze::wanted(cfg) {
            if self.gaze.said != GazeSaid::Unasked {
                self.gaze.said = GazeSaid::Unasked;
                gaze::forget();
            }
            return;
        }
        if self.gaze.said == GazeSaid::Unasked {
            (self.gaze.said, self.gaze.there) = (GazeSaid::Nothing, now);
        }
        let (Some(set), Some(space)) = (self.gaze.set, self.gaze.space) else {
            if self.gaze.said != GazeSaid::Never {
                self.gaze.said = GazeSaid::Never;
                gaze::forget();
                log!(
                    "headset: dlss_center_follow: no gaze in this session ({}): the box is round what is straight ahead",
                    match &self.rt.eyes {
                        Err(why) => why.as_str(),
                        Ok(_) => "the runtime refused its action",
                    }
                );
            }
            return;
        };
        let api = &self.rt.api;
        let focused = self.state == xr::SessionState::FOCUSED;
        // (With the controllers the two are synced together.)
        let synced = focused && (self.controllers || eyes::sync(api, self.handle, set));
        let seen = if synced {
            eyes::look(api, space, self.local, time)
        } else {
            None
        };
        gaze::ASKED.fetch_add(1, Ordering::Relaxed);
        if let Some((_, at)) = seen {
            gaze::VALID.fetch_add(1, Ordering::Relaxed);
            let old = time.as_nanos() - at;
            if at > 0 && (0..1_000_000_000).contains(&old) {
                gaze::TIMED.fetch_add(1, Ordering::Relaxed);
                gaze::OLD_US.fetch_add(old as u64 / 1000, Ordering::Relaxed);
            }
        }
        // (A sample without a time is a new one each frame.)
        let sample = seen.map_or(0, |s| if s.1 > 0 { s.1 } else { time.as_nanos() });
        gaze::gaze(seen.map(|s| s.0), sample, now);

        if seen.is_some() || !focused {
            self.gaze.there = now;
        }
        let away = now.saturating_duration_since(self.gaze.there) > GAZE_AWAY;
        let say = match self.gaze.said {
            GazeSaid::On if away => GazeSaid::Lost,
            GazeSaid::Nothing if away => GazeSaid::Waiting,
            GazeSaid::On => return,
            _ if seen.is_some() => GazeSaid::On,
            _ => return,
        };
        self.gaze.said = say;
        self.gaze.lines += 1;
        if self.gaze.lines > GAZE_LINES {
            return;
        }
        match say {
            GazeSaid::On => log!("headset: dlss_center_follow: the gaze comes: the box follows the eyes"),
            GazeSaid::Lost => log!("headset: dlss_center_follow: the gaze is gone: until it returns the picture is as dlss_center_lost says"),
            _ => log!(
                "headset: dlss_center_follow: no gaze comes (the runtime says that this headset {}): the box is round what is straight ahead. In SteamVR, the settings of Steam Link have \"Share eye tracking data to other apps on this PC\"; then start SteamVR and the game again",
                match self.gaze.offered {
                    Some(true) => "gives it",
                    Some(false) => "does not give it",
                    None => "may give it",
                }
            ),
        }
    }

    /// (0.5.127) `hand_steady`: `hands`, told for `ahead`, as they are given to the game; `shown`: when this
    /// headset frame is shown.
    unsafe fn steady_hands(
        &mut self,
        much: f32,
        hands: &mut [shm::Hand; 2],
        shown: xr::Time,
        ahead: xr::Time,
    ) {
        use crate::steady::{Told, PROBE_S};
        let (Some(input), Some(spaces)) = (self.rt.input.as_ref(), self.hand_spaces.as_ref())
        else {
            return;
        };
        let shown_ns = shown.as_nanos();
        let dt = self.steady.next(shown_ns);
        let whole = shm::HAND_POSITION | shm::HAND_ORIENTATION;
        let ahead_s = (ahead.as_nanos() - shown.as_nanos()) as f32 * 1e-9;
        let probe_s = ahead_s.max(PROBE_S);
        // (One more look at each hand, or two: a hand not placed, or none at all, needs none.)
        let any = hands.iter().any(|h| h.flags & whole == whole);
        let at = |ns: i64, known: xr::Time| {
            if !any || ns == known.as_nanos() {
                *hands
            } else {
                input.locate(&self.rt.api, spaces, self.local, xr::Time::from_nanos(ns))
            }
        };
        let now = at(shown.as_nanos(), ahead);
        let probe = at(shown.as_nanos() + (f64::from(probe_s) * 1e9) as i64, ahead);
        for (k, hand) in hands.iter_mut().enumerate() {
            let pose = |h: &shm::Hand| {
                (h.flags & whole == whole).then_some(Pose {
                    q: h.orient,
                    p: h.pos,
                })
            };
            let (Some(shown), Some(probe), Some(ahead)) =
                (pose(&now[k]), pose(&probe[k]), pose(hand))
            else {
                self.steady.forget(k);
                continue;
            };
            self.lead
                .hand(k, shown_ns, shown.p, ahead.p, ahead_s * 1000.0);
            let told = Told {
                shown,
                probe,
                probe_s,
                ahead,
                ahead_s,
                tracked: hand.flags & shm::HAND_TRACKED != 0,
            };
            let out = self.steady.step(k, &told, much, dt);
            (hand.orient, hand.pos) = (out.q, out.p);
        }
    }

    /// Publishes where the two controllers are at `time` (the head's time), for the mod's arms. `shown`: when
    /// this headset frame is shown.
    unsafe fn publish_hands(
        &mut self,
        cfg: &Config,
        touch: Option<Touch>,
        shown: xr::Time,
        time: xr::Time,
    ) {
        // A real pad moves the mod's menu too (pad.rs `menu_nav`): told with or without controllers.
        shm::set_pad_nav(pad::menu_nav());
        let (Some(input), Some(spaces)) = (self.rt.input.as_ref(), self.hand_spaces.as_ref())
        else {
            return;
        };
        let mut hands = match touch {
            Some(_) => input.locate(&self.rt.api, spaces, self.local, time),
            None => [shm::Hand::default(); 2],
        };
        if let Some(t) = touch {
            (hands[0].trigger, hands[0].grip, hands[0].buttons) =
                (t.left_trigger, t.left_grip, t.buttons[0]);
            (hands[1].trigger, hands[1].grip, hands[1].buttons) =
                (t.right_trigger, t.right_grip, t.buttons[1]);
            // (0.5.40) A grip that is the game's LB or RB (with the right stick pressed) is not a hand
            // that closes on something for the mod.
            for (hand, taken) in hands.iter_mut().zip(self.mapper.grips_taken()) {
                if taken {
                    hand.grip = 0.0;
                }
            }
        }
        // (0.5.41) Steering by hand. (0.5.63) Before the hands go to the mod: a left grip that is the
        // wheel's (wheel.rs) is not a hand that takes the gun.
        let placed = |h: &shm::Hand| (h.flags & shm::HAND_POSITION != 0).then_some(h.pos);
        let head = self
            .head
            .and_then(|h| math::flat_yaw(h.q).map(|y| (h.p, [-y.sin(), -y.cos()])));
        let steering = {
            let c = crate::config::get();
            crate::wheel::Seen {
                driving: touch.is_some() && c.wheel_hand && pad::driving(),
                left_there: c.wheel_two_hands && pad::at_wheel(),
                head,
                hands: [placed(&hands[0]), placed(&hands[1])],
                grips: [hands[0].grip, hands[1].grip],
            }
        };
        let held = self.wheel.step(&steering, Instant::now());
        pad::set_wheel(held, self.wheel.left_is_wheels());
        if self.wheel.left_is_wheels() {
            hands[0].grip = 0.0;
        }
        // (0.5.127) Steady from here on. The wheel above and the fists below go by the hands as they were told.
        let told = [placed(&hands[0]), placed(&hands[1])];
        self.steady_hands(cfg.hand_steady, &mut hands, shown, time);
        let whole = shm::HAND_POSITION | shm::HAND_ORIENTATION;
        self.wrist_hand = (hands[0].flags & whole == whole && math::is_unit(hands[0].orient))
            .then_some(Pose {
                q: hands[0].orient,
                p: hands[0].pos,
            });
        let any = hands.iter().any(|h| h.flags != 0);
        if any && !self.hands_seen {
            self.hands_seen = true;
            log!(
                "headset: the controllers are placed (left at {:.2?}, right at {:.2?}; head at {:.2?}): published for the mod's arms",
                hands[0].pos,
                hands[1].pos,
                self.head.map_or([0.0; 3], |h| h.p)
            );
        }
        if any || self.hands_published {
            // Gamepad mode: a real pad's right stick turns the view as the controllers' does, and
            // the mod (which keeps the game's own turns of its camera off the view, and turns in
            // steps) must know of either.
            let real_stick = crate::config::get()
                .gamepad()
                .then(pad::real_right_stick)
                .flatten();
            let stick = touch
                .map(|t| {
                    if self.mapper.stick_taken() {
                        [0.0; 2]
                    } else {
                        t.right_stick
                    }
                })
                .map(|s| crate::padmap::either_stick(s, real_stick))
                .filter(|s| s.iter().all(|v| v.is_finite()));
            let left_stick = touch
                .map(|t| t.left_stick)
                .filter(|s| s.iter().all(|v| v.is_finite()));
            shm::publish_hands(
                &hands,
                stick,
                left_stick,
                touch.is_some(),
                touch.is_some() && self.mapper.wheel_held(),
                held.is_some_and(|s| s.hands[0]),
                touch.is_some() && self.mapper.map_held(),
                self.started.elapsed().as_micros() as u64,
                self.last_head_seq,
                self.frame_no,
            );
            self.hands_published = any;
        }
        // (0.5.23) Fists: a fast swing of a closed hand is a punch (fist.rs).
        crate::fist::frame(
            self.head.filter(|_| touch.is_some()).map(|h| h.p),
            told,
            [hands[0].trigger, hands[1].trigger],
        );
        self.stats.hands[0] += u32::from(hands[0].flags & shm::HAND_POSITION != 0);
        self.stats.hands[1] += u32::from(hands[1].flags & shm::HAND_POSITION != 0);
        self.hand_turn(touch.is_some().then_some(hands[0]));
    }

    /// The left hand's heading from the head's, for the pad (`move_dir = hand`). A hand that
    /// points nearly straight up or down keeps its last good heading.
    fn hand_turn(&mut self, left: Option<shm::Hand>) {
        let head = self.head.and_then(|h| math::flat_yaw(h.q));
        let hand = left
            .filter(|h| h.flags & shm::HAND_ORIENTATION != 0 && math::is_unit(h.orient))
            .and_then(|h| match math::flat_yaw(h.orient) {
                Some(y) => {
                    self.hand_yaw = Some(y);
                    Some(y)
                }
                None => self.hand_yaw,
            });
        if left.is_none() {
            self.hand_yaw = None;
        }
        pad::set_hand_turn(match (hand, head) {
            (Some(a), Some(b)) => Some(crate::padmap::hand_turn(a, b)),
            _ => None,
        });
    }

    unsafe fn drop_chain(&mut self) {
        self.renderer.clear_targets();
        if let Some(chain) = self.chain.take() {
            (self.rt.api.destroy_swapchain)(chain.handle);
        }
        if self.shown.is_some_and(|s| !s.stereo) {
            self.shown = None;
        }
    }

    unsafe fn drop_ui(&mut self) {
        self.renderer.clear_ui_targets();
        if let Some(chain) = self.ui_chain.take() {
            (self.rt.api.destroy_swapchain)(chain.handle);
        }
        self.ui_drawn_at = None;
    }

    /// The panel's swapchain for interfaces of `width` x `height`, `pixels` wide.
    unsafe fn ensure_ui(&mut self, width: u32, height: u32, pixels: u32) -> Result<(), String> {
        let h = ((u64::from(height.max(1)) * u64::from(pixels)) / u64::from(width.max(1))).max(1)
            as u32;
        let (w, h) = math::fit(pixels, h, self.max_size.0, self.max_size.1);
        // (0.5.86) Below it, room for the markers' parts.
        let room = math::markers_room(h);
        let room = if h + room <= self.max_size.1 { room } else { 0 };
        if self
            .ui_chain
            .as_ref()
            .is_some_and(|c| c.source == (width, height) && c.width == w)
        {
            return Ok(());
        }
        self.drop_ui();
        let Some(format) = math::choose_format(&self.formats) else {
            return Err(format!(
                "the runtime offers no 8-bit colour format for the panel (it offers {:?})",
                self.formats
            ));
        };
        let (handle, raw) = self.make_swapchain(format, w, h + room)?;
        self.ui_room = room;
        self.ui_chain = Some(Chain {
            handle,
            width: w,
            height: h,
            source: (width, height),
            released: false,
        });
        self.renderer
            .set_ui_targets(&raw, DXGI_FORMAT(format as i32), w, h, room)?;
        log!("headset: interface panel: swapchain of {w}x{h}, format {format}, {} images, for the game's interface of {width}x{height}", raw.len());
        Ok(())
    }

    /// (0.5.42) The rings' picture, made the first time one is shown.
    unsafe fn ensure_marks(&mut self) {
        if self.marks_chain.is_some() || self.marks_failed {
            return;
        }
        let made = (|| {
            let format = math::choose_format(&self.formats).ok_or("no 8-bit colour format")?;
            let data = crate::marks::pixels(math::is_bgra(format));
            let side = crate::marks::SIDE;
            self.make_still(format, crate::marks::TILES * side, side, &data)
        })();
        match made {
            Ok(h) => {
                self.marks_chain = Some(h);
                log!("headset: the rings where a hand has something to do are ready");
            }
            Err(e) => {
                self.marks_failed = true;
                log!("headset: no rings where a hand has something to do: {e}");
            }
        }
    }

    unsafe fn ensure_scope(&mut self) {
        if self.scope_chain.is_some() {
            return;
        }
        let made = math::choose_format(&self.formats)
            .ok_or_else(|| String::from("no 8-bit colour format"))
            .and_then(|format| {
                let data = crate::marks::frame_pixels(math::is_bgra(format));
                self.make_still(
                    format,
                    crate::marks::FRAME_SIDE,
                    crate::marks::FRAME_SIDE,
                    &data,
                )
            });
        match &made {
            Ok(_) => log!("headset: the rifles' scope is ready"),
            Err(e) => log!("headset: no frame for the rifles' scope: {e}"),
        }
        self.scope_chain = Some(made.ok());
    }

    /// A swapchain with one picture that never changes.
    unsafe fn make_still(
        &self,
        format: i64,
        width: u32,
        height: u32,
        data: &[u8],
    ) -> Result<xr::Swapchain, String> {
        let (handle, raw) = self.make_swapchain(format, width, height)?;
        if let Err(e) = self.fill_still(handle, &raw, format, width, data) {
            (self.rt.api.destroy_swapchain)(handle);
            return Err(e);
        }
        Ok(handle)
    }

    unsafe fn fill_still(
        &self,
        handle: xr::Swapchain,
        raw: &[*mut c_void],
        format: i64,
        width: u32,
        data: &[u8],
    ) -> Result<(), String> {
        let api = &self.rt.api;
        let mut index = 0u32;
        check(
            "xrAcquireSwapchainImage",
            (api.acquire_swapchain_image)(handle, std::ptr::null(), &mut index),
        )?;
        let wait = xr::SwapchainImageWaitInfo {
            ty: xr::StructureType::SWAPCHAIN_IMAGE_WAIT_INFO,
            next: std::ptr::null(),
            timeout: xr::Duration::from_nanos(2_000_000_000),
        };
        if check(
            "xrWaitSwapchainImage",
            (api.wait_swapchain_image)(handle, &wait),
        )? == xr::Result::TIMEOUT_EXPIRED
        {
            return Err("xrWaitSwapchainImage: no image in 2 s".into());
        }
        let image = raw
            .get(index as usize)
            .copied()
            .ok_or("an image that is not there")?;
        let filled = crate::marks::fill(
            self.renderer.queue(),
            image,
            DXGI_FORMAT(format as i32),
            width,
            data,
        );
        check(
            "xrReleaseSwapchainImage",
            (api.release_swapchain_image)(handle, std::ptr::null()),
        )?;
        filled.map_err(|e| format!("the picture: {e}"))
    }

    unsafe fn drop_eyes(&mut self) {
        self.renderer.clear_eye_targets();
        if let Some(eyes) = self.eyes.take() {
            for eye in eyes {
                (self.rt.api.destroy_swapchain)(eye.handle);
            }
        }
        if self.shown.is_some_and(|s| s.stereo) {
            self.shown = None;
        }
    }

    /// A swapchain of `width` x `height` and its images; nothing is left behind on failure.
    unsafe fn make_swapchain(
        &self,
        format: i64,
        width: u32,
        height: u32,
    ) -> Result<(xr::Swapchain, Vec<*mut c_void>), String> {
        let api = &self.rt.api;
        let info = xr::SwapchainCreateInfo {
            ty: xr::StructureType::SWAPCHAIN_CREATE_INFO,
            next: std::ptr::null(),
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT
                | xr::SwapchainUsageFlags::SAMPLED,
            format,
            sample_count: 1,
            width,
            height,
            face_count: 1,
            array_size: 1,
            mip_count: 1,
        };
        let mut handle = xr::Swapchain::NULL;
        check(
            "xrCreateSwapchain",
            (api.create_swapchain)(self.handle, &info, &mut handle),
        )?;
        let images = (|| {
            let mut count = 0u32;
            check(
                "xrEnumerateSwapchainImages",
                (api.enumerate_swapchain_images)(handle, 0, &mut count, std::ptr::null_mut()),
            )?;
            let mut images = vec![
                xr::SwapchainImageD3D12KHR {
                    ty: xr::StructureType::SWAPCHAIN_IMAGE_D3D12_KHR,
                    next: std::ptr::null_mut(),
                    texture: std::ptr::null_mut(),
                };
                count as usize
            ];
            check(
                "xrEnumerateSwapchainImages",
                (api.enumerate_swapchain_images)(
                    handle,
                    count,
                    &mut count,
                    images.as_mut_ptr().cast(),
                ),
            )?;
            Ok::<Vec<*mut c_void>, String>(
                images
                    .iter()
                    .take(count as usize)
                    .map(|i| i.texture)
                    .collect(),
            )
        })();
        match images {
            Ok(raw) => Ok((handle, raw)),
            Err(e) => {
                (api.destroy_swapchain)(handle);
                Err(e)
            }
        }
    }

    /// The two headset swapchains (left, right) of the stereo picture, for game pictures of
    /// `width` x `height`, each at most `widest` pixels wide (0: as the game's).
    unsafe fn ensure_eyes(&mut self, width: u32, height: u32, widest: u32) -> Result<(), String> {
        let key = (width, height, widest);
        if self.eyes.is_some() && self.eye_key == key {
            return Ok(());
        }
        self.drop_eyes();
        let (mut w, mut h) = (width.max(1), height.max(1));
        if widest > 0 && w > widest {
            h = ((u64::from(h) * u64::from(widest)) / u64::from(w)).max(1) as u32;
            w = widest;
        }
        let (w, h) = math::fit(w, h, self.max_size.0, self.max_size.1);
        let Some(format) = math::choose_format(&self.formats) else {
            return Err(format!(
                "the runtime offers no 8-bit colour format for its pictures (it offers {:?})",
                self.formats
            ));
        };
        let (left, left_raw) = self.make_swapchain(format, w, h)?;
        let (right, right_raw) = match self.make_swapchain(format, w, h) {
            Ok(r) => r,
            Err(e) => {
                (self.rt.api.destroy_swapchain)(left);
                return Err(e);
            }
        };
        let chain = |handle| Chain {
            handle,
            width: w,
            height: h,
            source: (width, height),
            released: false,
        };
        // Owned from here: a failure below destroys them through `drop_eyes`.
        self.eyes = Some([chain(left), chain(right)]);
        self.eye_key = key;
        self.renderer
            .set_eye_targets([&left_raw, &right_raw], DXGI_FORMAT(format as i32), w, h)?;
        log!(
            "headset: stereo: two swapchains of {w}x{h} (left, right), format {format}, {} images each, for game pictures of {width}x{height}",
            left_raw.len()
        );
        Ok(())
    }

    /// How each eye's picture is made from `frame` and its depth.
    fn stereo_of(&self, cfg: &Config, frame: &Frame) -> Stereo {
        let fov_deg = if frame.fov_deg >= GAME_FOV_MIN * 0.5 {
            frame.fov_deg
        } else {
            self.game_fov_deg.max(GAME_FOV_MIN)
        };
        // The picture as the game drew it (not as `image_scale` shows it).
        let (th, _) = math::fov_tangents(fov_deg, frame.aspect, cfg.fov_horizontal, 1.0);
        // (A part of a 16:9 picture's width: the same angle in a narrower view.)
        // (`stereo_far_depth`: what is in use, not what is set.)
        let (strength, most, knee) = cfg.depth_in_use();
        let max_shift = most * frame.width as f32 / (frame.height.max(1) as f32 * frame.aspect);
        Stereo {
            // (Aiming with `stereo_held = "aim"`: less and less, down to one picture for both eyes.)
            k: math::stereo_shift(self.ipd * strength, cfg.stereo_near, th)
                * self.held.depth_left(),
            max_shift,
            steps: match &frame.depth {
                Some(d) if cfg.stereo_steps_auto => {
                    crate::render::steps_for(max_shift, d.used.0, cfg.stereo_steps)
                }
                _ => cfg.stereo_steps,
            },
            inverted: true,
            show_depth: cfg.stereo_show_depth,
            bars: cfg.stereo_bars,
            fill: cfg.stereo_fill,
            fill_margin_px: cfg.stereo_fill_margin,
            fill_blur_px: cfg.stereo_fill_blur,
            fill_wide: cfg.stereo_fill_wide,
            knee,
            alternate: cfg.stereo_alternate,
            pure: cfg.stereo_alternate && cfg.stereo_alternate_pure,
            aim: self.aim_shift,
            flat: math::flat_depths(
                cfg.stereo_near,
                if pad::in_vehicle() {
                    cfg.stereo_car_far
                } else {
                    0.0
                },
            ),
            held: self.held.in_hands(cfg.stereo_near, cfg.stereo_held_far),
            thin: cfg.stereo_thin,
            posts: cfg.stereo_posts,
            smooth: cfg.stereo_smooth,
            steady: cfg.stereo_steady,
            steady_wide: cfg.stereo_steady_wide,
            whole: cfg.stereo_whole,
            quick: cfg.stereo_quick,
            // (0.5.19) PureDark AFW: the cameras as far apart as the eyes (or as set).
            afw_baseline: if (cfg.puredark || cfg.own_other_eye)
                && cfg.stereo_alternate
                && cfg.stereo_alternate_pure
            {
                if cfg.puredark_baseline > 0.0 {
                    cfg.puredark_baseline
                } else {
                    self.ipd
                }
            } else {
                0.0
            },
            blurred: self
                .mapper
                .scene_blurs(self.started.elapsed().as_millis() as u64)
                || pad::weapon_wheel(),
        }
    }

    /// How large the rings of light are now that a hand has still to go to: they breathe a little.
    fn breath(&self) -> f32 {
        1.0 + 0.10 * (self.started.elapsed().as_secs_f32() * 5.0).sin()
    }

    /// (`marks_behind`) The rings and wires to draw into the eyes' pictures made from `frame`, shown with the pose `at`
    /// (`None`: its own). `None`: they are a layer over it.
    fn rings_for(
        &self,
        cfg: &Config,
        frame: &Frame,
        at: Option<Pose>,
    ) -> Option<crate::marks::Pieces> {
        if !cfg.marks_behind || !self.vr || shm::game_paused() {
            return None;
        }
        let head = at.or_else(|| self.pose_of(frame.pose_seq))?;
        let fov_deg = if frame.fov_deg >= GAME_FOV_MIN * 0.5 {
            frame.fov_deg
        } else {
            self.game_fov_deg.max(GAME_FOV_MIN)
        };
        // (As in `stereo_of`.)
        let tan = math::fov_tangents(fov_deg, frame.aspect, cfg.fov_horizontal, 1.0);
        let near = frame.cam.map(|c| c.near).filter(|n| *n > 0.0);
        Some(crate::marks::Pieces::of(
            self.marks.of(frame.pose_seq),
            (head.q, head.p),
            self.breath(),
            (near.unwrap_or(cfg.stereo_near), tan, frame.shift),
        ))
    }

    /// The headset swapchain for game pictures of `width` x `height`.
    unsafe fn ensure_chain(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self
            .chain
            .as_ref()
            .is_some_and(|c| c.source == (width, height))
        {
            return Ok(());
        }
        self.drop_chain();
        let api = &self.rt.api;
        let (w, h) = math::fit(width, height, self.max_size.0, self.max_size.1);
        let Some(format) = math::choose_format(&self.formats) else {
            return Err(format!(
                "the runtime offers no 8-bit colour format for its pictures (it offers {:?})",
                self.formats
            ));
        };
        let info = xr::SwapchainCreateInfo {
            ty: xr::StructureType::SWAPCHAIN_CREATE_INFO,
            next: std::ptr::null(),
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT
                | xr::SwapchainUsageFlags::SAMPLED,
            format,
            sample_count: 1,
            width: w,
            height: h,
            face_count: 1,
            array_size: 1,
            mip_count: 1,
        };
        let mut handle = xr::Swapchain::NULL;
        check(
            "xrCreateSwapchain",
            (api.create_swapchain)(self.handle, &info, &mut handle),
        )?;
        // Owned from here: a failure below destroys it through `drop_chain`.
        self.chain = Some(Chain {
            handle,
            width: w,
            height: h,
            source: (width, height),
            released: false,
        });
        let mut count = 0u32;
        check(
            "xrEnumerateSwapchainImages",
            (api.enumerate_swapchain_images)(handle, 0, &mut count, std::ptr::null_mut()),
        )?;
        let mut images = vec![
            xr::SwapchainImageD3D12KHR {
                ty: xr::StructureType::SWAPCHAIN_IMAGE_D3D12_KHR,
                next: std::ptr::null_mut(),
                texture: std::ptr::null_mut(),
            };
            count as usize
        ];
        check(
            "xrEnumerateSwapchainImages",
            (api.enumerate_swapchain_images)(handle, count, &mut count, images.as_mut_ptr().cast()),
        )?;
        let raw: Vec<*mut c_void> = images
            .iter()
            .take(count as usize)
            .map(|i| i.texture)
            .collect();
        self.renderer
            .set_targets(&raw, DXGI_FORMAT(format as i32), w, h)?;
        log!("headset: swapchain of {w}x{h}, format {format}, {} images, for game pictures of {width}x{height}", raw.len());
        Ok(())
    }

    /// Draws the newest game picture into the headset swapchain (or, in stereo, a picture for
    /// each eye into the two eye swapchains), when there is a new one.
    unsafe fn take_picture(&mut self, cfg: &Config) -> Result<(), String> {
        // (0.5.116) `ready_pictures`: a picture is taken once the card has finished copying it.
        // Taken at once, its draw waits on the card behind the game's own frame, and the headset
        // waits for that draw: its loop then misses frames whenever the game fills the card.
        let ready = cfg.ready_pictures;
        let force = ready
            && self
                .cuts
                .last_picture
                .is_none_or(|t| t.elapsed() > READY_WAIT);
        let (width, height, has_depth, ui_size, serial, fov_deg, head_driven, pose_seq, stamp) = {
            let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: a plain call on a live fence.
            let done = match &shared.copy_fence {
                Some(f) if ready => f.GetCompletedValue(),
                _ => u64::MAX,
            };
            match pick(&shared, self.last_serial, ready, done, force) {
                Picked::Show(f, older) => {
                    if older {
                        self.stats.ready_older += 1;
                    } else if force && f.fence_value > done {
                        self.stats.ready_forced += 1;
                    }
                    (
                        f.width,
                        f.height,
                        f.depth.is_some(),
                        f.ui.as_ref().map(|u| (u.width, u.height)),
                        f.serial,
                        f.fov_deg,
                        f.head_driven,
                        f.pose_seq,
                        f.stamp,
                    )
                }
                Picked::NotYet => {
                    self.stats.ready_waits += 1;
                    return Ok(());
                }
                Picked::Nothing => return Ok(()),
            }
        };
        let around = match cfg.mode {
            Mode::Screen => false,
            Mode::Vr => true,
            Mode::Auto => self.vr,
        };
        let now = Instant::now();
        if let Some(t) = self.cuts.last_picture.replace(now) {
            let gap = now.duration_since(t);
            if gap > cuts::PICTURE_GAP && around {
                cut!(
                    self.cuts,
                    "the game took {} ms to give another picture",
                    gap.as_millis()
                );
            }
        }
        // (0.5.11) A picture the game drew with ANOTHER camera while the mod drives the view:
        // some game script switched script cameras off, and until the mod takes the screen back
        // (its next timer run) the game draws its own third-person camera. Such a picture has
        // that camera's field of view, far from the VR camera's: it is left out, and the last
        // VR picture stays (the headset keeps turning it with the head), for a while at most.
        // (0.5.47) What is seen in a rifle's scope is the VR camera's own, narrow as it is: one
        // picture for both eyes, shown on its own place (see `frame`).
        let scope = if around && head_driven && !shm::game_paused() {
            self.marks.scope(pose_seq, fov_deg)
        } else {
            None
        };
        if scope.is_some() {
            self.ensure_scope();
        }
        let scope = scope.filter(|_| self.scope_chain.flatten().is_some());
        if scope.is_some() {
            self.cuts.foreign_since = None;
        } else if around && head_driven && fov_deg > 0.0 {
            let last = self.cuts.last_fov;
            let foreign = cuts::foreign_fov(fov_deg, last, self.game_fov_deg);
            match (foreign, self.cuts.foreign_since) {
                (true, None) => {
                    self.cuts.foreign_since = Some(now);
                    self.cuts.foreign_n = 1;
                    self.cuts.foreign_fov = fov_deg;
                    self.last_serial = serial;
                    return Ok(());
                }
                (true, Some(t)) if now.duration_since(t) < cuts::FOREIGN_HOLD => {
                    self.cuts.foreign_n += 1;
                    self.last_serial = serial;
                    return Ok(());
                }
                (true, Some(t)) => {
                    // Lasting: a real change of the camera's field of view; shown from now on.
                    self.cuts.foreign_since = None;
                    cut!(
                        self.cuts,
                        "pictures with another field of view ({:.0} instead of {:.0}) for {} ms: taken as a real change and shown",
                        fov_deg,
                        last,
                        now.duration_since(t).as_millis()
                    );
                }
                (false, Some(t)) => {
                    self.cuts.foreign_since = None;
                    self.cuts.foreign_hidden += self.cuts.foreign_n;
                    cut!(
                        self.cuts,
                        "{} pictures of ANOTHER camera of the game (field of view {:.0}, the VR one {:.0}) were NOT shown ({} ms; third person covered)",
                        self.cuts.foreign_n,
                        self.cuts.foreign_fov,
                        last,
                        now.duration_since(t).as_millis()
                    );
                }
                (false, None) => {}
            }
            // (0.5.104) Not from a picture that was not drawn from the head: as a scene starts, its
            // own narrow view would have the headset's left out as another camera's.
            if pose_seq != 0 {
                self.cuts.last_fov = fov_deg;
            }
        } else if !(around && head_driven) {
            // The mod is not driving the view: the next VR picture sets the field of view again.
            self.cuts.last_fov = 0.0;
            self.cuts.foreign_since = None;
        }
        // A picture for each eye while the picture is shown around the head, its depth is there
        // and the runtime says how far apart the eyes are.
        let wants_stereo =
            cfg.stereo && around && scope.is_none() && (0.04..0.09).contains(&self.ipd);
        let stereo = wants_stereo && has_depth;
        if wants_stereo && !has_depth {
            // (0.5.11) One or two pictures without their depth: the last stereo picture stays
            // rather than the view going flat for a picture.
            self.cuts.no_depth_run += 1;
            if self.cuts.no_depth_run <= cuts::FLAT_SKIP
                && self.shown.is_some_and(|s| s.stereo)
                && self.eyes.is_some()
            {
                self.cuts.no_depth_skipped += 1;
                self.last_serial = serial;
                return Ok(());
            }
            self.stats.flat_for_no_depth += 1;
        } else if has_depth {
            self.cuts.no_depth_run = 0;
        }
        if stereo {
            self.ensure_eyes(width, height, cfg.stereo_width)?;
        } else {
            self.ensure_chain(width, height)?;
        }
        // The interface on its panel: only while the picture is around the head.
        let ui_wanted = match ui_size {
            Some((w, h)) if cfg.ui_panel && around => match self.ensure_ui(w, h, cfg.ui_pixels) {
                Ok(()) => true,
                Err(e) => {
                    log!("headset: no interface panel: {e}");
                    config::update(|c| c.ui_panel = false);
                    false
                }
            },
            _ => false,
        };
        if !self.renderer.ready() {
            self.stats.not_ready += 1;
            return Ok(());
        }
        // (0.5.129) `move_between = "wait"`: one that cannot be moved yet.
        if stereo && self.puts_off(cfg, stamp, pose_seq) {
            return Ok(());
        }
        let api = &self.rt.api;
        let mut handles: Vec<xr::Swapchain> =
            match (stereo, self.eyes.as_ref(), self.chain.as_ref()) {
                (true, Some(eyes), _) => vec![eyes[0].handle, eyes[1].handle],
                (false, _, Some(chain)) => vec![chain.handle],
                _ => return Ok(()),
            };
        let ui_handle = self
            .ui_chain
            .as_ref()
            .filter(|_| ui_wanted)
            .map(|c| c.handle);
        if let Some(h) = ui_handle {
            handles.push(h);
        }

        let mut indices = [0usize; 3];
        for (i, handle) in handles.iter().enumerate() {
            let mut index = 0u32;
            check(
                "xrAcquireSwapchainImage",
                (api.acquire_swapchain_image)(*handle, std::ptr::null(), &mut index),
            )?;
            let wait = xr::SwapchainImageWaitInfo {
                ty: xr::StructureType::SWAPCHAIN_IMAGE_WAIT_INFO,
                next: std::ptr::null(),
                timeout: xr::Duration::from_nanos(2_000_000_000),
            };
            if check(
                "xrWaitSwapchainImage",
                (api.wait_swapchain_image)(*handle, &wait),
            )? == xr::Result::TIMEOUT_EXPIRED
            {
                return Err(
                    "xrWaitSwapchainImage: the runtime did not hand over an image in 2 s".into(),
                );
            }
            indices[i] = index as usize;
        }

        // Taken only now: from here to the draw nothing can fail, and the draw signals the read
        // fence in every case, so the present side never waits for a read that is not coming.
        let mut other: Option<Frame> = None;
        let taken: Option<(Frame, ID3D12Fence, u64)> = {
            let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            // (0.5.116) The same choice as above (a newer one may have come since; when none is
            // finished any more, the newest as before).
            let done = match &shared.copy_fence {
                Some(f) if ready => f.GetCompletedValue(),
                _ => u64::MAX,
            };
            let chosen = match pick(&shared, self.last_serial, ready, done, force) {
                Picked::Show(f, _) => Some(f.clone()),
                _ => shared.latest.clone(),
            };
            match (
                shared.epoch == self.epoch,
                chosen,
                shared.copy_fence.clone(),
            ) {
                (true, Some(frame), Some(fence)) => {
                    shared.next_read += 1;
                    let value = shared.next_read;
                    shared.busy_until[frame.slot] = value;
                    let keep = stereo && cfg.move_between != config::MoveBetween::Off;
                    // (0.5.131) The one kept until now stays one picture longer.
                    let older = shared.held[0]
                        .filter(|s| keep && *s != frame.slot && self.between.wants_older(cfg));
                    if let Some(slot) = older {
                        shared.busy_until[slot] = value;
                    }
                    shared.held = [keep.then_some(frame.slot), older];
                    self.between.older_slot = older;
                    // Alternate-eye stereo: the other eye's own last picture is read too.
                    if stereo && cfg.stereo_alternate && frame.eye != 0 {
                        // (0.5.51) Both eyes are shown with one shape.
                        // (0.5.107: but for each eye's own view, shown as it was drawn.)
                        // (0.5.119: and with one top, `view_top`, which is no such view.)
                        // (Nor where each eye shows its own picture, with its own `lens`: as the view grows
                        // or shrinks in a turn of the head, one made from the depth in between is a jump.)
                        let each_own = cfg.stereo_alternate_pure
                            && (frame.shift[0] != 0.0 || !(cfg.own_other_eye || cfg.puredark));
                        // (`other_of`: of the picture taken, which is often the one before the newest.)
                        let own = shared.other_of(frame.serial).cloned().filter(|o| {
                            o.slot != frame.slot
                                && (o.fov_deg - frame.fov_deg).abs() < cuts::FOV_JUMP_DEG
                                && cuts::beside(
                                    (o.aspect, o.shift),
                                    (frame.aspect, frame.shift),
                                    each_own,
                                )
                                // (0.5.104) At a cut of a scene the other eye's is of the shot
                                // before: that eye's is made from this one instead.
                                && !(shm::scene()
                                    && o.cam
                                        .zip(frame.cam)
                                        .is_some_and(|(a, b)| !crate::cam::same_shot(&a, &b)))
                        });
                        if let Some(o) = own {
                            shared.busy_until[o.slot] = value;
                            other = Some(o);
                        }
                    }
                    Some((frame, fence, value))
                }
                _ => None,
            }
        };
        let markers = self.markers.step(
            cfg.markers_in_world && self.ui_room > 0 && crate::pad::weapon_wheel(),
            self.mapper.map_held(),
            Instant::now(),
        );
        // (0.5.95) The camera it was drawn with, for the markers behind what is written.
        let view = taken.as_ref().filter(|_| markers).and_then(|(f, _, _)| {
            let fov_deg = if f.fov_deg >= GAME_FOV_MIN * 0.5 {
                f.fov_deg
            } else {
                self.game_fov_deg.max(GAME_FOV_MIN)
            };
            let tan = math::fov_tangents(fov_deg, f.aspect, cfg.fov_horizontal, 1.0);
            // (0.5.119) Not for the last pictures without the top, as they open.
            f.cam.filter(|_| f.shift[1] == 0.0).map(|c| (c, tan))
        });
        let look = UiLook {
            markers,
            view,
            alpha: cfg.ui_alpha,
            brightness: cfg.ui_brightness,
            no_bars: shm::scene() && !shm::game_paused(),
            // (0.5.31) Not in the game's menu or map: the place chosen on the map is there. Nor with
            // the weapon wheel open (0.5.49): what is chosen is written in its middle.
            // Nor with the markers, whose ring is there (0.5.95: also while they fade).
            // Nor at a vehicle's lock or wires, whose own picture is there.
            hide_center: if (cfg.ui_hide_reticle || self.marks.aims())
                && !cfg
                    .ui_games
                    .middle_stays(shm::minigame(), self.marks.aims())
                && !markers
                && !shm::game_paused()
                && !crate::pad::weapon_wheel()
                // (0.5.104) Nor in a scene: there is no crosshair, and a title may be there.
                && !shm::scene()
            {
                // While the phone aims: the app's own aimer too, in the same place and larger. What the
                // app writes round it stays.
                if self.marks.aims() {
                    cfg.ui_reticle_size.max(crate::marks::AIM_HOLE)
                } else {
                    cfg.ui_reticle_size
                }
            } else {
                0.0
            },
        };
        let ui_index = ui_handle.map(|_| (indices[handles.len() - 1], look));
        // (The frame taken may be newer than the one looked at above, and without an interface.)
        let ui_drawn = ui_index.is_some() && taken.as_ref().is_some_and(|(f, _, _)| f.ui.is_some());
        // (0.5.12) Pure alternate eyes: which pictures went to which eye, for their poses.
        let mut pure_pair: Option<(usize, u32)> = None;
        let mut lens = taken.as_ref().map(|(f, _, _)| [Lens::of(f); 2]);
        // (0.5.125) `move_between`: one that comes later than they usually do is moved on at once.
        let moved = match &taken {
            Some((frame, fence, _)) => self.start_between(cfg, stereo, frame, fence),
            None => None,
        };
        if let Some((frame, _, _)) = &taken {
            let asked = shm::game_state().is_some_and(|g| g.flags & shm::GAME_FADE != 0);
            self.cover();
            self.renderer
                .set_dim(self.blink.picture(frame.cam, asked, Instant::now()));
            self.renderer.set_sharpen(cfg.sharpen);
        }
        let drawn = match &taken {
            // (A frame that came without its depth in between is drawn the same for both eyes.)
            Some((frame, fence, value)) if stereo => {
                let how = self.stereo_of(cfg, frame);
                if how.alternate && frame.eye != 0 {
                    self.stats.alternate_pictures += 1;
                    if other.is_some() {
                        self.stats.alternate_with_own += 1;
                    }
                }
                if how.pure {
                    if let Some(e) = crate::render::drawn_for(frame.eye) {
                        let o = 1 - e;
                        if crate::render::alt_of(&how, frame, other.as_ref(), o)
                            == crate::render::Alt::OwnOld
                        {
                            pure_pair = other.as_ref().map(|f| (e, f.pose_seq));
                            if let (Some(l), Some(f)) = (lens.as_mut(), other.as_ref()) {
                                l[o] = Lens::of(f);
                            }
                            self.stats.alternate_pure += 1;
                        }
                    }
                }
                let at = moved.as_ref().map(|(_, at)| *at);
                let rings = self.rings_for(cfg, frame, at);
                self.renderer.set_rings(rings);
                let r = self.renderer.draw_stereo(
                    [indices[0], indices[1]],
                    moved.as_ref().map_or(frame, |(m, _)| m),
                    other.as_ref(),
                    &how,
                    ui_index,
                    fence,
                    *value,
                );
                if self.renderer.warped() {
                    // (0.5.19) PureDark made the other eye from this frame: both eyes have its pose.
                    pure_pair = None;
                    self.stats.puredark += 1;
                    // (0.5.107) With the shape of this frame, for that eye.
                    if let Some(e) = crate::render::drawn_for(frame.eye) {
                        let own = Lens::of(frame);
                        let [x, y] = own.shift;
                        let mut l = [own; 2];
                        l[1 - e].shift = [-x, y];
                        lens = Some(l);
                    }
                }
                r
            }
            Some((frame, fence, value)) => self
                .renderer
                .draw(indices[0], frame, ui_index, fence, *value),
            None => Ok(()),
        };
        for handle in &handles {
            check(
                "xrReleaseSwapchainImage",
                (api.release_swapchain_image)(*handle, std::ptr::null()),
            )?;
        }
        drawn?;
        if let Some(chain) = self.ui_chain.as_mut().filter(|_| ui_handle.is_some()) {
            // An image released without an interface in it is not shown.
            chain.released = ui_drawn;
            if self.ui_markers != (ui_drawn && markers) {
                self.ui_markers = !self.ui_markers;
                log!(
                    "headset: the game's markers {}",
                    if self.ui_markers {
                        "are shown over their places"
                    } else {
                        "are closed: the interface is on its panel"
                    }
                );
            }
            if ui_drawn {
                self.ui_drawn_at = Some(Instant::now());
                if let Some(ui) = taken.as_ref().and_then(|(f, _, _)| f.ui.as_ref()) {
                    self.ui_shape = ui.shape;
                }
                self.stats.ui_pictures += 1;
            }
        }
        let Some((frame, _, _)) = taken else {
            // The picture went away in between (a new swap chain): the image was released as it
            // was; nothing new to show.
            return Ok(());
        };
        if stereo {
            if let Some(eyes) = self.eyes.as_mut() {
                eyes[0].released = true;
                eyes[1].released = true;
            }
            self.stats.stereo_pictures += 1;
        } else if let Some(chain) = self.chain.as_mut() {
            chain.released = true;
        }
        self.last_serial = frame.serial;
        self.stats.pictures += 1;
        if frame.head_driven && frame.pose_seq != 0 {
            let old = self.last_head_seq.wrapping_sub(frame.pose_seq) / 2;
            if old < 1000 {
                let a = &mut self.stats.age;
                *a = [a[0] + 1, a[1] + old, a[2].max(old)];
                let age_ms = u64::from(old) as f32 * crate::pace::interval_ns() as f32 / 1e6;
                self.turn_wide.shown(age_ms, Instant::now());
                self.lead
                    .shown(frame.pose_seq, frame.serial, age_ms, Instant::now());
                shm::publish_age((u64::from(old) * crate::pace::interval_ns() / 1000) as u32);
            }
        }
        let pose = self.pose_of(frame.pose_seq);
        let eye_poses = pure_pair.map(|(e, other_seq)| {
            let mut p = [None, None];
            p[e] = pose;
            p[1 - e] = self.pose_of(other_seq);
            p
        });
        if frame.head_driven && pose.is_none() {
            self.stats.no_label += 1;
        }
        if let (Some(p), Some(h), true) = (pose, self.head, around) {
            let (deg, m) = (cuts::angle_deg(p.q, h.q), cuts::distance(p.p, h.p));
            if deg > cuts::POSE_FAR_DEG || m > cuts::POSE_FAR_M {
                cut!(
                    self.cuts,
                    "picture with its pose far from the head ({deg:.0} degrees, {m:.2} m; frame {})",
                    frame.pose_seq
                );
            }
        }
        self.turns = frame.eye != 0;
        self.top_seen(&cfg, &frame);
        self.shown = Some(Shown {
            pose: moved.map(|(_, at)| at).or(pose),
            fov_deg: frame.fov_deg,
            width: frame.width,
            height: frame.height,
            aspect: frame.aspect,
            lens: lens.unwrap_or([Lens::of(&frame); 2]),
            stereo,
            eye_poses,
            pose_seq: frame.pose_seq,
            rings_in: stereo && self.renderer.rings_in(),
            scope: scope.and_then(|_| self.marks.scope(frame.pose_seq, frame.fov_deg)),
        });
        if ui_drawn {
            self.ui_of = self.shown;
        }
        // Around the head or flat: changed only when a few pictures in a row agree.
        let wants_vr = frame.head_driven && pose.is_some();
        if wants_vr == self.vr {
            self.streak = 0;
        } else {
            self.streak += 1;
            if self.streak >= MODE_STREAK {
                self.vr = wants_vr;
                self.streak = 0;
                log!(
                    "headset: the mod {} the game camera with the head",
                    if wants_vr {
                        "now turns"
                    } else {
                        "no longer turns"
                    }
                );
            }
        }
        Ok(())
    }

    unsafe fn frame(&mut self) -> Result<(), String> {
        let api = &self.rt.api;
        let cfg = config::get();
        let mut state = xr::FrameState {
            ty: xr::StructureType::FRAME_STATE,
            next: std::ptr::null_mut(),
            predicted_display_time: xr::Time::from_nanos(0),
            predicted_display_period: xr::Duration::from_nanos(0),
            should_render: xr::FALSE,
        };
        let asked = Instant::now();
        check(
            "xrWaitFrame",
            (api.wait_frame)(self.handle, std::ptr::null(), &mut state),
        )?;
        let waited = asked.elapsed();
        timed(&mut self.stats.loop_wait, waited);
        crate::pace::set_period(state.predicted_display_period.as_nanos());
        check(
            "xrBeginFrame",
            (api.begin_frame)(self.handle, std::ptr::null()),
        )?;
        let time = state.predicted_display_time;
        let render = bool::from(state.should_render);
        self.stats.frames += 1;
        let now = Instant::now();
        if let Some(t) = self.cuts.last_wait.replace(now) {
            let gap = now.duration_since(t);
            let period = state.predicted_display_period.as_nanos();
            if period > 0 && gap.as_nanos() as i64 > period + period / 2 {
                self.stats.loop_long += 1;
            }
            if gap > cuts::WAIT_GAP {
                cut!(
                    self.cuts,
                    "the headset loop stood still for {} ms ({} waiting for the headset, {} on the game's picture)",
                    gap.as_millis(),
                    waited.as_millis(),
                    self.cuts.picture_took.as_millis()
                );
            }
        }
        if let Some((n, d)) = self.cuts.no_render.step(!render, now) {
            cut!(
                self.cuts,
                "the headset asked for no picture for {n} frames ({} ms)",
                d.as_millis()
            );
        }

        // The head, for the game (a little ahead when asked) and for the flat screen.
        let ahead =
            xr::Time::from_nanos(time.as_nanos() + (f64::from(cfg.predict_ms) * 1e6) as i64);
        let (mut head, mut placed) = self.locate_head(ahead)?;
        // (0.5.11) The headset's place lost for a moment: the last one is kept for a while,
        // so neither the picture nor the mod's camera jump to the space's origin.
        if let Some(h) = head.as_mut() {
            let given = placed;
            let (p, held) = self.cuts.place(given.then_some(h.p), now);
            if let Some(p) = p {
                h.p = p;
                placed = true;
            }
            if let Some((n, d)) = self.cuts.no_place.step(!given, now) {
                cut!(
                    self.cuts,
                    "the headset gave no position for {n} frames ({} ms){}",
                    d.as_millis(),
                    if d < cuts::PLACE_HOLD {
                        "; the last one was kept"
                    } else {
                        ""
                    }
                );
            }
            let _ = held;
        }
        let eyes = self.locate_eyes(time);
        if let Some(e) = eyes {
            self.ipd = e.ipd;
        }
        // `head_lead`: the head when the picture drawn from this pose is seen, and in this headset frame itself, with
        // the speed of its turn. Asked for with the setting off too, for the log.
        let far = self
            .lead
            .ahead_ms(cfg.predict_ms, now)
            .filter(|_| head.is_some())
            .and_then(|ms| {
                let at = xr::Time::from_nanos(time.as_nanos() + (f64::from(ms) * 1e6) as i64);
                let (h, _) = self.locate_head(at).ok()?;
                Some((h?.q, ms))
            });
        let here = head.and_then(|_| {
            self.locate_turning(time)
                .or_else(|_| self.locate_head(time).map(|(h, placed)| (h, placed, None)))
                .ok()
        });
        self.lead.frame(crate::headlead::Told {
            at_ns: time.as_nanos(),
            near: head.map(|h| (h.q, cfg.predict_ms)),
            far,
            here: here.and_then(|(h, placed, _)| h.map(|h| (h.q, placed.then_some(h.p)))),
            vel: here.and_then(|(_, _, turns)| turns),
        });
        self.publish(&cfg, head, placed, eyes, ahead);
        // (0.5.18) `aim_eye`: while aiming the parallax goes to the other eye over 120 ms (idea from
        // larp-vr's aiming eye, GPL-3.0, github.com/egaliTechnology/larp-vr, vrstereo.hlsl).
        {
            let target = if cfg.aim_eye != 0 && crate::pad::aiming() {
                cfg.aim_eye.signum() as f32
            } else {
                // (`clean_eye`: the same all the time.)
                cfg.clean_eye.signum() as f32
            };
            let dt = self
                .aim_at
                .map_or(0.0, |t| now.duration_since(t).as_secs_f32())
                .min(0.1);
            self.aim_at = Some(now);
            let step = dt / 0.12;
            self.aim_shift += (target - self.aim_shift).clamp(-step, step);
            self.held
                .step(dt, cfg.stereo_held, crate::pad::gun(), crate::pad::aiming());
        }
        self.hotkeys(&cfg);
        let cfg = config::get();
        let touch = self.read_controllers(&cfg)?;
        self.publish_hands(&cfg, touch, time, ahead);
        self.read_gaze(&cfg, ahead);
        self.line_up(ahead);

        capture::WANT_FRAMES.store(render, Ordering::Relaxed);
        let around = match cfg.mode {
            Mode::Screen => false,
            Mode::Vr => true,
            Mode::Auto => self.vr,
        };
        depth::XR_WANTS.store(render && cfg.stereo && around, Ordering::Relaxed);
        crate::center::AROUND.store(render && around, Ordering::Relaxed);
        crate::view::publish(around);
        self.marks.look();
        let began = Instant::now();
        if render {
            let before = self.stats.pictures;
            self.wait_step(&cfg);
            self.take_picture(&cfg)?;
            if cfg.move_between != config::MoveBetween::Off && self.stats.pictures == before {
                self.draw_between(&cfg)?;
            }
        }
        if let Some(s) = self.shown.filter(|_| around) {
            let interval_ms = crate::pace::interval_ns() as f32 / 1e6;
            let drawn_for = s.pose.map(|p| p.p);
            self.lead
                .seen(s.pose_seq, drawn_for, self.last_head_seq, interval_ms);
        }
        self.cuts.picture_took = began.elapsed();
        timed(&mut self.stats.loop_picture, self.cuts.picture_took);

        // (0.5.42) The rings for the picture shown now.
        let rings: Vec<crate::marks::Mark> = match self.shown {
            Some(s) if self.vr && !shm::game_paused() => self
                .marks
                .of(s.pose_seq)
                .filter(|m| m.kind & 0xff != crate::marks::SCOPE)
                .filter(|m| !(s.rings_in && crate::marks::in_picture(m)))
                .collect(),
            _ => Vec::new(),
        };
        if !rings.is_empty() {
            self.ensure_marks();
        }
        let scope_quads: [xr::CompositionLayerQuad; 2];
        let ring_quads: Vec<xr::CompositionLayerQuad>;
        let dot_ahead: xr::CompositionLayerQuad;
        let mut layers: Vec<*const xr::CompositionLayerBaseHeader> = Vec::new();
        let views;
        let projection;
        let quad;
        let panel;
        let wrist: [xr::CompositionLayerQuad; 2];
        let dash: [xr::CompositionLayerQuad; 3];
        let marked: [xr::CompositionLayerQuad; 5];
        // What the last picture was drawn into: the two eye swapchains, or the one for both.
        let eyes_ready = self
            .eyes
            .as_ref()
            .filter(|e| e[0].released && e[1].released);
        let chain_ready = self.chain.as_ref().filter(|c| c.released);
        let sub_image = |chain: &Chain| xr::SwapchainSubImage {
            swapchain: chain.handle,
            image_rect: xr::Rect2Di {
                offset: xr::Offset2Di { x: 0, y: 0 },
                extent: xr::Extent2Di {
                    width: chain.width as i32,
                    height: chain.height as i32,
                },
            },
            image_array_index: 0,
        };
        // The field of view a picture drawn by the game with `shown` covers.
        let tangents = |shown: &Lens| {
            let fov_deg = if shown.fov_deg >= GAME_FOV_MIN * 0.5 {
                shown.fov_deg
            } else {
                self.game_fov_deg.max(GAME_FOV_MIN)
            };
            math::fov_tangents(fov_deg, shown.aspect, cfg.fov_horizontal, cfg.image_scale)
        };
        let fov_of = |shown: &Lens| {
            let [left, right, up, down] = math::covers(tangents(shown), shown.shift);
            xr::Fovf {
                angle_left: left,
                angle_right: right,
                angle_up: up,
                angle_down: down,
            }
        };
        let mut in_scope = false;
        match (render, self.shown, eyes_ready, chain_ready) {
            (_, Some(shown), Some(eyes), _) if shown.stereo => {
                self.stats.rendered += 1;
                self.stats.vr_frames += 1;
                self.anchor = None;
                // The pose the game drew the picture with; each eye's picture was made for that
                // eye's own place, half the distance between the eyes to its side.
                let pose = shown.pose.or(self.head).unwrap_or(Pose::IDENTITY);
                let view = |eye: usize| {
                    // (0.5.12) Pure alternate eyes: each eye's own picture with its own pose.
                    let pose = shown.eye_poses.and_then(|p| p[eye]).unwrap_or(pose);
                    let side = if eye == 0 { -0.5 } else { 0.5 } * self.ipd;
                    let offset = math::rotate(pose.q, [side, 0.0, 0.0]);
                    let at = Pose {
                        q: pose.q,
                        p: [
                            pose.p[0] + offset[0],
                            pose.p[1] + offset[1],
                            pose.p[2] + offset[2],
                        ],
                    };
                    xr::CompositionLayerProjectionView {
                        ty: xr::StructureType::COMPOSITION_LAYER_PROJECTION_VIEW,
                        next: std::ptr::null(),
                        pose: to_xr(at),
                        fov: fov_of(&shown.lens[eye]),
                        sub_image: sub_image(&eyes[eye]),
                    }
                };
                views = [view(0), view(1)];
                projection = xr::CompositionLayerProjection {
                    ty: xr::StructureType::COMPOSITION_LAYER_PROJECTION,
                    next: std::ptr::null(),
                    layer_flags: xr::CompositionLayerFlags::EMPTY,
                    space: self.local,
                    view_count: 2,
                    views: views.as_ptr(),
                };
                layers.push((&projection as *const xr::CompositionLayerProjection).cast());
            }
            (_, Some(shown), _, Some(chain)) if !shown.stereo => {
                self.stats.rendered += 1;
                let sub_image = sub_image(chain);
                let vr = match cfg.mode {
                    Mode::Screen => false,
                    Mode::Vr => true,
                    Mode::Auto => self.vr,
                };
                if let Some((m, frame)) = shown.scope.filter(|_| vr).zip(self.scope_chain.flatten())
                {
                    // What is seen in the scope, on its place, and the scope's black over it.
                    self.stats.vr_frames += 1;
                    self.anchor = None;
                    let head = shown.pose.or(self.head).unwrap_or(Pose::IDENTITY).p;
                    let pose = to_xr(Pose {
                        q: crate::marks::facing(m.at, head),
                        p: m.at,
                    });
                    let side = (chain.width.min(chain.height) as f32
                        * crate::marks::scope_part(&m, shown.fov_deg))
                        as i32;
                    let quad =
                        |swapchain, offset, side: i32, wide: f32, flags| xr::CompositionLayerQuad {
                            ty: xr::StructureType::COMPOSITION_LAYER_QUAD,
                            next: std::ptr::null(),
                            layer_flags: flags,
                            space: self.local,
                            eye_visibility: xr::EyeVisibility::BOTH,
                            sub_image: xr::SwapchainSubImage {
                                swapchain,
                                image_rect: xr::Rect2Di {
                                    offset,
                                    extent: xr::Extent2Di {
                                        width: side,
                                        height: side,
                                    },
                                },
                                image_array_index: 0,
                            },
                            pose,
                            size: xr::Extent2Df {
                                width: wide,
                                height: wide,
                            },
                        };
                    let mid = xr::Offset2Di {
                        x: (chain.width as i32 - side) / 2,
                        y: (chain.height as i32 - side) / 2,
                    };
                    scope_quads = [
                        quad(
                            chain.handle,
                            mid,
                            side,
                            2.0 * m.radius,
                            xr::CompositionLayerFlags::EMPTY,
                        ),
                        quad(
                            frame,
                            xr::Offset2Di { x: 0, y: 0 },
                            crate::marks::FRAME_SIDE as i32,
                            crate::marks::FRAME_RADII * m.radius,
                            xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA,
                        ),
                    ];
                    in_scope = true;
                    layers.extend(
                        scope_quads
                            .iter()
                            .map(|q| (q as *const xr::CompositionLayerQuad).cast()),
                    );
                } else if vr {
                    self.stats.vr_frames += 1;
                    self.anchor = None;
                    // The pose the game drew this picture with; without one (forced VR mode, or a
                    // label too old), the head now: the picture then moves with the head.
                    let pose = shown.pose.or(self.head).unwrap_or(Pose::IDENTITY);
                    let fov = fov_of(&shown.lens[0]);
                    // One flat picture for both eyes, from the head's own place: it is seen far away.
                    let view = || xr::CompositionLayerProjectionView {
                        ty: xr::StructureType::COMPOSITION_LAYER_PROJECTION_VIEW,
                        next: std::ptr::null(),
                        pose: to_xr(pose),
                        fov,
                        sub_image,
                    };
                    views = [view(), view()];
                    projection = xr::CompositionLayerProjection {
                        ty: xr::StructureType::COMPOSITION_LAYER_PROJECTION,
                        next: std::ptr::null(),
                        layer_flags: xr::CompositionLayerFlags::EMPTY,
                        space: self.local,
                        view_count: 2,
                        views: views.as_ptr(),
                    };
                    layers.push((&projection as *const xr::CompositionLayerProjection).cast());
                } else {
                    let anchor = *self.anchor.get_or_insert_with(|| {
                        math::anchor_of(self.head.unwrap_or(Pose::IDENTITY))
                    });
                    let pose = math::screen_pose(anchor, cfg.screen_distance);
                    let aspect = if shown.width > 0 {
                        shown.height as f32 / shown.width as f32
                    } else {
                        9.0 / 16.0
                    };
                    quad = xr::CompositionLayerQuad {
                        ty: xr::StructureType::COMPOSITION_LAYER_QUAD,
                        next: std::ptr::null(),
                        layer_flags: xr::CompositionLayerFlags::EMPTY,
                        space: self.local,
                        eye_visibility: xr::EyeVisibility::BOTH,
                        sub_image,
                        pose: to_xr(pose),
                        // (0.5.51) The last pictures of the headset's own view, while the game
                        // goes to the flat screen: as narrow as they were drawn.
                        size: xr::Extent2Df {
                            width: cfg.screen_width * aspect * shown.aspect,
                            height: cfg.screen_width * aspect,
                        },
                    };
                    layers.push((&quad as *const xr::CompositionLayerQuad).cast());
                }
            }
            _ => {}
        }
        // The game's interface on its panel, over the picture around the head.
        let around_shown = in_scope
            || layers
                .first()
                .is_some_and(|l| (**l).ty == xr::StructureType::COMPOSITION_LAYER_PROJECTION);
        // (0.5.42) The rings, over the picture and under the interface, unless they are in it.
        let (from, depth) = {
            // What the phone points at and the gun's dot, as deep as the eyes' pictures show it.
            let from = self.shown.and_then(|s| s.pose).or(self.head);
            let from = from.unwrap_or(Pose::IDENTITY);
            let apart = self.shown.is_some_and(|s| s.stereo);
            // (How near things are held back in that picture, as in `stereo_of`. Two pictures of the game's own are not.)
            let held = self
                .shown
                .filter(|s| s.stereo && s.eye_poses.is_none() && s.aspect > 0.0)
                .map(|s| {
                    let fov_deg = if s.fov_deg >= GAME_FOV_MIN * 0.5 {
                        s.fov_deg
                    } else {
                        self.game_fov_deg.max(GAME_FOV_MIN)
                    };
                    let (_, most, knee) = cfg.depth_in_use();
                    crate::marks::Held {
                        most: most * s.width as f32 / (s.height.max(1) as f32 * s.aspect),
                        knee,
                        th: math::fov_tangents(fov_deg, s.aspect, cfg.fov_horizontal, 1.0).0,
                    }
                });
            let depth = crate::marks::Depth {
                ipd: self.ipd,
                strength: if apart { cfg.depth_in_use().0 } else { 0.0 },
                side: if apart { self.aim_shift } else { 0.0 },
                held,
            };
            let ring = self
                .shown
                .filter(|_| self.vr && !shm::game_paused())
                .and_then(|s| {
                    let m = self.marks.of(s.pose_seq).find(crate::marks::is_ring)?;
                    let age = self.marks.age(s.pose_seq);
                    Some(crate::marks::Told::of(
                        &m,
                        (from.q, from.p),
                        depth,
                        s.rings_in,
                        age,
                    ))
                });
            if let Some(last) = self.ring_ends.step(ring) {
                let last: Vec<String> = last.iter().flatten().map(|t| t.to_string()).collect();
                log!(
                    "headset: a ring is over; {} marks are left as a layer; its last pictures (right, up, ahead of the head): {}",
                    rings.len(),
                    last.join(" | ")
                );
            }
            (from, depth)
        };
        if let Some(chain) = self.marks_chain.filter(|_| around_shown) {
            let breath = self.breath();
            let aim = crate::marks::aim_quads(&rings, (from.q, from.p), depth);
            let quads = crate::marks::ring_quads(&rings, (from.q, from.p), depth, breath);
            ring_quads = quads
                .into_iter()
                .chain(aim)
                .map(|m| xr::CompositionLayerQuad {
                    ty: xr::StructureType::COMPOSITION_LAYER_QUAD,
                    next: std::ptr::null(),
                    layer_flags: xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA,
                    space: self.local,
                    eye_visibility: xr::EyeVisibility::BOTH,
                    sub_image: xr::SwapchainSubImage {
                        swapchain: chain,
                        image_rect: xr::Rect2Di {
                            offset: xr::Offset2Di {
                                x: m.tile[0],
                                y: m.tile[1],
                            },
                            extent: xr::Extent2Di {
                                width: m.tile[2],
                                height: m.tile[3],
                            },
                        },
                        image_array_index: 0,
                    },
                    pose: to_xr(Pose { q: m.q, p: m.p }),
                    size: xr::Extent2Df {
                        width: m.size[0],
                        height: m.size[1],
                    },
                })
                .collect();
            layers.extend(
                ring_quads
                    .iter()
                    .map(|q| (q as *const xr::CompositionLayerQuad).cast()),
            );
        }
        let ui_fresh = self.ui_drawn_at.is_some_and(|t| t.elapsed() < UI_FRESH);
        match self
            .ui_chain
            .as_ref()
            .filter(|c| c.released && around_shown && ui_fresh && cfg.ui_panel)
        {
            Some(chain) => {
                let now = Instant::now();
                let dt = self
                    .ui_placed_at
                    .map_or(0.0, |t| now.duration_since(t).as_secs_f32());
                self.ui_placed_at = Some(now);
                let head = self.head.unwrap_or(Pose::IDENTITY);
                let look = math::look_of(head.q);
                let dir = if cfg.ui_follow_deg <= 0.0 && cfg.ui_calm > 0.0 {
                    self.ui_follow.calmed(look, cfg.ui_calm, dt)
                } else {
                    self.ui_follow
                        .step(look, cfg.ui_follow_deg.to_radians(), dt)
                };
                let pose = math::panel_pose(head.p, dir, cfg.ui_distance, cfg.ui_height);
                let aspect = self.ui_shape;
                panel = xr::CompositionLayerQuad {
                    ty: xr::StructureType::COMPOSITION_LAYER_QUAD,
                    next: std::ptr::null(),
                    // Premultiplied alpha (no UNPREMULTIPLIED flag): the interface over the picture.
                    layer_flags: xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA,
                    space: self.local,
                    eye_visibility: xr::EyeVisibility::BOTH,
                    sub_image: sub_image(chain),
                    pose: to_xr(pose),
                    size: xr::Extent2Df {
                        width: cfg.ui_width,
                        height: cfg.ui_width * aspect,
                    },
                };
                // (0.5.86) The markers over their places, for the view they were drawn with; the
                // panel keeps the rows above and below them.
                let over = self
                    .ui_of
                    .filter(|_| self.ui_markers && !in_scope)
                    .and_then(|s| {
                        let (tan, up) = (tangents(&s.lens[0]), s.lens[0].shift[1]);
                        // (0.5.119) The last pictures without the top, as the markers open: the
                        // middle of what they show is lower than the head's.
                        s.pose.map(|p| (math::raised(p, up * tan.1), tan))
                    });
                if let Some((drawn, tan)) = over {
                    let quad =
                        |(at, size): (Pose, [f32; 2]), px: [i32; 4]| xr::CompositionLayerQuad {
                            sub_image: xr::SwapchainSubImage {
                                swapchain: chain.handle,
                                image_rect: xr::Rect2Di {
                                    offset: xr::Offset2Di { x: px[0], y: px[1] },
                                    extent: xr::Extent2Di {
                                        width: px[2],
                                        height: px[3],
                                    },
                                },
                                image_array_index: 0,
                            },
                            pose: to_xr(at),
                            size: xr::Extent2Df {
                                width: size[0],
                                height: size[1],
                            },
                            ..panel
                        };
                    let there = |part: [f32; 4]| {
                        math::piece(pose, [cfg.ui_width, cfg.ui_width * aspect], part)
                    };
                    let kept = |part: [f32; 4]| {
                        let (at, size) = math::part_of(chain.width, chain.height, part);
                        quad(there(part), [at[0], at[1], size[0], size[1]])
                    };
                    let [top, bottom] = math::markers_rows(aspect);
                    let [all, card] = math::markers_places(
                        drawn,
                        tan,
                        aspect,
                        cfg.ui_width / cfg.ui_distance.max(0.1),
                    );
                    let [all_px, card_px, radar_px] =
                        math::markers_at(chain.width, chain.height, aspect);
                    marked = [
                        quad(all, all_px),
                        kept([0.0, 0.0, 1.0, top]),
                        kept([0.0, bottom, 1.0, 1.0]),
                        quad(there(math::radar_top(aspect)), radar_px),
                        quad(card, card_px),
                    ];
                    layers.extend(
                        marked
                            .iter()
                            .map(|q| (q as *const xr::CompositionLayerQuad).cast()),
                    );
                } else {
                    // (`ui_dash`) In a vehicle the radar is on the dash: a part of the same
                    // picture, fixed in the cabin, and the panel is what is above it and beside it.
                    // (`ui_games`) Not at its wires: what the game draws for them may reach into that
                    // corner.
                    let whole = cfg.ui_games.corner_stays(shm::minigame());
                    if whole != self.games_shown {
                        self.games_shown = whole;
                        crate::log!(
                            "hud: the interface is {} (ui_games)",
                            if whole {
                                "whole: a vehicle's lock, key or wires"
                            } else {
                                "cut for the crosshair and the radar again"
                            }
                        );
                    }
                    let on_dash = (cfg.ui_dash && !whole && pad::in_vehicle())
                        .then(crate::seat::read)
                        .flatten()
                        .and_then(|s| {
                            math::dash_pose(
                                s.at,
                                s.front,
                                [cfg.ui_dash_right, cfg.ui_dash_up, cfg.ui_dash_ahead],
                            )
                        });
                    if on_dash.is_some() != self.dash_shown {
                        self.dash_shown = on_dash.is_some();
                        crate::log!(
                            "hud: the radar is {} (ui_dash)",
                            if self.dash_shown {
                                "on the vehicle's dash"
                            } else {
                                "on the panel again"
                            }
                        );
                    }
                    if let Some(at) = on_dash {
                        let radar = math::part_in(WRIST_RADAR, aspect);
                        let cut = |part: [f32; 4], pose: Pose, size: [f32; 2]| {
                            let (from, px) = math::part_of(chain.width, chain.height, part);
                            xr::CompositionLayerQuad {
                                sub_image: xr::SwapchainSubImage {
                                    swapchain: chain.handle,
                                    image_rect: xr::Rect2Di {
                                        offset: xr::Offset2Di {
                                            x: from[0],
                                            y: from[1],
                                        },
                                        extent: xr::Extent2Di {
                                            width: px[0],
                                            height: px[1],
                                        },
                                    },
                                    image_array_index: 0,
                                },
                                pose: to_xr(pose),
                                size: xr::Extent2Df {
                                    width: size[0],
                                    height: size[1],
                                },
                                ..panel
                            }
                        };
                        let kept = |part: [f32; 4]| {
                            let (p, size) =
                                math::piece(pose, [cfg.ui_width, cfg.ui_width * aspect], part);
                            cut(part, p, size)
                        };
                        // Its pixels are as wide as they are high only in a picture of its shape.
                        let (_, px) = math::part_of(chain.width, chain.height, radar);
                        let tall = aspect * chain.width as f32 / chain.height.max(1) as f32;
                        let wide = cfg.ui_dash_width;
                        dash = [
                            kept([0.0, 0.0, 1.0, radar[1]]),
                            kept([radar[2], radar[1], 1.0, 1.0]),
                            cut(radar, at, [wide, wide * tall * px[1] as f32 / px[0] as f32]),
                        ];
                        layers.extend(
                            dash.iter()
                                .map(|q| (q as *const xr::CompositionLayerQuad).cast()),
                        );
                    } else {
                        layers.push((&panel as *const xr::CompositionLayerQuad).cast());
                    }
                }
                // The radar and the ammunition on the wrist (`ui_wrist`): parts of the same picture.
                let face = self
                    .wrist_hand
                    .filter(|_| cfg.ui_wrist)
                    .and_then(|h| math::wrist_pose(h, head, self.wrist_shown));
                self.wrist_shown = face.is_some();
                if let Some(face) = face {
                    let part = |part: [f32; 4], wide: f32, up: f32| {
                        let (at, size) =
                            math::part_of(chain.width, chain.height, math::part_in(part, aspect));
                        // Its pixels are as wide as they are high only in a picture of its shape.
                        let tall = aspect * chain.width as f32 / chain.height.max(1) as f32;
                        let o = math::rotate(face.q, [0.0, up, 0.0]);
                        xr::CompositionLayerQuad {
                            sub_image: xr::SwapchainSubImage {
                                swapchain: chain.handle,
                                image_rect: xr::Rect2Di {
                                    offset: xr::Offset2Di { x: at[0], y: at[1] },
                                    extent: xr::Extent2Di {
                                        width: size[0],
                                        height: size[1],
                                    },
                                },
                                image_array_index: 0,
                            },
                            pose: to_xr(Pose {
                                q: face.q,
                                p: [face.p[0] + o[0], face.p[1] + o[1], face.p[2] + o[2]],
                            }),
                            size: xr::Extent2Df {
                                width: wide,
                                height: wide * tall * size[1] as f32 / size[0] as f32,
                            },
                            ..panel
                        }
                    };
                    wrist = [part(WRIST_RADAR, 0.13, 0.0), part(WRIST_AMMO, 0.08, 0.058)];
                    layers.extend(
                        wrist
                            .iter()
                            .map(|q| (q as *const xr::CompositionLayerQuad).cast()),
                    );
                }
                self.stats.ui_frames += 1;
                // larp leaves the interface out of the picture while this is said.
                larpui::mark_shown();
            }
            None => {
                // (A tenth of a second: one flat frame between two others changes nothing.)
                if !around_shown
                    && self
                        .ui_placed_at
                        .is_some_and(|t| t.elapsed() > Duration::from_millis(100))
                {
                    larpui::mark_hidden();
                }
                // Next time it shows, it starts in front.
                if self
                    .ui_placed_at
                    .is_some_and(|t| t.elapsed() > Duration::from_secs(1))
                {
                    self.ui_follow = math::LazyFollow::default();
                    self.ui_placed_at = None;
                }
            }
        }
        if let Some((n, d)) = self
            .cuts
            .empty
            .step(self.shown.is_some() && layers.is_empty(), now)
        {
            cut!(
                self.cuts,
                "{n} headset frames without a picture from the game ({} ms)",
                d.as_millis()
            );
        }
        // The dot to look at, over everything else, where the head's forward is (`line_up`).
        if let Some(chain) = self.marks_chain.filter(|_| self.gaze.lining.is_some()) {
            use crate::lineup::{DOT_AWAY, DOT_WIDE};
            let tile = crate::marks::tile(crate::marks::DOT | 100 << 8);
            dot_ahead = xr::CompositionLayerQuad {
                ty: xr::StructureType::COMPOSITION_LAYER_QUAD,
                next: std::ptr::null(),
                layer_flags: xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA,
                space: self.view,
                eye_visibility: xr::EyeVisibility::BOTH,
                sub_image: xr::SwapchainSubImage {
                    swapchain: chain,
                    image_rect: xr::Rect2Di {
                        offset: xr::Offset2Di {
                            x: tile[0],
                            y: tile[1],
                        },
                        extent: xr::Extent2Di {
                            width: tile[2],
                            height: tile[3],
                        },
                    },
                    image_array_index: 0,
                },
                pose: to_xr(Pose {
                    p: [0.0, 0.0, -DOT_AWAY],
                    ..Pose::IDENTITY
                }),
                size: xr::Extent2Df {
                    width: DOT_AWAY * DOT_WIDE,
                    height: DOT_AWAY * DOT_WIDE,
                },
            };
            layers.push((&dot_ahead as *const xr::CompositionLayerQuad).cast());
        }
        let end = xr::FrameEndInfo {
            ty: xr::StructureType::FRAME_END_INFO,
            next: std::ptr::null(),
            display_time: time,
            environment_blend_mode: xr::EnvironmentBlendMode::OPAQUE,
            layer_count: layers.len() as u32,
            layers: if layers.is_empty() {
                std::ptr::null()
            } else {
                layers.as_ptr()
            },
        };
        let ending = Instant::now();
        check("xrEndFrame", (api.end_frame)(self.handle, &end))?;
        timed(&mut self.stats.loop_end, ending.elapsed());
        self.report(&cfg);
        Ok(())
    }

    fn report(&mut self, cfg: &Config) {
        let now = Instant::now();
        let span = now.duration_since(self.stats_at);
        if span < STATS_EVERY {
            return;
        }
        let secs = span.as_secs_f32();
        let presents = capture::PRESENTS.load(Ordering::Relaxed);
        let copies = capture::COPIES.load(Ordering::Relaxed);
        let skipped = capture::SKIPPED.load(Ordering::Relaxed);
        let evaluates = depth::EVALUATES.load(Ordering::Relaxed);
        let depth_copies = depth::COPIES.load(Ordering::Relaxed);
        let depth_submitted = depth::SUBMITTED_COUNT.load(Ordering::Relaxed);
        let s = &self.stats;
        if cfg.stats {
            let game = shm::game_state();
            log!(
                "stats: headset {:.0} frames/s ({:.0} shown, {:.0} around the head); game {:.1} presents/s, {:.1} copied, {} skipped, {:.1} drawn here, {} waited for the card, {} without their head pose; mod {}; delay_frames={} image_scale={:.2} game fov asked {:.0}, set {:.0}; controllers {}; hands placed {:.0}/{:.0} per s; stereo {} (strength {:.1}): {:.1} pictures/s for each eye, {} flat for want of depth; depth: {:.1} upscalings/s, {:.1} copied, {:.1} submitted",
                s.frames as f32 / secs,
                s.rendered as f32 / secs,
                s.vr_frames as f32 / secs,
                (presents - s.presents) as f32 / secs,
                (copies - s.copies) as f32 / secs,
                skipped - s.skipped,
                s.pictures as f32 / secs,
                s.not_ready,
                s.no_label,
                match game {
                    Some(g) if g.calls != 0 => format!("calls={} flags={} pose={}", g.calls, g.flags, g.applied_seq),
                    _ => "silent (the vivr mod must be running with VR on)".into(),
                },
                cfg.delay_frames,
                cfg.image_scale,
                self.game_fov_deg,
                self.shown.map_or(0.0, |s| s.fov_deg),
                if !self.controllers {
                    "off"
                } else if self.controllers_seen {
                    "in use as pad 1"
                } else {
                    "not seen yet"
                },
                s.hands[0] as f32 / secs,
                s.hands[1] as f32 / secs,
                if cfg.stereo { "on" } else { "off" },
                cfg.stereo_strength,
                s.stereo_pictures as f32 / secs,
                s.flat_for_no_depth,
                (evaluates - s.evaluates) as f32 / secs,
                (depth_copies - s.depth_copies) as f32 / secs,
                (depth_submitted - s.depth_submitted) as f32 / secs
            );
            {
                let tagged = capture::FRAME_TAGGED.load(Ordering::Relaxed);
                let n = tagged - s.frame_tagged;
                let all = (copies - s.copies).max(1);
                let f = shm::game_frame();
                log!(
                    "stats: pose tags: {:.1}/s by the frame the game built (mod's viewport hook), the rest of {:.1} copied/s by delay_frames; last frame {} pose {} fov {:.1}{}",
                    n as f32 / secs,
                    all as f32 / secs,
                    f.map_or(0, |f| f.count),
                    f.map_or(0, |f| f.seq),
                    f.map_or(0.0, |f| f.fov_deg),
                    // The mod turns the camera with the head but stamps no frame: each picture's
                    // pose is a guess, and the picture shakes as the head turns.
                    if n == 0
                        && shm::game_state()
                            .is_some_and(|g| g.flags & shm::GAME_HEAD_DRIVEN != 0)
                    {
                        " | NO FRAME CARRIES ITS HEAD POSE: the mod's viewport hook is not in (see `vr lead: viewport hook` in vivr.log): the picture may shake as the head turns"
                    } else {
                        ""
                    }
                );
                // (0.5.116) Under the headset's refresh, this says where the frames were lost.
                let ms = |t: [u64; 2]| {
                    (
                        t[0] as f32 / 1000.0 / s.frames.max(1) as f32,
                        t[1] as f32 / 1000.0,
                    )
                };
                let (wait, picture, end) = (ms(s.loop_wait), ms(s.loop_picture), ms(s.loop_end));
                log!(
                    "stats: headset loop: {:.1} ms waiting for the headset (most {:.1}), {:.1} ms on the game's picture (most {:.1}), {:.1} ms ending the frame (most {:.1}); {} of {} frames came late",
                    wait.0,
                    wait.1,
                    picture.0,
                    picture.1,
                    end.0,
                    end.1,
                    s.loop_long,
                    s.frames
                );
                if cfg.ready_pictures {
                    log!(
                        "stats: ready_pictures: {} headset frames kept the last picture while the card finished the new one; {} pictures shown were the one before the newest; {} taken unfinished",
                        s.ready_waits,
                        s.ready_older,
                        s.ready_forced
                    );
                }
                log!(
                    "stats: head pose to headset: {:.1} headset frames on average, {} at most ({} pictures)",
                    s.age[1] as f32 / s.age[0].max(1) as f32,
                    s.age[2],
                    s.age[0]
                );
                if let Some(head) = self.lead.note(cfg.head_lead) {
                    log!("stats: head_lead {:?}: {head}", cfg.head_lead);
                }
                if let Some(asked) = self.lead.note_asked() {
                    log!("stats: head_lead: {asked}");
                }
                if let Some(hands) = self.steady.note() {
                    log!("stats: hand_steady {}: {hands}", cfg.hand_steady);
                }
                if cfg.stereo_alternate || s.alternate_pictures > 0 {
                    log!(
                        "stats: alternate eyes {}: {:.1} pictures/s drawn for one eye, {:.1}/s with the other eye's own last picture for its gaps, {:.1}/s pure (each eye its own picture); last frame's eye {}",
                        if cfg.stereo_alternate { "on" } else { "off" },
                        s.alternate_pictures as f32 / secs,
                        s.alternate_with_own as f32 / secs,
                        s.alternate_pure as f32 / secs,
                        f.map_or(0, |f| f.eye)
                    );
                }
            }
            if cfg.dlss_per_eye {
                use crate::eyedlss::{JOINED, NO_CAMERA, RESTARTED, SHARED, TWIN};
                let take = |n: &AtomicU64| n.swap(0, Ordering::Relaxed);
                log!(
                    "stats: dlss_per_eye: {:.1} pictures/s to the right eye's DLSS, {:.1}/s with the motion joined, {} begun anew, {} without a camera, {:.1}/s offsets shared",
                    take(&TWIN) as f32 / secs,
                    take(&JOINED) as f32 / secs,
                    take(&RESTARTED),
                    take(&NO_CAMERA),
                    take(&SHARED) as f32 / secs
                );
            }
            if cfg.dlss_center > 0.0 {
                let b = crate::center::BOX.load(Ordering::Relaxed);
                let [l, t, r, d] = [48, 32, 16, 0].map(|k| b >> k & 0xFFFF);
                let made = crate::center::MADE.swap(0, Ordering::Relaxed) as f32 / secs;
                let anew = crate::center::ANEW.swap(0, Ordering::Relaxed);
                let blind = crate::center::NO_CAMERA.swap(0, Ordering::Relaxed);
                if b == 0 {
                    // (It follows the eyes: where it is is not for the log.)
                    log!(
                        "stats: dlss_center: {made:.1} pictures/s with the box, {anew} begun anew, {blind} without a camera"
                    );
                } else {
                    log!(
                        "stats: dlss_center: {made:.1} pictures/s with the box, {anew} begun anew, {blind} without a camera; last box {l},{t} to {r},{d} of the game's picture"
                    );
                }
                use crate::gaze::{ASKED, JUMPS, OLD_US, STEPS, TIMED, VALID};
                let [asked, valid, old, timed, steps, jumps] =
                    [&ASKED, &VALID, &OLD_US, &TIMED, &STEPS, &JUMPS]
                        .map(|n| n.swap(0, Ordering::Relaxed) as f32);
                let (steps, jumps) = (steps / secs, jumps / secs);
                let take = |n: &AtomicU64| n.swap(0, Ordering::Relaxed);
                let looked = take(&crate::gaze::LOOKED);
                let [six, fifteen] = [0, 1]
                    .map(|i| 100.0 * take(&crate::gaze::ASIDE[i]) as f32 / looked.max(1) as f32);
                let [six_usual, fifteen_usual] = [0, 1]
                    .map(|i| 100.0 * take(&crate::gaze::ABOUT[i]) as f32 / looked.max(1) as f32);
                // (In the order of `gaze::Why`.)
                let [camera, away, pose, old_gaze, off, busy] =
                    [0, 1, 2, 3, 4, 5].map(|i| take(&crate::gaze::NOT[i]));
                if cfg.dlss_center_follow == config::CenterFollow::Ahead {
                    log!("stats: dlss_center_follow ahead: the box took {steps:.1} steps/s and {jumps:.2} jumps/s, {anew} begun anew");
                }
                if cfg.dlss_center_follow == config::CenterFollow::Eyes {
                    log!(
                        "stats: dlss_center_follow eyes: gaze valid {:.0} % of the time, {:.0} ms old when its frame is shown ({timed} timed); the box took {steps:.1} steps/s and {jumps:.2} jumps/s, {anew} begun anew",
                        100.0 * valid / asked.max(1.0),
                        old / timed.max(1.0) / 1000.0
                    );
                    log!(
                        "stats: dlss_center_lost {:?}: {} pictures made whole for want of a gaze, {} changes to that or back",
                        cfg.dlss_center_lost,
                        take(&crate::gaze::WHOLE),
                        take(&crate::gaze::CHANGES)
                    );
                    log!(
                        "stats: dlss_center_follow eyes: {looked} pictures with a gaze on them, {six:.0} % of those with it over 6 degrees from straight ahead of the head and {fifteen:.0} % over 15, {six_usual:.0} % over 6 from its own average and {fifteen_usual:.0} % over 15; without: {camera} no camera, {away} game's menu or a cutscene, {pose} no head pose, {old_gaze} gaze too old, {off} off the picture, {busy} busy"
                    );
                }
            }
            if cfg.dlss_timing {
                let n = crate::center::TIMED.swap(0, Ordering::Relaxed);
                let ns = crate::center::TIME_NS.swap(0, Ordering::Relaxed);
                log!(
                    "stats: dlss_timing: {:.2} ms on the card for each upscaling ({n} measured, dlss_center={})",
                    ns as f64 / n.max(1) as f64 / 1e6,
                    cfg.dlss_center
                );
            }
            if cfg.times_card() {
                let between = self.between.report(cfg.move_between, secs);
                // (0.5.117) What this DLL takes from the card, which the game fills.
                let (n, draw, draw_least) = crate::cardtime::DRAWS.take();
                let (copies, copy, copy_least) = crate::cardtime::COPIES.take();
                let (depths, depth, depth_least) = crate::cardtime::DEPTHS.take();
                let drawn: f64 = draw.iter().sum();
                let all = n as f64 * drawn + copies as f64 * copy[0] + depths as f64 * depth[0];
                log!(
                    "stats: host_timing: for each game picture the card took {:.2} ms on the headset's draws ({:.2} stereo_smooth, {:.2} the rest before the eyes, {:.2} the two eyes, {:.2} the interface; least {:.2}; {n} measured), {:.2} ms copying it (least {:.2}; {copies}) and {:.2} ms copying its depth (least {:.2}; {depths}): {:.1} ms of the card in each second, {:.3} ms for each headset frame; a headset frame without a new picture {between}",
                    drawn,
                    draw[0],
                    draw[1],
                    draw[2],
                    draw[3],
                    draw_least,
                    copy[0],
                    copy_least,
                    depth[0],
                    depth_least,
                    all / f64::from(secs),
                    all / f64::from(s.frames.max(1))
                );
            }
            if cfg.stereo_steady > 0.0 || cfg.stereo_whole > 0 {
                let joined = crate::render::STEADIED.swap(0, Ordering::Relaxed);
                let anew = crate::render::STARTED_ANEW.swap(0, Ordering::Relaxed);
                log!(
                    "stats: stereo_steady {}, stereo_whole {}: the moves of {joined} pictures joined to those before, {anew} begun anew",
                    cfg.stereo_steady,
                    cfg.stereo_whole
                );
            }
            if self.square != 0.0 {
                let [all, wide] = std::mem::take(&mut self.turn_wide.frames);
                log!(
                    "stats: view shape: {:.3}, wider in a turn of the head {} times so far, {:.0} % of the time, for {:.0} ms of the turn; last picture {:.3}",
                    self.square,
                    self.turn_wide.times,
                    100.0 * wide as f32 / all.max(1) as f32,
                    self.turn_wide.ahead_ms(cfg.square_turn_ms),
                    self.shown.as_ref().map_or(0.0, |s| s.aspect)
                );
            }
            if cfg.view_top < 1.0 {
                log!(
                    "stats: view_top {}: {}; last picture: shift {:.3}, {:.1} degrees high",
                    cfg.view_top,
                    match (self.top_asked, self.top_refused == Some(cfg.view_top)) {
                        (_, true) => "not in use (the mod does not do it)",
                        (Some(_), _) => "in use",
                        _ => "not in use now",
                    },
                    self.shown.as_ref().map_or(0.0, |s| s.lens[0].shift[1]),
                    self.shown.as_ref().map_or(0.0, |s| s.fov_deg)
                );
            }
            if cfg.puredark || cfg.own_other_eye {
                log!(
                    "stats: {}: {:.1} pictures/s with the other eye made from the same frame; so far: {} made, {} reused, {} not made",
                    self.renderer.maker(),
                    s.puredark as f32 / secs,
                    crate::afw::MADE.load(Ordering::Relaxed),
                    crate::afw::REUSED.load(Ordering::Relaxed),
                    crate::afw::REFUSED.load(Ordering::Relaxed)
                );
            }
            if let Some((composites, left_out)) = larpui::counters() {
                log!(
                    "stats: interface panel {}: {:.1} drawn/s, shown in {:.0} headset frames/s, {:.1} copied/s; larp: {} composites, {} left out of the picture",
                    if cfg.ui_panel { "on" } else { "off" },
                    s.ui_pictures as f32 / secs,
                    s.ui_frames as f32 / secs,
                    (capture::UI_COPIES.load(Ordering::Relaxed) - s.ui_copies) as f32 / secs,
                    composites,
                    left_out
                );
            }
            let ahead: Vec<u64> = capture::LABEL_AHEAD
                .iter()
                .map(|n| n.swap(0, Ordering::Relaxed))
                .collect();
            log!(
                "stats: labels {}: pictures presented with the game 0/1/2/3+ frames ahead: {}/{}/{}/{}",
                if cfg.label_by_draw { "by the draw" } else { "by the present" },
                ahead[0], ahead[1], ahead[2], ahead[3]
            );
            let ahead: Vec<u64> = crate::depth::VIEW_AHEAD
                .iter()
                .chain([&crate::depth::VIEW_UNKNOWN])
                .map(|n| n.swap(0, Ordering::Relaxed))
                .collect();
            log!(
                "stats: upscalings known by their view with the game 0/1/2/3+ frames ahead: {}/{}/{}/{}; not known {}{}",
                ahead[0], ahead[1], ahead[2], ahead[3], ahead[4],
                crate::depth::view_line(ahead[4], crate::depth::VIEW_OFF.load(Ordering::Relaxed))
            );
            log!(
                "stats: hitches: {} noted; pictures of another camera covered {}; pictures without depth skipped {}",
                self.cuts.total,
                self.cuts.foreign_hidden,
                self.cuts.no_depth_skipped
            );
        }
        self.stats = Stats {
            presents,
            copies,
            skipped,
            evaluates,
            depth_copies,
            depth_submitted,
            ui_copies: capture::UI_COPIES.load(Ordering::Relaxed),
            frame_tagged: capture::FRAME_TAGGED.load(Ordering::Relaxed),
            ..Stats::default()
        };
        self.stats_at = now;
    }

    /// Runs until the session has to end.
    unsafe fn serve(&mut self) -> End {
        loop {
            if let Some(end) = self.poll_events() {
                return end;
            }
            if let Some(end) = self.housekeeping() {
                return end;
            }
            if !self.running {
                self.idle();
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            if let Err(e) = self.frame() {
                log!("headset: {e}: the session is made again");
                return End::Leave(Duration::from_secs(5));
            }
        }
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.idle();
        if self.controllers_seen {
            pad::set(None, false);
            log!("headset: the Quest controllers no longer act as the pad");
        }
        // SAFETY: handles of this session, destroyed once, children first.
        unsafe {
            self.drop_chain();
            self.drop_eyes();
            self.drop_ui();
            let api = &self.rt.api;
            for space in self
                .hand_spaces
                .take()
                .into_iter()
                .flatten()
                .chain(self.gaze.space.take())
                .chain([self.view, self.local])
            {
                if space.into_raw() != 0 {
                    (api.destroy_space)(space);
                }
            }
            (api.destroy_session)(self.handle);
        }
        self.renderer.wait_idle(1000);
        release_shared_reads();
        let _ = &self.device; // kept alive until here: the runtime and the renderer used it
        log!("headset: session ended");
    }
}

// --- The thread ----------------------------------------------------------------------------------------

/// Logs a message when it differs from the last one (the same failure repeats every few seconds).
struct Once(String);

impl Once {
    fn say(&mut self, message: String) {
        if self.0 != message {
            log!("headset: {message}");
            self.0 = message;
        }
    }
}

fn pause(d: Duration) {
    // In short steps: the thread ends soon after the DLL switches itself off.
    let until = Instant::now() + d;
    while Instant::now() < until && !DISABLED.load(Ordering::Relaxed) {
        std::thread::sleep(
            Duration::from_millis(100).min(until.saturating_duration_since(Instant::now())),
        );
    }
}

fn run() {
    let mut once = Once(String::new());
    let mut wait = Duration::ZERO;
    let mut failures = 0u32;
    loop {
        pause(wait);
        wait = Duration::from_secs(1);
        if DISABLED.load(Ordering::Relaxed) {
            return;
        }
        config::load(false);
        if !config::get().enabled {
            once.say("switched off in the settings (enabled = false)".into());
            continue;
        }
        if shared_device().is_none() {
            continue; // the game has no swap chain yet
        }
        let Some(manifest_path) = active_manifest() else {
            once.say("no OpenXR runtime is active on this PC (no ActiveRuntime in the registry): nothing to show the game in".into());
            wait = Duration::from_secs(5);
            continue;
        };
        // SAFETY: the runtime's entry points are called as the OpenXR loader calls them.
        let rt = match unsafe { Runtime::open(&manifest_path) } {
            Ok(rt) => rt,
            Err(e) => {
                once.say(e);
                failures += 1;
                wait = Duration::from_secs(u64::from(5 * failures.min(12)));
                continue;
            }
        };
        once.say(format!(
            "OpenXR runtime: {} ({})",
            rt.name,
            rt.manifest.display()
        ));

        let mut manifest_checked = Instant::now();
        loop {
            if DISABLED.load(Ordering::Relaxed) {
                return;
            }
            config::load(false);
            if !config::get().enabled || shared_device().is_none() {
                break;
            }
            if manifest_checked.elapsed() >= Duration::from_secs(10) {
                manifest_checked = Instant::now();
                if active_manifest().is_some_and(|m| m != rt.manifest) {
                    log!("headset: the active OpenXR runtime has changed");
                    break;
                }
            }
            // SAFETY: as above.
            let system = match unsafe { rt.system() } {
                Ok(Some(system)) => system,
                Ok(None) => {
                    once.say(format!(
                        "no headset is connected to {} yet: waiting for it",
                        rt.name
                    ));
                    pause(Duration::from_secs(2));
                    continue;
                }
                Err(e) => {
                    once.say(e);
                    failures += 1;
                    wait = Duration::from_secs(u64::from(5 * failures.min(12)));
                    break;
                }
            };
            let Some((device, epoch)) = shared_device() else {
                break;
            };
            // SAFETY: as above; the session borrows the runtime and is dropped before it.
            let end = unsafe {
                match Session::create(&rt, system, &device, epoch) {
                    Ok(mut session) => {
                        once.0.clear();
                        let since = Instant::now();
                        let end = session.serve();
                        // A session that ends soon after it starts counts as a failure: the
                        // next tries come further and further apart.
                        if since.elapsed() >= Duration::from_secs(30) {
                            failures = 0;
                        } else {
                            failures += 1;
                        }
                        end
                    }
                    Err(e) => {
                        once.say(format!("no session: {e}"));
                        failures += 1;
                        End::Again(Duration::from_secs(u64::from(5 * failures.min(12))))
                    }
                }
            };
            let backoff = Duration::from_secs(u64::from(5 * failures.min(12)));
            match end {
                End::Again(d) => pause(d.max(backoff)),
                End::Leave(d) => {
                    wait = d.max(backoff).max(Duration::from_secs(1));
                    break;
                }
            }
        }
    }
}
