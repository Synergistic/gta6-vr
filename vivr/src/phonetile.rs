//! Puts tiles of our own at the end of the phone's home screen, and looks after the line under the
//! tiles while one of them is selected.
//!
//! The list of tiles is the script machine's own: an array of boxes, each with a tile in it. The
//! script has just filled it when this runs, on the script's own thread, so nothing else touches
//! it. The order matters: the collector may move every object whenever a new one is asked for, so
//! all is looked up again after each, a box lies in the array (where the collector sees it) before
//! its tile is made, and the list's count goes up last of all. Whatever is not as expected before
//! that leaves the list as the game made it, and our box is taken out of the array again.
//!
//! The procedure is **VISE**'s (letilav0, MIT: `append_phone_tile`, `phone_event_checked` in
//! `core/src/game_ui.cpp`), the look at where a new object lies is **ViceHook**'s (Ethan Aldrich,
//! MIT: `src/flow.cpp`); written anew in Rust. Notices in `THIRD_PARTY.md`.

use viper_rt::engine::plausible;

use crate::phoneui::{self, Live, Mem, Named, Tile, FIELDS};

/// The script machine: what it holds, and its functions that the work needs.
pub trait Vm: Mem {
    fn put(&self, at: usize, bytes: &[u8]) -> bool;
    /// Where the home screen's fields are now.
    fn home(&self) -> Option<usize>;
    /// A new object of a class, all zero. It may move every other.
    fn new_object(&self, class: usize) -> Option<usize>;
    /// Puts an object in an array.
    fn store(&self, array: usize, index: u32, object: usize);
    /// Tells the interface that a field has changed, or that a list has one more.
    fn changed(&self, field: usize);
    fn grown(&self, field: usize);
    /// Whether an object lies where the collector keeps the new ones: only there may another
    /// object be written into it without telling the collector.
    fn is_new(&self, object: usize) -> bool;
}

/// Why there is no tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// Not this time (it is tried again when the phone opens next).
    Now(&'static str),
    /// The game's own functions did something else than expected: never again in this session.
    Ever(&'static str),
}

/// A tile's fields, and in them: id, label, icon, dot, enabled, pulse.
const TILE_SIZE: usize = 0x20;
const ID: usize = 0;
const LABEL: usize = 4;
const ICON: usize = 8;
const DOT: usize = 0x10;
const ENABLED: usize = 0x11;
const PULSE: usize = 0x12;
/// In a box: its tile, and a word that every box of the list has alike.
const BOX_TILE: usize = FIELDS;
const BOX_WORD: usize = FIELDS + 8;

/// The list as it is now, with one of the game's tiles to take the looks from.
struct Grid {
    home: usize,
    list: usize,
    array: usize,
    count: u32,
    changes: u32,
    len: u32,
    room: u32,
    box_class: usize,
    tile_class: usize,
    word: u64,
    like: [u8; TILE_SIZE],
}

const AT: usize = phoneui::TILES_AT[0];

impl Grid {
    /// The list of the home screen whose fields are at `home`.
    fn of(vm: &impl Vm, home: usize) -> Option<(Grid, phoneui::Tiles)> {
        let t = phoneui::tiles(vm, home, AT).filter(|t| t.whole())?;
        let list = vm.ptr(home + AT)?;
        let array = vm.ptr(list + phoneui::LIST_ARRAY)?;
        // The last one with an icon (VISE: the very last may be a blank).
        let i = t.tiles().iter().rposition(|t| t.icon != 0)?;
        let b = vm.ptr(array + phoneui::ARRAY_FIRST + 8 * i)?;
        let tile = vm.ptr(b + BOX_TILE)?;
        let mut like = [0; TILE_SIZE];
        vm.copy(tile + FIELDS, &mut like).then_some(())?;
        let g = Grid {
            home,
            list,
            array,
            count: t.count,
            changes: t.changes,
            len: t.len,
            room: t.room,
            box_class: phoneui::class_at(vm, b)?,
            tile_class: phoneui::class_at(vm, tile)?,
            word: vm.u64(b + BOX_WORD)?,
            like,
        };
        Some((g, t))
    }

    fn read(vm: &impl Vm) -> Option<(Grid, phoneui::Tiles)> {
        Grid::of(vm, vm.home()?)
    }

    fn slot(&self, i: u32) -> usize {
        self.array + phoneui::ARRAY_FIRST + 8 * i as usize
    }
}

/// Puts `tile` at the end of the list; how many there are then. On the script's thread, right
/// after the script filled the list. If that fails, the list is as it was and our box is out again.
pub fn append(vm: &impl Vm, tile: &Tile) -> Result<u32, No> {
    let mut boxed = None;
    let r = try_append(vm, tile, &mut boxed);
    if let (Err(_), Some(at)) = (r, boxed) {
        take_out(vm, at);
    }
    r
}

/// Takes our box out of place `at` of the array, which is after the list's last: only the array knew
/// of it. (To write nothing where an object was needs no word to the collector: that is for the objects
/// that are written.) If the list has grown since, the place is the script's.
fn take_out(vm: &impl Vm, at: u32) {
    let slot = Grid::read(vm)
        .filter(|(g, _)| g.count == at && at < g.room)
        .map(|(g, _)| g.slot(at));
    if let Some(slot) = slot.filter(|s| vm.ptr(*s).is_some()) {
        vm.put(slot, &[0; 8]);
    }
}

/// [`append`]; `boxed`: our box lies in this place of the array.
fn try_append(vm: &impl Vm, tile: &Tile, boxed: &mut Option<u32>) -> Result<u32, No> {
    // (Gone or empty, as it is while the phone goes away, is nothing wrong.)
    let home = vm.home().ok_or(No::Now("no home screen by its name now"))?;
    if phoneui::tiles(vm, home, AT).is_some_and(|t| t.count == 0) {
        return Err(No::Now("the list is empty"));
    }
    let (g, t) = Grid::of(vm, home).ok_or(No::Now("the list does not read as one"))?;
    if t.tiles().iter().any(|t| t.id == tile.id) {
        return Ok(g.count);
    }
    if g.count >= g.room || g.count as usize >= phoneui::MOST_TILES {
        return Err(No::Now("no room for one more tile"));
    }
    let at = g.count;
    // The list again, and that nobody has changed it.
    let again = || match Grid::read(vm) {
        Some((g, _)) if g.count == at && at < g.room => Ok(g),
        Some(_) => Err(No::Now("the list changed meanwhile")),
        None => Err(No::Now("the list does not read any more")),
    };

    let b = vm
        .new_object(g.box_class)
        .ok_or(No::Now("no new box came"))?;
    let g = again()?;
    if phoneui::class_of(vm, b) != Some(phoneui::BOX_CLASS) {
        return Err(No::Ever("the new box is not one"));
    }
    vm.store(g.array, at, b);
    if vm.ptr(g.slot(at)) != Some(b) {
        return Err(No::Ever("the box did not go into the array"));
    }
    *boxed = Some(at);
    // (As far as the array is long, the collector looks. The home screen's is as long as its room
    // from the start: run 46.)
    let word = |v: u32| v.to_le_bytes();
    if !vm.put(g.array + phoneui::ARRAY_LEN, &word(g.len.max(at + 1))) {
        return Err(No::Now("the array's length cannot be written"));
    }

    let t = vm
        .new_object(g.tile_class)
        .ok_or(No::Now("no new tile came"))?;
    let g = again()?;
    let b = vm
        .ptr(g.slot(at))
        .filter(|b| phoneui::class_of(vm, *b) == Some(phoneui::BOX_CLASS))
        .ok_or(No::Now("the box is gone from the array"))?;
    if phoneui::class_of(vm, t) != Some(phoneui::TILE_CLASS) {
        return Err(No::Ever("the new tile is not one"));
    }
    if !vm.is_new(b) || !vm.is_new(t) {
        return Err(No::Now("the new box does not lie among the new objects"));
    }
    let mut f = g.like;
    f[ID..ID + 4].copy_from_slice(&tile.id.to_le_bytes());
    f[LABEL..LABEL + 4].copy_from_slice(&tile.label.to_le_bytes());
    f[ICON..ICON + 8].copy_from_slice(&tile.icon.to_le_bytes());
    f[DOT] = tile.dot.into();
    f[ENABLED] = tile.enabled.into();
    f[PULSE] = tile.pulse.into();
    if !vm.put(t + FIELDS, &f) {
        return Err(No::Now("the new tile cannot be written"));
    }
    if !vm.put(b + BOX_WORD, &g.word.to_le_bytes())
        || !vm.put(b + BOX_TILE, &(t as u64).to_le_bytes())
    {
        return Err(No::Now("the new box cannot be written"));
    }

    // (To tell of a field may move the objects too.)
    for field in [ID, ICON, DOT, LABEL] {
        let g = again()?;
        let t = vm
            .ptr(g.slot(at))
            .and_then(|b| vm.ptr(b + BOX_TILE))
            .ok_or(No::Now("the new tile is gone"))?;
        vm.changed(t + FIELDS + field);
    }
    let g = again()?;
    let good = vm
        .ptr(g.slot(at))
        .and_then(|b| vm.ptr(b + BOX_TILE))
        .is_some_and(|t| {
            vm.u32(t + FIELDS + ID) == Some(tile.id)
                && vm.u32(t + FIELDS + LABEL) == Some(tile.label)
                && vm.u64(t + FIELDS + ICON) == Some(tile.icon)
        });
    if !good {
        return Err(No::Ever("the new tile does not read back"));
    }
    // The count and how often it changed, side by side, in one write: both or neither.
    let both = u64::from(at + 1) | u64::from(g.changes.wrapping_add(1)) << 32;
    if !vm.put(g.list + phoneui::LIST_COUNT, &both.to_le_bytes()) {
        return Err(No::Now("the list's two counts cannot be written"));
    }
    vm.grown(g.home + AT);
    Ok(at + 1)
}

/// Puts as many of `tiles` at the end as it can, in their order; how many are there, and why not
/// the next one.
pub fn append_all(vm: &impl Vm, tiles: &[Tile]) -> (usize, Option<No>) {
    for (i, t) in tiles.iter().enumerate() {
        if let Err(no) = append(vm, t) {
            return (i, Some(no));
        }
    }
    (tiles.len(), None)
}

// --- The line under the tiles ----------------------------------------------------------------------

/// What becomes of an event of the phone's channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// The script gets it.
    Pass,
    /// The script does not see it (it takes it from the queue all the same).
    Eat,
    /// The same, and the tile with this id opens.
    Open(u32),
}

/// A tile of ours while it is selected. The script knows nothing of it and would go on offering the
/// app that was selected before; so the two fields under the tiles are ours for that long: no name
/// (our icons say theirs themselves; the game has no text for it) and "Select".
#[derive(Default)]
pub struct Focus {
    /// Which tile of ours is selected, and what the fields said before.
    on: Option<(u32, [u8; 2])>,
}

const SHOWN: [(usize, u8); 2] = [(phoneui::NAME_SHOWN, 0), (phoneui::SELECT_SHOWN, 1)];

impl Focus {
    pub const NONE: Focus = Focus { on: None };

    pub fn ours(&self) -> Option<u32> {
        self.on.map(|o| o.0)
    }

    /// The home screen was filled anew: what was selected before is no more.
    pub fn forget(&mut self) {
        self.on = None;
    }

    /// Before the script asks for its next event: the two fields stay as they should be, and what
    /// the script wrote meanwhile is what they get back.
    pub fn keep(&mut self, vm: &impl Vm) {
        let Some((_, was)) = &mut self.on else { return };
        for (was, (at, want)) in was.iter_mut().zip(SHOWN) {
            // (Looked up each time: telling of a field may move the home screen.)
            let Some(home) = vm.home() else { return };
            if let Some(now) = vm.u8(home + at).filter(|n| *n != want) {
                *was = now;
                if vm.put(home + at, &[want]) {
                    vm.changed(home + at);
                }
            }
        }
    }

    fn give_back(&mut self, vm: &impl Vm) {
        let Some((_, was)) = self.on.take() else {
            return;
        };
        for (was, (at, ours)) in was.into_iter().zip(SHOWN) {
            let Some(home) = vm.home() else { return };
            if was != ours && vm.u8(home + at) == Some(ours) && vm.put(home + at, &[was]) {
                vm.changed(home + at);
            }
        }
    }

    /// The event the script is about to see; `tiles` are the ids of ours.
    pub fn event(&mut self, vm: &impl Vm, e: &phoneui::Event, tiles: &[u32]) -> Take {
        let home = vm
            .home()
            .filter(|h| vm.u8(h + phoneui::INPUTS) == Some(1))
            .filter(|_| e.hash != phoneui::BACK);
        let Some(home) = home else {
            self.give_back(vm);
            return Take::Pass;
        };
        let to_ours = tiles.contains(&e.hash);
        match e.kind {
            phoneui::FOCUS if to_ours => {
                match &mut self.on {
                    // (From one of ours to the other, or the same event looked at again.)
                    Some((id, _)) => *id = e.hash,
                    None => {
                        let now = SHOWN.map(|(at, _)| vm.u8(home + at));
                        let [Some(a), Some(b)] = now else {
                            return Take::Pass;
                        };
                        self.on = Some((e.hash, [a, b]));
                        self.keep(vm);
                    }
                }
                Take::Eat
            }
            phoneui::FOCUS => {
                self.give_back(vm);
                Take::Pass
            }
            phoneui::FOCUS_LOST if to_ours => {
                // (The next focus may have come before the loss: VISE.)
                if self.ours() == Some(e.hash) {
                    self.give_back(vm);
                }
                Take::Eat
            }
            phoneui::SELECT if e.hash == phoneui::LAUNCH => match self.ours() {
                Some(id) => Take::Open(id),
                None => Take::Pass,
            },
            _ => Take::Pass,
        }
    }
}

// --- The running game ------------------------------------------------------------------------------

/// The script machine of the running game. On a script's thread, with the code it calls looked at
/// before (phonehooks.rs `usable`).
pub struct Script;

/// A write that was refused: where, how many bytes, and what the system says of the page.
type Refused = (usize, usize, Option<viper_rt::sys::Region>);
static REFUSED: crate::Locked<Option<Refused>> = crate::Locked::new(None);

/// The last write that was refused, for the log; told once.
pub fn refused() -> Option<alloc::string::String> {
    REFUSED.with(|r| r.take()).flatten().map(refused_line)
}

fn refused_line((at, len, page): Refused) -> alloc::string::String {
    let why = if phoneui::may_lie(at, len) {
        ""
    } else {
        " (no address for that)"
    };
    match page {
        Some(p) => alloc::format!(
            "{len} bytes at {at:#x}{why}: protection {:#x}, {}, region {:#x} of {:#x} bytes",
            p.protect,
            if p.committed {
                "committed"
            } else {
                "not committed"
            },
            p.base,
            p.size
        ),
        None => alloc::format!("{len} bytes at {at:#x}{why}: the system says nothing of the page"),
    }
}

/// Runs `f` under the lock that the script commands and the interface take (a thread may take it
/// again while it holds it).
fn locked<R>(f: impl FnOnce() -> R) -> R {
    use viper_rt::layout::game as g;
    use viper_rt::link::game_addr;
    let lock = game_addr(g::SCRIPT_LOCK);
    // SAFETY: VIper checked both functions and the lock before it let the mod run.
    unsafe {
        let of = |rva| core::mem::transmute::<usize, extern "C" fn(usize) -> usize>(game_addr(rva));
        of(g::LOCK_ENTER.rva)(lock);
        let r = f();
        of(g::LOCK_LEAVE.rva)(lock);
        r
    }
}

fn game(rva: u32) -> usize {
    viper_rt::hooks::game_base() + rva as usize
}

impl Mem for Script {
    fn copy(&self, addr: usize, out: &mut [u8]) -> bool {
        Live.copy(addr, out)
    }
}

impl Vm for Script {
    fn put(&self, at: usize, bytes: &[u8]) -> bool {
        if !phoneui::may_lie(at, bytes.len()) || !crate::memok::writable(at, bytes.len()) {
            let page = viper_rt::sys::query(at);
            let _ = REFUSED.try_with(viper_rt::sys::thread_id(), |r| {
                *r = Some((at, bytes.len(), page));
            });
            return false;
        }
        // SAFETY: looked at just now, inside an object that reads as one; the script whose object
        // it is runs on this thread, in the command this is called from. (Eight bytes go in one
        // piece: `may_lie` saw that they may.)
        unsafe {
            match <[u8; 8]>::try_from(bytes) {
                Ok(b) => core::ptr::write_volatile(at as *mut u64, u64::from_le_bytes(b)),
                Err(_) => {
                    core::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len())
                }
            }
        };
        true
    }

    fn home(&self) -> Option<usize> {
        locked(|| {
            let table = game(phoneui::NAMES);
            let Named::Yes(handle) =
                phoneui::named(&Live, table, phoneui::HOME_NAME, phoneui::HOME_CLASS)
            else {
                return None;
            };
            // SAFETY: `usable` saw the function; the handle is the table's, under its lock.
            let object = unsafe {
                core::mem::transmute::<usize, extern "C" fn(u32) -> usize>(game(phoneui::RESOLVE))(
                    handle,
                )
            };
            (plausible(object) && phoneui::class_of(&Live, object) == Some(phoneui::HOME_CLASS))
                .then_some(object + FIELDS)
        })
    }

    fn new_object(&self, class: usize) -> Option<usize> {
        let mut out = 0usize;
        // SAFETY: as above; a class read from an object of the same kind, on a script's thread.
        unsafe {
            core::mem::transmute::<usize, extern "C" fn(*mut usize, usize)>(game(
                phoneui::NEW_OBJECT,
            ))(&mut out, class);
        }
        plausible(out).then_some(out)
    }

    fn store(&self, array: usize, index: u32, object: usize) {
        // SAFETY: as above; the index lies within the array's room.
        unsafe {
            core::mem::transmute::<usize, extern "C" fn(usize, u32, usize)>(game(phoneui::STORE))(
                array, index, object,
            );
        }
    }

    fn changed(&self, field: usize) {
        // SAFETY: as above, under the lock it wants.
        locked(|| unsafe {
            core::mem::transmute::<usize, extern "C" fn(usize)>(game(phoneui::CHANGED))(field);
        });
    }

    fn grown(&self, field: usize) {
        // SAFETY: as above. (The watcher may be listening there: it sees our tiles too.)
        locked(|| unsafe {
            core::mem::transmute::<usize, extern "C" fn(usize)>(game(phoneui::APPENDED))(field);
        });
    }

    fn is_new(&self, object: usize) -> bool {
        Live.ptr(game(phoneui::YOUNG)).is_some_and(|from| {
            object
                .checked_sub(from)
                .is_some_and(|d| d < phoneui::YOUNG_SIZE)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phoneui::tests::{Fake, HOME};
    use crate::phoneui::Event;
    use alloc::vec::Vec;
    use core::cell::{Cell, RefCell};
    use viper_rt::hash::joaat;

    /// A made-up script machine.
    struct Game {
        m: Fake,
        home: Cell<Option<usize>>,
        made: Cell<usize>,
        /// How many new objects it gives, and whether they lie among the new ones.
        gives: Cell<usize>,
        new: Cell<bool>,
        /// Done at each new object.
        meanwhile: fn(&Game, usize),
        /// An address that cannot be written.
        shut: Cell<usize>,
        told: RefCell<Vec<(bool, usize)>>,
    }

    impl Mem for Game {
        fn copy(&self, addr: usize, out: &mut [u8]) -> bool {
            self.m.copy(addr, out)
        }
    }

    impl Vm for Game {
        fn put(&self, at: usize, bytes: &[u8]) -> bool {
            // (The running game's own look at the address: run 51.)
            let may = phoneui::may_lie(at, bytes.len()) && at != self.shut.get();
            if may {
                self.m.put(at, bytes);
            }
            may
        }
        fn home(&self) -> Option<usize> {
            self.home.get()
        }
        fn new_object(&self, class: usize) -> Option<usize> {
            let n = self.made.get();
            if n >= self.gives.get() {
                return None;
            }
            self.made.set(n + 1);
            let at = 0x60_0000 + 0x100 * n;
            self.m.put(at, &[0; 0x40]);
            self.m.put64(at, class as u64);
            (self.meanwhile)(self, n);
            Some(at)
        }
        fn store(&self, array: usize, index: u32, object: usize) {
            self.m.put64(
                array + phoneui::ARRAY_FIRST + 8 * index as usize,
                object as u64,
            );
        }
        fn changed(&self, field: usize) {
            self.told.borrow_mut().push((false, field));
        }
        fn grown(&self, field: usize) {
            self.told.borrow_mut().push((true, field));
        }
        fn is_new(&self, _: usize) -> bool {
            self.new.get()
        }
    }

    fn game(room: u32) -> Game {
        let m = Fake::default();
        m.home(&[joaat("camera"), joaat("news"), joaat("settings")], room);
        Game {
            m,
            home: Cell::new(Some(HOME + FIELDS)),
            made: Cell::new(0),
            gives: Cell::new(9),
            new: Cell::new(true),
            meanwhile: |_, _| (),
            shut: Cell::new(0),
            told: RefCell::default(),
        }
    }

    const OURS: Tile = Tile {
        id: joaat("vivr_vr"),
        label: 0x1234_5678,
        icon: 0xFEED_0000_0042,
        dot: false,
        enabled: true,
        pulse: false,
    };
    const OTHER: Tile = Tile {
        id: joaat("vivr_vr_tests"),
        icon: 0xFEED_0000_0043,
        ..OURS
    };
    const IDS: [u32; 2] = [OURS.id, OTHER.id];

    fn list(g: &Game) -> phoneui::Tiles {
        phoneui::tiles(&g.m, g.home.get().unwrap(), AT).unwrap()
    }

    #[test]
    fn the_tile_goes_to_the_end_and_the_others_stay() {
        let g = game(16);
        let before = list(&g);
        assert_eq!(append(&g, &OURS), Ok(4));
        let t = list(&g);
        assert!(t.whole());
        assert_eq!((t.count, t.len, t.changes), (4, 16, before.changes + 1));
        assert_eq!(t.tiles()[..3], before.tiles()[..3]);
        assert_eq!(t.tiles()[3], OURS);
        // The list's growth is told last, after the tile's fields.
        let told = g.told.borrow();
        assert_eq!(told.len(), 5);
        assert_eq!(told[4], (true, HOME + FIELDS + AT));
        assert!(told[..4].iter().all(|t| !t.0));
        drop(told);
        // A second time in the same list: there already.
        assert_eq!(append(&g, &OURS), Ok(4));
        assert_eq!(list(&g).count, 4);
    }

    #[test]
    fn as_many_go_in_as_there_is_room_for() {
        for (room, fit) in [(16, 2), (5, 2), (4, 1), (3, 0)] {
            let g = game(room);
            let (n, no) = append_all(&g, &[OURS, OTHER]);
            assert_eq!(n, fit, "{room}");
            assert_eq!(no.is_some(), fit < 2);
            assert!(!matches!(no, Some(No::Ever(_))));
            let t = list(&g);
            assert!(t.whole());
            assert_eq!(t.tiles()[3..], [OURS, OTHER][..fit]);
        }
    }

    #[test]
    fn an_array_that_is_only_as_long_as_its_list_grows() {
        let g = game(16);
        g.m.put32(0x21_0000 + phoneui::ARRAY_LEN, 3);
        assert_eq!(append(&g, &OURS), Ok(4));
        let t = list(&g);
        assert_eq!((t.count, t.len, t.whole()), (4, 4, true));
    }

    #[test]
    fn two_go_in_as_the_game_has_it_and_a_third_does_not() {
        // Run 46: 14 tiles, and the array 16 long with room for 16.
        let g = game(16);
        let ids: Vec<u32> = (1..=14).collect();
        g.m.home(&ids, 16);
        assert_eq!(append_all(&g, &[OURS, OTHER]), (2, None));
        let t = list(&g);
        assert_eq!((t.count, t.len, t.room, t.whole()), (16, 16, 16, true));
        assert_eq!(t.tiles()[14..], [OURS, OTHER]);
        let third = Tile { id: 99, ..OURS };
        assert!(matches!(append(&g, &third), Err(No::Now(_))));
    }

    #[test]
    fn a_phone_that_goes_away_is_nothing_wrong() {
        // Its list is emptied, and then its home screen has no name any more.
        let g = game(16);
        g.m.home(&[], 16);
        assert!(matches!(append(&g, &OURS), Err(No::Now(_))));
        g.home.set(None);
        assert!(matches!(append(&g, &OURS), Err(No::Now(_))));
        assert!(g.told.borrow().is_empty() && g.made.get() == 0);
    }

    #[test]
    fn a_full_list_stays_as_it_is() {
        let g = game(3);
        let before = list(&g);
        assert!(matches!(append(&g, &OURS), Err(No::Now(_))));
        assert_eq!(list(&g), before);
        assert!(g.told.borrow().is_empty() && g.made.get() == 0);
    }

    #[test]
    fn whatever_goes_wrong_the_count_stays() {
        let gives = |n| {
            let g = game(16);
            g.gives.set(n);
            g
        };
        let old = || {
            let g = game(16);
            g.new.set(false);
            g
        };
        let gone = |f: fn(&Game, usize)| {
            let mut g = game(16);
            g.meanwhile = f;
            g
        };
        let cases = [
            gives(0),
            gives(1),
            old(),
            // The home screen goes while the box or the tile is made.
            gone(|g, n| {
                if n == 0 {
                    g.home.set(None)
                }
            }),
            gone(|g, n| {
                if n == 1 {
                    g.home.set(None)
                }
            }),
            // The box leaves the array.
            gone(|g, n| {
                if n == 1 {
                    g.m.put64(0x21_0000 + phoneui::ARRAY_FIRST + 24, 0)
                }
            }),
        ];
        for g in cases {
            assert!(append(&g, &OURS).is_err());
            g.home.set(Some(HOME + FIELDS));
            let t = list(&g);
            assert_eq!((t.count, t.changes, t.read), (3, 0, 3));
            assert!(g.told.borrow().iter().all(|t| !t.0));
        }
        // Somebody else changes the list meanwhile: theirs stays and ours is not there.
        let g = gone(|g, n| {
            if n == 1 {
                g.m.put32(0x20_0000 + phoneui::LIST_COUNT, 2)
            }
        });
        assert!(append(&g, &OURS).is_err());
        assert_eq!(list(&g).count, 2);
    }

    /// Run 51: the list's second count lies at a multiple of 4, not of 8.
    #[test]
    fn a_number_may_lie_at_a_multiple_of_its_own_size() {
        let list = 0x1F2_3456_7800;
        assert!(phoneui::may_lie(list + phoneui::LIST_CHANGES, 4));
        assert!(!viper_rt::engine::plausible(list + phoneui::LIST_CHANGES));
        assert!(phoneui::may_lie(list + phoneui::LIST_COUNT, 8));
        assert!(!phoneui::may_lie(list + phoneui::LIST_CHANGES, 8));
        assert!(phoneui::may_lie(list + 0x28, TILE_SIZE) && phoneui::may_lie(list + 3, 1));
        for bad in [0, 0x14, 0x7FFF_FFFF_0000, usize::MAX] {
            assert!(!phoneui::may_lie(bad, 1));
        }
    }

    /// Whatever write is refused: the list and its array are as the game made them, and with the next
    /// opening it goes on.
    #[test]
    fn a_refused_write_leaves_nothing_and_is_tried_again() {
        let slot = 0x21_0000 + phoneui::ARRAY_FIRST + 24;
        for shut in [
            0x20_0000 + phoneui::LIST_COUNT,
            0x21_0000 + phoneui::ARRAY_LEN,
            // In the new box and the new tile.
            0x60_0000 + BOX_TILE,
            0x60_0000 + BOX_WORD,
            0x60_0100 + FIELDS,
        ] {
            let g = game(16);
            g.shut.set(shut);
            let before = list(&g);
            assert!(matches!(append(&g, &OURS), Err(No::Now(_))), "{shut:#x}");
            assert_eq!(list(&g), before);
            assert_eq!(g.u64(slot), Some(0), "{shut:#x}");
            g.shut.set(0);
            assert_eq!(append_all(&g, &[OURS, OTHER]), (2, None));
        }
    }

    #[test]
    fn a_place_that_the_script_took_meanwhile_is_left_to_it() {
        let g = game(16);
        append(&g, &OURS).unwrap();
        let slot = 0x21_0000 + phoneui::ARRAY_FIRST + 24;
        let b = g.u64(slot);
        take_out(&g, 3);
        assert_eq!((g.u64(slot), list(&g).whole()), (b, true));
    }

    #[test]
    fn the_log_says_which_write_and_what_page() {
        let page = viper_rt::sys::Region {
            base: 0x1000_0000,
            size: 0x2000,
            committed: true,
            protect: 2,
        };
        assert_eq!(
            refused_line((0x1000_0010, 8, Some(page))),
            "8 bytes at 0x10000010: protection 0x2, committed, region 0x10000000 of 0x2000 bytes"
        );
        assert!(refused_line((0x1000_0014, 8, None)).contains("no address for that"));
    }

    #[test]
    fn a_home_screen_that_moves_is_followed() {
        let mut g = game(16);
        g.meanwhile = |g, _| {
            // The home screen's object is copied elsewhere and the old place is not it any more.
            let (from, to) = (
                g.home.get().unwrap() - FIELDS,
                0x70_0000 + g.made.get() * 0x1000,
            );
            let mut b = [0; 0xB8];
            assert!(g.m.copy(from, &mut b));
            g.m.put(to, &b);
            g.m.put(from, &[0; 0xB8]);
            g.home.set(Some(to + FIELDS));
        };
        assert_eq!(append_all(&g, &[OURS, OTHER]), (2, None));
        assert_eq!(list(&g).tiles()[3..], [OURS, OTHER]);
        assert_eq!(
            g.told.borrow().last(),
            Some(&(true, g.home.get().unwrap() + AT))
        );
    }

    fn event(kind: u32, hash: u32) -> Event {
        Event {
            kind,
            hash,
            ..Event::default()
        }
    }

    fn fields(g: &Game) -> [u8; 2] {
        SHOWN.map(|(at, _)| g.m.u8(g.home.get().unwrap() + at).unwrap())
    }

    /// Buttons are listened to, a name is shown and "Select" is not.
    fn ready() -> Game {
        let g = game(16);
        let home = HOME + FIELDS;
        g.m.put(home + phoneui::INPUTS, &[1]);
        g.m.put(home + phoneui::NAME_SHOWN, &[1]);
        g.m.put(home + phoneui::SELECT_SHOWN, &[0]);
        g
    }

    #[test]
    fn our_tile_selected_is_kept_from_the_script() {
        let (g, mut f) = (ready(), Focus::NONE);
        let mut ev = |k, h| f.event(&g, &event(k, h), &IDS);
        // Another app: the script's.
        assert_eq!(ev(phoneui::FOCUS, joaat("news")), Take::Pass);
        assert_eq!(ev(phoneui::SELECT, phoneui::LAUNCH), Take::Pass);
        assert_eq!(fields(&g), [1, 0]);
        // Ours, seen twice (the script looks at an event more than once).
        assert_eq!(ev(phoneui::FOCUS, OURS.id), Take::Eat);
        assert_eq!(ev(phoneui::FOCUS, OURS.id), Take::Eat);
        assert_eq!(fields(&g), [0, 1]);
        assert_eq!(ev(phoneui::SELECT, phoneui::LAUNCH), Take::Open(OURS.id));
        // To the other one, and only then away from the first.
        assert_eq!(ev(phoneui::FOCUS, OTHER.id), Take::Eat);
        assert_eq!(ev(phoneui::FOCUS_LOST, OURS.id), Take::Eat);
        assert_eq!(fields(&g), [0, 1]);
        assert_eq!(ev(phoneui::SELECT, phoneui::LAUNCH), Take::Open(OTHER.id));
        // On to one of the game's: all as before.
        assert_eq!(ev(phoneui::FOCUS, joaat("news")), Take::Pass);
        assert_eq!(fields(&g), [1, 0]);
        assert_eq!(ev(phoneui::FOCUS_LOST, OTHER.id), Take::Eat);
        assert_eq!(ev(phoneui::SELECT, phoneui::LAUNCH), Take::Pass);
    }

    #[test]
    fn back_goes_to_the_script_and_all_is_as_before() {
        let (g, mut f) = (ready(), Focus::NONE);
        f.event(&g, &event(phoneui::FOCUS, OURS.id), &IDS);
        assert_eq!(f.ours(), Some(OURS.id));
        let back = event(phoneui::SELECT, phoneui::BACK);
        assert_eq!(f.event(&g, &back, &IDS), Take::Pass);
        assert_eq!(f.ours(), None);
        assert_eq!(fields(&g), [1, 0]);
    }

    #[test]
    fn what_the_script_writes_meanwhile_is_what_comes_back() {
        let (g, mut f) = (ready(), Focus::NONE);
        g.m.put(HOME + FIELDS + phoneui::SELECT_SHOWN, &[1]);
        f.event(&g, &event(phoneui::FOCUS, OURS.id), &IDS);
        g.m.put(HOME + FIELDS + phoneui::SELECT_SHOWN, &[0]);
        f.keep(&g);
        assert_eq!(fields(&g), [0, 1]);
        let n = g.told.borrow().len();
        f.keep(&g);
        assert_eq!(g.told.borrow().len(), n);
        f.event(&g, &event(phoneui::FOCUS, joaat("news")), &IDS);
        assert_eq!(fields(&g), [1, 0]);
    }

    #[test]
    fn with_no_home_screen_or_no_buttons_all_is_the_script_s() {
        let (g, mut f) = (ready(), Focus::NONE);
        g.m.put(HOME + FIELDS + phoneui::INPUTS, &[0]);
        let ours = event(phoneui::FOCUS, OURS.id);
        assert_eq!(f.event(&g, &ours, &IDS), Take::Pass);
        g.home.set(None);
        assert_eq!(f.event(&g, &ours, &IDS), Take::Pass);
        f.keep(&g);
        assert_eq!(f.ours(), None);
    }
}
