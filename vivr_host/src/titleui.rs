//! The game's interface (HUD, menus, map) for the headset's panel, taken by this DLL itself, so
//! any larp-based runtime works as it is (VODKA, larp, LarpCity): no patch of the runtime.
//!
//! The title draws its whole interface into a target of its own and then blends it over the
//! frame with one triangle: the "interface composite", whose two shaders are the title's own
//! (blake3 of the title's shader containers, the first 16 hex digits: [`COMPOSITE`]). Those
//! hashes belong to the game, not to the runtime, so they hold for every larp-based runtime.
//!
//! On the title's side (the Direct3D 12 the runtime emulates for it):
//!
//! 1. The game's import `d3d12_xs.dll!D3D12XboxCreateDevice` (its slot is fixed in 1.0.2.1) is
//!    taken over the moment the runtime binds it (hook of the program's `VirtualProtect`, which
//!    the runtime calls around each import slot it writes; a polling thread as a fallback).
//! 2. Of the title's device: pipeline creation (the composite pipelines are recognised by their
//!    shaders), command list creation (to reach the lists' method tables) and render target
//!    views (to know a target's resource).
//! 3. Of the title's lists: `SetPipelineState`, `OMSetRenderTargets`, `DrawInstanced`. When a
//!    composite pipeline draws one triangle, the same draw is first made into a texture of
//!    ours, cleared to transparent black: what lands there is the interface alone, with its
//!    coverage in alpha. Then the frame's targets are put back, and the draw into the frame is
//!    made too, unless the panel is in the headset (then the picture goes without the HUD).
//!
//! On the host's side (the real Direct3D 12 device): the clear of our texture carries a colour
//! no title uses ([`MAGIC`]); the hook of `ClearRenderTargetView`, with the views the runtime made
//! on the same thread (`CreateRenderTargetView`), names our texture's host
//! resource. `larpui::latest` hands it to the capture like the one larp's patch hands over.
//!
//! The clear's hook is put in the method table of the runtime's own lists, each table there is
//! ([`HostTables`]): the lists are seen where the runtime makes them, where it sends them to the
//! card and where it opens them again. (Until then the hook was only in the table of a list of
//! ours. With the runtime's `LARP_D3D12_DRED=0` no clear of the runtime's came through it in 600
//! pictures: see [`host_counts`] for what the log says of each step.)
//!
//! (0.5.53) With an output other than 3840x2160 the runtime has the title draw its interface as a
//! *plane* of its own instead (a second set of back buffers, `uiOverlay`): there is no composite,
//! the title gives its `PresentX` two planes and the runtime lays one over the other. So the
//! title's queues are watched too: the interface's plane is the one handed over, as it is (it is
//! the interface alone, premultiplied), and while the panel is in the headset the picture is
//! presented without it. Its host resource is found like our texture's: the title's own clear of
//! the plane is made with [`MAGIC`] and the plane's number.
//!
//! Every step that does not find what it expects leaves the game as it is (the HUD stays in the
//! picture) and says so once in the log. `ui_capture = false` in the settings, or
//! `VIVR_UI_CAPTURE=0` in the environment, turns all of it off.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

use windows::core::{Interface, GUID, HRESULT};
use windows::Win32::Graphics::Direct3D12::{
    ID3D12CommandAllocator, ID3D12Device, ID3D12GraphicsCommandList, ID3D12Resource,
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_RESOURCE_DIMENSION_TEXTURE2D,
};
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::log;

type This = *mut c_void;

/// The import slot (RVA) of `d3d12_xs.dll!D3D12XboxCreateDevice` in the game's 1.0.2.1 executable,
/// read from its import directory.
const IAT_CREATE_DEVICE_1_0_2_1: usize = 0x0679_3c18;

/// The interface composite's shaders (vertex and pixel), as larp names them.
const COMPOSITE: [&str; 2] = ["0602c2384acbb3b2", "a78d088fa55aa495"];

/// The clear colour of our texture: red -0.0, green and blue 0, alpha the smallest denormal.
/// It reads as transparent black; its bits say "ours" to the host's clear hook. (0.5.53) With
/// alpha 2 and up (denormals too): the title's interface plane 0 and up.
const MAGIC: [u32; 4] = [0x8000_0000, 0, 0, 1];

// The title's device: slots of its method table (the console's layout, as larp serves it).
const DEV_CREATE_QUEUE: usize = 8;
const DEV_CREATE_GRAPHICS: usize = 10;
const DEV_CREATE_LIST: usize = 12;
const DEV_CREATE_HEAP: usize = 14;
const DEV_CREATE_RTV: usize = 20;
const DEV_CREATE_COMMITTED: usize = 27;
const DEV_CREATE_QUEUE_X: usize = 48;
const DEV_CREATE_LIST_X: usize = 73;
const DEV_CREATE_STREAM: usize = 86;
// The title's lists (the same in older and newer titles' layouts below slot 59).
const LIST_DRAW: usize = 12;
const LIST_SET_PIPELINE: usize = 25;
const LIST_BARRIER: usize = 26;
const LIST_TARGETS: usize = 50;
const LIST_CLEAR_RTV: usize = 52;
// The title's queues: `PresentX`, two slots later for a title that makes its device as
// `ID3D12Device11` (1.0.2.1 does; the runtime tells the two layouts apart by the same sign).
const QUEUE_PRESENT_X: usize = 30;
const QUEUE_PRESENT_X_NEWER: usize = 32;
// The title's resources and descriptor heaps.
const RES_DESC: usize = 10;
const HEAP_CPU_START: usize = 9;
// The host's (real Direct3D 12) device and lists.
const HOST_CREATE_LIST: usize = 12;
const HOST_CREATE_RTV: usize = 20;
/// `ID3D12Device4::CreateCommandList1` (a list made closed, on no allocator).
const HOST_CREATE_LIST_CLOSED: usize = 51;
const HOST_LIST_RESET: usize = 10;
const HOST_CLEAR_RTV: usize = 48;

const IID_RESOURCE: GUID = GUID::from_u128(0x696442be_a72e_4059_bc79_5b5c98040fad);
/// `ID3D12Device11`.
const IID_DEVICE_NEWER: GUID = GUID::from_u128(0x5405c344_d457_444e_b4dd_2366e45aee39);
const IID_HEAP: GUID = GUID::from_u128(0x8efb471d_616c_4f49_90f7_127bb763fa51);

#[repr(C)]
struct Bytecode {
    code: *const u8,
    size: usize,
}

#[repr(C)]
struct GraphicsHead {
    root: This,
    /// Vertex, pixel, domain, hull, geometry.
    stages: [Bytecode; 5],
}

#[repr(C)]
struct StreamDesc {
    size: usize,
    stream: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ResourceDesc {
    dimension: u32,
    alignment: u64,
    width: u64,
    height: u32,
    depth_or_array_size: u16,
    mip_levels: u16,
    format: u32,
    sample_count: u32,
    sample_quality: u32,
    layout: u32,
    flags: u32,
}

#[repr(C)]
struct HeapProperties {
    kind: u32,
    cpu_pages: u32,
    pool: u32,
    creation_nodes: u32,
    visible_nodes: u32,
}

#[repr(C)]
struct HeapDesc {
    kind: u32,
    count: u32,
    flags: u32,
    nodes: u32,
}

/// `D3D12_RESOURCE_BARRIER`, a transition.
#[repr(C)]
struct Barrier {
    kind: u32,
    flags: u32,
    resource: This,
    subresource: u32,
    before: u32,
    after: u32,
}

/// A plane of the title's `PresentX` (72 bytes): frame token, its resources (the first is shown),
/// the part shown and where (always the whole over the whole), its colour space.
#[repr(C)]
struct Plane {
    token: u64,
    count: u32,
    resources: *const This,
    source: *const c_void,
    placement: *const c_void,
    colour_space: u32,
    rest: [u32; 7],
}
const _: () = assert!(std::mem::size_of::<Plane>() == 72);
/// The colour space of an HDR10 picture: that plane is then the picture, whatever its place.
const COLOUR_SPACE_HDR10: u32 = 12;

const STATE_COMMON: u32 = 0;
const STATE_RENDER_TARGET: u32 = 4;

// --- Switches and counters -------------------------------------------------------------------------

static ON: AtomicBool = AtomicBool::new(false);
static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG_VIRTUAL_PROTECT: AtomicUsize = AtomicUsize::new(0);
static ORIG_CREATE_DEVICE: AtomicUsize = AtomicUsize::new(0);
/// The title's device (for our texture).
static DEVICE: AtomicUsize = AtomicUsize::new(0);
/// Composite pipelines seen (title pipeline objects).
static PIPELINES: [AtomicUsize; 8] = [const { AtomicUsize::new(0) }; 8];
/// Composite draws seen, and of those made into our texture, and of those left out of the picture.
pub(crate) static COMPOSITES: AtomicU64 = AtomicU64::new(0);
static REDIRECTED: AtomicU64 = AtomicU64::new(0);
pub(crate) static LEFT_OUT: AtomicU64 = AtomicU64::new(0);
/// When the panel was last in the headset (GetTickCount64), written by the headset thread.
static SHOWN_MS: AtomicU64 = AtomicU64::new(0);
/// For the log, each step from the title's clear of its plane to the host's resource: the
/// title's clears given our colour; on the host, views made, clears seen, of those the ones with
/// our colour, and of those the ones whose view was not known.
static TITLE_MARKED: AtomicU64 = AtomicU64::new(0);
static HOST_VIEWS_MADE: AtomicU64 = AtomicU64::new(0);
static HOST_CLEARS: AtomicU64 = AtomicU64::new(0);
static HOST_MARKED: AtomicU64 = AtomicU64::new(0);
static HOST_NO_VIEW: AtomicU64 = AtomicU64::new(0);

/// Those counts as the log says them.
fn host_counts() -> String {
    let n = |c: &AtomicU64| c.load(Ordering::Relaxed);
    format!(
        "the game's clears of the plane given our colour: {}; on the host: {} method tables of lists watched, {} views made, {} clears seen, {} of them with our colour, {} of those without a known view",
        n(&TITLE_MARKED),
        HOST_LISTS.count(),
        n(&HOST_VIEWS_MADE),
        n(&HOST_CLEARS),
        n(&HOST_MARKED),
        n(&HOST_NO_VIEW)
    )
}

/// Our texture on the title's side: resource, its view, size and format.
#[derive(Clone, Copy)]
struct Ours {
    resource: usize,
    rtv: u64,
    width: u64,
    height: u32,
    format: u32,
}
static OURS: Mutex<Option<Ours>> = Mutex::new(None);
/// The host resource of our texture (an `ID3D12Resource` this module holds a reference to).
static HOST_TEXTURE: Mutex<Option<ID3D12Resource>> = Mutex::new(None);
static HOST_RAW: AtomicUsize = AtomicUsize::new(0);

/// (0.5.53) The buffers of the title's interface plane, in the order they were first presented.
struct PlaneBuffer {
    /// The title's resource (0: a free place), and the runtime's for it (0: not found yet).
    title: AtomicUsize,
    host: AtomicUsize,
    /// Width (the high half) and height, and the format.
    size: AtomicU64,
    format: AtomicU32,
}
const PLANE_BUFFERS: usize = 4;
static PLANES: [PlaneBuffer; PLANE_BUFFERS] = [const {
    PlaneBuffer {
        title: AtomicUsize::new(0),
        host: AtomicUsize::new(0),
        size: AtomicU64::new(0),
        format: AtomicU32::new(0),
    }
}; PLANE_BUFFERS];
/// The references held to the runtime's resources in [`PLANES`].
static PLANE_HOLDS: Mutex<[Option<ID3D12Resource>; PLANE_BUFFERS]> =
    Mutex::new([const { None }; PLANE_BUFFERS]);
/// The title's views of those buffers: handle, and which buffer.
static PLANE_VIEWS: [(AtomicU64, AtomicUsize); 16] =
    [const { (AtomicU64::new(0), AtomicUsize::new(0)) }; 16];
/// The buffer handed over with the present being made (its place in [`PLANES`] and one; 0: none).
static PLANE_NOW: AtomicUsize = AtomicUsize::new(0);
/// The title's queues have the newer layout.
static NEWER: AtomicBool = AtomicBool::new(false);

/// Title render target views made: handle -> resource.
static VIEWS: Mutex<Option<std::collections::HashMap<u64, usize>>> = Mutex::new(None);

fn said(flag: &AtomicBool) -> bool {
    flag.swap(true, Ordering::Relaxed)
}

pub(crate) fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The panel is in the headset now (from `larpui::mark_shown`).
pub(crate) fn mark_shown() {
    // SAFETY: no arguments.
    SHOWN_MS.store(unsafe { GetTickCount64() }, Ordering::Relaxed);
}

/// The flat screen is in the headset now: the interface belongs in its picture at once.
pub(crate) fn mark_hidden() {
    SHOWN_MS.store(0, Ordering::Relaxed);
}

/// The panel was in the headset in the last second: the interface is left out of the picture.
pub(crate) fn panel_shown() -> bool {
    // SAFETY: no arguments.
    let now = unsafe { GetTickCount64() };
    now.saturating_sub(SHOWN_MS.load(Ordering::Relaxed)) < 1000
}

/// What `larpui::latest` hands over when larp has no block of its own: our texture's host
/// resource, its size and format, and the count of composites made into it.
pub(crate) fn latest() -> Option<(u64, u32, u32, u32, u64)> {
    if let Some(p) = PLANE_NOW
        .load(Ordering::Acquire)
        .checked_sub(1)
        .and_then(|k| PLANES.get(k))
    {
        let size = p.size.load(Ordering::Acquire);
        return Some((
            p.host.load(Ordering::Acquire) as u64,
            (size >> 32) as u32,
            size as u32,
            p.format.load(Ordering::Acquire),
            REDIRECTED.load(Ordering::Acquire),
        ));
    }
    let raw = HOST_RAW.load(Ordering::Acquire);
    if raw == 0 {
        return None;
    }
    let ours = (*OURS.lock().unwrap_or_else(|e| e.into_inner()))?;
    Some((
        raw as u64,
        ours.width as u32,
        ours.height,
        ours.format,
        REDIRECTED.load(Ordering::Acquire),
    ))
}

// --- Patching method tables --------------------------------------------------------------------------

/// Originals of one method slot, by method table (a slot may be in up to four tables: larp's
/// lists come in older/newer and plain/deferred kinds).
struct Slot {
    tables: [AtomicUsize; 4],
    origs: [AtomicUsize; 4],
}

impl Slot {
    const fn new() -> Self {
        Self {
            tables: [const { AtomicUsize::new(0) }; 4],
            origs: [const { AtomicUsize::new(0) }; 4],
        }
    }

    fn original(&self, table: usize) -> usize {
        for i in 0..4 {
            if self.tables[i].load(Ordering::Acquire) == table {
                return self.origs[i].load(Ordering::Acquire);
            }
        }
        // A table not patched by us (cannot happen) still reaches a real method.
        self.origs[0].load(Ordering::Acquire)
    }

    /// Puts `hook` in `slot` of `table`; once per table.
    unsafe fn patch(&self, table: usize, slot: usize, hook: usize, what: &str) -> bool {
        static LOCK: Mutex<()> = Mutex::new(());
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if (0..4).any(|i| self.tables[i].load(Ordering::Acquire) == table) {
            return true;
        }
        let Some(i) = (0..4).find(|&i| self.tables[i].load(Ordering::Acquire) == 0) else {
            log!("ui: {what}: a fifth method table, left alone");
            return false;
        };
        let at = (table as *mut usize).add(slot);
        let current = at.read_volatile();
        if current == hook {
            return true;
        }
        self.origs[i].store(current, Ordering::Release);
        self.tables[i].store(table, Ordering::Release);
        if crate::hooks::write_ptr(at, hook) {
            true
        } else {
            self.tables[i].store(0, Ordering::Release);
            log!("ui: {what}: the method table could not be written");
            false
        }
    }
}

unsafe fn table_of(object: This) -> usize {
    *(object as *const usize)
}

static S_CREATE_GRAPHICS: Slot = Slot::new();
static S_CREATE_LIST: Slot = Slot::new();
static S_CREATE_RTV: Slot = Slot::new();
static S_CREATE_LIST_X: Slot = Slot::new();
static S_CREATE_STREAM: Slot = Slot::new();
static S_CREATE_QUEUE: Slot = Slot::new();
static S_CREATE_QUEUE_X: Slot = Slot::new();
static S_PRESENT_X: Slot = Slot::new();
static S_CLEAR_RTV: Slot = Slot::new();
static S_DRAW: Slot = Slot::new();
static S_SET_PIPELINE: Slot = Slot::new();
static S_TARGETS: Slot = Slot::new();
static S_HOST_CREATE_RTV: Slot = Slot::new();
static S_HOST_CREATE_LIST: Slot = Slot::new();
static S_HOST_CREATE_LIST_CLOSED: Slot = Slot::new();

/// The original of a title method in `slot` of the table `object` has (one we do not hook).
unsafe fn method(object: This, slot: usize) -> usize {
    *((table_of(object) as *const usize).add(slot))
}

// --- Install -------------------------------------------------------------------------------------------

/// From `DllMain`: the hook of the program's `VirtualProtect` (nothing else runs yet).
pub(crate) fn install() {
    let off_env = std::env::var("VIVR_UI_CAPTURE")
        .is_ok_and(|v| matches!(v.trim(), "0" | "no" | "off" | "false"));
    if off_env || !crate::config::get().ui_capture {
        log!("ui: taking the HUD for the panel is off (ui_capture = false or VIVR_UI_CAPTURE=0)");
        return;
    }
    ON.store(true, Ordering::SeqCst);
    // SAFETY: the program's own image, bound before any mod DLL loads.
    match unsafe { crate::hooks::patch_import("kernel32.dll", "VirtualProtect", hook_virtual_protect as *const () as usize) } {
        Some(old) => ORIG_VIRTUAL_PROTECT.store(old, Ordering::SeqCst),
        None => log!("ui: the program does not import VirtualProtect: the game's device is looked for by polling"),
    }
}

/// The game's executable was mapped at `base` (from the loader, before its imports are bound).
pub(crate) fn game_mapped(base: usize) {
    if !enabled() {
        return;
    }
    if GAME_BASE.swap(base, Ordering::SeqCst) == base {
        return;
    }
    log!("ui: game at {base:#x}: waiting for its D3D12XboxCreateDevice import to be bound");
    // Fallback: the slot polled, in case the runtime writes it without VirtualProtect.
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(120) {
            if ORIG_CREATE_DEVICE.load(Ordering::SeqCst) != 0 {
                return;
            }
            // SAFETY: inside the mapped image (as in `take_create_device`).
            let bound = in_program(unsafe {
                ((base + IAT_CREATE_DEVICE_1_0_2_1) as *const usize).read_volatile()
            });
            if bound {
                // (0.5.61) Later than the runtime's writes to the slots around it, in all
                // likelihood: whoever puts the page's protection back first would make the other's
                // write a fault. (The hook above has taken the slot by then, if there is one.)
                std::thread::sleep(std::time::Duration::from_millis(20));
                take_create_device(base);
            }
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        if ORIG_CREATE_DEVICE.load(Ordering::SeqCst) == 0 {
            log!("ui: the game's D3D12XboxCreateDevice import was never bound: the HUD stays in the picture");
        }
    });
}

/// Takes the game's import slot if the runtime has bound it (its value is a function of the
/// program's, not an import name table entry).
fn take_create_device(base: usize) {
    let slot = (base + IAT_CREATE_DEVICE_1_0_2_1) as *mut usize;
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if ORIG_CREATE_DEVICE.load(Ordering::SeqCst) != 0 {
        return;
    }
    // SAFETY: inside the mapped image (the slot's RVA is below its size).
    let current = unsafe { slot.read_volatile() };
    let ours = hook_create_device as *const () as usize;
    if current == ours || !in_program(current) {
        return;
    }
    ORIG_CREATE_DEVICE.store(current, Ordering::SeqCst);
    // SAFETY: as above.
    if unsafe { crate::hooks::write_ptr(slot, ours) } {
        log!("ui: the game's D3D12XboxCreateDevice taken (was {current:#x})");
    } else {
        ORIG_CREATE_DEVICE.store(0, Ordering::SeqCst);
        log!("ui: the game's D3D12XboxCreateDevice slot could not be written: the HUD stays in the picture");
    }
}

/// Whether `address` lies in the program's own image (the runtime's functions do).
fn in_program(address: usize) -> bool {
    static RANGE: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    let (lo, hi) = *RANGE.get_or_init(|| {
        // SAFETY: the program's own headers.
        unsafe {
            let Ok(m) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else {
                return (0, 0);
            };
            let base = m.0 as usize;
            let nt = base + std::ptr::read_unaligned((base + 0x3C) as *const u32) as usize;
            let size = std::ptr::read_unaligned((nt + 24 + 56) as *const u32) as usize;
            (base, base + size)
        }
    });
    address >= lo && address < hi
}

type VirtualProtectFn = unsafe extern "system" fn(*const c_void, usize, u32, *mut u32) -> i32;

unsafe extern "system" fn hook_virtual_protect(
    at: *const c_void,
    size: usize,
    protect: u32,
    old: *mut u32,
) -> i32 {
    let orig: VirtualProtectFn = std::mem::transmute(ORIG_VIRTUAL_PROTECT.load(Ordering::SeqCst));
    let r = orig(at, size, protect, old);
    let base = GAME_BASE.load(Ordering::Relaxed);
    if base != 0
        && at as usize == base + IAT_CREATE_DEVICE_1_0_2_1
        && ORIG_CREATE_DEVICE.load(Ordering::Relaxed) == 0
    {
        // The runtime's second call puts the protection back after writing the slot.
        take_create_device(base);
    }
    r
}

// --- The title's device ------------------------------------------------------------------------------

type CreateDevice =
    unsafe extern "system" fn(*const c_void, *const u32, *const GUID, *mut This) -> HRESULT;

unsafe extern "system" fn hook_create_device(
    adapter: *const c_void,
    params: *const u32,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateDevice = std::mem::transmute(ORIG_CREATE_DEVICE.load(Ordering::SeqCst));
    let hr = orig(adapter, params, iid, out);
    if hr.is_ok() && !out.is_null() && !(*out).is_null() {
        let device = *out;
        // (Never back to false: the runtime does not go back either.)
        if !iid.is_null() && *iid == IID_DEVICE_NEWER {
            NEWER.store(true, Ordering::SeqCst);
        }
        crate::guarded("the title device hook", || on_device(device));
    }
    hr
}

unsafe fn on_device(device: This) {
    if DEVICE.swap(device as usize, Ordering::SeqCst) != 0 {
        return;
    }
    let table = table_of(device);
    let ok = S_CREATE_GRAPHICS.patch(
        table,
        DEV_CREATE_GRAPHICS,
        hook_create_graphics as *const () as usize,
        "CreateGraphicsPipelineState",
    ) & S_CREATE_STREAM.patch(
        table,
        DEV_CREATE_STREAM,
        hook_create_stream as *const () as usize,
        "CreatePipelineState",
    ) & S_CREATE_LIST.patch(
        table,
        DEV_CREATE_LIST,
        hook_create_list as *const () as usize,
        "CreateCommandList",
    ) & S_CREATE_LIST_X.patch(
        table,
        DEV_CREATE_LIST_X,
        hook_create_list_x as *const () as usize,
        "CreateCommandListX",
    ) & S_CREATE_RTV.patch(
        table,
        DEV_CREATE_RTV,
        hook_create_rtv as *const () as usize,
        "CreateRenderTargetView",
    );
    // (0.5.53) For the interface as a plane. Without them the composite is still taken.
    let planes = S_CREATE_QUEUE.patch(
        table,
        DEV_CREATE_QUEUE,
        hook_create_queue as *const () as usize,
        "CreateCommandQueue",
    ) & S_CREATE_QUEUE_X.patch(
        table,
        DEV_CREATE_QUEUE_X,
        hook_create_queue_x as *const () as usize,
        "CreateCommandQueueX",
    );
    if !planes {
        log!("ui: the game's queues are not watched: with an output other than 3840x2160 the HUD stays in the picture");
    }
    log!(
        "ui: the game's device {:#x}: {}",
        device as usize,
        if ok {
            "watched for the HUD composite"
        } else {
            "NOT all hooks in place (the HUD may stay in the picture)"
        }
    );
}

fn hash16(code: &Bytecode) -> Option<[u8; 16]> {
    if code.code.is_null() || code.size == 0 || code.size > (64 << 20) {
        return None;
    }
    // SAFETY: the title passes `size` bytes of shader code.
    let bytes = unsafe { std::slice::from_raw_parts(code.code, code.size) };
    let hex = blake3::hash(bytes).to_hex();
    let mut out = [0u8; 16];
    out.copy_from_slice(&hex.as_bytes()[..16]);
    Some(out)
}

fn is_composite_set(hashes: &[[u8; 16]]) -> bool {
    COMPOSITE
        .iter()
        .all(|c| hashes.iter().any(|h| h == c.as_bytes()))
}

fn note_pipeline(pipeline: This) {
    for p in &PIPELINES {
        if p.compare_exchange(0, pipeline as usize, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !said(&SAID) {
                log!(
                    "ui: the game made its HUD composite pipeline ({:#x})",
                    pipeline as usize
                );
            }
            return;
        }
    }
}

fn is_composite(pipeline: This) -> bool {
    !pipeline.is_null()
        && PIPELINES
            .iter()
            .any(|p| p.load(Ordering::Relaxed) == pipeline as usize)
}

type CreateGraphics =
    unsafe extern "system" fn(This, *const GraphicsHead, *const GUID, *mut This) -> HRESULT;

unsafe extern "system" fn hook_create_graphics(
    this: This,
    desc: *const GraphicsHead,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateGraphics = std::mem::transmute(S_CREATE_GRAPHICS.original(table_of(this)));
    let hr = orig(this, desc, iid, out);
    if hr.is_ok() && !desc.is_null() && !out.is_null() && !(*out).is_null() {
        let hashes: Vec<[u8; 16]> = (*desc).stages.iter().filter_map(hash16).collect();
        if is_composite_set(&hashes) {
            note_pipeline(*out);
        }
    }
    hr
}

/// A stream subobject's size (type included) and whether it is a shader (as larp reads them).
fn subobject(kind: u32) -> Option<(usize, bool)> {
    Some(match kind {
        1..=6 | 23 | 24 => (24, true),
        0 | 17 => (16, false),
        12 | 19 => (24, false),
        7 | 15 => (40, false),
        8 => (336, false),
        10 => (48, false),
        11 => (56, false),
        21 => (64, false),
        22 => (32, false),
        9 | 13 | 14 | 16 | 18 | 20 => (8, false),
        _ => return None,
    })
}

type CreateStream =
    unsafe extern "system" fn(This, *const StreamDesc, *const GUID, *mut This) -> HRESULT;

unsafe extern "system" fn hook_create_stream(
    this: This,
    desc: *const StreamDesc,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateStream = std::mem::transmute(S_CREATE_STREAM.original(table_of(this)));
    let hr = orig(this, desc, iid, out);
    if hr.is_ok()
        && !desc.is_null()
        && !(*desc).stream.is_null()
        && !out.is_null()
        && !(*out).is_null()
    {
        let d = &*desc;
        let mut hashes = Vec::new();
        let mut at = 0usize;
        while at + 8 <= d.size {
            let kind = d.stream.add(at).cast::<u32>().read_unaligned();
            let Some((size, shader)) = subobject(kind) else {
                break;
            };
            if shader {
                let code = d.stream.add(at + 8).cast::<Bytecode>().read_unaligned();
                hashes.extend(hash16(&code));
            }
            at += size;
        }
        if is_composite_set(&hashes) {
            note_pipeline(*out);
        }
    }
    hr
}

type CreateList =
    unsafe extern "system" fn(This, u32, u32, This, This, *const GUID, *mut This) -> HRESULT;
type CreateListX =
    unsafe extern "system" fn(This, *const c_void, This, This, *const GUID, *mut This) -> HRESULT;

unsafe extern "system" fn hook_create_list(
    this: This,
    nodes: u32,
    kind: u32,
    allocator: This,
    pipeline: This,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateList = std::mem::transmute(S_CREATE_LIST.original(table_of(this)));
    let hr = orig(this, nodes, kind, allocator, pipeline, iid, out);
    if hr.is_ok() && !out.is_null() && !(*out).is_null() {
        on_list(*out);
    }
    hr
}

unsafe extern "system" fn hook_create_list_x(
    this: This,
    desc: *const c_void,
    allocator: This,
    pipeline: This,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateListX = std::mem::transmute(S_CREATE_LIST_X.original(table_of(this)));
    let hr = orig(this, desc, allocator, pipeline, iid, out);
    if hr.is_ok() && !out.is_null() && !(*out).is_null() {
        on_list(*out);
    }
    hr
}

unsafe fn on_list(list: This) {
    let table = table_of(list);
    S_DRAW.patch(
        table,
        LIST_DRAW,
        hook_draw as *const () as usize,
        "DrawInstanced",
    );
    S_SET_PIPELINE.patch(
        table,
        LIST_SET_PIPELINE,
        hook_set_pipeline as *const () as usize,
        "SetPipelineState",
    );
    S_TARGETS.patch(
        table,
        LIST_TARGETS,
        hook_targets as *const () as usize,
        "OMSetRenderTargets",
    );
    S_CLEAR_RTV.patch(
        table,
        LIST_CLEAR_RTV,
        hook_clear_rtv as *const () as usize,
        "ClearRenderTargetView",
    );
}

type CreateQueue =
    unsafe extern "system" fn(This, *const c_void, *const GUID, *mut This) -> HRESULT;

unsafe extern "system" fn hook_create_queue(
    this: This,
    desc: *const c_void,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateQueue = std::mem::transmute(S_CREATE_QUEUE.original(table_of(this)));
    let hr = orig(this, desc, iid, out);
    if hr.is_ok() && !out.is_null() && !(*out).is_null() {
        on_queue(*out);
    }
    hr
}

unsafe extern "system" fn hook_create_queue_x(
    this: This,
    desc: *const c_void,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: CreateQueue = std::mem::transmute(S_CREATE_QUEUE_X.original(table_of(this)));
    let hr = orig(this, desc, iid, out);
    if hr.is_ok() && !out.is_null() && !(*out).is_null() {
        on_queue(*out);
    }
    hr
}

unsafe fn on_queue(queue: This) {
    let slot = if NEWER.load(Ordering::SeqCst) {
        QUEUE_PRESENT_X_NEWER
    } else {
        QUEUE_PRESENT_X
    };
    let current = method(queue, slot);
    if current == hook_present as *const () as usize {
        return;
    }
    if !in_program(current) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !said(&SAID) {
            log!("ui: the game's queue has something unknown for PresentX ({current:#x}): left alone");
        }
        return;
    }
    S_PRESENT_X.patch(
        table_of(queue),
        slot,
        hook_present as *const () as usize,
        "PresentX",
    );
}

type CreateRtv = unsafe extern "system" fn(This, This, *const c_void, u64);

unsafe extern "system" fn hook_create_rtv(
    this: This,
    resource: This,
    desc: *const c_void,
    handle: u64,
) {
    let orig: CreateRtv = std::mem::transmute(S_CREATE_RTV.original(table_of(this)));
    orig(this, resource, desc, handle);
    if handle != 0 {
        VIEWS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Default::default)
            .insert(handle, resource as usize);
        note_plane_view(handle, plane_of(resource as usize));
    }
}

fn view_resource(handle: u64) -> Option<usize> {
    VIEWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .get(&handle)
        .copied()
        .filter(|&r| r != 0)
}

// --- The title's lists ----------------------------------------------------------------------------------

/// The render targets a list set last, as the title passed them.
#[derive(Clone, Copy)]
struct Targets {
    count: u32,
    handles: [u64; 8],
    one_range: i32,
    depth: Option<u64>,
}

thread_local! {
    /// Lists recorded on this thread whose pipeline now is a composite one.
    static COMPOSITE_LISTS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// The targets of the lists recorded on this thread.
    static TARGETS: RefCell<Vec<(usize, Targets)>> = const { RefCell::new(Vec::new()) };
    static IN_REDIRECT: Cell<bool> = const { Cell::new(false) };
}

type SetPipeline = unsafe extern "system" fn(This, This);
type SetTargets = unsafe extern "system" fn(This, u32, *const u64, i32, *const u64);
type Draw = unsafe extern "system" fn(This, u32, u32, u32, u32);
type ClearRtv = unsafe extern "system" fn(This, u64, *const f32, u32, *const c_void);
type BarrierFn = unsafe extern "system" fn(This, u32, *const Barrier) -> u32;

unsafe extern "system" fn hook_set_pipeline(this: This, pipeline: This) {
    let orig: SetPipeline = std::mem::transmute(S_SET_PIPELINE.original(table_of(this)));
    orig(this, pipeline);
    let composite = is_composite(pipeline);
    COMPOSITE_LISTS.with_borrow_mut(|v| {
        if composite {
            if !v.contains(&(this as usize)) {
                v.push(this as usize);
            }
        } else if !v.is_empty() {
            v.retain(|&l| l != this as usize);
        }
    });
}

unsafe extern "system" fn hook_targets(
    this: This,
    count: u32,
    handles: *const u64,
    one_range: i32,
    depth: *const u64,
) {
    let orig: SetTargets = std::mem::transmute(S_TARGETS.original(table_of(this)));
    orig(this, count, handles, one_range, depth);
    if IN_REDIRECT.get() {
        return;
    }
    let mut t = Targets {
        count: count.min(8),
        handles: [0; 8],
        one_range,
        depth: (!depth.is_null()).then(|| *depth),
    };
    if !handles.is_null() {
        let n = if one_range != 0 { 1 } else { t.count as usize };
        for i in 0..n {
            t.handles[i] = *handles.add(i);
        }
    }
    TARGETS.with_borrow_mut(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.0 == this as usize) {
            e.1 = t;
        } else {
            if v.len() >= 64 {
                v.remove(0);
            }
            v.push((this as usize, t));
        }
    });
}

unsafe extern "system" fn hook_draw(
    this: This,
    vertices: u32,
    instances: u32,
    first: u32,
    first_instance: u32,
) {
    let orig: Draw = std::mem::transmute(S_DRAW.original(table_of(this)));
    if vertices == 3
        && instances == 1
        && !IN_REDIRECT.get()
        && COMPOSITE_LISTS.with_borrow(|v| v.contains(&(this as usize)))
    {
        COMPOSITES.fetch_add(1, Ordering::Relaxed);
        let targets = TARGETS.with_borrow(|v| v.iter().find(|e| e.0 == this as usize).map(|e| e.1));
        IN_REDIRECT.set(true);
        let mut leave_out = false;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if let Some(t) = targets {
                if redirect(this, &t, orig, first, first_instance) {
                    leave_out = panel_shown() && crate::config::get().ui_panel;
                }
            } else {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !said(&SAID) {
                    log!("ui: a HUD composite on a list whose targets were set on another thread: left as it is");
                }
            }
        }));
        IN_REDIRECT.set(false);
        if r.is_err() {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !said(&SAID) {
                log!("ui: PANIC while taking the HUD: the HUD stays in the picture");
            }
            ON.store(false, Ordering::SeqCst);
        }
        if leave_out {
            LEFT_OUT.fetch_add(1, Ordering::Relaxed);
            return;
        }
    }
    orig(this, vertices, instances, first, first_instance);
}

/// The composite drawn into our texture; the list's targets put back. Whether it was.
unsafe fn redirect(list: This, t: &Targets, draw: Draw, first: u32, first_instance: u32) -> bool {
    if !enabled() || t.count != 1 {
        return false;
    }
    let Some(target) = view_resource(t.handles[0]) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !said(&SAID) {
            log!("ui: the HUD composite's target view was not seen made: left as it is");
        }
        return false;
    };
    let Some(ours) = ensure_ours(target as This) else {
        return false;
    };
    let barrier: BarrierFn = std::mem::transmute(method(list, LIST_BARRIER));
    let targets: SetTargets = std::mem::transmute(S_TARGETS.original(table_of(list)));
    let clear: ClearRtv = std::mem::transmute(method(list, LIST_CLEAR_RTV));
    let to_target = Barrier {
        kind: 0,
        flags: 0,
        resource: ours.resource as This,
        subresource: u32::MAX,
        before: STATE_COMMON,
        after: STATE_RENDER_TARGET,
    };
    barrier(list, 1, &to_target);
    targets(list, 1, &ours.rtv, 1, std::ptr::null());
    let magic = MAGIC.map(f32::from_bits);
    clear(list, ours.rtv, magic.as_ptr(), 0, std::ptr::null());
    draw(list, 3, 1, first, first_instance);
    let back = Barrier {
        kind: 0,
        flags: 0,
        resource: ours.resource as This,
        subresource: u32::MAX,
        before: STATE_RENDER_TARGET,
        after: STATE_COMMON,
    };
    barrier(list, 1, &back);
    let depth = t.depth;
    targets(
        list,
        t.count,
        t.handles.as_ptr(),
        t.one_range,
        depth.as_ref().map_or(std::ptr::null(), |d| d as *const u64),
    );
    let n = REDIRECTED.fetch_add(1, Ordering::AcqRel) + 1;
    if n == 1 {
        log!(
            "ui: the first HUD composite was drawn into our texture ({}x{}, format {})",
            ours.width,
            ours.height,
            ours.format
        );
    }
    true
}

// --- The interface as a plane of the present (0.5.53) ---------------------------------------------------

/// Which of the interface plane's buffers a title resource is.
fn plane_of(resource: usize) -> Option<usize> {
    if resource == 0 {
        return None;
    }
    PLANES
        .iter()
        .position(|p| p.title.load(Ordering::Acquire) == resource)
}

/// Which of the interface plane's buffers a title view shows.
fn plane_of_view(handle: u64) -> Option<usize> {
    PLANE_VIEWS
        .iter()
        .find(|v| v.0.load(Ordering::Acquire) == handle)
        .map(|v| v.1.load(Ordering::Relaxed))
}

/// View `handle` was made, of the interface plane's buffer `of` or of something else.
fn note_plane_view(handle: u64, of: Option<usize>) {
    let find = || {
        PLANE_VIEWS
            .iter()
            .find(|v| v.0.load(Ordering::Acquire) == handle)
    };
    // The usual view, of something else and never the plane's: no lock.
    if of.is_none() && find().is_none() {
        return;
    }
    // One writer at a time: the title makes views on several threads.
    static WRITING: Mutex<()> = Mutex::new(());
    let _g = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let known = find();
    match (known, of) {
        (Some(v), Some(k)) => v.1.store(k, Ordering::Release),
        (Some(v), None) => v.0.store(0, Ordering::Release),
        (None, Some(k)) => {
            if let Some(v) = PLANE_VIEWS
                .iter()
                .find(|v| v.0.load(Ordering::Acquire) == 0)
            {
                v.1.store(k, Ordering::Relaxed);
                v.0.store(handle, Ordering::Release);
            }
        }
        (None, None) => {}
    }
}

/// A buffer of the interface plane seen for the first time: its place in [`PLANES`].
unsafe fn new_plane(resource: This) -> Option<usize> {
    let k = PLANES
        .iter()
        .position(|p| p.title.load(Ordering::Acquire) == 0)?;
    let res_desc: ResDescFn = std::mem::transmute(method(resource, RES_DESC));
    let mut d = ResourceDesc::default();
    res_desc(resource, &mut d);
    let p = &PLANES[k];
    p.size.store(
        (d.width & 0xFFFF_FFFF) << 32 | u64::from(d.height),
        Ordering::Release,
    );
    p.format.store(d.format, Ordering::Release);
    p.title.store(resource as usize, Ordering::Release);
    let mut views = 0;
    {
        let made = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
        for (handle, _) in made
            .iter()
            .flatten()
            .filter(|(_, r)| **r == resource as usize)
        {
            note_plane_view(*handle, Some(k));
            views += 1;
        }
    }
    log!(
        "ui: the game presents its HUD as a plane of its own: buffer {k}, {}x{}, format {}, {views} views of it",
        d.width,
        d.height,
        d.format
    );
    Some(k)
}

/// The present's planes: the interface's is handed over. Which plane is the picture, when the
/// interface is to be left out of it.
unsafe fn take_plane(planes: &[Plane]) -> Option<usize> {
    PLANE_NOW.store(0, Ordering::Release);
    if !enabled() || planes.len() != 2 {
        return None;
    }
    let shown = |p: &Plane| p.count > 0 && !p.resources.is_null() && !(*p.resources).is_null();
    if !planes.iter().all(shown) {
        return None;
    }
    let picture = planes
        .iter()
        .position(|p| p.colour_space == COLOUR_SPACE_HDR10)
        .unwrap_or(0);
    let resource = *planes[1 - picture].resources;
    COMPOSITES.fetch_add(1, Ordering::Relaxed);
    let k = plane_of(resource as usize).or_else(|| new_plane(resource))?;
    // All of its buffers or none: with only one of them the HUD would blink in the picture.
    if PLANES
        .iter()
        .any(|p| p.title.load(Ordering::Acquire) != 0 && p.host.load(Ordering::Acquire) == 0)
    {
        static TRIES: AtomicU32 = AtomicU32::new(0);
        if TRIES.fetch_add(1, Ordering::Relaxed) == 600 {
            log!(
                "ui: 600 pictures and the HUD plane's buffers are not all found on the host: the HUD stays in the picture ({})",
                host_counts()
            );
        }
        return None;
    }
    let n = REDIRECTED.fetch_add(1, Ordering::AcqRel) + 1;
    PLANE_NOW.store(k + 1, Ordering::Release);
    if n == 1 {
        log!("ui: the first HUD plane was handed over");
    }
    (panel_shown() && crate::config::get().ui_panel).then_some(picture)
}

type PresentX = unsafe extern "system" fn(This, u32, *const Plane, *const c_void) -> HRESULT;

unsafe extern "system" fn hook_present(
    this: This,
    count: u32,
    planes: *const Plane,
    parameters: *const c_void,
) -> HRESULT {
    let orig: PresentX = std::mem::transmute(S_PRESENT_X.original(table_of(this)));
    if count > 0 && count <= 8 && !planes.is_null() {
        let all = std::slice::from_raw_parts(planes, count as usize);
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| take_plane(all))) {
            Ok(Some(picture)) => {
                LEFT_OUT.fetch_add(1, Ordering::Relaxed);
                return orig(this, 1, planes.add(picture), parameters);
            }
            Ok(None) => {}
            Err(_) => {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !said(&SAID) {
                    log!("ui: PANIC while taking the HUD plane: the HUD stays in the picture");
                }
                PLANE_NOW.store(0, Ordering::Release);
                ON.store(false, Ordering::SeqCst);
            }
        }
    }
    orig(this, count, planes, parameters)
}

/// The title clears its interface plane: with our colour, for the host's side to know it.
unsafe extern "system" fn hook_clear_rtv(
    this: This,
    handle: u64,
    color: *const f32,
    count: u32,
    rects: *const c_void,
) {
    let orig: ClearRtv = std::mem::transmute(S_CLEAR_RTV.original(table_of(this)));
    if handle != 0 && !color.is_null() && (count == 0 || rects.is_null()) {
        if let Some(k) = plane_of_view(handle) {
            TITLE_MARKED.fetch_add(1, Ordering::Relaxed);
            let mut magic = MAGIC;
            magic[3] += 1 + k as u32;
            let magic = magic.map(f32::from_bits);
            orig(this, handle, magic.as_ptr(), 0, std::ptr::null());
            if std::slice::from_raw_parts(color, 4)
                .iter()
                .all(|&c| c == 0.0)
            {
                return;
            }
        }
    }
    orig(this, handle, color, count, rects);
}

/// The runtime's resource of the interface plane's buffer `k`, named by its clear.
unsafe fn plane_found(k: usize, resource: usize) {
    let p = &PLANES[k];
    if p.host.load(Ordering::Acquire) == resource {
        return;
    }
    if let Some(r) = ID3D12Resource::from_raw_borrowed(&(resource as *mut c_void)) {
        PLANE_HOLDS.lock().unwrap_or_else(|e| e.into_inner())[k] = Some(r.clone());
        p.host.store(resource, Ordering::Release);
        log!(
            "ui: the HUD plane's buffer {k} found on the host ({resource:#x}): the HUD goes to the panel ({})",
            host_counts()
        );
    }
}

/// Whether `resource`, which a view made on another thread names for the clear `of` (as
/// [`magic_of`] gives it), is a texture as large as what that clear is of: the plane's buffer, or
/// our texture. One that is not is not taken. The one taken already needs no look.
unsafe fn as_large(of: usize, resource: usize) -> bool {
    let (taken, size) = match of.checked_sub(1) {
        Some(k) => {
            let Some(p) = PLANES.get(k) else {
                return false;
            };
            (
                p.host.load(Ordering::Acquire),
                p.size.load(Ordering::Acquire),
            )
        }
        None => {
            let taken = HOST_RAW.load(Ordering::Acquire);
            if taken == resource {
                return true;
            }
            let Some(ours) = *OURS.lock().unwrap_or_else(|e| e.into_inner()) else {
                return false;
            };
            (taken, (ours.width << 32) | u64::from(ours.height))
        }
    };
    if taken == resource {
        return true;
    }
    let raw = resource as *mut c_void;
    let Some(r) = ID3D12Resource::from_raw_borrowed(&raw) else {
        return false;
    };
    let d = r.GetDesc();
    let fits = size != 0
        && d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && d.Width == (size >> 32)
        && u64::from(d.Height) == (size & 0xffff_ffff);
    if !fits {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !said(&SAID) {
            log!(
                "ui: a clear of the HUD's names, by a view made on another thread, a resource of {}x{} where the HUD's is {}x{}: not taken",
                d.Width,
                d.Height,
                size >> 32,
                size & 0xffff_ffff
            );
        }
    }
    fits
}

/// The runtime's resource of our own texture, named by its clear.
unsafe fn ours_found(resource: usize) {
    if HOST_RAW.load(Ordering::Acquire) == resource {
        return;
    }
    if let Some(r) = ID3D12Resource::from_raw_borrowed(&(resource as *mut c_void)) {
        *HOST_TEXTURE.lock().unwrap_or_else(|e| e.into_inner()) = Some(r.clone());
        HOST_RAW.store(resource, Ordering::Release);
        log!("ui: our HUD texture found on the host ({resource:#x}): the HUD goes to the panel");
    }
}

/// Whose clear a colour is: `Some(0)` our texture's, `Some(1 + k)` the interface plane's buffer `k`.
fn magic_of(color: [u32; 4]) -> Option<usize> {
    let of = (color[3] as usize).checked_sub(MAGIC[3] as usize)?;
    (color[..3] == MAGIC[..3] && of <= PLANE_BUFFERS).then_some(of)
}

type ResDescFn = unsafe extern "system" fn(This, *mut ResourceDesc);
type CreateCommitted = unsafe extern "system" fn(
    This,
    *const HeapProperties,
    u32,
    *const ResourceDesc,
    u32,
    *const c_void,
    *const GUID,
    *mut This,
) -> HRESULT;
type CreateHeap =
    unsafe extern "system" fn(This, *const HeapDesc, *const GUID, *mut This) -> HRESULT;
type HeapStart = unsafe extern "system" fn(This) -> u64;

/// Our texture, the composite target's size and format, made on the title's device.
unsafe fn ensure_ours(target: This) -> Option<Ours> {
    let res_desc: ResDescFn = std::mem::transmute(method(target, RES_DESC));
    let mut d = ResourceDesc::default();
    res_desc(target, &mut d);
    let mut guard = OURS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(o) = *guard {
        if o.width == d.width && o.height == d.height && o.format == d.format {
            return Some(o);
        }
    }
    static FAILED: AtomicU32 = AtomicU32::new(0);
    if FAILED.load(Ordering::Relaxed) >= 3 {
        return None;
    }
    let device = DEVICE.load(Ordering::SeqCst) as This;
    if device.is_null() || d.dimension != 3 || d.width == 0 || d.height == 0 {
        return None;
    }
    let create: CreateCommitted = std::mem::transmute(method(device, DEV_CREATE_COMMITTED));
    let heap = HeapProperties {
        kind: 1,
        cpu_pages: 0,
        pool: 0,
        creation_nodes: 0,
        visible_nodes: 0,
    };
    let desc = ResourceDesc {
        dimension: 3,
        alignment: 0,
        width: d.width,
        height: d.height,
        depth_or_array_size: 1,
        mip_levels: 1,
        format: d.format,
        sample_count: 1,
        sample_quality: 0,
        layout: 0,
        flags: 1, // ALLOW_RENDER_TARGET
    };
    let mut resource: This = std::ptr::null_mut();
    let hr = create(
        device,
        &heap,
        0,
        &desc,
        STATE_COMMON,
        std::ptr::null(),
        &IID_RESOURCE,
        &mut resource,
    );
    if hr.is_err() || resource.is_null() {
        FAILED.fetch_add(1, Ordering::Relaxed);
        log!("ui: our HUD texture could not be made on the game's device ({:#x}): the HUD stays in the picture", hr.0);
        return None;
    }
    let make_heap: CreateHeap = std::mem::transmute(method(device, DEV_CREATE_HEAP));
    let hd = HeapDesc {
        kind: 2,
        count: 1,
        flags: 0,
        nodes: 0,
    }; // RTV
    let mut rtv_heap: This = std::ptr::null_mut();
    let hr = make_heap(device, &hd, &IID_HEAP, &mut rtv_heap);
    if hr.is_err() || rtv_heap.is_null() {
        FAILED.fetch_add(1, Ordering::Relaxed);
        log!(
            "ui: no view heap for our HUD texture ({:#x}): the HUD stays in the picture",
            hr.0
        );
        return None;
    }
    let start: HeapStart = std::mem::transmute(method(rtv_heap, HEAP_CPU_START));
    let rtv = start(rtv_heap);
    let make_view: CreateRtv = std::mem::transmute(method(device, DEV_CREATE_RTV));
    make_view(device, resource, std::ptr::null(), rtv);
    // A texture made again (size or format changed): the host learns the new one at its clear.
    // The old one is kept (a few MB) rather than released while lists may still use it.
    HOST_RAW.store(0, Ordering::Release);
    let o = Ours {
        resource: resource as usize,
        rtv,
        width: d.width,
        height: d.height,
        format: d.format,
    };
    *guard = Some(o);
    log!(
        "ui: our HUD texture made: {}x{}, format {}",
        d.width,
        d.height,
        d.format
    );
    Some(o)
}

// --- The host's device ----------------------------------------------------------------------------------

/// Views remembered per thread: more than the runtime keeps for one (64, and 8 for passing use).
const HOST_VIEWS: usize = 128;

/// The render target views the runtime made on a thread: handle and resource, and the next place.
/// (0.5.53) All of them, not only the last: the runtime makes a view once and uses it again, so
/// the clear that names a resource may come long after its view was made.
struct HostViews {
    made: [(usize, usize); HOST_VIEWS],
    next: usize,
}

impl HostViews {
    const fn new() -> Self {
        Self {
            made: [(0, 0); HOST_VIEWS],
            next: 0,
        }
    }

    /// A view made at `handle`, over whatever was there.
    fn note(&mut self, handle: usize, resource: usize) {
        if let Some(v) = self.made.iter_mut().find(|v| v.0 == handle) {
            v.1 = resource;
            return;
        }
        self.made[self.next] = (handle, resource);
        self.next = (self.next + 1) % HOST_VIEWS;
    }

    /// The resource the view at `handle` shows (`None`: not made on this thread, or of nothing).
    fn resource(&self, handle: usize) -> Option<usize> {
        self.made
            .iter()
            .find(|v| v.0 == handle && v.1 != 0)
            .map(|v| v.1)
    }
}

thread_local! {
    static VIEWS_MADE: RefCell<HostViews> = const { RefCell::new(HostViews::new()) };
}

/// How many views [`AllViews`] knows, and how many places it looks at for one.
const ALL_VIEWS: usize = 8192;
const ALL_VIEWS_TRIES: usize = 32;

/// The host's render target views of every thread: handle and resource. For a clear that comes
/// on another thread than the one that made its view (a list one thread began and another goes
/// on in), and for a view made long ago on a thread that has made many since. A handle is the
/// address of a place in a heap, so no two threads' views share one; a place written again
/// (another view made there) takes the new resource. Never locked: the places are claimed with
/// one compare-and-swap, and a table that is full only forgets (the clear is then not known,
/// and nothing is handed over). (The runtime has 72 places for each of its threads.)
struct AllViews {
    made: [(AtomicUsize, AtomicUsize); ALL_VIEWS],
}

impl AllViews {
    const fn new() -> Self {
        Self {
            made: [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; ALL_VIEWS],
        }
    }

    /// Where a handle is looked for first (handles are some tens of bytes apart).
    fn first(handle: usize) -> usize {
        ((handle as u64 >> 3).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as usize % ALL_VIEWS
    }

    /// A view made at `handle`, over whatever was there.
    fn note(&self, handle: usize, resource: usize) {
        if handle == 0 {
            return;
        }
        let first = Self::first(handle);
        for i in 0..ALL_VIEWS_TRIES {
            let v = &self.made[(first + i) % ALL_VIEWS];
            let at = v.0.load(Ordering::Acquire);
            let mine = at == handle
                || (at == 0
                    && match v
                        .0
                        .compare_exchange(0, handle, Ordering::AcqRel, Ordering::Acquire)
                    {
                        Ok(_) => true,
                        Err(now) => now == handle,
                    });
            if mine {
                v.1.store(resource, Ordering::Release);
                return;
            }
        }
    }

    /// The resource the view at `handle` shows (`None`: not known, or of nothing).
    fn resource(&self, handle: usize) -> Option<usize> {
        if handle == 0 {
            return None;
        }
        let first = Self::first(handle);
        for i in 0..ALL_VIEWS_TRIES {
            let v = &self.made[(first + i) % ALL_VIEWS];
            match v.0.load(Ordering::Acquire) {
                0 => return None,
                at if at == handle => return Some(v.1.load(Ordering::Acquire)).filter(|r| *r != 0),
                _ => {}
            }
        }
        None
    }
}

static ALL_VIEWS_MADE: AllViews = AllViews::new();

/// How many method tables [`HostTables`] keeps (two or three are expected).
const HOST_TABLES: usize = 64;

/// The method tables of the host's command lists with our hooks in them, and what was there
/// before: `ClearRenderTargetView` (to see the clear that names a resource) and `Reset` (to see
/// the table a list has once it is open again). Direct3D 12 does not promise one table for all
/// lists, and the table of a list of ours was not the runtime's lists' in every run. Read with
/// no lock (the hooks are on the runtime's recording threads); written under one, a few times in
/// a run.
struct HostTables {
    tables: [AtomicUsize; HOST_TABLES],
    clears: [AtomicUsize; HOST_TABLES],
    resets: [AtomicUsize; HOST_TABLES],
    /// Tables looked at that are no graphics list's, or came when there was no room: not again.
    passed: [AtomicUsize; HOST_TABLES],
    writing: Mutex<()>,
}

impl HostTables {
    const fn new() -> Self {
        Self {
            tables: [const { AtomicUsize::new(0) }; HOST_TABLES],
            clears: [const { AtomicUsize::new(0) }; HOST_TABLES],
            resets: [const { AtomicUsize::new(0) }; HOST_TABLES],
            passed: [const { AtomicUsize::new(0) }; HOST_TABLES],
            writing: Mutex::new(()),
        }
    }

    /// The place of `table` (they are filled in order: the first empty one ends the search).
    fn place(&self, table: usize) -> Option<usize> {
        for (i, t) in self.tables.iter().enumerate() {
            match t.load(Ordering::Acquire) {
                0 => return None,
                at if at == table => return Some(i),
                _ => {}
            }
        }
        None
    }

    fn count(&self) -> usize {
        self.tables
            .iter()
            .take_while(|t| t.load(Ordering::Acquire) != 0)
            .count()
    }

    /// Whether `table` needs no more looking at: ours are in it, or it was passed by.
    fn seen(&self, table: usize) -> bool {
        self.place(table).is_some()
            || self
                .passed
                .iter()
                .map(|t| t.load(Ordering::Acquire))
                .take_while(|t| *t != 0)
                .any(|t| t == table)
    }

    /// Not to be looked at again (when there is room to remember it).
    fn pass(&self, table: usize) {
        let _g = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let free = self.passed.iter().find(|t| {
            let now = t.load(Ordering::Acquire);
            now == 0 || now == table
        });
        if let Some(free) = free {
            free.store(table, Ordering::Release);
        }
    }

    /// What was in the clear's (or the reset's) slot of `table` before our hook (0: not ours).
    fn original(&self, table: usize, reset: bool) -> usize {
        let of = if reset { &self.resets } else { &self.clears };
        match self.place(table) {
            Some(i) => of[i].load(Ordering::Acquire),
            // (Cannot happen: a call comes through our hook only from a table it is in.)
            None => of[0].load(Ordering::Acquire),
        }
    }

    /// Puts our hooks in `table`, a graphics command list's, once. Whether it is watched now.
    ///
    /// # Safety
    /// `table` is the method table of a live `ID3D12GraphicsCommandList`.
    unsafe fn watch(&self, table: usize, clear: usize, reset: usize, seen: &str) -> bool {
        if table == 0 {
            return false;
        }
        if self.place(table).is_some() {
            return true;
        }
        let _g = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        if self.place(table).is_some() {
            return true;
        }
        let n = self.count();
        if n >= HOST_TABLES {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !said(&SAID) {
                log!("ui: the host's lists have more than {HOST_TABLES} method tables: the rest are not watched");
            }
            return false;
        }
        let at = table as *mut usize;
        let (was_clear, was_reset) = (
            at.add(HOST_CLEAR_RTV).read_volatile(),
            at.add(HOST_LIST_RESET).read_volatile(),
        );
        // (Ours already, by a way this table does not know of: cannot happen; left alone.)
        if was_clear == clear || was_reset == reset || was_clear == 0 || was_reset == 0 {
            return false;
        }
        // The originals first, then the table's address (a call through the hook finds them),
        // then the hooks.
        self.clears[n].store(was_clear, Ordering::Release);
        self.resets[n].store(was_reset, Ordering::Release);
        self.tables[n].store(table, Ordering::Release);
        let ok = crate::hooks::write_ptr(at.add(HOST_CLEAR_RTV), clear);
        let ok2 = ok && crate::hooks::write_ptr(at.add(HOST_LIST_RESET), reset);
        if n < 8 || !ok {
            log!(
                "ui: the host's lists: method table {table:#x} ({seen}), number {}: its clears are watched: {}",
                n + 1,
                if ok && ok2 {
                    "yes"
                } else if ok {
                    "yes, but not its resets"
                } else {
                    "NO (the table could not be written)"
                }
            );
        }
        ok
    }
}

static HOST_LISTS: HostTables = HostTables::new();

/// A host object that may be a command list (as the device made it, or as it goes to the card):
/// the method table of its graphics list interface gets our hooks, if it has not got them.
///
/// # Safety
/// `raw` is null or a live COM object.
unsafe fn watch_host_list(raw: This, seen: &str) {
    if raw.is_null() {
        return;
    }
    let table = table_of(raw);
    if HOST_LISTS.seen(table) {
        return;
    }
    // The object's own answer says whether it is a graphics list, and where that interface's
    // table is (nothing is written into a table of another kind).
    let list = windows::core::IUnknown::from_raw_borrowed(&raw)
        .and_then(|u| u.cast::<ID3D12GraphicsCommandList>().ok());
    let watched = match &list {
        Some(list) => HOST_LISTS.watch(
            table_of(list.as_raw()),
            hook_host_clear_rtv as *const () as usize,
            hook_host_reset as *const () as usize,
            seen,
        ),
        None => false,
    };
    if !watched || list.as_ref().is_some_and(|l| l.as_raw() != raw) {
        HOST_LISTS.pass(table);
    }
}

/// From the hook of the host queue's `ExecuteCommandLists` (hooks.rs): the lists the runtime
/// sends to the card. One it made before its device was watched is known from here on. A look
/// at each list's table and no more, once its table is known.
///
/// # Safety
/// `lists` is null or `count` pointers, each null or a live command list.
pub(crate) unsafe fn host_lists(count: u32, lists: *const *mut c_void) {
    if !enabled() || lists.is_null() {
        return;
    }
    for i in 0..count.min(256) as usize {
        let raw = *lists.add(i);
        if !raw.is_null() && !HOST_LISTS.seen(table_of(raw)) {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                watch_host_list(raw, "sent to the card")
            }));
        }
    }
}

/// The host device the swap chain is made on: its render target views and clears are watched.
pub(crate) fn host_device(device: &ID3D12Device) {
    if !enabled() {
        return;
    }
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    watch_host_device(device);
}

/// The hooks of [`host_device`], whatever the settings say.
fn watch_host_device(device: &ID3D12Device) {
    // SAFETY: a live device; a list of ours only to reach the lists' method table.
    unsafe {
        let ok = S_HOST_CREATE_RTV.patch(
            table_of(device.as_raw()),
            HOST_CREATE_RTV,
            hook_host_create_rtv as *const () as usize,
            "host CreateRenderTargetView",
        );
        // The lists the runtime makes from now on, open or closed: their method tables.
        let made = S_HOST_CREATE_LIST.patch(
            table_of(device.as_raw()),
            HOST_CREATE_LIST,
            hook_host_create_list as *const () as usize,
            "host CreateCommandList",
        );
        let made_closed = device
            .cast::<windows::Win32::Graphics::Direct3D12::ID3D12Device4>()
            .is_ok_and(|d| {
                S_HOST_CREATE_LIST_CLOSED.patch(
                    table_of(d.as_raw()),
                    HOST_CREATE_LIST_CLOSED,
                    hook_host_create_list_closed as *const () as usize,
                    "host CreateCommandList1",
                )
            });
        let list: windows::core::Result<ID3D12GraphicsCommandList> = (|| {
            let alloc: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
        })();
        match list {
            Ok(list) => {
                let ok2 = HOST_LISTS.watch(
                    table_of(list.as_raw()),
                    hook_host_clear_rtv as *const () as usize,
                    hook_host_reset as *const () as usize,
                    "a list of ours",
                );
                let _ = list.Close();
                // (Closed, it may have another table: the one it has when it is sent.)
                watch_host_list(list.as_raw(), "a list of ours, closed");
                log!(
                    "ui: the host device is watched for our HUD texture: {} (the lists it makes: {}, those it makes closed: {})",
                    if ok && ok2 { "yes" } else { "NO" },
                    if made { "yes" } else { "NO" },
                    if made_closed { "yes" } else { "NO" }
                );
            }
            Err(e) => {
                log!("ui: no list of ours on the host device ({e}): the HUD stays in the picture")
            }
        }
    }
}

type HostCreateRtv = unsafe extern "system" fn(This, This, *const c_void, usize);
type HostClearRtv = unsafe extern "system" fn(This, usize, *const f32, u32, *const c_void);

unsafe extern "system" fn hook_host_create_rtv(
    this: This,
    resource: This,
    desc: *const c_void,
    handle: usize,
) {
    let orig: HostCreateRtv = std::mem::transmute(S_HOST_CREATE_RTV.original(table_of(this)));
    orig(this, resource, desc, handle);
    VIEWS_MADE.with_borrow_mut(|v| v.note(handle, resource as usize));
    ALL_VIEWS_MADE.note(handle, resource as usize);
    HOST_VIEWS_MADE.fetch_add(1, Ordering::Relaxed);
}

type HostCreateList =
    unsafe extern "system" fn(This, u32, i32, This, This, *const GUID, *mut This) -> HRESULT;
type HostCreateListClosed =
    unsafe extern "system" fn(This, u32, i32, u32, *const GUID, *mut This) -> HRESULT;
type HostReset = unsafe extern "system" fn(This, This, This) -> HRESULT;

/// The list just made, if one was: watched before the runtime records into it.
unsafe fn host_list_made(hr: HRESULT, out: *mut This, seen: &str) {
    if hr.is_ok() && !out.is_null() {
        let raw = *out;
        let _ =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| watch_host_list(raw, seen)));
    }
}

unsafe extern "system" fn hook_host_create_list(
    this: This,
    node_mask: u32,
    kind: i32,
    allocator: This,
    state: This,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: HostCreateList = std::mem::transmute(S_HOST_CREATE_LIST.original(table_of(this)));
    let hr = orig(this, node_mask, kind, allocator, state, iid, out);
    host_list_made(hr, out, "made open");
    hr
}

unsafe extern "system" fn hook_host_create_list_closed(
    this: This,
    node_mask: u32,
    kind: i32,
    flags: u32,
    iid: *const GUID,
    out: *mut This,
) -> HRESULT {
    let orig: HostCreateListClosed =
        std::mem::transmute(S_HOST_CREATE_LIST_CLOSED.original(table_of(this)));
    let hr = orig(this, node_mask, kind, flags, iid, out);
    host_list_made(hr, out, "made closed");
    hr
}

/// A host list is opened again: if it has another method table open than closed, that one is
/// watched too, before anything is recorded through it.
unsafe extern "system" fn hook_host_reset(this: This, allocator: This, state: This) -> HRESULT {
    let orig = HOST_LISTS.original(table_of(this), true);
    if orig == 0 {
        // (Cannot happen: this hook is only in tables whose original is kept.)
        return HRESULT(0x8000_4005_u32 as i32);
    }
    let orig: HostReset = std::mem::transmute(orig);
    let hr = orig(this, allocator, state);
    if HOST_LISTS.place(table_of(this)).is_none() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            watch_host_list(this, "opened again")
        }));
    }
    hr
}

unsafe extern "system" fn hook_host_clear_rtv(
    this: This,
    handle: usize,
    color: *const f32,
    count: u32,
    rects: *const c_void,
) {
    let orig = HOST_LISTS.original(table_of(this), false);
    if orig == 0 {
        // (Cannot happen: this hook is only in tables whose original is kept.)
        return;
    }
    let orig: HostClearRtv = std::mem::transmute(orig);
    HOST_CLEARS.fetch_add(1, Ordering::Relaxed);
    if !color.is_null() {
        let c = std::slice::from_raw_parts(color, 4);
        if let Some(of) = magic_of([0, 1, 2, 3].map(|i| c[i].to_bits())) {
            HOST_MARKED.fetch_add(1, Ordering::Relaxed);
            // The view as this thread made it; or, made on another thread, as any did (and then
            // only a texture as large as the HUD's).
            let resource = VIEWS_MADE
                .with_borrow(|v| v.resource(handle))
                .or_else(|| ALL_VIEWS_MADE.resource(handle).filter(|&r| as_large(of, r)));
            match resource {
                Some(resource) if of > 0 => plane_found(of - 1, resource),
                Some(resource) => ours_found(resource),
                None => {
                    HOST_NO_VIEW.fetch_add(1, Ordering::Relaxed);
                    static SAID: AtomicBool = AtomicBool::new(false);
                    if !said(&SAID) {
                        log!("ui: a clear of the HUD's came without its view on any thread: not found yet");
                    }
                }
            }
            let zero = [0f32; 4];
            orig(this, handle, zero.as_ptr(), count, rects);
            return;
        }
    }
    orig(this, handle, color, count, rects);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_says_whose_it_is() {
        assert_eq!(magic_of(MAGIC), Some(0));
        assert_eq!(magic_of([MAGIC[0], 0, 0, MAGIC[3] + 2]), Some(2));
        // The title's own clears: transparent and opaque black, white.
        assert_eq!(magic_of([0; 4]), None);
        assert_eq!(magic_of([0, 0, 0, 1.0f32.to_bits()]), None);
        assert_eq!(magic_of([1.0f32.to_bits(); 4]), None);
        assert_eq!(
            magic_of([MAGIC[0], 0, 0, MAGIC[3] + 1 + PLANE_BUFFERS as u32]),
            None
        );
    }

    #[test]
    fn a_view_is_known_long_after_it_was_made() {
        let mut v = HostViews::new();
        v.note(0x10, 0xA0);
        for i in 1..HOST_VIEWS {
            v.note(0x1000 + i, 0xB0);
        }
        assert_eq!(v.resource(0x10), Some(0xA0));
        // Made again at the same place for another resource, then for none.
        v.note(0x10, 0xC0);
        assert_eq!(v.resource(0x10), Some(0xC0));
        v.note(0x10, 0);
        assert_eq!(v.resource(0x10), None);
        assert_eq!(v.resource(0x20), None);
    }

    #[test]
    fn a_view_of_any_thread_is_known() {
        static V: AllViews = AllViews::new();
        assert_eq!(V.resource(0x5000), None);
        // Views of two threads' heaps (their places 32 bytes apart), many of them.
        for i in 0..2000usize {
            V.note(0x7000_0000 + 32 * i, 0xA000 + i);
            V.note(0x9_0000_0000 + 32 * i, 0xB000 + i);
        }
        let known = (0..2000usize)
            .filter(|&i| {
                V.resource(0x7000_0000 + 32 * i) == Some(0xA000 + i)
                    && V.resource(0x9_0000_0000 + 32 * i) == Some(0xB000 + i)
            })
            .count();
        // (A place with no room near it is forgotten, never answered wrongly.)
        assert!(known > 1900, "{known}");
        for i in 0..2000usize {
            let r = V.resource(0x7000_0000 + 32 * i);
            assert!(r.is_none() || r == Some(0xA000 + i));
        }
        // Another view made at the same place, then one of nothing; and from another thread.
        V.note(0x7000_0000, 0xC0);
        assert_eq!(V.resource(0x7000_0000), Some(0xC0));
        V.note(0x7000_0000, 0);
        assert_eq!(V.resource(0x7000_0000), None);
        std::thread::spawn(|| V.note(0x7000_0000, 0xD0))
            .join()
            .unwrap();
        assert_eq!(V.resource(0x7000_0000), Some(0xD0));
        assert_eq!(V.resource(0), None);
    }

    #[test]
    fn every_method_table_of_the_hosts_lists_gets_the_hooks_once() {
        let t = HostTables::new();
        // Three tables as lists have them: a word for each method.
        let table = |mark: usize| {
            let words: &'static mut [usize; 64] =
                Box::leak(Box::new(std::array::from_fn(|i| mark + i)));
            words.as_mut_ptr() as usize
        };
        let (a, b, c) = (table(0x1000), table(0x2000), table(0x3000));
        let (clear, reset) = (0xC1EA, 0x4E5E);
        let word = |table: usize, slot: usize| unsafe { (table as *const usize).add(slot).read() };
        assert!(!t.seen(a) && t.count() == 0);
        // SAFETY: tables of the test's own, long enough for both slots.
        unsafe {
            assert!(t.watch(a, clear, reset, "a test"));
            assert!(t.watch(b, clear, reset, "a test"));
            // Once: the second time nothing is read as an original that is ours.
            assert!(t.watch(a, clear, reset, "a test"));
        }
        assert_eq!(t.count(), 2);
        for (table, mark) in [(a, 0x1000), (b, 0x2000)] {
            assert_eq!(word(table, HOST_CLEAR_RTV), clear);
            assert_eq!(word(table, HOST_LIST_RESET), reset);
            assert_eq!(t.original(table, false), mark + HOST_CLEAR_RTV);
            assert_eq!(t.original(table, true), mark + HOST_LIST_RESET);
            // No other method is touched.
            assert_eq!(word(table, HOST_CLEAR_RTV + 1), mark + HOST_CLEAR_RTV + 1);
            assert!(t.seen(table));
        }
        // A table that is no list's is passed by, and not written.
        t.pass(c);
        assert!(t.seen(c) && t.place(c).is_none());
        assert_eq!(word(c, HOST_CLEAR_RTV), 0x3000 + HOST_CLEAR_RTV);
        // No room left: the next table is left as it is.
        for i in 0..HOST_TABLES {
            // SAFETY: as above.
            unsafe { t.watch(table(0x10_0000 * (i + 1)), clear, reset, "a test") };
        }
        assert_eq!(t.count(), HOST_TABLES);
        let late = table(0x7700_0000);
        // SAFETY: as above.
        assert!(!unsafe { t.watch(late, clear, reset, "a test") });
        assert_eq!(word(late, HOST_CLEAR_RTV), 0x7700_0000 + HOST_CLEAR_RTV);
    }

    /// On a real Direct3D 12: the plane's clear names its resource through a list made as the
    /// runtime makes its own (closed, opened later) with the view made on another thread, and
    /// the old way (an open list, the view of this thread) still does. Windows' software device,
    /// or the card with `VIVR_TEST_CARD=1`; with `VIVR_TEST_DRED=1` Direct3D's device-removed
    /// data is on as the runtime's `LARP_D3D12_DRED=1` turns it on (run this test alone then:
    /// it is taken when the device is made). `--nocapture` shows the lists' method tables.
    #[cfg(windows)]
    #[test]
    fn a_plane_is_found_through_the_runtimes_own_lists() {
        let _one = crate::render::tests::one_software_card();
        use crate::render::tests::{committed, tex_desc};
        use windows::core::w;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
        use windows::Win32::System::LibraryLoader::LoadLibraryW;

        let on = |k: &str| std::env::var(k).is_ok_and(|v| v == "1");
        let (dred, card) = (on("VIVR_TEST_DRED"), on("VIVR_TEST_CARD"));
        // SAFETY: Direct3D 12 calls on objects made here.
        unsafe {
            LoadLibraryW(w!("d3d12.dll")).unwrap();
            if dred {
                let mut settings: Option<ID3D12DeviceRemovedExtendedDataSettings> = None;
                D3D12GetDebugInterface(&mut settings).unwrap();
                let settings = settings.unwrap();
                settings.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                settings.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
            }
            let mut device: Option<ID3D12Device> = None;
            if card {
                D3D12CreateDevice(
                    None::<&windows::core::IUnknown>,
                    D3D_FEATURE_LEVEL_11_0,
                    &mut device,
                )
                .unwrap();
            } else {
                let factory: IDXGIFactory4 = CreateDXGIFactory1().unwrap();
                let warp: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
                D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
            }
            let device = device.unwrap();
            watch_host_device(&device);

            let texture = |width: u32| {
                committed(
                    &device,
                    D3D12_HEAP_TYPE_DEFAULT,
                    &tex_desc(
                        width,
                        64,
                        DXGI_FORMAT_R8G8B8A8_UNORM,
                        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    ),
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )
            };
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 4,
                    ..Default::default()
                })
                .unwrap();
            let start = heap.GetCPUDescriptorHandleForHeapStart().ptr;
            let step =
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
            let view = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: start + i * step,
            };
            // The view of `of` at place `i`, made by another thread (as one of the runtime's).
            let made_elsewhere = |of: &ID3D12Resource, i: usize| {
                let (device, of, at) = (device.clone(), of.clone(), view(i).ptr);
                std::thread::spawn(move || {
                    device.CreateRenderTargetView(
                        &of,
                        None,
                        D3D12_CPU_DESCRIPTOR_HANDLE { ptr: at },
                    )
                })
                .join()
                .unwrap();
            };
            let colour = |k: usize| {
                [MAGIC[0], MAGIC[1], MAGIC[2], MAGIC[3] + 1 + k as u32].map(f32::from_bits)
            };
            let host = |k: usize| PLANES[k].host.load(Ordering::SeqCst);
            let allocator = || -> ID3D12CommandAllocator {
                device
                    .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                    .unwrap()
            };
            // Two buffers of a plane 64x64, the last two places (no other test has them).
            let (old, new, small) = (texture(64), texture(64), texture(32));
            for k in [2, 3] {
                PLANES[k].size.store((64 << 32) | 64, Ordering::SeqCst);
            }

            // The old way: the view of this thread, a list made open.
            device.CreateRenderTargetView(&old, None, view(0));
            let first = allocator();
            let open: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &first, None)
                .unwrap();
            let table_open = table_of(open.as_raw());
            open.ClearRenderTargetView(view(0), &colour(2), None);
            open.Close().unwrap();
            let table_shut = table_of(open.as_raw());
            assert_eq!(host(2), old.as_raw() as usize, "the old way");

            // As the runtime has it: a list made closed and opened later, the view of another
            // thread.
            made_elsewhere(&new, 1);
            let closed: ID3D12GraphicsCommandList = device
                .cast::<ID3D12Device4>()
                .unwrap()
                .CreateCommandList1(
                    0,
                    D3D12_COMMAND_LIST_TYPE_DIRECT,
                    D3D12_COMMAND_LIST_FLAG_NONE,
                )
                .unwrap();
            let table_closed = table_of(closed.as_raw());
            let second = allocator();
            closed.Reset(&second, None).unwrap();
            let table_opened = table_of(closed.as_raw());
            closed.ClearRenderTargetView(view(1), &colour(3), None);
            closed.Close().unwrap();
            eprintln!(
                "device-removed data {}, {}: a list made open has method table {table_open:#x}, closed {table_shut:#x}; one made closed {table_closed:#x}, opened {table_opened:#x}; {}",
                if dred { "on" } else { "off" },
                if card { "the card" } else { "the software device" },
                host_counts()
            );
            assert_eq!(
                host(3),
                new.as_raw() as usize,
                "a list made closed, a view of another thread"
            );

            // A view of another thread that shows something of another size names nothing.
            made_elsewhere(&small, 2);
            closed.Reset(&second, None).unwrap();
            closed.ClearRenderTargetView(view(2), &colour(3), None);
            closed.Close().unwrap();
            assert_eq!(host(3), new.as_raw() as usize, "another size");
            // The title's own clears go through as they are.
            let before = HOST_MARKED.load(Ordering::SeqCst);
            closed.Reset(&second, None).unwrap();
            closed.ClearRenderTargetView(view(1), &[0.0, 0.0, 0.0, 1.0], None);
            closed.Close().unwrap();
            assert_eq!(HOST_MARKED.load(Ordering::SeqCst), before);

            let mut holds = PLANE_HOLDS.lock().unwrap_or_else(|e| e.into_inner());
            for k in [2, 3] {
                holds[k] = None;
                PLANES[k].host.store(0, Ordering::SeqCst);
                PLANES[k].size.store(0, Ordering::SeqCst);
            }
        }
    }

    #[test]
    fn views_of_the_plane_come_and_go() {
        note_plane_view(0x1000, Some(1));
        assert_eq!(plane_of_view(0x1000), Some(1));
        note_plane_view(0x1000, Some(2));
        assert_eq!(plane_of_view(0x1000), Some(2));
        // The same place made a view of something else.
        note_plane_view(0x1000, None);
        assert_eq!(plane_of_view(0x1000), None);
    }
}
