//! The game's depth, for the picture in depth (stereo) of the headset.
//!
//! The title hands its depth to its upscaler every frame, and larp answers that with DLSS: it asks
//! NVIDIA's NGX for `NVSDK_NGX_D3D12_EvaluateFeature` with `GetProcAddress` and calls it with the
//! title's command list and a parameter map that names the depth texture ("Depth"). This module
//! stands in between: just before DLSS runs, one small compute pass copies that depth texture
//! into a texture of ours, recorded into the same command list (so it runs on the card exactly
//! where DLSS reads the depth, whatever the title does with it afterwards).
//!
//! The copy belongs to the picture that is presented after the list it was recorded in was
//! submitted (`on_execute`, from the hook of `ID3D12CommandQueue::ExecuteCommandLists`).
//!
//! Nothing here runs unless the settings ask for the stereo picture and the headset session (or
//! a dump) wants depth: otherwise the hooks only pass the call on.

use std::ffi::{c_char, c_void, CStr};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use windows::core::{s, Interface};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS,
};

use crate::capture::transition;
use crate::{guarded, log, render};

/// Textures the copies go round (a copy is read by the headset thread within a frame or two of
/// its present; it is written again this many upscalings later).
pub(crate) const SLOTS: usize = 6;
/// Descriptors per slot (0.5.19): depth SRV, motion SRV, depth UAV, motion UAV.
const DESCS: usize = 4;
/// Copies recorded and not yet seen submitted that are remembered.
const MAX_PENDING: usize = 16;

/// One copied depth picture.
#[derive(Clone)]
pub(crate) struct Depth {
    /// R32_FLOAT, in the pixel-shader-resource state whenever no copy into it runs.
    pub tex: ID3D12Resource,
    /// Counts the copies.
    pub serial: u64,
    /// The texture's size, and the part of it the upscaler reads (the render size).
    #[allow(dead_code)]
    pub size: (u32, u32),
    pub used: (u32, u32),
    /// When the copy was recorded: an old one is of a picture long gone (copies are made only
    /// while they are wanted, so the newest can be minutes old when they are wanted again).
    pub made: std::time::Instant,
    /// (0.5.19, for PureDark AFW) the game's motion vectors of the same upscaling, copied in the
    /// same pass (R16G16_FLOAT, same size as the depth; none: DLSS was given none), with the
    /// jitter and the vectors' scale DLSS was given (NGX "Jitter.Offset.X/Y", "MV.Scale.X/Y").
    pub motion: Option<ID3D12Resource>,
    pub jitter: [f32; 2],
    pub mv_scale: [f32; 2],
    /// (0.5.27) What the mod said of the newest frame built when this upscaling was recorded: the
    /// frame this depth is of (`capture::label`).
    pub frame: Option<crate::shm::GameFrame>,
}

/// A copy older than this is not the depth of the picture presented now.
pub(crate) const FRESH: std::time::Duration = std::time::Duration::from_millis(400);

/// The headset thread shows the stereo picture now: depth copies are wanted.
pub(crate) static XR_WANTS: AtomicBool = AtomicBool::new(false);
/// A dump was asked for (`dump.rs`): depth copies are wanted for it.
pub(crate) static DUMP_WANTS: AtomicBool = AtomicBool::new(false);
/// Counters for the log.
pub(crate) static EVALUATES: AtomicU64 = AtomicU64::new(0);
pub(crate) static COPIES: AtomicU64 = AtomicU64::new(0);
pub(crate) static SUBMITTED_COUNT: AtomicU64 = AtomicU64::new(0);

/// `ExecuteCommandLists` is hooked: a copy counts once its list is submitted.
pub(crate) static EXECUTE_HOOKED: AtomicBool = AtomicBool::new(false);
/// Copies recorded whose list has not been submitted yet (0: `on_execute` has nothing to do).
static PENDING_COUNT: AtomicUsize = AtomicUsize::new(0);

static ORIG_GET_PROC_ADDRESS: AtomicUsize = AtomicUsize::new(0);
/// The upscaler entry points handed out so far (one hook function each).
static ORIG_EVALUATE: [AtomicUsize; 4] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];

struct Gpu {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    increment: usize,
    ring: Vec<ID3D12Resource>,
    /// (0.5.19) The motion vectors' copies, one per depth slot.
    motion_ring: Vec<ID3D12Resource>,
    ring_size: (u32, u32),
    next: usize,
    /// The copies of the depth's second plane: made at the first dump, none before.
    objects: Option<Objects>,
    objects_failed: bool,
    /// (0.5.117) `host_timing`: the card's clock around each copy.
    timer: crate::cardtime::Lazy,
}

struct State {
    gpu: Option<Gpu>,
    failed: bool,
    serial: u64,
    logged_first: bool,
    /// How NGX's parameter map lays out its overloads, once known (true: in reverse order).
    reversed: Option<bool>,
}

static STATE: Mutex<State> = Mutex::new(State {
    gpu: None,
    failed: false,
    serial: 0,
    logged_first: false,
    reversed: None,
});

/// `(the list as given, the list as ID3D12CommandList, the copy)`.
static PENDING: Mutex<Vec<(usize, usize, Depth)>> = Mutex::new(Vec::new());
/// For a dump: the copies of the depth's second plane (its stencil: what kind of thing was drawn
/// there; R8_UINT, the depth's size, resting as the depth's copies), each with the `serial` of
/// the depth it was copied with, in the slots of the ring.
static OBJECTS: Mutex<[Option<(u64, ID3D12Resource)>; SLOTS]> = Mutex::new([const { None }; SLOTS]);

/// The kinds of things in the picture whose depth has this `serial`.
pub(crate) fn objects_of(serial: u64) -> Option<ID3D12Resource> {
    OBJECTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .flatten()
        .find(|o| o.0 == serial)
        .map(|o| o.1.clone())
}

/// The newest copy whose list has been submitted.
static SUBMITTED: Mutex<Option<Depth>> = Mutex::new(None);

pub(crate) fn wanted() -> bool {
    XR_WANTS.load(Ordering::Relaxed)
        || DUMP_WANTS.load(Ordering::Relaxed)
        || crate::rimsee::wanted()
}

/// The newest depth copy the card has been given (for the picture being presented now).
pub(crate) fn submitted() -> Option<Depth> {
    SUBMITTED.try_lock().ok().and_then(|s| s.clone())
}

// --- The hooks -----------------------------------------------------------------------------------------

type GetProcAddressFn = unsafe extern "system" fn(*mut c_void, *const u8) -> *mut c_void;
use crate::eyedlss::EvaluateFn as Evaluate;

/// Takes the program's `GetProcAddress` import, to see it ask for the upscaler's entry point.
pub(crate) fn install() {
    // SAFETY: the program's own import table, as in `hooks::install`.
    unsafe {
        // The address is stored by `patch_import` only after the slot is read, so the hook may
        // run for a moment without its original: it then asks kernel32 itself.
        match crate::hooks::patch_import("kernel32.dll", "GetProcAddress", hook_get_proc_address as *const () as usize) {
            Some(old) => {
                ORIG_GET_PROC_ADDRESS.store(old, Ordering::SeqCst);
                log!("hook: the program's import kernel32.dll!GetProcAddress (to find the upscaler's depth for the stereo picture)");
            }
            None => log!("hook: the program does not import kernel32.dll!GetProcAddress: no depth, so no stereo picture"),
        }
    }
}

unsafe extern "system" fn hook_get_proc_address(
    module: *mut c_void,
    name: *const u8,
) -> *mut c_void {
    let orig = ORIG_GET_PROC_ADDRESS.load(Ordering::SeqCst);
    let found = if orig != 0 {
        let orig: GetProcAddressFn = std::mem::transmute(orig);
        orig(module, name)
    } else {
        use windows::core::PCSTR;
        use windows::Win32::Foundation::HMODULE;
        match windows::Win32::System::LibraryLoader::GetProcAddress(HMODULE(module), PCSTR(name)) {
            Some(f) => f as *mut c_void,
            None => std::ptr::null_mut(),
        }
    };
    // A name (not an ordinal) that is the upscaler's entry point.
    if found.is_null() || (name as usize) < 0x1_0000 {
        return found;
    }
    let wanted: &[u8] = b"NVSDK_NGX_D3D12_EvaluateFeature";
    let bytes = CStr::from_ptr(name.cast::<c_char>()).to_bytes();
    // (0.5.60) DLSS's create and release, for a DLSS for each eye.
    if let Some(hook) = crate::eyedlss::wrap(bytes, found) {
        return hook;
    }
    if bytes != wanted && bytes != b"NVSDK_NGX_D3D12_EvaluateFeature_C" {
        return found;
    }
    let hooks: [usize; 4] = [
        hook_evaluate::<0> as *const () as usize,
        hook_evaluate::<1> as *const () as usize,
        hook_evaluate::<2> as *const () as usize,
        hook_evaluate::<3> as *const () as usize,
    ];
    for (slot, hook) in ORIG_EVALUATE.iter().zip(hooks) {
        let current = slot.load(Ordering::SeqCst);
        if current == found as usize {
            return hook as *mut c_void;
        }
        if current == 0
            && slot
                .compare_exchange(0, found as usize, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            log!(
                "hook: {} at {:#x} (DLSS: the depth it is given is copied for the stereo picture)",
                String::from_utf8_lossy(bytes),
                found as usize
            );
            return hook as *mut c_void;
        }
    }
    found
}

unsafe extern "system" fn hook_evaluate<const I: usize>(
    list: *mut c_void,
    handle: *const c_void,
    params: *const c_void,
    callback: *const c_void,
) -> u32 {
    let orig: Evaluate = std::mem::transmute(ORIG_EVALUATE[I].load(Ordering::SeqCst));
    EVALUATES.fetch_add(1, Ordering::Relaxed);
    if list.is_null() || params.is_null() {
        return orig(list, handle, params, callback);
    }
    // The frame this upscaling is of: the same for the depth's copy and for the eye's DLSS.
    let mut frame = crate::shm::game_frame();
    guarded("the DLSS hook (the frame's view)", || {
        frame = drawn_frame(params, frame);
    });
    if wanted() {
        guarded("the DLSS hook", || on_evaluate(list, params, frame));
    }
    // (0.5.60) Each eye's picture to its own DLSS, when that is on (after the copy above, which
    // takes the game's motion as it is).
    let mut plan = None;
    guarded("the DLSS hook (dlss_per_eye)", || {
        plan = crate::eyedlss::before(list, handle, params, frame);
    });
    // (0.5.119) Ray Reconstruction is told of a view without its top (after `before`, which may still
    // look at the engine's own map; `center.rs` tells its two by itself).
    let mut matrix = [0f32; 16];
    let mut clip = None;
    if crate::config::get().view_top < 1.0 && !crate::center::wanted() {
        guarded("the DLSS hook (view_top)", || {
            let newest = frame.map_or(0, |f| f.count);
            let cam = world_to_view(params)
                .and_then(|v| crate::cam::drawn_with(&v, newest).ok())
                .map(|(_, c)| c);
            clip = cam.and_then(|c| crate::center::told(params, &c, &mut matrix));
        });
    }
    let result = match plan {
        Some(plan) => crate::eyedlss::run(plan, orig, list, params, callback, frame),
        // (0.5.112) Only the middle of the view at full quality, when that is on.
        None => {
            let picture = crate::center::Picture {
                game: handle as usize,
                feature: if crate::center::wanted() {
                    crate::eyedlss::feature_of(handle as usize)
                } else {
                    None
                },
                side: 0,
                alone: false,
                frame,
            };
            crate::center::evaluate(orig, list, handle, params, callback, picture)
        }
    };
    drop(clip);
    result
}

/// Upscalings whose frame was found by its view with the game 0, 1, 2, 3 or more frames ahead of it,
/// and those whose view is none of the frames the mod told of (or that came without one).
pub(crate) static VIEW_AHEAD: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
pub(crate) static VIEW_UNKNOWN: AtomicU64 = AtomicU64::new(0);
/// Of the last one of those, how far the nearest frame's camera was off, in its turn and in its place (m), as bits
/// of two f32 (the turn above). 0: none (see `view_line`).
pub(crate) static VIEW_OFF: AtomicU64 = AtomicU64::new(0);
/// The views of the last copies by their serial number, for a burst.
static VIEWS: Mutex<[(u64, [f32; 16]); 4]> = Mutex::new([(0, [0.0; 16]); 4]);

/// The view the engine gave with the depth copy `serial`, while a burst is taken.
pub(crate) fn view_of(serial: u64) -> Option<[f32; 16]> {
    let views = VIEWS.try_lock().ok()?;
    let (n, view) = views[serial as usize % views.len()];
    (n == serial && n != 0).then_some(view)
}

/// Why the last view that is no frame's is not (for the log; `off`: `VIEW_OFF`).
pub(crate) fn view_line(unknown: u64, off: u64) -> String {
    if unknown == 0 {
        return String::new();
    }
    if off == 0 {
        return " (the last came without a view, or the mod told of no frame)".into();
    }
    let [turn, place] = [(off >> 32) as u32, off as u32].map(f32::from_bits);
    format!(" (the last: the nearest frame's camera is off by {turn:.4} in its turn and {place:.3} m in its place)")
}

/// (0.5.113) The frame an upscaling is really of. `newest`, the newest one the game has built, is often
/// already the next one, of the other eye: in a cutscene each eye got the other's picture by turns, and
/// the whole view shook. The engine hands Ray Reconstruction the camera it drew with, and the mod wrote
/// the one of each frame (`cam.rs`). Without that camera: `newest`, as before.
///
/// Also when a picture is for both eyes: in a recording of a truck followed with the head, one picture had the
/// head pose and camera of the next, and the whole street stood 3.5 degrees off for as long as it was shown.
unsafe fn drawn_frame(
    params: *const c_void,
    newest: Option<crate::shm::GameFrame>,
) -> Option<crate::shm::GameFrame> {
    let Some(f) = newest.filter(|f| f.count != 0) else {
        return newest;
    };
    if !crate::config::get().label_by_draw {
        return newest;
    }
    let found = world_to_view(params)
        .ok_or(None)
        .and_then(|v| crate::cam::drawn_with(&v, f.count));
    let (count, cam) = match found {
        Ok(f) => f,
        Err(off) => {
            VIEW_UNKNOWN.fetch_add(1, Ordering::Relaxed);
            let bits = |v: f64| u64::from((v as f32).to_bits());
            let off = off.map_or(0, |[turn, place]| (bits(turn) << 32) | bits(place));
            VIEW_OFF.store(off, Ordering::Relaxed);
            return newest;
        }
    };
    let ahead = f.count.wrapping_sub(count) as usize;
    VIEW_AHEAD[ahead.min(3)].fetch_add(1, Ordering::Relaxed);
    if ahead == 0 {
        return newest;
    }
    Some(crate::shm::GameFrame {
        count,
        seq: cam.pose_seq,
        fov_deg: cam.fov_deg,
        eye: cam.eye.min(2) as u8,
    })
}

/// "WorldToViewMatrix" of the map, which is with Ray Reconstruction only: 16 floats of the engine's own,
/// there while the upscaling is asked for.
unsafe fn world_to_view(params: *const c_void) -> Option<[f32; 16]> {
    type Get = unsafe extern "system" fn(*const c_void, *const c_char, *mut *mut c_void) -> u32;
    // The `Get` of a plain pointer: slot 8, or 15 in a map with its overloads the other way round.
    [8, 15].into_iter().find_map(|slot| {
        let get: Get = std::mem::transmute(method(params, slot)?);
        let mut out: *mut c_void = std::ptr::null_mut();
        let r = get(params, c"WorldToViewMatrix".as_ptr(), &mut out);
        // (Floats: at any place that four divides.)
        if r != NGX_SUCCESS || out as usize % 4 != 0 || !mem_ok(out as usize & !7, 72, false) {
            return None;
        }
        let m = std::ptr::read_unaligned(out as *const [f32; 16]);
        m.iter().all(|v| v.is_finite()).then_some(m)
    })
}

unsafe fn on_evaluate(
    list: *mut c_void,
    params: *const c_void,
    frame: Option<crate::shm::GameFrame>,
) {
    let Ok(mut st) = STATE.try_lock() else { return };
    if st.failed {
        return;
    }
    if let Err(e) = copy_depth(&mut st, list, params, frame) {
        st.failed = true;
        log!("depth: no more copies in this run (the picture in the headset stays flat): {e}");
    }
    // (To check `drawn_frame` without the game.)
    if crate::burst::armed() {
        if let (Some(view), Ok(mut views)) = (world_to_view(params), VIEWS.try_lock()) {
            views[st.serial as usize % 4] = (st.serial, view);
        }
    }
}

/// Called by the hook of `ExecuteCommandLists`: lists with a depth copy recorded in them make it
/// the newest submitted one.
pub(crate) unsafe fn on_execute(count: u32, lists: *const *mut c_void) {
    if PENDING_COUNT.load(Ordering::Relaxed) == 0 || count == 0 || lists.is_null() {
        return;
    }
    let lists = std::slice::from_raw_parts(lists, count as usize);
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let mut newest: Option<Depth> = None;
    pending.retain(|(given, as_list, depth)| {
        let hit = lists
            .iter()
            .any(|l| *l as usize == *given || *l as usize == *as_list);
        if hit && newest.as_ref().is_none_or(|n| n.serial < depth.serial) {
            newest = Some(depth.clone());
        }
        !hit
    });
    PENDING_COUNT.store(pending.len(), Ordering::Relaxed);
    drop(pending);
    if let Some(depth) = newest {
        SUBMITTED_COUNT.fetch_add(1, Ordering::Relaxed);
        *SUBMITTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(depth);
    }
}

// --- NGX's parameter map -------------------------------------------------------------------------------

/// `len` bytes at `at` can be read (and, with `code`, run).
pub(crate) unsafe fn mem_ok(at: usize, len: usize, code: bool) -> bool {
    if at < 0x1_0000 || (!code && at % 8 != 0) {
        return false;
    }
    let mut info = MEMORY_BASIC_INFORMATION::default();
    if VirtualQuery(
        Some(at as *const c_void),
        &mut info,
        size_of::<MEMORY_BASIC_INFORMATION>(),
    ) == 0
    {
        return false;
    }
    if info.State != MEM_COMMIT || info.Protect.0 & (PAGE_NOACCESS.0 | PAGE_GUARD.0) != 0 {
        return false;
    }
    let runs = info.Protect.0
        & (PAGE_EXECUTE.0
            | PAGE_EXECUTE_READ.0
            | PAGE_EXECUTE_READWRITE.0
            | PAGE_EXECUTE_WRITECOPY.0)
        != 0;
    if code && !runs {
        return false;
    }
    let end = info.BaseAddress as usize + info.RegionSize;
    at + len <= end
}

/// The method in `slot` of the object `this`, when everything on the way can be read.
pub(crate) unsafe fn method(this: *const c_void, slot: usize) -> Option<usize> {
    if !mem_ok(this as usize, 8, false) {
        return None;
    }
    let table = *(this as *const usize);
    if !mem_ok(table, 8 * (slot + 1), false) {
        return None;
    }
    let f = *(table as *const usize).add(slot);
    mem_ok(f, 16, true).then_some(f)
}

const NGX_SUCCESS: u32 = 1;

// `NVSDK_NGX_Parameter` has eight `Set` overloads (method slots 0 to 7) and eight `Get` ones
// (slots 8 to 15), for void*, D3D12 resource, D3D11 resource, int, unsigned, double, float and
// unsigned long long, in that order or the reverse (Microsoft's compiler turns a run of overloads
// round). So the D3D12 `Get` is slot 14 with the unsigned one at 11 (`reversed`), or 9 with 12.
// Both are tried once: the wrong one is another `Get`, whose answer is not a COM object.
pub(crate) unsafe fn ngx_resource(
    params: *const c_void,
    name: &CStr,
    reversed: bool,
) -> Option<*mut c_void> {
    type Get = unsafe extern "system" fn(*const c_void, *const c_char, *mut *mut c_void) -> u32;
    let f: Get = std::mem::transmute(method(params, if reversed { 14 } else { 9 })?);
    let mut out: *mut c_void = std::ptr::null_mut();
    let r = f(params, name.as_ptr(), &mut out);
    // A COM object: its method table and its first method must be there.
    (r == NGX_SUCCESS && method(out, 0).is_some()).then_some(out)
}

/// (0.5.19) A float of the map: the float `Get` is slot 9 (reversed) or 14.
pub(crate) unsafe fn ngx_f32(params: *const c_void, name: &CStr, reversed: bool) -> Option<f32> {
    type Get = unsafe extern "system" fn(*const c_void, *const c_char, *mut f32) -> u32;
    let f: Get = std::mem::transmute(method(params, if reversed { 9 } else { 14 })?);
    let mut out = 0f32;
    (f(params, name.as_ptr(), &mut out) == NGX_SUCCESS).then_some(out)
}

pub(crate) unsafe fn ngx_u32(params: *const c_void, name: &CStr, reversed: bool) -> Option<u32> {
    type Get = unsafe extern "system" fn(*const c_void, *const c_char, *mut u32) -> u32;
    let f: Get = std::mem::transmute(method(params, if reversed { 11 } else { 12 })?);
    let mut out = 0u32;
    (f(params, name.as_ptr(), &mut out) == NGX_SUCCESS).then_some(out)
}

// --- The copy ------------------------------------------------------------------------------------------

const SHADER: &str = r#"
Texture2D<float> src : register(t0);
// (0.5.19) The motion vectors (a null view reads 0 when DLSS was given none).
Texture2D<float2> mv : register(t1);
RWTexture2D<float> dst : register(u0);
RWTexture2D<float2> mvdst : register(u1);

[numthreads(8, 8, 1)]
void cs(uint3 id : SV_DispatchThreadID) {
    dst[id.xy] = src.Load(int3(id.xy, 0));
    uint w, h;
    mv.GetDimensions(w, h);
    float2 v = (id.x < w && id.y < h) ? mv.Load(int3(id.xy, 0)) : float2(0, 0);
    mvdst[id.xy] = all(isfinite(v)) ? clamp(v, -65504.0, 65504.0) : float2(0, 0);
}
"#;

/// The depth's second plane, as it is (both formats of [`object_view_format`] have it in green).
const OBJECT_SHADER: &str = r#"
Texture2D<uint2> src : register(t0);
RWTexture2D<uint> dst : register(u0);

[numthreads(8, 8, 1)]
void cs(uint3 id : SV_DispatchThreadID) {
    dst[id.xy] = src.Load(int3(id.xy, 0)).g;
}
"#;

/// The format a shader reads the second plane (the stencil) of a depth texture of `format` with
/// (none: it has no such plane).
pub(crate) fn object_view_format(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_D32_FLOAT_S8X24_UINT | DXGI_FORMAT_R32G8X24_TYPELESS => {
            Some(DXGI_FORMAT_X32_TYPELESS_G8X24_UINT)
        }
        DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_R24G8_TYPELESS => {
            Some(DXGI_FORMAT_X24_TYPELESS_G8_UINT)
        }
        _ => None,
    }
}

/// (0.5.19) The format a shader reads motion vectors of `format` with (none: not read).
pub(crate) fn motion_view_format(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R16G16_FLOAT | DXGI_FORMAT_R16G16_TYPELESS => Some(DXGI_FORMAT_R16G16_FLOAT),
        DXGI_FORMAT_R32G32_FLOAT | DXGI_FORMAT_R32G32_TYPELESS => Some(DXGI_FORMAT_R32G32_FLOAT),
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
            Some(DXGI_FORMAT_R16G16B16A16_FLOAT)
        }
        DXGI_FORMAT_R16G16_SNORM => Some(DXGI_FORMAT_R16G16_SNORM),
        DXGI_FORMAT_R16G16_UNORM => Some(DXGI_FORMAT_R16G16_UNORM),
        _ => None,
    }
}

/// The format a shader reads the depth plane of a texture of `format` with.
pub(crate) fn depth_view_format(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_R32_FLOAT => {
            Some(DXGI_FORMAT_R32_FLOAT)
        }
        DXGI_FORMAT_D32_FLOAT_S8X24_UINT
        | DXGI_FORMAT_R32G8X24_TYPELESS
        | DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS => Some(DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS),
        DXGI_FORMAT_D24_UNORM_S8_UINT
        | DXGI_FORMAT_R24G8_TYPELESS
        | DXGI_FORMAT_R24_UNORM_X8_TYPELESS => Some(DXGI_FORMAT_R24_UNORM_X8_TYPELESS),
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_R16_UNORM => {
            Some(DXGI_FORMAT_R16_UNORM)
        }
        DXGI_FORMAT_R16_FLOAT => Some(DXGI_FORMAT_R16_FLOAT),
        _ => None,
    }
}

impl Gpu {
    unsafe fn new(device: ID3D12Device) -> Result<Gpu, String> {
        let e = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
        let ranges = [
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
                NumDescriptors: 2,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 0,
            },
            D3D12_DESCRIPTOR_RANGE {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 2,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                OffsetInDescriptorsFromTableStart: 2,
            },
        ];
        let params = [D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: ranges.len() as u32,
                    pDescriptorRanges: ranges.as_ptr(),
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        }];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let root = render::serialize_root(&device, &desc)?;
        let code = render::compile(SHADER, s!("cs"), s!("cs_5_0"))?;
        let pso: ID3D12PipelineState = device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a copy of the pointer without a reference of its own, never dropped.
                pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(&root)),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            })
            .map_err(e("CreateComputePipelineState"))?;
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: (SLOTS * DESCS) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .map_err(e("CreateDescriptorHeap"))?;
        let increment = device
            .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
            as usize;
        Ok(Gpu {
            device,
            root,
            pso,
            heap,
            increment,
            ring: Vec::new(),
            motion_ring: Vec::new(),
            ring_size: (0, 0),
            next: 0,
            objects: None,
            objects_failed: false,
            timer: Default::default(),
        })
    }

    unsafe fn ensure_ring(&mut self, width: u32, height: u32) -> Result<(), String> {
        if self.ring.len() == SLOTS
            && self.motion_ring.len() == SLOTS
            && self.ring_size == (width, height)
        {
            return Ok(());
        }
        // Old textures may still be written by lists not yet run, and read by the headset thread:
        // those hold their own references, and the lists were recorded before this one.
        let old = std::mem::take(&mut self.ring);
        if !old.is_empty() {
            // Rather kept than freed under the card (a size change happens a few times a run).
            std::mem::forget(old);
        }
        let old = std::mem::take(&mut self.motion_ring);
        if !old.is_empty() {
            std::mem::forget(old);
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        };
        let mut ring = Vec::new();
        for _ in 0..SLOTS {
            let mut tex: Option<ID3D12Resource> = None;
            self.device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    None,
                    &mut tex,
                )
                .map_err(|e| format!("CreateCommittedResource (depth copies): {e}"))?;
            ring.push(tex.ok_or("CreateCommittedResource gave no texture")?);
        }
        let mdesc = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R16G16_FLOAT,
            ..desc
        };
        let mut motion_ring = Vec::new();
        for _ in 0..SLOTS {
            let mut tex: Option<ID3D12Resource> = None;
            self.device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &mdesc,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    None,
                    &mut tex,
                )
                .map_err(|e| format!("CreateCommittedResource (motion copies): {e}"))?;
            motion_ring.push(tex.ok_or("CreateCommittedResource gave no texture")?);
        }
        self.ring = ring;
        self.motion_ring = motion_ring;
        self.ring_size = (width, height);
        self.next = 0;
        log!("depth: {SLOTS} textures of {width}x{height} for the copies");
        Ok(())
    }
}

/// What copies the depth's second plane, for a dump only.
struct Objects {
    pso: ID3D12PipelineState,
    heap: ID3D12DescriptorHeap,
    ring: Vec<ID3D12Resource>,
    size: (u32, u32),
}

impl Objects {
    unsafe fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        size: (u32, u32),
    ) -> Result<Objects, String> {
        let code = render::compile(OBJECT_SHADER, s!("cs"), s!("cs_5_0"))?;
        let pso = device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a copy of the pointer without a reference of its own, never dropped.
                pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(root)),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            })
            .map_err(|e| format!("CreateComputePipelineState: {e}"))?;
        let heap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: (SLOTS * DESCS) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .map_err(|e| format!("CreateDescriptorHeap: {e}"))?;
        let mut ring = Vec::with_capacity(SLOTS);
        for _ in 0..SLOTS {
            let mut tex: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES {
                        Type: D3D12_HEAP_TYPE_DEFAULT,
                        ..Default::default()
                    },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Alignment: 0,
                        Width: u64::from(size.0),
                        Height: size.1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: DXGI_FORMAT_R8_UINT,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    },
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    None,
                    &mut tex,
                )
                .map_err(|e| format!("CreateCommittedResource: {e}"))?;
            ring.push(tex.ok_or("CreateCommittedResource gave no texture")?);
        }
        Ok(Objects {
            pso,
            heap,
            ring,
            size,
        })
    }
}

impl Gpu {
    /// Records the copy of the second plane of `source` into `list`, for slot `slot`. Our root
    /// signature is set in the list already. None: this texture has no such plane, or the copy
    /// cannot be made (said once).
    unsafe fn copy_objects(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        source: &ID3D12Resource,
        size: (u32, u32),
        slot: usize,
    ) -> Option<ID3D12Resource> {
        let format = object_view_format(source.GetDesc().Format)?;
        if self.objects_failed {
            return None;
        }
        if self.objects.as_ref().is_none_or(|o| o.size != size) {
            // (Lists not yet run may still use the old ones: kept, as `ensure_ring` does.)
            std::mem::forget(self.objects.take());
            match Objects::new(&self.device, &self.root, size) {
                Ok(o) => self.objects = Some(o),
                Err(e) => {
                    self.objects_failed = true;
                    log!("dump: the kinds of things (the depth's second plane) cannot be copied: {e}");
                    return None;
                }
            }
        }
        let o = self.objects.as_ref()?;
        let target = o.ring.get(slot)?.clone();
        let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            // SAFETY: a plain question to a live heap.
            ptr: unsafe { o.heap.GetCPUDescriptorHandleForHeapStart() }.ptr
                + (slot * DESCS + i) * self.increment,
        };
        // The same table as the depth's copy: t0, t1, u0, u1 (the second of each: nothing).
        let read = |format, plane| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    PlaneSlice: plane,
                    ResourceMinLODClamp: 0.0,
                },
            },
        };
        let write = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R8_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        };
        self.device
            .CreateShaderResourceView(source, Some(&read(format, 1)), at(0));
        self.device
            .CreateShaderResourceView(None, Some(&read(DXGI_FORMAT_R8_UINT, 0)), at(1));
        self.device
            .CreateUnorderedAccessView(&target, None, Some(&write), at(2));
        self.device
            .CreateUnorderedAccessView(None, None, Some(&write), at(3));
        let mut table = o.heap.GetGPUDescriptorHandleForHeapStart();
        table.ptr += (slot * DESCS * self.increment) as u64;
        let (shown, written) = (
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        list.ResourceBarrier(&[transition(&target, shown, written)]);
        list.SetDescriptorHeaps(&[Some(o.heap.clone())]);
        list.SetPipelineState(&o.pso);
        list.SetComputeRootDescriptorTable(0, table);
        list.Dispatch(size.0.div_ceil(8), size.1.div_ceil(8), 1);
        list.ResourceBarrier(&[transition(&target, written, shown)]);
        Some(target)
    }
}

unsafe fn copy_depth(
    st: &mut State,
    list: *mut c_void,
    params: *const c_void,
    frame: Option<crate::shm::GameFrame>,
) -> Result<(), String> {
    // The depth texture of this upscaling (none: an evaluation of something else, as frame
    // generation).
    let (raw, reversed) = match st.reversed {
        Some(r) => match ngx_resource(params, c"Depth", r) {
            Some(p) => (p, r),
            None => return Ok(()),
        },
        None => {
            if let Some(p) = ngx_resource(params, c"Depth", true) {
                (p, true)
            } else if let Some(p) = ngx_resource(params, c"Depth", false) {
                (p, false)
            } else {
                return Ok(());
            }
        }
    };
    let Some(unknown) = windows::core::IUnknown::from_raw_borrowed(&raw) else {
        return Ok(());
    };
    let Ok(source) = unknown.cast::<ID3D12Resource>() else {
        return Err("what DLSS is given as \"Depth\" is not a Direct3D 12 texture".into());
    };
    st.reversed = Some(reversed);
    let desc = source.GetDesc();
    let Some(view_format) = depth_view_format(desc.Format) else {
        return Err(format!(
            "the depth texture has a format this build cannot read ({})",
            desc.Format.0
        ));
    };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || desc.SampleDesc.Count != 1
        || desc.Width == 0
        || desc.Width > 16384
        || desc.Height == 0
    {
        return Err(format!(
            "the depth texture is not a plain 2D picture ({}x{}, {} samples)",
            desc.Width, desc.Height, desc.SampleDesc.Count
        ));
    }
    let (width, height) = (desc.Width as u32, desc.Height);

    let Some(list_unknown) = windows::core::IUnknown::from_raw_borrowed(&list) else {
        return Ok(());
    };
    let Ok(glist) = list_unknown.cast::<ID3D12GraphicsCommandList>() else {
        return Err("DLSS was not given a Direct3D 12 command list".into());
    };
    let as_list = glist
        .cast::<ID3D12CommandList>()
        .map(|l| l.as_raw() as usize)
        .unwrap_or(0);

    if st.gpu.is_none() {
        let mut device: Option<ID3D12Device> = None;
        source
            .GetDevice(&mut device)
            .map_err(|e| format!("the depth texture's device: {e}"))?;
        st.gpu = Some(Gpu::new(device.ok_or("the depth texture has no device")?)?);
    }
    let Some(gpu) = st.gpu.as_mut() else {
        return Ok(());
    };
    gpu.ensure_ring(width, height)?;

    let slot = gpu.next;
    gpu.next = (slot + 1) % SLOTS;
    let target = gpu.ring[slot].clone();
    let motion_target = gpu.motion_ring[slot].clone();
    let mut cpu = gpu.heap.GetCPUDescriptorHandleForHeapStart();
    cpu.ptr += slot * DESCS * gpu.increment;
    let mut table = gpu.heap.GetGPUDescriptorHandleForHeapStart();
    table.ptr += (slot * DESCS * gpu.increment) as u64;
    // (0.5.19) The motion vectors DLSS is given, if any, in a format we read.
    let motion_source = ngx_resource(params, c"MotionVectors", reversed)
        .and_then(|p| {
            windows::core::IUnknown::from_raw_borrowed(&p)
                .and_then(|u| u.cast::<ID3D12Resource>().ok())
        })
        .and_then(|r| {
            let d = r.GetDesc();
            (d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D && d.SampleDesc.Count == 1)
                .then_some(())?;
            motion_view_format(d.Format).map(|f| (r, f, d))
        });
    gpu.device.CreateShaderResourceView(
        &source,
        Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: view_format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: 0.0,
                },
            },
        }),
        cpu,
    );
    gpu.device.CreateUnorderedAccessView(
        &target,
        None,
        Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        }),
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: cpu.ptr + 2 * gpu.increment,
        },
    );
    // (0.5.19) t1: the motion vectors (or a null view), u1: their copy.
    let mv_srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: motion_source
            .as_ref()
            .map_or(DXGI_FORMAT_R16G16_FLOAT, |m| m.1),
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                PlaneSlice: 0,
                ResourceMinLODClamp: 0.0,
            },
        },
    };
    gpu.device.CreateShaderResourceView(
        motion_source.as_ref().map(|m| &m.0),
        Some(&mv_srv),
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: cpu.ptr + gpu.increment,
        },
    );
    gpu.device.CreateUnorderedAccessView(
        &motion_target,
        None,
        Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R16G16_FLOAT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        }),
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: cpu.ptr + 3 * gpu.increment,
        },
    );

    // Into the title's list, right where DLSS is about to read the same depth (so it is in a
    // state a compute shader reads it in). DLSS sets its own heaps, signature and pipeline after
    // this, and larp sets the title's again after DLSS.
    // (0.5.117) `host_timing`: the card's clock before and after the copy.
    let ticks = crate::center::TICKS.load(Ordering::Relaxed);
    let timed = gpu
        .timer
        .get(
            &gpu.device,
            ticks,
            &crate::cardtime::DEPTHS,
            "the depth's copies",
        )
        .map(|t| t.start(&glist));
    glist.ResourceBarrier(&[
        transition(
            &target,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        ),
        transition(
            &motion_target,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        ),
    ]);
    glist.SetDescriptorHeaps(&[Some(gpu.heap.clone())]);
    glist.SetComputeRootSignature(&gpu.root);
    glist.SetPipelineState(&gpu.pso);
    glist.SetComputeRootDescriptorTable(0, table);
    glist.Dispatch(width.div_ceil(8), height.div_ceil(8), 1);
    glist.ResourceBarrier(&[
        transition(
            &target,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        ),
        transition(
            &motion_target,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        ),
    ]);
    // A dump is being taken: the texture's second plane too. (DLSS reads only the first; that the
    // second can be read here as well is not known for sure: dump.rs says what came.)
    if crate::dump::armed() {
        if let Some(tex) = gpu.copy_objects(&glist, &source, (width, height), slot) {
            OBJECTS.lock().unwrap_or_else(|e| e.into_inner())[slot] = Some((st.serial + 1, tex));
        }
    }
    // (The engine gives its list to the card later; read `SLOTS` copies on, it has run.)
    if let (Some(running), Some(t)) = (timed, gpu.timer.made_mut()) {
        let slot = t.stop(&glist, running);
        t.sent(slot);
    }

    // The part of the texture the upscaler reads.
    let used_w = ngx_u32(params, c"DLSS.Render.Subrect.Dimensions.Width", reversed)
        .filter(|w| (1..=width).contains(w));
    let used_h = ngx_u32(params, c"DLSS.Render.Subrect.Dimensions.Height", reversed)
        .filter(|h| (1..=height).contains(h));
    let used = (used_w.unwrap_or(width), used_h.unwrap_or(height));

    st.serial += 1;
    let depth = Depth {
        frame,
        tex: target,
        serial: st.serial,
        size: (width, height),
        used,
        made: std::time::Instant::now(),
        motion: motion_source.as_ref().map(|_| motion_target.clone()),
        jitter: [
            ngx_f32(params, c"Jitter.Offset.X", reversed)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0),
            ngx_f32(params, c"Jitter.Offset.Y", reversed)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0),
        ],
        mv_scale: [
            ngx_f32(params, c"MV.Scale.X", reversed)
                .filter(|v| v.is_finite() && *v != 0.0)
                .unwrap_or(1.0),
            ngx_f32(params, c"MV.Scale.Y", reversed)
                .filter(|v| v.is_finite() && *v != 0.0)
                .unwrap_or(1.0),
        ],
    };
    COPIES.fetch_add(1, Ordering::Relaxed);
    if !st.logged_first {
        st.logged_first = true;
        log!(
            "depth: the first copy is recorded: the depth DLSS reads is {width}x{height}, format {} (read as {}), {} of it in use; NGX's parameter map gives textures from method {}; submissions are {}; motion vectors {} (jitter {:?}, scale {:?})",
            desc.Format.0,
            view_format.0,
            match (used_w, used_h) {
                (Some(w), Some(h)) => format!("{w}x{h}"),
                _ => "all".to_string(),
            },
            if reversed { 14 } else { 9 },
            if EXECUTE_HOOKED.load(Ordering::Relaxed) { "watched" } else { "NOT watched (a copy counts at once)" },
            match motion_source.as_ref() {
                Some((_, f, d)) => format!("{}x{} format {} (read as {})", d.Width, d.Height, d.Format.0, f.0),
                None => "not given".to_string(),
            },
            depth.jitter,
            depth.mv_scale
        );
    }

    if EXECUTE_HOOKED.load(Ordering::Relaxed) {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.len() >= MAX_PENDING {
            // The lists are submitted some way this DLL does not see: from now on a copy counts
            // as soon as it is recorded.
            pending.clear();
            PENDING_COUNT.store(0, Ordering::Relaxed);
            drop(pending);
            EXECUTE_HOOKED.store(false, Ordering::Relaxed);
            log!("depth: the lists with the copies are not seen submitted: a copy now counts as soon as it is recorded");
            *SUBMITTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(depth);
        } else {
            pending.push((list as usize, as_list, depth));
            PENDING_COUNT.store(pending.len(), Ordering::Relaxed);
        }
    } else {
        *SUBMITTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(depth);
    }
    Ok(())
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::cam::tests::{given, told, turning};
    use crate::shm::GameFrame;

    /// A map as the game's (its overloads the other way round) with a view in it and nothing else.
    #[repr(C)]
    struct Given {
        table: *const usize,
        view: *const [f32; 16],
    }

    unsafe extern "system" fn no(_: *const c_void, _: *const c_char, _: *mut *mut c_void) -> u32 {
        0xBAD0_0000
    }

    unsafe extern "system" fn view(
        this: *const c_void,
        name: *const c_char,
        out: *mut *mut c_void,
    ) -> u32 {
        assert_eq!(CStr::from_ptr(name), c"WorldToViewMatrix");
        *out = (*this.cast::<Given>()).view as *mut c_void;
        NGX_SUCCESS
    }

    /// The whole way from the map to the label: as the game gives it in play, with its next frame built already.
    #[test]
    fn a_picture_for_both_eyes_gets_its_own_head_pose() {
        let all = turning();
        for (count, c) in &all {
            told(*count, c, [0; 4]);
        }
        let mut table = [no as *const () as usize; 16];
        table[15] = view as *const () as usize;
        let label = |view: *const [f32; 16], built: usize| {
            let (count, c) = all[built];
            let newest = GameFrame {
                count,
                seq: c.pose_seq,
                fov_deg: c.fov_deg,
                eye: 0,
            };
            let map = Given {
                table: table.as_ptr(),
                view,
            };
            // SAFETY: a map of our own with the one method that is asked.
            let f = unsafe { drawn_frame((&raw const map).cast(), Some(newest)) }.unwrap();
            (f.count, f.seq, f.eye)
        };
        // (The frame drawn, the newest one built.)
        for (drawn, built) in [(2, 2), (1, 2), (0, 1), (0, 2)] {
            for forward in [false, true] {
                let want = (all[drawn].0, all[drawn].1.pose_seq, 0);
                assert_eq!(label(&given(&all[drawn].1, forward), built), want);
            }
        }
        // No view: the newest one, as before.
        assert_eq!(label(std::ptr::null(), 2).0, all[2].0);
    }

    #[test]
    fn the_log_says_why_a_view_is_not_known() {
        assert_eq!(view_line(0, 7), "");
        assert!(view_line(3, 0).contains("without a view"));
        let off = (u64::from(2.0f32.to_bits()) << 32) | u64::from(0.001f32.to_bits());
        assert!(view_line(3, off).contains("2.0000 in its turn and 0.001 m"));
    }

    /// On the software card: a depth texture with a second plane, as the game's, with a rectangle of
    /// another kind in it; the copy has every byte of it, in any slot of the ring.
    #[test]
    fn the_second_plane_comes_out_as_it_is() {
        use crate::render::tests::{one_software_card, run, tex_desc};
        use windows::core::w;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        let _one = one_software_card();
        let (w, h) = (70u32, 30u32);
        // SAFETY: Direct3D 12 calls on objects made here.
        unsafe {
            LoadLibraryW(w!("d3d12.dll")).unwrap();
            let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory4 =
                windows::Win32::Graphics::Dxgi::CreateDXGIFactory1().unwrap();
            let adapter: windows::Win32::Graphics::Dxgi::IDXGIAdapter =
                factory.EnumWarpAdapter().unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
            let device = device.unwrap();
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
                .unwrap();
            let mut gpu = Gpu::new(device.clone()).unwrap();
            for (format, view) in [
                (
                    DXGI_FORMAT_R32G8X24_TYPELESS,
                    DXGI_FORMAT_D32_FLOAT_S8X24_UINT,
                ),
                (DXGI_FORMAT_R24G8_TYPELESS, DXGI_FORMAT_D24_UNORM_S8_UINT),
            ] {
                let mut source: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES {
                            Type: D3D12_HEAP_TYPE_DEFAULT,
                            ..Default::default()
                        },
                        D3D12_HEAP_FLAG_NONE,
                        &tex_desc(w, h, format, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL),
                        D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        None,
                        &mut source,
                    )
                    .unwrap();
                let source = source.unwrap();
                let heap: ID3D12DescriptorHeap = device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
                        NumDescriptors: 1,
                        ..Default::default()
                    })
                    .unwrap();
                let dsv = heap.GetCPUDescriptorHandleForHeapStart();
                device.CreateDepthStencilView(
                    &source,
                    Some(&D3D12_DEPTH_STENCIL_VIEW_DESC {
                        Format: view,
                        ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                        ..Default::default()
                    }),
                    dsv,
                );
                let mut out = None;
                run(&device, &queue, |list| {
                    let clear = D3D12_CLEAR_FLAG_DEPTH | D3D12_CLEAR_FLAG_STENCIL;
                    let part = RECT {
                        left: 9,
                        top: 3,
                        right: 41,
                        bottom: 20,
                    };
                    list.ClearDepthStencilView(dsv, clear, 0.5, 0x15, None);
                    list.ClearDepthStencilView(dsv, clear, 0.25, 0x42, Some(&[part]));
                    list.ResourceBarrier(&[transition(
                        &source,
                        D3D12_RESOURCE_STATE_DEPTH_WRITE,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    )]);
                    list.SetComputeRootSignature(&gpu.root);
                    let tex = gpu
                        .copy_objects(list, &source, (w, h), SLOTS - 1)
                        .expect("a copy");
                    let (buffer, fp) = crate::dump::readback(&device, &tex.GetDesc()).unwrap();
                    list.ResourceBarrier(&[transition(
                        &tex,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                    )]);
                    crate::dump::copy_out(list, &tex, &buffer, fp);
                    out = Some((buffer, fp));
                });
                let (buffer, fp) = out.unwrap();
                let got = crate::dump::rows(&buffer, &fp, 1).unwrap();
                assert_eq!(got.len(), (w * h) as usize);
                for (i, &v) in got.iter().enumerate() {
                    let (x, y) = (i as u32 % w, i as u32 / w);
                    let inside = (9..41).contains(&x) && (3..20).contains(&y);
                    assert_eq!(v, if inside { 0x42 } else { 0x15 }, "{x} {y}");
                }
            }
            // A depth without a second plane: nothing, and no failure kept.
            assert!(object_view_format(DXGI_FORMAT_R32_TYPELESS).is_none() && !gpu.objects_failed);
        }
    }
}
