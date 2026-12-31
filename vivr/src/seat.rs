//! The seat of the vehicle, for the host: where the headset was when the player sat down and
//! which way the vehicle's front is, both in the headset's space (OpenXR LOCAL). With them the
//! host can hang something in the cabin that stays where it is as the head moves (the radar on
//! the dash, its `ui_dash`).
//!
//! The block `Local\VivrSeat1` ("VRS1", 64 bytes, made by the host): 0 magic, 4 version,
//! 8 sequence (odd while it is written), 12 state (0 none, 1 seated), 16 the seat x, y, z (m, f32),
//! 28 the front's x and z (f32, a unit vector on the floor).

use core::sync::atomic::{fence, AtomicUsize, Ordering};

pub const NAME: &str = "Local\\VivrSeat1";
pub const SIZE: usize = 64;
const MAGIC: u32 = 0x3153_5256; // "VRS1"

static BLOCK: AtomicUsize = AtomicUsize::new(0);

pub fn set_block(base: usize) {
    BLOCK.store(base, Ordering::Release);
}

/// Once a hook call in a vehicle: the seat and the front (none: not seated yet, or no longer).
pub fn publish(seat: Option<([f32; 3], [f32; 2])>) {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return;
    }
    // SAFETY: the host's block of SIZE bytes, mapped for the life of the process; every offset
    // below is inside it.
    unsafe {
        let wr = |off: usize, v: u32| core::ptr::write_volatile((b + off) as *mut u32, v);
        let rd = |off: usize| core::ptr::read_volatile((b + off) as *const u32);
        if rd(0) != MAGIC {
            return;
        }
        let Some((at, front)) = seat else {
            // Nothing to take back: one word, and only when it says otherwise.
            if rd(12) != 0 {
                wr(12, 0);
            }
            return;
        };
        let seq = rd(8).wrapping_add(1) | 1;
        wr(8, seq);
        fence(Ordering::SeqCst);
        for (k, v) in at.iter().chain(front.iter()).enumerate() {
            wr(16 + 4 * k, v.to_bits());
        }
        wr(12, 1);
        fence(Ordering::SeqCst);
        wr(8, seq.wrapping_add(1));
    }
}
