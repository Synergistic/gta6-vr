//! The player's strands of hair, left out before the eyes.
//!
//! Hair made of single strands is not drawn with the parts of a person (handsonly.rs): while the game
//! gets a person ready for the frame's views, one function goes through its components that have such
//! hair and puts a record for each into a list of its own ([`HAIR_RVA`], [`PUT_RVA`]); the strands are
//! worked out and drawn from that list, later and by themselves. So neither leaving out the parts nor
//! cutting them touches them, and the head's shrunk bone only draws their roots together: a tuft hung
//! from the neck before the player's eyes (run 54, in a car, seen from a little farther back).
//!
//! Both found by reading the code of build 1.0.2.1. A record says for which views it is, one bit each
//! for the main picture, the shadows and the others; the game works out those bits for each component
//! from the views the person is in ([`MAIN_BIT`]). So:
//! - the head whole elsewhere (handsonly.rs `head_out`): its hair without the main picture's bit: it is
//!   in the shadows and the mirrors, as for somebody the camera does not see;
//! - its bone shrunk: no record at all, as there is no head for the hair to be on;
//! - hair of what else is not drawn (`body_shown`): without the main picture's bit.
//!
//! Nothing of the game's is written but that bit, in a record that the game makes anew on its stack
//! for every component; what is worn and the hair's own data stay as they are.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::engine::{plausible, rd};

use crate::handsonly::{Bits, Mode, CLOTHS_OF, DATA};
use crate::relay::{Moved, Relay};

/// The function that puts a person's hair into the list for a frame (image RVA). Five arguments: the
/// entity, its draw handler (rdx), a place, a number, the frame's views it is in, one bit each. Two
/// calls: in the handler's own slot +0x10 (image +0x35B44D2; the player's) and for another kind of
/// person (+0x3AE52A). Found from the draw flags of hair (image +0x3B10A5, known from the emulator's
/// own fix of the hair's shadow, see `hair_sun_shadow` of the host), which are made in it. It reads the
/// same mask of components as the cloth does, [`CLOTHS_OF`], in the render data as drawn.
const HAIR_RVA: u32 = 0x003B_0180;
/// push rbp, r15, r14, r13, r12, rsi, rdi, rbx; sub rsp, 0x448
const HAIR_CODE: [u8; 19] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x48,
    0x04, 0x00, 0x00,
];
/// The function that takes one component's record (rcx), called there alone (image +0x3B1430), and a
/// box that grows with it (rdx).
const PUT_RVA: u32 = 0x02BD_4010;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx; sub rsp, 0x2A8
const PUT_CODE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xA8,
    0x02, 0x00, 0x00,
];
/// In the record: its flags. Bits 8 to 13: the component (image +0x3B11B5). Bit 18: it is in the main
/// picture's view (+0x3B11A1 to +0x3B11B8, by the bit of image +0x98E6410, which image +0x2607B90
/// gives to the phases of the kinds 0x23 and 0x41 to 0x52: the main picture's, as in handsonly.rs);
/// without it the record does not get the main picture's list (+0x2BD43FD, +0x2BD460C). Bit 23: it is
/// worked out for the views that are none of the known ones (+0x2BD45E4, +0x2BD4659). Bits 19 to 21 are
/// the shadows, the mirrors and another kind's. The flags are the person's, kept from one component to
/// the next but for 8 to 13 and 16 to 18: what is taken from them is put back after each.
const FLAGS: usize = 0x30;
const MAIN_BIT: u32 = 1 << 18;
const OTHER_BIT: u32 = 1 << 23;

static HAIR: Relay = Relay::new(
    HAIR_RVA,
    &HAIR_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRHAIR\0\0"),
);
static PUT: Relay = Relay::new(
    PUT_RVA,
    &PUT_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRHAIRPT"),
);

/// Not asked again for this long (us), it is over.
const ASKED_US: u64 = 400_000;
/// Between two looks at what is worn, when nothing seems changed (us).
const LOOK_US: u64 = 1_000_000;
/// Lines in the log, at most, and between two that only count (us).
const LINES: u32 = 30;
const COUNT_US: u64 = 60_000_000;
const COUNTS: u32 = 8;

const WORDS: usize = core::mem::size_of::<Bits>() / 4;

/// The player's draw handler while there is something to leave out (0: nothing), when that was last
/// said, the render data it was made for (as made and as drawn), and the components: of the head that
/// is hidden, and of what else is not before the eyes.
static WHOSE: AtomicUsize = AtomicUsize::new(0);
static ASKED: AtomicU64 = AtomicU64::new(0);
static FOR: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static HEAD: [AtomicU32; WORDS] = [const { AtomicU32::new(0) }; WORDS];
static REST: [AtomicU32; WORDS] = [const { AtomicU32::new(0) }; WORDS];
/// Whether the head is hidden.
static HIDDEN: AtomicBool = AtomicBool::new(false);
static TRIED: AtomicBool = AtomicBool::new(false);
static IN: AtomicBool = AtomicBool::new(false);

/// For the log: records of the player's not passed on, and without the main picture; calls for it.
static GONE: AtomicU32 = AtomicU32::new(0);
static UNSEEN: AtomicU32 = AtomicU32::new(0);
static CALLS: AtomicU32 = AtomicU32::new(0);

/// A call of [`HAIR_RVA`] for the player under way: where on its thread's stack (0: free; 1: being
/// taken), the components that get no record and those that get one without the main picture.
/// What it calls finds it by its own place on the same stack.
struct Inside {
    at: AtomicUsize,
    none: [AtomicU32; WORDS],
    unseen: [AtomicU32; WORDS],
}
static INSIDE: [Inside; 8] = [const {
    Inside {
        at: AtomicUsize::new(0),
        none: [const { AtomicU32::new(0) }; WORDS],
        unseen: [const { AtomicU32::new(0) }; WORDS],
    }
}; 8];
/// How far down the stack the record's function can be (0x488, and a list of up to some KB that the
/// game's function makes on the stack).
const INSIDE_MOST: usize = 0x4000;

/// What is done with the hair of one component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Stays,
    /// Not in the main picture.
    Unseen,
    Gone,
}

fn load(from: &[AtomicU32; WORDS]) -> Bits {
    core::array::from_fn(|w| from[w].load(Ordering::Relaxed))
}

fn store(to: &[AtomicU32; WORDS], bits: &Bits) {
    for (t, b) in to.iter().zip(bits) {
        t.store(*b, Ordering::Relaxed);
    }
}

/// The components that get no record, and those that get one without the main picture. `whole`: the
/// head is whole in the other views; `known`: this is the dressing that was looked at (if not, all its
/// hair counts as the head's: rather none for a moment than any before the eyes).
fn split(head: Bits, rest: Bits, hidden: bool, whole: bool, known: bool) -> [Bits; 2] {
    const ALL: Bits = [u32::MAX; WORDS];
    const NO: Bits = [0; WORDS];
    let head = match (hidden, known) {
        (false, _) => NO,
        (true, true) => head,
        (true, false) => ALL,
    };
    let rest = if known { rest } else { ALL };
    if whole {
        [NO, core::array::from_fn(|w| head[w] | rest[w])]
    } else {
        [head, rest]
    }
}

fn enter(at: usize, [none, unseen]: &[Bits; 2]) -> Option<&'static Inside> {
    let s = INSIDE.iter().find(|s| {
        s.at.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
    })?;
    store(&s.none, none);
    store(&s.unseen, unseen);
    s.at.store(at, Ordering::Release);
    Some(s)
}

/// What becomes of component `i` in the call this is in (`here`: a place on this thread's stack).
fn fate(here: usize, i: u32) -> Fate {
    let has = |b: &[AtomicU32; WORDS]| {
        b.get(i as usize / 32)
            .is_some_and(|w| w.load(Ordering::Relaxed) & (1 << (i % 32)) != 0)
    };
    INSIDE
        .iter()
        .find(|s| {
            let at = s.at.load(Ordering::Acquire);
            at > here && at - here < INSIDE_MOST
        })
        .map_or(Fate::Stays, |s| {
            if has(&s.none) {
                Fate::Gone
            } else if has(&s.unseen) {
                Fate::Unseen
            } else {
                Fate::Stays
            }
        })
}

/// A place on this thread's stack, now.
#[inline(always)]
fn stack_here() -> usize {
    let here = 0u8;
    core::hint::black_box(&here) as *const u8 as usize
}

fn asked(now: u64) -> bool {
    let at = ASKED.load(Ordering::Relaxed);
    at != 0 && now.saturating_sub(at) < ASKED_US
}

/// Whether the hair of this person's hidden head is seen to now (handsonly.rs: else the head is not
/// whole anywhere).
pub fn at_it(handler: usize, now: u64) -> bool {
    IN.load(Ordering::Acquire)
        && handler != 0
        && WHOSE.load(Ordering::Acquire) == handler
        && HIDDEN.load(Ordering::Relaxed)
        && asked(now)
}

unsafe extern "system" fn hair_detour(
    entity: usize,
    handler: usize,
    a3: usize,
    a4: usize,
    views: usize,
) -> usize {
    let original = HAIR.original();
    if original == 0 {
        return 0;
    }
    let f: unsafe extern "system" fn(usize, usize, usize, usize, usize) -> usize =
        core::mem::transmute(original);
    if handler == 0 || handler != WHOSE.load(Ordering::Acquire) {
        return f(entity, handler, a3, a4, views);
    }
    let now = viper_rt::sys::now_us();
    if !asked(now) {
        return f(entity, handler, a3, a4, views);
    }
    CALLS.fetch_add(1, Ordering::Relaxed);
    let data = rd::<usize>(handler + DATA[1]);
    let known = FOR.iter().any(|d| d.load(Ordering::Relaxed) == data);
    let what = split(
        load(&HEAD),
        load(&REST),
        HIDDEN.load(Ordering::Relaxed),
        crate::handsonly::head_out(now),
        known,
    );
    // (Below this place on the stack is all that the call does. No room: none of its hair, as for
    // somebody who has none.)
    let Some(s) = enter(stack_here(), &what) else {
        return 0;
    };
    let r = f(entity, handler, a3, a4, views);
    s.at.store(0, Ordering::Release);
    r
}

unsafe extern "system" fn put_detour(record: usize, area: usize) -> usize {
    let original = PUT.original();
    if original == 0 {
        return 0;
    }
    let f: unsafe extern "system" fn(usize, usize) -> usize = core::mem::transmute(original);
    if plausible(record) {
        let flags = rd::<u32>(record + FLAGS);
        match fate(stack_here(), (flags >> 8) & 0x3F) {
            Fate::Stays => return f(record, area),
            Fate::Gone => {
                GONE.fetch_add(1, Ordering::Relaxed);
                return 0;
            }
            Fate::Unseen => {
                UNSEEN.fetch_add(1, Ordering::Relaxed);
                // (The record is the caller's own, on its stack.)
                let at = (record + FLAGS) as *mut u32;
                at.write_unaligned(flags & !(MAIN_BIT | OTHER_BIT));
                let r = f(record, area);
                at.write_unaligned(flags);
                return r;
            }
        }
    }
    f(record, area)
}

/// What the timer remembers between its runs.
pub struct State {
    key: u64,
    mode: Option<Mode>,
    hidden: bool,
    looked: u64,
    said: String,
    lines: u32,
    counts: u32,
    counted_us: u64,
}

impl State {
    pub const fn new() -> State {
        State {
            key: 0,
            mode: None,
            hidden: false,
            looked: 0,
            said: String::new(),
            lines: 0,
            counts: 0,
            counted_us: 0,
        }
    }
}

/// Every run of the timer. `first`: it is seen with the player's own eyes; `mode`: how much of the body
/// is drawn (`None`: none of it, by other means); `hidden`: the head is not to be seen. What there is
/// to tell, once.
///
/// # Safety
/// On the home thread; `ped` is the player's own character. Patches the game's code the first time.
pub unsafe fn keep(
    st: &mut State,
    first: bool,
    mode: Option<Mode>,
    hidden: bool,
    ped: usize,
    now: u64,
) -> Option<String> {
    if !first || (mode == Some(Mode::Full) && !hidden) {
        off();
        st.key = 0;
        return None;
    }
    if !TRIED.swap(true, Ordering::AcqRel) {
        let hair = HAIR.install(hair_detour as *const () as usize);
        let put = PUT.install(put_detour as *const () as usize);
        let ok = hair.is_ok() && put.is_ok();
        IN.store(ok, Ordering::Release);
        let word = |r: &Result<&'static str, String>| match r {
            Ok(how) => String::from(*how),
            Err(e) => format!("NOT in: {e}"),
        };
        let line = format!(
            "the strands of hair: detour {}, one part's: {}{}",
            word(&hair),
            word(&put),
            if ok {
                ""
            } else {
                ": your own may be seen before your eyes"
            }
        );
        if !ok {
            HAIR.release();
            PUT.release();
        }
        return Some(line);
    }
    if !IN.load(Ordering::Acquire) {
        return None;
    }
    let (handler, data, key) = match crate::handsonly::who(ped) {
        Ok(w) => w,
        Err(_) => {
            off();
            st.key = 0;
            return None;
        }
    };
    let mut line = None;
    if (key, mode, hidden) != (st.key, st.mode, st.hidden)
        || now.saturating_sub(st.looked) >= LOOK_US
    {
        (st.key, st.mode, st.hidden, st.looked) = (key, mode, hidden, now);
        // (What is drawn can be the older of the two while the clothes change: what is of the head in
        // either is the head's.)
        // (All of it drawn by no means: as with less than the trunk, no hair of anything.)
        let told = crate::handsonly::of_the_head(data[0], mode.or(Some(Mode::Hands)));
        let other = if data[1] == data[0] {
            None
        } else {
            crate::handsonly::of_the_head(data[1], mode.or(Some(Mode::Hands))).ok()
        };
        let what = match told {
            Ok(mut of) => {
                for (a, b) in of.iter_mut().zip(other.unwrap_or_default()) {
                    a.iter_mut().zip(b).for_each(|(a, b)| *a |= b);
                }
                store(&HEAD, &of[0]);
                store(&REST, &of[1]);
                FOR[0].store(data[0], Ordering::Relaxed);
                FOR[1].store(other.map_or(0, |_| data[1]), Ordering::Relaxed);
                let has: Bits = rd(data[0] + CLOTHS_OF);
                let hex = |b: Bits| (u64::from(b[1] & has[1]) << 32) | u64::from(b[0] & has[0]);
                format!(
                    "parts that may have strands of hair {:#x}; of the head {:#x}{}; of what else is not shown {:#x}",
                    hex([u32::MAX; WORDS]),
                    hex(of[0]),
                    if hidden { ", hidden" } else { ", shown" },
                    hex(of[1])
                )
            }
            Err(why) => {
                // (Not told apart: all of it, until it is.)
                FOR.iter().for_each(|d| d.store(0, Ordering::Relaxed));
                format!("hair: none of yours is drawn before your eyes: {why}")
            }
        };
        if what != st.said && st.lines < LINES {
            st.said.clone_from(&what);
            st.lines += 1;
            line = Some(what);
        }
    }
    HIDDEN.store(hidden, Ordering::Relaxed);
    ASKED.store(now.max(1), Ordering::Relaxed);
    WHOSE.store(handler, Ordering::Release);
    if line.is_none()
        && st.counts < COUNTS
        && now.saturating_sub(st.counted_us) >= COUNT_US
        && CALLS.load(Ordering::Relaxed) >= 100
    {
        (st.counts, st.counted_us) = (st.counts + 1, now);
        line = Some(format!(
            "strands of hair: asked for the player {} times; records left out {}, kept from the main picture alone {}",
            CALLS.load(Ordering::Relaxed),
            GONE.load(Ordering::Relaxed),
            UNSEEN.load(Ordering::Relaxed)
        ));
    }
    line
}

/// The hair as the game has it, from the next frame on. Any thread.
pub fn off() {
    WHOSE.store(0, Ordering::Release);
    ASKED.store(0, Ordering::Relaxed);
}

/// On unload: the game's functions as they were.
pub fn unload() {
    off();
    HAIR.release();
    PUT.release();
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAIR_OF: Bits = [0x1C000, 0];
    const COAT: Bits = [0x20, 0];
    const NO: Bits = [0; WORDS];
    const ALL: Bits = [u32::MAX; WORDS];

    #[test]
    fn the_heads_hair_goes_as_the_head_does() {
        // The bone shrunk: none. The head whole elsewhere: not before the eyes.
        assert_eq!(split(HAIR_OF, NO, true, false, true), [HAIR_OF, NO]);
        assert_eq!(split(HAIR_OF, NO, true, true, true), [NO, HAIR_OF]);
        // The head shown: its hair goes only with what else is not shown.
        assert_eq!(split(HAIR_OF, COAT, false, false, true), [NO, COAT]);
        assert_eq!(split(HAIR_OF, COAT, true, true, true), [NO, [0x1C020, 0]]);
    }

    #[test]
    fn other_clothes_have_no_hair_until_they_are_looked_at() {
        assert_eq!(split(HAIR_OF, NO, true, false, false), [ALL, ALL]);
        assert_eq!(split(HAIR_OF, NO, false, false, false), [NO, ALL]);
    }

    #[test]
    fn a_record_finds_the_call_it_is_in() {
        // (No address of a real stack.)
        let at = 0x7100_0000;
        let s = enter(at, &[[1 << 14, 0], [1 << 5, 1]]).unwrap();
        assert_eq!(fate(at - 0x500, 14), Fate::Gone);
        assert_eq!(fate(at - 0x500, 5), Fate::Unseen);
        assert_eq!(fate(at - 0x500, 32), Fate::Unseen);
        assert_eq!(fate(at - 0x500, 15), Fate::Stays);
        // Somebody else's: another thread's stack, or a call that is not inside it.
        assert_eq!(fate(at - INSIDE_MOST, 14), Fate::Stays);
        assert_eq!(fate(at + 8, 14), Fate::Stays);
        s.at.store(0, Ordering::Release);
        assert_eq!(fate(at - 0x500, 14), Fate::Stays);
    }

    #[test]
    fn nothing_is_left_out_once_it_is_off() {
        assert!(!at_it(0, 1) && !at_it(0x1000, 1));
        assert!(!asked(1));
    }
}
