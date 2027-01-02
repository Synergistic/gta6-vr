//! Yes-or-no questions about the player's ped asked with the game's own script commands, ten
//! times a second (0.9.164): is the phone out (phone.rs), is the player swimming.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use viper_rt::command::{self as raw, Args};

const LOOK_EVERY_US: u64 = 100_000;
const FRESH_US: u64 = 350_000;

/// One question: the handler of the command (RVA, build 1.0.2.1), its first bytes, and what
/// goes after the ped (a bool as 1, an int as itself).
pub struct Ask {
    name: &'static str,
    rva: u32,
    code: [u8; 13],
    extra: Option<i32>,
    known: AtomicU32,
    looked_us: AtomicU64,
    seen_us: AtomicU64,
}

impl Ask {
    pub const fn new(name: &'static str, rva: u32, code: [u8; 13], extra: Option<i32>) -> Self {
        Self {
            name,
            rva,
            code,
            extra,
            known: AtomicU32::new(0),
            looked_us: AtomicU64::new(0),
            seen_us: AtomicU64::new(0),
        }
    }

    fn handler(&self) -> Option<usize> {
        let base = viper_rt::hooks::game_base();
        let at = base + self.rva as usize;
        match self.known.load(Ordering::Relaxed) {
            1 => Some(at),
            2 => None,
            _ => {
                let ok = base != 0
                    && crate::memok::readable(at, self.code.len())
                    // SAFETY: just checked readable.
                    && unsafe { core::slice::from_raw_parts(at as *const u8, self.code.len()) }
                        == self.code;
                self.known.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
                if !ok {
                    viper::log!(
                        "vr ask: {} is not where build 1.0.2.1 has it: off",
                        self.name
                    );
                }
                ok.then_some(at)
            }
        }
    }

    /// Asks again if it is time.
    ///
    /// # Safety
    /// Inside the hook; `ped` is a live ped.
    pub unsafe fn look(&self, ped: usize, now_us: u64) {
        self.look_with(ped, None, now_us);
    }

    /// The same, of the ped and another entity (the command's second argument).
    ///
    /// # Safety
    /// As [`Ask::look`]; `other` is live.
    pub unsafe fn look_with(&self, ped: usize, other: Option<usize>, now_us: u64) {
        if now_us.saturating_sub(self.looked_us.load(Ordering::Relaxed)) < LOOK_EVERY_US {
            return;
        }
        self.looked_us.store(now_us, Ordering::Relaxed);
        let Some(at) = self.handler() else { return };
        let mut a = Args::new();
        a.push_slots(&viper_rt::engine::script_handle(ped));
        if let Some(other) = other {
            a.push_slots(&viper_rt::engine::script_handle(other));
        }
        if let Some(v) = self.extra {
            a.i32(v);
        }
        if raw::invoke(at, &a, 1).bool() {
            self.seen_us.store(now_us, Ordering::Relaxed);
        }
    }

    /// Asks right now, out of turn.
    ///
    /// # Safety
    /// As [`Ask::look`].
    pub unsafe fn now(&self, ped: usize, now_us: u64) -> Option<bool> {
        self.looked_us.store(0, Ordering::Relaxed);
        self.look(ped, now_us);
        (self.known.load(Ordering::Relaxed) == 1)
            .then(|| self.seen_us.load(Ordering::Relaxed) == now_us)
    }

    /// Asks a command that answers with a number, right now (`None`: it cannot be asked).
    ///
    /// # Safety
    /// Inside the hook; `entity` is live, and of the kind the command is for.
    pub unsafe fn number(&self, entity: usize) -> Option<i32> {
        let at = self.handler()?;
        let mut a = Args::new();
        a.push_slots(&viper_rt::engine::script_handle(entity));
        if let Some(v) = self.extra {
            a.i32(v);
        }
        Some(raw::invoke(at, &a, 1).i32())
    }

    /// Whether the last answers were no (`false` when it cannot be asked).
    pub fn no(&self, now_us: u64) -> bool {
        let asked = self.looked_us.load(Ordering::Relaxed);
        self.known.load(Ordering::Relaxed) == 1
            && now_us.saturating_sub(asked) < FRESH_US
            && !self.yes(now_us)
    }

    /// Whether the very last answer was no (`yes` and `no` wait for `FRESH_US`).
    pub fn just_no(&self) -> bool {
        self.known.load(Ordering::Relaxed) == 1
            && self.seen_us.load(Ordering::Relaxed) != self.looked_us.load(Ordering::Relaxed)
    }

    /// Whether the last answers were yes.
    pub fn yes(&self, now_us: u64) -> bool {
        let at = self.seen_us.load(Ordering::Relaxed);
        at != 0 && now_us.saturating_sub(at) < FRESH_US
    }
}

/// `(Handle ped, Handle vehicle) -> bool`: the ped is the vehicle's driver and the vehicle has still to
/// be hotwired. Command 0xEC62D94C3159124C; what it does was read in the game's code by ViceHook (its
/// `VI_IS_PED_HOTWIRING_VEHICLE`), its handler and first bytes in 1.0.2.1's own: push rsi; push rdi;
/// sub rsp, 0x38; cmp dword [rcx+0x10], 0; mov rsi, rcx. Asked with [`Ask::look_with`].
pub static WIRES: Ask = Ask::new(
    "the command for a hotwire",
    0x04BF_5D00,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    None,
);

/// `(Handle ped) -> bool`: swimming, on the water or under it (push rsi; sub rsp, 0x30;
/// cmp dword [rcx+0x10], 0; mov rsi, rcx).
pub static SWIMMING: Ask = Ask::new(
    "the swimming command",
    0x04BD_1AB0,
    [
        0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78,
    ],
    None,
);

/// `GET_IS_TASK_ACTIVE(Handle ped, int)` with 354: something to eat or drink in the hand, whose
/// "eat" is RB. Found by comparing every active task with a doughnut in the hand and without it.
pub static HOLDING: Ask = Ask::new(
    "the command for the held item",
    0x044B_EC30,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    Some(354),
);

/// `GET_IS_TASK_ACTIVE(Handle ped, int)` with 355: the hand holds the phone up. It ends a moment
/// before the phone's own task does, as the phone is put away: B crouches from then on.
pub static HELD_UP: Ask = Ask::new(
    "the command for the phone held up",
    0x044B_EC30,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    Some(355),
);

/// `GET_IS_TASK_ACTIVE(Handle ped, int)` with 14: the player moves about on foot as always (still,
/// running, crouched, aiming, shooting, reloading, with food in the hand: all of them have it).
/// It is missing while the player uses something, such as a cash machine.
pub static ROAMING: Ask = Ask::new(
    "the command for moving on foot",
    0x044B_EC30,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    Some(14),
);

/// `GET_IS_TASK_ACTIVE(Handle ped, int)` with 67: on a ladder (the only task that a ladder adds,
/// of the first 800; it is there from the first rung to getting off).
pub static LADDER: Ask = Ask::new(
    "the command for ladders",
    0x044B_EC30,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    Some(67),
);

/// `GET_IS_TASK_ACTIVE(Handle ped, int)` with 157: getting into a vehicle, from the walk to its
/// door on. Found 31-12-2026 with [`Sweep`]: of the first 800 it was the one that ran at the door
/// in every getting in looked at (an open car, a locked one, a break-in with a hotwire) and in
/// none of 20 sweeps on foot before. Asked only after the enter button was pressed by a vehicle.
pub static ENTERING: Ask = Ask::new(
    "the command for getting into a vehicle",
    0x044B_EC30,
    [
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
    ],
    Some(157),
);

/// The task of a hotwire, once the log has told its number: `None` until then, and nothing is
/// asked. One hotwire (31-12-2026) had 46, 153, 156 and 157 running in the seat with the engine
/// off, with no plain sitting there to compare: the `vr car: in the seat:` line ([`SeatWatch`])
/// says for each how long it ran and whether it ended when the engine started.
pub const HOTWIRE_TASK: Option<u16> = None;

/// `GET_IS_TASK_ACTIVE(Handle ped, int)` with any number, right now (`None`: the command is not
/// where build 1.0.2.1 has it). Numbers under [`SWEEP_TASKS`] only: those were all asked before
/// (see [`LADDER`]).
///
/// # Safety
/// As [`Ask::look`].
pub unsafe fn task_active(ped: usize, task: u16) -> Option<bool> {
    if usize::from(task) >= SWEEP_TASKS {
        return None;
    }
    let at = ROAMING.handler()?;
    let mut a = Args::new();
    a.push_slots(&viper_rt::engine::script_handle(ped));
    a.i32(i32::from(task));
    Some(raw::invoke(at, &a, 1).bool())
}

/// The phone held up, as [`HELD_UP`] has it, and the task that ran both times a vehicle's key was copied
/// with the phone at its door (run 53, toolwatch.rs: 0.3 to 3.6 s and 0.9 to 5.3 s after the button) and
/// in none of five tries at locked doors without it. Both are only asked at such a door (minigame.rs).
pub const TASK_HELD_UP: u16 = 355;
pub const TASK_KEY: u16 = 298;

/// The tasks a sweep goes through.
pub const SWEEP_TASKS: usize = 800;

/// Which tasks were seen running, a few asked at each call (car.rs `EntryDoor`: what runs at a
/// vehicle's door and not on foot before, for the log, so that the task of getting in is learnt).
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    bits: [u64; SWEEP_TASKS.div_ceil(64)],
    next: u16,
    /// Times all of them were asked.
    pub passes: u32,
}

impl Sweep {
    pub const NEW: Sweep = Sweep {
        bits: [0; SWEEP_TASKS.div_ceil(64)],
        next: 0,
        passes: 0,
    };

    pub fn mark(&mut self, task: u16) {
        if usize::from(task) < SWEEP_TASKS {
            self.bits[usize::from(task) / 64] |= 1 << (task % 64);
        }
    }

    pub fn has(&self, task: u16) -> bool {
        usize::from(task) < SWEEP_TASKS && self.bits[usize::from(task) / 64] >> (task % 64) & 1 != 0
    }

    /// Only what runs in `other` too is kept.
    pub fn keep(&mut self, other: &Sweep) {
        for (a, b) in self.bits.iter_mut().zip(other.bits) {
            *a &= b;
        }
    }

    /// And what runs in `other`.
    pub fn join(&mut self, other: &Sweep) {
        for (a, b) in self.bits.iter_mut().zip(other.bits) {
            *a |= b;
        }
    }

    #[cfg(test)]
    pub fn count(&self) -> u32 {
        self.bits.iter().map(|b| b.count_ones()).sum()
    }

    /// The next `n` tasks asked of `ped`; those running are kept (never taken back).
    ///
    /// # Safety
    /// As [`Ask::look`].
    pub unsafe fn step(&mut self, ped: usize, n: u16) {
        for _ in 0..n {
            match task_active(ped, self.next) {
                Some(true) => self.mark(self.next),
                Some(false) => {}
                None => return,
            }
            self.next += 1;
            if usize::from(self.next) >= SWEEP_TASKS {
                self.next = 0;
                self.passes += 1;
            }
        }
    }

    /// The tasks seen here and not in `before`: how many, and the first of them into `out`.
    pub fn only_here(&self, before: &Sweep, out: &mut [u16]) -> usize {
        let mut n = 0;
        for task in 0..SWEEP_TASKS as u16 {
            if self.has(task) && !before.has(task) {
                if let Some(o) = out.get_mut(n) {
                    *o = task;
                }
                n += 1;
            }
        }
        n
    }
}

/// The tasks a [`SeatWatch`] follows at most.
pub const WATCHED: usize = 8;

/// The tasks that run in the seat with the engine off (found by a [`Sweep`]), each asked at every
/// call from then on: in how many of the asks it ran before the engine started, from when to when,
/// and in how many after. A hotwire's own task runs for all of the hotwire and is over when the
/// engine starts; what runs for any sitting in a vehicle goes on after it.
#[derive(Clone, Copy, Debug)]
pub struct SeatWatch {
    ids: [u16; WATCHED],
    n: usize,
    /// With the engine off: asks, asks in which it ran, and when it ran first and last (ms).
    asked: [u16; WATCHED],
    ran: [u16; WATCHED],
    first_ms: [u32; WATCHED],
    last_ms: [u32; WATCHED],
    /// After the engine started.
    after_asked: [u16; WATCHED],
    after_ran: [u16; WATCHED],
}

impl SeatWatch {
    pub const NEW: SeatWatch = SeatWatch {
        ids: [0; WATCHED],
        n: 0,
        asked: [0; WATCHED],
        ran: [0; WATCHED],
        first_ms: [0; WATCHED],
        last_ms: [0; WATCHED],
        after_asked: [0; WATCHED],
        after_ran: [0; WATCHED],
    };

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// `task` is followed from now on (if there is room, and it is not yet).
    pub fn add(&mut self, task: u16) {
        if self.n < WATCHED && !self.ids[..self.n].contains(&task) {
            self.ids[self.n] = task;
            self.n += 1;
        }
    }

    /// One ask of the task at place `i`: whether it runs, with the engine on or off, `ms` after
    /// the character was in.
    pub fn note(&mut self, i: usize, runs: bool, engine: bool, ms: u32) {
        if i >= self.n {
            return;
        }
        if engine {
            self.after_asked[i] = self.after_asked[i].saturating_add(1);
            self.after_ran[i] = self.after_ran[i].saturating_add(u16::from(runs));
        } else {
            self.asked[i] = self.asked[i].saturating_add(1);
            if runs {
                if self.ran[i] == 0 {
                    self.first_ms[i] = ms;
                }
                self.last_ms[i] = ms;
                self.ran[i] = self.ran[i].saturating_add(1);
            }
        }
    }

    /// One call: every task followed is asked of `ped`.
    ///
    /// # Safety
    /// As [`Ask::look`].
    pub unsafe fn step(&mut self, ped: usize, engine: bool, ms: u32) {
        for i in 0..self.n {
            match task_active(ped, self.ids[i]) {
                Some(runs) => self.note(i, runs, engine, ms),
                None => return,
            }
        }
    }

    /// For the log (not on a per-frame path): each task and what was seen of it.
    pub fn line(&self) -> alloc::string::String {
        let mut s = alloc::string::String::new();
        for i in 0..self.n {
            if i > 0 {
                s += "; ";
            }
            s += &alloc::format!(
                "task {} ran in {} of {} asks with the engine off",
                self.ids[i],
                self.ran[i],
                self.asked[i]
            );
            if self.ran[i] > 0 {
                s += &alloc::format!(
                    " ({:.1} to {:.1} s after getting in)",
                    self.first_ms[i] as f32 / 1000.0,
                    self.last_ms[i] as f32 / 1000.0
                );
            }
            s += &match (self.after_asked[i], self.after_ran[i]) {
                (0, _) => alloc::string::String::from(", not asked with it on"),
                (a, 0) => alloc::format!(", in none of {a} with it on (over when it started)"),
                (a, r) => alloc::format!(", in {r} of {a} with it on (goes on)"),
            };
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seat_watch_tells_a_task_that_ends_with_the_engine_from_one_that_goes_on() {
        let mut w = SeatWatch::NEW;
        assert!(w.is_empty());
        for t in [46, 157, 46] {
            w.add(t);
        }
        // 46 runs all the time; 157 from 1 s to 3 s, and not after the engine started at 4 s.
        for ms in (0..4000).step_by(500) {
            w.note(0, true, false, ms);
            w.note(1, (1000..=3000).contains(&ms), false, ms);
        }
        for ms in (4000..5000).step_by(500) {
            w.note(0, true, true, ms);
            w.note(1, false, true, ms);
        }
        // A place that is not there changes nothing.
        w.note(5, true, false, 0);
        let line = w.line();
        assert!(
            line.contains("task 46 ran in 8 of 8 asks with the engine off (0.0 to 3.5 s after getting in), in 2 of 2 with it on (goes on)"),
            "{line}"
        );
        assert!(
            line.contains("task 157 ran in 5 of 8 asks with the engine off (1.0 to 3.0 s after getting in), in none of 2 with it on (over when it started)"),
            "{line}"
        );
        // No more than fit.
        for t in 200..240 {
            w.add(t);
        }
        assert_eq!(w.n, WATCHED);
    }

    #[test]
    fn a_sweep_tells_what_runs_only_at_the_door() {
        let (mut foot, mut door) = (Sweep::NEW, Sweep::NEW);
        for t in [14, 63, 64, 799] {
            foot.mark(t);
        }
        for t in [14, 64, 160, 161, 799, 800, 5000] {
            door.mark(t);
        }
        assert_eq!((foot.count(), door.count()), (4, 5));
        assert!(door.has(160) && !door.has(800) && !foot.has(160));
        let mut out = [0u16; 8];
        assert_eq!(door.only_here(&foot, &mut out), 2);
        assert_eq!(&out[..2], &[160, 161]);
        // More than fit: all are counted, the first are given.
        let mut one = [0u16; 1];
        assert_eq!(door.only_here(&foot, &mut one), 2);
        assert_eq!(one, [160]);
        assert_eq!(foot.only_here(&door, &mut out), 1);
    }
}
