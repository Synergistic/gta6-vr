//! How the game's phone is built, for build 1.0.2.1: where its code and its objects are, and how
//! they are read. Nothing here writes to the game (phonetile.rs does).
//!
//! The home screen is an object of the game's script machine (`UiHomeScreenApp`): a list of the
//! apps' tiles, which tile is selected, whether buttons are listened to. A script fills it each
//! time the phone opens, the interface draws it, and what the player does there comes back to the
//! script as events in a queue. The script machine moves its objects about (its collector runs
//! every few pictures), so an object is looked up by its name each time and never kept.
//!
//! The addresses, first bytes, layouts and names are from **VISE** by letilav0
//! (https://github.com/letilav0/VISE, `core/src/game_ui.cpp` and
//! `docs/re-deep/phone-3d-apps-1.0.2.1.md`, MIT) and **ViceHook** by Ethan Aldrich
//! (https://github.com/0x000NULL/vicehook, `src/flow.cpp` and `src/patterns.cpp`, MIT); the
//! handset's commands are from **PumpDump** (https://github.com/cursssed/PumpDump, MIT). Written
//! anew in Rust here (01-01-2027): every read is checked and what does not look as it should is
//! "not there". Their notices are in `THIRD_PARTY.md`.

use viper_rt::hash::joaat;

/// Reads the game's memory (a made-up one in the tests).
pub trait Mem {
    /// Copies `out.len()` bytes from `addr`; `false`: they cannot be read.
    fn copy(&self, addr: usize, out: &mut [u8]) -> bool;

    fn u8(&self, addr: usize) -> Option<u8> {
        let mut b = [0; 1];
        self.copy(addr, &mut b).then_some(b[0])
    }
    fn u32(&self, addr: usize) -> Option<u32> {
        let mut b = [0; 4];
        self.copy(addr, &mut b).then(|| u32::from_le_bytes(b))
    }
    fn u64(&self, addr: usize) -> Option<u64> {
        let mut b = [0; 8];
        self.copy(addr, &mut b).then(|| u64::from_le_bytes(b))
    }
    /// A pointer to one of the game's objects.
    fn ptr(&self, addr: usize) -> Option<usize> {
        let p = self.u64(addr)? as usize;
        viper_rt::engine::plausible(p).then_some(p)
    }
}

/// The running game: copied by the system, so that a bad address is an answer and no crash.
pub struct Live;

impl Mem for Live {
    fn copy(&self, addr: usize, out: &mut [u8]) -> bool {
        addr >= 0x1_0000 && crate::memok::copy(addr, out)
    }
}

// --- Code ------------------------------------------------------------------------------------------

/// `void(u64 address of a list's field)`: tells the interface that the list was emptied.
pub const CLEARED: u32 = 0x05A7_4BB0;
/// Its first instructions: push rsi; sub rsp, 0x30; lea rdx, [rsp+0x20]; mov qword [rdx], 0.
pub const CLEARED_CODE: [u8; 17] = [
    0x56, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8D, 0x54, 0x24, 0x20, 0x48, 0xC7, 0x02, 0, 0, 0, 0,
];
/// `void(u64 address of a list's field)`: tells it that something was put at the list's end.
pub const APPENDED: u32 = 0x044D_1310;
/// push rsi; push rdi; push rbx; sub rsp, 0x60; lea rdx, [rsp+0x20]; mov qword [rdx], 0.
pub const APPENDED_CODE: [u8; 19] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x60, 0x48, 0x8D, 0x54, 0x24, 0x20, 0x48, 0xC7, 0x02, 0, 0,
    0, 0,
];
/// The script command that makes a text with numbers in it, `void(Ctx*)`. The home screen's
/// script calls it for the card under the tiles, right after the last tile.
pub const CREATE_TEXT: u32 = 0x0375_89B0;
/// push rsi; push rdi; push rbx; sub rsp, 0x30; cmp dword [rcx+0x10], 0; mov rsi, rcx (the jump
/// after them reads the flags, which the way back leaves alone).
pub const CREATE_TEXT_CODE: [u8; 14] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE,
];
/// `bool(queue*, u32 channel, const Event*)`: puts an event of the interface in the queue that
/// the scripts read.
pub const ENQUEUE: u32 = 0x01B9_6760;
/// Eight pushes; sub rsp, 0x178.
pub const ENQUEUE_CODE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x78,
    0x01, 0, 0,
];
/// The script command that looks at the next event of a channel without taking it, `void(Ctx*)`:
/// (u32 channel, record*) -> bool.
pub const PEEK: u32 = 0x044C_CBA0;
/// push rsi; push rdi; sub rsp, 0x28; cmp dword [rcx+0x10], 0; mov rsi, rcx; js +0x35.
pub const PEEK_CODE: [u8; 15] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x35,
];
/// `image*(context*, data*, u64 key, float4* rectangle)`: the picture the interface draws for a
/// key. Context: the renderer at +0x18; data: flags (u32) at +0x10.
pub const PICTURE: u32 = 0x0403_7A10;
/// push r14; push rsi; push rdi; push rbx; sub rsp, 0x58; mov rdi, rcx; mov rcx, r8.
pub const PICTURE_CODE: [u8; 15] = [
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x58, 0x48, 0x89, 0xCF, 0x4C, 0x89, 0xC1,
];
/// `bool(reference*)`: whether the picture is there (its key is at +8).
pub const PICTURE_READY: u32 = 0x013B_8A20;
/// Seven pushes; sub rsp, 0x30.
pub const PICTURE_READY_CODE: [u8; 15] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30,
];
/// `void(float2* out, u64 key)`: how large the picture is.
pub const PICTURE_SIZE: u32 = 0x015B_E960;
/// push rsi; sub rsp, 0x20; mov qword [rcx], 0; test rdx, rdx (the jump after them reads the
/// flags, which the way back leaves alone).
pub const PICTURE_SIZE_CODE: [u8; 15] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0xC7, 0x01, 0, 0, 0, 0, 0x48, 0x85, 0xD2,
];
/// `image*(renderer*, u32 flags, u64 dictionary, u32 texture, float4* rectangle)`: a texture of a
/// dictionary as a picture of the interface. The rectangle lies at a multiple of 16.
pub const DICT_PICTURE: u32 = 0x01A2_FED0;
/// `void(field*)`: tells the interface that a field has changed. Under the commands' lock.
pub const CHANGED: u32 = 0x0151_7F10;
/// `void(void** out, class*)`: a new object of the script machine, all zero. On a script's thread.
pub const NEW_OBJECT: u32 = 0x007C_D470;
/// `void(array*, u32 index, object*)`: puts an object in an array and tells the collector.
pub const STORE: u32 = 0x03DF_DBB0;
/// Where the collector's space for new objects begins (a pointer), and how large it is (ViceHook).
pub const YOUNG: u32 = 0x0ABC_E178;
pub const YOUNG_SIZE: usize = 0x20_0000;
/// `void* (u32 handle)`: the object a handle of the interface stands for, where it is now.
pub const RESOLVE: u32 = 0x0154_0FD0;
/// The objects that scripts have given the interface, by name: how many groups (u32, a power of
/// two), and at +8 where they are. Read by the code at game+0x1A1B1D8 (checked below).
pub const NAMES: u32 = 0x09E2_4948;

/// Code the watcher or the VR app relies on: a name, where it is and its first bytes.
pub const CODE: &[(&str, u32, &str)] = &[
    (
        "list emptied",
        CLEARED,
        "56 48 83 EC 30 48 8D 54 24 20 48 C7 02 00 00 00 00 E8",
    ),
    (
        "list grown",
        APPENDED,
        "56 57 53 48 83 EC 60 48 8D 54 24 20 48 C7 02 00 00 00 00 E8",
    ),
    (
        "text made",
        CREATE_TEXT,
        "56 57 53 48 83 EC 30 83 79 10 00 48 89 CE 78 44",
    ),
    (
        "event queued",
        ENQUEUE,
        "41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC 78 01 00 00",
    ),
    (
        "object of a handle",
        RESOLVE,
        "56 48 83 EC 30 85 C9 0F 84 8D 00 00 00 89 CE",
    ),
    (
        "table of names",
        0x01A1_B1D8,
        "8B 05 6A 97 40 08 4C 8B 35 6B 97 40 08",
    ),
    ("field changed", CHANGED, "56 57 53 48 83 EC 30 48 89 CE E8"),
    (
        "new object",
        NEW_OBJECT,
        "56 57 53 48 83 EC 30 48 8D 5C 24 28 48 89 CE 48 89 D7",
    ),
    (
        "store in an array",
        STORE,
        "4C 8B 49 20 48 89 C8 45 8B 51 6C 41 F6 C2 1C 74 50",
    ),
    (
        "picture of a key",
        PICTURE,
        "41 56 56 57 53 48 83 EC 58 48 89 CF 4C 89 C1 4D 89 CE 4C 89 C6 48 89 D3 E8",
    ),
    (
        "picture ready",
        PICTURE_READY,
        "41 57 41 56 41 55 41 54 56 57 53 48 83 EC 30",
    ),
    (
        "picture's size",
        PICTURE_SIZE,
        "56 48 83 EC 20 48 C7 01 00 00 00 00 48 85 D2",
    ),
    (
        "picture of a dictionary",
        DICT_PICTURE,
        "41 56 56 57 55 53 48 83 EC 60",
    ),
    (
        "next event",
        PEEK,
        "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 35",
    ),
];

/// Whether the bytes at `at` are those of `hex`. `None`: a jump is there (this mod's own from
/// before, or another mod's).
pub fn code_is(m: &impl Mem, at: usize, hex: &str) -> Option<bool> {
    let mut first = [0; 6];
    if m.copy(at, &mut first) && (first[0] == 0xE9 || first == [0xFF, 0x25, 0, 0, 0, 0]) {
        return None;
    }
    Some(
        hex.split_ascii_whitespace()
            .enumerate()
            .all(|(i, b)| u8::from_str_radix(b, 16).ok() == m.u8(at + i)),
    )
}

// --- Objects ---------------------------------------------------------------------------------------

/// The home screen's name and its class.
pub const HOME_NAME: u32 = 0x5AF9_E133;
pub const HOME_CLASS: u32 = 0x910D_6A0F;
/// The class of a list's elements and of a tile.
pub const BOX_CLASS: u32 = 0x3300_F2B0;
pub const TILE_CLASS: u32 = 0x5E56_4F80;

/// An object begins with its class (the top byte is the collector's) and its fields follow.
const CLASS_MASK: u64 = 0x00FF_FFFF_FFFF_FFFF;
pub const FIELDS: usize = 8;
/// In a class: its kind's hash, and flags that an object of fields has clear.
const CLASS_KIND: usize = 0x18;
const CLASS_FLAGS: usize = 0x6C;
const NOT_FIELDS: u32 = 0x405C;

/// In the home screen's fields: the list of tiles, where VISE and ViceHook saw it on this build
/// and where VISE saw it on another.
pub const TILES_AT: [usize; 2] = [0x28, 0x30];
/// Buttons are listened to (u8).
pub const INPUTS: usize = 0x40;
/// The label shown under the tiles (u32).
pub const NAME_LABEL: usize = 0x44;
/// The label is shown (u8), and "Select" is offered (u8): 0 for an app that cannot be opened now,
/// as the camera in a vehicle.
pub const NAME_SHOWN: usize = 0x90;
pub const SELECT_SHOWN: usize = 0x98;
// (+0x9C, `_focusedIndex` for VISE, does not say which tile is selected: it was 4 all through run
// 46, wherever the focus was. The events say it.)

/// In a list: its array, how many are in it, how often it was changed.
pub const LIST_ARRAY: usize = 8;
pub const LIST_COUNT: usize = 0x10;
pub const LIST_CHANGES: usize = 0x14;
/// (Side by side: both are written at once.)
const _: () = assert!(LIST_CHANGES == LIST_COUNT + 4 && LIST_COUNT % 8 == 0);
/// In an array: its length (as long as its room from the start, whatever the list's count is: run
/// 46), its room, its elements.
pub const ARRAY_LEN: usize = 8;
pub const ARRAY_ROOM: usize = 0xC;
pub const ARRAY_FIRST: usize = 0x28;

/// Tiles that are looked at: what the home screen shows (six rows of four, ViceHook).
pub const MOST_TILES: usize = 24;

/// Whether `len` bytes of one kind could lie at `addr`: among a program's addresses, and at a multiple
/// of their size. (VIper's `plausible` is for objects: it wants a multiple of 8, and the list's second
/// count and a rectangle's numbers need not lie at one. Run 51: no tile came for that.)
pub fn may_lie(addr: usize, len: usize) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&addr) && addr.is_multiple_of(len.clamp(1, 8))
}

/// Where the class of the object at `object` is, if it is one of fields.
pub fn class_at(m: &impl Mem, object: usize) -> Option<usize> {
    let class = (m.u64(object)? & CLASS_MASK) as usize;
    (viper_rt::engine::plausible(class) && m.u32(class + CLASS_FLAGS)? & NOT_FIELDS == 0)
        .then_some(class)
}

/// The class of the object at `object`.
pub fn class_of(m: &impl Mem, object: usize) -> Option<u32> {
    m.u32(class_at(m, object)? + CLASS_KIND)
}

/// One app on the home screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tile {
    /// joaat of the app's name.
    pub id: u32,
    /// The label of the name under the tiles.
    pub label: u32,
    /// The icon's key.
    pub icon: u64,
    pub dot: bool,
    pub enabled: bool,
    pub pulse: bool,
}

/// The home screen's list of tiles, read at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiles {
    /// Where in the home screen's fields it is.
    pub at: usize,
    pub count: u32,
    pub changes: u32,
    pub len: u32,
    pub room: u32,
    /// How many of them read as tiles, from the first.
    pub read: usize,
    pub tile: [Tile; MOST_TILES],
}

impl Tiles {
    pub fn tiles(&self) -> &[Tile] {
        &self.tile[..self.read.min(MOST_TILES)]
    }
    /// All that are in the list were read.
    pub fn whole(&self) -> bool {
        self.count as usize == self.read
    }
}

/// The home screen that has a list at `field`, if one does: its fields, and where the list is.
pub fn home_of_field(m: &impl Mem, field: usize) -> Option<(usize, usize)> {
    TILES_AT.into_iter().find_map(|at| {
        let fields = field.checked_sub(at)?;
        let object = fields.checked_sub(FIELDS)?;
        (viper_rt::engine::plausible(object) && class_of(m, object)? == HOME_CLASS)
            .then_some((fields, at))
    })
}

/// The list at `at` of the home screen whose fields are at `home`.
pub fn tiles(m: &impl Mem, home: usize, at: usize) -> Option<Tiles> {
    let list = m.ptr(home + at)?;
    let array = m.ptr(list + LIST_ARRAY)?;
    let mut t = Tiles {
        at,
        count: m.u32(list + LIST_COUNT)?,
        changes: m.u32(list + LIST_CHANGES)?,
        len: m.u32(array + ARRAY_LEN)?,
        room: m.u32(array + ARRAY_ROOM)?,
        read: 0,
        tile: [Tile::default(); MOST_TILES],
    };
    if t.len > t.room || t.room > 64 || t.count > t.room {
        return None;
    }
    for i in 0..(t.count as usize).min(MOST_TILES) {
        let Some(tile) = tile(m, array, i) else { break };
        t.tile[i] = tile;
        t.read = i + 1;
    }
    Some(t)
}

fn tile(m: &impl Mem, array: usize, i: usize) -> Option<Tile> {
    let b = m.ptr(array + ARRAY_FIRST + 8 * i)?;
    let t = m.ptr(b + FIELDS)?;
    if class_of(m, b)? != BOX_CLASS || class_of(m, t)? != TILE_CLASS {
        return None;
    }
    let mut f = [0u8; 0x18];
    if !m.copy(t + FIELDS, &mut f) {
        return None;
    }
    let word = |a: usize| u32::from_le_bytes([f[a], f[a + 1], f[a + 2], f[a + 3]]);
    Some(Tile {
        id: word(0),
        label: word(4),
        icon: u64::from(word(8)) | u64::from(word(12)) << 32,
        dot: f[0x10] != 0,
        enabled: f[0x11] != 0,
        pulse: f[0x12] != 0,
    })
}

/// What the table of names says of a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// The table does not read as one.
    NoTable,
    /// No object has that name now.
    No,
    /// One has, but it is not of the class expected (its class).
    Other(u32),
    /// The handle of the object.
    Yes(u32),
}

/// In a named object's entry: its handle and its class.
const NAMED_HANDLE: usize = 0x4C0;
const NAMED_CLASS: usize = 0x4C8;

/// Looks `name` up in the table of names at `table`. To be done under the lock of the script
/// commands, as the game does.
pub fn named(m: &impl Mem, table: usize, name: u32, class: u32) -> Named {
    let (Some(groups), Some(at)) = (m.u32(table), m.ptr(table + 8)) else {
        return Named::NoTable;
    };
    if groups == 0 || groups > 4096 || !groups.is_power_of_two() {
        return Named::NoTable;
    }
    let mut h = name;
    h = (h ^ h >> 16).wrapping_mul(0x85EB_CA6B);
    h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    for probe in 0..groups {
        let group = at + 0x190 * ((h >> 7).wrapping_add(probe) & (groups - 1)) as usize;
        let mut control = [0u8; 16];
        if !m.copy(group, &mut control) {
            return Named::NoTable;
        }
        for (slot, c) in control.iter().enumerate() {
            let entry = group + 0x10 + 0x18 * slot;
            if u32::from(*c) != h & 0x7F || m.u32(entry) != Some(name) {
                continue;
            }
            let Some(o) = m.ptr(entry + 8) else {
                return Named::No;
            };
            return match (m.u32(o + NAMED_HANDLE), m.u32(o + NAMED_CLASS)) {
                (_, Some(c)) if c != class => Named::Other(c),
                (Some(h), Some(_)) if h & 0x8000_000F == 0x8000_0002 => Named::Yes(h),
                _ => Named::No,
            };
        }
        if control.contains(&0x80) {
            break;
        }
    }
    Named::No
}

// --- Events ----------------------------------------------------------------------------------------

/// The phone's channel: joaat("cellphone").
pub const CHANNEL: u32 = joaat("cellphone");
/// What an event is: an item has the focus (its id in `hash`, its place in `index`), lost it, or
/// a button did something (`hash` says what).
pub const FOCUS: u32 = 0x9847_50E7;
pub const FOCUS_LOST: u32 = 0xDA4D_50F6;
pub const SELECT: u32 = 0xB841_988C;
/// What a button did.
pub const LAUNCH: u32 = joaat("LaunchFocusedApp");
pub const BACK: u32 = joaat("TEMP_EXIT_SCREEN");
pub const ACCEPT: u32 = joaat("accept");
pub const EXIT: u32 = joaat("exit");

/// One event of the interface, as it lies in the queue (24 bytes: four u32, then a u64).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub kind: u32,
    pub index: u32,
    pub hash: u32,
    pub pad: u32,
    pub value: u64,
}

/// The texts that the home screen's script makes for the card under the tiles (how many
/// reminders): one of them comes right after the last tile.
pub const CARD_TEXTS: [u32; 3] = [0xCC80_8DDD, 0xB779_D600, 0xA785_3678];

/// The names of the home screen's apps (the game's own words for them).
const APPS: [&str; 9] = [
    "camera",
    "contacts",
    "gallery",
    "news",
    "weather",
    "settings",
    "textmessenger",
    "socialmedia",
    "fitness",
];

/// The name of the app with this id.
pub fn app_name(id: u32) -> Option<&'static str> {
    APPS.into_iter().find(|n| joaat(n) == id)
}

// --- The handset -----------------------------------------------------------------------------------

/// The script commands about the handset, by their 64-bit ids. An entity is a handle of two slots.
pub mod native {
    /// `() -> entity`: the player.
    pub const PLAYER_PED: u64 = 0x6471_F11F_F69D_8A77;
    /// `(ped) -> u32`: the model of the phone that the ped uses (0: none).
    pub const PHONE_MODEL: u64 = 0xC9C4_698B_3094_82AE;
    /// `(ped) -> entity`: what is in the right and in the left hand.
    pub const IN_HAND: [u64; 2] = [0x562E_4C2A_72A2_0A2F, 0xECDA_45FE_2912_BC38];
    /// `(entity) -> u32` and `(entity) -> bool`.
    pub const ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
    pub const ENTITY_EXISTS: u64 = 0xD1F0_E988_2BD4_2914;
    /// `(entity, i32 0) -> i32`: the render target that is on the entity's screen.
    pub const GET_TARGET: u64 = 0x05DB_53CE_80F9_4EE6;
    /// `() -> i32`: the render target that sprites go to when nothing else is said.
    pub const DEFAULT_TARGET: u64 = 0x92C9_3F43_E72C_A7D7;
    /// `(entity, i32 0, i32 target)`: puts a render target on the entity's screen.
    pub const SET_TARGET: u64 = 0x8322_B519_6D98_C143;
    /// `(i32 width, i32 height, i32 format, i32 0) -> i32`: a new render target (format 28:
    /// R8G8B8A8_UNORM), and `(i32 target)`: gives it back.
    pub const ALLOCATE: u64 = 0x1C97_BB4B_5767_1734;
    pub const DEALLOCATE: u64 = 0xB349_B422_3936_5CDF;
    /// `(i32 target)`: where sprites go from now on.
    pub const DRAW_TARGET: u64 = 0xD72A_98A8_1AAF_321E;
    /// `(u64 dictionary, u32 texture, f32 x, y, width, height, turn, i32 r, g, b, a,
    /// f32 u1, v1, u2, v2)`: a sprite, its middle at x, y, all in parts of the target.
    pub const SPRITE: u64 = 0x9F47_B86C_D5A2_8148;
    /// `() -> i32`: the number of the picture the game works on.
    pub const FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use alloc::collections::BTreeMap;
    use core::cell::RefCell;

    /// A made-up game: bytes at addresses.
    #[derive(Default)]
    pub struct Fake(pub RefCell<BTreeMap<usize, u8>>);

    impl Mem for Fake {
        fn copy(&self, addr: usize, out: &mut [u8]) -> bool {
            let m = self.0.borrow();
            out.iter_mut()
                .enumerate()
                .all(|(i, o)| match m.get(&(addr + i)) {
                    Some(b) => {
                        *o = *b;
                        true
                    }
                    None => false,
                })
        }
    }

    impl Fake {
        pub fn put(&self, addr: usize, bytes: &[u8]) {
            let mut m = self.0.borrow_mut();
            for (i, b) in bytes.iter().enumerate() {
                m.insert(addr + i, *b);
            }
        }
        pub fn put32(&self, addr: usize, v: u32) {
            self.put(addr, &v.to_le_bytes());
        }
        pub fn put64(&self, addr: usize, v: u64) {
            self.put(addr, &v.to_le_bytes());
        }
        /// An object of a class; `mark` is the collector's top byte.
        pub fn object(&self, at: usize, class: usize, kind: u32, size: usize) {
            self.put(at, &alloc::vec![0; FIELDS + size]);
            self.put64(at, class as u64 | 0x01 << 56);
            self.put(class, &[0; 0x80]);
            self.put32(class + CLASS_KIND, kind);
        }
        /// A home screen at [`HOME`] with the game's tiles in a list with room for `room`.
        pub fn home(&self, ids: &[u32], room: u32) {
            self.object(HOME, 0x50_0000, HOME_CLASS, 0xB0);
            let (list, array) = (0x20_0000usize, 0x21_0000usize);
            self.put64(HOME + FIELDS + TILES_AT[0], list as u64);
            self.put(list, &[0; 0x18]);
            self.put64(list + LIST_ARRAY, array as u64);
            self.put32(list + LIST_COUNT, ids.len() as u32);
            self.put(array, &alloc::vec![0; ARRAY_FIRST + 8 * room as usize]);
            self.put32(array + ARRAY_LEN, room);
            self.put32(array + ARRAY_ROOM, room);
            for (i, id) in ids.iter().enumerate() {
                let (b, t) = (0x22_0000 + 0x40 * i, 0x23_0000 + 0x40 * i);
                self.object(b, 0x51_0000, BOX_CLASS, 0x10);
                self.object(t, 0x52_0000, TILE_CLASS, 0x20);
                self.put64(array + ARRAY_FIRST + 8 * i, b as u64);
                self.put64(b + FIELDS, t as u64);
                self.put32(t + FIELDS, *id);
                self.put32(t + FIELDS + 4, 0x1000 + i as u32);
                self.put64(t + FIELDS + 8, 0xABCD_0000_0000 + i as u64);
                self.put(t + FIELDS + 0x11, &[1]);
            }
        }
    }

    pub const HOME: usize = 0x10_0000;

    #[test]
    fn the_names_are_what_their_hashes_say() {
        assert_eq!(CHANNEL, 0xC44A_10D7);
        assert_eq!(LAUNCH, 0xE15D_E0A1);
        assert_eq!(BACK, 0xDE4D_21CB);
        assert_eq!(app_name(0xA4FE_B6F7), Some("settings"));
        assert_eq!(app_name(0xC55F_9698), None);
        assert_eq!(core::mem::size_of::<Event>(), 24);
    }

    #[test]
    fn the_code_that_is_moved_is_the_code_that_is_checked() {
        for (rva, code) in [
            (CLEARED, &CLEARED_CODE[..]),
            (APPENDED, &APPENDED_CODE[..]),
            (CREATE_TEXT, &CREATE_TEXT_CODE[..]),
            (ENQUEUE, &ENQUEUE_CODE[..]),
            (PEEK, &PEEK_CODE[..]),
            (PICTURE, &PICTURE_CODE[..]),
            (PICTURE_READY, &PICTURE_READY_CODE[..]),
            (PICTURE_SIZE, &PICTURE_SIZE_CODE[..]),
        ] {
            // The detour's jump takes 14 bytes.
            assert!(code.len() >= 14);
            let (_, _, hex) = CODE.iter().find(|c| c.1 == rva).unwrap();
            let m = Fake::default();
            m.put(0x1_0000, code);
            m.put(0x1_0000 + code.len(), &[0xE8, 0x44]);
            let n = hex.split_ascii_whitespace().count().min(code.len());
            assert_eq!(code_is(&m, 0x1_0000, &hex[..3 * n - 1]), Some(true));
        }
        for (_, _, hex) in CODE {
            assert!(hex
                .split_ascii_whitespace()
                .all(|b| u8::from_str_radix(b, 16).is_ok()));
        }
    }

    #[test]
    fn code_that_is_not_there_or_has_a_jump_is_told() {
        let m = Fake::default();
        m.put(0x1_0000, &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x90]);
        assert_eq!(code_is(&m, 0x1_0000, "56 48 83"), Some(true));
        assert_eq!(code_is(&m, 0x1_0000, "56 49 83"), Some(false));
        assert_eq!(code_is(&m, 0x9_0000, "56"), Some(false));
        m.put(0x1_0000, &[0xFF, 0x25, 0, 0, 0, 0]);
        assert_eq!(code_is(&m, 0x1_0000, "56 48 83"), None);
    }

    #[test]
    fn the_home_screen_is_known_by_its_class() {
        let m = Fake::default();
        m.home(&[joaat("camera"), joaat("settings")], 16);
        let fields = HOME + FIELDS;
        assert_eq!(home_of_field(&m, fields + 0x28), Some((fields, 0x28)));
        // Another list's field, a field of something else, and nonsense.
        assert_eq!(home_of_field(&m, fields + 0x38), None);
        assert_eq!(home_of_field(&m, 0x23_0008 + 0x28), None);
        assert_eq!(home_of_field(&m, 0), None);
        assert_eq!(home_of_field(&m, usize::MAX), None);
    }

    #[test]
    fn the_tiles_are_read_in_order() {
        let m = Fake::default();
        m.home(&[joaat("camera"), joaat("news"), joaat("settings")], 16);
        let t = tiles(&m, HOME + FIELDS, 0x28).unwrap();
        assert!(t.whole());
        assert_eq!((t.count, t.len, t.room), (3, 16, 16));
        assert_eq!(t.tiles()[2].id, joaat("settings"));
        assert_eq!(t.tiles()[1].label, 0x1001);
        assert_eq!(t.tiles()[1].icon, 0xABCD_0000_0001);
        assert!(t.tiles()[0].enabled && !t.tiles()[0].dot);
    }

    #[test]
    fn a_list_that_is_not_as_expected_is_no_list() {
        let m = Fake::default();
        m.home(&[joaat("camera"), joaat("news")], 16);
        // More in it than there is room for.
        m.put32(0x21_0000 + ARRAY_ROOM, 1);
        assert_eq!(tiles(&m, HOME + FIELDS, 0x28), None);
        m.put32(0x21_0000 + ARRAY_ROOM, 16);
        // The second element is something else: the first is all that was read.
        m.put32(0x23_0040 + FIELDS - 8, 0x30_0000);
        let t = tiles(&m, HOME + FIELDS, 0x28).unwrap();
        assert!(!t.whole() && t.read == 1);
        // No list.
        m.put64(HOME + FIELDS + 0x28, 0);
        assert_eq!(tiles(&m, HOME + FIELDS, 0x28), None);
    }

    #[test]
    fn a_name_is_found_in_the_table() {
        let m = Fake::default();
        let (table, at) = (0x40_0000usize, 0x41_0000usize);
        assert_eq!(named(&m, table, HOME_NAME, HOME_CLASS), Named::NoTable);
        m.put32(table, 2);
        m.put64(table + 8, at as u64);
        m.put(at, &[0x80; 0x320]);
        assert_eq!(named(&m, table, HOME_NAME, HOME_CLASS), Named::No);
        // In every group's fourth slot, so wherever the name's hash begins it is there.
        let mut h = HOME_NAME;
        h = (h ^ h >> 16).wrapping_mul(0x85EB_CA6B);
        h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
        let o = 0x42_0000;
        m.put(o, &[0; 0x4D0]);
        m.put32(o + NAMED_HANDLE, 0x8000_0012);
        m.put32(o + NAMED_CLASS, HOME_CLASS);
        for g in 0..2 {
            let group = at + 0x190 * g;
            m.put(group + 3, &[(h & 0x7F) as u8]);
            m.put32(group + 0x10 + 0x18 * 3, HOME_NAME);
            m.put64(group + 0x10 + 0x18 * 3 + 8, o as u64);
        }
        assert_eq!(
            named(&m, table, HOME_NAME, HOME_CLASS),
            Named::Yes(0x8000_0012)
        );
        m.put32(o + NAMED_CLASS, 5);
        assert_eq!(named(&m, table, HOME_NAME, HOME_CLASS), Named::Other(5));
        m.put32(table, 3);
        assert_eq!(named(&m, table, HOME_NAME, HOME_CLASS), Named::NoTable);
    }
}
