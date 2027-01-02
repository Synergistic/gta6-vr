//! Which of the game's screen effects (its "animpostfx") were on, and when, for the log.
//!
//! Run 65, two recordings of a long run on foot (hunt_039 and 040): the picture's border blurred, with
//! red and blue fringes, and fading at the end of both, though our modifier (sharp.rs) was in its slot all
//! the time. Nothing in the log said what it was: a screen effect is not in the scripts' slot, so ours does not
//! reach it. That one is left out now (breathless.rs); the log is to name any other.
//!
//! So here each effect is looked at ten times a second while `sharp` is on, and told once it is over: its name,
//! for how long, and the stamina and health with it. Those looked at are the ones known by name, and whatever
//! else was started (phoneblack.rs passes every start on). Nothing is changed.

use alloc::format;
use alloc::string::String;
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use viper_rt::command::Args;

use crate::grab;
use crate::memok::readable;

/// The game's script commands used here: their hash and their handler (1.0.2.1), which names itself with
/// that hash. The first: u32 name -> bool, whether that effect is on (image +0x313300). The second: a
/// person's handle -> f32, its stamina. Both only read.
const PLAYING: (u64, usize) = (0x651F_95D8_1107_C58A, 0x03C0_D5F0);
const STAMINA: (u64, usize) = (0x76C5_574A_88A5_E358, 0x04BC_D8D0);

/// The player's own effects by name. The hashes stand in the game's code (image +0x246D290, +0x19712C4,
/// +0x26DA008); these names are the ones whose hash (joaat) they are.
const NAMED: [(u32, &str); 5] = [
    (crate::breathless::EFFECT, "player_staminadepleted"),
    (0x96E6_009F, "player_staminalow"),
    (0x2772_8287, "player_healthlow"),
    (0x27B8_6BE7, "player_healthlowcritical"),
    (0x078D_D526, "player_healthhit"),
];
/// Others that were started, by their name's hash (0: free).
const OTHERS: usize = 24;
static STARTED: [AtomicU32; OTHERS] = [const { AtomicU32::new(0) }; OTHERS];

const LOOK_US: u64 = 100_000;
/// On for this long, it is told before it is over.
const LONG_US: u64 = 10_000_000;
/// Lines in all, of one with a name, and of any other.
const LINES: u32 = 20;
const LINES_NAMED: u32 = 5;
const LINES_OTHER: u32 = 2;

/// (phoneblack.rs, on a game thread) This effect is started.
pub fn started(name: u32) {
    if name == 0 || NAMED.iter().any(|n| n.0 == name) {
        return;
    }
    for s in &STARTED {
        match s.compare_exchange(0, name, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(other) if other == name => return,
            Err(_) => {}
        }
    }
}

/// One effect as the looks found it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct One {
    /// When it came (us, 0: it is not on), and when it was last seen on.
    since: u64,
    seen: u64,
    /// The stamina as it came.
    stamina: f32,
    /// It was told while on; and how often it was told.
    long: bool,
    told: u32,
}

/// What there is to tell of one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tell {
    /// It is over, after so long (us).
    Over(u64),
    /// It has been on for so long, and still is.
    Still(u64),
}

impl One {
    const NEW: One = One {
        since: 0,
        seen: 0,
        stamina: 0.0,
        long: false,
        told: 0,
    };

    fn look(&mut self, on: bool, stamina: f32, now: u64) -> Option<Tell> {
        if on {
            if self.since == 0 {
                (self.since, self.stamina, self.long) = (now.max(1), stamina, false);
            }
            self.seen = now;
            let for_us = now - self.since.min(now);
            if for_us < LONG_US || self.long {
                return None;
            }
            self.long = true;
            return Some(Tell::Still(for_us));
        }
        let since = core::mem::replace(&mut self.since, 0);
        (since != 0).then(|| Tell::Over(self.seen.saturating_sub(since)))
    }
}

struct State {
    all: [One; NAMED.len() + OTHERS],
    looked_us: u64,
    lines: u32,
}

struct Cell(RefCell<State>);
// SAFETY: reached only from VIper's home thread (the timer), one call at a time.
unsafe impl Sync for Cell {}

static S: Cell = Cell(RefCell::new(State {
    all: [One::NEW; NAMED.len() + OTHERS],
    looked_us: 0,
    lines: 0,
}));

/// Both commands are where they were: 0 not looked at, 1 yes, 2 no.
static KNOWN: AtomicU8 = AtomicU8::new(0);

/// Each names itself with its hash near its start.
fn known() -> bool {
    match KNOWN.load(Ordering::Relaxed) {
        0 => {}
        k => return k == 1,
    }
    let base = viper_rt::link::game_base();
    let ok = base != 0
        && [PLAYING, STAMINA].iter().all(|&(hash, rva)| {
            let at = base + rva;
            // SAFETY: only read, where the memory can be.
            readable(at, 0x70)
                && unsafe { core::slice::from_raw_parts(at as *const u8, 0x70) }
                    .windows(8)
                    .any(|w| w == hash.to_le_bytes())
        });
    KNOWN.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
    ok
}

/// This person's stamina, if the game's command for it is where it was.
///
/// # Safety
/// On the home thread; `ped` is the player's own character.
pub unsafe fn stamina(ped: usize) -> Option<f32> {
    known().then(|| grab::run(STAMINA, Args::new().handle(grab::handle(ped)), 1).f32())
}

/// Every run of the timer with VR on; `on`: the setting `sharp`, with our camera on the screen. What there is
/// to tell.
///
/// # Safety
/// On the home thread; `ped` is the player's own character.
pub unsafe fn tick(on: bool, ped: usize, now: u64) -> Option<String> {
    let mut s = S.0.borrow_mut();
    if !on || s.lines >= LINES || now.saturating_sub(s.looked_us) < LOOK_US {
        return None;
    }
    s.looked_us = now;
    let Some(stamina) = stamina(ped) else {
        s.lines = LINES;
        return Some("the game's commands are not where they were: not watched".into());
    };
    for i in 0..s.all.len() {
        let (hash, name) = match NAMED.get(i) {
            Some(&(hash, name)) => (hash, name),
            None => (STARTED[i - NAMED.len()].load(Ordering::Relaxed), ""),
        };
        if hash == 0 {
            continue;
        }
        let playing = grab::run(PLAYING, Args::new().u32(hash), 1).bool();
        let was = s.all[i].stamina;
        let Some(tell) = s.all[i].look(playing, stamina, now) else {
            continue;
        };
        let most = if name.is_empty() {
            LINES_OTHER
        } else {
            LINES_NAMED
        };
        if s.all[i].told >= most {
            continue;
        }
        s.all[i].told += 1;
        s.lines += 1;
        // (One line a run of the timer: another that ended in this same look is told by its next time.)
        let (health, of) = viper_rt::engine::health_and_max(ped);
        return Some(line(hash, name, tell, [was, stamina], [health, of]));
    }
    None
}

fn line(hash: u32, name: &str, tell: Tell, stamina: [f32; 2], health: [f32; 2]) -> String {
    let name = if name.is_empty() {
        "an effect whose name is not known"
    } else {
        name
    };
    let (how, us) = match tell {
        Tell::Over(us) => ("was on until now, for", us),
        Tell::Still(us) => ("is on, so far for", us),
    };
    format!(
        "{name} ({hash:#010x}) {how} {:.1} s; stamina {:.1} as it came, {:.1} now; health {:.0} of {:.0}",
        us as f32 * 1e-6,
        stamina[0],
        stamina[1],
        health[0],
        health[1]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joaat(name: &str) -> u32 {
        let mut h = 0u32;
        for b in name.bytes() {
            h = h.wrapping_add(u32::from(b));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn the_names_are_those_of_the_hashes() {
        for (hash, name) in NAMED {
            assert_eq!(joaat(name), hash, "{name}");
        }
    }

    #[test]
    fn an_effect_is_told_as_it_ends() {
        let mut o = One::NEW;
        assert_eq!(o.look(false, 50.0, 1_000_000), None);
        assert_eq!(o.look(true, 0.0, 2_000_000), None);
        assert_eq!(o.look(true, 3.0, 4_500_000), None);
        assert_eq!(o.stamina, 0.0);
        assert_eq!(o.look(false, 9.0, 4_600_000), Some(Tell::Over(2_500_000)));
        assert_eq!(o.look(false, 9.0, 4_700_000), None);
    }

    #[test]
    fn a_long_one_is_told_once_while_on() {
        let mut o = One::NEW;
        assert_eq!(o.look(true, 0.0, 1), None);
        let long = Some(Tell::Still(LONG_US));
        assert_eq!(o.look(true, 0.0, 1 + LONG_US), long);
        assert_eq!(o.look(true, 0.0, 2 + LONG_US), None);
        assert!(matches!(
            o.look(false, 0.0, 3 + LONG_US),
            Some(Tell::Over(_))
        ));
    }

    #[test]
    fn a_start_is_kept_once_and_a_named_one_not() {
        for name in [7, 9, 7, NAMED[0].0, 0] {
            started(name);
        }
        let kept = |n: u32| {
            let n = |s: &&AtomicU32| s.load(Ordering::Relaxed) == n;
            STARTED.iter().filter(n).count()
        };
        assert_eq!((kept(7), kept(9), kept(NAMED[0].0)), (1, 1, 0));
    }
}
