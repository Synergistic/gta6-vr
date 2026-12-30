//! Whose hands hold the gun (0.9.207). Jason's and Lucia's hands are not the same bones: what is
//! learnt of a gun in one's hand (its hold, the fingers on it) puts it wrong in the other's. Until
//! 0.9.206 both shared one entry per gun in the store, so each spoilt the other's, and a gun sat
//! askew in the hand after the player had changed characters. Here: which body is played, the
//! store's keys of each, and what is known beforehand of the pistols, which the game holds all
//! alike: those are not learnt any more, so no odd pose of the game can move them.

use alloc::string::String;
use core::sync::atomic::{AtomicU32, Ordering};

/// The head bone's place in the skeleton tells the bodies apart (596 bones: 220; 560 bones: 218).
pub const LUCIA: u32 = 220;
pub const JASON: u32 = 218;

/// The body played now (0: not known yet), and the one whose holds are loaded.
static NOW: AtomicU32 = AtomicU32::new(0);
static LOADED: AtomicU32 = AtomicU32::new(0);

/// The player's skeleton has been found; its head bone.
pub fn set(head: u32) {
    NOW.store(head, Ordering::Release);
}

/// The body whose holds have to be read from the store now, if another one than those loaded.
pub fn to_load() -> Option<u32> {
    let now = NOW.load(Ordering::Acquire);
    (now != 0 && now != LOADED.load(Ordering::Acquire)).then_some(now)
}

pub fn loaded(body: u32) {
    LOADED.store(body, Ordering::Release);
}

/// The body played, if its holds are the ones loaded: only then is a hold learnt, used or kept.
pub fn ready() -> Option<u32> {
    let now = NOW.load(Ordering::Acquire);
    (now != 0 && now == LOADED.load(Ordering::Acquire)).then_some(now)
}

/// The store's key of `what` for a body.
///
/// (0.9.209) Lucia's have her number too. The old entries, without one, are left alone and not read:
/// both characters learnt them, and one that is Jason's never mended in her hand, as every good look
/// is further from it than what counts as odd (pose.rs, `GH_ODD_M`).
pub fn key(body: u32, what: &str) -> String {
    alloc::format!("b{body}.{what}")
}

/// A pistol held as the game holds them all: the gun's bone in the hand (turn, place in m) and
/// the fingers (thumb first as in the skeleton: finger, joint, turn below its parent).
pub struct Pistol {
    pub body: u32,
    pub q: [f32; 4],
    pub t: [f32; 3],
    pub fingers: [f32; 80],
}

/// Measured in the game. Lucia's (13 to 26-12-2026): eight pistols within 0.4 degrees, 1 mm and, their
/// fingers, 1 degree of these.
const PISTOLS: [Pistol; 2] = [
    Pistol {
        body: LUCIA,
        q: [0.1695, 0.1478, -0.0005, 0.9744],
        t: [0.0785, 0.0133, -0.0354],
        #[rustfmt::skip]
        fingers: [
            -0.1845, 0.2192, 0.2572, 0.9229, 0.0098, -0.0085, -0.2344, 0.9721,
            0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
            0.6569, 0.0856, 0.0507, 0.7474, 0.0633, -0.0395, -0.0961, 0.9926,
            0.0024, 0.0173, -0.0717, 0.9973, -0.0001, 0.0175, -0.0673, 0.9976,
            0.7310, 0.0067, -0.0177, 0.6821, 0.0584, -0.0063, -0.3759, 0.9248,
            0.0168, -0.0067, -0.5995, 0.8001, 0.0009, -0.0124, -0.5395, 0.8419,
            0.7427, 0.0060, -0.0861, 0.6640, 0.0503, 0.0067, -0.3576, 0.9325,
            -0.0027, -0.0008, -0.5350, 0.8448, 0.0004, 0.0010, -0.5126, 0.8586,
            0.8208, -0.0177, -0.1421, 0.5529, -0.0594, -0.0063, -0.2639, 0.9627,
            -0.0164, 0.0059, -0.4309, 0.9022, 0.0072, 0.0137, -0.3168, 0.9484,
        ],
    },
    // Jason's (30-12-2026): the hold alike to the last figure on four pistols (the K17, the ES9,
    // the ES18, the Nipper); the fingers from the ES9, 40 looks.
    Pistol {
        body: JASON,
        q: [0.1655, 0.1589, -0.0146, 0.9732],
        t: [0.0817, 0.0257, -0.0290],
        #[rustfmt::skip]
        fingers: [
            -0.1259, 0.1865, 0.315, 0.922, 0.0114, -0.0007, -0.3433, 0.9391,
            0.0, 0.0, 0.0095, 1.0, 0.0, 0.0, 0.0, 1.0,
            0.6585, 0.0856, 0.0507, 0.7459, -0.0588, 0.0663, 0.0995, -0.9911,
            0.0015, 0.0174, -0.123, 0.9923, 0.0, 0.0174, 0.0023, 0.9998,
            0.731, 0.0067, -0.0177, 0.6821, 0.0199, 0.0351, -0.5154, 0.856,
            -0.0168, 0.0066, 0.5924, -0.8054, -0.0011, 0.0132, 0.5816, -0.8133,
            0.7427, 0.006, -0.0861, 0.664, 0.0742, 0.0053, -0.4811, 0.8735,
            0.0028, 0.0007, 0.5515, -0.8342, 0.0003, 0.0007, -0.5658, 0.8246,
            0.8208, -0.0177, -0.1421, 0.5529, -0.028, -0.0346, -0.4938, 0.8684,
            0.017, -0.0042, 0.3395, -0.9405, -0.0048, -0.0181, 0.6064, -0.7949,
        ],
    },
];

/// The fingers round a long gun's grip, for the guns whose own are not learnt yet in the hand of
/// the body played: four long guns of Lucia's are within 1 degree of these but for the index.
/// (Without them the fingers of a hand that does not squeeze the controller stood open.)
#[rustfmt::skip]
const LONG: [f32; 80] = [
    -0.1883, 0.2426, 0.2912, 0.9060, 0.0067, -0.0165, -0.3027, 0.9529,
    0.0000, 0.0000, 0.0092, 1.0000, 0.0000, 0.0000, 0.0000, 1.0000,
    0.8285, 0.0395, 0.0502, 0.5564, -0.0801, -0.1001, 0.0311, 0.9913,
    -0.0032, 0.0090, 0.4116, -0.9113, -0.0047, -0.0082, -0.4448, 0.8956,
    0.7918, -0.0008, -0.0236, 0.6103, 0.0365, -0.0909, -0.3908, 0.9152,
    -0.0007, -0.0168, -0.6696, 0.7425, -0.0122, -0.0075, -0.4706, 0.8822,
    0.7928, -0.0061, -0.1160, 0.5983, 0.0298, -0.0316, -0.3775, 0.9250,
    0.0044, -0.0059, -0.6278, 0.7783, -0.0109, 0.0059, -0.4792, 0.8776,
    0.8067, -0.0143, -0.1848, 0.5612, -0.0168, 0.0116, -0.3302, 0.9437,
    0.0151, 0.0113, -0.5241, 0.8514, 0.0095, 0.0096, -0.5002, 0.8658,
];

/// The fingers on `hash` in the hand of `body` until its own are learnt: a revolver's as on that
/// body's pistols, a long gun's as on [`LONG`]. None for what is not one of the known guns.
pub fn usual(body: u32, hash: u32) -> Option<&'static [f32; 80]> {
    let g = crate::arsenal::of(hash)?;
    if g.feel == 1 || g.short {
        return PISTOLS.iter().find(|p| p.body == body).map(|p| &p.fingers);
    }
    Some(&LONG)
}

/// The stun gun is in the table as a pistol, but its hold was not measured.
const SHOCKER: u32 = 0xF591_E1D5;

/// What is known of `hash` in the hand of `body`, if it is one of those pistols.
pub fn pistol(body: u32, hash: u32) -> Option<&'static Pistol> {
    let g = crate::arsenal::of(hash)?;
    if !(g.feel == 1 && g.magazine) || hash == SHOCKER {
        return None;
    }
    PISTOLS.iter().find(|p| p.body == body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_body_has_its_own_keys_and_pistols() {
        crate::arsenal::fill();
        assert_eq!(key(LUCIA, "grip."), "b220.grip.");
        assert_eq!(key(JASON, "grip."), "b218.grip.");
        for h in [0x362C_337E, 0x5875_B5DC, 0xA0F6_D6A7, 0xB46F_4EFE] {
            assert!(pistol(LUCIA, h).is_some() && pistol(JASON, h).is_some());
        }
        // A revolver, a rifle, the stun gun, a flare gun, no gun, a body not measured.
        for h in [0x6390_0E61, 0x298D_4E30, SHOCKER, 0xCECD_88AB, 0] {
            assert!(pistol(LUCIA, h).is_none());
        }
        assert!(pistol(7, 0x362C_337E).is_none());
        // Any known gun has fingers to begin with; what is not a gun has none.
        assert_eq!(usual(JASON, 0x298D_4E30), Some(&LONG));
        assert_eq!(usual(JASON, 0x6390_0E61), Some(&PISTOLS[1].fingers));
        assert!(usual(JASON, 0x77).is_none() && usual(7, 0x6390_0E61).is_none());
        for j in LONG.chunks(4) {
            let n: f32 = j.iter().map(|v| v * v).sum();
            assert!((n - 1.0).abs() < 0.01, "{j:?}");
        }
        for p in &PISTOLS {
            let n: f32 = p.q.iter().map(|v| v * v).sum();
            assert!((n - 1.0).abs() < 0.01);
            for j in p.fingers.chunks(4) {
                let n: f32 = j.iter().map(|v| v * v).sum();
                assert!((n - 1.0).abs() < 0.01, "{j:?}");
            }
        }
    }
}
