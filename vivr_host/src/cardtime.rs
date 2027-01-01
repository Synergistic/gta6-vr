//! (0.5.117) `host_timing`: what this DLL's own work takes on the card, by the card's clock.
//!
//! The game fills the card, and everything done here for the headset is taken from the game: the
//! copy of each picture, the copy of its depth, the two eyes' pictures. A [`Timer`] reads the
//! card's clock (timestamp queries) at a few places of a command list and a later list's turn
//! reads the answers, which by then the card has written: nothing waits for the card.
//!
//! The time between two readings is the card's own clock, so it also holds whatever the card did
//! for the game in between when it went from one to the other; the least of many is the nearest
//! to the work alone.
//!
//! (0.5.118, `render_cost_tests.rs`, on one card.) With the card kept busy by another queue, eyes that
//! take 1.9 ms alone read 7.5 ms here, while the other work lost 3.5 ms: these figures can be twice
//! what is really taken from the game. Eyes short enough not to be interrupted read as they are, but
//! still cost the other work about 0.7 ms more than that.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// Readings of the clock in one piece of work: the times between them are its parts.
pub(crate) const MARKS: usize = 5;
/// Parts of one piece of work.
pub(crate) const PARTS: usize = MARKS - 1;
/// Pieces of work whose readings are kept until they are read: one is read this many later.
const SLOTS: usize = 16;

/// What one kind of work took since the last report.
pub(crate) struct Sum {
    n: AtomicU64,
    ns: [AtomicU64; PARTS],
    least: AtomicU64,
}

impl Sum {
    const fn new() -> Sum {
        Sum {
            n: AtomicU64::new(0),
            ns: [const { AtomicU64::new(0) }; PARTS],
            least: AtomicU64::new(u64::MAX),
        }
    }

    fn add(&self, parts: [u64; PARTS]) {
        self.n.fetch_add(1, Ordering::Relaxed);
        for (to, ns) in self.ns.iter().zip(parts) {
            to.fetch_add(ns, Ordering::Relaxed);
        }
        self.least.fetch_min(parts.iter().sum(), Ordering::Relaxed);
    }

    /// How many were measured, each part's average (ms), and the least all of one took (ms). Starts
    /// counting anew.
    pub(crate) fn take(&self) -> (u64, [f64; PARTS], f64) {
        let n = self.n.swap(0, Ordering::Relaxed);
        let each = n.max(1) as f64 * 1e6;
        let parts = std::array::from_fn(|k| self.ns[k].swap(0, Ordering::Relaxed) as f64 / each);
        let least = self.least.swap(u64::MAX, Ordering::Relaxed);
        (n, parts, if n == 0 { 0.0 } else { least as f64 / 1e6 })
    }
}

/// The headset's draws for a game picture: `stereo_smooth`'s moves, what else comes before the eyes
/// (`stereo_thin`'s depth, an eye made by another), the two eyes, the interface's panel.
pub(crate) static DRAWS: Sum = Sum::new();
/// (0.5.125) The same for the draws of a picture already shown (`move_between`).
pub(crate) static EXTRAS: Sum = Sum::new();
/// (0.5.125) `move_between = true`: the passes that move a picture on (ahead.rs): how each point moves, where
/// each is read, the colours.
pub(crate) static MOVES: Sum = Sum::new();
/// The copy of a game picture (and of its interface) at its present; one part.
pub(crate) static COPIES: Sum = Sum::new();
/// The copy of a picture's depth and motion where DLSS reads them; one part.
pub(crate) static DEPTHS: Sum = Sum::new();

/// A piece of work being measured: its slot, and how many readings it has.
pub(crate) struct Running {
    slot: usize,
    marks: usize,
}

pub(crate) struct Timer {
    heap: ID3D12QueryHeap,
    buffer: ID3D12Resource,
    /// `buffer`, mapped for as long as it lives.
    at: usize,
    /// The clock's ticks in a second.
    ticks: u64,
    next: usize,
    /// The slot was written by a list the card was given (so many pieces of work ago that it has
    /// run): what it is counted in.
    used: [Option<&'static Sum>; SLOTS],
    into: &'static Sum,
}

/// A timer made when it is first wanted; one that could not be made is not tried again.
#[derive(Default)]
pub(crate) struct Lazy {
    timer: Option<Timer>,
    failed: bool,
}

impl Lazy {
    /// The timer, while `host_timing` or `move_between` is on, for a piece of work counted in `into`
    /// (`what`: whose it is, for the log).
    pub(crate) unsafe fn get(
        &mut self,
        device: &ID3D12Device,
        ticks: u64,
        into: &'static Sum,
        what: &str,
    ) -> Option<&mut Timer> {
        if self.failed || !(cfg!(test) || crate::config::get().times_card()) {
            return None;
        }
        if self.timer.is_none() {
            match Timer::new(device, ticks, into) {
                Ok(t) => self.timer = Some(t),
                Err(why) => {
                    self.failed = true;
                    crate::log!("host_timing: {what} not measured in this run: {why}");
                }
            }
        }
        if let Some(t) = &mut self.timer {
            t.into = into;
        }
        self.timer.as_mut()
    }

    /// The timer, if there is one.
    pub(crate) fn made_mut(&mut self) -> Option<&mut Timer> {
        self.timer.as_mut()
    }

    #[cfg(test)]
    pub(crate) fn made(&self) -> Option<&Timer> {
        self.timer.as_ref()
    }
}

/// The times between the readings `t` (ns), when they can be: in order, and not longer than a
/// fifth of a second in all.
fn parts(t: [u64; MARKS], ticks: u64) -> Option<[u64; PARTS]> {
    if ticks == 0 || t[0] == 0 {
        return None;
    }
    let mut out = [0u64; PARTS];
    for k in 0..PARTS {
        let d = u128::from(t[k + 1].checked_sub(t[k])?) * 1_000_000_000 / u128::from(ticks);
        out[k] = u64::try_from(d).ok()?;
    }
    (out.iter().sum::<u64>() < 200_000_000).then_some(out)
}

impl Timer {
    /// For lists of a queue whose clock has `ticks` in a second (`GetTimestampFrequency`).
    pub(crate) unsafe fn new(
        device: &ID3D12Device,
        ticks: u64,
        into: &'static Sum,
    ) -> Result<Timer, String> {
        let e = |e: windows::core::Error| e.to_string();
        if ticks == 0 {
            return Err("the queue's clock is not known".into());
        }
        let count = (SLOTS * MARKS) as u32;
        let mut heap: Option<ID3D12QueryHeap> = None;
        device
            .CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC {
                    Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                    Count: count,
                    NodeMask: 0,
                },
                &mut heap,
            )
            .map_err(e)?;
        let mut buffer: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_READBACK,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: u64::from(count) * 8,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
            .map_err(e)?;
        let buffer = buffer.ok_or("no buffer")?;
        let mut at: *mut c_void = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut at)).map_err(e)?;
        if at.is_null() {
            return Err("the buffer was not mapped".into());
        }
        Ok(Timer {
            heap: heap.ok_or("no query heap")?,
            buffer,
            at: at as usize,
            ticks,
            next: 0,
            used: [None; SLOTS],
            into,
        })
    }

    /// What the readings of `slot` say now (after the card ran its list).
    unsafe fn read(&self, slot: usize) -> Option<[u64; PARTS]> {
        let at = (self.at as *const u64).add(slot * MARKS);
        let t = std::array::from_fn(|k| at.add(k).read_volatile());
        parts(t, self.ticks)
    }

    /// The first reading of a piece of work, in `list`. The slot it takes is first read: the
    /// work that had it was given to the card `SLOTS` pieces ago.
    pub(crate) unsafe fn start(&mut self, list: &ID3D12GraphicsCommandList) -> Running {
        let slot = self.next % SLOTS;
        self.next = self.next.wrapping_add(1);
        if let Some(into) = self.used[slot].take() {
            if let Some(p) = self.read(slot) {
                into.add(p);
            }
        }
        list.EndQuery(
            &self.heap,
            D3D12_QUERY_TYPE_TIMESTAMP,
            (slot * MARKS) as u32,
        );
        Running { slot, marks: 1 }
    }

    /// The next reading: a part ends here.
    pub(crate) unsafe fn mark(&self, list: &ID3D12GraphicsCommandList, running: &mut Running) {
        if running.marks < MARKS {
            list.EndQuery(
                &self.heap,
                D3D12_QUERY_TYPE_TIMESTAMP,
                (running.slot * MARKS + running.marks) as u32,
            );
            running.marks += 1;
        }
    }

    /// The last reading (parts not marked take no time), and the readings asked for. Returns the
    /// slot, for `sent`.
    pub(crate) unsafe fn stop(
        &self,
        list: &ID3D12GraphicsCommandList,
        mut running: Running,
    ) -> usize {
        while running.marks < MARKS {
            self.mark(list, &mut running);
        }
        list.ResolveQueryData(
            &self.heap,
            D3D12_QUERY_TYPE_TIMESTAMP,
            (running.slot * MARKS) as u32,
            MARKS as u32,
            &self.buffer,
            (running.slot * MARKS * 8) as u64,
        );
        running.slot
    }

    /// The list with the readings of `slot` was given to the card.
    pub(crate) fn sent(&mut self, slot: usize) {
        self.used[slot] = Some(self.into);
    }

    /// (For the offline checks.) The parts of the piece of work in `slot` (ms), once the card
    /// has run its list.
    #[cfg(test)]
    pub(crate) unsafe fn of(&self, slot: usize) -> Option<[f64; PARTS]> {
        self.read(slot).map(|p| p.map(|ns| ns as f64 / 1e6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_become_parts_only_when_they_can_be() {
        // A clock of 10 MHz: 100 ns a tick.
        let t = [1_000, 11_000, 31_000, 31_000, 32_000];
        assert_eq!(
            parts(t, 10_000_000),
            Some([1_000_000, 2_000_000, 0, 100_000])
        );
        // Never written, out of order, no clock, or far too long.
        assert_eq!(parts([0, 5, 6, 7, 8], 10_000_000), None);
        assert_eq!(parts([9, 5, 6, 7, 8], 10_000_000), None);
        assert_eq!(parts(t, 0), None);
        assert_eq!(parts([1, 2, 3, 4, 3_000_000_000], 10_000_000), None);
    }

    #[test]
    fn a_sum_gives_averages_and_the_least_and_starts_anew() {
        let s = Sum::new();
        assert_eq!(s.take(), (0, [0.0; PARTS], 0.0));
        s.add([1_000_000, 2_000_000, 0, 0]);
        s.add([3_000_000, 2_000_000, 1_000_000, 0]);
        let (n, parts, least) = s.take();
        assert_eq!((n, parts, least), (2, [2.0, 2.0, 0.5, 0.0], 3.0));
        assert_eq!(s.take().0, 0);
    }
}
