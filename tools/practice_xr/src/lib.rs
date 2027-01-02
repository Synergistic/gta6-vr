//! A simulated OpenXR runtime: the VR host gets a headset and two controllers that are not there, so that a
//! practice run can be made with nobody wearing one. For developers only; it is in no release.
//!
//! It is used for ONE start, by two variables in the game's own environment (never in the registry):
//! `XR_RUNTIME_JSON` names a manifest whose `library_path` is this DLL, and `PRACTICE_XR_DIR` names a folder.
//! In that folder the runtime reads `do.txt` as it grows (a command a line: see [`script`]) and writes
//! `practice-xr.log` and the pictures asked for. Without the second variable it refuses to start.
//!
//! What it has: the functions `vivr_host` uses and no more, Direct3D 12, 90 frames a second, the Steam Frame's
//! controllers and a gaze. What it has not: a lens, a stream, a compositor's share of the card, a prediction
//! with a sensor's faults. A run that goes well here is no promise for the headset; its speed compares only
//! with that of other practice runs.

#![allow(clippy::missing_safety_doc)]

mod script;
mod shot;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::{c_char, c_void, CStr};
use std::io::{Read as _, Seek as _, Write as _};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use openxr_sys as xr;
use windows::core::Interface as _;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use xr::{pfn, Handle as _};

use script::{Ask, Pose, Script};

/// 90 frames a second (ns).
const PERIOD: i64 = 11_111_111;
/// As SteamVR has it for the Steam Frame: pictures a swapchain, the largest one, and the colour formats
/// (R8G8B8A8 and B8G8R8A8, both sRGB) the host chooses from.
const IMAGES: usize = 3;
const LARGEST: u32 = 8192;
const FORMATS: [i64; 2] = [29, 91];
/// The distance between the eyes (m), and how far an eye sees (tangents): outwards and up as the host's log has
/// it from the Steam Frame; inwards and down are guesses.
const IPD: f32 = 0.063;
const OUT: f32 = 1.671;
const IN: f32 = 1.19;
const UP: f32 = 1.220;
const DOWN: f32 = 1.220;

const FRAME_EXTENSION: &str = "XR_VALVE_frame_controller_interaction";
const GAZE_EXTENSION: &str = "XR_EXT_eye_gaze_interaction";
const EXTENSIONS: [&str; 3] = ["XR_KHR_D3D12_enable", FRAME_EXTENSION, GAZE_EXTENSION];
const TOUCH: &str = "/interaction_profiles/oculus/touch_controller";
const FRAME: &str = "/interaction_profiles/valve/frame_controller_valve";
/// Textures of a swapchain that is gone are kept this long: the card may still be at them.
const GRAVE: i64 = 2_000_000_000;

// --- The clock, the log, the commands --------------------------------------------------------------------

/// The time of this runtime (ns; never 0).
fn now() -> i64 {
    static BASE: OnceLock<Instant> = OnceLock::new();
    BASE.get_or_init(Instant::now).elapsed().as_nanos() as i64 + 1_000_000_000
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub(crate) fn say(text: &str) {
    if let Some(f) = lock(&LOG).as_mut() {
        let _ = writeln!(f, "[{:10.3}] {text}", now() as f64 / 1e9);
    }
}

/// A fault in how the runtime is used: each kind is told once, a real runtime may fail there.
fn complain(text: &str) {
    static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut told = lock(&TOLD);
    if told.len() < 100 && !told.iter().any(|t| t == text) {
        told.push(text.to_string());
        say(&format!("COMPLAINT: {text}"));
    }
}

static SCRIPT: OnceLock<Mutex<Script>> = OnceLock::new();

fn script() -> MutexGuard<'static, Script> {
    lock(SCRIPT.get_or_init(|| Mutex::new(Script::new())))
}

/// The folder of this practice run: made ready once, with the thread that reads the commands.
fn folder() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = PathBuf::from(std::env::var_os("PRACTICE_XR_DIR")?);
        if !dir.is_absolute() || !dir.is_dir() {
            return None;
        }
        *lock(&LOG) = Some(std::fs::File::create(dir.join("practice-xr.log")).ok()?);
        say("practice_xr: a simulated headset, for practice runs only");
        let from = dir.join("do.txt");
        std::thread::Builder::new()
            .name("practice_xr commands".into())
            .spawn(move || follow(&from))
            .ok()?;
        Some(dir)
    })
    .as_ref()
}

/// Reads the commands as they are added to the file, until the program ends.
fn follow(path: &std::path::Path) {
    let (mut done, mut part) = (0u64, Vec::new());
    loop {
        std::thread::sleep(Duration::from_millis(15));
        let Ok(mut f) = std::fs::File::open(path) else {
            continue;
        };
        let mut new = Vec::new();
        if f.seek(std::io::SeekFrom::Start(done)).is_err() || f.read_to_end(&mut new).is_err() {
            continue;
        }
        done += new.len() as u64;
        part.extend(new);
        while let Some(end) = part.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = part.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let said = script().command(line, now());
            match said {
                Ok(()) => say(&format!("do: {line}")),
                Err(e) => say(&format!("COMPLAINT: do: {line}: {e}")),
            }
        }
    }
}

// --- What there is ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Room,
    Head,
    Hand(usize),
    Gaze,
}

struct Chain {
    textures: Vec<ID3D12Resource>,
    size: (u32, u32),
    /// The next image to give, those given and not waited for or released yet, and the last one released.
    next: usize,
    taken: Option<usize>,
    waited: bool,
    released: Option<usize>,
    releases: u64,
}

struct Action {
    set: u64,
    kind: xr::ActionType,
}

struct Session {
    handle: u64,
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    state: xr::SessionState,
    running: bool,
    sets: Vec<u64>,
    /// The controllers as of the last sync.
    held: BTreeMap<String, f32>,
    /// The number of the last frame given, and whether one is begun.
    slot: i64,
    begun: bool,
}

/// Counts since the last line of the log about them.
#[derive(Default)]
struct Counts {
    frames: u32,
    late: i64,
    world: u32,
    flat: u32,
    empty: u32,
    fresh: u32,
    layers: u32,
    rumbles: u32,
    /// How far the picture's pose is from the head as it is shown (degrees): sum, most.
    off: (f64, f32),
    /// The releases of the left eye's swapchain when last looked at.
    seen: u64,
    since: i64,
}

#[derive(Default)]
struct State {
    instance: u64,
    last: u64,
    frame_controllers: bool,
    paths: Vec<String>,
    session: Option<Session>,
    events: VecDeque<xr::EventDataBuffer>,
    spaces: HashMap<u64, (Place, Option<Pose>)>,
    chains: HashMap<u64, Chain>,
    grave: Vec<(i64, Vec<ID3D12Resource>)>,
    sets: Vec<u64>,
    actions: HashMap<u64, Action>,
    /// What the game wants its actions to be, by the controllers' kind.
    bindings: HashMap<String, Vec<(u64, String)>>,
    counts: Counts,
}

// SAFETY: the Direct3D 12 objects in it may be used from any thread, one at a time (the lock).
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

type Done = Result<(), xr::Result>;

fn fail<T>(r: xr::Result, why: &str) -> Result<T, xr::Result> {
    complain(&format!("{why} ({r:?})"));
    Err(r)
}

/// Does `f` with what there is. A panic in it is an error of the runtime, and does not end the game.
fn with(f: impl FnOnce(&mut State) -> Done) -> xr::Result {
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut guard = lock(&STATE);
        match guard.as_mut() {
            Some(s) => f(s),
            None => Err(xr::Result::ERROR_HANDLE_INVALID),
        }
    }));
    match done {
        Ok(Ok(())) => xr::Result::SUCCESS,
        Ok(Err(r)) => r,
        Err(_) => {
            complain("a panic in the runtime itself");
            xr::Result::ERROR_RUNTIME_FAILURE
        }
    }
}

impl State {
    fn handle(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn of(&mut self, session: xr::Session) -> Result<&mut Session, xr::Result> {
        match self.session.as_mut() {
            Some(s) if s.handle == session.into_raw() => Ok(s),
            _ => fail(
                xr::Result::ERROR_HANDLE_INVALID,
                "a session that is not there",
            ),
        }
    }

    fn path(&self, path: xr::Path) -> Result<&str, xr::Result> {
        (path.into_raw() as usize)
            .checked_sub(1)
            .and_then(|i| self.paths.get(i))
            .map(String::as_str)
            .ok_or(xr::Result::ERROR_PATH_INVALID)
    }

    /// An event with what `event` holds (any of OpenXR's events: they are smaller than the buffer).
    fn tell<T: Copy>(&mut self, event: T) {
        const { assert!(size_of::<T>() <= size_of::<xr::EventDataBuffer>()) };
        let mut buffer = xr::EventDataBuffer {
            ty: xr::StructureType::EVENT_DATA_BUFFER,
            next: std::ptr::null(),
            varying: [0; 4000],
        };
        // SAFETY: both are plain memory, the buffer is the larger and no less aligned.
        unsafe { (&raw mut buffer).cast::<T>().write(event) };
        self.events.push_back(buffer);
    }

    fn go(&mut self, state: xr::SessionState) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        if s.state == state {
            return;
        }
        s.state = state;
        let session = xr::Session::from_raw(s.handle);
        say(&format!("session state {state:?}"));
        self.tell(xr::EventDataSessionStateChanged {
            ty: xr::StructureType::EVENT_DATA_SESSION_STATE_CHANGED,
            next: std::ptr::null(),
            session,
            state,
            time: xr::Time::from_nanos(now()),
        });
    }

    /// The controllers in the hands: the Steam Frame's when the game knows them.
    fn profile(&self) -> &'static str {
        if self.frame_controllers && self.bindings.contains_key(FRAME) {
            FRAME
        } else {
            TOUCH
        }
    }

    /// Where a space is in the room at `t`.
    fn place(&self, space: u64, t: i64) -> Result<Pose, xr::Result> {
        let Some((kind, offset)) = self.spaces.get(&space) else {
            return fail(
                xr::Result::ERROR_HANDLE_INVALID,
                "a space that is not there",
            );
        };
        let s = script();
        let at = match kind {
            Place::Room => Pose::IDENTITY,
            Place::Head => s.head(t, now()),
            // (Straight ahead. Nothing about a gaze is ever written down.)
            Place::Gaze => s.head(t, now()),
            Place::Hand(i) => s.hand(*i, t),
        };
        Ok(offset.map_or(at, |o| at.then(o)))
    }

    fn inputs(&self, action: u64, hand: xr::Path) -> Result<Vec<&str>, xr::Result> {
        let only = if hand == xr::Path::NULL {
            ""
        } else {
            self.path(hand)?
        };
        Ok(self
            .bindings
            .get(self.profile())
            .into_iter()
            .flatten()
            .filter(|(a, p)| *a == action && p.starts_with(only))
            .map(|(_, p)| p.as_str())
            .collect())
    }

    /// The state of an action, from the last sync: what `read` makes of its inputs; none: not active.
    fn action<T>(
        &mut self,
        session: xr::Session,
        info: *const xr::ActionStateGetInfo,
        kind: xr::ActionType,
        read: impl Fn(&BTreeMap<String, f32>, &[&str]) -> T,
    ) -> Result<Option<T>, xr::Result> {
        self.of(session)?;
        // SAFETY: the game's structure for this call.
        let (action, hand) = unsafe { ((*info).action.into_raw(), (*info).subaction_path) };
        let set = match self.actions.get(&action) {
            Some(a) if a.kind == kind => a.set,
            _ => {
                return fail(
                    xr::Result::ERROR_HANDLE_INVALID,
                    "no such action of this kind",
                )
            }
        };
        let Some(s) = self.session.as_ref().filter(|s| s.sets.contains(&set)) else {
            return fail(
                xr::Result::ERROR_ACTIONSET_NOT_ATTACHED,
                "an action of a set that is not attached",
            );
        };
        let inputs = self.inputs(action, hand)?;
        Ok((s.state == xr::SessionState::FOCUSED && !inputs.is_empty())
            .then(|| read(&s.held, &inputs)))
    }

    fn report(&mut self, t: i64) {
        let c = &mut self.counts;
        if c.since == 0 {
            c.since = t;
        }
        let over = t - c.since;
        if over < 10_000_000_000 {
            return;
        }
        say(&format!(
            "stats: {:.1} frames/s, {} late; {} with the world, {} with the flat picture only, {} empty; {:.1} new pictures/s; {:.1} layers; the picture's pose off the head by {:.2} deg (most {:.2}); {} rumbles",
            f64::from(c.frames) / (over as f64 / 1e9),
            c.late,
            c.world,
            c.flat,
            c.empty,
            f64::from(c.fresh) / (over as f64 / 1e9),
            f64::from(c.layers) / f64::from(c.frames.max(1)),
            c.off.0 / f64::from(c.world.max(1)),
            c.off.1,
            c.rumbles,
        ));
        *c = Counts {
            seen: c.seen,
            since: t,
            ..Counts::default()
        };
    }
}

fn to_pose(p: xr::Posef) -> Result<Pose, xr::Result> {
    let (q, v) = (p.orientation, p.position);
    let pose = Pose {
        q: [q.x, q.y, q.z, q.w],
        p: [v.x, v.y, v.z],
    };
    let length = pose.q.iter().map(|v| v * v).sum::<f32>();
    if (length - 1.0).abs() > 0.01 || !pose.p.iter().all(|v| v.is_finite()) {
        return fail(xr::Result::ERROR_POSE_INVALID, "a pose that is none");
    }
    Ok(pose)
}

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

fn vector(v: [f32; 3]) -> xr::Vector3f {
    xr::Vector3f {
        x: v[0],
        y: v[1],
        z: v[2],
    }
}

/// Writes `text` with its closing zero into a fixed array.
fn put(out: &mut [c_char], text: &str) {
    for (o, b) in out.iter_mut().zip(text.bytes().chain([0])) {
        *o = b as c_char;
    }
}

/// The way OpenXR gives lists: a first call asks how many there are, a second one takes them.
unsafe fn list<T>(
    room: u32,
    count: *mut u32,
    out: *mut T,
    all: usize,
    mut fill: impl FnMut(usize, *mut T),
) -> Done {
    *count = all as u32;
    if room == 0 {
        return Ok(());
    }
    if (room as usize) < all {
        return Err(xr::Result::ERROR_SIZE_INSUFFICIENT);
    }
    for i in 0..all {
        fill(i, out.add(i));
    }
    Ok(())
}

/// The structure of the kind `T` in a chain of `next`s.
unsafe fn find<T>(mut at: *mut c_void, ty: xr::StructureType) -> Option<*mut T> {
    while !at.is_null() {
        let base = at.cast::<xr::BaseOutStructure>();
        if (*base).ty == ty {
            return Some(at.cast());
        }
        at = (*base).next.cast();
    }
    None
}

// --- The instance ----------------------------------------------------------------------------------------

unsafe extern "system" fn enumerate_extensions(
    _layer: *const c_char,
    room: u32,
    count: *mut u32,
    out: *mut xr::ExtensionProperties,
) -> xr::Result {
    let done = list(room, count, out, EXTENSIONS.len(), |i, o| {
        put(&mut (*o).extension_name, EXTENSIONS[i]);
        (*o).extension_version = 1;
    });
    done.err().unwrap_or(xr::Result::SUCCESS)
}

unsafe extern "system" fn create_instance(
    info: *const xr::InstanceCreateInfo,
    out: *mut xr::Instance,
) -> xr::Result {
    let info = &*info;
    let names = (0..info.enabled_extension_count as usize)
        .map(|i| {
            CStr::from_ptr(*info.enabled_extension_names.add(i))
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    if names.iter().any(|n| !EXTENSIONS.contains(&n.as_str())) {
        return xr::Result::ERROR_EXTENSION_NOT_PRESENT;
    }
    say(&format!("instance made with {names:?}"));
    let mut guard = lock(&STATE);
    // (Handles go on counting: one of an older instance must not fit.)
    let last = guard.as_ref().map_or(0, |s| s.last) + 1;
    *guard = Some(State {
        instance: last,
        last,
        frame_controllers: names.iter().any(|n| n == FRAME_EXTENSION),
        ..State::default()
    });
    *out = xr::Instance::from_raw(last);
    xr::Result::SUCCESS
}

unsafe extern "system" fn destroy_instance(instance: xr::Instance) -> xr::Result {
    with(|s| {
        if s.instance != instance.into_raw() {
            return fail(
                xr::Result::ERROR_HANDLE_INVALID,
                "an instance that is not there",
            );
        }
        let last = s.last;
        *s = State {
            last,
            ..State::default()
        };
        say("instance destroyed");
        Ok(())
    })
}

unsafe extern "system" fn instance_properties(
    _: xr::Instance,
    out: *mut xr::InstanceProperties,
) -> xr::Result {
    (*out).runtime_version = xr::Version::new(0, 1, 0);
    put(&mut (*out).runtime_name, "practice_xr (simulated headset)");
    xr::Result::SUCCESS
}

unsafe extern "system" fn poll_event(_: xr::Instance, out: *mut xr::EventDataBuffer) -> xr::Result {
    let asks = std::mem::take(&mut script().asks);
    let mut none = false;
    let r = with(|s| {
        for ask in asks {
            match ask {
                Ask::Focus(on) if s.session.as_ref().is_some_and(|s| s.running) => s.go(if on {
                    xr::SessionState::FOCUSED
                } else {
                    xr::SessionState::VISIBLE
                }),
                Ask::Focus(_) => complain("focus: the session does not run"),
                Ask::Shot(name) => shot::ask(name),
            }
        }
        match s.events.pop_front() {
            Some(e) => *out = e,
            None => none = true,
        }
        Ok(())
    });
    if none {
        xr::Result::EVENT_UNAVAILABLE
    } else {
        r
    }
}

unsafe extern "system" fn get_system(
    _: xr::Instance,
    info: *const xr::SystemGetInfo,
    out: *mut xr::SystemId,
) -> xr::Result {
    if (*info).form_factor != xr::FormFactor::HEAD_MOUNTED_DISPLAY {
        return xr::Result::ERROR_FORM_FACTOR_UNSUPPORTED;
    }
    *out = xr::SystemId::from_raw(1);
    xr::Result::SUCCESS
}

unsafe extern "system" fn system_properties(
    _: xr::Instance,
    _: xr::SystemId,
    out: *mut xr::SystemProperties,
) -> xr::Result {
    put(&mut (*out).system_name, "practice_xr");
    (*out).graphics_properties = xr::SystemGraphicsProperties {
        max_swapchain_image_height: LARGEST,
        max_swapchain_image_width: LARGEST,
        max_layer_count: 16,
    };
    (*out).tracking_properties = xr::SystemTrackingProperties {
        orientation_tracking: xr::TRUE,
        position_tracking: xr::TRUE,
    };
    if let Some(gaze) = find::<xr::SystemEyeGazeInteractionPropertiesEXT>(
        (*out).next,
        xr::SystemEyeGazeInteractionPropertiesEXT::TYPE,
    ) {
        (*gaze).supports_eye_gaze_interaction = xr::TRUE;
    }
    xr::Result::SUCCESS
}

unsafe extern "system" fn view_configuration_views(
    _: xr::Instance,
    _: xr::SystemId,
    _: xr::ViewConfigurationType,
    room: u32,
    count: *mut u32,
    out: *mut xr::ViewConfigurationView,
) -> xr::Result {
    let done = list(room, count, out, 2, |_, v| {
        (*v).recommended_image_rect_width = 2160;
        (*v).recommended_image_rect_height = 2160;
        (*v).max_image_rect_width = LARGEST;
        (*v).max_image_rect_height = LARGEST;
        (*v).recommended_swapchain_sample_count = 1;
        (*v).max_swapchain_sample_count = 1;
    });
    done.err().unwrap_or(xr::Result::SUCCESS)
}

/// The card with the most memory of its own, which is the one the game runs on.
unsafe fn card() -> Option<xr::platform::LUID> {
    let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
    let mut best = None;
    for i in 0.. {
        let Ok(adapter) = factory.EnumAdapters1(i) else {
            break;
        };
        let Ok(d) = adapter.GetDesc1() else {
            continue;
        };
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        if best.is_none_or(|(most, _)| d.DedicatedVideoMemory > most) {
            best = Some((d.DedicatedVideoMemory, d.AdapterLuid));
        }
    }
    best.map(|(_, l)| xr::platform::LUID {
        LowPart: l.LowPart,
        HighPart: l.HighPart,
    })
}

unsafe extern "system" fn graphics_requirements(
    _: xr::Instance,
    _: xr::SystemId,
    out: *mut xr::GraphicsRequirementsD3D12KHR,
) -> xr::Result {
    let Some(luid) = card() else {
        complain("no graphics card was found");
        return xr::Result::ERROR_RUNTIME_FAILURE;
    };
    (*out).adapter_luid = luid;
    // (D3D_FEATURE_LEVEL_12_0)
    (*out).min_feature_level = 0xc000;
    xr::Result::SUCCESS
}

// --- The session -----------------------------------------------------------------------------------------

unsafe extern "system" fn create_session(
    _: xr::Instance,
    info: *const xr::SessionCreateInfo,
    out: *mut xr::Session,
) -> xr::Result {
    with(|s| {
        if s.session.is_some() {
            return fail(xr::Result::ERROR_LIMIT_REACHED, "a second session");
        }
        let Some(binding) = find::<xr::GraphicsBindingD3D12KHR>(
            (*info).next.cast_mut(),
            xr::StructureType::GRAPHICS_BINDING_D3D12_KHR,
        ) else {
            return fail(
                xr::Result::ERROR_GRAPHICS_DEVICE_INVALID,
                "a session without Direct3D 12",
            );
        };
        let (device, queue) = ((*binding).device.cast(), (*binding).queue.cast());
        let (Some(device), Some(queue)) = (
            ID3D12Device::from_raw_borrowed(&device).cloned(),
            ID3D12CommandQueue::from_raw_borrowed(&queue).cloned(),
        ) else {
            return fail(
                xr::Result::ERROR_GRAPHICS_DEVICE_INVALID,
                "a session without a device or a queue",
            );
        };
        let handle = s.handle();
        s.session = Some(Session {
            handle,
            device,
            queue,
            state: xr::SessionState::UNKNOWN,
            running: false,
            sets: Vec::new(),
            held: BTreeMap::new(),
            slot: 0,
            begun: false,
        });
        s.counts = Counts::default();
        *out = xr::Session::from_raw(handle);
        s.go(xr::SessionState::IDLE);
        s.go(xr::SessionState::READY);
        Ok(())
    })
}

unsafe extern "system" fn destroy_session(session: xr::Session) -> xr::Result {
    with(|s| {
        s.of(session)?;
        s.session = None;
        s.spaces.clear();
        s.events.clear();
        let t = now();
        for (_, c) in s.chains.drain() {
            s.grave.push((t, c.textures));
        }
        say("session destroyed");
        Ok(())
    })
}

unsafe extern "system" fn begin_session(
    session: xr::Session,
    _: *const xr::SessionBeginInfo,
) -> xr::Result {
    with(|s| {
        let of = s.of(session)?;
        if of.running || of.state != xr::SessionState::READY {
            return fail(
                xr::Result::ERROR_SESSION_NOT_READY,
                "a session begun that is not ready",
            );
        }
        of.running = true;
        for state in [
            xr::SessionState::SYNCHRONIZED,
            xr::SessionState::VISIBLE,
            xr::SessionState::FOCUSED,
        ] {
            s.go(state);
        }
        Ok(())
    })
}

unsafe extern "system" fn end_session(session: xr::Session) -> xr::Result {
    with(|s| {
        s.of(session)?.running = false;
        s.go(xr::SessionState::IDLE);
        Ok(())
    })
}

unsafe extern "system" fn create_reference_space(
    session: xr::Session,
    info: *const xr::ReferenceSpaceCreateInfo,
    out: *mut xr::Space,
) -> xr::Result {
    with(|s| {
        s.of(session)?;
        let place = if (*info).reference_space_type == xr::ReferenceSpaceType::VIEW {
            Place::Head
        } else {
            Place::Room
        };
        *out = s.new_space(place, (*info).pose_in_reference_space)?;
        Ok(())
    })
}

impl State {
    fn new_space(&mut self, place: Place, offset: xr::Posef) -> Result<xr::Space, xr::Result> {
        let offset = to_pose(offset)?;
        let handle = self.handle();
        let offset = (offset != Pose::IDENTITY).then_some(offset);
        self.spaces.insert(handle, (place, offset));
        Ok(xr::Space::from_raw(handle))
    }
}

unsafe extern "system" fn destroy_space(space: xr::Space) -> xr::Result {
    with(|s| match s.spaces.remove(&space.into_raw()) {
        Some(_) => Ok(()),
        None => fail(
            xr::Result::ERROR_HANDLE_INVALID,
            "a space destroyed that is not there",
        ),
    })
}

unsafe extern "system" fn locate_space(
    space: xr::Space,
    base: xr::Space,
    time: xr::Time,
    out: *mut xr::SpaceLocation,
) -> xr::Result {
    with(|s| {
        let t = time.as_nanos();
        if t <= 0 {
            return fail(
                xr::Result::ERROR_TIME_INVALID,
                "a place asked for at no time",
            );
        }
        let (space, base) = (space.into_raw(), base.into_raw());
        let from = s.place(base, t)?.inverse();
        let at = s.place(space, t)?;
        (*out).pose = to_xr(from.then(at));
        (*out).location_flags = xr::SpaceLocationFlags::ORIENTATION_VALID
            | xr::SpaceLocationFlags::POSITION_VALID
            | xr::SpaceLocationFlags::ORIENTATION_TRACKED
            | xr::SpaceLocationFlags::POSITION_TRACKED;
        if let Some(speed) =
            find::<xr::SpaceVelocity>((*out).next, xr::StructureType::SPACE_VELOCITY)
        {
            const STEP: i64 = 4_000_000;
            let before = s.place(space, t - STEP)?;
            let per_second = 1e9 / STEP as f32;
            let w = script::turned(script::qmul(at.q, script::conj(before.q)));
            let v = std::array::from_fn(|i| (at.p[i] - before.p[i]) * per_second);
            (*speed).angular_velocity = vector(script::rotate(from.q, w.map(|v| v * per_second)));
            (*speed).linear_velocity = vector(script::rotate(from.q, v));
            (*speed).velocity_flags =
                xr::SpaceVelocityFlags::LINEAR_VALID | xr::SpaceVelocityFlags::ANGULAR_VALID;
        }
        if let Some(sample) = find::<xr::EyeGazeSampleTimeEXT>(
            (*out).next,
            xr::StructureType::EYE_GAZE_SAMPLE_TIME_EXT,
        ) {
            (*sample).time = xr::Time::from_nanos(t.min(now()));
        }
        Ok(())
    })
}

unsafe extern "system" fn locate_views(
    session: xr::Session,
    info: *const xr::ViewLocateInfo,
    state: *mut xr::ViewState,
    room: u32,
    count: *mut u32,
    out: *mut xr::View,
) -> xr::Result {
    with(|s| {
        s.of(session)?;
        let t = (*info).display_time.as_nanos();
        let from = s.place((*info).space.into_raw(), t)?.inverse();
        let head = from.then(script().head(t, now()));
        (*state).view_state_flags = xr::ViewStateFlags::from_raw(0xf);
        list(room, count, out, 2, |eye, v| {
            let side = if eye == 0 { -0.5 } else { 0.5 };
            (*v).pose = to_xr(head.then(Pose {
                p: [side * IPD, 0.0, 0.0],
                ..Pose::IDENTITY
            }));
            let (left, right) = if eye == 0 { (OUT, IN) } else { (IN, OUT) };
            (*v).fov = xr::Fovf {
                angle_left: -left.atan(),
                angle_right: right.atan(),
                angle_up: UP.atan(),
                angle_down: -DOWN.atan(),
            };
        })
    })
}

// --- Swapchains ------------------------------------------------------------------------------------------

unsafe extern "system" fn swapchain_formats(
    _: xr::Session,
    room: u32,
    count: *mut u32,
    out: *mut i64,
) -> xr::Result {
    let done = list(room, count, out, FORMATS.len(), |i, o| *o = FORMATS[i]);
    done.err().unwrap_or(xr::Result::SUCCESS)
}

unsafe extern "system" fn create_swapchain(
    session: xr::Session,
    info: *const xr::SwapchainCreateInfo,
    out: *mut xr::Swapchain,
) -> xr::Result {
    with(|s| {
        let info = &*info;
        if !FORMATS.contains(&info.format) {
            return fail(
                xr::Result::ERROR_SWAPCHAIN_FORMAT_UNSUPPORTED,
                "a swapchain of a format that was not offered",
            );
        }
        if info.width == 0 || info.height == 0 || info.width.max(info.height) > LARGEST {
            return fail(
                xr::Result::ERROR_SWAPCHAIN_RECT_INVALID,
                "a swapchain of a size that cannot be",
            );
        }
        let device = s.of(session)?.device.clone();
        // Of no certain type, as real runtimes make them: views of it may be sRGB or not.
        let typeless = if info.format == 29 { 27 } else { 90 };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(info.width),
            Height: info.height,
            DepthOrArraySize: info.array_size.max(1) as u16,
            MipLevels: info.mip_count.max(1) as u16,
            Format: DXGI_FORMAT(typeless),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: info.sample_count.max(1),
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        };
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let mut textures = Vec::new();
        for _ in 0..IMAGES {
            let mut texture: Option<ID3D12Resource> = None;
            let made = device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                // (The state OpenXR hands them over in, and wants them back in.)
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                None,
                &mut texture,
            );
            match (made, texture) {
                (Ok(()), Some(t)) => textures.push(t),
                (r, _) => {
                    return fail(
                        xr::Result::ERROR_OUT_OF_MEMORY,
                        &format!("a swapchain's texture was not made: {r:?}"),
                    )
                }
            }
        }
        let handle = s.handle();
        say(&format!(
            "swapchain {handle}: {}x{}, format {}",
            info.width, info.height, info.format
        ));
        s.chains.insert(
            handle,
            Chain {
                textures,
                size: (info.width, info.height),
                next: 0,
                taken: None,
                waited: false,
                released: None,
                releases: 0,
            },
        );
        *out = xr::Swapchain::from_raw(handle);
        Ok(())
    })
}

unsafe extern "system" fn destroy_swapchain(chain: xr::Swapchain) -> xr::Result {
    with(|s| match s.chains.remove(&chain.into_raw()) {
        Some(c) => {
            s.grave.push((now(), c.textures));
            Ok(())
        }
        None => fail(
            xr::Result::ERROR_HANDLE_INVALID,
            "a swapchain destroyed that is not there",
        ),
    })
}

impl State {
    fn chain(&mut self, chain: xr::Swapchain) -> Result<&mut Chain, xr::Result> {
        match self.chains.get_mut(&chain.into_raw()) {
            Some(c) => Ok(c),
            None => fail(
                xr::Result::ERROR_HANDLE_INVALID,
                "a swapchain that is not there",
            ),
        }
    }
}

unsafe extern "system" fn swapchain_images(
    chain: xr::Swapchain,
    room: u32,
    count: *mut u32,
    out: *mut xr::SwapchainImageBaseHeader,
) -> xr::Result {
    with(|s| {
        let c = s.chain(chain)?;
        let out = out.cast::<xr::SwapchainImageD3D12KHR>();
        list(room, count, out, c.textures.len(), |i, o| {
            (*o).texture = c.textures[i].as_raw().cast();
        })
    })
}

unsafe extern "system" fn acquire_image(
    chain: xr::Swapchain,
    _: *const xr::SwapchainImageAcquireInfo,
    index: *mut u32,
) -> xr::Result {
    with(|s| {
        let c = s.chain(chain)?;
        if c.taken.is_some() {
            return fail(
                xr::Result::ERROR_CALL_ORDER_INVALID,
                "an image taken before the last one was released",
            );
        }
        c.taken = Some(c.next);
        c.waited = false;
        *index = c.next as u32;
        c.next = (c.next + 1) % c.textures.len();
        Ok(())
    })
}

unsafe extern "system" fn wait_image(
    chain: xr::Swapchain,
    _: *const xr::SwapchainImageWaitInfo,
) -> xr::Result {
    with(|s| {
        let c = s.chain(chain)?;
        if c.taken.is_none() || c.waited {
            return fail(
                xr::Result::ERROR_CALL_ORDER_INVALID,
                "an image waited for that was not taken",
            );
        }
        c.waited = true;
        Ok(())
    })
}

unsafe extern "system" fn release_image(
    chain: xr::Swapchain,
    _: *const xr::SwapchainImageReleaseInfo,
) -> xr::Result {
    with(|s| {
        let c = s.chain(chain)?;
        if !c.waited {
            return fail(
                xr::Result::ERROR_CALL_ORDER_INVALID,
                "an image released that was not waited for",
            );
        }
        c.released = c.taken.take();
        c.waited = false;
        c.releases += 1;
        Ok(())
    })
}

// --- Frames ----------------------------------------------------------------------------------------------

unsafe extern "system" fn wait_frame(
    session: xr::Session,
    _: *const xr::FrameWaitInfo,
    out: *mut xr::FrameState,
) -> xr::Result {
    let mut start = 0;
    let r = with(|s| {
        let of = s.of(session)?;
        if !of.running {
            return fail(
                xr::Result::ERROR_SESSION_NOT_RUNNING,
                "a frame of a session that does not run",
            );
        }
        // The next one; or, when its time is over, the one that is on now.
        let slot = (of.slot + 1).max(now() / PERIOD);
        let late = if of.slot > 0 { slot - of.slot - 1 } else { 0 };
        of.slot = slot;
        s.counts.late += late;
        start = slot * PERIOD;
        Ok(())
    });
    if r != xr::Result::SUCCESS {
        return r;
    }
    let wait = start - now();
    if wait > 0 {
        std::thread::sleep(Duration::from_nanos(wait as u64));
    }
    let lead = script().lead;
    (*out).predicted_display_time = xr::Time::from_nanos(start + lead);
    (*out).predicted_display_period = xr::Duration::from_nanos(PERIOD);
    (*out).should_render = xr::TRUE;
    r
}

unsafe extern "system" fn begin_frame(
    session: xr::Session,
    _: *const xr::FrameBeginInfo,
) -> xr::Result {
    let mut dropped = false;
    let r = with(|s| {
        dropped = std::mem::replace(&mut s.of(session)?.begun, true);
        Ok(())
    });
    if dropped {
        complain("a frame begun before the last one was ended");
        return xr::Result::FRAME_DISCARDED;
    }
    r
}

/// A picture handed over, for the shots.
pub(crate) struct Part {
    pub name: String,
    pub texture: ID3D12Resource,
    /// Left, top, width, height.
    pub rect: [i32; 4],
    pub blue_first: bool,
    /// Where it is, in words.
    pub about: String,
}

unsafe extern "system" fn end_frame(
    session: xr::Session,
    info: *const xr::FrameEndInfo,
) -> xr::Result {
    with(|s| {
        if !std::mem::replace(&mut s.of(session)?.begun, false) {
            return fail(
                xr::Result::ERROR_CALL_ORDER_INVALID,
                "a frame ended that was not begun",
            );
        }
        let info = &*info;
        let t = info.display_time.as_nanos();
        let wanted = shot::wanted();
        let mut parts = Vec::new();
        let (mut world, mut flat) = (None, false);
        for i in 0..info.layer_count as usize {
            let layer = *info.layers.add(i);
            s.place((*layer).space.into_raw(), t)?;
            if (*layer).ty == xr::StructureType::COMPOSITION_LAYER_PROJECTION {
                let p = &*layer.cast::<xr::CompositionLayerProjection>();
                if p.view_count != 2 {
                    return fail(xr::Result::ERROR_LAYER_INVALID, "a world not for two eyes");
                }
                for (eye, name) in ["left", "right"].into_iter().enumerate() {
                    let v = &*p.views.add(eye);
                    let pose = to_pose(v.pose)?;
                    let part = s.part(&v.sub_image, name.into(), wanted, || {
                        let f = v.fov;
                        let d = [f.angle_left, f.angle_right, f.angle_up, f.angle_down]
                            .map(f32::to_degrees);
                        format!("the world for the {name} eye: angles {d:.1?} deg, {pose:?}")
                    })?;
                    parts.extend(part);
                    if eye == 0 {
                        world = Some((pose, (*layer).space.into_raw(), v.sub_image.swapchain));
                    }
                }
            } else if (*layer).ty == xr::StructureType::COMPOSITION_LAYER_QUAD {
                let q = &*layer.cast::<xr::CompositionLayerQuad>();
                let pose = to_pose(q.pose)?;
                flat = true;
                let part = s.part(&q.sub_image, format!("panel{i}"), wanted, || {
                    format!(
                        "a panel of {:.2} x {:.2} m, {pose:?}",
                        q.size.width, q.size.height
                    )
                })?;
                parts.extend(part);
            } else {
                return fail(xr::Result::ERROR_LAYER_INVALID, "a layer of another kind");
            }
        }
        s.counts.frames += 1;
        s.counts.layers += info.layer_count;
        match world {
            Some((pose, space, chain)) => {
                let releases = s.chain(chain)?.releases;
                s.counts.fresh += u32::from(releases != s.counts.seen);
                s.counts.seen = releases;
                let head = s.place(space, t)?.inverse().then(script().head(t, now()));
                let off = script::turned(script::qmul(head.q, script::conj(pose.q)));
                let off = (off.iter().map(|v| v * v).sum::<f32>()).sqrt().to_degrees();
                s.counts.off.0 += f64::from(off);
                s.counts.off.1 = s.counts.off.1.max(off);
                s.counts.world += 1;
            }
            None if flat => s.counts.flat += 1,
            None => s.counts.empty += 1,
        }
        if wanted && !parts.is_empty() {
            let of = s.of(session)?;
            shot::take(&of.device, &of.queue, parts);
        }
        let t = now();
        s.grave.retain(|(since, _)| t - since < GRAVE);
        s.report(t);
        Ok(())
    })
}

impl State {
    /// Looks over the picture of a layer; gives it when a shot is wanted.
    fn part(
        &mut self,
        image: &xr::SwapchainSubImage,
        name: String,
        wanted: bool,
        about: impl FnOnce() -> String,
    ) -> Result<Option<Part>, xr::Result> {
        let c = self.chain(image.swapchain)?;
        let Some(released) = c.released else {
            return fail(
                xr::Result::ERROR_LAYER_INVALID,
                "a layer with a swapchain that has no picture yet",
            );
        };
        let (at, size) = (image.image_rect.offset, image.image_rect.extent);
        let fits = |at: i32, size: i32, all: u32| {
            at >= 0 && size > 0 && i64::from(at) + i64::from(size) <= i64::from(all)
        };
        if !fits(at.x, size.width, c.size.0) || !fits(at.y, size.height, c.size.1) {
            return fail(
                xr::Result::ERROR_SWAPCHAIN_RECT_INVALID,
                "a layer with a part that is not in its picture",
            );
        }
        let texture = &c.textures[released];
        Ok(wanted.then(|| Part {
            name,
            texture: texture.clone(),
            rect: [at.x, at.y, size.width, size.height],
            // SAFETY: a plain call on a texture that is held.
            blue_first: unsafe { texture.GetDesc() }.Format.0 == 90,
            about: about(),
        }))
    }
}

// --- Actions ---------------------------------------------------------------------------------------------

unsafe extern "system" fn string_to_path(
    _: xr::Instance,
    text: *const c_char,
    out: *mut xr::Path,
) -> xr::Result {
    with(|s| {
        let text = CStr::from_ptr(text).to_string_lossy().into_owned();
        if !text.starts_with('/') {
            return fail(
                xr::Result::ERROR_PATH_FORMAT_INVALID,
                "a path without a start",
            );
        }
        let at = s.paths.iter().position(|p| *p == text);
        let at = at.unwrap_or_else(|| {
            s.paths.push(text);
            s.paths.len() - 1
        });
        *out = xr::Path::from_raw(at as u64 + 1);
        Ok(())
    })
}

unsafe extern "system" fn path_to_string(
    _: xr::Instance,
    path: xr::Path,
    room: u32,
    count: *mut u32,
    out: *mut c_char,
) -> xr::Result {
    with(|s| {
        let text: Vec<u8> = s.path(path)?.bytes().chain([0]).collect();
        // (This one may have more room than there is text.)
        list(room, count, out, text.len(), |i, o| *o = text[i] as c_char)
    })
}

unsafe extern "system" fn create_action_set(
    _: xr::Instance,
    _: *const xr::ActionSetCreateInfo,
    out: *mut xr::ActionSet,
) -> xr::Result {
    with(|s| {
        let handle = s.handle();
        s.sets.push(handle);
        *out = xr::ActionSet::from_raw(handle);
        Ok(())
    })
}

unsafe extern "system" fn destroy_action_set(set: xr::ActionSet) -> xr::Result {
    with(|s| {
        let set = set.into_raw();
        s.sets.retain(|x| *x != set);
        s.actions.retain(|_, a| a.set != set);
        Ok(())
    })
}

unsafe extern "system" fn create_action(
    set: xr::ActionSet,
    info: *const xr::ActionCreateInfo,
    out: *mut xr::Action,
) -> xr::Result {
    with(|s| {
        let set = set.into_raw();
        if !s.sets.contains(&set) {
            return fail(
                xr::Result::ERROR_HANDLE_INVALID,
                "an action for a set that is not there",
            );
        }
        let handle = s.handle();
        let kind = (*info).action_type;
        s.actions.insert(handle, Action { set, kind });
        *out = xr::Action::from_raw(handle);
        Ok(())
    })
}

unsafe extern "system" fn suggest_bindings(
    _: xr::Instance,
    info: *const xr::InteractionProfileSuggestedBinding,
) -> xr::Result {
    with(|s| {
        let info = &*info;
        let profile = s.path(info.interaction_profile)?.to_string();
        let mut all = Vec::new();
        for i in 0..info.count_suggested_bindings as usize {
            let b = &*info.suggested_bindings.add(i);
            let action = b.action.into_raw();
            if !s.actions.contains_key(&action) {
                return fail(
                    xr::Result::ERROR_HANDLE_INVALID,
                    "a binding for an action that is not there",
                );
            }
            all.push((action, s.path(b.binding)?.to_string()));
        }
        say(&format!("{} bindings for {profile}", all.len()));
        s.bindings.insert(profile, all);
        Ok(())
    })
}

unsafe extern "system" fn attach_action_sets(
    session: xr::Session,
    info: *const xr::SessionActionSetsAttachInfo,
) -> xr::Result {
    with(|s| {
        let of = s.of(session)?;
        if !of.sets.is_empty() {
            return fail(
                xr::Result::ERROR_ACTIONSETS_ALREADY_ATTACHED,
                "action sets attached twice",
            );
        }
        of.sets = (0..(*info).count_action_sets as usize)
            .map(|i| (*(*info).action_sets.add(i)).into_raw())
            .collect();
        s.tell(xr::EventDataInteractionProfileChanged {
            ty: xr::StructureType::EVENT_DATA_INTERACTION_PROFILE_CHANGED,
            next: std::ptr::null(),
            session,
        });
        Ok(())
    })
}

unsafe extern "system" fn current_profile(
    session: xr::Session,
    _: xr::Path,
    out: *mut xr::InteractionProfileState,
) -> xr::Result {
    with(|s| {
        s.of(session)?;
        let profile = s.profile();
        let at = s.paths.iter().position(|p| p == profile);
        (*out).interaction_profile =
            at.map_or(xr::Path::NULL, |i| xr::Path::from_raw(i as u64 + 1));
        Ok(())
    })
}

unsafe extern "system" fn create_action_space(
    session: xr::Session,
    info: *const xr::ActionSpaceCreateInfo,
    out: *mut xr::Space,
) -> xr::Result {
    with(|s| {
        s.of(session)?;
        let info = &*info;
        let action = info.action.into_raw();
        if s.actions.get(&action).map(|a| a.kind) != Some(xr::ActionType::POSE_INPUT) {
            return fail(
                xr::Result::ERROR_HANDLE_INVALID,
                "a space for an action that is no pose",
            );
        }
        let gaze = s.bindings.values().flatten();
        let gaze = gaze
            .into_iter()
            .any(|(a, p)| *a == action && p.starts_with("/user/eyes_ext/"));
        let place = if gaze {
            Place::Gaze
        } else {
            Place::Hand(usize::from(
                s.path(info.subaction_path)? == "/user/hand/right",
            ))
        };
        *out = s.new_space(place, info.pose_in_action_space)?;
        Ok(())
    })
}

unsafe extern "system" fn sync_actions(
    session: xr::Session,
    _: *const xr::ActionsSyncInfo,
) -> xr::Result {
    let mut front = true;
    let r = with(|s| {
        let of = s.of(session)?;
        front = of.state == xr::SessionState::FOCUSED;
        if front {
            of.held = script().read(now());
        }
        Ok(())
    });
    if r == xr::Result::SUCCESS && !front {
        return xr::Result::SESSION_NOT_FOCUSED;
    }
    r
}

unsafe extern "system" fn state_boolean(
    session: xr::Session,
    info: *const xr::ActionStateGetInfo,
    out: *mut xr::ActionStateBoolean,
) -> xr::Result {
    with(|s| {
        let v = s.action(
            session,
            info,
            xr::ActionType::BOOLEAN_INPUT,
            |held, inputs| inputs.iter().any(|p| script::input(held, p) > 0.5),
        )?;
        (*out).is_active = v.is_some().into();
        (*out).current_state = v.unwrap_or(false).into();
        Ok(())
    })
}

unsafe extern "system" fn state_float(
    session: xr::Session,
    info: *const xr::ActionStateGetInfo,
    out: *mut xr::ActionStateFloat,
) -> xr::Result {
    with(|s| {
        let v = s.action(
            session,
            info,
            xr::ActionType::FLOAT_INPUT,
            |held, inputs| {
                inputs
                    .iter()
                    .map(|p| script::input(held, p))
                    .fold(0.0, f32::max)
            },
        )?;
        (*out).is_active = v.is_some().into();
        (*out).current_state = v.unwrap_or(0.0);
        Ok(())
    })
}

unsafe extern "system" fn state_vector(
    session: xr::Session,
    info: *const xr::ActionStateGetInfo,
    out: *mut xr::ActionStateVector2f,
) -> xr::Result {
    with(|s| {
        let v = s.action(
            session,
            info,
            xr::ActionType::VECTOR2F_INPUT,
            |held, inputs| inputs.first().map_or([0.0; 2], |p| script::stick(held, p)),
        )?;
        (*out).is_active = v.is_some().into();
        let [x, y] = v.unwrap_or([0.0; 2]);
        (*out).current_state = xr::Vector2f { x, y };
        Ok(())
    })
}

unsafe extern "system" fn apply_haptic(
    session: xr::Session,
    _: *const xr::HapticActionInfo,
    _: *const xr::HapticBaseHeader,
) -> xr::Result {
    with(|s| {
        s.of(session)?;
        s.counts.rumbles += 1;
        Ok(())
    })
}

unsafe extern "system" fn stop_haptic(
    session: xr::Session,
    _: *const xr::HapticActionInfo,
) -> xr::Result {
    with(|s| s.of(session).map(|_| ()))
}

// --- The way in ------------------------------------------------------------------------------------------

macro_rules! functions {
    ($name:ident; $( $text:literal : $ty:ident = $f:ident ),* $(,)?) => {
        match $name {
            $( $text => {
                let f: pfn::$ty = $f;
                // SAFETY: a function as OpenXR names it; the caller casts it back.
                Some(unsafe { std::mem::transmute::<pfn::$ty, pfn::VoidFunction>(f) })
            } )*
            _ => None,
        }
    };
}

unsafe extern "system" fn get_instance_proc_addr(
    _: xr::Instance,
    name: *const c_char,
    out: *mut Option<pfn::VoidFunction>,
) -> xr::Result {
    let name = CStr::from_ptr(name).to_str().unwrap_or("");
    let f = functions! { name;
        "xrGetInstanceProcAddr": GetInstanceProcAddr = get_instance_proc_addr,
        "xrEnumerateInstanceExtensionProperties": EnumerateInstanceExtensionProperties = enumerate_extensions,
        "xrCreateInstance": CreateInstance = create_instance,
        "xrDestroyInstance": DestroyInstance = destroy_instance,
        "xrGetInstanceProperties": GetInstanceProperties = instance_properties,
        "xrPollEvent": PollEvent = poll_event,
        "xrGetSystem": GetSystem = get_system,
        "xrGetSystemProperties": GetSystemProperties = system_properties,
        "xrEnumerateViewConfigurationViews": EnumerateViewConfigurationViews = view_configuration_views,
        "xrGetD3D12GraphicsRequirementsKHR": GetD3D12GraphicsRequirementsKHR = graphics_requirements,
        "xrCreateSession": CreateSession = create_session,
        "xrDestroySession": DestroySession = destroy_session,
        "xrBeginSession": BeginSession = begin_session,
        "xrEndSession": EndSession = end_session,
        "xrCreateReferenceSpace": CreateReferenceSpace = create_reference_space,
        "xrDestroySpace": DestroySpace = destroy_space,
        "xrLocateSpace": LocateSpace = locate_space,
        "xrLocateViews": LocateViews = locate_views,
        "xrEnumerateSwapchainFormats": EnumerateSwapchainFormats = swapchain_formats,
        "xrCreateSwapchain": CreateSwapchain = create_swapchain,
        "xrDestroySwapchain": DestroySwapchain = destroy_swapchain,
        "xrEnumerateSwapchainImages": EnumerateSwapchainImages = swapchain_images,
        "xrAcquireSwapchainImage": AcquireSwapchainImage = acquire_image,
        "xrWaitSwapchainImage": WaitSwapchainImage = wait_image,
        "xrReleaseSwapchainImage": ReleaseSwapchainImage = release_image,
        "xrWaitFrame": WaitFrame = wait_frame,
        "xrBeginFrame": BeginFrame = begin_frame,
        "xrEndFrame": EndFrame = end_frame,
        "xrStringToPath": StringToPath = string_to_path,
        "xrPathToString": PathToString = path_to_string,
        "xrCreateActionSet": CreateActionSet = create_action_set,
        "xrDestroyActionSet": DestroyActionSet = destroy_action_set,
        "xrCreateAction": CreateAction = create_action,
        "xrCreateActionSpace": CreateActionSpace = create_action_space,
        "xrSuggestInteractionProfileBindings": SuggestInteractionProfileBindings = suggest_bindings,
        "xrAttachSessionActionSets": AttachSessionActionSets = attach_action_sets,
        "xrGetCurrentInteractionProfile": GetCurrentInteractionProfile = current_profile,
        "xrSyncActions": SyncActions = sync_actions,
        "xrGetActionStateBoolean": GetActionStateBoolean = state_boolean,
        "xrGetActionStateFloat": GetActionStateFloat = state_float,
        "xrGetActionStateVector2f": GetActionStateVector2f = state_vector,
        "xrApplyHapticFeedback": ApplyHapticFeedback = apply_haptic,
        "xrStopHapticFeedback": StopHapticFeedback = stop_haptic,
    };
    *out = f;
    if f.is_none() {
        say(&format!("{name}: asked for and not there"));
        return xr::Result::ERROR_FUNCTION_UNSUPPORTED;
    }
    xr::Result::SUCCESS
}

/// The one function the DLL is known by.
#[no_mangle]
pub unsafe extern "system" fn xrNegotiateLoaderRuntimeInterface(
    _info: *const xr::NegotiateLoaderInfo,
    request: *mut xr::NegotiateRuntimeRequest,
) -> xr::Result {
    if request.is_null() || folder().is_none() {
        return xr::Result::ERROR_INITIALIZATION_FAILED;
    }
    (*request).runtime_interface_version = 1;
    (*request).runtime_api_version = xr::Version::new(1, 0, 34);
    (*request).get_instance_proc_addr = Some(get_instance_proc_addr);
    xr::Result::SUCCESS
}
