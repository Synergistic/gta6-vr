//! What the game offers to do just now (take, open, talk...): that it does, with which button, and with
//! what thing of the world. One source for two uses to come: reach for the thing and close the grip
//! (motion controllers), and the prompt shown beside it (gamepad).
//!
//! Three questions, and what each rests on (build 1.0.2.1; run 66 had the first log of it):
//! * THAT: the prompts that the game has on, from its prompt manager's list of active rows. Where that list
//!   is and how a row is read: VISE (MIT, see THIRD_PARTY.md), written anew here.
//! * WHICH button: a prompt has up to four numbers before their count, one for each control action. They were
//!   thought to be hashes ([`ACTIONS`]); run 66 had 0x000201c1, 0x00020081 and the like: places in some
//!   table of the game's, not known which.
//! * WHERE: the game's commands for the thing that the player interacts with ([`TARGET`]) and for the pickup
//!   that the character is taking ([`LOOT`]). Their ids are from the lists of ViceHook and ScriptHook VI;
//!   in run 66 the first named nothing each time, the second nothing or a vehicle up to 144 m away.
//!
//! So this version writes it down (`offers_log`): three lines for each new prompt, with the thing that was
//! told, the things near by, how far each is from the character, the hands and the middle of the view; what in
//! the prompt's own memory and its row's looks like a place, like any person, vehicle or thing near by, or like
//! a text, and where in it; and the numbers in both. With
//! `offers_mark` a ring lies round the thing that the game names while a prompt is on: if it is on the right
//! one, the source is good. Nothing of the game is changed and no button is pressed.
//!
//! On the home thread, [`EVERY_US`] apart; memory that the game may free meanwhile is copied by the system.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use viper::{EntityKind, Game, ScriptHandle};
use viper_rt::command::{self as raw, Args};
use viper_rt::engine;
use viper_rt::hash::joaat;
use viper_rt::math::Vec3;

use crate::pose::Seq;
use crate::{grab, memok, phoneaim};

static LOG: AtomicBool = AtomicBool::new(true);
static MARK: AtomicBool = AtomicBool::new(false);

pub fn set_log(on: bool) {
    LOG.store(on, Ordering::Relaxed);
}
pub fn logs() -> bool {
    LOG.load(Ordering::Relaxed)
}
pub fn set_mark(on: bool) {
    MARK.store(on, Ordering::Relaxed);
}
pub fn marks() -> bool {
    MARK.load(Ordering::Relaxed)
}

/// `bool(int player, Handle* out, bool, bool)`: GET_PLAYER_INTERACTION_TARGET_ENTITY.
const TARGET: u64 = 0x3CD0_DB1E_C11E_0857;
/// `Handle(Handle ped)`: GET_LOOTING_PICKUP_TARGET_ENTITY.
const LOOT: u64 = 0x1BAF_6545_A8D3_4CFD;
/// Only looked up, for their first bytes (to listen in later, relay.rs needs them): a script makes a prompt
/// at a spot or on a thing (`int(u32 group, vec3, Handle, vec3, bool, bool, int, bool, bool)`), adds an
/// option to it, and gives a prompt its point.
const LATER: [(&str, u64); 3] = [
    ("make a prompt", 0x4C94_1FA2_C856_14FE),
    ("add an option", 0xA484_B343_073A_BC02),
    ("set its point", 0xD3C7_B04C_517B_3A11),
];

/// Where the game takes its prompt manager and the list in it (VISE's `prompt.active`): mov rax, [rip+x];
/// mov ecx, [rax+0xBF4] (how many); mov rdx, [rax+0xBF8] (the rows); call.
const LIST_RVA: usize = 0x0422_4167;
const LIST_CODE: [u8; 20] = [
    0x48, 0x8B, 0x05, 0xAA, 0xFC, 0x78, 0x06, 0x8B, 0x88, 0xF4, 0x0B, 0x00, 0x00, 0x48, 0x8B, 0x90,
    0xF8, 0x0B, 0x00, 0x00,
];
/// The place of the pointer to the manager: the end of that first instruction and its 0x678FCAA.
const MANAGER_RVA: usize = LIST_RVA + 7 + 0x0678_FCAA;
/// In the manager: room for rows (u32), how many (u32), the rows (a pointer to pointers).
const ROOM: usize = 0xBF0;
const ROWS_MOST: usize = 64;
/// In a row: its hash, a flag (0x10) that it has a prompt, and the prompt. So much of it is read.
const ROW_HASH: usize = 0x24;
const ROW_FLAGS: usize = 0xDC;
const ROW_PROMPT: usize = 0x1F0;
const ROW_SIZE: usize = 0x1F8;
/// In a prompt: its control actions (u32, four at most; a guess), how many, and 0 while it is shown.
const ACTIONS_AT: usize = 0x30;
const ACTIONS_N: usize = 0x40;
const HIDDEN: usize = 0xBD8;
const PROMPT_SIZE: usize = 0xBDC;

/// Control actions by name, as far as prompts may have them, and the pad's button where the name says it.
const ACTIONS: [(u32, &str, &str); 14] = [
    action("INPUT_CONTEXT_A", "A"),
    action("INPUT_CONTEXT_B", "B"),
    action("INPUT_CONTEXT_X", "X"),
    action("INPUT_CONTEXT_Y", "Y"),
    action("INPUT_CONTEXT_LT", "LT"),
    action("INPUT_CONTEXT_RT", "RT"),
    action("INPUT_CONTEXT_LB", "LB"),
    action("INPUT_CONTEXT_RB", "RB"),
    action("INPUT_CONTEXT", ""),
    action("INPUT_LOOT", ""),
    action("INPUT_PICKUP", ""),
    action("INPUT_ENTER", ""),
    action("INPUT_INTERACT_LOCKON", ""),
    action("INPUT_RELOAD", ""),
];

const fn action(name: &'static str, button: &'static str) -> (u32, &'static str, &'static str) {
    (joaat(name), name, button)
}

/// What is offered with a thing of the world (the one source for the ring, the grip and the prompt).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offer {
    /// The thing's middle (world), and half its longest side (m).
    pub at: Vec3,
    pub half: f32,
    /// The first control action of the prompt that is on (0: not read).
    pub action: u32,
    pub time_us: u64,
}

static OFFER: Seq<Offer> = Seq::new(Offer {
    at: Vec3::new(0.0, 0.0, 0.0),
    half: 0.0,
    action: 0,
    time_us: 0,
});
/// Looked at this often, and an offer not seen again for so long is over.
const EVERY_US: u64 = 200_000;
const FRESH_US: u64 = 500_000;

/// What is offered now (any thread).
pub fn now(now_us: u64) -> Option<Offer> {
    OFFER
        .read()
        .filter(|o| o.time_us != 0 && now_us.saturating_sub(o.time_us) < FRESH_US)
}

/// The ring for it, as the setting says: where (world), and how wide.
pub fn mark(now_us: u64) -> Option<(Vec3, f32)> {
    let o = now(now_us).filter(|_| marks())?;
    Some((o.at, (o.half * 1.3).clamp(0.05, 0.25)))
}

/// A prompt that is on.
struct Shown {
    hash: u32,
    actions: Vec<u32>,
    /// What was read of its row.
    row: Vec<u8>,
    /// What was read of the prompt itself.
    own: Vec<u8>,
}

impl Shown {
    fn key(&self) -> (u32, u32) {
        (self.hash, self.actions.first().copied().unwrap_or(0))
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from(u32_at(b, at)) | u64::from(u32_at(b, at + 4)) << 32
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

fn copied(at: usize, len: usize) -> Option<Vec<u8>> {
    let mut b = alloc::vec![0u8; len];
    (at > 0x1_0000 && memok::copy(at, &mut b)).then_some(b)
}

/// A prompt from its row, if it has one and it is shown.
fn shown(row: &[u8], own: Vec<u8>) -> Option<Shown> {
    if u32_at(&own, HIDDEN) != 0 {
        return None;
    }
    let n = u32_at(&own, ACTIONS_N) as usize;
    let actions = (0..if n <= 4 { n } else { 0 })
        .map(|k| u32_at(&own, ACTIONS_AT + 4 * k))
        .collect();
    Some(Shown {
        hash: u32_at(row, ROW_HASH),
        actions,
        row: row.to_vec(),
        own,
    })
}

/// The prompts that are on now.
fn all_shown(base: usize) -> Option<Vec<Shown>> {
    let manager = copied(base + MANAGER_RVA, 8).map(|b| u64_at(&b, 0) as usize)?;
    let head = copied(manager + ROOM, 16)?;
    let (room, n) = (u32_at(&head, 0) as usize, u32_at(&head, 4) as usize);
    if n > room || room > ROWS_MOST {
        return None;
    }
    if n == 0 {
        return Some(Vec::new());
    }
    let rows = copied(u64_at(&head, 8) as usize, 8 * n)?;
    let mut out = Vec::new();
    for k in 0..n {
        let Some(row) = copied(u64_at(&rows, 8 * k) as usize, ROW_SIZE) else {
            continue;
        };
        if u32_at(&row, ROW_FLAGS) & 0x10 != 0 {
            let own = copied(u64_at(&row, ROW_PROMPT) as usize, PROMPT_SIZE);
            out.extend(own.and_then(|own| shown(&row, own)));
        }
    }
    Some(out)
}

// --- What in a prompt's memory says where it is ----------------------------------------------------

/// What looks like a place within `reach` of `near`, at each offset: three f32 as they are (`""`), or as
/// the game keeps an entity's: with the numbers of the tile it is in behind them (`" in a tile"`).
fn places(b: &[u8], near: Vec3, reach: f32) -> Vec<(usize, Vec3, &'static str)> {
    let cell = viper_rt::layout::game::entity::POSITION_CELL;
    let close = |p: Vec3| p.is_finite() && (p - near).length() < reach;
    let mut out = Vec::new();
    for at in (0..b.len().saturating_sub(15)).step_by(4) {
        let p = Vec3::new(f32_at(b, at), f32_at(b, at + 4), f32_at(b, at + 8));
        let tile = u32_at(b, at + 12);
        let (tx, ty) = (tile as u16 as i16, (tile >> 16) as u16 as i16);
        let q = Vec3::new(p.x + cell * f32::from(tx), p.y + cell * f32::from(ty), p.z);
        if close(p) {
            out.push((at, p, ""));
        } else if tile != 0 && close(q) {
            out.push((at, q, " in a tile"));
        }
    }
    out
}

/// A text as it is there: printable, at least `least` bytes, up to its end (UTF-8 goes as dots).
fn text(b: &[u8], least: usize) -> Option<String> {
    let n = b.iter().position(|c| *c < 0x20)?;
    (n >= least && b[n] == 0 && b[..n].iter().any(u8::is_ascii_alphabetic)).then(|| {
        b[..n]
            .iter()
            .map(|c| if c.is_ascii() { *c as char } else { '.' })
            .collect()
    })
}

/// The texts that a prompt points at, and where it does.
fn texts(b: &[u8]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for at in (0..b.len().saturating_sub(7)).step_by(8) {
        let p = u64_at(b, at) as usize;
        // (An address of a program's memory; a shorter text may end at the end of what can be read.)
        if !(0x1_0000..0x7FFF_0000_0000).contains(&p) {
            continue;
        }
        let Some(t) = copied(p, 64).or_else(|| copied(p, 16)) else {
            continue;
        };
        if let Some(t) = text(&t, 3) {
            out.push((at, t));
        }
    }
    out
}

fn list<T>(what: &[T], most: usize, word: impl Fn(&T) -> String) -> String {
    let mut s = String::new();
    for t in what.iter().take(most) {
        s.push_str(if s.is_empty() { "" } else { ", " });
        s.push_str(&word(t));
    }
    if what.len() > most {
        s.push_str(&format!(" and {} more", what.len() - most));
    }
    if s.is_empty() {
        s.push_str("none");
    }
    s
}

fn action_word(a: &u32) -> String {
    match ACTIONS.iter().find(|x| x.0 == *a) {
        Some((_, name, "")) => String::from(*name),
        Some((_, name, button)) => format!("{name} ({button})"),
        None => format!("{a:#010x}"),
    }
}

// --- The things -------------------------------------------------------------------------------------

/// The two commands that name a thing, once looked up (0: the game has none of that id).
#[derive(Clone, Copy)]
struct Commands {
    target: usize,
    loot: usize,
}

impl Commands {
    /// What the player interacts with, and what is being taken, as the game says.
    ///
    /// # Safety
    /// On the home thread; `ped` is the live player.
    unsafe fn ask(self, ped: usize) -> [[u64; 2]; 2] {
        // (More room than a handle takes, should it write more.)
        #[repr(C, align(16))]
        struct Out([u64; 8]);
        let mut out = Out([0; 8]);
        let mut told = [[0; 2]; 2];
        if self.target != 0 {
            let mut a = Args::new();
            a.i32(0).ptr(&mut out as *mut Out).bool(false).bool(false);
            if raw::invoke(self.target, &a, 1).bool() {
                told[0] = [out.0[0], out.0[1]];
            }
        }
        if self.loot != 0 {
            let mut a = Args::new();
            a.push_slots(&engine::script_handle(ped));
            told[1] = raw::invoke(self.loot, &a, 2).handle().0;
        }
        told
    }
}

/// A thing for the log and for the ring.
struct Thing {
    at: Vec3,
    half: f32,
    ptr: usize,
    loose: bool,
    words: String,
}

/// Where the player is, for the distances.
struct Me {
    at: Vec3,
    palms: [Option<Vec3>; 2],
    eyes: Vec3,
    look: Vec3,
}

impl Me {
    fn far(&self, at: Vec3) -> String {
        let hand =
            |k: usize| self.palms[k].map_or("-".into(), |p| format!("{:.2}", (p - at).length()));
        format!(
            "{:.2} m from the character, hands {} / {} m, {:.0} deg off the view",
            (at - self.at).length(),
            hand(0),
            hand(1),
            phoneaim::off(self.look, at - self.eyes)
        )
    }
}

fn thing(e: &viper::Entity<'_>, me: &Me) -> Option<Thing> {
    let at = e.position().ok()?;
    let ptr = e.address();
    // SAFETY: a live entity, just asked.
    let model = unsafe { engine::model_of(ptr) };
    let loose = e.kind() == EntityKind::Object;
    let (at, half) = match grab::model_box(model).filter(|_| loose) {
        Some((lo, hi)) => {
            let d = (hi - lo) * 0.5;
            (grab::out_of(ptr, (lo + hi) * 0.5), d.x.max(d.y).max(d.z))
        }
        None => (at, 0.0),
    };
    let pickup = loose && e.as_object().is_some_and(|o| o.is_pickup() == Ok(true));
    Some(Thing {
        at,
        half,
        ptr,
        loose,
        words: format!(
            "{} {model:#018x} ({half:.2} m), {}",
            match e.kind() {
                EntityKind::Object if pickup => "a PICKUP",
                EntityKind::Object => "a thing",
                EntityKind::Ped => "a person",
                EntityKind::Vehicle => "a vehicle",
                EntityKind::Building => "a building",
            },
            me.far(at)
        ),
    })
}

/// The numbers in a piece of memory, each with its place, but for 0, all ones, and what looks like an address
/// (another one in each start of the game).
fn numbers(b: &[u8], most: usize) -> String {
    let mut all: Vec<(usize, u32)> = Vec::new();
    for at in (0..b.len().saturating_sub(7)).step_by(8) {
        if (0x100..0x8000).contains(&u32_at(b, at + 4)) {
            continue;
        }
        for at in [at, at + 4] {
            let v = u32_at(b, at);
            if v != 0 && v != u32::MAX {
                all.push((at, v));
            }
        }
    }
    list(&all, most, |(at, v)| format!("+{at:x}={v:x}"))
}

/// Everything near by that a prompt may be about: what its memory may hold of it (its handle, its address),
/// and its words.
fn around(g: &Game<'_>, me: &Me) -> Vec<([u64; 2], String)> {
    let mut all = Vec::new();
    for kind in [EntityKind::Object, EntityKind::Ped, EntityKind::Vehicle] {
        let Ok(near) = g.entities_near(kind, me.at, PLACE_M) else {
            continue;
        };
        for t in near.iter().filter_map(|e| thing(e, me)) {
            // SAFETY: a live entity, just asked.
            let handle = unsafe { engine::script_handle(t.ptr) }[0];
            all.push(([handle, t.ptr as u64], t.words));
        }
    }
    all
}

/// Where in `b` any of them is.
fn held(b: &[u8], of: &[([u64; 2], String)], name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for at in (0..b.len().saturating_sub(7)).step_by(8) {
        let v = u64_at(b, at);
        if v != 0 {
            let same = of.iter().filter(|o| o.0.contains(&v));
            out.extend(same.map(|o| format!("{name} +{at:#x}: {}", o.1)));
        }
    }
    out
}

/// Of the things within this of the character, the nearest few.
const NEAR_M: f32 = 2.5;
const NEAR_FEW: usize = 4;

fn near_by(g: &Game<'_>, me: &Me) -> String {
    let mut all: Vec<Thing> =
        g.entities_near(EntityKind::Object, me.at, NEAR_M)
            .map_or(Vec::new(), |v| {
                v.iter()
                    // (Not what hangs from somebody: the glasses on the nose took a place in every line.)
                    .filter(|e| grab::hangs(e.address()) != Some(true))
                    .filter_map(|e| thing(e, me))
                    .collect()
            });
    let d = |t: &Thing| (t.at - me.at).length();
    all.sort_unstable_by(|a, b| d(a).total_cmp(&d(b)));
    // (Pickups first: they are few among the shelves' things.)
    all.sort_by_key(|t| !t.words.starts_with("a PICKUP"));
    list(&all, NEAR_FEW, |t| t.words.clone())
}

// --- The watch --------------------------------------------------------------------------------------

/// Prompts written down in one run of the game, at most; the same one so many times, each this far from the
/// others (m). (Run 66: the 60 lines went to four that are always on, once for each kind of vehicle near by.)
const LINES: usize = 60;
const TIMES: usize = 3;
const APART_M: f32 = 15.0;
/// Those four: on from the first look, wherever the player was.
const ALWAYS: [u32; 4] = [0x780D_2149, 0xF64C_9087, 0x05FA_5BA2, 0x0445_58E2];
/// Whether a prompt is written down here.
fn is_new(told: &[(u32, Vec3)], hash: u32, at: Vec3) -> bool {
    let before = || told.iter().filter(move |t| t.0 == hash);
    told.len() < LINES
        && !ALWAYS.contains(&hash)
        && before().count() < TIMES
        && before().all(|t| (t.1 - at).length() > APART_M)
}

/// Places in a prompt's memory count within this of the character (m).
const PLACE_M: f32 = 5.0;

#[derive(Default)]
pub struct Watch {
    next_us: u64,
    /// Looked up: the commands, and whether the list is where it is expected.
    known: Option<(Commands, bool)>,
    /// What had its lines: a prompt's hash, and where the character was.
    told: Vec<(u32, Vec3)>,
}

impl Watch {
    /// Each run of the dot's task (the home thread).
    pub fn run(&mut self, g: &Game<'_>, now_us: u64) {
        if now_us < self.next_us || !(logs() || marks()) {
            return;
        }
        self.next_us = now_us + EVERY_US;
        let base = viper_rt::link::game_base();
        let (commands, list_ok) = *self.known.get_or_insert_with(|| look_up(g, base));
        if !list_ok {
            return;
        }
        let Some(on) = all_shown(base).filter(|on| !on.is_empty()) else {
            return;
        };
        let Ok(player) = g.player() else { return };
        let Ok(at) = player.position() else { return };
        let ped = player.entity().address();
        let view = g.rendered_camera();
        let me = Me {
            at,
            palms: grab::palms(ped, now_us),
            eyes: view.position,
            look: viper_rt::math::look_direction(view.rotation),
        };
        // SAFETY: on the home thread; the handlers are these commands' own, the player is live.
        let handles = unsafe { commands.ask(ped) };
        let things = handles.map(|h| {
            let e = (h[0] != 0).then(|| g.entity_from_handle(ScriptHandle(h)).ok())??;
            thing(&e, &me)
        });
        if let Some(t) = things.iter().flatten().find(|t| t.loose) {
            OFFER.write(Offer {
                at: t.at,
                half: t.half,
                action: on[0].key().1,
                time_us: now_us,
            });
        }
        for s in on.iter().filter(|_| logs()) {
            if is_new(&self.told, s.hash, at) {
                self.told.push((s.hash, at));
                self.say(g, s, &things, &handles, &me, on.len());
            }
        }
    }

    fn say(
        &self,
        g: &Game<'_>,
        s: &Shown,
        things: &[Option<Thing>; 2],
        handles: &[[u64; 2]; 2],
        me: &Me,
        on: usize,
    ) {
        let word = |k: usize| {
            things[k].as_ref().map_or_else(
                || match handles[k] {
                    [0, _] => String::from("nothing"),
                    h => format!("no live entity ({h:x?})"),
                },
                |t| t.words.clone(),
            )
        };
        let found = places(&s.own, me.at, PLACE_M);
        let all = around(g, me);
        let mut same = held(&s.own, &all, "the prompt");
        same.extend(held(&s.row, &all, "its row"));
        let place = |p: &(usize, Vec3, &str)| format!("+{:#x}{}: {}", p.0, p.2, me.far(p.1));
        viper::log!(
            "vr offers: {}: prompt {:#010x}, buttons {}, one of {on} on; the player's target: {}; being taken: {}; texts: {}",
            self.told.len(),
            s.hash,
            list(&s.actions, 4, action_word),
            word(0),
            word(1),
            list(&texts(&s.own), 4, |t| format!("+{:#x} \"{}\"", t.0, t.1)),
        );
        viper::log!(
            "vr offers: {}: places in the prompt: {}; what is near by and named in it: {}; near by: {}",
            self.told.len(),
            list(&found, 3, place),
            list(&same, 4, String::clone),
            near_by(g, me)
        );
        viper::log!(
            "vr offers: {}: numbers in its row: {}; in the prompt: {}",
            self.told.len(),
            numbers(&s.row, 40),
            numbers(s.own.get(..0x200).unwrap_or(&s.own), 50)
        );
    }
}

/// The first time: where the commands and the list are, for the log too.
fn look_up(g: &Game<'_>, base: usize) -> (Commands, bool) {
    let find = |id: u64| g.command_handler(id).unwrap_or(0);
    let c = Commands {
        target: find(TARGET),
        loot: find(LOOT),
    };
    let list_ok = copied(base + LIST_RVA, LIST_CODE.len()).is_some_and(|b| b == LIST_CODE);
    let word = |there: bool| if there { "there" } else { "NOT there" };
    viper::log!(
        "vr offers: offers_log={} offers_mark={}; the list of prompts is {}{}, the commands for the player's target {} and for what is taken {}; for later: {}",
        logs(),
        marks(),
        word(list_ok),
        if list_ok { "" } else { ": nothing is looked at" },
        word(c.target != 0),
        word(c.loot != 0),
        list(&LATER, 3, |(name, id)| match copied(find(*id), 16) {
            Some(b) => format!("{name} {b:02x?}"),
            None => format!("{name} not there"),
        })
    );
    (c, list_ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(b: &mut [u8], at: usize, v: &[u8]) {
        b[at..at + v.len()].copy_from_slice(v);
    }

    fn prompt(n: u32, actions: &[u32]) -> Option<Shown> {
        let (mut row, mut own) = (alloc::vec![0u8; ROW_SIZE], alloc::vec![0u8; PROMPT_SIZE]);
        put(&mut row, ROW_HASH, &7u32.to_le_bytes());
        put(&mut own, ACTIONS_N, &n.to_le_bytes());
        for (k, a) in actions.iter().enumerate() {
            put(&mut own, ACTIONS_AT + 4 * k, &a.to_le_bytes());
        }
        shown(&row, own)
    }

    #[test]
    fn the_names_are_the_games_own() {
        // VISE's number for the same action (`gameui_prompt_control_action`).
        assert_eq!(ACTIONS[0].0, 0x5181_713D);
        assert_eq!(action_word(&0x5181_713D), "INPUT_CONTEXT_A (A)");
        assert_eq!(action_word(&5), "0x00000005");
    }

    #[test]
    fn the_manager_is_where_the_code_takes_it_from() {
        let way = u32::from_le_bytes([LIST_CODE[3], LIST_CODE[4], LIST_CODE[5], LIST_CODE[6]]);
        assert_eq!(MANAGER_RVA, LIST_RVA + 7 + way as usize);
        // VISE's `prompt_manager_slot_rva`.
        assert_eq!(MANAGER_RVA, 0x0A9B_3E18);
    }

    #[test]
    fn a_prompt_has_its_buttons_and_a_hidden_one_is_none() {
        let s = prompt(2, &[0x5181_713D, 9]).unwrap();
        assert_eq!((s.key(), s.actions.len()), ((7, 0x5181_713D), 2));
        // None, and a count that cannot be.
        assert_eq!(prompt(0, &[3]).unwrap().key(), (7, 0));
        assert!(prompt(900, &[3]).unwrap().actions.is_empty());
        let mut own = alloc::vec![0u8; PROMPT_SIZE];
        own[HIDDEN] = 1;
        assert!(shown(&[], own).is_none());
    }

    #[test]
    fn a_place_is_found_as_it_is_and_in_its_tile() {
        let me = Vec3::new(1000.0, -500.0, 20.0);
        let mut b = alloc::vec![0u8; 0x80];
        for (k, v) in [1001.0f32, -500.5, 21.0].iter().enumerate() {
            put(&mut b, 0x14 + 4 * k, &v.to_le_bytes());
        }
        // 31 * 32 + 9 and -16 * 32 + 11.
        for (k, v) in [9.0f32, 11.0, 20.5].iter().enumerate() {
            put(&mut b, 0x40 + 4 * k, &v.to_le_bytes());
        }
        put(&mut b, 0x4C, &31i16.to_le_bytes());
        put(&mut b, 0x4E, &(-16i16).to_le_bytes());
        let found = places(&b, me, 5.0);
        assert_eq!(found.iter().map(|p| p.0).collect::<Vec<_>>(), [0x14, 0x40]);
        assert!((found[1].1 - Vec3::new(1001.0, -501.0, 20.5)).length() < 1e-3);
        assert!(places(&b, Vec3::new(0.0, 0.0, 900.0), 5.0).is_empty());
        assert!(places(&b[..8], me, 5.0).is_empty());
    }

    #[test]
    fn a_prompt_is_written_down_a_few_times_and_the_four_that_are_always_on_never() {
        let at = |x: f32| Vec3::new(x, 0.0, 0.0);
        let mut told = Vec::new();
        assert!(is_new(&told, 7, at(0.0)) && !is_new(&told, ALWAYS[2], at(0.0)));
        told.push((7, at(0.0)));
        assert!(!is_new(&told, 7, at(5.0)) && is_new(&told, 8, at(5.0)));
        told.push((7, at(20.0)));
        assert!(!is_new(&told, 7, at(30.0)) && is_new(&told, 7, at(40.0)));
        told.push((7, at(40.0)));
        assert!(!is_new(&told, 7, at(900.0)));
        told.resize(LINES, (9, at(0.0)));
        assert!(!is_new(&told, 8, at(0.0)));
    }

    #[test]
    fn what_is_near_by_is_found_in_the_memory_and_numbers_are_told() {
        let mut b = alloc::vec![0u8; 0x40];
        put(&mut b, 0x10, &0x77u64.to_le_bytes());
        put(&mut b, 0x18, &0x7FF6_1234_5678u64.to_le_bytes());
        let near = [
            ([0x77, 0x7FF6_0000_0000], String::from("a can")),
            ([0, 0x7FF6_1234_5678], String::from("a car")),
        ];
        let found = held(&b, &near, "here");
        assert_eq!(found, ["here +0x10: a can", "here +0x18: a car"]);
        // (The address is no number.)
        assert_eq!(numbers(&b, 9), "+10=77");
        assert_eq!(numbers(&b[..0x10], 9), "none");
    }

    #[test]
    fn a_text_is_told_from_numbers() {
        assert_eq!(text(b"Take\0....", 3).as_deref(), Some("Take"));
        assert_eq!(text(b"No\0", 3), None);
        assert_eq!(text(b"1234\0", 3), None);
        assert_eq!(text(b"no end", 3), None);
        assert_eq!(text(b"Take\x01\0", 3), None);
    }

    #[test]
    fn an_offer_is_over_soon_and_its_ring_is_the_players_choice() {
        let o = Offer {
            at: Vec3::new(1.0, 2.0, 3.0),
            half: 0.1,
            action: 0,
            time_us: 1_000_000,
        };
        OFFER.write(o);
        assert_eq!(now(1_000_000 + FRESH_US - 1), Some(o));
        assert_eq!(now(1_000_000 + FRESH_US), None);
        assert_eq!(mark(1_000_001), None);
        set_mark(true);
        assert!(mark(1_000_001).is_some_and(|m| (m.1 - 0.13).abs() < 1e-5));
        set_mark(false);
    }
}
