//! Watches how the game's phone works and writes it to the log (`phone_watch`): what a VR app on
//! the phone has to know before it can be made to work.
//!
//! It changes nothing in the game, on the phone or on the pad. Four functions of the game are
//! passed through (phonehooks.rs) and each does exactly what it did: a list was emptied, something
//! was put in a list, a text was made, an event was queued. What they say goes into a ring without
//! locks or memory asked for, and a timer on the home thread writes it down, at most
//! [`LINES_A_MINUTE`] lines. With the phone out the timer also looks at the home screen and at the
//! handset four times a second, as the script that made the home screen ([`script::run_as`]),
//! with commands that only answer. Every place is read by way of the system ([`phoneui::Live`]).
//!
//! **What is not written**: no text of the player's game but the names of the apps. An item that
//! is not one of the home screen's tiles (a message, a contact) is "an item in an app", without
//! its number.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper::{Flow, Game, Mod};
use viper_rt::command::{self as raw, Args, Handle};
use viper_rt::script::{self, Thread};

use crate::phoneui::{self, native, Event, Live, Mem, Named, Tile, Tiles};
use crate::{phone, phonehooks, vrmenu, Locked};

const TICK_MS: u64 = 50;
const LOOK_US: u64 = 250_000;
/// After an event or with the phone out, this long is watched.
const AWAKE_US: u64 = 5_000_000;
/// A list that is being filled is given this long for its end to be seen.
const FILL_US: u64 = 1_000_000;
/// The handset is given this long to settle in the hand before its place is written.
const SETTLE_US: u64 = 1_500_000;
const MINUTE_US: u64 = 60_000_000;
pub const LINES_A_MINUTE: u32 = 60;

static ON: AtomicBool = AtomicBool::new(false);
/// The timer last said the phone is out.
static OUT: AtomicBool = AtomicBool::new(false);
/// The tiles as they were at the end of the last filling.
static FILLED: Locked<Option<Tiles>> = Locked::new(None);
/// What is pressed now (`vrmenu::pressed`).
static HELD: AtomicU32 = AtomicU32::new(0);

// --- The ring --------------------------------------------------------------------------------------

/// What a game thread or a hook call saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// A list of the home screen was emptied: where in it, by which script.
    Emptied { at: usize, script: u32 },
    /// Something was put at the end of one: where, how many are in it.
    Grown { at: usize, count: u32 },
    /// The text after the tiles was made (which), and the tiles read (how many).
    Full { text: u32, read: u32 },
    /// An event on the phone's channel, by a script or by the interface (0).
    Event { event: Event, script: u32 },
    /// Buttons that went down (the bits of `vrmenu::pressed`).
    Press(u32),
}

impl Note {
    fn pack(self) -> [u64; 3] {
        let two = |a: u32, b: u32| u64::from(a) | u64::from(b) << 32;
        match self {
            Note::Emptied { at, script } => [1, at as u64, u64::from(script)],
            Note::Grown { at, count } => [2, at as u64, u64::from(count)],
            Note::Full { text, read } => [3, two(text, read), 0],
            Note::Event { event: e, script } => [4, two(e.kind, e.index), two(e.hash, script)],
            Note::Press(bits) => [5, u64::from(bits), 0],
        }
    }
    fn unpack(w: [u64; 3]) -> Option<Note> {
        let (lo, hi) = (|v: u64| v as u32, |v: u64| (v >> 32) as u32);
        Some(match w[0] {
            1 => Note::Emptied {
                at: w[1] as usize,
                script: lo(w[2]),
            },
            2 => Note::Grown {
                at: w[1] as usize,
                count: lo(w[2]),
            },
            3 => Note::Full {
                text: lo(w[1]),
                read: hi(w[1]),
            },
            4 => Note::Event {
                event: Event {
                    kind: lo(w[1]),
                    index: hi(w[1]),
                    hash: lo(w[2]),
                    ..Event::default()
                },
                script: hi(w[2]),
            },
            5 => Note::Press(lo(w[1])),
            _ => return None,
        })
    }
}

const SLOTS: usize = 128;

struct Slot {
    /// The number of the note in it, plus one; 0 while it is written.
    turn: AtomicU32,
    us: AtomicU64,
    words: [AtomicU64; 3],
}

/// Notes from any thread to one reader: nothing is waited for. What the reader is too late for is
/// lost and counted.
struct Ring {
    head: AtomicU32,
    slots: [Slot; SLOTS],
}

static RING: Ring = Ring::new();

impl Ring {
    const fn new() -> Ring {
        Ring {
            head: AtomicU32::new(0),
            slots: [const {
                Slot {
                    turn: AtomicU32::new(0),
                    us: AtomicU64::new(0),
                    words: [const { AtomicU64::new(0) }; 3],
                }
            }; SLOTS],
        }
    }

    fn push(&self, us: u64, note: Note) {
        let n = self.head.fetch_add(1, Ordering::AcqRel);
        let s = &self.slots[n as usize % SLOTS];
        s.turn.store(0, Ordering::Release);
        core::sync::atomic::fence(Ordering::SeqCst);
        s.us.store(us, Ordering::Relaxed);
        for (to, w) in s.words.iter().zip(note.pack()) {
            to.store(w, Ordering::Relaxed);
        }
        s.turn.store(n.wrapping_add(1), Ordering::Release);
    }

    /// The next note after `tail`, which moves on; `lost` counts those that were written over.
    fn pop(&self, tail: &mut u32, lost: &mut u32) -> Option<(u64, Note)> {
        loop {
            let behind = self.head.load(Ordering::Acquire).wrapping_sub(*tail);
            if behind == 0 {
                return None;
            }
            if behind as usize > SLOTS {
                let skip = behind - SLOTS as u32;
                *lost += skip;
                *tail = tail.wrapping_add(skip);
            }
            let s = &self.slots[*tail as usize % SLOTS];
            let turn = tail.wrapping_add(1);
            if s.turn.load(Ordering::Acquire) != turn {
                // Being written, or written over since.
                if self.head.load(Ordering::Acquire).wrapping_sub(*tail) as usize > SLOTS {
                    continue;
                }
                return None;
            }
            let us = s.us.load(Ordering::Relaxed);
            let w = core::array::from_fn(|i| s.words[i].load(Ordering::Relaxed));
            core::sync::atomic::fence(Ordering::Acquire);
            let same = s.turn.load(Ordering::Relaxed) == turn;
            *tail = turn;
            match Note::unpack(w) {
                Some(n) if same => return Some((us, n)),
                _ => *lost += 1,
            }
        }
    }
}

// --- What passes by (phonehooks.rs) ----------------------------------------------------------------

/// Whether the watching is wanted.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// A list of the home screen was emptied.
pub fn emptied(at: usize, script: u32) {
    if on() {
        RING.push(viper_rt::sys::now_us(), Note::Emptied { at, script });
    }
}

/// Something was put at the end of a list of the home screen.
pub fn grown(home: usize, at: usize) {
    if on() {
        let count = phoneui::tiles(&Live, home, at).map_or(u32::MAX, |t| t.count);
        RING.push(viper_rt::sys::now_us(), Note::Grown { at, count });
    }
}

/// The list of tiles is done: the text after it was made.
pub fn done(home: usize, text: u32) {
    if on() {
        let t = phoneui::tiles(&Live, home, phoneui::TILES_AT[0]);
        let read = t.map_or(0, |t| t.read as u32);
        let _ = FILLED.try_with(viper_rt::sys::thread_id(), |f| *f = t);
        RING.push(viper_rt::sys::now_us(), Note::Full { text, read });
    }
}

/// An event is put in the queue.
pub fn queued(event: Event, script: u32) {
    if on() {
        RING.push(viper_rt::sys::now_us(), Note::Event { event, script });
    }
}

/// Every hook call (any thread): which buttons went down while the phone is out.
pub fn on_hook_call(now_us: u64) {
    if !ON.load(Ordering::Relaxed) || !OUT.load(Ordering::Relaxed) {
        return;
    }
    let now = vrmenu::pressed(now_us);
    let new = now & !HELD.swap(now, Ordering::AcqRel);
    if new != 0 {
        RING.push(now_us, Note::Press(new));
    }
}

// --- What is written -------------------------------------------------------------------------------

/// The names of `vrmenu::pressed`'s bits.
const BUTTONS: [&str; 7] = ["A", "B", "up", "down", "left", "right", "Menu"];

fn buttons(bits: u32) -> String {
    let mut s = String::new();
    for (i, n) in BUTTONS.iter().enumerate() {
        if bits >> i & 1 == 1 {
            if !s.is_empty() {
                s.push('+');
            }
            s.push_str(n);
        }
    }
    s
}

fn app(id: u32) -> String {
    match phoneui::app_name(id) {
        Some(n) => n.into(),
        None => format!("app {id:#010x}"),
    }
}

/// An event in words. `home`: the last item that had the focus was one of the home screen's tiles;
/// what a button did is told by number only there (elsewhere it could be about a person).
fn event_line(e: &Event, tiles: &[Tile], home: &mut bool) -> String {
    let place = tiles.iter().position(|t| t.id == e.hash);
    let verb = |h: u32| match h {
        phoneui::LAUNCH => String::from("open the app"),
        phoneui::BACK => String::from("back"),
        phoneui::ACCEPT => String::from("accept"),
        phoneui::EXIT => String::from("exit"),
        _ if *home => format!("{h:#010x}"),
        _ => String::from("something else"),
    };
    match e.kind {
        phoneui::FOCUS | phoneui::FOCUS_LOST => {
            let what = if e.kind == phoneui::FOCUS {
                "focus on"
            } else {
                "focus leaves"
            };
            if e.kind == phoneui::FOCUS {
                *home = place.is_some();
            }
            match place {
                Some(p) => format!(
                    "{what} tile {p} ({}), number {} in the event",
                    app(e.hash),
                    e.index as i32
                ),
                None => format!("{what} an item in an app"),
            }
        }
        phoneui::SELECT => format!("button: {}", verb(e.hash)),
        k => format!("event {k:#010x}: {}", verb(e.hash)),
    }
}

/// At most [`LINES_A_MINUTE`] lines a minute; how many were left out is said once it is over.
#[derive(Default)]
struct Cap {
    since: u64,
    said: u32,
    held: u32,
}

impl Cap {
    /// Whether a line may be written now, and how many were left out before it.
    fn may(&mut self, now_us: u64) -> (bool, u32) {
        let mut held = 0;
        if now_us.saturating_sub(self.since) >= MINUTE_US {
            held = core::mem::take(&mut self.held);
            self.since = now_us;
            self.said = 0;
        }
        self.said += 1;
        let ok = self.said <= LINES_A_MINUTE;
        if !ok {
            self.held += 1;
        }
        (ok, held)
    }
}

/// What the timer saw of the home screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HomeState {
    inputs: u8,
    name_shown: u8,
    select_shown: u8,
    /// Whose name is under the tiles, if it is a tile's.
    name_of: Option<u32>,
    count: u32,
}

/// What the timer saw of the handset.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Handset {
    /// In the left hand (else the right).
    left: bool,
    model: u32,
    /// What is on its screen and where sprites go otherwise.
    target: i32,
    default: i32,
    /// Its place from the player's, to the right, ahead and up, and the same for its own axes.
    place: [f32; 3],
    axes: [[f32; 3]; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Looked {
    named: Named,
    home: usize,
    state: Option<HomeState>,
    handset: Option<Handset>,
}

#[derive(Default)]
struct Watch {
    ready: bool,
    /// The code the looking needs is where it should be.
    resolve: bool,
    commands: [usize; 8],
    tail: u32,
    lost: u32,
    cap: Cap,
    out: bool,
    out_us: u64,
    awake_us: u64,
    look_us: u64,
    thread: Option<Thread>,
    /// The last item that had the focus was a tile of the home screen.
    at_home: bool,
    named: Option<Named>,
    /// Where the home screen's fields were last, and how often they were somewhere else.
    at: usize,
    moved: u32,
    state: Option<HomeState>,
    handset: Option<(i32, i32, bool)>,
    placed: bool,
    emptied_us: u64,
    grown: u32,
    full: bool,
    press: Option<(u64, u32)>,
    events: u32,
    /// The VR menu is open over the phone: the events before it.
    menu: Option<u32>,
    tiles: Option<Tiles>,
    icons_told: bool,
    /// Who queues the events: the interface (`true`) or a script.
    queued_by: Option<bool>,
}

fn ms(a: u64, b: u64) -> u64 {
    b.saturating_sub(a) / 1000
}

impl Watch {
    fn say(&mut self, now_us: u64, line: &str) {
        let (ok, held) = self.cap.may(now_us);
        if held != 0 {
            viper::log!("vr phone: ({held} lines left out of the minute before)");
        }
        if ok {
            viper::log!("vr phone: {line}");
        }
    }

    /// Once, with the player in the game: is the code what it should be; the detours; the commands.
    fn prepare(&mut self, g: &Game<'_>, now_us: u64) {
        self.ready = true;
        let (good_bits, jumps) = phonehooks::code();
        let (mut good, mut bad) = (0, String::new());
        for (i, (name, _, _)) in phoneui::CODE.iter().enumerate() {
            if good_bits >> i & 1 == 1 {
                good += 1;
            } else {
                let why = if jumps >> i & 1 == 1 {
                    "a jump"
                } else {
                    "other code"
                };
                bad.push_str(&format!("; {name}: {why}"));
            }
        }
        self.resolve = phonehooks::usable(phoneui::RESOLVE);
        let n = phoneui::CODE.len();
        self.say(now_us, &format!("code as expected: {good} of {n}{bad}"));
        // SAFETY: on the home thread, in the game.
        let how = unsafe { phonehooks::watch() };
        let ids = [
            native::PLAYER_PED,
            native::PHONE_MODEL,
            native::IN_HAND[0],
            native::IN_HAND[1],
            native::ENTITY_EXISTS,
            native::ENTITY_MODEL,
            native::GET_TARGET,
            native::DEFAULT_TARGET,
        ];
        let mut missing = 0;
        for (at, id) in self.commands.iter_mut().zip(ids) {
            *at = g.command_handler(id).unwrap_or(0);
            missing += u32::from(*at == 0);
        }
        self.say(
            now_us,
            &format!("watching{how}; handset commands missing: {missing}"),
        );
    }

    fn tick(&mut self, g: &Game<'_>, now_us: u64) {
        let ped = viper_rt::engine::local_ped();
        if ped == 0 {
            return;
        }
        if !self.ready {
            self.prepare(g, now_us);
        }
        let out = phone::out(now_us);
        if out != self.out {
            self.turn(ped, out, now_us);
        }
        if out {
            self.awake_us = now_us + AWAKE_US;
        }
        while let Some((us, note)) = RING.pop(&mut self.tail, &mut self.lost) {
            self.awake_us = now_us + AWAKE_US;
            self.note(us, note);
        }
        if now_us >= self.awake_us {
            return;
        }
        if phonehooks::filling_late(now_us, FILL_US) {
            // (As the phone goes away the list is emptied for good.)
            self.say(
                now_us,
                if self.grown == 0 {
                    "the list stays empty: the phone goes away"
                } else {
                    "the list's end was NOT seen (no text of the card within 1 s)"
                },
            );
        }
        let menu = vrmenu::on_screen();
        if out && menu && self.menu.is_none() {
            self.menu = Some(self.events);
            self.say(now_us, "the VR menu opened with the phone out");
        } else if !menu {
            if let Some(before) = self.menu.take() {
                let n = self.events.saturating_sub(before);
                self.say(
                    now_us,
                    &format!("the VR menu closed: {n} events meanwhile, phone out: {out}"),
                );
            }
        }
        if out && now_us >= self.look_us {
            self.look_us = now_us + LOOK_US;
            if let Some(l) = self.look(ped) {
                self.looked(&l, now_us);
            }
        }
    }

    fn turn(&mut self, ped: usize, out: bool, now_us: u64) {
        self.out = out;
        OUT.store(out, Ordering::Relaxed);
        if out {
            self.out_us = now_us;
            self.events = 0;
            self.moved = 0;
            self.at = 0;
            self.placed = false;
            self.handset = None;
            self.state = None;
            self.named = None;
            self.press = None;
            // SAFETY: inside the hook; the local player's ped right now.
            let seated = unsafe { viper_rt::engine::ped_vehicle(ped) }.is_some();
            let place = if seated { "in a vehicle" } else { "on foot" };
            self.say(now_us, &format!("OUT, {place}"));
        } else {
            let (s, n, m) = (ms(self.out_us, now_us), self.events, self.moved);
            let lost = core::mem::take(&mut self.lost);
            self.say(
                now_us,
                &format!(
                    "AWAY after {s} ms{}: {n} events, the home screen was moved {m} times, {lost} notes lost",
                    self.after_press(now_us)
                ),
            );
        }
    }

    fn after_press(&self, us: u64) -> String {
        match self.press {
            Some((at, bits)) if us.saturating_sub(at) < 2_000_000 => {
                format!(", {} ms after {}", ms(at, us), buttons(bits))
            }
            _ => String::new(),
        }
    }

    fn note(&mut self, us: u64, note: Note) {
        match note {
            Note::Press(bits) => self.press = Some((us, bits)),
            Note::Emptied { at, script } if at == phoneui::TILES_AT[0] => {
                self.emptied_us = us;
                self.grown = 0;
                self.full = false;
                let name = script::threads()
                    .into_iter()
                    .find(|t| t.id == script)
                    .map_or(0, |t| t.name_hash);
                self.say(
                    us,
                    &format!("tiles emptied at +{at:#x} by script {name:#010x}"),
                );
            }
            Note::Emptied { at, .. } => {
                self.say(us, &format!("another list, +{at:#x}, emptied"));
            }
            Note::Grown { at, count } if at == phoneui::TILES_AT[0] => {
                self.grown += 1;
                if self.full {
                    let n = count as i32;
                    self.say(us, &format!("a tile came after the end: {n} now"));
                }
            }
            // (The reminders under the tiles: not looked at.)
            Note::Grown { .. } => {}
            Note::Full { text, read } => {
                self.full = true;
                let (d, n) = (ms(self.emptied_us, us), self.grown);
                self.say(
                    us,
                    &format!(
                        "tiles done {d} ms later: {n} put in, {read} read, then text {text:#010x}"
                    ),
                );
                let t = FILLED
                    .try_with(viper_rt::sys::thread_id(), |f| f.take())
                    .flatten();
                if let Some(t) = t {
                    self.list(&t, us);
                }
            }
            Note::Event { event, script } => {
                self.events = self.events.saturating_add(1);
                let ui = script == 0;
                if self.queued_by != Some(ui) {
                    self.queued_by = Some(ui);
                    self.say(
                        us,
                        if ui {
                            "events are queued by the interface (no script runs there)"
                        } else {
                            "events are queued by a script"
                        },
                    );
                }
                let t = self.tiles;
                let tiles = t.as_ref().map_or(&[][..], |t| t.tiles());
                let what = event_line(&event, tiles, &mut self.at_home);
                let after = self.after_press(us);
                self.say(us, &format!("{what}{after}"));
            }
        }
    }

    /// The tiles in order: in full when they are others than before.
    fn list(&mut self, t: &Tiles, us: u64) {
        let same = |a: &Tiles| {
            a.read == t.read && a.tiles().iter().zip(t.tiles()).all(|(x, y)| x.id == y.id)
        };
        let known = self.tiles.as_ref().is_some_and(same);
        self.tiles = Some(*t);
        let mut line = format!("list: {}, length {}, room {}", t.count, t.len, t.room);
        if !t.whole() {
            line.push_str(&format!(", only {} read", t.read));
        }
        if known {
            line.push_str(", the same");
        } else {
            for (i, x) in t.tiles().iter().enumerate() {
                line.push_str(&format!("; {i} {}", app(x.id)));
                if !x.enabled {
                    line.push_str(" (off)");
                }
            }
        }
        self.say(us, &line);
        if !self.icons_told && !t.tiles().is_empty() {
            self.icons_told = true;
            let mut line = String::from("icons and names:");
            for x in t.tiles() {
                let dict = viper_rt::engine::txd_slot(x.icon).is_some();
                let name = viper_rt::engine::text(x.label).unwrap_or_else(|| "no text".into());
                line.push_str(&format!(
                    " {:#018x}{} {name:?};",
                    x.icon,
                    if dict { " (a dictionary)" } else { "" }
                ));
            }
            self.say(us, &line);
        }
    }

    /// Looks at the home screen and the handset as the script that made the home screen.
    fn look(&mut self, ped: usize) -> Option<Looked> {
        let id = phonehooks::home_script();
        if id == 0 {
            return None;
        }
        if self.thread.is_none_or(|t| t.id != id) {
            self.thread = script::threads().into_iter().find(|t| t.id == id);
        }
        let thread = self.thread?;
        let (resolve, commands) = (self.resolve, self.commands);
        // SAFETY: inside the hook; what runs in it is short, waits for nothing and only asks.
        unsafe { script::run_as(&thread, || look(ped, resolve, &commands)) }
    }

    fn looked(&mut self, l: &Looked, now_us: u64) {
        let same = match (self.named, l.named) {
            (Some(Named::Yes(_)), Named::Yes(_)) => true,
            (a, b) => a == Some(b),
        };
        if !same {
            let line = match l.named {
                Named::Yes(_) if l.home != 0 => "home screen found by its name".into(),
                Named::Yes(_) => "home screen's name found, its object NOT as expected".into(),
                Named::No => "no home screen by its name now".into(),
                Named::Other(c) => format!("home screen's name belongs to class {c:#010x}"),
                Named::NoTable => "the table of names does NOT read".into(),
            };
            self.say(now_us, &line);
        }
        self.named = Some(l.named);
        if l.home != 0 {
            self.moved += u32::from(self.at != 0 && self.at != l.home);
            self.at = l.home;
        }
        if l.state != self.state {
            if let Some(s) = l.state {
                let whose = match s.name_of {
                    Some(i) => format!("tile {i}'s"),
                    None => "no tile's".into(),
                };
                self.say(
                    now_us,
                    &format!(
                        "home screen: {} tiles, buttons {}, name shown {} ({whose}), Select {}",
                        s.count, s.inputs, s.name_shown, s.select_shown
                    ),
                );
            }
            self.state = l.state;
        }
        let Some(h) = l.handset else {
            if self.handset.take().is_some() {
                self.say(now_us, "the handset left the hand");
            }
            return;
        };
        let now = (h.target, h.default, h.left);
        if self.handset != Some(now) {
            self.say(
                now_us,
                &format!(
                    "handset in the {} hand, {} ms: model {:#010x}, target {} on its screen, default target {}",
                    if h.left { "left" } else { "right" },
                    ms(self.out_us, now_us),
                    h.model,
                    h.target,
                    h.default
                ),
            );
            self.handset = Some(now);
        }
        if !self.placed && now_us.saturating_sub(self.out_us) > SETTLE_US {
            self.placed = true;
            let ([x, y, z], [r, a, u]) = (h.place, h.axes);
            self.say(
                now_us,
                &format!(
                    "handset at {x:.2} right, {y:.2} ahead, {z:.2} up of the player (m); its axes x {r:.2?} y {a:.2?} z {u:.2?}"
                ),
            );
        }
    }
}

/// What [`Watch::look`] does as the script.
///
/// # Safety
/// Inside `run_as`; `ped` is a live ped; `commands` are the handlers in the order of `prepare`.
unsafe fn look(ped: usize, resolve: bool, commands: &[usize; 8]) -> Looked {
    let base = viper_rt::hooks::game_base();
    let named = phoneui::named(
        &Live,
        base + phoneui::NAMES as usize,
        phoneui::HOME_NAME,
        phoneui::HOME_CLASS,
    );
    let mut l = Looked {
        named,
        home: 0,
        state: None,
        handset: None,
    };
    if let (Named::Yes(h), true) = (named, resolve) {
        let f: extern "C" fn(u32) -> usize = core::mem::transmute(base + phoneui::RESOLVE as usize);
        let object = f(h);
        if viper_rt::engine::plausible(object)
            && phoneui::class_of(&Live, object) == Some(phoneui::HOME_CLASS)
        {
            l.home = object + phoneui::FIELDS;
            l.state = home_state(&Live, l.home);
        }
    }
    if commands.contains(&0) {
        return l;
    }
    let [player, phone_model, right, left, exists, model, target, default] = *commands;
    let of = |f: usize, h: Handle, slots: u32| {
        let mut a = Args::new();
        a.handle(h);
        raw::invoke(f, &a, slots)
    };
    let me = raw::invoke(player, &Args::new(), 2).handle();
    if me.is_none() {
        return l;
    }
    let held = of(phone_model, me, 1).u32();
    if held == 0 {
        return l;
    }
    for (is_left, hand) in [(false, right), (true, left)] {
        let h = of(hand, me, 2).handle();
        if h.is_none() || !of(exists, h, 1).bool() || of(model, h, 1).u32() != held {
            continue;
        }
        let mut a = Args::new();
        a.handle(h).i32(0);
        let mut seen = Handset {
            left: is_left,
            model: held,
            target: raw::invoke(target, &a, 1).i32(),
            default: raw::invoke(default, &Args::new(), 1).i32(),
            ..Handset::default()
        };
        let e = raw::entity_from_handle(h);
        if e != 0 {
            let axes = viper_rt::engine::basis(ped);
            let from = viper_rt::engine::position(e) - viper_rt::engine::position(ped);
            let seen_from = |v: viper::Vec3| axes.map(|x| v.dot(x));
            seen.place = seen_from(from);
            seen.axes = viper_rt::engine::basis(e).map(seen_from);
        }
        l.handset = Some(seen);
        break;
    }
    l
}

fn home_state(m: &impl Mem, home: usize) -> Option<HomeState> {
    let t = phoneui::tiles(m, home, phoneui::TILES_AT[0])?;
    let label = m.u32(home + phoneui::NAME_LABEL)?;
    Some(HomeState {
        inputs: m.u8(home + phoneui::INPUTS)?,
        name_shown: m.u8(home + phoneui::NAME_SHOWN)?,
        select_shown: m.u8(home + phoneui::SELECT_SHOWN)?,
        name_of: t
            .tiles()
            .iter()
            .position(|t| t.label == label)
            .map(|i| i as u32),
        count: t.count,
    })
}

/// (`phone_watch`) Starts the watching, if it is wanted.
pub(crate) fn register(m: &mut Mod, on: bool) {
    ON.store(on, Ordering::Relaxed);
    if !on {
        return;
    }
    m.on_start(|g| {
        let mut w = Watch::default();
        let _ = g.every(TICK_MS, move |g| {
            w.tick(g, viper_rt::sys::now_us());
            Ok(Flow::Continue)
        });
        Ok(())
    });
    m.on_unload(|_| {
        ON.store(false, Ordering::Relaxed);
        phonehooks::unload();
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phoneui::tests::{Fake, HOME};
    use viper_rt::hash::joaat;

    fn all_notes() -> [Note; 5] {
        [
            Note::Emptied {
                at: 0x28,
                script: 77,
            },
            Note::Grown { at: 0x30, count: 3 },
            Note::Full {
                text: 0xCC80_8DDD,
                read: 11,
            },
            Note::Event {
                event: event(phoneui::FOCUS, 2, joaat("news")),
                script: 9,
            },
            Note::Press(0b10),
        ]
    }

    #[test]
    fn notes_come_out_as_they_went_in() {
        let (ring, mut tail, mut lost) = (Ring::new(), 0, 0);
        for (i, n) in all_notes().into_iter().enumerate() {
            ring.push(i as u64, n);
        }
        for (i, n) in all_notes().into_iter().enumerate() {
            assert_eq!(ring.pop(&mut tail, &mut lost), Some((i as u64, n)));
        }
        assert_eq!(ring.pop(&mut tail, &mut lost), None);
        assert_eq!(lost, 0);
    }

    #[test]
    fn what_the_reader_is_too_late_for_is_counted() {
        let (ring, mut tail, mut lost) = (Ring::new(), 0, 0);
        for i in 0..SLOTS as u32 + 5 {
            ring.push(u64::from(i), Note::Press(i));
        }
        assert_eq!(ring.pop(&mut tail, &mut lost), Some((5, Note::Press(5))));
        assert_eq!(lost, 5);
        let mut n = 1;
        while ring.pop(&mut tail, &mut lost).is_some() {
            n += 1;
        }
        assert_eq!((n, lost), (SLOTS, 5));
    }

    #[test]
    fn a_note_that_is_being_written_is_waited_for() {
        let (ring, mut tail, mut lost) = (Ring::new(), 0, 0);
        ring.push(1, Note::Press(1));
        ring.slots[0].turn.store(0, Ordering::Relaxed);
        assert_eq!(ring.pop(&mut tail, &mut lost), None);
        assert_eq!((tail, lost), (0, 0));
        ring.slots[0].turn.store(1, Ordering::Relaxed);
        assert_eq!(ring.pop(&mut tail, &mut lost), Some((1, Note::Press(1))));
    }

    #[test]
    fn lines_are_few() {
        let mut c = Cap::default();
        let t = 2 * MINUTE_US;
        let n = (0..200).filter(|i| c.may(t + i * 1000).0).count();
        assert_eq!(n as u32, LINES_A_MINUTE);
        assert_eq!(c.may(t + MINUTE_US), (true, 200 - LINES_A_MINUTE));
        assert_eq!(c.may(t + MINUTE_US + 1), (true, 0));
    }

    fn tile(name: &str) -> Tile {
        Tile {
            id: joaat(name),
            ..Tile::default()
        }
    }

    fn event(kind: u32, index: u32, hash: u32) -> Event {
        Event {
            kind,
            index,
            hash,
            ..Event::default()
        }
    }

    #[test]
    fn an_event_says_which_tile() {
        let (t, mut home) = ([tile("camera"), tile("news")], false);
        let line = event_line(&event(phoneui::FOCUS, 1, joaat("news")), &t, &mut home);
        assert!(line.contains("tile 1 (news)"), "{line}");
        assert!(home);
        let line = event_line(&event(phoneui::SELECT, 0, phoneui::LAUNCH), &t, &mut home);
        assert!(line.contains("open the app"));
        // On the home screen a button that is not known is told by its number.
        let line = event_line(&event(phoneui::SELECT, 0, 0x1234_5678), &t, &mut home);
        assert!(line.contains("0x12345678"));
    }

    #[test]
    fn what_is_in_an_app_is_never_told() {
        let (t, mut home) = ([tile("textmessenger")], true);
        let who = 0x1234_5678;
        for kind in [
            phoneui::FOCUS,
            phoneui::FOCUS_LOST,
            phoneui::SELECT,
            0xAABB_CCDD,
        ] {
            let line = event_line(&event(kind, 31, who), &t, &mut home).to_ascii_lowercase();
            assert!(!line.contains("12345678") && !line.contains("31"), "{line}");
            assert!(!line.contains(&format!("{who}")), "{line}");
            assert!(!home);
        }
    }

    #[test]
    fn the_home_screen_s_state_is_read() {
        let m = Fake::default();
        m.home(&[joaat("camera"), joaat("news")], 16);
        let home = HOME + phoneui::FIELDS;
        m.put(home + phoneui::INPUTS, &[1]);
        m.put32(home + phoneui::NAME_LABEL, 0x1001);
        let s = home_state(&m, home).unwrap();
        assert_eq!((s.inputs, s.name_of, s.count), (1, Some(1), 2));
        // Another text ("not available").
        m.put32(home + phoneui::NAME_LABEL, 7);
        assert_eq!(home_state(&m, home).unwrap().name_of, None);
        assert_eq!(home_state(&Fake::default(), home), None);
    }

    #[test]
    fn buttons_have_names() {
        assert_eq!(buttons(0b11), "A+B");
        assert_eq!(buttons(0b100_0000), "Menu");
        assert_eq!(buttons(1 << 9), "");
    }
}
