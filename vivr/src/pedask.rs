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
        if now_us.saturating_sub(self.looked_us.load(Ordering::Relaxed)) < LOOK_EVERY_US {
            return;
        }
        self.looked_us.store(now_us, Ordering::Relaxed);
        let Some(at) = self.handler() else { return };
        let mut a = Args::new();
        a.push_slots(&viper_rt::engine::script_handle(ped));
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

/// The task of a hotwire, once a log has told its number (the `vr car: entry:` line lists what
/// runs in the seat with the engine off): `None` until then, and nothing is asked.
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

#[cfg(test)]
mod tests {
    use super::*;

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
