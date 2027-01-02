//! The VR menu as an app on the game's phone (`phone_app`, on as it comes).
//!
//! Two tiles at the end of the phone's home screen: "VR" opens the settled menu, "VR Tests" only
//! what is being tried now (vrmenu.rs `TESTS_ROWS`). Should there be room for one tile only, it
//! opens a page that asks for either. The menu is the one of vrmenu.rs, drawn for the phone's
//! small screen (phonepage.rs) and shown on the handset (handset.rs); while it is open the host
//! keeps the pad from the game, as for the menu over the view, so B never reaches the phone or the
//! player. B on the first page goes back to the home screen.
//!
//! What of this rests on things nobody has seen in this game yet is listed in `docs/PHONE_APP.md`,
//! with the line of the watcher's log (phonewatch.rs) that settles each. Whatever is not as
//! expected: no tiles, one line in the log, and the phone as it was.
//!
//! **Threads.** The tiles and the selected one's line are written on the script's own thread, in
//! its own commands (phonehooks.rs). The screen is drawn there too, each time the script asks for
//! its next event; should it not ask, the timer draws as that script. Textures are made by the
//! timer, on VIper's home thread.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper::textures::RuntimeTexture;
use viper::{Flow, Game, Mod};
use viper_rt::hash::joaat;
use viper_rt::script::{self, Thread};
use viper_rt::sys::{now_us, thread_id};

use crate::handset::{End, Handlers, Picture, Screen, Want};
use crate::phonepage::{self, Letters, Page};
use crate::phonetile::{self, Focus, No, Script, Take};
use crate::phoneui::{self, Event, Tile};
use crate::vrmenu::{self, Door};
use crate::{phonehooks, phonewatch, Locked};

/// Our tiles: their ids, and the word under "VR" in their icons.
const TILES: [(u32, &str); 2] = [(joaat("vivr_vr"), ""), (joaat("vivr_vr_tests"), "Tests")];
const IDS: [u32; 2] = [TILES[0].0, TILES[1].0];
/// The names of their icons' textures.
const ICON_NAMES: [&str; 2] = ["vivr_vr_icon", "vivr_vr_tests_icon"];
/// The script draws the screen; if it has not asked for an event for this long, the timer does.
const SILENT_US: u64 = 100_000;
/// A page's texture is kept this long after the next one took its place.
const KEEP_US: u64 = 500_000;
/// Said when the menu could not be shown there. (The log has the reason.)
const CLOSED_ITSELF: &str =
    "VR: the VR app on the phone closed itself. The phone and the game are fine. Hold Menu to open the VR menu.";
/// What the game says of the screen is told once more in the log after this.
const SCREEN_AGAIN_US: u64 = 2_000_000;
/// The screen is given back within this, or left as it is.
const CLOSE_US: u64 = 10_000_000;
/// As the watcher: how long a list may take to be filled.
const FILL_US: u64 = 1_000_000;

/// `phone_app`, as the game started. While it is off nothing here runs and nothing is put into the
/// game for it ([`register`]); the watcher's detours ask this before they tell of anything.
static WANTED: AtomicBool = AtomicBool::new(false);
/// All is there and as expected: tiles are put on the phone.
static READY: AtomicBool = AtomicBool::new(false);
/// No more tiles in this session.
static OFF: AtomicBool = AtomicBool::new(false);
/// Nor is the app opened from one that is there still: the screen could not be had.
static SHUT: AtomicBool = AtomicBool::new(false);
/// The icons' keys (0: not there yet).
static ICONS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// How many of our tiles are on the home screen, and what the last filling came to.
static PLACED: AtomicU32 = AtomicU32::new(0);
static RESULT: Locked<Option<(usize, Option<No>)>> = Locked::new(None);
static FOCUS: Locked<Focus> = Locked::new(Focus::NONE);
/// Which of our tiles is selected (its id; 0: none).
static FOCUSED: AtomicU32 = AtomicU32::new(0);
/// The tile that A was pressed on.
static ASKED: AtomicU32 = AtomicU32::new(0);
static SCREEN: Locked<(Screen, Option<Handlers>)> = Locked::new((Screen::NEW, None));
/// There is something of ours on the handset, or to be.
static SCREEN_ON: AtomicBool = AtomicBool::new(false);
/// When the script last asked for an event, and how often the screen was drawn by it and by the
/// timer.
static ASKS_US: AtomicU64 = AtomicU64::new(0);
static DRAWN: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

// --- On the game's threads (phonehooks.rs) ---------------------------------------------------------

fn icon_of(key: u64) -> Option<usize> {
    if key == 0 || !READY.load(Ordering::Acquire) {
        return None;
    }
    ICONS.iter().position(|k| k.load(Ordering::Relaxed) == key)
}

/// Whether the interface asks about one of our icons.
pub fn is_icon(key: u64) -> bool {
    icon_of(key).is_some()
}

/// The picture of one of our icons, as the interface wants it: `context`, `data` and `place` are
/// what it asked with. `None`: not ours.
pub fn icon_image(context: usize, data: usize, key: u64, place: usize) -> Option<usize> {
    use viper_rt::engine::plausible;
    let i = icon_of(key)?;
    // (The rectangle is four numbers of 4 bytes: it need not lie at a multiple of 8.)
    if ![context, data].into_iter().all(plausible) || !phoneui::may_lie(place, 4) {
        return None;
    }
    #[repr(C, align(16))]
    struct Rectangle([f32; 4]);
    // SAFETY: what the function itself reads from the same arguments (phoneui.rs).
    let (renderer, flags, at) = unsafe {
        (
            ((context + 0x18) as *const usize).read_unaligned(),
            ((data + 0x10) as *const u32).read_unaligned(),
            Rectangle((place as *const [f32; 4]).read_unaligned()),
        )
    };
    if !plausible(renderer) {
        return None;
    }
    type Of = extern "C" fn(usize, u32, u64, u32, *const Rectangle) -> usize;
    let of = viper_rt::hooks::game_base() + phoneui::DICT_PICTURE as usize;
    // SAFETY: its code was looked at before READY; the dictionary is ours and loaded.
    let image = unsafe {
        core::mem::transmute::<usize, Of>(of)(renderer, flags, key, joaat(ICON_NAMES[i]), &at)
    };
    (image != 0).then_some(image)
}

/// The list of tiles was emptied: the phone goes away, or is about to be filled. Ours are gone with
/// the others, and an A on one of them that was not answered yet counts no more.
pub fn emptied() {
    if !WANTED.load(Ordering::Relaxed) {
        return;
    }
    PLACED.store(0, Ordering::Relaxed);
    FOCUSED.store(0, Ordering::Relaxed);
    ASKED.store(0, Ordering::Release);
    let _ = FOCUS.try_with(thread_id(), Focus::forget);
}

/// The home screen's script has just put its last tile in the list. On its thread.
pub fn filled() {
    if !WANTED.load(Ordering::Relaxed) {
        return;
    }
    emptied();
    let me = thread_id();
    if !READY.load(Ordering::Acquire) || OFF.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: on a game thread, in a game that VIper checked; it only answers.
    let by_script = unsafe { script::current() }.is_some_and(|id| id != 0);
    let result = if !by_script {
        (0, Some(No::Ever("no script fills the list")))
    } else if !vrmenu::has_host() {
        (0, Some(No::Now("the headset's host is not there")))
    } else {
        let tiles: [Tile; 2] = core::array::from_fn(|i| Tile {
            id: IDS[i],
            // (A label that the game has no text for: it is not shown, phonetile.rs `Focus`.)
            label: IDS[i],
            icon: ICONS[i].load(Ordering::Relaxed),
            enabled: true,
            ..Tile::default()
        });
        phonetile::append_all(&Script, &tiles)
    };
    PLACED.store(result.0 as u32, Ordering::Relaxed);
    if matches!(result.1, Some(No::Ever(_))) {
        OFF.store(true, Ordering::Relaxed);
    }
    let _ = RESULT.try_with(me, |r| *r = Some(result));
}

/// A script has asked for the next event of the phone's channel; `record` is where it got it, if
/// there is one. On its thread.
pub fn peeked(record: Option<usize>) {
    let now = now_us();
    ASKS_US.store(now, Ordering::Relaxed);
    let placed = (PLACED.load(Ordering::Relaxed) as usize).min(IDS.len());
    if placed != 0 {
        match record {
            Some(at) => event(at, &IDS[..placed]),
            None if FOCUSED.load(Ordering::Relaxed) != 0 => {
                let _ = FOCUS.try_with(thread_id(), |f| f.keep(&Script));
            }
            None => {}
        }
    }
    if SCREEN_ON.load(Ordering::Acquire) {
        draw(0, now);
    }
}

fn event(at: usize, tiles: &[u32]) {
    // SAFETY: the script's own copy of the event, which the command has just written.
    let e = unsafe { (at as *const Event).read_unaligned() };
    let take = FOCUS.try_with(thread_id(), |f| {
        let take = f.event(&Script, &e, tiles);
        FOCUSED.store(f.ours().unwrap_or(0), Ordering::Relaxed);
        take
    });
    // (Asked again from inside the line above: telling of a field can make the script look at its
    // events. The A on our tile must not open the app that was selected before.)
    let take = take.unwrap_or_else(|| nested(&e, FOCUSED.load(Ordering::Relaxed)));
    if let Take::Open(id) = take {
        ASKED.store(id, Ordering::Release);
    }
    if take != Take::Pass {
        // SAFETY: as above: the kind of event is its first word, and 0 is none the script knows.
        unsafe { (at as *mut u32).write_unaligned(0) };
    }
}

fn nested(e: &Event, focused: u32) -> Take {
    match (e.kind, e.hash) {
        (phoneui::SELECT, phoneui::LAUNCH) if focused != 0 => Take::Open(focused),
        _ => Take::Pass,
    }
}

/// Looks after the handset's screen: by the script (0) or by the timer as the script (1).
fn draw(by: usize, now: u64) {
    let _ = SCREEN.try_with(thread_id(), |(s, commands)| {
        if let Some(c) = commands {
            let before = s.drawn;
            s.tick(c, now);
            DRAWN[by].fetch_add(s.drawn.saturating_sub(before), Ordering::Relaxed);
        }
        if s.idle() {
            SCREEN_ON.store(false, Ordering::Release);
        }
    });
}

// --- The timer (home thread) -----------------------------------------------------------------------

/// Which page the tile with this id opens, with `placed` tiles of ours on the phone.
fn door(id: u32, placed: u32) -> Door {
    match id {
        _ if placed < 2 => Door::Both,
        id if id == IDS[1] => Door::Tests,
        _ => Door::Menu,
    }
}

/// What the last filling came to, for the log.
fn result_line(placed: usize, no: Option<No>) -> String {
    let why = match no {
        Some(No::Now(w)) => format!(": {w}"),
        Some(No::Ever(w)) => format!(": {w}; not tried again until the game starts next"),
        None => String::new(),
    };
    match placed {
        0 => format!("no icon{why}"),
        1 => format!("one icon for the menu and the tests{why}"),
        _ => format!("both icons are on the home screen{why}"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Closed,
    Open,
    Closing,
}

struct App {
    prepared: bool,
    icons: Vec<RuntimeTexture>,
    letters: Option<Letters>,
    told: Option<(usize, Option<No>)>,
    stage: Stage,
    since: u64,
    why: &'static str,
    thread: Option<Thread>,
    /// The page that was drawn last, its texture while the game makes it, the one that is shown,
    /// and those before it with when they were last.
    page: Option<Page>,
    coming: Option<(RuntimeTexture, Picture)>,
    shown: Option<RuntimeTexture>,
    old: Vec<(RuntimeTexture, u64)>,
    pages: u32,
    refused: u32,
    /// The screen was told of in the log: as ours was put there, and a while later.
    screen_told: u8,
}

impl App {
    fn new() -> App {
        App {
            prepared: false,
            icons: Vec::new(),
            letters: None,
            told: None,
            stage: Stage::Closed,
            since: 0,
            why: "",
            thread: None,
            page: None,
            coming: None,
            shown: None,
            old: Vec::new(),
            pages: 0,
            refused: 0,
            screen_told: 0,
        }
    }

    /// Once, with the player in the game: everything that has to be there.
    fn prepare(&mut self, g: &Game<'_>) -> Result<(), String> {
        // Called or read by the tiles and the icons, besides what is passed through.
        for (name, rva, _) in phoneui::CODE {
            let passed = [phoneui::PEEK, phoneui::ENQUEUE, phoneui::CLEARED];
            let also = [phoneui::CREATE_TEXT, phoneui::PICTURE];
            let more = [phoneui::PICTURE_READY, phoneui::PICTURE_SIZE];
            let relays = passed.iter().chain(&also).chain(&more);
            if !relays.copied().any(|r| r == *rva) && !phonehooks::usable(*rva) {
                return Err(format!("the game's code is not as expected ({name})"));
            }
        }
        let commands =
            Handlers::find(g).map_err(|n| format!("{n} of the handset's commands are missing"))?;
        SCREEN
            .with(|s| s.1 = Some(commands))
            .ok_or("the screen was busy")?;
        let letters = Letters::read();
        for ((_, word), name) in TILES.iter().zip(ICON_NAMES) {
            let c = phonepage::icon(&letters, word);
            let t = g
                .create_texture(name, c.w as u32, c.h as u32, &c.px)
                .map_err(|e| format!("its icon could not be made: {e}"))?;
            self.icons.push(t);
        }
        self.letters = Some(letters);
        // SAFETY: on the home thread, in the game.
        unsafe { phonehooks::serve() }
    }

    fn give_up(&mut self, why: &str) {
        READY.store(false, Ordering::Release);
        OFF.store(true, Ordering::Relaxed);
        viper::log!("vr phone app: no icon: {why}");
    }

    /// Whether the icons are there; once they are, tiles may come.
    fn icons_ready(&mut self, g: &Game<'_>) -> bool {
        if READY.load(Ordering::Relaxed) {
            return true;
        }
        if self.icons.iter().any(|t| t.failed(g)) {
            self.give_up("the game did not take its pictures");
            return false;
        }
        for (t, key) in self.icons.iter().zip(&ICONS) {
            let Some(d) = t.dict(g) else { return false };
            key.store(d.key(), Ordering::Relaxed);
        }
        READY.store(true, Ordering::Release);
        viper::log!("vr phone app: ready: its icons come when the phone is opened next");
        true
    }

    fn tick(&mut self, g: &Game<'_>, now: u64) {
        if viper_rt::engine::local_ped() == 0 && self.stage == Stage::Closed {
            return;
        }
        if !self.prepared {
            self.prepared = true;
            if let Err(why) = self.prepare(g) {
                self.give_up(&why);
            }
        }
        if !phonewatch::on() {
            // (The watcher says so in the log.)
            phonehooks::filling_late(now, FILL_US);
        }
        if let Some(Some(r)) = RESULT.with(|r| r.take()) {
            if self.told != Some(r) {
                self.told = Some(r);
                viper::log!("vr phone app: {}", result_line(r.0, r.1));
                if let Some(w) = phonetile::refused() {
                    viper::log!("vr phone app: the write that was refused: {w}");
                }
            }
        }
        if !OFF.load(Ordering::Relaxed) && !self.icons_ready(g) {
            return;
        }
        let asked = ASKED.swap(0, Ordering::AcqRel);
        match self.stage {
            Stage::Closed if asked != 0 && !SHUT.load(Ordering::Relaxed) => self.open(asked, now),
            Stage::Closed => {}
            Stage::Open => self.keep_open(g, now),
            Stage::Closing => self.keep_closing(g, now),
        }
    }

    fn open(&mut self, id: u32, now: u64) {
        let door = door(id, PLACED.load(Ordering::Relaxed));
        if SCREEN.with(|s| s.0.open(now)).is_none() {
            return;
        }
        DRAWN.iter().for_each(|d| d.store(0, Ordering::Relaxed));
        (self.page, self.pages, self.refused) = (None, 0, 0);
        self.screen_told = 0;
        (self.stage, self.since) = (Stage::Open, now);
        vrmenu::phone_open(door);
        SCREEN_ON.store(true, Ordering::Release);
        viper::log!("vr phone app: opened ({door:?})");
    }

    /// The menu leaves the phone, and the phone's own screen comes back.
    fn close(&mut self, why: &'static str, now: u64) {
        let _ = SCREEN.with(|(s, _)| {
            if s.want == Want::Show {
                s.want = Want::Close;
            }
        });
        if vrmenu::on_phone() {
            vrmenu::phone_close();
        }
        self.why = why;
        viper::log!(
            "vr phone app: closing after {} ms: {why}",
            now.saturating_sub(self.since) / 1000
        );
        (self.stage, self.since) = (Stage::Closing, now);
    }

    fn fail(&mut self, g: &Game<'_>, why: &'static str, now: u64) {
        OFF.store(true, Ordering::Relaxed);
        SHUT.store(true, Ordering::Relaxed);
        self.close(why, now);
        let _ = g.notify(CLOSED_ITSELF);
    }

    fn keep_open(&mut self, g: &Game<'_>, now: u64) {
        let end = SCREEN.with(|s| s.0.end).flatten();
        let after = now.saturating_sub(self.since);
        if self.screen_told == 0 || self.screen_told == 1 && after > SCREEN_AGAIN_US {
            let there = SCREEN.with(|s| s.0.there().then(|| s.0.note()));
            if let Some(note) = there.flatten() {
                self.screen_told += 1;
                viper::log!("vr phone app: {} ms: {note}", after / 1000);
            }
        }
        match end {
            _ if !vrmenu::on_phone() => return self.close("the player left it", now),
            Some(End::Failed(why)) => return self.fail(g, why, now),
            Some(End::Away) => return self.close("the phone was put away", now),
            Some(End::Taken) => return self.close("the game needs the phone's screen", now),
            None => {}
        }
        if let Err(why) = self.next_page(g, now) {
            return self.fail(g, why, now);
        }
        if !self.help(now) {
            self.close("the phone's script is gone", now);
        }
    }

    fn keep_closing(&mut self, g: &Game<'_>, now: u64) {
        let lost = now.saturating_sub(self.since) > CLOSE_US;
        if SCREEN_ON.load(Ordering::Acquire) && !lost {
            self.help(now);
            return;
        }
        if lost {
            // (Its target stays with the game: better that than one that is still in use.)
            OFF.store(true, Ordering::Relaxed);
            SHUT.store(true, Ordering::Relaxed);
            SCREEN_ON.store(false, Ordering::Release);
            let _ = SCREEN.with(|s| s.0 = Screen::NEW);
        }
        for t in self.textures() {
            t.release(g);
        }
        let [a, b] = [0, 1].map(|i| DRAWN[i].load(Ordering::Relaxed));
        viper::log!(
            "vr phone app: closed ({}): {} pages; the screen drawn {a} times by the phone's script and {b} by the timer; {}",
            self.why,
            self.pages,
            if lost {
                "its render target was NOT given back; not opened again until the game starts next"
            } else {
                "the phone has its own screen again"
            }
        );
        self.stage = Stage::Closed;
    }

    fn textures(&mut self) -> Vec<RuntimeTexture> {
        let mut all: Vec<RuntimeTexture> = self.old.drain(..).map(|o| o.0).collect();
        all.extend(self.coming.take().map(|c| c.0));
        all.extend(self.shown.take());
        all
    }

    /// Draws for the phone's script while it does not ask for events; `false`: it is gone.
    fn help(&mut self, now: u64) -> bool {
        if now.saturating_sub(ASKS_US.load(Ordering::Relaxed)) < SILENT_US {
            return true;
        }
        let id = phonehooks::home_script();
        if self.thread.is_none_or(|t| t.id != id) {
            self.thread = script::threads().into_iter().find(|t| t.id == id);
        }
        let Some(t) = self.thread else { return false };
        // SAFETY: inside the hook; short, and it waits for nothing.
        if unsafe { script::run_as(&t, || draw(1, now)) }.is_none() {
            self.thread = None;
            return false;
        }
        true
    }

    /// Draws the menu's page when it is another than before, and shows it once the game has it.
    fn next_page(&mut self, g: &Game<'_>, now: u64) -> Result<(), &'static str> {
        let late = |o: &(RuntimeTexture, u64)| now.saturating_sub(o.1) > KEEP_US;
        for (t, _) in self.old.iter().filter(|o| late(o)) {
            t.release(g);
        }
        self.old.retain(|o| !late(o));
        if let Some((t, picture)) = self.coming {
            if t.failed(g) {
                return Err("the game did not take a page");
            }
            if t.is_ready(g) && SCREEN.with(|s| s.0.picture = picture).is_some() {
                self.coming = None;
                if let Some(before) = self.shown.replace(t) {
                    self.old.push((before, now));
                }
            }
            return Ok(());
        }
        let page = vrmenu::phone_page();
        let (Some(p), Some(l)) = (&page, &self.letters) else {
            return Ok(());
        };
        if page == self.page {
            return Ok(());
        }
        let c = phonepage::draw(l, p);
        self.pages += 1;
        let name = format!("vivr_vr_page_{}", self.pages % 16);
        match g.create_texture(&name, c.w as u32, c.h as u32, &c.px) {
            Ok(t) => {
                // (A dictionary's key is known only once it is there; it comes from the name.)
                let key = viper_rt::engine::txd_key(&name);
                let name = joaat(&name);
                self.coming = Some((t, Picture { key, name }));
                self.page = page;
                self.refused = 0;
                Ok(())
            }
            Err(_) if self.refused < 30 => {
                self.refused += 1;
                Ok(())
            }
            Err(_) => Err("no page could be made"),
        }
    }

    fn unload(&mut self, g: &Game<'_>) {
        READY.store(false, Ordering::Release);
        OFF.store(true, Ordering::Relaxed);
        if SCREEN_ON.swap(false, Ordering::AcqRel) {
            // The phone's own screen back at once; our target stays behind.
            let _ = SCREEN.with(|s| s.0.want = Want::Close);
            let id = phonehooks::home_script();
            if let Some(t) = script::threads().into_iter().find(|t| t.id == id) {
                // SAFETY: as in `help`.
                unsafe { script::run_as(&t, || draw(1, now_us())) };
            }
        }
        phonehooks::unload();
        for t in self.textures().into_iter().chain(self.icons.drain(..)) {
            t.release(g);
        }
    }
}

/// (`phone_app`) Puts the VR menu on the phone, if it is wanted.
pub(crate) fn register(m: &mut Mod, on: bool) {
    WANTED.store(on, Ordering::Relaxed);
    if !on {
        return;
    }
    let app = alloc::rc::Rc::new(core::cell::RefCell::new(App::new()));
    let a = app.clone();
    m.on_start(move |g| {
        let a = a.clone();
        let _ = g.every(1, move |g| {
            if let Ok(mut a) = a.try_borrow_mut() {
                a.tick(g, now_us());
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
    m.on_unload(move |g| {
        if let Ok(mut a) = app.try_borrow_mut() {
            a.unload(g);
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tile_opens_its_own_and_one_alone_asks() {
        assert_eq!(door(IDS[0], 2), Door::Menu);
        assert_eq!(door(IDS[1], 2), Door::Tests);
        assert_eq!(door(IDS[0], 1), Door::Both);
    }

    #[test]
    fn our_ids_are_nobody_else_s() {
        assert_ne!(IDS[0], IDS[1]);
        for id in IDS {
            assert!(id != 0 && phoneui::app_name(id).is_none());
            assert!(![phoneui::LAUNCH, phoneui::BACK, phoneui::ACCEPT].contains(&id));
        }
    }

    #[test]
    fn a_press_looked_at_from_inside_opens_ours_and_not_the_script_s() {
        let e = |kind, hash| Event {
            kind,
            hash,
            ..Event::default()
        };
        let launch = e(phoneui::SELECT, phoneui::LAUNCH);
        assert_eq!(nested(&launch, IDS[1]), Take::Open(IDS[1]));
        assert_eq!(nested(&launch, 0), Take::Pass);
        assert_eq!(
            nested(&e(phoneui::SELECT, phoneui::BACK), IDS[1]),
            Take::Pass
        );
    }

    #[test]
    fn until_it_is_ready_no_picture_is_ours() {
        assert!(!is_icon(0));
        assert!(!is_icon(42));
        assert_eq!(icon_image(0x10_0000, 0x10_0000, 42, 0x10_0000), None);
    }

    #[test]
    fn the_log_says_what_came_of_it() {
        assert_eq!(result_line(2, None), "both icons are on the home screen");
        let full = result_line(1, Some(No::Now("no room for one more tile")));
        assert_eq!(
            full,
            "one icon for the menu and the tests: no room for one more tile"
        );
        assert!(result_line(0, Some(No::Ever("x"))).contains("not tried again"));
    }
}
