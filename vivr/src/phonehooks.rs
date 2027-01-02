//! The functions of the game that the phone's watcher (phonewatch.rs) and the VR app on the phone
//! (phoneapp.rs) listen in on. A function can be passed through only once, so it is done here for
//! both: each detour says what it saw and then does what the function did.
//!
//! | Function | Told to |
//! |---|---|
//! | a list was emptied | both (the home screen's list of tiles begins to be filled) |
//! | something was put in a list | the watcher |
//! | a text was made | both (the list of tiles is done) |
//! | an event was queued | the watcher, phoneleave.rs (the last step back), phoneready.rs (a scan is done) |
//! | a script asks for its next event | the app |
//! | a picture is asked for, is it there, how large is it | the app (for its icon only) |

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::engine::plausible;
use viper_rt::script;

use crate::phoneui::{self, Event, Live, Mem};
use crate::relay::{Moved, Relay};
use crate::{phoneapp, phoneblack, phoneleave, phoneready, phonewatch};

static CLEARED: Relay = Relay::new(
    phoneui::CLEARED,
    &phoneui::CLEARED_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHCLR\0"),
);
static APPENDED: Relay = Relay::new(
    phoneui::APPENDED,
    &phoneui::APPENDED_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHAPP\0"),
);
static CREATE_TEXT: Relay = Relay::new(
    phoneui::CREATE_TEXT,
    &phoneui::CREATE_TEXT_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHTXT\0"),
);
static ENQUEUE: Relay = Relay::new(
    phoneui::ENQUEUE,
    &phoneui::ENQUEUE_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHENQ\0"),
);
static PEEK: Relay = Relay::new(
    phoneui::PEEK,
    &phoneui::PEEK_CODE,
    Moved::ShortJsLast,
    u64::from_le_bytes(*b"VRPHPEK\0"),
);
static PICTURE: Relay = Relay::new(
    phoneui::PICTURE,
    &phoneui::PICTURE_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHPIC\0"),
);
static PICTURE_READY: Relay = Relay::new(
    phoneui::PICTURE_READY,
    &phoneui::PICTURE_READY_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHRDY\0"),
);
static PICTURE_SIZE: Relay = Relay::new(
    phoneui::PICTURE_SIZE,
    &phoneui::PICTURE_SIZE_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPHSIZ\0"),
);

/// The id of the script that filled the home screen's list last.
static HOME_SCRIPT: AtomicU32 = AtomicU32::new(0);
/// The home screen whose list is being filled (its fields; 0: none), and since when.
static FILLING: AtomicUsize = AtomicUsize::new(0);
static FILLING_US: AtomicU64 = AtomicU64::new(0);

/// The id of the script that made the home screen (0: not seen yet).
pub fn home_script() -> u32 {
    HOME_SCRIPT.load(Ordering::Relaxed)
}

/// Whether the list has been filling for longer than `most` and its end was not seen; it is not
/// waited for any more then. (So it is each time the phone goes away: the script empties the list
/// then, twice, and fills it no more.)
pub fn filling_late(now_us: u64, most: u64) -> bool {
    let since = FILLING_US.load(Ordering::Relaxed);
    let late = FILLING.load(Ordering::Acquire) != 0 && now_us.saturating_sub(since) > most;
    if late {
        FILLING.store(0, Ordering::Release);
    }
    late
}

// --- The code the two rely on ----------------------------------------------------------------------

/// Which of [`phoneui::CODE`] are as expected (a bit each) and which begin with a jump, as they
/// were before this copy changed any of them.
static GOOD: AtomicU32 = AtomicU32::new(0);
static JUMPS: AtomicU32 = AtomicU32::new(0);
static LOOKED: AtomicBool = AtomicBool::new(false);

/// Looks at the code, the first time it is asked for. Home thread.
pub fn code() -> (u32, u32) {
    if !LOOKED.swap(true, Ordering::Relaxed) {
        let base = viper_rt::hooks::game_base();
        for (i, (_, rva, hex)) in phoneui::CODE.iter().enumerate() {
            let to = match phoneui::code_is(&Live, base + *rva as usize, hex) {
                Some(true) => &GOOD,
                None => &JUMPS,
                Some(false) => continue,
            };
            to.fetch_or(1 << i, Ordering::Relaxed);
        }
    }
    (GOOD.load(Ordering::Relaxed), JUMPS.load(Ordering::Relaxed))
}

/// Whether the code at `rva` is as expected, or passed through here.
pub fn usable(rva: u32) -> bool {
    let (good, _) = code();
    let ours = [&CLEARED, &APPENDED, &CREATE_TEXT, &ENQUEUE, &PEEK]
        .into_iter()
        .chain([&PICTURE, &PICTURE_READY, &PICTURE_SIZE])
        .any(|r| r.rva == rva && r.installed());
    ours || phoneui::CODE
        .iter()
        .position(|c| c.1 == rva)
        .is_some_and(|i| good >> i & 1 == 1)
}

// --- In and out ------------------------------------------------------------------------------------

type Way = (&'static str, &'static Relay, usize);

fn filling() -> [Way; 2] {
    [
        ("emptied", &CLEARED, cleared_detour as *const () as usize),
        (
            "text",
            &CREATE_TEXT,
            create_text_detour as *const () as usize,
        ),
    ]
}

/// Puts in what the watcher listens to; how it went, for the log.
///
/// # Safety
/// On the home thread, in the game.
pub unsafe fn watch() -> String {
    code();
    let mut how = String::new();
    let own = [
        ("grown", &APPENDED, appended_detour as *const () as usize),
        ("event", &ENQUEUE, enqueue_detour as *const () as usize),
    ];
    for (name, relay, to) in filling().into_iter().chain(own) {
        // (The relay checks the code before it changes the entry, and each detour has the
        // function's signature and calls it with what it was given.)
        match relay.install(to) {
            Ok(s) => how.push_str(&format!("; {name}: {s}")),
            Err(e) => how.push_str(&format!("; {name}: NOT watched ({e})")),
        }
    }
    how
}

/// Puts in what the app needs, all of it or as much as went in before the first that did not.
///
/// # Safety
/// On the home thread, in the game.
pub unsafe fn serve() -> Result<(), String> {
    code();
    let own = [
        ("next event", &PEEK, peek_detour as *const () as usize),
        ("picture", &PICTURE, picture_detour as *const () as usize),
        (
            "picture ready",
            &PICTURE_READY,
            picture_ready_detour as *const () as usize,
        ),
        (
            "picture's size",
            &PICTURE_SIZE,
            picture_size_detour as *const () as usize,
        ),
    ];
    for (name, relay, to) in filling().into_iter().chain(own) {
        // (As above.)
        relay.install(to).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

/// The game's functions run as they were from now on.
pub fn unload() {
    for r in [
        &CLEARED,
        &APPENDED,
        &CREATE_TEXT,
        &ENQUEUE,
        &PEEK,
        &PICTURE,
        &PICTURE_READY,
        &PICTURE_SIZE,
    ] {
        r.release();
    }
}

// --- The detours -----------------------------------------------------------------------------------

/// The id of the script that runs on this thread (0: none).
fn script_now() -> u32 {
    // SAFETY: on a game thread, in a game that VIper checked; it only answers.
    unsafe { script::current() }.unwrap_or(0)
}

/// What the function of a relay does, with its one argument.
fn pass(relay: &Relay, arg: usize) -> usize {
    let original = relay.original();
    if original == 0 {
        return 0;
    }
    // SAFETY: the relay's copy of the function's start, which goes on in the function itself; the
    // functions this is for take one pointer.
    unsafe { core::mem::transmute::<usize, extern "C" fn(usize) -> usize>(original)(arg) }
}

extern "C" fn cleared_detour(field: usize) -> usize {
    if let Some((home, at)) = phoneui::home_of_field(&Live, field) {
        let script = script_now();
        if at == phoneui::TILES_AT[0] {
            let now = viper_rt::sys::now_us();
            phoneblack::emptied(now);
            HOME_SCRIPT.store(script, Ordering::Relaxed);
            FILLING_US.store(now, Ordering::Relaxed);
            FILLING.store(home, Ordering::Release);
            phoneapp::emptied();
        }
        phonewatch::emptied(at, script);
    }
    pass(&CLEARED, field)
}

extern "C" fn appended_detour(field: usize) -> usize {
    if let Some((home, at)) = phoneui::home_of_field(&Live, field) {
        if at == phoneui::TILES_AT[0] && FILLING.load(Ordering::Acquire) != 0 {
            // Where it is now, should the collector have moved it since.
            FILLING.store(home, Ordering::Release);
        }
        phonewatch::grown(home, at);
    }
    pass(&APPENDED, field)
}

/// The first three arguments of a script command's call (0 where there are fewer).
fn first_args(m: &impl Mem, ctx: usize) -> [u32; 3] {
    let n = m.u32(ctx + 0x10).unwrap_or(0);
    let Some(args) = m.ptr(ctx) else {
        return [0; 3];
    };
    core::array::from_fn(|i| {
        if (i as u32) < n {
            m.u32(args + 8 * i).unwrap_or(0)
        } else {
            0
        }
    })
}

extern "C" fn create_text_detour(ctx: usize) -> usize {
    // (One load for every text that is made while no list of the phone's is being filled.)
    let home = FILLING.load(Ordering::Acquire);
    if home != 0 {
        let text = first_args(&Live, ctx)
            .into_iter()
            .find(|a| phoneui::CARD_TEXTS.contains(a));
        if let Some(text) = text {
            FILLING.store(0, Ordering::Release);
            phonewatch::done(home, text);
            // After the watcher, which writes the list as the game made it.
            phoneapp::filled();
        }
    }
    pass(&CREATE_TEXT, ctx)
}

/// The phone's events pass here (phoneready.rs).
pub fn sees_events() -> bool {
    ENQUEUE.installed()
}

extern "C" fn enqueue_detour(queue: usize, channel: u32, event: *const Event, r9: usize) -> usize {
    if channel == phoneui::CHANNEL && plausible(event as usize) {
        // SAFETY: the caller's own record, which the function copies next.
        let e = unsafe { event.read_unaligned() };
        let now_us = viper_rt::sys::now_us();
        phoneleave::event(&e, now_us);
        phoneready::event(&e, now_us);
        phonewatch::queued(e, script_now());
    }
    let original = ENQUEUE.original();
    if original == 0 {
        return 0;
    }
    type Enqueue = extern "C" fn(usize, u32, *const Event, usize) -> usize;
    // SAFETY: the relay's copy of the function's start, with what it was called with.
    unsafe { core::mem::transmute::<usize, Enqueue>(original)(queue, channel, event, r9) }
}

/// `void(Ctx*)`, a script command's handler: the channel and where the event goes are its
/// arguments, whether there is one its result.
extern "C" fn peek_detour(ctx: usize) -> usize {
    // What it was asked, before it runs: the result may lie where the arguments were.
    // SAFETY: the script machine's own call, its words as every command reads them.
    let asked = unsafe {
        let word = |at: usize| (at as *const u64).read_unaligned();
        let args = word(ctx) as usize;
        let count = ((ctx + 0x10) as *const u32).read_unaligned();
        (count >= 2 && plausible(args) && word(args) as u32 == phoneui::CHANNEL)
            .then(|| (word(args + 8) as usize, word(ctx + 8) as usize))
    };
    let r = pass(&PEEK, ctx);
    if let Some((record, result)) = asked {
        // SAFETY: the command has just written its result there.
        let there = plausible(result) && unsafe { (result as *const u8).read() } != 0;
        phoneapp::peeked(Some(record).filter(|r| there && plausible(*r)));
    }
    r
}

/// `image*(context*, data*, u64 key, float4* rectangle)`.
extern "C" fn picture_detour(context: usize, data: usize, key: u64, place: usize) -> usize {
    if let Some(image) = phoneapp::icon_image(context, data, key, place) {
        return image;
    }
    let original = PICTURE.original();
    if original == 0 {
        return 0;
    }
    type Picture = extern "C" fn(usize, usize, u64, usize) -> usize;
    // SAFETY: as above.
    unsafe { core::mem::transmute::<usize, Picture>(original)(context, data, key, place) }
}

/// `bool(reference*)`, the key at +8.
extern "C" fn picture_ready_detour(reference: usize) -> usize {
    // SAFETY: the caller's own reference, whose key the function reads too.
    if plausible(reference)
        && phoneapp::is_icon(unsafe { ((reference + 8) as *const u64).read_unaligned() })
    {
        return 1;
    }
    pass(&PICTURE_READY, reference)
}

/// `void(float2* out, u64 key)`.
extern "C" fn picture_size_detour(out: *mut [f32; 2], key: u64) -> usize {
    // (Two numbers of 4 bytes: they need not lie at a multiple of 8.)
    if phoneapp::is_icon(key) && phoneui::may_lie(out as usize, 4) {
        let side = crate::phonepage::ICON as f32;
        // SAFETY: the caller's own two numbers, which the function writes too.
        unsafe { out.write_unaligned([side; 2]) };
        return out as usize;
    }
    let original = PICTURE_SIZE.original();
    if original == 0 {
        return 0;
    }
    type Size = extern "C" fn(*mut [f32; 2], u64) -> usize;
    // SAFETY: as above.
    unsafe { core::mem::transmute::<usize, Size>(original)(out, key) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phoneui::tests::Fake;

    #[test]
    fn a_command_s_arguments_are_read_no_further_than_they_go() {
        let m = Fake::default();
        let (ctx, args) = (0x10_0000, 0x20_0000);
        m.put64(ctx, args as u64);
        m.put32(ctx + 0x10, 2);
        for i in 0..3 {
            m.put64(args + 8 * i, 0xCC80_8DDD + i as u64);
        }
        assert_eq!(first_args(&m, ctx), [0xCC80_8DDD, 0xCC80_8DDE, 0]);
        m.put64(ctx, 0);
        assert_eq!(first_args(&m, ctx), [0; 3]);
    }

    #[test]
    fn every_way_in_has_its_own_mark_and_enough_room() {
        let all = [
            &CLEARED,
            &APPENDED,
            &CREATE_TEXT,
            &ENQUEUE,
            &PEEK,
            &PICTURE,
            &PICTURE_READY,
            &PICTURE_SIZE,
        ];
        for (i, r) in all.iter().enumerate() {
            assert!(r.prologue.len() >= 14);
            assert!(all[..i].iter().all(|o| o.mark != r.mark && o.rva != r.rva));
            assert!(phoneui::CODE.iter().any(|c| c.1 == r.rva));
        }
        assert!(phoneui::CODE.len() <= 32);
    }
}
