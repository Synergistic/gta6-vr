//! For the log only: what the game does while the character opens a locked car from outside with a tool
//! at the window or by copying its key with the phone. It changes nothing.
//!
//! How each of the two is known is not known yet (runs 50 and 51 have the lock state 7 at the button and
//! 1 some 5.7 s later, and no more). So from the button at a locked vehicle until the character is in, or
//! gives up, this writes down:
//! * at the beginning: the vehicle's model and name, its lock state, and the numbers of its model's data
//!   that are no addresses and no lengths (a field for the kind of its alarm may be among them);
//! * at the end: the tasks that ran and when, the scripts that came and went, and the things near the
//!   character: which, whether they hang from something, where they were from the eyes.
//!
//! The tasks are asked on the hook calls (a few each), the rest on the home thread ten times a second.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::engine::{self, Pool};
use viper_rt::math::Vec3;
use viper_rt::script;

use crate::{car, grab, memok, pedask, ride};

pub const TICK_MS: u64 = 100;
/// No call from the door for this long (us): over. And the longest that is watched.
const OVER_US: u64 = 400_000;
const MOST_US: u64 = 40_000_000;
/// Things this near the character (m), and how many are kept.
const NEAR_M: f32 = 1.8;
const THINGS: usize = 24;
const SCRIPTS: usize = 24;
/// Tasks asked at each call, and how many that ran are kept.
const ASKS: u16 = 40;
const TASKS: usize = 40;
/// How much of a model's data is looked at (bytes).
const MODEL_BYTES: usize = 0x900;

/// From the hook calls: since when (us, 0: not at a locked door), the last call, the vehicle and its lock
/// state.
static SINCE: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
/// What [`Tasks::step`] is given for a vehicle where there is none: the character is knelt at something by itself
/// (safe.rs), "locked".
pub const KNELT: (usize, i32) = (0, 7);
static VEH: AtomicUsize = AtomicUsize::new(0);
static LOCK: AtomicI32 = AtomicI32::new(0);
/// The eyes (the character's axes, m) and how far the view is turned from the body (left positive, rad).
static EYES: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// The tasks seen to run at the door: which, from when to when (ms from the button).
#[derive(Clone, Copy)]
pub struct Tasks {
    on: bool,
    since: u64,
    /// The last call (ms from the button): a menu or a scene may come between it and the end.
    last: u32,
    next: u16,
    ran: [(u16, u32, u32); TASKS],
    n: usize,
    unlocked_ms: u32,
    knelt: bool,
}

impl Tasks {
    pub const NEW: Tasks = Tasks {
        on: false,
        since: 0,
        last: 0,
        next: 0,
        ran: [(0, 0, 0); TASKS],
        n: 0,
        unlocked_ms: 0,
        knelt: false,
    };

    fn note(&mut self, task: u16, ms: u32) {
        if let Some(r) = self.ran[..self.n].iter_mut().find(|r| r.0 == task) {
            r.2 = ms;
        } else if self.n < TASKS {
            self.ran[self.n] = (task, ms, ms);
            self.n += 1;
        }
    }

    /// One hook call. `at`: the try to get in goes on, at this vehicle, with this lock state; `eyes`: where
    /// they are, and the view's turn. A line when it is over.
    ///
    /// # Safety
    /// Inside the hook; `ped` is the live local player's.
    pub unsafe fn step(
        &mut self,
        now_us: u64,
        ped: usize,
        at: Option<(usize, i32)>,
        eyes: (Vec3, f32),
    ) -> Option<String> {
        let ms = (now_us.saturating_sub(self.since) / 1000) as u32;
        // (Another vehicle than at the beginning, whichcar.rs: a page of its own.)
        let same = |veh| veh == VEH.load(Ordering::Relaxed);
        let goes_on =
            |(veh, _): &(usize, i32)| !self.on || u64::from(ms) * 1000 < MOST_US && same(*veh);
        let Some((veh, lock)) = at.filter(goes_on) else {
            if !self.on {
                return None;
            }
            self.on = false;
            SINCE.store(0, Ordering::Release);
            // (Run 53: "33.9 s" at a door, of which the game's menu had 23.8.)
            return Some(self.line(self.last));
        };
        let shut = lock != 0 && lock != 1;
        if !self.on {
            if !shut {
                return None;
            }
            *self = Tasks {
                on: true,
                since: now_us,
                knelt: (veh, lock) == KNELT,
                ..Tasks::NEW
            };
            VEH.store(veh, Ordering::Relaxed);
            LOCK.store(lock, Ordering::Relaxed);
            LAST.store(now_us, Ordering::Relaxed);
            SINCE.store(now_us.max(1), Ordering::Release);
        } else if !shut && self.unlocked_ms == 0 {
            self.unlocked_ms = ms.max(1);
        }
        LAST.store(now_us, Ordering::Relaxed);
        let (e, turn) = eyes;
        for (w, v) in EYES.iter().zip([e.x, e.y, e.z, turn]) {
            w.store(v.to_bits(), Ordering::Relaxed);
        }
        let ms = (now_us.saturating_sub(self.since) / 1000) as u32;
        self.last = ms;
        self.sweep(ped, ms);
        None
    }

    /// The next few tasks asked, and at every call those that were seen to run (also for phoneleave.rs).
    ///
    /// # Safety
    /// Inside the hook; `ped` is the live local player's.
    pub unsafe fn sweep(&mut self, ped: usize, ms: u32) {
        for _ in 0..ASKS {
            let task = self.next;
            self.next = (self.next + 1) % pedask::SWEEP_TASKS as u16;
            match pedask::task_active(ped, task) {
                Some(true) => self.note(task, ms),
                Some(false) => {}
                None => break,
            }
        }
        // (Those found, at every call from then on.)
        for i in 0..self.n {
            if pedask::task_active(ped, self.ran[i].0) == Some(true) {
                self.ran[i].2 = ms;
            }
        }
    }

    /// The tasks that ran, each with its first and last time (s).
    pub fn ran(&self) -> String {
        let s = |ms: u32| ms as f32 / 1000.0;
        let mut line = String::new();
        for (task, from, to) in &self.ran[..self.n] {
            line += &format!(" {task} ({:.1}, {:.1})", s(*from), s(*to));
        }
        line
    }

    fn line(&self, ms: u32) -> String {
        let s = |ms: u32| ms as f32 / 1000.0;
        let mut line = format!(
            "tool watch: {} for {:.1} s, {}; tasks that ran (from, to, s):",
            if self.knelt {
                "knelt at something"
            } else {
                "at a locked door"
            },
            s(ms),
            match self.unlocked_ms {
                0 if self.knelt => String::from("no vehicle"),
                0 => String::from("not unlocked"),
                u => format!("unlocked after {:.1} s", s(u)),
            }
        );
        line += &self.ran();
        line
    }
}

/// A thing near the character.
struct Thing {
    at: usize,
    slot: u32,
    model: u64,
    hangs: Option<bool>,
    from: u64,
    to: u64,
    /// Where it was first and last, from the eyes (the character's axes, m), and how far to the left of
    /// the view that was the last time (degrees).
    first: Vec3,
    last: Vec3,
    aside: f32,
}

/// The home thread's part.
#[derive(Default)]
pub struct Watch {
    since: u64,
    before: Vec<u32>,
    scripts: Vec<(u32, u32, u64, u64)>,
    things: Vec<Thing>,
}

impl Watch {
    /// Ten times a second on the home thread.
    pub fn run(&mut self, now_us: u64) {
        let since = SINCE.load(Ordering::Acquire);
        let late = now_us.saturating_sub(LAST.load(Ordering::Relaxed)) > OVER_US;
        if self.since != 0 && (since != self.since || late) {
            self.tell();
            self.since = 0;
        }
        if since == 0 || late {
            return;
        }
        if self.since == 0 {
            self.since = since;
            self.before = script::threads().iter().map(|t| t.id).collect();
            self.scripts.clear();
            self.things.clear();
            begin(VEH.load(Ordering::Relaxed), LOCK.load(Ordering::Relaxed));
        }
        for t in script::threads() {
            if let Some(s) = self.scripts.iter_mut().find(|s| s.0 == t.id) {
                s.3 = now_us;
            } else if !self.before.contains(&t.id) && self.scripts.len() < SCRIPTS {
                self.scripts.push((t.id, t.name_hash, now_us, now_us));
            }
        }
        self.look(now_us);
    }

    fn look(&mut self, now_us: u64) {
        let ped = engine::local_ped();
        if !engine::plausible(ped) {
            return;
        }
        // SAFETY: the local player's ped right now, checked to read as an entity.
        let (at, b) = unsafe { (engine::position(ped), engine::basis(ped)) };
        let e = EYES
            .each_ref()
            .map(|w| f32::from_bits(w.load(Ordering::Relaxed)));
        let eyes = Vec3::new(e[0], e[1], e[2]);
        for o in Pool::Objects.live() {
            let Some(slot) = Pool::Objects.slot_of(o).filter(|_| engine::plausible(o)) else {
                continue;
            };
            // SAFETY: a live object of the game's own pool, checked to read as an entity.
            let p = unsafe { engine::position(o) };
            if !p.is_finite() || (p - at).length() > NEAR_M {
                continue;
            }
            let from = car::to_frame(b, p - at) - eyes;
            let left = libm::atan2f(-from.x, from.y) - e[3];
            let aside = libm::atan2f(libm::sinf(left), libm::cosf(left)).to_degrees();
            let known = self.things.iter_mut().find(|t| t.at == o && t.slot == slot);
            if let Some(t) = known {
                (t.to, t.last, t.aside) = (now_us, from, aside);
                t.hangs = grab::hangs(o).or(t.hangs);
            } else if self.things.len() < THINGS {
                self.things.push(Thing {
                    at: o,
                    slot,
                    // SAFETY: as above.
                    model: unsafe { engine::model_of(o) },
                    hangs: grab::hangs(o),
                    from: now_us,
                    to: now_us,
                    first: from,
                    last: from,
                    aside,
                });
            }
        }
    }

    fn tell(&self) {
        let s = |us: u64| us.saturating_sub(self.since) as f32 / 1e6;
        let mut line = String::from("tool watch: scripts that came (name, from, to, s):");
        for (_, name, from, to) in &self.scripts {
            line += &format!(" {name:#010x} ({:.1}, {:.1})", s(*from), s(*to));
        }
        line += " | things near (model, hangs, from, to, s; place from the eyes first and last: right, ahead, up, m; to the left of the view, deg):";
        for t in &self.things {
            line += &format!(
                " {:#018x} {} ({:.1}, {:.1}) ({:.2}, {:.2}, {:.2}) ({:.2}, {:.2}, {:.2}) {:.0};",
                t.model,
                match t.hangs {
                    Some(true) => "hangs",
                    Some(false) => "loose",
                    None => "?",
                },
                s(t.from),
                s(t.to),
                t.first.x,
                t.first.y,
                t.first.z,
                t.last.x,
                t.last.y,
                t.last.z,
                t.aside
            );
        }
        viper::log!("{line}");
    }
}

/// At the button: the vehicle and its model's numbers.
fn begin(veh: usize, lock: i32) {
    if (veh, lock) == KNELT {
        let mut line = String::new();
        for t in script::threads() {
            line += &format!(" {:08x}", t.name_hash);
        }
        viper::log!("tool watch: begins, the character knelt at something by itself; the scripts that run already:{line}");
        return;
    }
    if Pool::Vehicles.slot_of(veh).is_none() {
        viper::log!("tool watch: begins at a locked door (lock state {lock}), the vehicle is gone");
        return;
    }
    // SAFETY: a live vehicle of the game's own pool.
    let hash = unsafe { engine::model_of(veh) };
    let model = engine::vehicle_models()
        .into_iter()
        .find(|m| m.hash == hash);
    let text = |label: Option<u32>| {
        label
            .and_then(engine::text)
            .unwrap_or_else(|| String::from("?"))
    };
    viper::log!(
        "tool watch: begins at a locked door: lock state {lock}, model {hash:#018x}, {} {}; its data: {}",
        text(model.as_ref().map(|m| m.make_label)),
        text(model.as_ref().map(|m| m.name_label)),
        numbers(ride::model(veh))
    );
}

/// The numbers of a model's data that are no addresses, no lengths and not 0 (`offset:value`, hex).
fn numbers(model: usize) -> String {
    let mut line = String::new();
    if model == 0 || !model.is_multiple_of(8) {
        return String::from("not read");
    }
    for off in (0..MODEL_BYTES).step_by(8) {
        if !memok::readable(model + off, 8) {
            line += " (no further)";
            break;
        }
        // SAFETY: just checked readable, and aligned.
        let v = unsafe { core::ptr::read_volatile((model + off) as *const u64) };
        if engine::plausible(v as usize) {
            continue;
        }
        for (k, v) in [(0, v as u32), (4, (v >> 32) as u32)] {
            if telling(v) {
                line += &format!(" {:x}:{v:x}", off + k);
            }
        }
    }
    line
}

/// Not 0, and not plainly a length or a part (a number with many bits that reads as a small one).
fn telling(v: u32) -> bool {
    let f = f32::from_bits(v).abs();
    v != 0 && !((1e-4..1e5).contains(&f) && v.count_ones() > 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_that_may_be_flags_are_told() {
        for v in [1u32, 7, 0x0000_0400, 0x8000_0001, 0x4000_0000, 0xFFFF_FFFF] {
            assert!(telling(v), "{v:#x}");
        }
        for v in [0, 1.0f32.to_bits(), 0.35f32.to_bits(), (-12.7f32).to_bits()] {
            assert!(!telling(v), "{v:#x}");
        }
    }

    #[test]
    fn a_task_has_its_first_and_last_time() {
        let mut t = Tasks::NEW;
        t.note(157, 100);
        t.note(46, 200);
        t.note(157, 5600);
        t.unlocked_ms = 5700;
        let line = t.line(6000);
        assert!(line.contains("for 6.0 s, unlocked after 5.7 s"), "{line}");
        assert!(line.contains("157 (0.1, 5.6) 46 (0.2, 0.2)"), "{line}");
        for k in 0..100 {
            t.note(300 + k, 1);
        }
        assert_eq!(t.n, TASKS);
    }
}
