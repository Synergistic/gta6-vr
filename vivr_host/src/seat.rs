//! The seat of the vehicle the player is in, as the mod says it (its seat.rs): where the headset
//! was when the player sat down and which way the vehicle's front is, in the headset's space
//! (OpenXR LOCAL). What is hung from them stays where it is in the cabin as the head moves: the
//! radar on the dash (`ui_dash`, xr.rs).
//!
//! The block `Local\VivrSeat1` ("VRS1", 64 bytes): 0 magic, 4 version, 8 sequence (odd while it is
//! written), 12 state (0 none, 1 seated), 16 the seat x, y, z (m, f32), 28 the front's x and z
//! (f32, a unit vector on the floor). An older mod never writes it: there is no seat then.

use std::sync::atomic::{fence, AtomicUsize, Ordering};

pub(crate) const MAGIC: u32 = 0x3153_5256; // "VRS1"
pub(crate) const SIZE: usize = 64;

static BLOCK: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn set_block(at: usize) {
    BLOCK.store(at, Ordering::Release);
}

pub(crate) fn has_block() -> bool {
    BLOCK.load(Ordering::Acquire) != 0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seat {
    pub at: [f32; 3],
    pub front: [f32; 2],
}

/// The seat the mod last told of, if the player is in one.
pub(crate) fn read() -> Option<Seat> {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return None;
    }
    // SAFETY: our own mapping of SIZE bytes, never unmapped; every offset below is inside it.
    let rd = |off: usize| unsafe { std::ptr::read_volatile((b + off) as *const u32) };
    for _ in 0..3 {
        let seq = rd(8);
        if seq & 1 != 0 {
            continue;
        }
        fence(Ordering::SeqCst);
        let state = rd(12);
        let f = |k: usize| f32::from_bits(rd(16 + 4 * k));
        let seat = Seat {
            at: [f(0), f(1), f(2)],
            front: [f(3), f(4)],
        };
        fence(Ordering::SeqCst);
        if rd(8) == seq {
            return (state == 1).then_some(seat);
        }
    }
    None
}
