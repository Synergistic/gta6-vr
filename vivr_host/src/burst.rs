//! (0.5.125) A burst: [`COUNT`] of the game's pictures in a row with what was drawn with them, for checks of
//! movement without the game or a headset (`ahead.rs`).
//!
//! Asked for as a dump is (`dump.rs`), by making a file `vivr_host.dump24` beside the log. Its text is the
//! folder a new `burst-<time>` goes into (empty: the log's folder), with one folder for each picture, `00` to
//! `23`, each as a single dump's: the picture, its depth, its motion and `estereo_info.txt`, with the frame's
//! stamp, when it was presented and the head pose it was drawn with too. Never where the eyes looked.
//!
//! Pictures in a row leave no time for the disk: the memory for all of them is set aside first (on a thread
//! of its own), the card then copies each picture into its part, and the files are written once the last one
//! is in. With too little memory or room on the disk nothing is taken, and the log says so.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::HSTRING;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::cam::Cam;
use crate::capture::transition;
use crate::depth::{self, Depth};
use crate::dump::{copy_out, rows};
use crate::log;
use crate::math::Pose;

/// Pictures of a burst (about 0.7 s of the game).
pub(crate) const COUNT: usize = 24;
/// Presents in which the first picture with depth, and then all of them, must have come.
const TRIES: u32 = 480;
/// Left free beside what a burst takes: of the memory and of the disk.
const SPARE_MEMORY: u64 = 3 << 30;
const SPARE_DISK: u64 = 2 << 30;
/// Where a texture may start in a buffer (D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT).
const ALIGN: u64 = 512;

const IDLE: u32 = 0;
/// Waiting for a picture with depth, which says how much memory is needed.
const ASKED: u32 = 1;
/// The memory is being set aside.
const RESERVING: u32 = 2;
const TAKING: u32 = 3;
const WRITING: u32 = 4;
static STATE: AtomicU32 = AtomicU32::new(IDLE);
/// Presents left for it.
static LEFT: AtomicU32 = AtomicU32::new(0);
static OUT: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The memory and what is in it, while pictures are taken.
static WORK: Mutex<Option<Work>> = Mutex::new(None);

/// Head poses by their sequence number, kept only while a burst is asked for.
const HEADS: usize = 64;
struct Heads {
    at: [(u32, Pose); HEADS],
    newest: u32,
}
static POSES: Mutex<Heads> = Mutex::new(Heads {
    at: [(0, Pose::IDENTITY); HEADS],
    newest: 0,
});

/// What a picture is of.
#[derive(Clone, Copy)]
pub(crate) struct Of {
    pub present: u64,
    pub stamp: u32,
    pub pose_seq: u32,
    pub head_driven: bool,
    pub eye: u8,
    pub fov_deg: f32,
    pub aspect: f32,
    pub shift: [f32; 2],
    pub cam: Option<Cam>,
}

/// A picture taken: what goes into its `estereo_info.txt`.
#[derive(Clone, Copy)]
struct Note {
    of: Of,
    at: Instant,
    /// The head pose of `of.pose_seq`, and the newest sequence number published then.
    head: Option<Pose>,
    head_now: u32,
    depth_serial: u64,
    depth_frame: u32,
    /// The view DLSS was given with it (Ray Reconstruction only): which frame it is really of.
    view: Option<[f32; 16]>,
    jitter: [f32; 2],
    mv_scale: [f32; 2],
    used: (u32, u32),
}

/// Where the picture, its depth and its motion are in the buffer of each picture.
#[derive(Clone, Copy)]
struct Layout {
    /// What they were made for: width, height and format.
    of: [(u64, u32, i32); 3],
    at: [D3D12_PLACED_SUBRESOURCE_FOOTPRINT; 3],
    bytes: u64,
}

struct Work {
    layout: Layout,
    buffers: Vec<ID3D12Resource>,
    notes: Vec<Note>,
    /// Recorded in the open list, not sent yet.
    open: Option<Note>,
    fence: Option<(ID3D12Fence, u64)>,
    out: PathBuf,
}

/// A burst is waiting for pictures.
pub(crate) fn armed() -> bool {
    matches!(STATE.load(Ordering::Relaxed), ASKED | TAKING)
}

/// The headset thread, for every head pose it gives the game: remembered while a burst wants them.
pub(crate) fn head(seq: u32, pose: Pose) {
    if matches!(STATE.load(Ordering::Relaxed), IDLE | WRITING) || seq == 0 {
        return;
    }
    if let Ok(mut h) = POSES.try_lock() {
        h.at[(seq as usize >> 1) % HEADS] = (seq, pose);
        h.newest = seq;
    }
}

fn stop() {
    depth::DUMP_WANTS.store(false, Ordering::Relaxed);
    STATE.store(IDLE, Ordering::SeqCst);
}

/// Called at every present: looks for the file that asks for a burst now and then, and ends one whose
/// pictures do not come.
pub(crate) fn poll(presents: u64) {
    let state = STATE.load(Ordering::Relaxed);
    if state == ASKED || state == TAKING {
        let left = LEFT.load(Ordering::Relaxed);
        LEFT.store(left.saturating_sub(1), Ordering::Relaxed);
        if left == 0 {
            if state == TAKING
                && WORK
                    .try_lock()
                    .map_or(true, |w| w.as_ref().is_some_and(|w| !w.notes.is_empty()))
            {
                log!("burst: not all of the {COUNT} pictures came in {TRIES} presents: those that did are written");
                write_out();
            } else {
                log!("burst: no picture with depth came in {TRIES} presents: nothing written (is the picture around the head, the upscaler DLSS, and stereo_hooks on?)");
                // (Freed here, seldom: nothing was ever copied into it.)
                if let Ok(mut w) = WORK.try_lock() {
                    *w = None;
                }
                stop();
            }
        }
        return;
    }
    if presents % 30 != 15 {
        return;
    }
    static ASK: OnceLock<PathBuf> = OnceLock::new();
    let ask = ASK.get_or_init(|| crate::logger::dir().join("vivr_host.dump24"));
    let Ok(text) = std::fs::read_to_string(ask) else {
        return;
    };
    let _ = std::fs::remove_file(ask);
    if state != IDLE {
        log!("burst: asked for while the one before is not written yet: ask again when the log says that it is");
        return;
    }
    let cfg = crate::config::get();
    if cfg.dlss_center_show && cfg.dlss_center_follow == crate::config::CenterFollow::Eyes {
        log!("burst: not with dlss_center_show on while the box follows the eyes: the pictures would show where they look");
        return;
    }
    let out = folder(&text, crate::logger::dir(), &crate::logger::clock());
    log!(
        "burst: asked for: {COUNT} pictures in a row, into {}",
        out.display()
    );
    *OUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(out);
    LEFT.store(TRIES, Ordering::Relaxed);
    depth::DUMP_WANTS.store(true, Ordering::Relaxed);
    STATE.store(ASKED, Ordering::SeqCst);
}

/// The burst's own folder, in the one the file names (or else `beside`).
fn folder(text: &str, beside: &Path, clock: &str) -> PathBuf {
    let named = text.trim().trim_start_matches('\u{feff}').trim_matches('"');
    let time: String = clock.chars().filter(char::is_ascii_digit).take(6).collect();
    let root = if named.is_empty() {
        beside.to_path_buf()
    } else {
        PathBuf::from(named)
    };
    root.join(format!("burst-{time}"))
}

/// Why a burst of `bytes` cannot be taken with so much memory and room on the disk free.
fn refused(bytes: u64, memory: u64, disk: u64) -> Option<String> {
    let gb = |b: u64| b as f64 / f64::from(1 << 30);
    for (what, free, spare) in [
        ("memory", memory, SPARE_MEMORY),
        ("room on the disk", disk, SPARE_DISK),
    ] {
        if free < bytes.saturating_add(spare) {
            return Some(format!(
                "too little {what}: it takes {:.1} GB and {:.1} must stay free, and {:.1} are",
                gb(bytes),
                gb(spare),
                gb(free)
            ));
        }
    }
    None
}

/// The memory free now: what is not in use, and no more than the programs can still be promised.
fn free_memory() -> u64 {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a struct of the size it says.
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => m.ullAvailPhys.min(m.ullAvailPageFile),
        Err(_) => 0,
    }
}

fn free_disk(at: &Path) -> u64 {
    let mut free = 0u64;
    // SAFETY: a path that ends in 0, and a number to fill.
    let r =
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(at.as_os_str()), Some(&mut free), None, None) };
    if r.is_ok() {
        free
    } else {
        0
    }
}

impl Layout {
    unsafe fn of(device: &ID3D12Device, descs: [&D3D12_RESOURCE_DESC; 3]) -> Option<Layout> {
        let mut l = Layout {
            of: descs.map(sizes),
            at: [D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); 3],
            bytes: 0,
        };
        for (fp, desc) in l.at.iter_mut().zip(descs) {
            let mut total = 0u64;
            device.GetCopyableFootprints(desc, 0, 1, 0, Some(fp), None, None, Some(&mut total));
            if total == 0 || total == u64::MAX {
                return None;
            }
            fp.Offset = l.bytes;
            l.bytes += total.div_ceil(ALIGN) * ALIGN;
        }
        Some(l)
    }
}

fn sizes(d: &D3D12_RESOURCE_DESC) -> (u64, u32, i32) {
    (d.Width, d.Height, d.Format.0)
}

unsafe fn buffer(device: &ID3D12Device, bytes: u64) -> Result<ID3D12Resource, String> {
    let mut made: Option<ID3D12Resource> = None;
    device
        .CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_READBACK,
                ..Default::default()
            },
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Alignment: 0,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_UNKNOWN,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: D3D12_RESOURCE_FLAG_NONE,
            },
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut made,
        )
        .map_err(|e| format!("CreateCommittedResource: {e}"))?;
    made.ok_or_else(|| "CreateCommittedResource gave nothing".into())
}

/// The burst's folder, when there is room for it there and in the memory.
fn room(bytes: u64, out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out)
        .map_err(|e| format!("the folder {} cannot be made: {e}", out.display()))?;
    match refused(bytes, free_memory(), free_disk(out)) {
        Some(why) => {
            let _ = std::fs::remove_dir(out);
            Err(why)
        }
        None => Ok(()),
    }
}

/// Sets the memory of a burst aside.
fn reserve(device: &ID3D12Device, layout: Layout, out: PathBuf) -> Result<Work, String> {
    let mut buffers = Vec::with_capacity(COUNT);
    for _ in 0..COUNT {
        // SAFETY: a plain call on a live device.
        buffers.push(unsafe { buffer(device, layout.bytes) }?);
    }
    Ok(Work {
        layout,
        buffers,
        notes: Vec::with_capacity(COUNT),
        open: None,
        fence: None,
        out,
    })
}

/// A thread of its own, which the game does not wait for.
fn aside(name: &str, f: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || crate::guarded("the burst", f));
    if let Err(e) = spawned {
        log!("burst: no thread for it: {e}");
        stop();
    }
}

/// At a present, for a picture that is copied: records its copy into the burst's memory (`back`, the back
/// buffer, in the copy-source state here) into the open `list`. [`sent`] follows once the card has the list.
pub(crate) unsafe fn record(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    back_desc: &D3D12_RESOURCE_DESC,
    depth: Option<&Depth>,
    of: Of,
) {
    let Some((depth, motion)) = depth.and_then(|d| Some((d, d.motion.as_ref()?))) else {
        return;
    };
    let (depth_desc, motion_desc) = (depth.tex.GetDesc(), motion.GetDesc());
    let descs = [back_desc, &depth_desc, &motion_desc];
    if STATE
        .compare_exchange(ASKED, RESERVING, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let (Some(layout), Some(out)) = (
            Layout::of(device, descs),
            OUT.lock().unwrap_or_else(|e| e.into_inner()).take(),
        ) else {
            log!("burst: these pictures cannot be copied: nothing taken");
            stop();
            return;
        };
        let device = device.clone();
        aside("vivr_host burst memory", move || {
            let bytes = layout.bytes * COUNT as u64;
            match room(bytes, &out).and_then(|()| reserve(&device, layout, out)) {
                Ok(work) => {
                    log!(
                        "burst: {:.0} MB of memory set aside: taking the pictures now",
                        bytes as f64 / 1e6
                    );
                    *WORK.lock().unwrap_or_else(|e| e.into_inner()) = Some(work);
                    LEFT.store(TRIES, Ordering::Relaxed);
                    STATE.store(TAKING, Ordering::SeqCst);
                }
                Err(why) => {
                    log!("burst: nothing taken: {why}");
                    stop();
                }
            }
        });
        return;
    }
    if STATE.load(Ordering::SeqCst) != TAKING {
        return;
    }
    let Ok(mut work) = WORK.try_lock() else {
        return;
    };
    let Some(w) = work.as_mut() else { return };
    w.open = None;
    // (Pictures of another size are of something else: they are left out.)
    if w.notes.len() >= w.buffers.len() || descs.map(sizes) != w.layout.of {
        return;
    }
    let to = &w.buffers[w.notes.len()];
    copy_out(list, back, to, w.layout.at[0]);
    let (shown, copied) = (
        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        D3D12_RESOURCE_STATE_COPY_SOURCE,
    );
    for (tex, fp) in [(&depth.tex, w.layout.at[1]), (motion, w.layout.at[2])] {
        list.ResourceBarrier(&[transition(tex, shown, copied)]);
        copy_out(list, tex, to, fp);
        list.ResourceBarrier(&[transition(tex, copied, shown)]);
    }
    let (head, head_now) = POSES.try_lock().map_or((None, 0), |h| {
        let (seq, pose) = h.at[(of.pose_seq as usize >> 1) % HEADS];
        ((seq == of.pose_seq && seq != 0).then_some(pose), h.newest)
    });
    w.open = Some(Note {
        of,
        at: Instant::now(),
        head,
        head_now,
        depth_serial: depth.serial,
        depth_frame: depth.frame.map_or(0, |f| f.count),
        view: depth::view_of(depth.serial),
        jitter: depth.jitter,
        mv_scale: depth.mv_scale,
        used: depth.used,
    });
}

/// The list [`record`] wrote into was given to the card, which then brings `fence` to `value`.
pub(crate) fn sent(fence: &ID3D12Fence, value: u64) {
    if STATE.load(Ordering::SeqCst) != TAKING {
        return;
    }
    let all = {
        let Ok(mut work) = WORK.try_lock() else {
            return;
        };
        let Some(w) = work.as_mut() else { return };
        let Some(note) = w.open.take() else { return };
        // (There is room for all of them: nothing is allocated here.)
        w.notes.push(note);
        w.fence = Some((fence.clone(), value));
        w.notes.len() >= w.buffers.len()
    };
    if all {
        write_out();
    }
}

/// The pictures are in: no more are taken, and the files are written by a thread of their own.
fn write_out() {
    STATE.store(WRITING, Ordering::SeqCst);
    depth::DUMP_WANTS.store(false, Ordering::Relaxed);
    aside("vivr_host burst files", || {
        let work = WORK.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(w) = work {
            w.write();
        }
        stop();
    });
}

impl Work {
    fn write(self) {
        let Some((fence, value)) = &self.fence else {
            return;
        };
        let until = Instant::now() + Duration::from_secs(5);
        // SAFETY: plain calls on a live fence of ours.
        while unsafe { fence.GetCompletedValue() } < *value {
            if Instant::now() > until {
                log!("burst: the card did not make the copies in 5 s: nothing written");
                // Rather leaked than freed under the card.
                self.buffers.into_iter().for_each(std::mem::forget);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let began = Instant::now();
        let first = self.notes[0].at;
        for (n, note) in self.notes.iter().enumerate() {
            let out = self.out.join(format!("{n:02}"));
            let text = info(note, &self.layout, n, first);
            if let Err(e) = self.write_one(n, &out, &text) {
                log!("burst: {} could not be written: {e}", out.display());
                return;
            }
        }
        let gaps = self
            .notes
            .windows(2)
            .filter(|w| w[1].of.stamp != w[0].of.stamp.wrapping_add(1))
            .count();
        let last = self.notes[self.notes.len() - 1].at;
        log!(
            "burst: {} pictures over {:.2} s written to {} in {:.1} s ({gaps} times the game drew others in between)",
            self.notes.len(),
            last.duration_since(first).as_secs_f32(),
            self.out.display(),
            began.elapsed().as_secs_f32()
        );
    }

    fn write_one(&self, n: usize, out: &Path, text: &str) -> Result<(), String> {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        // (Each as it is done with, so that no more than one picture is held twice.)
        for (k, name) in names(&self.layout).iter().enumerate() {
            let pixel = if k == 0 && self.layout.of[0].2 == 10 {
                8
            } else {
                4
            };
            // SAFETY: the buffer holds what this footprint says, and the card is done with it.
            let data = unsafe { rows(&self.buffers[n], &self.layout.at[k], pixel) }
                .ok_or("the memory cannot be read")?;
            std::fs::write(out.join(name), data).map_err(|e| e.to_string())?;
        }
        std::fs::write(out.join("estereo_info.txt"), text).map_err(|e| e.to_string())
    }
}

/// The files of a picture, as `dump.rs` names them.
fn names(l: &Layout) -> [String; 3] {
    let [(cw, ch, cf), (dw, dh, _), (mw, mh, _)] = l.of;
    [
        format!("estereo_color_{cw}x{ch}_f{cf}.raw"),
        format!("estereo_depth_{dw}x{dh}.f32"),
        format!("estereo_motion_{mw}x{mh}.rg16f"),
    ]
}

/// The text beside a picture: what `dump.rs` writes, then what movement needs.
fn info(n: &Note, l: &Layout, number: usize, first: Instant) -> String {
    let [color, depth, motion] = names(l);
    let [(cw, ch, cf), (dw, dh, _), _] = l.of;
    let of = &n.of;
    let mut text = format!(
        "color = {color}\ncolor_width = {cw}\ncolor_height = {ch}\ncolor_format = {cf}\ndepth = {depth}\ndepth_width = {dw}\ndepth_height = {dh}\ndepth_used_width = {}\ndepth_used_height = {}\ndepth_serial = {}\nfov_deg = {}\naspect = {}\nshift_x = {}\nshift_y = {}\neye = {}\njitter = {:?}\nmv_scale = {:?}\ndepth_frame = {}\ndepth_camera = {:?}\nmotion = {motion}\n",
        n.used.0, n.used.1, n.depth_serial, of.fov_deg, of.aspect, of.shift[0], of.shift[1], of.eye, n.jitter, n.mv_scale, n.depth_frame, of.cam
    );
    if let Some(view) = n.view {
        text.push_str(&format!("view_given = {view:?}\n"));
    }
    text.push_str(&format!(
        "burst = {number}\nstamp = {}\npresent = {}\npresent_us = {}\npose_seq = {}\npose_seq_now = {}\nhead_driven = {}\n",
        of.stamp,
        of.present,
        n.at.duration_since(first).as_micros(),
        of.pose_seq,
        n.head_now,
        of.head_driven
    ));
    if let Some(p) = n.head {
        text.push_str(&format!("head_turn = {:?}\nhead_place = {:?}\n", p.q, p.p));
    }
    text
}

#[cfg(test)]
#[path = "burst_tests.rs"]
mod tests;
