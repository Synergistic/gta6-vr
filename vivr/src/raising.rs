//! What tells a gun that is up from one at rest (`first_shot_log`; a search, it changes nothing).
//!
//! From rest the game raises the gun before the first shot; a second pull soon after should have its shot at
//! once, the gun still up. So somewhere the game keeps that it is up. As each pull begins ([`Raising::pull`])
//! the character's components (probe.rs), the weapon and the tasks that run are kept; the pull's first shot
//! then says which kind it was: one that waited, after a rest, or one that came at once, with the gun up. What
//! held one value at every pull of the one kind and another at every pull of the other is what is looked for, and
//! goes to the log once, when there were enough of both with one gun ([`ENOUGH`]). After that, or after
//! [`MOST`] pulls, nothing more is done in this session.
//!
//! What it costs, in the hook call in which a pull begins, the one whose shot is timed: [`MOST_PARTS`] copies
//! at most (by the system: a place that is gone is no crash) of [`MOST_BYTES`] in all, the smallest components
//! first, and [`TASKS`] asked. Reckoned: under 0.1 ms (a call to the system 1.5 us, as the log's `vr checks`
//! says); the longest is told with the result.

use alloc::string::String;
use alloc::vec::Vec;

use crate::pedask::{self, Sweep};
use crate::probe::{self, Part};

/// Pulls of each kind (at rest, up) before it is told, and pulls looked at in a session.
const ENOUGH: u32 = 3;
const MOST: u32 = 60;
/// A shot this late after the pull (us), this long after the one before, waited for the gun; one this soon
/// after it with one just before did not.
const WAITED_US: u64 = 150_000;
const RESTED_US: u64 = 2_500_000;
const AT_ONCE_US: u64 = 90_000;
const STILL_UP_US: u64 = 1_500_000;
/// The weapon itself goes under this number in the list (probe.rs has 999 for the character), this far:
/// past when it last fired, the last field known (cadence.rs).
const WEAPON_KIND: u16 = 998;
const WEAPON_BYTES: usize = 0x1200;
/// No more than this is kept of a moment (bytes), no more fields than this are told, and so many in a line.
const MOST_BYTES: usize = 0x1_0000;
const MOST_PARTS: usize = 32;
/// The tasks asked: those the logs have named on foot so far (toolwatch.rs, phoneleave.rs, car.rs). What
/// they are is not known, but for the phone's (pedask.rs).
const TASKS: [u16; 15] = [
    14, 16, 19, 46, 157, 185, 186, 196, 199, 255, 267, 280, 298, 354, 355,
];
const TOLD: usize = 48;
const IN_A_LINE: usize = 8;
/// How many of the waits are told of each kind.
const TIMES: usize = 6;

/// Of one kind of pull: what was there at the first, what has been the same at every one since (each four
/// bytes), the tasks that ran at all of them and at any, and how long the shots took (ms).
struct Kind {
    n: u32,
    first: Vec<u8>,
    same: Vec<bool>,
    all: Sweep,
    any: Sweep,
    ms: [u16; TIMES],
}

impl Kind {
    const NEW: Kind = Kind {
        n: 0,
        first: Vec::new(),
        same: Vec::new(),
        all: Sweep::NEW,
        any: Sweep::NEW,
        ms: [0; TIMES],
    };

    fn add(&mut self, now: &[u8], tasks: &Sweep, ms: u16) {
        if self.n == 0 {
            self.first = now.to_vec();
            self.same = alloc::vec![true; now.len() / 4];
            (self.all, self.any) = (*tasks, *tasks);
        } else {
            let pairs = self
                .first
                .as_chunks::<4>()
                .0
                .iter()
                .zip(now.as_chunks::<4>().0);
            for (same, (a, b)) in self.same.iter_mut().zip(pairs) {
                *same &= a == b;
            }
            self.all.keep(tasks);
            self.any.join(tasks);
        }
        if let Some(to) = self.ms.get_mut(self.n as usize) {
            *to = ms;
        }
        self.n += 1;
    }
}

pub struct Raising {
    ped: usize,
    hash: u32,
    parts: Vec<Part>,
    /// The moment kept as the last pull began, with the tasks, and whether it was.
    now: Vec<u8>,
    tasks: Sweep,
    taken: bool,
    /// Its shot: the kind of the pull (0 from rest, 1 up) and how long it took (ms), not yet counted.
    shot: Option<(usize, u16)>,
    kinds: [Kind; 2],
    pulls: u32,
    /// The longest that keeping a moment took (us).
    cost_us: u64,
    over: bool,
}

/// Which kind of pull it was, by how long its first shot took and how long ago the one before was (us).
fn kind_of(waited: u64, gap: u64) -> Option<usize> {
    if (WAITED_US..RESTED_US).contains(&waited) && gap >= RESTED_US {
        Some(0)
    } else if waited <= AT_ONCE_US && gap <= STILL_UP_US {
        Some(1)
    } else {
        None
    }
}

impl Raising {
    pub const NEW: Raising = Raising {
        ped: 0,
        hash: 0,
        parts: Vec::new(),
        now: Vec::new(),
        tasks: Sweep::NEW,
        taken: false,
        shot: None,
        kinds: [Kind::NEW, Kind::NEW],
        pulls: 0,
        cost_us: 0,
        over: false,
    };

    /// A pull begins: the moment is kept (hook call; no memory is asked for).
    ///
    /// # Safety
    /// Inside the hook; `ped` is the live local player's.
    pub unsafe fn pull(&mut self, ped: usize) {
        if self.over || self.shot.is_some() {
            return;
        }
        self.taken = false;
        if self.parts.is_empty() || ped != self.ped {
            return;
        }
        self.pulls += 1;
        let from = viper_rt::sys::now_us();
        let mut at = 0;
        for p in &self.parts {
            if !crate::memok::copy(p.addr, &mut self.now[at..at + p.len]) {
                return;
            }
            at += p.len;
        }
        self.tasks = Sweep::NEW;
        for task in TASKS {
            // SAFETY: as this function.
            match unsafe { pedask::task_active(ped, task) } {
                Some(true) => self.tasks.mark(task),
                Some(false) => {}
                None => break,
            }
        }
        self.cost_us = (self.cost_us).max(viper_rt::sys::now_us().saturating_sub(from));
        self.taken = true;
    }

    /// The first shot of that pull: how long after the game had the pull, and after the shot before (us).
    pub fn shot(&mut self, waited: u64, gap: u64) {
        if core::mem::take(&mut self.taken) {
            self.shot = kind_of(waited, gap).map(|k| (k, (waited / 1000) as u16));
        }
    }

    /// Home thread: `hash` in the hand of `ped` (0: nothing to look at). Lines for the log, once.
    ///
    /// # Safety
    /// `ped` is the live local player's.
    pub unsafe fn tick(&mut self, ped: usize, hash: u32) -> Vec<String> {
        if self.over {
            return Vec::new();
        }
        if let Some((k, ms)) = self.shot.take() {
            self.kinds[k].add(&self.now, &self.tasks, ms);
        }
        if self.kinds.iter().all(|k| k.n >= ENOUGH) || self.pulls >= MOST {
            let lines = self.lines();
            *self = Raising {
                over: true,
                ..Raising::NEW
            };
            return lines;
        }
        if hash != 0 && ped != 0 && (ped, hash) != (self.ped, self.hash) {
            // (Another gun, or another character: from the beginning. What was there is somewhere else now.)
            *self = Raising {
                pulls: self.pulls,
                cost_us: self.cost_us,
                ..Raising::NEW
            };
            (self.ped, self.hash) = (ped, hash);
            // SAFETY: as this function.
            self.parts = unsafe { parts(ped, hash) };
            self.now = alloc::vec![0; self.parts.iter().map(|p| p.len).sum()];
        }
        Vec::new()
    }

    /// The fields that tell the two kinds apart: where, at rest, up. Small numbers first.
    fn fields(&self) -> Vec<(u16, usize, u32, u32)> {
        let [rest, up] = &self.kinds;
        let word = |k: &Kind, i: usize| {
            let same = k.same.get(i / 4) == Some(&true);
            let b: [u8; 4] = k.first.get(i..i + 4)?.try_into().ok()?;
            same.then_some(u32::from_le_bytes(b))
        };
        let (mut out, mut at) = (Vec::new(), 0);
        for p in &self.parts {
            for off in (0..p.len).step_by(4) {
                if let (Some(a), Some(b)) = (word(rest, at + off), word(up, at + off)) {
                    if a != b {
                        out.push((p.kind, off, a, b));
                    }
                }
            }
            at += p.len;
        }
        out.sort_by_key(|f| (f.2.max(f.3) > 0xFFFF, f.0, f.1));
        out
    }

    fn lines(&self) -> Vec<String> {
        let [rest, up] = &self.kinds;
        let ms = |k: &Kind| {
            let n = (k.n as usize).min(TIMES);
            alloc::format!("{} ({:?} ms)", k.n, &k.ms[..n])
        };
        let tasks = |a: &Sweep, b: &Sweep| {
            let mut ids = [0u16; 16];
            let n = a.only_here(b, &mut ids);
            alloc::format!("{:?}", &ids[..n.min(ids.len())])
        };
        let fields = self.fields();
        let mut out = alloc::vec![alloc::format!(
            "vr raise: {:#010x}: pulls whose shot waited for the gun: {}, with the gun still up: {}, looked at {} ({} us at most each); of {} tasks asked, at every pull with it up and none at rest: {}, the other way round: {}; {} fields (4 bytes each) of {} bytes tell the two apart{}",
            self.hash,
            ms(rest),
            ms(up),
            self.pulls,
            self.cost_us,
            TASKS.len(),
            tasks(&up.all, &rest.any),
            tasks(&rest.all, &up.any),
            fields.len(),
            self.now.len(),
            if rest.n.min(up.n) < ENOUGH {
                " (too few pulls of one kind to believe it)"
            } else {
                ""
            }
        )];
        for some in fields[..fields.len().min(TOLD)].chunks(IN_A_LINE) {
            let mut line = String::from("vr raise: component+place: at rest -> up:");
            for (kind, off, a, b) in some {
                line += &alloc::format!(" {kind}+{off:#x}: {a:#x} -> {b:#x};");
            }
            out.push(line);
        }
        out
    }
}

/// The character's components, the smallest first, after the weapon `hash` in its hand, as much as is kept.
///
/// # Safety
/// `ped` is the live local player's.
unsafe fn parts(ped: usize, hash: u32) -> Vec<Part> {
    // SAFETY: as this function.
    let mut all = unsafe { probe::parts(ped) }.unwrap_or_default();
    all.sort_by_key(|p| p.len);
    if let Some(addr) = crate::cadence::weapon_in_hand(hash) {
        if probe::readable(addr, WEAPON_BYTES) {
            let weapon = Part {
                kind: WEAPON_KIND,
                addr,
                len: WEAPON_BYTES,
            };
            all.insert(0, weapon);
        }
    }
    within(all)
}

/// The first of them that keep to [`MOST_PARTS`] and [`MOST_BYTES`].
fn within(mut all: Vec<Part>) -> Vec<Part> {
    let (mut left, mut n) = (MOST_BYTES, 0);
    all.retain_mut(|p| {
        p.len &= !3;
        let fits = p.len <= left && n < MOST_PARTS;
        if fits {
            (left, n) = (left - p.len, n + 1);
        }
        fits
    });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_is_of_one_kind_or_of_none() {
        assert_eq!(kind_of(294_000, u64::MAX), Some(0));
        assert_eq!(kind_of(40_000, 500_000), Some(1));
        // Late with the gun up, soon after a rest, in between: not known.
        assert_eq!(kind_of(294_000, 500_000), None);
        assert_eq!(kind_of(40_000, 9_000_000), None);
        assert_eq!(kind_of(120_000, 9_000_000), None);
        // The trigger held for long without a shot (no round): no raising.
        assert_eq!(kind_of(4_000_000, 9_000_000), None);
    }

    #[test]
    fn what_a_pull_copies_has_its_limits() {
        let of = |lens: &[usize]| {
            let part = |len: &usize| Part {
                kind: 1,
                addr: 0,
                len: *len,
            };
            within(lens.iter().map(part).collect())
        };
        assert_eq!(of(&[16; 100]).len(), MOST_PARTS);
        let some = of(&[0x1203, 0x8000, 0x8000, 0x10]);
        let lens: Vec<usize> = some.iter().map(|p| p.len).collect();
        assert_eq!(lens, [0x1200, 0x8000, 0x10]);
    }

    #[test]
    fn only_what_follows_the_gun_is_told() {
        let mut r = Raising::NEW;
        r.hash = 7;
        r.parts = [(998, 8), (25, 12)]
            .into_iter()
            .map(|(kind, len)| Part { kind, addr: 0, len })
            .collect();
        r.now = alloc::vec![0; 20];
        // Words: a clock, the same always; a pointer that follows the gun, the mark, one that follows at times.
        for (k, n) in [(0usize, 1u32), (1, 2), (0, 3), (1, 4), (0, 5), (1, 6)] {
            let up = k as u32;
            let sometimes = up * u32::from(n != 4);
            let words = [n, 9, 0x10_0000 + up, up, sometimes];
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            let mut tasks = Sweep::NEW;
            tasks.mark(14);
            if up == 1 {
                tasks.mark(290);
            } else if n == 1 {
                tasks.mark(300);
            }
            r.kinds[k].add(&bytes, &tasks, 300);
        }
        assert_eq!(r.fields(), [(25, 4, 0, 1), (25, 0, 0x10_0000, 0x10_0001)]);
        let lines = r.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("none at rest: [290], the other way round: []"));
        assert!(lines[1].contains("25+0x4: 0x0 -> 0x1;"));
        // Told once, and then no more of it.
        // SAFETY: no character is looked at: it is over.
        unsafe {
            assert_eq!(r.tick(0, 0).len(), 2);
            assert!(r.over && r.tick(1, 8).is_empty() && r.parts.is_empty());
            r.pull(1);
        }
        assert_eq!(r.pulls, 0);
    }
}
