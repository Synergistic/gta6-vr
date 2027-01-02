//! (`body_shown` = "hands", "forearms", "arms" or "torso") Only that part of the player is drawn,
//! dressed as it is.
//!
//! The game draws a person part by part: the skin, each garment and each thing worn is a component
//! with its own place in the list and its own bones; the matrices are one for each bone, for all the
//! parts that have it. Here the parts that are not
//! wanted are left out of the player's own drawing, and only in the passes of the main picture, told
//! by their kind ([`MAIN_LISTS`]): shadows, mirrors and every other camera go on drawing the whole
//! dressed character, and so does the ray tracing, which takes its shapes elsewhere. Nothing that
//! stays is written: not what is worn, not the bones, not the lists of what is hidden, so there is
//! nothing to put back.
//!
//! Three places, all found by reading the code of build 1.0.2.1:
//! - [`PART_RVA`] draws one component for one pass. A part that is not wanted is not passed on; one
//!   that is wanted in part is, with other matrices.
//! - [`CLOTH_RVA`] draws after them what has shapes of its own (simulated cloth, hair strands):
//!   left out, unless the body is shown to the waist and none of it is of the legs' clothes.
//! - The function that fills a person's matrices (magazine.rs has its detour): asked a second time
//!   for the parts to cut, into matrices of our own, where every bone that is not wanted is then
//!   drawn together at the joint: the wrists, the elbows, the shoulders or the hips.
//!
//! The game has most people's skinned vertices worked out on the card before anything is drawn, from
//! its own matrices ([`READY`]), and draws them as they then are: what the matrices given to the
//! drawing say is not looked at. So a part to cut is drawn the other way the game has, by its
//! matrices, the one it uses itself for whoever has no such vertices.
//!
//! An arm is drawn by itself: a part with both is drawn twice, once for each, with all the rest of
//! it together at that arm's joint. Drawn once, the skin and the sleeve near one shoulder that
//! turn with the chest too would be drawn out to wherever the chest's bones went.
//!
//! Another way, for when the parts are not seen to be drawn there ([`WAY_MATRICES`]): they are left
//! out in every pass, and for what draws the player in yet another way the same bones are drawn
//! together in the frame's own matrices, just after the game has made them. Its price: the shadow,
//! the mirrors and the ray tracing lose the parts too. (Seen in a headset with the matrices alone:
//! simulated sleeves, which are not drawn by them, hung from the wrists.)
//!
//! The head (`head_hide`) goes the same way, with every one of those and with the whole body too
//! ([`Mode::Full`]): what has only bones of the head is left out of the main picture, what has others
//! as well is cut, drawn together where the head was put when its bone was shrunk (lead.rs). That is
//! for the other views to have a head; in the player's own there must be none, whatever happens (run
//! 54: in a car the face and the hair were seen, though no part of the head was drawn in the main
//! picture here: so by something else). So in a vehicle the bone is always shrunk as well, and
//! elsewhere it is whole only while everything is seen to be right, each time anew ([`head_state`]).
//!
//! Nor is it whole while glasses, a mask or a hat are worn ([`on_the_head`]; run 66: they are put on and taken
//! off by the weapon wheel all the time). Each is one more component at the end of the list, and is left out
//! with the head's, but the dark lenses of sunglasses stayed before the eyes: what draws those is not known,
//! only that it is not the drawing of the parts for the main picture. In the twelve recorded pictures looked at
//! with the head's bone shrunk they were gone. So what is worn there is shrunk in the skeleton too: its own bones
//! alone where no other component has them ([`of_its_own`]; both things of run 66 were so in a practice run), and
//! the shadows and the mirrors keep the head, without what is worn on it; else the head's bone. The game's matrices
//! are looked at ([`worn_is_gone`]): if the bones are not shrunk in them, the head's bone is for that dressing. The
//! log tells what it is, which of the two is done, and in which passes the game asks for it ([`gear_line`]).
//!
//! With the hands alone no garment that only ends on a hand is drawn ([`sleeves`]): cut at the wrist, a long
//! sleeve was a strip of cloth hanging from it (run 65, an outfit put on during the run). Our matrices drew
//! what they move together at the wrist; the rest of that sleeve stayed out where the arm is, so something
//! else places it, most likely [`FOLLOWS`].
//!
//! With the forearms and with the arms a garment of the trunk with sleeves past the elbow is left out whole as
//! well ([`trunk_sleeves`]; run 71, a sweater with a hood): its sleeves were right, but from each elbow a cone of its
//! chest was drawn out to its hem and to the ends of its hood's cord. Those were at their own place in the drawing
//! of either arm, where by our matrices everything but that forearm is at its elbow: so what places them is not the
//! matrices, and nothing known here tells such a garment from another. ([`FOLLOWS`] did not name it.) A short
//! sleeve was good on the arms in runs 49 to 64, and stays.
//!
//! The strands of hair are drawn past all of this, and are left out in a place of their own
//! (strands.rs).
//!
//! Which part is which is told by the bones each is made with ([`Mode::shows`]), never by its name or
//! its place. A frame whose matrices were not made is drawn whole, as if this were off. One whose
//! matrices were made is drawn by the plan they were made by, every part of it: what cannot surely be
//! cut is left out, never drawn whole without its clothes ([`Part`]).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use viper_rt::engine::{plausible, rd};

use crate::memok::readable;
use crate::pose::Seq;
use crate::relay::{Moved, Relay};

/// The function that draws one component of a person for one pass (image RVA). Found from the
/// reads of the hidden-parts mask (render data +0x38C); only the loop over the components at
/// image +0x27A6860 calls it. Fifteen arguments, the last eleven on the stack: the component's
/// number, the draw handler, the pass, a place, ..., the matrices ([`SETS`]; the seventh), the render
/// data (the eighth), ... (Both calls, image +0x27A6ADD and +0x27A6C1A, give the handler in rdx and
/// the pass in r8; [`CLOTH_RVA`] takes them the other way round.)
const PART_RVA: u32 = 0x027A_5B30;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx; sub rsp, 0x108
const PART_CODE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x08,
    0x01, 0x00, 0x00,
];
/// The function called after that loop (and once elsewhere): for the components in the mask at
/// render data +0x384 it draws the objects listed for each at +0xE0, in the world's axes, so not
/// with the person's bones. Seven arguments: a flag, the pass, the draw handler, two places, two
/// flags.
const CLOTH_RVA: u32 = 0x027A_5830;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx; sub rsp, 0x78
const CLOTH_CODE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x78,
];
static PART: Relay = Relay::new(
    PART_RVA,
    &PART_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRPART1\0"),
);
static CLOTH: Relay = Relay::new(
    CLOTH_RVA,
    &CLOTH_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRCLOTH\0"),
);

/// What that function calls for one component after the other, each called there alone: the first (image
/// +0x27A5AA7) puts a component's objects into the list it draws at its end, the second
/// (+0x27A5B0D) draws those of the components in another mask ([`STRANDS_OF`]), by what is done there
/// most likely strands of hair. The component is the second argument of the one and the first of the
/// other. Neither gives anything back.
const LOOSE_RVA: u32 = 0x051A_5810;
/// mov eax, edx; shl rax, 4; mov rdx, [r8+rax]; mov [rcx+8], rdx
const LOOSE_CODE: [u8; 14] = [
    0x89, 0xD0, 0x48, 0xC1, 0xE0, 0x04, 0x49, 0x8B, 0x14, 0x00, 0x48, 0x89, 0x51, 0x08,
];
const STRANDS_RVA: u32 = 0x0544_E7C0;
/// push r14, rsi, rdi, rbx; sub rsp, 0x28; mov rdi, rdx; mov eax, [rip+...]
const STRANDS_CODE: [u8; 18] = [
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xD7, 0x8B, 0x05, 0x5A, 0xA3,
    0x9B, 0x01,
];
static LOOSE: Relay = Relay::new(
    LOOSE_RVA,
    &LOOSE_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRLOOSE\0"),
);
static STRANDS: Relay = Relay::new(
    STRANDS_RVA,
    &STRANDS_CODE,
    Moved::MovEaxDwordRip(12),
    u64::from_le_bytes(*b"VRSTRND\0"),
);

/// The handler's slot that leads to the loop (image +0x35B0990 calls it; seven arguments: the draw
/// handler, the pass, ...). It also draws all the parts in one, past [`PART_RVA`] (its loop at
/// +0x35B4C15): only looked at, for that ([`all_in_one`]) and by the probe ([`set_probe`]).
const WHOLE_RVA: u32 = 0x035B_4700;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx; sub rsp, 0x98
const WHOLE_CODE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x98,
    0x00, 0x00, 0x00,
];
static WHOLE_DRAW: Relay = Relay::new(
    WHOLE_RVA,
    &WHOLE_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRWHOLE\0"),
);

/// The table of the draw handler of a person drawn in full (its slot +0x198, image
/// +0x35B4700, leads to the loop above);
/// another kind is not known to draw its parts there.
const HANDLER_TABLE: usize = 0x0646_E7E0;
/// In an entity: its draw handler. In that: its render data, as made and as drawn.
const DRAWABLE: usize = 0x28;
pub(crate) const DATA: [usize; 2] = [0x158, 0x150];
/// In the draw handler: its two sets of matrices (the second is for a person whose drawn pose is
/// made apart, image +0x35B6940).
const SETS: [usize; 2] = [0x220, 0x900];
/// In a set: {matrices, how many, the first one's number in the pool} of this frame and of the one
/// before, as image +0x4E351B0 reads them, the only use the drawing of a component makes of a set.
/// (The rest stays the game's: the list of where each component starts at +0x08, and the table of
/// numbers they start in at +0x20. That table says for each bone of a component which of the
/// matrices is its own: the matrices are one for each bone of the person, whoever wears it.)
const SET_SIZE: usize = 0xD0;
const SET_NOW: usize = 0x28;
const SET_BEFORE: usize = 0x38;
/// In the render data: how many components; a record each ([`RECORD`] bytes, the item's hash at
/// [`ITEM`]); the bones of each (below); the bone of every matrix, each bone once; how many of
/// those each level of detail uses (the coarsest level's come first). Image +0x27BAC00 makes them.
const COUNT: usize = 0x1C;
const RECORDS: usize = 0x20;
const RECORD: usize = 0x110;
const ITEM: usize = 0x10;
/// The bones each component has: sixteen bytes for each level of detail of each component, the second
/// half the address of {how many, the bones' numbers}, 16 bits each (image +0x527B400 reads it so). None:
/// that level is not there, and the next coarser one stands for it.
const BONES_OF: usize = 0x90;
const BONES_MOST: usize = 2048;
const BONES: usize = 0xB0;
const USED: usize = 0xB8;
/// For the log, in the render data: flags (bit 0: no part drawn by itself), and how many meshes of
/// all its parts in one it has (drawn in their place when it is far). In a set: its level of detail.
const DATA_FLAGS: usize = 0x54;
const MERGED: usize = 0x170;
const SET_DETAIL: usize = 0xCC;
/// In a pass: its kind (the first four bytes) and the levels of detail it draws, one bit each.
const PASS_DETAILS: usize = 0x09;
/// The kinds of pass of the main picture. Each kind's lists are started by one sort of the game's
/// phases; the one of the scene on the screen is made in a single place (image +0x5C0C5F0, kind 0x23,
/// called by image +0x1D87EF0 alone), and only its own functions (table image +0x63DDB40: +0x137420,
/// +0x137470, +0x3296180, +0x200DF80, +0x200DFB0) start lists of the kinds 0x41 to 0x53. The same
/// kinds are one group in the drawing of a person (image +0x35B4758: what is near the camera fades
/// there). Shadows (0x15 to 0x1C and others), mirrors and the rest have kinds of their own.
const MAIN_KIND: u32 = 0x23;
const MAIN_LISTS: core::ops::RangeInclusive<u32> = 0x41..=0x53;

fn of_the_picture(kind: u32) -> bool {
    kind == MAIN_KIND || MAIN_LISTS.contains(&kind)
}
/// In the render data: a record for each component, and in that the first of its vertices worked out
/// beforehand (none: it is skinned as it is drawn). Image +0x27C15A0 asks for them, for a person with
/// a flag in its draw handler (+0xAC9, 4) and while there is room: with the numbers of the matrices in
/// the handler's own set (in each, +0x48 and +0x4C), and puts them in this list (+0x55B21C0). The
/// drawing of a component ([`PART_RVA`]) looks there (+0x27A6230) in the passes of the main picture,
/// and draws what it finds with no more skinning (+0x27A600E, +0x27A6050).
const OWNS: usize = 0x48;
const OWN: usize = 0x60;
const READY: usize = 0x50;
/// The thirteenth argument of the drawing of a component: not with those vertices, but by the
/// matrices of the set (the game gives bit 4 of the person's flags, [`DATA_FLAGS`]; one byte, 0 or 1,
/// read at +0x27A5CE9 and nowhere else). The pass [`AHEAD`] has nothing but those vertices: a
/// component without is not drawn in it (+0x27A5D03).
const BY_MATRICES: usize = 1;
const AHEAD: u32 = 0x41;
/// The function that takes the matrices for a component about to be drawn: (set, component, level of
/// detail) in rcx, edx and r8d; it reads the set's [`SET_NOW`] and [`SET_BEFORE`] and tells the card.
/// [`PART_RVA`] has the two calls (image +0x27A5EA4, +0x27A5EC3) on its only way to a draw, past all its
/// early ends, and [`OTHER_RVA`]'s loop the third (+0x27A658A): found as all the calls of it. So a set
/// of ours that comes here is drawn with, and one that does not is not.
const TAKES_RVA: u32 = 0x04E3_51B0;
/// push r14, rsi, rdi, rbp, rbx; sub rsp, 0x20; mov rbx, [rcx+0x20]
const TAKES_CODE: [u8; 14] = [
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0x59, 0x20,
];
static TAKES: Relay = Relay::new(
    TAKES_RVA,
    &TAKES_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRTAKES\0"),
);
/// Another function that draws all of a person's components, one after the other, and then its cloth
/// (the second caller of [`CLOTH_RVA`], image +0xAC7A3E), past [`PART_RVA`]: by a loop of its own
/// (+0x27A63A0), with the person's own matrices. Only image +0xAC7740 calls it, a function of what draws
/// a person by other ways than the handler's slot. Nine arguments: the draw handler, the pass, two
/// places, the set, the render data, three more. Only watched here.
const OTHER_RVA: u32 = 0x00AC_79A0;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx; sub rsp, 0x58
const OTHER_CODE: [u8; 16] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x58,
];
static OTHER: Relay = Relay::new(
    OTHER_RVA,
    &OTHER_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VROTHER\0"),
);
/// In the render data: how far it has gone from its parts to all of them in one (0: the parts; between
/// 0 and 1 both are drawn, image +0x35B4782 and +0x35B47A5, in the passes of the main picture).
const TO_ONE: usize = 0x50;
/// One bit a component: it has shapes of its own too ([`CLOTH_RVA`] reads it).
pub(crate) const CLOTHS_OF: usize = 0x384;
/// The same for what its second function draws.
const STRANDS_OF: usize = 0x394;
/// One bit a component: it is never drawn ([`PART_RVA`] ends there if it is set, image +0x27A5BD4).
const HIDDEN_OF: usize = 0x38C;
/// One bit a component: it is drawn with one more buffer, chosen by the level of detail of the component whose
/// number is at the second (image +0x27A5EF6 to +0x27A5F64): vertices that are not by the matrices alone. Only
/// for the log.
const FOLLOWS: usize = 0x378;
const FOLLOWED: usize = 0x380;
/// In a skeleton: its poses, its parents' data, and its counts (VIper's `native_mesh`).
const SKEL_BUFFER: usize = 0x00;
const SKEL_TOTAL: usize = 0x1D4;
const SKEL_ACTIVE: usize = 0x1D8;
const POSE: usize = 0x30;
/// The pool every frame's matrices come from (image +0x4E33370 takes from it): what is taken of it
/// in the low half and where it ends in the high one, in bytes. Full, the game's function waits.
const POOL: usize = 0x077A_E358;

/// The components of the player's own head: their items ([`ITEM`]), as "vr body parts" in the log gave them in
/// runs 65 and 66, with and without things worn on the head: four of the face, and the three of its hair. (Only
/// this one head has been seen. Of another all of it counts as worn: its bone is shrunk, which is safe.)
const OWN_HEAD: [u32; 7] = [
    0xADB2_06B7,
    0x9B09_8D4E,
    0x144E_6EE3,
    0x9A20_772D,
    0xE5B0_81A3,
    0x2E50_B2E8,
    0x5305_781B,
];

const MAX_PARTS: usize = 64;
/// Matrices of our own, at most: as many as the game's for the person, twice for the arms.
/// (192 KB of the pool a frame.)
const MAX_OWN: usize = 4096;
const MAX_LIST: usize = 8192;
const NONE: u16 = u16::MAX;
/// The joints: the left one, the right one, and where the head goes.
const ENDS: usize = 3;
type Ends = [[f32; 12]; ENDS];
/// What a bone that is not drawn is shrunk to at the wrist. Not nothing: its skin keeps a side that
/// light can fall on. So little that what joins one wrist to the other is never a pixel wide.
const SHRUNK: f32 = 1e-5;
/// Not asked again for this long (us), it is over.
const ASKED_US: u64 = 400_000;
/// Lines of each sort of news in the log, at most.
const LINES: u32 = 60;
/// Between two looks at what is worn, when nothing seems changed (us).
const LOOK_US: u64 = 200_000;
/// A frame's matrices are drawn with within this (us).
const FRESH_US: u64 = 300_000;
/// Frames' matrices kept.
const KEPT: usize = 8;
/// Of each part that is cut, one draw is looked at this often (us). Told in the log when what is
/// found changes, and not before this long after a new plan if some part is still to be looked at.
const CHECK_US: u64 = 1_000_000;
const CHECK_WAIT_US: u64 = 5_000_000;
/// No longer asked for, the head is still cut this long (us): what is on its way to the card was
/// posed with the head whole.
const HEAD_LINGER_US: u64 = 250_000;
/// So long (us) nothing may be in doubt before the head is whole anywhere, and twice as long after each
/// doubt ([`calm_us`]).
const HEAD_CALM_US: u64 = 1_500_000;
/// A part with some of the head in it must have been seen cut within this (us).
const HEAD_SEEN_US: u64 = 3 * CHECK_US;
/// What is worn on the head is told at a change, and this long after it (us) the passes it was asked for in; so
/// many lines of both at most.
const GEAR_US: u64 = 10_000_000;
const GEAR_LINES: u32 = 40;
/// The bones of what is worn on the head, at most. Their matrices must be shrunk once so many poses in a row had
/// them so (one may still be on its way from before).
const MAX_WORN: usize = 128;
const WORN_POSES: u32 = 4;
/// After so many frames with them shrunk so (not in a vehicle: there the head's bone is), what was seen of their
/// matrices is told.
const WORN_FRAMES: u32 = 300;
/// A matrix that shrinks as lead.rs's `HIDDEN_SCALE` (0.01) does has no number over this beside its place.
const WORN_SMALL: f32 = 0.1;
/// Another way for the head is told when it has held this long (us).
const HEAD_TOLD_US: u64 = 1_000_000;

/// What a bone of the character is: of the left or the right side; at or below the upper arm, the
/// forearm, the hand; a finger's first two; at or below a thigh.
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const FORE: u8 = 4;
pub const HAND: u8 = 8;
pub const FINGER: u8 = 16;
pub const LEG: u8 = 32;
pub const ARM: u8 = 64;
/// Of the head, or hanging from it (lead.rs has the list).
pub const HEAD: u8 = 128;
/// Where a bone is drawn together, beside [`LEFT`] and [`RIGHT`]: where the head goes.
const NECK: u8 = 4;

/// How much of the character is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hands,
    Forearms,
    Arms,
    /// Down to the waist.
    Torso,
    /// All of it (but the head, if that is to be left out: else there is nothing to do).
    Full,
}

impl Mode {
    /// Whether a bone stays where it is.
    fn keeps(self, kind: u8) -> bool {
        match self {
            Mode::Hands => kind & HAND != 0,
            Mode::Forearms => kind & FORE != 0,
            Mode::Arms => kind & ARM != 0,
            Mode::Torso => kind & (LEG | HEAD) == 0,
            Mode::Full => kind & HEAD == 0,
        }
    }

    /// Whether a part is drawn, by what its bones are and how many bones of fingers it has. With
    /// the hands alone: the skin and gloves (two fingers' bones or more), or what has only bones of
    /// the hand (a ring); not a sleeve that ends on it. Else whatever has a bone that stays: with
    /// the arms and the forearms the sleeves too, as the skin under them may not be there.
    fn shows(self, kinds: &[u8], fingers: usize) -> bool {
        match self {
            Mode::Hands => {
                fingers >= 2 || (!kinds.is_empty() && kinds.iter().all(|&k| self.keeps(k)))
            }
            // (What has no bones told is not of the head.)
            Mode::Full if kinds.is_empty() => true,
            _ => kinds.iter().any(|&k| self.keeps(k)),
        }
    }

    /// Whether it is drawn once, not once for each arm.
    fn once(self) -> bool {
        matches!(self, Mode::Torso | Mode::Full)
    }

    fn name(self) -> &'static str {
        match self {
            Mode::Hands => "hands",
            Mode::Forearms => "forearms",
            Mode::Arms => "arms",
            Mode::Torso => "torso",
            Mode::Full => "full",
        }
    }
}

/// The player's skeleton, for telling the parts (pose.rs `limbs`): what every bone is (above), by
/// its number in the skeleton's poses, and the joints (left, right).
pub struct Limbs {
    pub skel: usize,
    pub kind: Vec<u8>,
    pub hand: [u16; 2],
    pub fore: [u16; 2],
    pub upper: [u16; 2],
    /// For the log: each bone's parent, and how far it is in the rest pose from its side's wrist (m;
    /// less than nothing: not known).
    pub from: Vec<(i32, f32)>,
    /// The thighs (`None`: not known, or not which of the clothes' bones are of the legs).
    pub thigh: Option<[u16; 2]>,
    /// The bone the head is put at when it is hidden (`None`: its bones are not known).
    pub head: Option<u16>,
}

/// What is asked of the head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// It is left out of the main picture by its parts.
    pub parts: bool,
    /// For now its bone is shrunk all the same (in a vehicle).
    pub bone: bool,
}

/// What is drawn: read for every part drawn, so as little as it can be.
#[derive(Clone, Copy)]
struct Draw {
    /// Which plan: the frame's matrices must be made by the same.
    id: u32,
    handler: usize,
    data: [usize; 2],
    parts: u32,
    /// One bit a component: it is drawn, and it is drawn as the game has it (nothing to cut).
    shown: Bits,
    whole: Bits,
    /// What has shapes of its own may be drawn, but for that of a part left out or cut.
    cloth: bool,
    /// The head is left out, and one bit for each component with a bone of it.
    headless: bool,
    head: Bits,
    /// One bit for each component that is worn on the head ([`on_the_head`]), and whether its own bones are shrunk
    /// for it ([`Worn`]).
    gear: Bits,
    apart: bool,
}

/// (By plan `id`.) The bones of what is worn on the head, by their number in the poses of skeleton `skel`, which
/// has `n`: shrunk while the head is whole.
#[derive(Clone, Copy)]
pub struct Worn {
    id: u32,
    skel: usize,
    n: u32,
    bones: [u64; MAX_POSES / 64],
}

/// The skeleton's poses, at most (pose.rs takes no more either).
const MAX_POSES: usize = 2048;

impl Worn {
    /// Nothing is worn.
    pub const NOTHING: Worn = Worn {
        id: 0,
        skel: 0,
        n: 0,
        bones: [0; MAX_POSES / 64],
    };

    pub fn with(mut self, pose: u16) -> Worn {
        if let Some(w) = self.bones.get_mut(usize::from(pose) / 64) {
            *w |= 1 << (pose % 64);
        }
        self
    }

    pub fn has(&self, pose: u32) -> bool {
        self.bones
            .get(pose as usize / 64)
            .is_some_and(|w| w & (1 << (pose % 64)) != 0)
    }

    pub fn any(&self) -> bool {
        self.bones.iter().any(|&w| w != 0)
    }
}

pub(crate) type Bits = [u32; MAX_PARTS / 32];

fn bit(b: &Bits, i: usize) -> bool {
    b[i / 32] & (1 << (i % 32)) != 0
}

/// How the matrices are made: read once a frame.
struct Cut {
    id: u32,
    handler: usize,
    list: [usize; 2],
    used: [u32; 4],
    sum: u64,
    /// Ours: how many, each one's bone (the [`ENDS`] joints' last), and the joint it is drawn
    /// together at (0: it stays; [`LEFT`], [`RIGHT`], [`NECK`]). They are as many as the game's and in
    /// its order, once or for each arm ([`Cut::each`] of them).
    n: u32,
    each: u32,
    bone: [u16; MAX_OWN],
    side: [u8; MAX_OWN],
    /// For [`WAY_MATRICES`]: where each of the game's own is drawn together (as `side`;
    /// [`LEFT`] and [`RIGHT`]: between the two).
    there: [u8; MAX_LIST],
    /// How many bones the skeleton has in all.
    total: u32,
    /// Which of the game's matrices are of what is worn on the head, if its own bones are shrunk.
    worn: [u16; MAX_WORN],
    worn_n: u32,
}

/// The plan in use and the next one: it is big, so it is read where it is. One thread writes.
struct Cuts {
    at: [UnsafeCell<Cut>; 2],
    readers: [AtomicU32; 2],
    now: AtomicUsize,
}

// SAFETY: the one in use is only read; the other is written only while nobody reads it, and a
// reader that came late to it sees that it is not the one in use and leaves it alone.
unsafe impl Sync for Cuts {}

impl Cuts {
    fn with<R>(&self, f: impl FnOnce(&Cut) -> R) -> R {
        loop {
            let i = self.now.load(Ordering::SeqCst) & 1;
            self.readers[i].fetch_add(1, Ordering::SeqCst);
            if self.now.load(Ordering::SeqCst) & 1 == i {
                // SAFETY: in use, and not written while it is counted as read.
                let r = f(unsafe { &*self.at[i].get() });
                self.readers[i].fetch_sub(1, Ordering::SeqCst);
                return r;
            }
            self.readers[i].fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// (The timer alone.) `false`: the other one is still being read; to be tried again.
    fn write(&self, f: impl FnOnce(&mut Cut)) -> bool {
        let i = 1 - (self.now.load(Ordering::SeqCst) & 1);
        if self.readers[i].load(Ordering::SeqCst) != 0 {
            return false;
        }
        // SAFETY: not in use and nobody at it; only this thread changes which one is.
        f(unsafe { &mut *self.at[i].get() });
        self.now.store(i, Ordering::SeqCst);
        true
    }
}

/// One frame's matrices: the game's (their address) and ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Made {
    id: u32,
    from: usize,
    to: usize,
    /// How many for each arm, and for how many arms.
    each: u32,
    copies: u32,
    index: u32,
    us: u64,
}

/// (By plan `id`.) Of each part that is cut: the place among the matrices, and the number, of a bone
/// that is not to be seen, of the trunk if it has one.
#[derive(Clone, Copy)]
struct Witness {
    id: u32,
    at: [u16; MAX_PARTS],
    bone: [u16; MAX_PARTS],
}

/// What a draw of a part that is cut was really given: our matrices, as the game took them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Check {
    /// The plan, and when (us).
    id: u32,
    us: u64,
    /// The kind of pass.
    kind: u32,
    /// The bone looked at, and whether its matrix there draws all of it in a point.
    bone: u16,
    gone: bool,
    /// The game had its vertices worked out beforehand (they were passed over).
    ready: bool,
}

const NO_WITNESS: Witness = Witness {
    id: 0,
    at: [NONE; MAX_PARTS],
    bone: [NONE; MAX_PARTS],
};
const NO_CHECK: Check = Check {
    id: 0,
    us: 0,
    kind: 0,
    bone: NONE,
    gone: false,
    ready: false,
};
const NO_DRAW: Draw = Draw {
    id: 0,
    handler: 0,
    data: [0; 2],
    parts: 0,
    shown: [0; MAX_PARTS / 32],
    whole: [0; MAX_PARTS / 32],
    cloth: false,
    headless: false,
    head: [0; MAX_PARTS / 32],
    gear: [0; MAX_PARTS / 32],
    apart: false,
};
const NO_CUT: Cut = Cut {
    id: 0,
    handler: 0,
    list: [0; 2],
    used: [0; 4],
    sum: 0,
    n: 0,
    each: 0,
    bone: [0; MAX_OWN],
    side: [0; MAX_OWN],
    there: [0; MAX_LIST],
    total: 0,
    worn: [0; MAX_WORN],
    worn_n: 0,
};
const NO_MADE: Made = Made {
    id: 0,
    from: 0,
    to: 0,
    each: 0,
    copies: 0,
    index: 0,
    us: 0,
};

/// The last plan and the one before it, by the last bit of their numbers: a frame is drawn by the
/// plan its matrices were made by.
static DRAWS: [Seq<Draw>; 2] = [const { Seq::new(NO_DRAW) }; 2];
/// For the check ([`Check`]): in each part that is cut, a bone that must be gone.
static WITNESS: Seq<Witness> = Seq::new(NO_WITNESS);
static CHECKS: [Seq<Check>; MAX_PARTS] = [const { Seq::new(NO_CHECK) }; MAX_PARTS];
/// When each part was last looked at (us).
static CHECKED: [AtomicU64; MAX_PARTS] = [const { AtomicU64::new(0) }; MAX_PARTS];
/// Calls for each part, by the last plan, that drew nothing: our matrices were not taken.
static MISSED: [AtomicU32; MAX_PARTS] = [const { AtomicU32::new(0) }; MAX_PARTS];

/// For the head ([`head_out`]). The last plan; when matrices were last made; the render data a part
/// was last drawn with in the main picture; when a part was last drawn there by a plan without the
/// head; whether the bone is to be shrunk.
static PLAN: AtomicU32 = AtomicU32::new(0);
static LAST_MADE: AtomicU64 = AtomicU64::new(0);
static DRAWN_DATA: AtomicUsize = AtomicUsize::new(0);
static SEEN_AT: AtomicU64 = AtomicU64::new(0);
static SHRINK: AtomicBool = AtomicBool::new(true);
/// Since when (us) nothing has changed and nothing was in doubt (0: nothing is known); only what was
/// seen after it counts. How many doubts since the last change, and for the log what they were: parts
/// not drawn for a while, a frame without our matrices, the player drawn by a function that is not
/// ours to change.
static SINCE: AtomicU64 = AtomicU64::new(0);
static DOUBTS: AtomicU32 = AtomicU32::new(0);
const GAP: usize = 0;
const BARE: usize = 1;
const ELSE: usize = 2;
static DOUBTED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// Whether what else can draw the player is watched, and our matrices seen taken.
static WATCHED: AtomicBool = AtomicBool::new(false);
/// For the log, by kind of pass: the player drawn with all its parts in one, and by [`OTHER_RVA`].
static IN_ONE: [AtomicU32; 128] = [const { AtomicU32::new(0) }; 128];
static BY_OTHER: [AtomicU32; 128] = [const { AtomicU32::new(0) }; 128];

/// For the log: the components worn on the head, by the last plan, and how often the drawing of one of them was
/// asked for since, by kind of pass.
static GEAR: [AtomicU32; MAX_PARTS / 32] = [const { AtomicU32::new(0) }; MAX_PARTS / 32];
static GEAR_KINDS: [AtomicU32; 128] = [const { AtomicU32::new(0) }; 128];

/// What is worn there and shrunk by its own bones; how many poses in a row had it so; the plan by which that did
/// not show in the game's matrices (0: none); and for the log in how many frames they should be shrunk, how often
/// they were looked at, and were not shrunk.
static WORN: Seq<Worn> = Seq::new(Worn::NOTHING);
static WORN_ROW: AtomicU32 = AtomicU32::new(0);
static WORN_BAD: AtomicU32 = AtomicU32::new(0);
static WORN_DUE: AtomicU32 = AtomicU32::new(0);
static WORN_LOOKS: AtomicU32 = AtomicU32::new(0);
static WORN_STAYS: AtomicU32 = AtomicU32::new(0);

/// The player's calls of [`CLOTH_RVA`] under way: where on its thread's stack each is (0: free; 1: being
/// taken), and the components whose cloth it is not to draw. What is called from there on the same
/// stack finds it by its own place ([`kept_out`]).
struct Inside {
    at: AtomicUsize,
    out: [AtomicU32; MAX_PARTS / 32],
}
static INSIDE: [Inside; 32] = [const {
    Inside {
        at: AtomicUsize::new(0),
        out: [const { AtomicU32::new(0) }; MAX_PARTS / 32],
    }
}; 32];
/// How far down the stack from there the two functions can be (the game's function takes 0xC0).
const INSIDE_MOST: usize = 0x1000;
/// Whether both of those are in: cloth can be left out part by part.
static SPLIT: AtomicBool = AtomicBool::new(false);
static CUT: Cuts = Cuts {
    at: [const { UnsafeCell::new(NO_CUT) }; 2],
    readers: [const { AtomicU32::new(0) }; 2],
    now: AtomicUsize::new(0),
};
static MADE: [Seq<Made>; KEPT] = [const { Seq::new(NO_MADE) }; KEPT];
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// The player's draw handler while this is on (0: off): the detours' first, cheap look.
static HANDLER: AtomicUsize = AtomicUsize::new(0);
/// When it was last asked for.
static ASKED: AtomicU64 = AtomicU64::new(0);
static TRIED: AtomicBool = AtomicBool::new(false);
static IN: AtomicBool = AtomicBool::new(false);
static IN_FLIGHT: AtomicU32 = AtomicU32::new(0);

/// How it is done: as it is seen to work, by the drawing of the parts in the main picture, or in
/// every pass and in the game's matrices.
pub const WAY_AUTO: u8 = 0;
pub const WAY_PARTS: u8 = 1;
pub const WAY_MATRICES: u8 = 2;
static WAY: AtomicU8 = AtomicU8::new(WAY_AUTO);
/// Whether the game's own matrices are cut now.
static IN_PLACE: AtomicBool = AtomicBool::new(false);
/// With [`WAY_AUTO`]: after this many frames made with no part seen drawn, the other way.
const TRIAL: u32 = 90;

/// The probe: until when it counts (us), and for how long.
static PROBE: AtomicU64 = AtomicU64::new(0);
static PROBE_ON: AtomicBool = AtomicBool::new(false);
const PROBE_US: u64 = 10_000_000;
/// What it counts: the player drawn whole, by pass kind (the last: 127 and over); with a level of
/// detail the parts are not drawn in.
static PROBED: [AtomicU32; 128] = [const { AtomicU32::new(0) }; 128];
static PROBED_FAR: AtomicU32 = AtomicU32::new(0);

/// For the log: calls of the two functions for anybody, and for the player.
static ASKS: [[AtomicU32; 2]; 2] = [const { [const { AtomicU32::new(0) }; 2] }; 2];
/// The player's, by the kind of pass (the last: 127 and over), and the parts of the player in the main
/// picture that could be changed.
static KINDS: [AtomicU32; 128] = [const { AtomicU32::new(0) }; 128];
static SEEN: AtomicU32 = AtomicU32::new(0);
/// Frames whose own matrices were cut.
static PLACED: AtomicU32 = AtomicU32::new(0);

/// For the log: parts left out, drawn with our matrices (of these, with vertices worked out beforehand
/// that were passed over), drawn as they are (nothing to cut) and let through whole for want of them;
/// left out because they could not surely be cut; in other views, let through; cloth left out; frames
/// cut; frames not cut (the plan, the skeleton, the pool).
static LEFT_OUT: AtomicU32 = AtomicU32::new(0);
static DRAWN: AtomicU32 = AtomicU32::new(0);
static PASSED_OVER: AtomicU32 = AtomicU32::new(0);
static UNSURE: AtomicU32 = AtomicU32::new(0);
static AS_IS: AtomicU32 = AtomicU32::new(0);
static WHOLE: AtomicU32 = AtomicU32::new(0);
static OTHERS: AtomicU32 = AtomicU32::new(0);
static CLOTHS: AtomicU32 = AtomicU32::new(0);
/// One part's cloth; and parts of the head in a frame that is otherwise drawn whole.
static PIECES: AtomicU32 = AtomicU32::new(0);
static HEADS: AtomicU32 = AtomicU32::new(0);
static FRAMES: AtomicU32 = AtomicU32::new(0);
/// What making them took in all, and the most for one (us).
static TOOK_US: AtomicU64 = AtomicU64::new(0);
static MOST_US: AtomicU32 = AtomicU32::new(0);
static REFUSED: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

fn add(c: &AtomicU32) {
    c.fetch_add(1, Ordering::Relaxed);
}

// --- Telling the parts -------------------------------------------------------------------------------

/// What the timer finds of one dressing.
struct Plan {
    shown: Bits,
    whole: Bits,
    /// With a bone of the head.
    head: Bits,
    bone: Vec<u16>,
    side: Vec<u8>,
    there: Vec<u8>,
}

/// Tells the parts by their bones: `parts` (each one's, at any level of detail), `list` (every
/// matrix's bone), `kind` (what each bone is).
fn plan(parts: &[Vec<u16>], list: &[u16], kind: &[u8], mode: Mode) -> Result<Plan, String> {
    let of = |b: u16| kind.get(usize::from(b)).copied().unwrap_or(0);
    // (Each to its own side, so that nothing is drawn out across the other arm.)
    let there = |&b: &u16| match (mode.keeps(of(b)), of(b) & (LEFT | RIGHT)) {
        (true, _) => 0,
        // (That way the head's own bone is shrunk.)
        _ if mode.once() && of(b) & HEAD != 0 => 0,
        (false, 0) => LEFT | RIGHT,
        (false, side) => side,
    };
    let mut p = Plan {
        shown: [0; MAX_PARTS / 32],
        whole: [0; MAX_PARTS / 32],
        head: [0; MAX_PARTS / 32],
        bone: Vec::new(),
        side: Vec::new(),
        there: list.iter().map(there).collect(),
    };
    // Ours are as the game's, in the same order: the numbers that lead from a part to its matrices
    // are the game's too. For each arm once; with the trunk once in all.
    let arms: &[u8] = if mode.once() { &[0] } else { &[LEFT, RIGHT] };
    if arms.len() * list.len() > MAX_OWN - ENDS {
        return Err(format!(
            "{} matrices are more than there is room for",
            list.len()
        ));
    }
    for &arm in arms {
        for &b in list {
            let v = of(b);
            p.bone.push(b);
            p.side.push(match (mode.keeps(v), arm) {
                // With the trunk: the head at its place, each leg at its hip.
                (true, 0) => 0,
                (false, 0) if v & HEAD != 0 => NECK,
                (false, 0) if v & LEFT != 0 => LEFT,
                (false, 0) => RIGHT,
                (true, _) if v & arm != 0 => 0,
                _ => arm,
            });
        }
    }
    for (i, bones) in parts.iter().enumerate() {
        let kinds: Vec<u8> = bones.iter().map(|&b| of(b)).collect();
        let fingers = kinds.iter().filter(|&&k| k & FINGER != 0).count();
        if kinds.iter().any(|k| k & HEAD != 0) {
            p.head[i / 32] |= 1 << (i % 32);
        }
        if !mode.shows(&kinds, fingers) {
            continue;
        }
        p.shown[i / 32] |= 1 << (i % 32);
        if kinds.iter().all(|&k| mode.keeps(k)) {
            p.whole[i / 32] |= 1 << (i % 32);
        }
    }
    if p.shown == [0; MAX_PARTS / 32] {
        return Err("no part has the bones to show".into());
    }
    Ok(p)
}

/// What a part has on one hand: bones of the fingers' first two, and bones past those.
type OnHand = [(usize, usize); 2];

/// So many bones past the fingers' first two on one hand are skin or a glove: no sleeve comes so far.
const ENDS_LEAST: usize = 2;
/// So many of the ten first ones are a glove without fingers. A sleeve may have the five nearest the wrist.
const FIRST_LEAST: usize = 7;

/// Whether a part with these bones on one hand is of the hand (skin, a glove), not a sleeve that ends on it.
/// `trunk`: it goes to the trunk as well; `skin`: another part has that hand's fingers to their ends; `best`:
/// the most first bones any part has there. (Nothing better there: what has the most, rather than no hand.)
fn of_a_hand((first, ends): (usize, usize), trunk: bool, skin: bool, best: usize) -> bool {
    if ends >= ENDS_LEAST {
        true
    } else if skin {
        first >= FIRST_LEAST && !trunk
    } else {
        first > 0 && first >= best.min(FIRST_LEAST)
    }
}

/// Of the parts that would be cut (`cut`: with the hands alone all those at the wrist, else [`trunk_sleeves`]),
/// those that are no hand's skin or glove but only end on a hand or before it, one bit each,
/// with what each has there. `past`: of each bone, whether it is past a finger's first two; `hidden`: the parts
/// the game does not draw (they are no hand to see).
fn sleeves(
    parts: &[Vec<u16>],
    kind: &[u8],
    past: &[bool],
    cut: &Bits,
    hidden: &Bits,
) -> (Bits, Vec<(usize, OnHand)>) {
    let of = |b: u16| kind.get(usize::from(b)).copied().unwrap_or(0);
    let on: Vec<OnHand> = parts
        .iter()
        .map(|bones| {
            [LEFT, RIGHT].map(|side| {
                let here = || bones.iter().filter(move |&&b| of(b) & side != 0);
                (
                    here().filter(|&&b| of(b) & FINGER != 0).count(),
                    here()
                        .filter(|&&b| past.get(usize::from(b)) == Some(&true))
                        .count(),
                )
            })
        })
        .collect();
    let seen = |i: &usize| *i < MAX_PARTS && !bit(hidden, *i);
    let best = [0, 1].map(|s| {
        let all = || (0..on.len()).filter(seen);
        (
            all().any(|i| on[i][s].1 >= ENDS_LEAST),
            all().map(|i| on[i][s].0).max().unwrap_or(0),
        )
    });
    let mut out = [0; MAX_PARTS / 32];
    let mut told = Vec::new();
    for i in (0..on.len().min(MAX_PARTS)).filter(|&i| bit(cut, i)) {
        let trunk = parts[i].iter().any(|&b| of(b) & (LEFT | RIGHT) == 0);
        if !(0..2).any(|s| of_a_hand(on[i][s], trunk, best[s].0, best[s].1)) {
            out[i / 32] |= 1 << (i % 32);
            told.push((i, on[i]));
        }
    }
    (out, told)
}

/// (The forearms, the arms) Of the parts in `cut`, those that go to the trunk and past the elbow, one bit each.
fn trunk_sleeves(parts: &[Vec<u16>], kind: &[u8], cut: &Bits) -> Bits {
    let of = |b: u16| kind.get(usize::from(b)).copied().unwrap_or(0);
    let mut told = [0; MAX_PARTS / 32];
    for (i, bones) in parts.iter().enumerate().take(MAX_PARTS) {
        let trunk = bones.iter().any(|&b| of(b) & (LEFT | RIGHT) == 0);
        let past = bones.iter().any(|&b| of(b) & FORE != 0);
        told[i / 32] |= u32::from(bit(cut, i) && trunk && past) << (i % 32);
    }
    told
}

/// Of every bone (by its number in the poses), whether it is of a finger past its first two: what hangs from
/// the second one. `from`: each one's parent.
fn past_the_knuckles(kind: &[u8], from: &[(i32, f32)]) -> Vec<bool> {
    let of = |b: i32| usize::try_from(b).ok().and_then(|b| kind.get(b)).copied();
    let up = |b: i32| {
        usize::try_from(b)
            .ok()
            .and_then(|b| from.get(b))
            .map_or(-1, |f| f.0)
    };
    (0..kind.len() as i32)
        .map(|b| {
            if of(b).is_none_or(|k| k & HAND == 0 || k & FINGER != 0) {
                return false;
            }
            let mut at = up(b);
            for _ in 0..16 {
                match of(at) {
                    Some(k) if k & FINGER != 0 => {
                        return of(up(at)).is_some_and(|k| k & FINGER != 0)
                    }
                    Some(_) => at = up(at),
                    None => return false,
                }
            }
            false
        })
        .collect()
}

/// For the log: which case these clothes are.
fn told_of_sleeves(out: &[(usize, OnHand)]) -> String {
    if out.is_empty() {
        return String::from("sleeves: none to leave out");
    }
    let mut s = String::from("sleeves: left out whole, not cut:");
    for (i, [l, r]) in out {
        s.push_str(&format!(
            " part {i} (finger bones left {}, past the knuckles {}; right {}, {})",
            l.0, l.1, r.0, r.1
        ));
    }
    s
}

/// For the check: the place in `list` and the number of a bone of a part (`bones`) that is not drawn
/// where it is: of the head before any other (if the head is to go), then of the trunk.
fn witness(bones: &[u16], list: &[u16], kind: &[u8], mode: Mode) -> Option<(u16, u16)> {
    let of = |b: u16| kind.get(usize::from(b)).copied().unwrap_or(0);
    let bone = *bones
        .iter()
        .filter(|&&b| !mode.keeps(of(b)))
        .min_by_key(|&&b| (of(b) & HEAD == 0, of(b) != 0))?;
    let at = list.iter().position(|&b| b == bone)?;
    Some((u16::try_from(at).ok()?, bone))
}

fn sum_of(list: impl Iterator<Item = u16>) -> u64 {
    list.fold(0xCBF2_9CE4_8422_2325, |h, v| {
        (h ^ u64::from(v)).wrapping_mul(0x100_0000_01B3)
    })
}

/// A number for what the parts are: their bones, and without the trunk which the game does not draw (that is
/// looked at for the sleeves, and nowhere else).
fn sum_of_parts(parts: &[Vec<u16>], hidden: &Bits, mode: Mode) -> u64 {
    let hidden = if !mode.once() {
        *hidden
    } else {
        [0; MAX_PARTS / 32]
    };
    let hidden = hidden.iter().flat_map(|&w| [w as u16, (w >> 16) as u16]);
    let bones = parts
        .iter()
        .flat_map(|p| core::iter::once(p.len() as u16).chain(p.iter().copied()));
    sum_of(hidden.chain(bones))
}

// --- The matrices ------------------------------------------------------------------------------------

/// A bone's matrix (three rows, the place in the fourth column) that draws all it holds together
/// at `to`, turned as the joint's own bone (`hand`) is.
fn together(hand: &[f32; 12], to: [f32; 3]) -> [f32; 12] {
    let mut m = [0.0; 12];
    for r in 0..3 {
        for c in 0..3 {
            m[4 * r + c] = SHRUNK * hand[4 * r + c];
        }
        m[4 * r + 3] = to[r] + SHRUNK * (hand[4 * r + 3] - to[r]);
    }
    m
}

/// Whether a matrix draws all it holds in a point ([`together`]).
fn in_a_point(m: &[f32; 12]) -> bool {
    (0..3).all(|r| (0..3).all(|c| m[4 * r + c].abs() < 100.0 * SHRUNK))
}

/// Our matrices for a frame's (`from`: the address of the game's), the last ones made.
fn made(from: usize, now: u64) -> Option<Made> {
    if from == 0 {
        return None;
    }
    MADE.iter()
        .filter_map(|m| m.read())
        .filter(|m| m.from == from && m.to != 0 && now.saturating_sub(m.us) < FRESH_US)
        .max_by_key(|m| m.us)
}

/// The plan of that number, if it is one of the last two.
fn drawn_by(id: u32) -> Option<Draw> {
    DRAWS[id as usize & 1]
        .read()
        .filter(|d| d.id == id && id != 0)
}

/// The place (the character's axes) of bone `bone` of a skeleton with `total` bones.
unsafe fn place(skel: usize, bone: u16, total: u32) -> Option<[f32; 3]> {
    let n = rd::<u32>(skel + SKEL_ACTIVE);
    let buf = rd::<usize>(skel + SKEL_BUFFER);
    if rd::<u32>(skel + SKEL_TOTAL) != total
        || n == 0
        || n > total
        || u32::from(bone) >= total
        || !plausible(buf)
    {
        return None;
    }
    // (Which of its poses is this bone's: the list after the poses.)
    let slot = rd::<u16>(buf + (2 * n as usize + 1) * POSE + 2 * usize::from(bone));
    if u32::from(slot) >= n {
        return None;
    }
    // (The poses by the parent, one more, then the poses in the character's axes.)
    let at = rd::<[f32; 3]>(buf + (n as usize + 1 + usize::from(slot)) * POSE + 0x10);
    at.iter()
        .all(|v| v.is_finite() && v.abs() < 50.0)
        .then_some(at)
}

/// What the function that fills a person's matrices is: the matrices' {address, how many, first
/// one's number} to write, the skeleton, the bones, how many, a flag.
type Fill = unsafe extern "system" fn(usize, usize, usize, u32, u8) -> usize;

/// After the game has filled a person's matrices (magazine.rs, its detour): the player's parts to
/// cut again, for us.
///
/// # Safety
/// From that detour, with its arguments; `original` is the game's function.
pub unsafe fn filled(original: usize, out: usize, skel: usize, list: usize, n: u32) {
    let handler = HANDLER.load(Ordering::Acquire);
    if handler == 0 || original == 0 || !SETS.iter().any(|s| handler + s + SET_NOW == out) {
        return;
    }
    let now = viper_rt::sys::now_us();
    if !asked(now) {
        return;
    }
    let from = rd::<usize>(out);
    // The pool comes round: what was made for an older frame in the same place is not this one's.
    for m in &MADE {
        if from != 0 && m.read().is_some_and(|m| m.from == from) {
            m.write(NO_MADE);
        }
    }
    let due = WORN_ROW.load(Ordering::Relaxed) >= WORN_POSES;
    let turn = if due {
        WORN_DUE.fetch_add(1, Ordering::Relaxed)
    } else {
        0
    };
    let done: Result<_, usize> = CUT.with(|cut| {
        let (to, index, ends) = make(cut, original, handler, skel, list, n)?;
        if IN_PLACE.load(Ordering::Relaxed) && plausible(from) && rd::<u32>(out + 8) == n {
            in_place(cut, from, n as usize, &ends);
        }
        if due && plausible(from) && rd::<u32>(out + 8) == n {
            if let Some(gone) = worn_is_gone(cut, from, n, turn) {
                add(&WORN_LOOKS);
                if !gone {
                    add(&WORN_STAYS);
                    WORN_BAD.store(cut.id, Ordering::Relaxed);
                }
            }
        }
        Ok((
            cut.id,
            (cut.each, (cut.n - ENDS as u32) / cut.each),
            to,
            index,
        ))
    });
    match done {
        Ok((id, (each, copies), to, index)) => {
            let k = NEXT.fetch_add(1, Ordering::Relaxed) % KEPT;
            MADE[k].write(Made {
                id,
                from,
                to,
                each,
                copies,
                index,
                us: now,
            });
            LAST_MADE.store(now.max(1), Ordering::Relaxed);
            add(&FRAMES);
            let took = viper_rt::sys::now_us().saturating_sub(now);
            TOOK_US.fetch_add(took, Ordering::Relaxed);
            MOST_US.fetch_max(took as u32, Ordering::Relaxed);
        }
        Err(why) => add(&REFUSED[why]),
    }
}

/// What is worn on the head had its own bones shrunk in the last poses: whether one of its matrices in the game's
/// own for this frame (`from`, `n` of them), another each `turn`, is so too. If not, that is not done any more by
/// this plan ([`WORN_BAD`]: then the head's bone is shrunk). `None`: that one is not among them.
unsafe fn worn_is_gone(cut: &Cut, from: usize, n: u32, turn: u32) -> Option<bool> {
    let k = turn.checked_rem(cut.worn_n)?;
    let i = *cut.worn.get(k as usize)?;
    (u32::from(i) < n).then(|| is_small(&rd(from + 0x30 * usize::from(i))))
}

/// Whether a matrix draws what it holds as good as not at all ([`WORN_SMALL`]).
fn is_small(m: &[f32; 12]) -> bool {
    (0..3).all(|r| (0..3).all(|c| m[4 * r + c].abs() < WORN_SMALL))
}

/// ([`WAY_MATRICES`]) The frame's own matrices, made a moment ago by the game and not used yet: the
/// bones that are not wanted drawn together at the joints.
unsafe fn in_place(cut: &Cut, from: usize, n: usize, ends: &Ends) {
    let mut mid = ends[0];
    for (m, r) in mid.iter_mut().zip(&ends[1]) {
        *m = 0.5 * (*m + r);
    }
    for (i, &side) in cut.there.iter().enumerate().take(n) {
        let m = match side {
            0 => continue,
            LEFT => ends[0],
            RIGHT => ends[1],
            _ => mid,
        };
        core::ptr::write_unaligned((from + 0x30 * i) as *mut [f32; 12], m);
    }
    fence();
    add(&PLACED);
}

/// The matrices of one frame by this plan: where they are, the first one's number in the pool, and
/// what draws a bone together at each of the joints.
/// `Err`: why not ([`REFUSED`]).
unsafe fn make(
    cut: &Cut,
    original: usize,
    handler: usize,
    skel: usize,
    list: usize,
    n: u32,
) -> Result<(usize, u32, Ends), usize> {
    if cut.handler != handler
        || cut.each == 0
        || cut.n < ENDS as u32 + cut.each
        || !cut.list.contains(&list)
        || !cut.used.contains(&n)
    {
        return Err(0);
    }
    // (The list is the one looked at, not a new one in its place.)
    let most = cut.used.iter().copied().max().unwrap_or(0) as usize;
    if most > MAX_LIST || sum_of((0..most).map(|i| rd::<u16>(list + 2 * i))) != cut.sum {
        return Err(0);
    }
    let all = (cut.n as usize).min(MAX_OWN);
    let places = [3, 2, 1].map(|k| place(skel, cut.bone[all - k], cut.total));
    let [Some(left), Some(right), Some(neck)] = places else {
        return Err(1);
    };
    let pool = rd::<u64>(viper_rt::hooks::game_base() + POOL);
    let free = i64::from((pool >> 32) as u32) - i64::from(pool as u32);
    if free < all as i64 * 0x30 * 4 {
        return Err(2);
    }
    // {address, how many, number}, as the game clears it.
    let mut mine = [0u32, 0, 0, u32::MAX];
    let f: Fill = core::mem::transmute(original);
    f(
        mine.as_mut_ptr() as usize,
        skel,
        cut.bone.as_ptr() as usize,
        all as u32,
        0,
    );
    let at = mine.as_ptr().cast::<usize>().read_unaligned();
    if !plausible(at) || mine[2] != all as u32 || mine[3] == u32::MAX {
        return Err(2);
    }
    // The game's function writes past the cache: in order before what follows.
    fence();
    let end = |k: usize, to| together(&rd(at + 0x30 * (all - k)), to);
    let ends = [end(3, left), end(2, right), end(1, neck)];
    for (i, &side) in cut.side[..all - ENDS].iter().enumerate() {
        if side != 0 {
            let m = ends[end_of(side)];
            core::ptr::write_unaligned((at + 0x30 * i) as *mut [f32; 12], m);
        }
    }
    fence();
    Ok((at, mine[3], ends))
}

/// Which of the joints a bone is drawn together at.
fn end_of(side: u8) -> usize {
    match side {
        NECK => 2,
        RIGHT => 1,
        _ => 0,
    }
}

#[inline(always)]
fn fence() {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: orders this thread's writes, nothing else.
    unsafe {
        core::arch::x86_64::_mm_sfence()
    };
}

// --- The drawing -------------------------------------------------------------------------------------

/// Whether something of the player's drawn in this pass is ours to change: of the main picture, or of
/// any with [`IN_PLACE`]. For the log it is counted by the kind of pass.
unsafe fn ours(pass: usize) -> bool {
    if !plausible(pass) {
        return false;
    }
    let kind = rd::<u32>(pass);
    add(&KINDS[(kind as usize).min(127)]);
    of_the_picture(kind) || IN_PLACE.load(Ordering::Relaxed)
}

/// On for this draw handler, now?
fn on(handler: usize) -> Option<u64> {
    if handler == 0 || handler != HANDLER.load(Ordering::Acquire) {
        return None;
    }
    let now = viper_rt::sys::now_us();
    asked(now).then_some(now)
}

/// Whether the timer still asks for it.
fn asked(now: u64) -> bool {
    let at = ASKED.load(Ordering::Relaxed);
    at != 0 && now.saturating_sub(at) < ASKED_US
}

type Set = [usize; SET_SIZE / 8];

/// A set like `set` with the matrices of one arm (`copy`), of this frame and of the one before.
fn set_with(mut set: Set, now: &Made, before: &Made, copy: u32) -> Set {
    for (at, m) in [(SET_NOW, now), (SET_BEFORE, before)] {
        let skip = copy * m.each;
        set[at / 8] = m.to + 0x30 * skip as usize;
        set[at / 8 + 1] = m.each as usize | ((m.index + skip) as usize) << 32;
    }
    set
}

/// The last plan, if it leaves the head out of this person's picture.
fn without_head(handler: usize) -> Option<Draw> {
    drawn_by(PLAN.load(Ordering::Acquire)).filter(|d| d.headless && d.handler == handler)
}

/// Whether the head is surely left out of the main picture by its parts, so that its bone need not be
/// shrunk (and it is whole in shadows and mirrors). Else why not.
fn head_state(now: u64) -> Result<(), &'static str> {
    head_by(now).map(|_| ())
}

/// [`head_state`], with the plan it is left out by.
fn head_by(now: u64) -> Result<Draw, &'static str> {
    let handler = HANDLER.load(Ordering::Acquire);
    if handler == 0 || !asked(now) {
        return Err("the parts are not ours to leave out now");
    }
    if SHRINK.load(Ordering::Relaxed) {
        return Err("in a vehicle, getting in or out of one, or body_shown_way is matrices");
    }
    if IN_PLACE.load(Ordering::Relaxed) {
        return Err("the parts go by the game's own matrices (body_shown_way)");
    }
    if !SPLIT.load(Ordering::Relaxed) {
        return Err("the cloth and hair of one part cannot be left out");
    }
    if !WATCHED.load(Ordering::Relaxed) {
        return Err("what else can draw the character is not watched");
    }
    let Some(d) = without_head(handler) else {
        return Err("the parts of the head are not known");
    };
    if d.gear != [0; MAX_PARTS / 32] {
        if !d.apart {
            return Err("something is worn on it (glasses, a mask, a hat) that has bones of other parts too");
        }
        if WORN_BAD.load(Ordering::Relaxed) == d.id {
            return Err(
                "something is worn on it, and its own bones were shrunk but not its matrices",
            );
        }
    }
    if now.saturating_sub(LAST_MADE.load(Ordering::Relaxed)) >= FRESH_US {
        return Err("no matrices of ours lately");
    }
    if !readable(handler + DATA[0], 8) {
        return Err("the character's draw handler is gone");
    }
    // SAFETY: looked at just now; this person's draw handler as the timer found it.
    let data = unsafe { rd::<usize>(handler + DATA[0]) };
    if !d.data.contains(&data) || !d.data.contains(&DRAWN_DATA.load(Ordering::Relaxed)) {
        return Err("other clothes, not looked at yet");
    }
    if !crate::strands::at_it(handler, now) {
        return Err("its strands of hair are not seen to, or cannot be");
    }
    let since = SINCE.load(Ordering::Relaxed);
    if since == 0 || now.saturating_sub(since) < calm_us(DOUBTS.load(Ordering::Relaxed)) {
        return Err("something changed or was in doubt a moment ago");
    }
    if SEEN_AT.load(Ordering::Relaxed) < since {
        return Err("no part was seen drawn in the main picture since");
    }
    if !surely_cut(&d, since.max(now.saturating_sub(HEAD_SEEN_US))) {
        return Err("a part with some of the head in it was not seen cut");
    }
    Ok(d)
}

/// How long nothing may be in doubt: longer after each doubt, so that what goes on coming back does
/// not have the head come and go.
fn calm_us(doubts: u32) -> u64 {
    HEAD_CALM_US << doubts.min(5)
}

/// Whether every part drawn with some of the head in it was seen cut since then, by this plan: drawn
/// with our matrices, the head's bone gone in them. (What is only of the head is left out: of that
/// there is nothing to see.)
fn surely_cut(d: &Draw, since: u64) -> bool {
    (0..(d.parts as usize).min(MAX_PARTS))
        .filter(|&i| bit(&d.head, i) && bit(&d.shown, i))
        .all(|i| {
            CHECKS[i]
                .read()
                .is_some_and(|c| c.id == d.id && c.gone && c.us >= since)
        })
}

/// Something is not as it should be for the head to be whole anywhere: from now on its bone is shrunk,
/// until all is seen anew ([`head_state`]). Any thread.
fn doubt(why: usize, now: u64) {
    let last = SINCE.load(Ordering::Relaxed);
    if last == 0 {
        return;
    }
    SINCE.store(now.max(1), Ordering::Relaxed);
    // (One for all the parts of a frame.)
    if now.saturating_sub(last) > FRESH_US {
        add(&DOUBTS);
        add(&DOUBTED[why]);
    }
}

/// (The timer.) Something changed: nothing seen before counts.
fn anew(now: u64) {
    DOUBTS.store(0, Ordering::Relaxed);
    WORN_ROW.store(0, Ordering::Relaxed);
    SINCE.store(now.max(1), Ordering::Relaxed);
}

/// The player's drawing is by a plan of the hands alone.
static ALONE: AtomicBool = AtomicBool::new(false);

/// On a hook call: whether nothing but the hands is drawn of the player (else, where that is asked for, its
/// clothes did not let them be told apart).
pub fn hands_alone() -> bool {
    ALONE.load(Ordering::Relaxed)
}

/// The head's bone need not be shrunk.
pub fn head_out(now: u64) -> bool {
    head_state(now).is_ok()
}

/// For lead.rs, at every pose of the player (its skeleton, with `n` bones), when the head is not to be seen: what
/// is shrunk in place of the head's bone, which may be nothing. `None`: the head's bone.
pub fn head_now(skel: usize, n: u32, now: u64) -> Option<Worn> {
    let worn = head_by(now).ok().and_then(|d| {
        if d.gear == [0; MAX_PARTS / 32] {
            return Some(Worn::NOTHING);
        }
        WORN.read()
            .filter(|w| (w.id, w.skel, w.n) == (d.id, skel, n))
    });
    if worn.is_some_and(|w| w.any()) {
        add(&WORN_ROW);
    } else {
        WORN_ROW.store(0, Ordering::Relaxed);
    }
    worn
}

/// What is done with one part. All parts of a frame alike: if its matrices were not made, each is
/// drawn whole; if they were, none is but what has nothing to cut, and one that cannot surely be cut
/// is left out. (The head's are left out either way: [`head_out`] had the head posed whole.) (On the
/// stack of every part drawn: nothing is boxed.)
#[allow(clippy::large_enum_variant)]
enum Part {
    /// As the game would.
    Whole,
    /// Not at all.
    Out,
    /// With these matrices: a set like the game's, once or for each arm.
    Ours([Set; 2], usize, Made),
}

/// What becomes of part `i` in a frame whose matrices were made by this plan; `many`: how many the
/// game has given it. `Some(true)`: it is cut; `Some(false)`: as it is; `None`: left out.
fn becomes(draw: &Draw, i: u32, many: u32, mine: &Made) -> Option<bool> {
    if i >= draw.parts || !bit(&draw.shown, i as usize) {
        return None;
    }
    if bit(&draw.whole, i as usize) {
        return Some(false);
    }
    (many != 0 && many <= mine.each && mine.copies != 0).then_some(true)
}

unsafe fn part(i: u32, handler: usize, pass: usize, set: usize, data: usize) -> Part {
    add(&ASKS[0][0]);
    let Some(now) = on(handler) else {
        return Part::Whole;
    };
    add(&ASKS[0][1]);
    let worn = GEAR
        .get(i as usize / 32)
        .is_some_and(|w| w.load(Ordering::Relaxed) & (1 << (i % 32)) != 0);
    if worn && plausible(pass) {
        add(&GEAR_KINDS[(rd::<u32>(pass) as usize).min(127)]);
    }
    if !ours(pass) {
        add(&OTHERS);
        return Part::Whole;
    }
    let picture = of_the_picture(rd(pass));
    if picture {
        DRAWN_DATA.store(data, Ordering::Relaxed);
        crate::bodydata::drawn(now);
    }
    // The frame's own matrices, and the plan they were made by, or all of it is drawn whole: these
    // are the same for every part of it (never the jacket gone and the arm in its place).
    let by = plausible(set)
        .then(|| made(rd(set + SET_NOW), now))
        .flatten()
        .and_then(|m| Some((m, drawn_by(m.id)?)))
        .filter(|(_, d)| d.handler == handler && d.data.contains(&data));
    let Some((mine, draw)) = by else {
        // (But never the inside of the head before the eyes.)
        let head = picture
            && without_head(handler)
                .is_some_and(|d| d.data.contains(&data) && i < d.parts && bit(&d.head, i as usize));
        if head {
            doubt(BARE, now);
        }
        add(if head { &HEADS } else { &WHOLE });
        return if head { Part::Out } else { Part::Whole };
    };
    if picture {
        add(&SEEN);
        if draw.headless {
            let last = SEEN_AT.swap(now, Ordering::Relaxed);
            if now.saturating_sub(last) > FRESH_US {
                doubt(GAP, now);
            }
        }
    }
    match becomes(&draw, i, rd(set + SET_NOW + 8), &mine) {
        None => {
            let wanted = i < draw.parts && bit(&draw.shown, i as usize);
            add(if wanted { &UNSURE } else { &LEFT_OUT });
            return Part::Out;
        }
        Some(false) => {
            add(&AS_IS);
            return Part::Whole;
        }
        Some(true) => {}
    }
    // (With none of ours by the same plan for the frame before, this one's: it is drawn as if still.)
    let before = made(rd(set + SET_BEFORE), now)
        .filter(|b| b.id == mine.id)
        .unwrap_or(mine);
    let game: Set = rd(set);
    add(&DRAWN);
    if ready(data, i) {
        add(&PASSED_OVER);
    }
    Part::Ours(
        [0, 1].map(|copy| set_with(game, &mine, &before, copy)),
        mine.copies.min(2) as usize,
        mine,
    )
}

/// Whether the game has this part's vertices worked out beforehand ([`READY`]).
unsafe fn ready(data: usize, i: u32) -> bool {
    let owns = rd::<usize>(data + OWNS);
    plausible(owns) && rd::<usize>(owns + OWN * i as usize + READY) != 0
}

/// A set of ours on the stack, for one draw: the game is given its address, and [`takes_detour`] marks
/// it when the game takes its matrices.
#[repr(C)]
struct Given {
    set: Set,
    mark: usize,
    taken: AtomicUsize,
}
const GIVEN_MARK: usize = u64::from_le_bytes(*b"VRGIVEN\0") as usize;
const _: () = assert!(core::mem::offset_of!(Given, mark) == SET_SIZE);
/// How far up the stack from there it can be (the function between takes 0x148).
const GIVEN_MOST: usize = 0x1000;

/// Whether the set a function at `here` on the stack was given is one of ours.
///
/// # Safety
/// `here` is a place on this thread's stack.
unsafe fn is_given(set: usize, here: usize) -> bool {
    // (That near above it is this thread's stack too: what is there can be read.)
    set > here
        && set - here < GIVEN_MOST
        && set & 7 == 0
        && rd::<usize>(set + SET_SIZE) == GIVEN_MARK
}

unsafe extern "system" fn takes_detour(set: usize, i: usize, detail: usize) -> usize {
    let original = TAKES.original();
    if original == 0 {
        return 0;
    }
    if is_given(set, stack_here()) {
        // (On this thread's stack, below which this call is.)
        (*(set as *const Given)).taken.store(1, Ordering::Relaxed);
    }
    let f: unsafe extern "system" fn(usize, usize, usize) -> usize = core::mem::transmute(original);
    f(set, i, detail)
}

/// The turn of part `i` to be looked at: once each [`CHECK_US`], for one thread. What it was before.
fn due(i: u32, now: u64) -> Option<u64> {
    let at = CHECKED.get(i as usize)?;
    let last = at.load(Ordering::Relaxed);
    (now.saturating_sub(last) >= CHECK_US
        && at
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok())
    .then_some(last)
}

/// Just after part `i` was drawn and the game took `mine` for it (the first copy of them): whether the
/// bone that is not to be seen is gone in them. Noted once each [`CHECK_US`].
unsafe fn look(i: u32, pass: usize, data: usize, mine: &Made, now: u64) {
    if due(i, now).is_none() {
        return;
    }
    let Some(w) = WITNESS.read().filter(|w| w.id == mine.id) else {
        return;
    };
    let (at, bone) = (w.at[i as usize], w.bone[i as usize]);
    if bone == NONE {
        return;
    }
    let gone =
        u32::from(at) < mine.each && in_a_point(&rd::<[f32; 12]>(mine.to + 0x30 * usize::from(at)));
    CHECKS[i as usize].write(Check {
        id: mine.id,
        us: now,
        kind: rd(pass),
        bone,
        gone,
        ready: ready(data, i),
    });
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn part_detour(
    i: u32,
    handler: usize,
    pass: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    set: usize,
    data: usize,
    a9: usize,
    a10: usize,
    a11: usize,
    a12: usize,
    a13: usize,
    a14: usize,
    a15: usize,
) -> usize {
    type F = unsafe extern "system" fn(
        u32,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
    ) -> usize;
    let original = PART.original();
    if original == 0 {
        return 0;
    }
    let f: F = core::mem::transmute(original);
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    // (A part that is cut is drawn by the matrices it is given: [`BY_MATRICES`].)
    let r = match part(i, handler, pass, set, data) {
        Part::Out => 0,
        Part::Whole => f(
            i, handler, pass, a4, a5, a6, set, data, a9, a10, a11, a12, a13, a14, a15,
        ),
        Part::Ours(ours, n, mine) => {
            let mut r = 0;
            let now = viper_rt::sys::now_us();
            let nothing = rd::<u32>(pass) == AHEAD;
            for (copy, set) in ours.iter().take(n).enumerate() {
                let given = Given {
                    set: *set,
                    mark: GIVEN_MARK,
                    taken: AtomicUsize::new(0),
                };
                r = f(
                    i,
                    handler,
                    pass,
                    a4,
                    a5,
                    a6,
                    core::hint::black_box(&given) as *const Given as usize,
                    data,
                    a9,
                    a10,
                    a11,
                    a12,
                    BY_MATRICES,
                    a14,
                    a15,
                );
                if copy != 0 || nothing {
                    continue;
                }
                if given.taken.load(Ordering::Relaxed) != 0 {
                    look(i, pass, data, &mine, now);
                } else {
                    add(&MISSED[i as usize]);
                }
            }
            r
        }
    };
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    r
}

/// What has shapes of its own, in one call for the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cloth {
    /// As the game would.
    All,
    /// Not at all.
    Nothing,
    /// But that of these parts.
    But(Bits),
}

/// Of the parts in `has` only what is of a part drawn whole stays: none of it hangs where the rest is
/// gone. `split`: it can be told apart by part.
fn cloth_by(has: &Bits, d: &Draw, split: bool) -> Cloth {
    if !d.cloth {
        return Cloth::Nothing;
    }
    let out: Bits = core::array::from_fn(|w| has[w] & !(d.shown[w] & d.whole[w]));
    match out.iter().any(|&w| w != 0) {
        false => Cloth::All,
        true if split => Cloth::But(out),
        true => Cloth::Nothing,
    }
}

unsafe fn cloth(handler: usize, pass: usize, now: u64) -> Cloth {
    if !ours(pass) {
        return Cloth::All;
    }
    let split = SPLIT.load(Ordering::Relaxed);
    let by = SETS
        .iter()
        .find_map(|s| made(rd(handler + s + SET_NOW), now).and_then(|m| drawn_by(m.id)))
        .filter(|d| d.handler == handler);
    let Some(d) = by else {
        // (As the parts: the head's alone.)
        return match without_head(handler) {
            Some(d) if split && of_the_picture(rd(pass)) => Cloth::But(d.head),
            _ => Cloth::All,
        };
    };
    if rd::<usize>(handler + DATA[0]) != d.data[0] {
        crate::bodydata::cloth_left_out();
        return Cloth::Nothing;
    }
    cloth_by(&rd(d.data[0] + CLOTHS_OF), &d, split)
}

/// A call from `at` on this thread's stack is not to draw the cloth of the parts in `out`.
/// `None`: too many at once.
fn enter(at: usize, out: &Bits) -> Option<&'static Inside> {
    let free = INSIDE.iter().find(|s| {
        s.at.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
    })?;
    for (w, o) in free.out.iter().zip(out) {
        w.store(*o, Ordering::Relaxed);
    }
    free.at.store(at, Ordering::Release);
    Some(free)
}

/// Whether the cloth of part `i` is kept out of the call this is in (`here`: a place on the stack).
fn kept_out(here: usize, i: u32) -> bool {
    (i as usize) < MAX_PARTS
        && INSIDE.iter().any(|s| {
            let at = s.at.load(Ordering::Acquire);
            at > here
                && at - here < INSIDE_MOST
                && s.out[i as usize / 32].load(Ordering::Relaxed) & (1 << (i % 32)) != 0
        })
}

/// A place on this thread's stack, now.
#[inline(always)]
fn stack_here() -> usize {
    let here = 0u8;
    core::hint::black_box(&here) as *const u8 as usize
}

unsafe extern "system" fn loose_detour(list: usize, i: u32, of: usize) -> usize {
    let original = LOOSE.original();
    if original == 0 {
        return 0;
    }
    if kept_out(stack_here(), i) {
        add(&PIECES);
        return 0;
    }
    let f: unsafe extern "system" fn(usize, u32, usize) -> usize = core::mem::transmute(original);
    f(list, i, of)
}

unsafe extern "system" fn strands_detour(i: u32, pass: usize, of: usize) -> usize {
    let original = STRANDS.original();
    if original == 0 {
        return 0;
    }
    if kept_out(stack_here(), i) {
        add(&PIECES);
        return 0;
    }
    let f: unsafe extern "system" fn(u32, usize, usize) -> usize = core::mem::transmute(original);
    f(i, pass, of)
}

unsafe extern "system" fn cloth_detour(
    flag: u32,
    pass: usize,
    handler: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
) -> usize {
    let original = CLOTH.original();
    if original == 0 {
        return 0;
    }
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    // (Only with the frame's parts left out too.)
    add(&ASKS[1][0]);
    let what = on(handler).map_or(Cloth::All, |now| {
        add(&ASKS[1][1]);
        cloth(handler, pass, now)
    });
    // (Below this place on the stack is all that the call does.)
    let inside = match what {
        Cloth::But(out) => enter(stack_here(), &out),
        _ => None,
    };
    let r = if what == Cloth::Nothing || (inside.is_none() && what != Cloth::All) {
        add(&CLOTHS);
        0
    } else {
        let f: unsafe extern "system" fn(u32, usize, usize, usize, usize, usize, usize) -> usize =
            core::mem::transmute(original);
        f(flag, pass, handler, a4, a5, a6, a7)
    };
    if let Some(s) = inside {
        s.at.store(0, Ordering::Release);
    }
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    r
}

/// Whether a person is drawn with all its parts in one, alone or beside the parts (image +0x35B47A5,
/// +0x35B494D, +0x35B4C09): too far for the parts (`detail`), by its flags, or on its way from the one
/// to the other; `many`: how many such meshes it has.
fn all_in_one(detail: u32, flags: u8, to_one: f32, many: i32) -> bool {
    many > 0 && (detail > 3 || flags & 1 != 0 || (to_one > 0.0 && to_one < 1.0))
}

/// The player drawn in this pass by a function that is not ours to change.
unsafe fn by_another(c: &[AtomicU32; 128], pass: usize, now: u64) {
    let kind = rd::<u32>(pass);
    add(&c[(kind as usize).min(127)]);
    if of_the_picture(kind) {
        doubt(ELSE, now);
    }
}

/// [`OTHER_RVA`]: seen, and drawn as ever.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn other_detour(
    handler: usize,
    pass: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
    a8: usize,
    a9: usize,
) -> usize {
    let original = OTHER.original();
    if original == 0 {
        return 0;
    }
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    if let Some(now) = on(handler).filter(|_| plausible(pass)) {
        by_another(&BY_OTHER, pass, now);
    }
    #[rustfmt::skip]
    let f: unsafe extern "system" fn(
        usize, usize, usize, usize, usize, usize, usize, usize, usize,
    ) -> usize = core::mem::transmute(original);
    let r = f(handler, pass, a3, a4, a5, a6, a7, a8, a9);
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    r
}

/// The player about to be drawn for a pass: whether with all its parts in one; counted for the probe;
/// and drawn as ever.
unsafe extern "system" fn whole_detour(
    handler: usize,
    pass: usize,
    a3: usize,
    a4: usize,
    a5: usize,
    a6: usize,
    a7: usize,
) -> usize {
    let original = WHOLE_DRAW.original();
    if original == 0 {
        return 0;
    }
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    if let Some(now) = on(handler).filter(|_| plausible(pass)) {
        let of_pass = (rd::<u8>(pass + PASS_DETAILS) & 0x1F).trailing_zeros();
        let of_set = u32::from(rd::<u8>(handler + SETS[0] + SET_DETAIL));
        let detail = of_pass.max(of_set);
        if now < PROBE.load(Ordering::Relaxed) {
            add(&PROBED[(rd::<u32>(pass) as usize).min(127)]);
            if detail > 3 {
                add(&PROBED_FAR);
            }
        }
        let data = rd::<usize>(handler + DATA[0]);
        if plausible(data)
            && all_in_one(
                detail,
                rd(data + DATA_FLAGS),
                rd(data + TO_ONE),
                rd(data + MERGED),
            )
        {
            by_another(&IN_ONE, pass, now);
        }
    }
    let f: unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize) -> usize =
        core::mem::transmute(original);
    let r = f(handler, pass, a3, a4, a5, a6, a7);
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    r
}

// --- The timer ---------------------------------------------------------------------------------------

/// What the timer remembers between its runs.
pub struct State {
    /// What was last looked at: the draw handler, its data, the lists, the items, the skeleton.
    key: u64,
    /// How much, and whether without the head.
    mode: Option<(Mode, bool)>,
    used: [u32; 4],
    sum: u64,
    /// The parts' own bones, and which are hidden ([`sum_of_parts`]), and the mode the plan was made for (not
    /// always the one asked for).
    parts: u64,
    made: Mode,
    /// The number of the last plan.
    id: u32,
    looked: u64,
    /// The last thing that kept it from working, told once.
    said: String,
    /// How often, and when, it has told what was done ([`note`]).
    told: u32,
    told_us: u64,
    lines: u32,
    /// Plans told: apart from the other lines, which had used up theirs when the clothes changed (run 65).
    plans: u32,
    /// Since when (the count of frames) a part is waited for, and whether one has been seen.
    trial: Option<u32>,
    proven: bool,
    /// The probe's setting when last looked at, and whether it has yet to tell.
    probe: bool,
    probing: bool,
    /// The checks: the parts that are cut, when the plan was made, when they were last looked at, and
    /// what was told of them.
    cut: Vec<u16>,
    planned_us: u64,
    looks_us: u64,
    looks: String,
    /// The head: when it was last asked for by its parts; how it goes now and since when; what was
    /// told of that.
    head_us: u64,
    head: Option<Result<(), &'static str>>,
    head_since: u64,
    head_told: Option<Result<(), &'static str>>,
    /// What must stay the same for what was seen of the head to count: the draw handler, its render
    /// data, the plan, whether the bone is shrunk all the same (`None`: nothing counts).
    stretch: Option<(usize, usize, u32, bool)>,
    /// The plan is of the hands alone ([`ALONE`] while it is drawn by).
    alone: bool,
    /// What is worn on the head, in words (none: nothing), and since when; what was told of it, whether its
    /// passes are yet to be told, and how many lines there were.
    gear: String,
    gear_us: u64,
    gear_told: String,
    gear_waits: bool,
    /// What was seen of its matrices is yet to be told.
    gear_unseen: bool,
    gear_lines: u32,
}

impl State {
    pub const fn new() -> State {
        State {
            key: 0,
            mode: None,
            used: [0; 4],
            sum: 0,
            parts: 0,
            made: Mode::Full,
            id: 0,
            looked: 0,
            said: String::new(),
            told: 0,
            told_us: 0,
            lines: 0,
            plans: 0,
            trial: None,
            proven: false,
            probe: false,
            probing: false,
            cut: Vec::new(),
            planned_us: 0,
            looks_us: 0,
            looks: String::new(),
            head_us: 0,
            head: None,
            head_since: 0,
            head_told: None,
            stretch: None,
            alone: false,
            gear: String::new(),
            gear_us: 0,
            gear_told: String::new(),
            gear_waits: false,
            gear_unseen: false,
            gear_lines: 0,
        }
    }
}

/// It cannot be done now: the body is drawn whole. Told once for each reason.
fn refuse(st: &mut State, now: u64, why: &str) -> Option<String> {
    ALONE.store(false, Ordering::Relaxed);
    HANDLER.store(0, Ordering::Release);
    (st.key, st.looked, st.stretch) = (0, now, None);
    if st.said == why || st.lines >= LINES {
        return None;
    }
    st.said = why.into();
    st.lines += 1;
    Some(format!("the body is drawn whole: {why}"))
}

/// How it is done ([`WAY_AUTO`] ...).
pub fn set_way(way: u8) {
    WAY.store(way.min(WAY_MATRICES), Ordering::Relaxed);
}

/// (`body_shown_probe`) Whether the probe is asked for.
pub fn set_probe(on: bool) {
    PROBE_ON.store(on, Ordering::Relaxed);
}

/// Whether the game's own matrices are to be cut: `frames` made so far, `handled` parts seen in the main
/// picture.
fn way_now(st: &mut State, way: u8, frames: u32, handled: u32) -> bool {
    st.proven |= handled != 0;
    let since = *st.trial.get_or_insert(frames);
    match way {
        WAY_PARTS => false,
        WAY_MATRICES => true,
        _ => !st.proven && frames.wrapping_sub(since) >= TRIAL,
    }
}

/// The probe (`body_shown_probe`): each time it goes on, ten seconds of counting, then a line.
unsafe fn probe(st: &mut State, now: u64) -> Option<String> {
    let until = PROBE.load(Ordering::Relaxed);
    if st.probing {
        if now < until {
            return None;
        }
        st.probing = false;
        PROBE.store(0, Ordering::Relaxed);
        let n = |c: &AtomicU32| c.load(Ordering::Relaxed);
        let mut s = String::from("probe, the player drawn in 10 s, by kind of pass:");
        s.push_str(&by_kind(&PROBED));
        s.push_str(&format!("; too far for parts: {}", n(&PROBED_FAR)));
        return Some(s);
    }
    let wanted = PROBE_ON.load(Ordering::Relaxed);
    if wanted == st.probe {
        return None;
    }
    st.probe = wanted;
    if !wanted {
        return None;
    }
    if !WHOLE_DRAW.installed() {
        if let Err(e) = WHOLE_DRAW.install(whole_detour as *const () as usize) {
            return Some(format!("probe: NOT in: {e}"));
        }
    }
    for c in PROBED.iter().chain([&PROBED_FAR]) {
        c.store(0, Ordering::Relaxed);
    }
    st.probing = true;
    PROBE.store(now + PROBE_US, Ordering::Relaxed);
    Some("probe: counting for 10 s".into())
}

/// What was found of part `i` (`None`: no draw of it told anything yet).
fn told_of(i: u16, c: Option<&Check>) -> String {
    let Some(c) = c else {
        let asked = MISSED
            .get(usize::from(i))
            .is_some_and(|m| m.load(Ordering::Relaxed) != 0);
        return format!(
            "; part {i} not told apart{}",
            if asked { " (never drawn)" } else { "" }
        );
    };
    format!(
        "; part {i} drawn with our matrices, bone {} {}{}",
        c.bone,
        if c.gone { "gone" } else { "STILL THERE" },
        if c.ready {
            " (made beforehand too: passed over)"
        } else {
            ""
        }
    )
}

/// What the draws of the parts that are cut were really given: once, and when it changes.
fn looks(st: &mut State, now: u64) -> Option<String> {
    if st.cut.is_empty() || now.saturating_sub(st.looks_us) < CHECK_US {
        return None;
    }
    st.looks_us = now;
    let found = |i: u16| CHECKS[usize::from(i)].read().filter(|c| c.id == st.id);
    if st.cut.iter().any(|&i| found(i).is_none())
        && now.saturating_sub(st.planned_us) < CHECK_WAIT_US
    {
        return None;
    }
    let mut line = String::from("cut");
    for &i in &st.cut {
        line.push_str(&told_of(i, found(i).as_ref()));
    }
    if line == st.looks || st.lines >= LINES {
        return None;
    }
    st.looks.clone_from(&line);
    st.lines += 1;
    Some(line)
}

/// How the head goes: once it has held for a moment, and when it changes.
fn head_line(st: &mut State, now: u64) -> Option<String> {
    let is = head_state(now);
    if st.head != Some(is) {
        (st.head, st.head_since) = (Some(is), now);
    }
    if st.head_told == Some(is)
        || now.saturating_sub(st.head_since) < HEAD_TOLD_US
        || st.lines >= LINES
    {
        return None;
    }
    st.head_told = Some(is);
    st.lines += 1;
    Some(match is {
        Ok(()) => String::from("the head: left out of your own view by its parts, whole elsewhere"),
        Err(why) => format!("the head: its bone is shrunk, so it is gone everywhere: {why}"),
    })
}

/// Whether what is worn on the head was seen to go by its own bones: after [`WORN_FRAMES`] frames (`due`) that should
/// have them shrunk, or at once if they were not. (Not a time after it was put on: in practice runs 13 to 18 that
/// was told in the vehicle they begin in, where the head's own bone is shrunk and there is nothing to look at.)
fn seen_gone(due: u32, looks: u32, stays: u32) -> Option<String> {
    if due < WORN_FRAMES && stays == 0 {
        return None;
    }
    let found = match (looks, stays) {
        (0, _) => "NEVER looked at, so that it is gone is not checked",
        (_, 0) => "shrunk each time",
        _ => "NOT shrunk: the head's bone is, until what is worn is looked at anew",
    };
    Some(format!(
        "worn on the head: its own bones shrunk in {due} frames, its matrices looked at {looks} times, not shrunk {stays} times: {found}"
    ))
}

/// What is worn on the head: when it changes, and a while later in which passes its drawing was asked for, and
/// whether it was seen to go. (Its place in the list is the plan's, so what is counted is of the same thing.)
fn gear_line(st: &mut State, now: u64) -> Option<String> {
    if st.gear_lines >= GEAR_LINES {
        return None;
    }
    if st.gear != st.gear_told {
        st.gear_told.clone_from(&st.gear);
        st.gear_waits = !st.gear.is_empty();
        st.gear_unseen = st.gear_waits;
        st.gear_lines += 1;
        return Some(if st.gear.is_empty() {
            "worn on the head: nothing any more".into()
        } else {
            format!("worn on the head:{}", st.gear)
        });
    }
    if st.gear_unseen {
        let n = |c: &AtomicU32| c.load(Ordering::Relaxed);
        let seen = seen_gone(n(&WORN_DUE), n(&WORN_LOOKS), n(&WORN_STAYS));
        if seen.is_some() {
            st.gear_unseen = false;
            st.gear_lines += 1;
            return seen;
        }
    }
    if !st.gear_waits || now.saturating_sub(st.gear_us) < GEAR_US {
        return None;
    }
    st.gear_waits = false;
    st.gear_lines += 1;
    Some(format!(
        "worn on the head:{}: asked for since, by kind of pass (* the main picture, left out there):{}; you, in all, past the drawing of the parts: all in one:{}, one by one:{}",
        st.gear,
        by_kind(&GEAR_KINDS),
        by_kind(&IN_ONE),
        by_kind(&BY_OTHER)
    ))
}

/// For the log: what was counted by the kind of pass, those of the main picture with a star.
fn by_kind(c: &[AtomicU32; 128]) -> String {
    let mut s = String::new();
    for (k, c) in c.iter().enumerate() {
        let n = c.load(Ordering::Relaxed);
        if n != 0 {
            let star = if of_the_picture(k as u32) { "*" } else { "" };
            s.push_str(&format!(" {k:#x}{star}:{n}"));
        }
    }
    s
}

/// The body whole again, and its hair, from the next thing drawn on. Any thread.
pub fn off() {
    rest();
    crate::strands::off();
}

/// The parts alone (the hair has its own say, strands.rs).
fn rest() {
    ALONE.store(false, Ordering::Relaxed);
    HANDLER.store(0, Ordering::Release);
    ASKED.store(0, Ordering::Relaxed);
    WORN_ROW.store(0, Ordering::Relaxed);
}

/// The person's draw handler and the render data it is drawn with, if it is as known.
unsafe fn worn(ped: usize) -> Result<(usize, usize), String> {
    if !plausible(ped) || !readable(ped + DRAWABLE, 8) {
        return Err("no character".into());
    }
    let handler = rd::<usize>(ped + DRAWABLE);
    if !plausible(handler) || !readable(handler, 8) || !readable(handler + SETS[1], SET_SIZE) {
        return Err("the character has no draw handler".into());
    }
    let table = rd::<usize>(handler).wrapping_sub(viper_rt::hooks::game_base());
    if table != HANDLER_TABLE {
        return Err(format!(
            "the character's draw handler is of another kind (+{table:#x})"
        ));
    }
    let data = rd::<usize>(handler + DATA[0]);
    if !plausible(data) || !readable(data, STRANDS_OF + 8) {
        return Err("the character has no render data yet".into());
    }
    Ok((handler, data))
}

/// Each component's bones (at any level of detail, each once), every matrix's bone, and how many of
/// those each level of detail uses.
type Dressing = (Vec<Vec<u16>>, Vec<u16>, [u32; 4]);

/// The dressing in the render data.
unsafe fn dressing(data: usize) -> Result<Dressing, String> {
    let count = rd::<u32>(data + COUNT) as usize;
    let used: [u32; 4] = rd(data + USED);
    let all = used.iter().copied().max().unwrap_or(0) as usize;
    let (of, list) = (rd::<usize>(data + BONES_OF), rd::<usize>(data + BONES));
    if count == 0 || count > MAX_PARTS || all == 0 || all > MAX_LIST {
        return Err(format!("{count} parts and {all} matrices are not read"));
    }
    if !plausible(of)
        || !plausible(list)
        || !readable(of, 4 * 16 * count)
        || !readable(list, 2 * all)
    {
        return Err("the parts' lists cannot be read".into());
    }
    let list: Vec<u16> = (0..all).map(|i| rd(list + 2 * i)).collect();
    let mut parts = Vec::with_capacity(count);
    for i in 0..count {
        let mut bones: Vec<u16> = Vec::new();
        for detail in 0..4 {
            let at = rd::<usize>(of + 16 * (4 * i + detail) + 8);
            if at == 0 {
                continue;
            }
            if !plausible(at) || !readable(at, 2) {
                return Err(format!("the bones of part {i} cannot be read"));
            }
            let n = usize::from(rd::<u16>(at));
            if n > BONES_MOST || !readable(at, 2 + 2 * n) {
                return Err(format!("the {n} bones of part {i} cannot be read"));
            }
            bones.extend((1..=n).map(|k| rd::<u16>(at + 2 * k)));
        }
        bones.sort_unstable();
        bones.dedup();
        parts.push(bones);
    }
    all_there(&parts, &list)?;
    Ok((parts, list, used))
}

/// Every bone of every part has its matrix: else these are not the lists they are taken for.
fn all_there(parts: &[Vec<u16>], list: &[u16]) -> Result<(), String> {
    let mut known = list.to_vec();
    known.sort_unstable();
    for (i, bones) in parts.iter().enumerate() {
        if let Some(b) = bones.iter().find(|b| known.binary_search(b).is_err()) {
            return Err(format!("bone {b} of part {i} has no matrix"));
        }
    }
    Ok(())
}

/// A bone whose parent and place are not known.
const UNTOLD: (i32, f32) = (-1, -1.0);

/// The three farthest, the farthest first.
fn farthest(mut of: Vec<(u16, i32, f32)>) -> Vec<(u16, i32, f32)> {
    of.sort_by(|a, b| b.2.total_cmp(&a.2));
    of.truncate(3);
    of
}

unsafe fn items(data: usize, count: usize) -> Vec<u32> {
    let at = rd::<usize>(data + RECORDS);
    if !plausible(at) || !readable(at, RECORD * count) {
        return vec![0; count];
    }
    (0..count).map(|i| rd(at + RECORD * i + ITEM)).collect()
}

/// The components worn on the head, one bit each: with a bone of it and none of an arm or a leg (a shirt's collar
/// or hood has those as well), and none of the head's own ([`OWN_HEAD`]). `names`: each one's item (not read: 0,
/// so worn).
fn on_the_head(parts: &[Vec<u16>], kind: &[u8], names: &[u32]) -> Bits {
    let of = |b: u16| kind.get(usize::from(b)).copied().unwrap_or(0);
    let mut worn = [0; MAX_PARTS / 32];
    for (i, bones) in parts.iter().enumerate().take(MAX_PARTS) {
        let head = bones.iter().any(|&b| of(b) & HEAD != 0);
        let limb = bones
            .iter()
            .any(|&b| of(b) & (ARM | FORE | HAND | FINGER | LEG) != 0);
        let own = names.get(i).is_some_and(|n| OWN_HEAD.contains(n));
        worn[i / 32] |= u32::from(head && !limb && !own) << (i % 32);
    }
    worn
}

/// The bones of those components by their number in the skeleton's poses (`poses`: each bone's; `of`: what each pose
/// is), if all are the head's and no other component is drawn by any of them, nor is it `put`, the one the head
/// hangs at. (By the poses, not the bones: one that is not there in this detail has another's.)
fn of_its_own(
    worn: &Bits,
    parts: &[Vec<u16>],
    poses: &[u16],
    of: &[u8],
    put: Option<u16>,
) -> Option<Worn> {
    let pose = |b: &u16| poses.get(usize::from(*b)).copied().unwrap_or(NONE);
    let of_parts = |gear: bool| {
        let those = parts.iter().enumerate();
        those
            .filter(move |&(i, _)| (i < MAX_PARTS && bit(worn, i)) == gear)
            .flat_map(|(_, p)| p.iter().map(pose))
    };
    let (mut its, mut others) = (Worn::NOTHING, Worn::NOTHING);
    for p in of_parts(false).filter(|&p| p != NONE).chain(put) {
        others = others.with(p);
    }
    let mut many = 0;
    for p in of_parts(true) {
        let head = of.get(usize::from(p)).is_some_and(|k| k & HEAD != 0);
        if !head || usize::from(p) >= MAX_POSES || others.has(u32::from(p)) {
            return None;
        }
        its = its.with(p);
        many += 1;
    }
    (1..=MAX_WORN).contains(&many).then_some(its)
}

/// For the log: each of those with its item, its bones, and how many of these no other component has.
/// `apart`: which of the two ways is in force.
fn told_of_gear(worn: &Bits, parts: &[Vec<u16>], names: &[u32], apart: bool) -> String {
    let mut s = String::new();
    for (i, bones) in parts.iter().enumerate().take(MAX_PARTS) {
        if !bit(worn, i) {
            continue;
        }
        let alone = bones
            .iter()
            .filter(|&b| {
                let mut others = parts.iter().enumerate().filter(|&(k, _)| k != i);
                !others.any(|(_, p)| p.contains(b))
            })
            .count();
        let name = names.get(i).copied().unwrap_or(0);
        s.push_str(&format!(
            " part {i} {name:08x} ({} bones, {alone} of no other part)",
            bones.len()
        ));
    }
    if !s.is_empty() {
        s.push_str(if apart {
            ": its own bones alone are shrunk (the shadow and the mirrors keep the head, without it)"
        } else {
            ": the head's bone is shrunk for it (no head in the shadow and the mirrors)"
        });
    }
    s
}

/// For the log, if a sleeve is left out: what the game notes of each component, to find what tells a garment that
/// is not drawn by the matrices alone. The render data's words round its known masks ([`FOLLOWS`] to
/// [`STRANDS_OF`]: one bit a component), and of each component's record in [`OWNS`] which of its words are not
/// zero (one bit each).
unsafe fn marks_of(data: usize, count: usize, left_out: &[(usize, OnHand)]) -> String {
    const WORDS: core::ops::Range<usize> = 0x340 / 4..0x3C0 / 4;
    if left_out.is_empty() || !readable(data + 4 * WORDS.start, 4 * WORDS.len()) {
        return String::new();
    }
    let mut s = format!(" (the render data's words from {:#x}:", 4 * WORDS.start);
    for w in WORDS {
        s.push_str(&format!(" {:x}", rd::<u32>(data + 4 * w)));
    }
    let owns = rd::<usize>(data + OWNS);
    if plausible(owns) && readable(owns, OWN * count) {
        s.push_str("; each part's own:");
        for i in 0..count {
            let at = owns + OWN * i;
            let some = (0..OWN / 8).filter(|w| rd::<u64>(at + 8 * w) != 0);
            s.push_str(&format!(" {:x}", some.fold(0u32, |b, w| b | (1 << w))));
        }
    }
    s.push(')');
    s
}

/// A cheap look at whether anything changed since the plan was made.
unsafe fn key_of(ped: usize, handler: usize, data: usize, limbs: (usize, u32)) -> u64 {
    let words = [
        ped,
        handler,
        data,
        rd(handler + DATA[1]),
        rd(data + BONES_OF),
        rd(data + BONES),
        rd::<u32>(data + COUNT) as usize,
        rd::<u32>(data + USED) as usize,
        limbs.0,
        limbs.1 as usize,
    ];
    words.iter().fold(0xCBF2_9CE4_8422_2325, |h, &v| {
        (h ^ v as u64).wrapping_mul(0x100_0000_01B3)
    })
}

/// Of every bone by its number in the skeleton, which of the poses is its own ([`NONE`]: none).
unsafe fn poses_of(limbs: &Limbs) -> Result<Vec<u16>, String> {
    // The lists name a bone by its number in the skeleton, the arms by its pose's: the skeleton has
    // the one for the other (image +0x534DBA0 reads the same), after the poses.
    let skel = limbs.skel;
    let buf = rd::<usize>(skel + SKEL_BUFFER);
    let active = rd::<u32>(skel + SKEL_ACTIVE) as usize;
    let total = rd::<u32>(skel + SKEL_TOTAL) as usize;
    if active != limbs.kind.len() || total == 0 || total > 4096 || !plausible(buf) {
        return Err("the skeleton is not the one of the arms".into());
    }
    let poses = buf + (2 * active + 1) * POSE;
    if !readable(poses, 4 * total) {
        return Err("the skeleton's list of bones cannot be read".into());
    }
    let pose_of = |b: usize| {
        let p = rd::<u16>(poses + 2 * b);
        if p != NONE {
            return p;
        }
        // (A bone not there in this detail: the one that stands for it.)
        let other = usize::from(rd::<u16>(poses + 2 * (total + b)));
        if other < total {
            rd::<u16>(poses + 2 * other)
        } else {
            NONE
        }
    };
    Ok((0..total).map(pose_of).collect())
}

/// For the strands of hair (strands.rs): the person's draw handler, the render data as made and as
/// drawn, and a number that changes with whatever its dressing is told by.
///
/// # Safety
/// On the home thread; `ped` is the player's own character.
pub(crate) unsafe fn who(ped: usize) -> Result<(usize, [usize; 2], u64), String> {
    let (handler, data) = worn(ped)?;
    let skel = crate::pose::limbs_of().unwrap_or((0, 0));
    let drawn = rd::<usize>(handler + DATA[1]);
    Ok((handler, [data, drawn], key_of(ped, handler, data, skel)))
}

/// Of the components in this render data, one bit each: those with a bone of the head, and those of
/// which some is not drawn in this mode (`None`: all of it is).
///
/// # Safety
/// As [`who`], which gave `data`.
pub(crate) unsafe fn of_the_head(data: usize, mode: Option<Mode>) -> Result<[Bits; 2], String> {
    if !plausible(data) || !readable(data, STRANDS_OF + 8) {
        return Err("the character has no render data yet".into());
    }
    let (parts, _, _) = dressing(data)?;
    let limbs = crate::pose::limbs().ok_or("the arms are not known yet")?;
    if limbs.head.is_none() {
        return Err("which bones are the head's is not known".into());
    }
    let kind: Vec<u8> = poses_of(&limbs)?
        .iter()
        .map(|&p| limbs.kind.get(usize::from(p)).copied().unwrap_or(0))
        .collect();
    Ok(head_and_rest(&parts, &kind, mode))
}

/// [`of_the_head`], by the parts' bones and what each bone is. (Whether the head itself goes is not
/// this mode's to say here: the second leaves it out of account.)
fn head_and_rest(parts: &[Vec<u16>], kind: &[u8], mode: Option<Mode>) -> [Bits; 2] {
    let of = |b: u16| kind.get(usize::from(b)).copied().unwrap_or(0);
    let mut told = [[0; MAX_PARTS / 32]; 2];
    for (i, bones) in parts.iter().enumerate().take(MAX_PARTS) {
        let head = bones.iter().any(|&b| of(b) & HEAD != 0);
        let goes = mode.is_some_and(|m| {
            // (With less than the trunk no cloth or hair is drawn at all: it hangs in the air.)
            !m.once() || bones.iter().any(|&b| !m.keeps(of(b) & !HEAD))
        });
        for (bits, yes) in told.iter_mut().zip([head, goes]) {
            bits[i / 32] |= u32::from(yes) << (i % 32);
        }
    }
    told
}

/// Tells the parts of what the player wears and gives them to the drawing. The text: what was found.
unsafe fn learn(
    st: &mut State,
    handler: usize,
    data: usize,
    limbs: &Limbs,
    mode: Mode,
) -> Result<String, String> {
    let (parts, list, used) = dressing(data)?;
    let poses_of = poses_of(limbs)?;
    let total = poses_of.len();
    let kind: Vec<u8> = poses_of
        .iter()
        .map(|&p| limbs.kind.get(usize::from(p)).copied().unwrap_or(0))
        .collect();
    let at = match mode {
        Mode::Hands => limbs.hand,
        Mode::Forearms => limbs.fore,
        Mode::Arms => limbs.upper,
        Mode::Torso => limbs
            .thigh
            .ok_or("which bones are the legs' is not known")?,
        Mode::Full => {
            [limbs
                .head
                .ok_or("which bones are the head's is not known")?; 2]
        }
    };
    let mut ends = [0u16; ENDS];
    for (e, a) in ends
        .iter_mut()
        .zip([at[0], at[1], limbs.head.unwrap_or(at[0])])
    {
        *e = poses_of
            .iter()
            .position(|&p| p == a)
            .ok_or("the joints are not in the skeleton's list")? as u16;
    }
    let mut p = plan(&parts, &list, &kind, mode)?;
    let hidden: Bits = rd(data + HIDDEN_OF);
    let mut of_sleeves = String::new();
    if !mode.once() {
        let past = past_the_knuckles(&limbs.kind, &limbs.from);
        let past: Vec<bool> = poses_of
            .iter()
            .map(|&q| past.get(usize::from(q)) == Some(&true))
            .collect();
        let mut cut = core::array::from_fn(|w| p.shown[w] & !p.whole[w]);
        if mode != Mode::Hands {
            cut = trunk_sleeves(&parts, &kind, &cut);
        }
        let (out, told) = sleeves(&parts, &kind, &past, &cut, &hidden);
        p.shown.iter_mut().zip(out).for_each(|(s, o)| *s &= !o);
        of_sleeves = told_of_sleeves(&told) + &marks_of(data, parts.len(), &told) + "; ";
    }

    let names = items(data, parts.len());
    let gear = on_the_head(&parts, &kind, &names);
    let apart = of_its_own(&gear, &parts, &poses_of, &limbs.kind, limbs.head);

    // The other copy of the render data, if it is the same dressing.
    let other = rd::<usize>(handler + DATA[1]);
    let same = plausible(other)
        && other != data
        && readable(other, USED + 16)
        && dressing(other).is_ok_and(|(f, l, u)| f == parts && l == list && u == used);
    let other = if same { other } else { data };

    let n = p.bone.len() + ENDS;
    let id = st.id.wrapping_add(1).max(1);
    let mut seen = Witness { id, ..NO_WITNESS };
    let cut: Vec<u16> = (0..parts.len())
        .filter(|&i| bit(&p.shown, i) && !bit(&p.whole, i))
        .map(|i| i as u16)
        .collect();
    for &i in &cut {
        let i = usize::from(i);
        if let Some((at, bone)) = witness(&parts[i], &list, &kind, mode) {
            (seen.at[i], seen.bone[i]) = (at, bone);
        }
    }
    // (First what the drawing asks for, then what makes the matrices by it: a frame made by this plan
    // finds the rest of it there.)
    DRAWS[id as usize & 1].write(Draw {
        id,
        handler,
        data: [data, other],
        parts: parts.len() as u32,
        shown: p.shown,
        whole: p.whole,
        cloth: mode.once(),
        headless: limbs.head.is_some(),
        head: p.head,
        gear,
        apart: apart.is_some(),
    });
    WORN.write(Worn {
        id,
        skel: limbs.skel,
        n: limbs.kind.len() as u32,
        ..apart.unwrap_or(Worn::NOTHING)
    });
    let sum = sum_of(list.iter().copied());
    let lists = [rd(data + BONES), rd(other + BONES)];
    let written = CUT.write(|cut| {
        (cut.id, cut.handler, cut.list, cut.used) = (id, handler, lists, used);
        (cut.sum, cut.n, cut.total) = (sum, n as u32, total as u32);
        cut.each = list.len() as u32;
        cut.bone[..n - ENDS].copy_from_slice(&p.bone);
        cut.bone[n - ENDS..n].copy_from_slice(&ends);
        cut.side[..n - ENDS].copy_from_slice(&p.side);
        cut.there[..p.there.len()].copy_from_slice(&p.there);
        cut.worn_n = 0;
        if let Some(w) = &apart {
            let of = |b: u16| poses_of.get(usize::from(b)).copied().unwrap_or(NONE);
            let its = (0u16..).zip(&list).filter(|&(_, &b)| w.has(of(b).into()));
            for (to, (i, _)) in cut.worn.iter_mut().zip(its) {
                *to = i;
                cut.worn_n += 1;
            }
        }
    });
    if !written {
        return Err("the last plan is still in use".into());
    }
    WITNESS.write(seen);
    for m in &MISSED {
        m.store(0, Ordering::Relaxed);
    }
    PLAN.store(id, Ordering::Release);
    for (to, w) in GEAR.iter().zip(gear) {
        to.store(w, Ordering::Relaxed);
    }
    let worn = told_of_gear(&gear, &parts, &names, apart.is_some());
    if worn != st.gear {
        for c in [&WORN_DUE, &WORN_LOOKS, &WORN_STAYS] {
            c.store(0, Ordering::Relaxed);
        }
        GEAR_KINDS
            .iter()
            .for_each(|c| c.store(0, Ordering::Relaxed));
        (st.gear, st.gear_us) = (worn, viper_rt::sys::now_us());
    }
    (st.id, st.used, st.sum) = (id, used, sum);
    st.made = mode;
    st.parts = sum_of_parts(&parts, &hidden, mode);
    st.cut = cut;

    // For the log: each part, by its item, with the bones it has of fingers, hands, forearms, upper
    // arms, legs, the head and the rest; of one that is cut, the bones that stay which are farthest from the wrist.
    let mut s = format!(
        "{}{}: {of_sleeves}{} parts, {} matrices ({} ours); loose cloth of parts {:#x}, strands {:#x}, hidden {:#x}, with another's vertices {:#x} (of part {}); each part's item and its bones of fingers/hands/forearms/upper arms/legs/head/the rest (of one cut: how many stay, and the three of them farthest from the wrist: bone<parent cm)",
        mode.name(),
        if limbs.head.is_some() {
            " without the head"
        } else {
            ""
        },
        parts.len(),
        list.len(),
        n,
        rd::<u64>(data + CLOTHS_OF),
        rd::<u64>(data + STRANDS_OF),
        rd::<u64>(data + HIDDEN_OF),
        rd::<u64>(data + FOLLOWS),
        rd::<i32>(data + FOLLOWED)
    );
    for (i, bones) in parts.iter().enumerate() {
        let mut c = [0u32; 7];
        for &b in bones {
            let k = kind.get(usize::from(b)).copied().unwrap_or(0);
            c[match k {
                k if k & FINGER != 0 => 0,
                k if k & HAND != 0 => 1,
                k if k & FORE != 0 => 2,
                k if k & ARM != 0 => 3,
                k if k & LEG != 0 => 4,
                k if k & HEAD != 0 => 5,
                _ => 6,
            }] += 1;
        }
        let how = match (bit(&p.shown, i), bit(&p.whole, i)) {
            (false, _) => "",
            (_, true) => " SHOWN",
            _ => " CUT",
        };
        s.push_str(&format!(
            "; {i}{} {:08x} {}/{}/{}/{}/{}/{}/{}",
            how, names[i], c[0], c[1], c[2], c[3], c[4], c[5], c[6]
        ));
        if how == " CUT" && !mode.once() {
            let stay: Vec<(u16, i32, f32)> = bones
                .iter()
                .filter(|&&b| mode.keeps(kind.get(usize::from(b)).copied().unwrap_or(0)))
                .filter_map(|&b| poses_of.get(usize::from(b)))
                .map(|&q| {
                    let (up, far) = limbs.from.get(usize::from(q)).copied().unwrap_or(UNTOLD);
                    (q, up, far)
                })
                .collect();
            s.push_str(&format!(" {} stay", stay.len()));
            for (q, up, far) in farthest(stay) {
                s.push_str(&format!(" {q}<{up} {:.0}", 100.0 * far));
            }
        }
    }
    Ok(s)
}

/// Every run of the timer: `want` is how much is drawn (`None`: the body as it is), `head` what is asked
/// of the head. What there is to tell, once.
///
/// # Safety
/// On the home thread. Patches the game's code the first time it is wanted.
pub unsafe fn tick(
    st: &mut State,
    want: Option<Mode>,
    own: Option<Mode>,
    head: Head,
    ped: usize,
    now: u64,
) -> Option<String> {
    let way = WAY.load(Ordering::Relaxed);
    let (without, shrink) = head_asked(&mut st.head_us, head, way, now);
    SHRINK.store(shrink, Ordering::Relaxed);
    // (Where one part's cloth cannot be left out the head goes by its bone: of the whole body there is
    // then nothing to do, and its loose cloth stays.)
    let can = SPLIT.load(Ordering::Relaxed) || !TRIED.load(Ordering::Relaxed);
    let Some(mode) = want.filter(|&m| m != Mode::Full || (without && can)) else {
        rest();
        // (Told when it goes off by the setting; looked at anew when it comes back.)
        (st.key, st.looked) = (0, 0);
        return None;
    };
    // (Put in with the arms, and seen to there.)
    if !crate::magazine::fills() {
        return refuse(
            st,
            now,
            "the detour of the matrices is not in (see \"vr magazine\")",
        );
    }
    if !TRIED.swap(true, Ordering::AcqRel) {
        let parts = PART.install(part_detour as *const () as usize);
        let cloth = CLOTH.install(cloth_detour as *const () as usize);
        let ok = parts.is_ok() && cloth.is_ok();
        IN.store(ok, Ordering::Release);
        // (Without these two the head goes by its bone, and the rest by the parts all the same.)
        let split = ok
            && LOOSE.install(loose_detour as *const () as usize).is_ok()
            && STRANDS
                .install(strands_detour as *const () as usize)
                .is_ok();
        SPLIT.store(split, Ordering::Release);
        // (Nor is it whole anywhere if it cannot be told that our matrices are taken and that nothing
        // else draws it.)
        let watched = split
            && TAKES.install(takes_detour as *const () as usize).is_ok()
            && OTHER.install(other_detour as *const () as usize).is_ok()
            && (WHOLE_DRAW.installed()
                || WHOLE_DRAW
                    .install(whole_detour as *const () as usize)
                    .is_ok());
        WATCHED.store(watched, Ordering::Release);
        let word = |r: &Result<&'static str, String>| match r {
            Ok(how) => String::from(*how),
            Err(e) => format!("NOT in: {e}"),
        };
        if !ok {
            PART.release();
            CLOTH.release();
        }
        return Some(format!(
            "the drawing of a person's parts: detour {}; of its cloth: detour {}, one part's: {}; what else draws it: {}{}",
            word(&parts),
            word(&cloth),
            if split { "in" } else { "NOT in" },
            if watched { "watched" } else { "NOT watched" },
            if ok { "" } else { ": the body is drawn whole" }
        ));
    }
    if !IN.load(Ordering::Acquire) {
        return None;
    }
    let (handler, data) = match worn(ped) {
        Ok(w) => w,
        Err(why) => return refuse(st, now, &why),
    };
    let Some(skel) = crate::pose::limbs_of() else {
        return refuse(st, now, "the arms are not known yet");
    };
    let key = key_of(ped, handler, data, skel);
    let mut line = None;
    let asked_for = Some((mode, without));
    if key != st.key || asked_for != st.mode || now.saturating_sub(st.looked) >= LOOK_US {
        // (The same dressing looked at again is not told again: `learn` is only run if the
        // lists differ from the ones it was made from.)
        let same = key == st.key
            && asked_for == st.mode
            && dressing(data).is_ok_and(|(p, l, u)| {
                u == st.used
                    && sum_of(l.into_iter()) == st.sum
                    && sum_of_parts(&p, &rd(data + HIDDEN_OF), st.made) == st.parts
            });
        if !same {
            let Some(mut limbs) = crate::pose::limbs() else {
                return refuse(st, now, "the arms are not known yet");
            };
            if !without {
                // (It is then a part of the trunk like any other.)
                limbs.head = None;
                limbs.kind.iter_mut().for_each(|k| *k &= !HEAD);
            }
            let mut got = learn(st, handler, data, &limbs, mode);
            let hands = got.is_ok() && mode == Mode::Hands;
            // (Hands only for now, and these clothes do not let them be told apart: no whole body for that, but
            // the player's own choice. All of it is what is drawn without any plan.)
            if let (Err(_), Some(own)) = (&got, own.filter(|&o| o != mode && o != Mode::Full)) {
                got = learn(st, handler, data, &limbs, own);
            }
            match got {
                Ok(what) => {
                    st.alone = hands;
                    st.said.clear();
                    st.plans += 1;
                    st.planned_us = now;
                    if st.plans <= LINES {
                        line = Some(what);
                    }
                }
                Err(why) => return refuse(st, now, &why),
            }
        }
        (st.key, st.mode, st.looked) = (key, asked_for, now);
    }
    // (The first pictures after the view from behind, a scene or a stop too: it was off then.)
    if !asked(now) {
        st.stretch = None;
    }
    let stretch = Some((handler, data, st.id, shrink));
    if st.stretch != stretch {
        st.stretch = stretch;
        anew(now);
    }
    ASKED.store(now.max(1), Ordering::Relaxed);
    // (At every run: after a menu the plan is the one from before, and nothing was learnt anew. Run 65: no hands at
    // the wires, as this was still false from the menu.)
    ALONE.store(st.alone, Ordering::Relaxed);
    HANDLER.store(handler, Ordering::Release);
    // (All of it but the head goes by the parts or not at all: else the bone does it.)
    let cut = way_now(
        st,
        way,
        FRAMES.load(Ordering::Relaxed),
        SEEN.load(Ordering::Relaxed),
    ) && mode != Mode::Full;
    if IN_PLACE.swap(cut, Ordering::Relaxed) != cut && line.is_none() {
        line = Some(format!(
            "{}; {}",
            if cut {
                "the parts are left out in every view and the game's own matrices are cut: the shadow, the mirrors and the ray tracing lose them too"
            } else {
                "the parts are left out of the main picture as they are drawn: the shadow keeps them"
            },
            note()
        ));
    }
    if line.is_none() {
        line = probe(st, now);
    }
    if line.is_none() {
        line = looks(st, now);
    }
    if line.is_none() && head.parts {
        line = gear_line(st, now);
    }
    if line.is_none() && head.parts {
        line = head_line(st, now);
    }
    // When a few frames have been drawn so, and a few times more a minute apart.
    if line.is_none()
        && st.told < 10
        && now.saturating_sub(st.told_us) >= 60_000_000
        && FRAMES.load(Ordering::Relaxed) >= 200
    {
        (st.told, st.told_us) = (st.told + 1, now);
        line = Some(format!("{}; {}", note(), facts(handler, data)));
    }
    line
}

/// Whether the plan is without the head, and whether its bone is shrunk. It is given back to its bone
/// first and to the parts a moment later ([`HEAD_LINGER_US`]); `last`: when it was last asked for.
fn head_asked(last: &mut u64, head: Head, way: u8, now: u64) -> (bool, bool) {
    let parts = head.parts && way != WAY_MATRICES;
    if parts {
        *last = now.max(1);
    }
    let lately = *last != 0 && now.saturating_sub(*last) < HEAD_LINGER_US;
    (parts || lately, !parts || head.bone)
}

/// For the log: what of the person decides by which way the game draws it.
unsafe fn facts(handler: usize, data: usize) -> String {
    format!(
        "the person: flags {:#x}, {:.2} of the way to all in one, {} meshes in one, detail {}/{}",
        rd::<u8>(data + DATA_FLAGS),
        rd::<f32>(data + TO_ONE),
        rd::<u32>(data + MERGED),
        rd::<u8>(handler + SETS[0] + SET_DETAIL),
        rd::<u8>(handler + SETS[1] + SET_DETAIL)
    )
}

/// For the log: what was done so far.
pub fn note() -> String {
    let n = |c: &AtomicU32| c.load(Ordering::Relaxed);
    let asks = |k: usize, i: usize| ASKS[k][i].load(Ordering::Relaxed);
    let counted = format!(
        "calls for anybody/the player: parts {}/{}, cloth {}/{}; the player's by kind of pass (* the main picture):{}; the game's matrices cut in {} frames; ",
        asks(0, 0),
        asks(0, 1),
        asks(1, 0),
        asks(1, 1),
        by_kind(&KINDS),
        n(&PLACED)
    );
    let rest = format!(
        "frames cut {} ({} us each, {} at most; not cut: {} another dressing, {} the skeleton, {} no room); parts: {} left out, {} cut (of {} the game had the vertices worked out beforehand: passed over), {} left out as not surely cut, {} as they are, {} whole for want of a frame's matrices, {} whole in other views; the head's left out of a frame otherwise whole {}; cloth left out {} times, {} times one part's",
        n(&FRAMES),
        TOOK_US.load(Ordering::Relaxed) / u64::from(n(&FRAMES).max(1)),
        n(&MOST_US),
        n(&REFUSED[0]),
        n(&REFUSED[1]),
        n(&REFUSED[2]),
        n(&LEFT_OUT),
        n(&DRAWN),
        n(&PASSED_OVER),
        n(&UNSURE),
        n(&AS_IS),
        n(&WHOLE),
        n(&OTHERS),
        n(&HEADS),
        n(&CLOTHS),
        n(&PIECES)
    );
    let head = format!(
        "; the player drawn by what is not ours to change, by kind of pass: all in one:{}, one by one past us:{}; the head in doubt: {} times not drawn for a while, {} a frame without our matrices, {} drawn by those",
        by_kind(&IN_ONE),
        by_kind(&BY_OTHER),
        n(&DOUBTED[GAP]),
        n(&DOUBTED[BARE]),
        n(&DOUBTED[ELSE])
    );
    counted + &rest + &head
}

/// On unload: the game's functions as they were, and the calls inside ours let out (a bounded wait).
pub fn unload() {
    off();
    PART.release();
    CLOTH.release();
    LOOSE.release();
    STRANDS.release();
    WHOLE_DRAW.release();
    TAKES.release();
    OTHER.release();
    let start = viper_rt::sys::now_us();
    while IN_FLIGHT.load(Ordering::Acquire) != 0
        && viper_rt::sys::now_us().saturating_sub(start) < 100_000
    {
        core::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::boxed::Box;

    const L: u8 = LEFT;
    const R: u8 = RIGHT;

    /// 0 the trunk, 1..=5 the left arm (upper, fore, hand, two fingers), 6..=10 the right one,
    /// 11 and 12 the left leg, 13 and 14 the right one.
    fn kinds() -> Vec<u8> {
        let arm = |s: u8| {
            let (upper, fore, hand) = (s | ARM, s | ARM | FORE, s | ARM | FORE | HAND);
            [upper, fore, hand, hand | FINGER, hand | FINGER]
        };
        let mut k = vec![0];
        k.extend(arm(L));
        k.extend(arm(R));
        k.extend([LEG | L, LEG | L, LEG | R, LEG | R]);
        k
    }

    const SKIN: usize = 0;
    const JACKET: usize = 1;
    const RING: usize = 2;
    const WATCH: usize = 3;
    const TSHIRT: usize = 4;
    const TROUSERS: usize = 5;
    const SHOES: usize = 6;
    const HAT: usize = 7;

    /// The parts' bones, and the matrices: each bone once, whoever has it.
    fn worn() -> (Vec<Vec<u16>>, Vec<u16>) {
        let parts: [&[u16]; 8] = [
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            &[0, 1, 2, 3, 6, 7, 8],
            &[9],
            &[2],
            &[0, 1, 6],
            &[0, 11, 12, 13, 14],
            &[12, 14],
            &[0],
        ];
        // (As the game numbers them: as they come, here the trousers' first.)
        let list = vec![0, 11, 12, 13, 14, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        (parts.iter().map(|p| p.to_vec()).collect(), list)
    }

    /// The parts out, as they are, and cut.
    fn told(mode: Mode) -> [Vec<usize>; 3] {
        let (parts, list) = worn();
        let p = plan(&parts, &list, &kinds(), mode).unwrap();
        let of = |want: (bool, bool)| {
            (0..parts.len())
                .filter(|&i| (bit(&p.shown, i), bit(&p.whole, i)) == want)
                .collect()
        };
        [of((false, false)), of((true, true)), of((true, false))]
    }

    #[test]
    fn each_mode_shows_its_parts() {
        assert_eq!(
            told(Mode::Hands),
            [
                vec![JACKET, WATCH, TSHIRT, TROUSERS, SHOES, HAT],
                vec![RING],
                vec![SKIN]
            ]
        );
        // A long sleeve comes to the elbow; a short one is not there.
        assert_eq!(
            told(Mode::Forearms),
            [
                vec![TSHIRT, TROUSERS, SHOES, HAT],
                vec![RING, WATCH],
                vec![SKIN, JACKET]
            ]
        );
        assert_eq!(
            told(Mode::Arms),
            [
                vec![TROUSERS, SHOES, HAT],
                vec![RING, WATCH],
                vec![SKIN, JACKET, TSHIRT]
            ]
        );
        assert_eq!(
            told(Mode::Torso),
            [
                vec![SHOES],
                vec![SKIN, JACKET, RING, WATCH, TSHIRT, HAT],
                vec![TROUSERS]
            ]
        );
    }

    #[test]
    fn the_games_own_are_cut_each_to_its_side() {
        let (parts, list) = worn();
        let p = plan(&parts, &list, &kinds(), Mode::Hands).unwrap();
        // The hands stay, the rest of a side goes to its wrist and the trunk between the two.
        let b = L | R;
        assert_eq!(p.there, [b, L, L, R, R, L, L, 0, 0, 0, R, R, 0, 0, 0]);
    }

    #[test]
    fn the_other_way_is_taken_only_if_no_part_is_seen() {
        let mut st = State::new();
        assert!(!way_now(&mut st, WAY_AUTO, 1000, 0));
        assert!(!way_now(&mut st, WAY_AUTO, 1000 + TRIAL - 1, 0));
        assert!(way_now(&mut st, WAY_AUTO, 1000 + TRIAL, 0));
        // One seen later: back to the better way, for good.
        assert!(!way_now(&mut st, WAY_AUTO, 1000 + TRIAL + 1, 1));
        assert!(!way_now(&mut st, WAY_AUTO, 9000, 0));
        assert!(way_now(&mut st, WAY_MATRICES, 9000, 1));
        assert!(!way_now(&mut State::new(), WAY_PARTS, 9000, 0));
    }

    /// Two hands of five fingers with four bones each (the thumb's too), the forearms and the trunk: what each
    /// bone is, its parent, and a finger's bones.
    fn two_hands() -> (Vec<u8>, Vec<(i32, f32)>) {
        let (mut kind, mut from) = (vec![0], vec![(-1, 0.0)]);
        for s in [L, R] {
            let fore = kind.len() as i32;
            kind.extend([s | ARM | FORE, s | ARM | FORE | HAND]);
            from.extend([(0, 0.0), (fore, 0.0)]);
            for _ in 0..5 {
                let first = kind.len() as i32;
                let hand = s | ARM | FORE | HAND;
                kind.extend([hand | FINGER, hand | FINGER, hand, hand]);
                from.extend([(fore + 1, 0.0)]);
                from.extend((0..3).map(|k| (first + k, 0.0)));
            }
        }
        (kind, from)
    }

    /// The forearm, the hand and the first `n` bones of each finger (and, asked for, the trunk) of both.
    fn to_the_fingers(n: u16, trunk: bool) -> Vec<u16> {
        let mut v = if trunk { vec![0] } else { vec![] };
        for at in [1u16, 23] {
            v.extend([at, at + 1]);
            v.extend((0..5).flat_map(|f| (0..n).map(move |k| at + 2 + 4 * f + k)));
        }
        v
    }

    /// Which of these parts are left out as sleeves, with the hands alone.
    fn left_out(parts: &[Vec<u16>], hidden: &[usize]) -> Vec<usize> {
        left_out_by(true, parts, hidden)
    }

    /// The same, or with the forearms and the arms.
    fn left_out_by(alone: bool, parts: &[Vec<u16>], hidden: &[usize]) -> Vec<usize> {
        let (kind, from) = two_hands();
        let past = past_the_knuckles(&kind, &from);
        let mut h: Bits = [0; MAX_PARTS / 32];
        hidden.iter().for_each(|i| h[i / 32] |= 1 << (i % 32));
        let mut cut = [u32::MAX; MAX_PARTS / 32];
        if !alone {
            cut = trunk_sleeves(parts, &kind, &cut);
        }
        let (out, told) = sleeves(parts, &kind, &past, &cut, &h);
        let bits: Vec<usize> = (0..parts.len()).filter(|&i| bit(&out, i)).collect();
        assert_eq!(bits, told.iter().map(|t| t.0).collect::<Vec<_>>());
        bits
    }

    #[test]
    fn past_the_knuckles_are_the_fingers_ends() {
        let (kind, from) = two_hands();
        let past = past_the_knuckles(&kind, &from);
        // (The left hand's first finger: 3, 4, then 5 and 6.)
        assert_eq!(past[..7], [false, false, false, false, false, true, true]);
        assert_eq!(past.iter().filter(|p| **p).count(), 20);
        // No parents known: none is told.
        assert!(!past_the_knuckles(&kind, &vec![UNTOLD; kind.len()]).contains(&true));
    }

    #[test]
    fn a_sleeve_that_ends_on_the_hand_is_left_out() {
        let skin = to_the_fingers(4, true);
        // A jacket with the bones nearest the wrist, or with the knuckles too; a shirt's cuff without a trunk.
        let jacket = to_the_fingers(1, true);
        assert_eq!(left_out(&[skin.clone(), jacket.clone()], &[]), [1]);
        assert_eq!(left_out(&[skin.clone(), to_the_fingers(2, true)], &[]), [1]);
        assert_eq!(
            left_out(&[to_the_fingers(1, false), skin.clone()], &[]),
            [0]
        );
        // Gloves stay, with fingers or without, and so does a suit with gloves.
        for glove in [
            to_the_fingers(4, false),
            to_the_fingers(2, false),
            to_the_fingers(4, true),
        ] {
            assert!(left_out(&[skin.clone(), glove], &[]).is_empty());
        }
    }

    #[test]
    fn with_the_arms_a_garment_of_the_trunk_goes_with_its_sleeves() {
        // Run 71: the body's skin, the arms', a ring, a T-shirt (an upper arm is 0 here: of the trunk), a sweater
        // to the first bones of the fingers.
        let skin = to_the_fingers(4, true);
        let arms = to_the_fingers(4, false);
        let (ring, shirt) = (vec![3u16, 4], vec![0u16]);
        let sweater = to_the_fingers(1, true);
        let all = [skin.clone(), arms, ring, shirt, sweater.clone()];
        assert_eq!(left_out_by(false, &all, &[]), [4]);
        // One that ends at the forearm too; a sleeve by itself, or a glove, is cut as it was.
        let short = vec![0u16, 1, 23];
        let sleeve = to_the_fingers(1, false);
        let gloves = to_the_fingers(2, false);
        let all = [skin.clone(), short, sleeve, gloves];
        assert_eq!(left_out_by(false, &all, &[]), [1]);
        // A suit with its gloves is the hands' skin.
        assert!(left_out_by(false, &[skin.clone(), skin], &[]).is_empty());
        // Nothing else has a hand: the sweater stays, rather than none.
        assert!(left_out_by(false, &[sweater], &[]).is_empty());
    }

    #[test]
    fn what_goes_to_the_trunk_and_past_the_elbow_is_told() {
        let kind = [0, L | ARM, L | ARM | FORE, L, HEAD];
        let all: Bits = [u32::MAX; MAX_PARTS / 32];
        let of = |bones: &[u16], cut: &Bits| trunk_sleeves(&[bones.to_vec()], &kind, cut)[0] == 1;
        assert!(of(&[0, 1, 2], &all) && of(&[4, 2], &all));
        // Not without the trunk, not a short sleeve, not what is not cut.
        assert!(!of(&[1, 2, 3], &all) && !of(&[0, 1], &all));
        assert!(!of(&[0, 1, 2], &[0; MAX_PARTS / 32]));
    }

    #[test]
    fn there_is_always_a_hand() {
        let skin = to_the_fingers(4, true);
        let glove = to_the_fingers(2, true);
        let sleeve = to_the_fingers(1, true);
        // The skin is there but the game does not draw it: what else has the most of the hand stays.
        let all = [skin, glove, sleeve.clone()];
        assert_eq!(left_out(&all, &[]), [1, 2]);
        assert_eq!(left_out(&all, &[0]), [2]);
        assert!(left_out(&all, &[0, 1]).is_empty());
        assert!(left_out(&[sleeve], &[]).is_empty());
    }

    #[test]
    fn the_log_says_which_case_it_is() {
        assert!(told_of_sleeves(&[]).contains("none"));
        let s = told_of_sleeves(&[(19, [(5, 0), (4, 1)])]);
        assert!(s.contains("part 19 (finger bones left 5, past the knuckles 0; right 4, 1)"));
    }

    #[test]
    fn other_clothes_are_told_by_the_parts_too() {
        let (mut parts, _) = worn();
        let none: Bits = [0; MAX_PARTS / 32];
        let before = sum_of_parts(&parts, &none, Mode::Hands);
        assert_eq!(before, sum_of_parts(&parts, &none, Mode::Hands));
        assert_ne!(before, sum_of_parts(&parts, &[1, 0], Mode::Hands));
        let by = |h, mode| sum_of_parts(&parts, h, mode);
        assert_ne!(by(&none, Mode::Arms), by(&[1, 0], Mode::Arms));
        assert_eq!(by(&none, Mode::Torso), by(&[1, 0], Mode::Torso));
        // The same bones in all, worn otherwise: in another part, or in none yet.
        let moved = parts[JACKET].pop().unwrap();
        assert_ne!(before, sum_of_parts(&parts, &none, Mode::Hands));
        parts[HAT].push(moved);
        assert_ne!(before, sum_of_parts(&parts, &none, Mode::Hands));
    }

    #[test]
    fn nothing_to_show_is_nothing_to_hide() {
        let only = |list: &[u16], mode| plan(&[list.to_vec()], list, &kinds(), mode);
        assert!(only(&[0, 1, 2, 3], Mode::Hands).is_err());
        assert!(only(&[0, 11], Mode::Arms).is_err());
        assert!(only(&[12, 14], Mode::Torso).is_err());
    }

    #[test]
    fn each_arm_is_drawn_by_itself_closed_at_its_joint() {
        let (parts, list) = worn();
        let n = list.len();
        let p = plan(&parts, &list, &kinds(), Mode::Hands).unwrap();
        // The game's matrices in the game's order, once for each arm.
        assert_eq!((&p.bone[..n], &p.bone[n..]), (&list[..], &list[..]));
        // The left one: the other arm, the trunk and the legs are at the left wrist too.
        assert_eq!(p.side[..n], [L, L, L, L, L, L, L, 0, 0, 0, L, L, L, L, L]);
        assert_eq!(p.side[n..], [R, R, R, R, R, R, R, R, R, R, R, R, 0, 0, 0]);
        let p = plan(&parts, &list, &kinds(), Mode::Arms).unwrap();
        assert_eq!(p.side[..n], [L, L, L, L, L, 0, 0, 0, 0, 0, L, L, L, L, L]);
    }

    #[test]
    fn the_legs_close_at_their_hips() {
        let (parts, list) = worn();
        let p = plan(&parts, &list, &kinds(), Mode::Torso).unwrap();
        // Once, the waist as it is.
        assert_eq!(p.bone, list);
        assert_eq!(p.side, [0, L, L, R, R, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn an_arms_set_differs_from_the_games_only_in_its_matrices() {
        let game: Set = core::array::from_fn(|i| 100 + i);
        let now = Made {
            id: 1,
            from: 1,
            to: 0x1000,
            each: 400,
            copies: 2,
            index: 7000,
            us: 1,
        };
        let before = Made {
            to: 0x9000,
            index: 900,
            ..now
        };
        for (copy, skip) in [(0, 0), (1, 400)] {
            let set = set_with(game, &now, &before, copy);
            assert_eq!(set[SET_NOW / 8], 0x1000 + 0x30 * skip);
            assert_eq!(set[SET_NOW / 8 + 1], 400 | (7000 + skip) << 32);
            assert_eq!(set[SET_BEFORE / 8], 0x9000 + 0x30 * skip);
            assert_eq!(set[SET_BEFORE / 8 + 1], 400 | (900 + skip) << 32);
            let others = (0..set.len()).filter(|i| ![5, 6, 7, 8].contains(i));
            assert!(others.into_iter().all(|i| set[i] == game[i]));
        }
    }

    fn a_plan(mode: Mode) -> (Draw, Made) {
        let (parts, list) = worn();
        let p = plan(&parts, &list, &kinds(), mode).unwrap();
        let draw = Draw {
            id: 7,
            parts: parts.len() as u32,
            shown: p.shown,
            whole: p.whole,
            ..NO_DRAW
        };
        let mine = Made {
            id: 7,
            each: list.len() as u32,
            copies: 2,
            ..NO_MADE
        };
        (draw, mine)
    }

    #[test]
    fn what_cannot_surely_be_cut_is_left_out() {
        let (draw, mine) = a_plan(Mode::Forearms);
        let of = |i: usize, many, mine: &Made| becomes(&draw, i as u32, many, mine);
        let all = mine.each;
        assert_eq!(of(SKIN, all, &mine), Some(true));
        assert_eq!(of(WATCH, all, &mine), Some(false));
        assert_eq!(of(TSHIRT, all, &mine), None);
        // A coarser level of detail has fewer of the same.
        assert_eq!(of(SKIN, all - 3, &mine), Some(true));
        // More than were made, none, none of ours, a part not known: out, not whole.
        assert_eq!(of(SKIN, all + 1, &mine), None);
        assert_eq!(of(SKIN, 0, &mine), None);
        assert_eq!(of(SKIN, all, &Made { copies: 0, ..mine }), None);
        assert_eq!(of(HAT + 1, all, &mine), None);
    }

    #[test]
    fn a_frame_is_drawn_by_the_plan_it_was_made_by() {
        let plan = |id| Draw { id, ..NO_DRAW };
        DRAWS[0].write(plan(40));
        DRAWS[1].write(plan(41));
        assert_eq!(drawn_by(40).map(|d| d.id), Some(40));
        assert_eq!(drawn_by(41).map(|d| d.id), Some(41));
        // One older, or none at all, is not there.
        assert!(drawn_by(39).is_none() && drawn_by(0).is_none());
    }

    #[test]
    fn the_bone_looked_at_is_one_that_must_be_gone() {
        let (parts, list) = worn();
        for mode in [Mode::Hands, Mode::Forearms, Mode::Arms, Mode::Torso] {
            let p = plan(&parts, &list, &kinds(), mode).unwrap();
            for (i, bones) in parts.iter().enumerate() {
                if !bit(&p.shown, i) || bit(&p.whole, i) {
                    continue;
                }
                let (at, bone) = witness(bones, &list, &kinds(), mode).unwrap();
                assert_eq!(list[usize::from(at)], bone);
                assert!(bones.contains(&bone));
                assert!(p.side[usize::from(at)] != 0);
                // The trunk's, if it goes.
                assert_eq!(bone == 0, mode != Mode::Torso && bones.contains(&0));
            }
        }
        assert!(witness(&[3], &list, &kinds(), Mode::Hands).is_none());
    }

    #[test]
    fn a_matrix_in_a_point_is_told_from_a_bones() {
        let bone = [0.0, -1.0, 0.0, 0.4, 1.0, 0.0, 0.0, 0.1, 0.0, 0.0, 1.0, 1.2];
        assert!(!in_a_point(&bone));
        assert!(in_a_point(&together(&bone, [0.5, 0.2, 1.1])));
    }

    #[test]
    fn a_look_says_what_is_wrong() {
        let good = Check {
            id: 1,
            us: 0,
            kind: 0x43,
            bone: 3,
            gone: true,
            ready: true,
        };
        assert_eq!(
            told_of(7, Some(&good)),
            "; part 7 drawn with our matrices, bone 3 gone (made beforehand too: passed over)"
        );
        let bad = Check {
            gone: false,
            ..good
        };
        assert!(told_of(7, Some(&bad)).contains("STILL THERE"));
        assert!(told_of(7, None).contains("not told apart"));
    }

    #[test]
    fn a_look_is_told_once() {
        let mut st = State::new();
        // (A part no other test writes of, and a plan of its own.)
        let i = MAX_PARTS - 2;
        (st.cut, st.id) = (vec![i as u16], 9_001);
        let t = 100 * CHECK_US;
        st.planned_us = t;
        // Nothing found yet: waited for, then said, once.
        assert_eq!(looks(&mut st, t), None);
        assert!(looks(&mut st, t + CHECK_WAIT_US).is_some());
        assert_eq!(looks(&mut st, t + CHECK_WAIT_US + CHECK_US), None);
        let c = Check {
            id: st.id,
            us: 0,
            kind: 0x43,
            bone: 3,
            gone: true,
            ready: false,
        };
        CHECKS[i].write(c);
        let mut at = t + CHECK_WAIT_US + 2 * CHECK_US;
        assert!(looks(&mut st, at).is_some_and(|l| l.contains("gone")));
        for _ in 0..20 {
            at += CHECK_US;
            assert_eq!(looks(&mut st, at), None);
        }
        // Another pass is the same news; a bone that is there again is not.
        CHECKS[i].write(Check { kind: 0x49, ..c });
        assert_eq!(looks(&mut st, at + CHECK_US), None);
        CHECKS[i].write(Check { gone: false, ..c });
        assert!(looks(&mut st, at + 2 * CHECK_US).is_some_and(|l| l.contains("STILL")));
    }

    const FACE: usize = 8;
    const BEARD: usize = 9;
    const HOOD: usize = 10;
    const SKULL: u16 = 15;

    /// As [`worn`], with a head (bone 15): a face that goes down the neck, a beard, a hood.
    fn with_a_head() -> (Vec<Vec<u16>>, Vec<u16>, Vec<u8>) {
        let (mut parts, mut list) = worn();
        parts.extend([vec![0, SKULL], vec![SKULL], vec![0, 1, 6, SKULL]]);
        list.push(SKULL);
        let mut kind = kinds();
        kind.push(HEAD);
        (parts, list, kind)
    }

    #[test]
    fn the_head_goes_with_every_choice() {
        let (parts, list, kind) = with_a_head();
        for mode in [
            Mode::Hands,
            Mode::Forearms,
            Mode::Arms,
            Mode::Torso,
            Mode::Full,
        ] {
            let p = plan(&parts, &list, &kind, mode).unwrap();
            for (i, bones) in parts.iter().enumerate() {
                let has = bones.contains(&SKULL);
                assert_eq!(bit(&p.head, i), has, "{i}");
                // What has the head in it is never drawn as it is; what is only of it, not at all.
                assert!(!has || !bit(&p.whole, i), "{} {i}", mode.name());
            }
            assert!(!bit(&p.shown, BEARD), "{}", mode.name());
        }
    }

    #[test]
    fn of_the_whole_body_only_the_head_goes() {
        let (mut parts, list, kind) = with_a_head();
        // (One that has no bones told stays as well.)
        parts.push(vec![]);
        let p = plan(&parts, &list, &kind, Mode::Full).unwrap();
        for i in 0..parts.len() {
            let want = match i {
                BEARD => (false, false),
                FACE | HOOD => (true, false),
                _ => (true, true),
            };
            assert_eq!((bit(&p.shown, i), bit(&p.whole, i)), want, "{i}");
        }
        // Once, and only the head's bone is moved: to where the head goes.
        assert_eq!(p.bone, list);
        let moved: Vec<_> = p.side.iter().zip(&list).filter(|(s, _)| **s != 0).collect();
        assert_eq!(moved, [(&NECK, &SKULL)]);
        assert_eq!(end_of(NECK), 2);
        // The other way the head's own bone is shrunk: nothing of it here.
        assert!(p.there.iter().all(|&t| t == 0));
        let p = plan(&parts, &list, &kind, Mode::Torso).unwrap();
        assert_eq!(p.there[list.len() - 1], 0);
        assert_eq!(p.side[list.len() - 1], NECK);
        // The bone looked at in a part that is cut is the head's.
        let (at, bone) = witness(&parts[HOOD], &list, &kind, Mode::Full).unwrap();
        assert_eq!((usize::from(at), bone), (list.len() - 1, SKULL));
    }

    #[test]
    fn hair_goes_with_its_part() {
        let (parts, _, kind) = with_a_head();
        let of = |mode| {
            head_and_rest(&parts, &kind, mode)
                .map(|b| (0..parts.len()).filter(|&i| bit(&b, i)).collect::<Vec<_>>())
        };
        let head = vec![FACE, BEARD, HOOD];
        // All of the body shown: only what the head's own rule says.
        assert_eq!(of(None), [head.clone(), vec![]]);
        assert_eq!(of(Some(Mode::Full)), [head.clone(), vec![]]);
        assert_eq!(of(Some(Mode::Torso)), [head.clone(), vec![TROUSERS, SHOES]]);
        // The arms alone: no hair of anything, as no cloth.
        assert_eq!(of(Some(Mode::Arms)), [head, (0..parts.len()).collect()]);
    }

    #[test]
    fn cloth_goes_with_its_part() {
        let (parts, list, kind) = with_a_head();
        let draw = |mode: Mode| {
            let p = plan(&parts, &list, &kind, mode).unwrap();
            Draw {
                shown: p.shown,
                whole: p.whole,
                cloth: mode.once(),
                ..NO_DRAW
            }
        };
        let has = |of: &[usize]| {
            let mut b: Bits = [0; MAX_PARTS / 32];
            of.iter().for_each(|i| b[i / 32] |= 1 << (i % 32));
            b
        };
        let full = draw(Mode::Full);
        assert_eq!(cloth_by(&has(&[JACKET, TROUSERS]), &full, true), Cloth::All);
        // The beard's hair goes, the jacket's tails stay.
        let all = has(&[JACKET, BEARD]);
        assert_eq!(cloth_by(&all, &full, true), Cloth::But(has(&[BEARD])));
        // Not told apart: none, rather than hair before the eyes.
        assert_eq!(cloth_by(&all, &full, false), Cloth::Nothing);
        let arms = draw(Mode::Arms);
        assert_eq!(cloth_by(&has(&[JACKET]), &arms, true), Cloth::Nothing);
    }

    #[test]
    fn what_is_kept_out_is_told_by_the_stack() {
        // (No address of a real stack: other tests are not in the way.)
        let at = 0x7000_0000;
        let mut out: Bits = [0; MAX_PARTS / 32];
        out[1] = 1 << 3;
        let s = enter(at, &out).unwrap();
        assert!(kept_out(at - 0xC0, 35));
        assert!(!kept_out(at - 0xC0, 3) && !kept_out(at - 0xC0, 64));
        // Another thread's, or a call from above.
        assert!(!kept_out(at - INSIDE_MOST, 35) && !kept_out(at + 8, 35));
        s.at.store(0, Ordering::Release);
        assert!(!kept_out(at - 0xC0, 35));
    }

    #[test]
    fn the_head_is_given_back_to_its_bone_first() {
        let on = Head {
            parts: true,
            bone: false,
        };
        let off = Head::default();
        let mut last = 0;
        assert_eq!(head_asked(&mut last, off, WAY_AUTO, 500), (false, true));
        let t = 9_000_000;
        assert_eq!(head_asked(&mut last, on, WAY_AUTO, t), (true, false));
        // No longer: the bone at once, the parts a moment later.
        assert_eq!(head_asked(&mut last, off, WAY_AUTO, t + 1), (true, true));
        let over = t + HEAD_LINGER_US;
        assert_eq!(head_asked(&mut last, off, WAY_AUTO, over), (false, true));
        // Both for now; and the way in which the parts are not told from view to view.
        let both = Head { bone: true, ..on };
        assert_eq!(head_asked(&mut last, both, WAY_AUTO, over), (true, true));
        assert_eq!(head_asked(&mut 0, on, WAY_MATRICES, over), (false, true));
    }

    #[test]
    fn the_bone_is_shrunk_until_the_parts_are_seen() {
        // (Nothing was ever seen drawn here.)
        assert!(!head_out(1) && !head_out(5_000_000));
    }

    /// Run 66, 1150.6 s, the list that had both things put on by the weapon wheel: each part's item, whether it
    /// has bones of the arms or the legs, and how many of the head and of the rest.
    const WORN_66: [(u32, bool, u16, u16); 21] = [
        (0xADB2_06B7, false, 1, 0),
        (0x9B09_8D4E, false, 6, 0),
        (0x144E_6EE3, false, 42, 29),
        (0x9A20_772D, false, 39, 0),
        (0x343C_3D48, true, 0, 0),
        (0x07D2_7AF3, true, 0, 28),
        (0x492E_EE75, true, 1, 89),
        (0xC4A5_0FF5, false, 0, 13),
        (0x1058_A252, false, 0, 1),
        (0x5BA5_864B, false, 0, 1),
        (0x4940_0CA6, false, 0, 8),
        (0x70DA_E552, true, 0, 0),
        (0x9B2E_340F, true, 0, 0),
        (0xE5B0_81A3, false, 1, 0),
        (0x2E50_B2E8, false, 1, 0),
        (0x5305_781B, false, 1, 0),
        (0x7B81_BD21, true, 0, 77),
        (0x2861_BC0E, true, 5, 125),
        (0x9BA3_B5B5, true, 0, 0),
        (0x6091_BFD3, false, 11, 0),
        (0x25AC_7B5A, false, 5, 0),
    ];

    /// Those parts' bones, the bones' kinds and the items. Bone 0 is of an arm, 1 to 199 are the trunk's and
    /// 200 on the head's; the glasses' five are their own here.
    fn run_66() -> (Vec<Vec<u16>>, Vec<u8>, Vec<u32>) {
        let mut kind = vec![0u8; 300];
        kind[0] = L | ARM;
        kind[200..].fill(HEAD);
        let parts = WORN_66
            .iter()
            .map(|&(item, limb, head, rest)| {
                let first = if item == 0x25AC_7B5A { 290 } else { 200 };
                let mut b: Vec<u16> = if limb { vec![0] } else { vec![] };
                b.extend(1..=rest);
                b.extend(first..first + head);
                b
            })
            .collect();
        (parts, kind, WORN_66.iter().map(|p| p.0).collect())
    }

    #[test]
    fn what_is_put_on_the_head_is_told_from_the_head() {
        let (parts, kind, names) = run_66();
        let worn = |n: usize| on_the_head(&parts[..n], &kind, &names[..n]);
        // 1063.7 s: nothing yet, and the shirt's collar is nothing worn on the head; 1149.5 s and 1150.6 s: the
        // one and the other.
        assert_eq!(worn(19), [0; MAX_PARTS / 32]);
        assert_eq!(worn(20), [1 << 19, 0]);
        assert_eq!(worn(21), [(1 << 19) | (1 << 20), 0]);
        // Without the head's bones known (`head_hide` off) there is nothing.
        let none = vec![0u8; 300];
        assert_eq!(on_the_head(&parts, &none, &names), [0; MAX_PARTS / 32]);
    }

    #[test]
    fn a_head_not_known_counts_as_worn() {
        let (parts, kind, mut names) = run_66();
        names[0] = 0x1234_5678;
        assert!(bit(&on_the_head(&parts, &kind, &names), 0));
        // The items not read.
        let all = on_the_head(&parts, &kind, &[0; 21]);
        assert!([0, 1, 2, 3, 13, 14, 15, 19, 20]
            .into_iter()
            .all(|i| bit(&all, i)));
        assert!(!bit(&all, 17) && !bit(&all, 8));
    }

    #[test]
    fn what_is_worn_goes_by_its_own_bones_if_nothing_else_has_them() {
        let (mut parts, kind, names) = run_66();
        let gear = on_the_head(&parts, &kind, &names);
        let poses: Vec<u16> = (0..300).collect();
        let of =
            |parts: &[Vec<u16>], poses: &[u16], put| of_its_own(&gear, parts, poses, &kind, put);
        // The one has bones of the face here.
        assert!(of(&parts, &poses, Some(200)).is_none());
        // As in the practice run: 11 and 5, of no other part.
        parts[19] = (270..281).collect();
        let worn = of(&parts, &poses, Some(200)).unwrap();
        let its = |b: u32| (270..281).contains(&b) || (290..295).contains(&b);
        assert!((0..2100).all(|b| worn.has(b) == its(b)) && worn.any());
        let told = told_of_gear(&gear, &parts, &names, true);
        assert!(told.contains("its own bones alone are shrunk"));
        // Both on the same bone: still no other part's.
        let both = [&parts[..20], &[vec![270]]].concat();
        assert!(of(&both, &poses, Some(200)).is_some());
        // One of them is drawn by the head's in this detail, or by none; or the head hangs there.
        for p in [200, NONE] {
            let mut less = poses.clone();
            less[292] = p;
            assert!(of(&parts, &less, Some(200)).is_none());
        }
        assert!(of(&parts, &poses, Some(271)).is_none());
        // One that is not the head's would not be shrunk with it.
        parts[20].push(199);
        assert!(of(&parts, &poses, Some(200)).is_none());
        // Nothing worn.
        let none = [0; MAX_PARTS / 32];
        assert!(of_its_own(&none, &parts, &poses, &kind, None).is_none());
    }

    #[test]
    fn a_matrix_of_what_is_worn_is_small_or_not() {
        // A glasses' bone as it is, turned, at its place; and shrunk.
        let whole = [
            0.0, -1.0, 0.0, 0.1, 0.8, 0.0, 0.6, 1.2, -0.6, 0.0, 0.8, 300.0,
        ];
        assert!(!is_small(&whole));
        let small = core::array::from_fn(|i| if i % 4 == 3 { 1.0 } else { 0.01 } * whole[i]);
        assert!(is_small(&small));
        let bad = core::array::from_fn(|i| if i == 5 { f32::NAN } else { small[i] });
        assert!(!is_small(&bad));
    }

    #[test]
    fn what_is_worn_is_looked_at_in_turn() {
        let mut cut = Box::new(NO_CUT);
        let whole = [
            1.0, 0.0, 0.0, 9.0, 0.0, 1.0, 0.0, 9.0, 0.0, 0.0, 1.0, 9.0f32,
        ];
        let small = whole.map(|v| if v == 1.0 { 0.01 } else { v });
        let all = [whole, small, small, whole];
        let from = all.as_ptr() as usize;
        // SAFETY: the matrices above, and never more than there are.
        let look = |cut: &Cut, n, turn| unsafe { worn_is_gone(cut, from, n, turn) };
        // None of its own.
        assert_eq!(look(&cut, 4, 0), None);
        (cut.worn[0], cut.worn[1], cut.worn[2], cut.worn_n) = (1, 2, 3, 3);
        let seen: Vec<_> = (0..4).map(|turn| look(&cut, 4, turn)).collect();
        assert_eq!(seen, [Some(true), Some(true), Some(false), Some(true)]);
        // A coarser level of detail, without the last one's.
        assert_eq!(look(&cut, 3, 2), None);
    }

    #[test]
    fn that_it_is_gone_is_told_once_there_was_something_to_see() {
        // As in practice run 13 ten seconds after the start: in the car.
        assert_eq!(seen_gone(0, 0, 0), None);
        assert_eq!(seen_gone(WORN_FRAMES - 1, WORN_FRAMES - 1, 0), None);
        let told = |due, looks, stays| seen_gone(due, looks, stays).unwrap();
        assert!(told(WORN_FRAMES, WORN_FRAMES, 0).contains("shrunk each time"));
        assert!(told(1, 1, 1).contains("NOT shrunk"));
        assert!(told(WORN_FRAMES, 0, 0).contains("NEVER looked at"));
    }

    #[test]
    fn what_is_worn_is_told_at_a_change_and_once_later() {
        let (parts, kind, names) = run_66();
        let gear = on_the_head(&parts, &kind, &names);
        let told = told_of_gear(&gear, &parts, &names, false);
        assert!(told.contains("the head's bone is shrunk for it"));
        assert!(told.contains("part 19 6091bfd3 (11 bones, 0 of no other part)"));
        assert!(told.contains("part 20 25ac7b5a (5 bones, 5 of no other part)"));
        let mut st = State::new();
        assert_eq!(gear_line(&mut st, 1), None);
        (st.gear, st.gear_us) = (told, 1_000);
        assert!(gear_line(&mut st, 1_000).is_some_and(|l| l.contains("25ac7b5a")));
        assert_eq!(gear_line(&mut st, GEAR_US), None);
        assert!(gear_line(&mut st, GEAR_US + 1_000).is_some_and(|l| l.contains("by kind of pass")));
        assert_eq!(gear_line(&mut st, 9 * GEAR_US), None);
        st.gear.clear();
        assert!(gear_line(&mut st, 9 * GEAR_US).is_some_and(|l| l.contains("nothing any more")));
        assert_eq!(gear_line(&mut st, 99 * GEAR_US), None);
    }

    #[test]
    fn a_cut_is_sure_only_when_seen_since_and_by_this_plan() {
        // (Parts no other test looks at.)
        let (only, neck, arm) = (MAX_PARTS - 5, MAX_PARTS - 4, MAX_PARTS - 3);
        let has = |of: &[usize]| {
            let mut b: Bits = [0; MAX_PARTS / 32];
            of.iter().for_each(|i| b[i / 32] |= 1 << (i % 32));
            b
        };
        let d = Draw {
            id: 77,
            parts: MAX_PARTS as u32,
            shown: has(&[neck, arm]),
            head: has(&[only, neck]),
            ..NO_DRAW
        };
        assert!(!surely_cut(&d, 1000));
        let seen = Check {
            id: 77,
            us: 1000,
            gone: true,
            ..NO_CHECK
        };
        CHECKS[neck].write(seen);
        assert!(surely_cut(&d, 1000));
        assert!(!surely_cut(&d, 1001));
        assert!(!surely_cut(&Draw { id: 78, ..d }, 1000));
        CHECKS[neck].write(Check {
            gone: false,
            ..seen
        });
        assert!(!surely_cut(&d, 1000));
        // None of it in what is drawn: nothing to see.
        assert!(surely_cut(
            &Draw {
                shown: has(&[arm]),
                ..d
            },
            1000
        ));
    }

    #[test]
    fn every_doubt_takes_longer() {
        assert_eq!(calm_us(0), HEAD_CALM_US);
        assert_eq!(calm_us(2), 4 * HEAD_CALM_US);
        assert_eq!(calm_us(900), 32 * HEAD_CALM_US);
        // (The only test that has these.) Nothing known: nothing to doubt.
        doubt(GAP, 5_000_000);
        assert_eq!(SINCE.load(Ordering::Relaxed), 0);
        anew(5_000_000);
        doubt(BARE, 5_000_001);
        assert_eq!(DOUBTS.load(Ordering::Relaxed), 0);
        assert_eq!(SINCE.load(Ordering::Relaxed), 5_000_001);
        // All the parts of a frame: one.
        let t = 5_000_002 + FRESH_US;
        doubt(BARE, t);
        doubt(BARE, t + 10);
        assert_eq!(DOUBTS.load(Ordering::Relaxed), 1);
        anew(t + 20);
        assert_eq!(DOUBTS.load(Ordering::Relaxed), 0);
        SINCE.store(0, Ordering::Relaxed);
    }

    #[test]
    fn our_set_is_known_where_it_is() {
        let given = [Given {
            set: [0; SET_SIZE / 8],
            mark: GIVEN_MARK,
            taken: AtomicUsize::new(0),
        }];
        let at = given.as_ptr() as usize;
        // SAFETY: only what is in `given` is read, and only when it is near enough.
        unsafe {
            assert!(is_given(at, at - 0x148));
            assert!(!is_given(at, at) && !is_given(at, at + 8));
            assert!(!is_given(at, at - GIVEN_MOST));
        }
        let other = [Given {
            set: [0; SET_SIZE / 8],
            mark: 0,
            taken: AtomicUsize::new(0),
        }];
        let at = other.as_ptr() as usize;
        // SAFETY: as above.
        assert!(!unsafe { is_given(at, at - 0x148) });
    }

    #[test]
    fn all_in_one_is_told() {
        // As the player was (run 54): flags 6, three such meshes, the finest detail.
        assert!(!all_in_one(0, 6, 0.0, 3));
        assert!(!all_in_one(3, 6, 1.0, 3));
        assert!(all_in_one(4, 6, 0.0, 3));
        assert!(all_in_one(0, 7, 0.0, 3));
        assert!(all_in_one(0, 6, 0.4, 3));
        assert!(!all_in_one(4, 7, 0.4, 0));
    }

    #[test]
    fn a_part_is_looked_at_once_a_second() {
        let i = MAX_PARTS as u32 - 1;
        let t = 10 * CHECK_US;
        assert_eq!(due(i, t), Some(0));
        assert_eq!(due(i, t + 1), None);
        assert_eq!(due(i, t + CHECK_US), Some(t));
        assert_eq!(due(MAX_PARTS as u32, t), None);
    }

    #[test]
    fn lists_that_do_not_fit_together_are_not_believed() {
        let (mut parts, list) = worn();
        assert!(all_there(&parts, &list).is_ok());
        parts[HAT].push(99);
        assert!(all_there(&parts, &list).is_err());
    }

    #[test]
    fn the_bones_told_are_the_farthest() {
        let of = vec![
            (1, 0, 0.1),
            (2, 1, 0.5),
            (3, 1, -1.0),
            (4, 3, 0.3),
            (5, 4, 0.2),
        ];
        let told: Vec<u16> = farthest(of).iter().map(|b| b.0).collect();
        assert_eq!(told, [2, 4, 5]);
    }

    #[test]
    fn the_main_picture_is_told_by_the_kind_of_pass() {
        // Those the player was seen drawn in: the scene's four, and the shadows and the rest.
        assert!([0x41, 0x43, 0x49, 0x4A, 0x23, 0x53]
            .into_iter()
            .all(of_the_picture));
        assert!(![0x15, 0x17, 0x18, 0x3C, 0x40, 0x54, 0]
            .into_iter()
            .any(of_the_picture));
    }

    #[test]
    fn a_plan_too_big_is_refused() {
        let many = [0u16, 3, 4, 5].repeat(MAX_OWN / 4);
        assert!(plan(&[vec![0, 3, 4, 5]], &many, &kinds(), Mode::Hands).is_err());
    }

    #[test]
    fn the_plan_in_use_is_not_written_over() {
        static CUTS: Cuts = Cuts {
            at: [const { UnsafeCell::new(NO_CUT) }; 2],
            readers: [const { AtomicU32::new(0) }; 2],
            now: AtomicUsize::new(0),
        };
        assert!(CUTS.write(|c| c.id = 1));
        CUTS.with(|c| {
            assert_eq!(c.id, 1);
            // A new one while this one is read: beside it. Another yet: not until it is let go.
            assert!(CUTS.write(|c| c.id = 2));
            assert!(!CUTS.write(|c| c.id = 3));
            assert_eq!(c.id, 1);
        });
        assert_eq!(CUTS.with(|c| c.id), 2);
        assert!(CUTS.write(|c| c.id = 3));
        assert_eq!(CUTS.with(|c| c.id), 3);
    }

    #[test]
    fn what_is_drawn_together_is_at_the_joint() {
        // A hand turned a quarter, 0.4 m to the side.
        let hand = [0.0, -1.0, 0.0, 0.4, 1.0, 0.0, 0.0, 0.1, 0.0, 0.0, 1.0, 1.2];
        let to = [0.5, 0.2, 1.1];
        let m = together(&hand, to);
        for v in [[0.0, 0.0, 0.0], [0.6, -0.3, 1.8], [-1.0, 1.0, 0.0]] {
            for r in 0..3 {
                let at = (0..3).map(|c| m[4 * r + c] * v[c]).sum::<f32>() + m[4 * r + 3];
                assert!((at - to[r]).abs() < 1e-4);
            }
        }
        // Turned as the hand: the light falls on it as on the hand.
        assert!(m[4] > 0.0 && m[1] < 0.0);
    }

    #[test]
    fn off_is_off_at_once() {
        HANDLER.store(0x1000, Ordering::Release);
        ASKED.store(5_000_000, Ordering::Relaxed);
        assert!(asked(5_000_000 + ASKED_US - 1));
        // The timer stopped: it lapses by itself.
        assert!(!asked(5_000_000 + ASKED_US));
        off();
        assert!(!asked(5_000_001) && !asked(1));
        assert!(on(0x1000).is_none() && on(0).is_none());
    }
}
