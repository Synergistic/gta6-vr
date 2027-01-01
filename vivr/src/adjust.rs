//! Each weapon moved and turned in the right hand to the player's liking (0.9.204, VR menu >
//! Settings > Weapons > Weapon in hand). The game's own hold of the weapon ([`crate::pose`], `gh_hold`) is
//! what the values start from; they are kept per weapon in the mod's store, as the holds are.
//!
//! That a VR player needs this, and from the headset, is **LarpCity VR**'s idea (0.9.340, by
//! Rivas1985, GPL-3.0-or-later, `weapon_calib.rs`); this is written anew for this mod's holds, and
//! its values are not interchangeable with those.
//!
//! In the axes of the weapon's bone in the hand: x along the barrel, y the weapon's up, z its
//! right. Written on the home thread, read on every pose call without waiting.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

use viper_rt::math::Vec3;

/// Ahead, up, right (cm), then muzzle up, muzzle to the right, rolled to the right (degrees).
pub type Values = [f32; 6];

pub const KEYS: [&str; 6] = [
    "adj_ahead",
    "adj_up",
    "adj_right",
    "adj_tilt",
    "adj_turn",
    "adj_roll",
];
pub const MOST_CM: f32 = 15.0;
pub const MOST_DEG: f32 = 45.0;

const SLOTS: usize = 64;

struct Slot {
    hash: AtomicU32,
    v: [AtomicU32; 6],
}

static TABLE: [Slot; SLOTS] = [const {
    Slot {
        hash: AtomicU32::new(0),
        v: [const { AtomicU32::new(0) }; 6],
    }
}; SLOTS];

fn slot(hash: u32) -> Option<&'static Slot> {
    if hash == 0 {
        return None;
    }
    TABLE
        .iter()
        .take_while(|s| s.hash.load(Ordering::Acquire) != 0)
        .find(|s| s.hash.load(Ordering::Relaxed) == hash)
}

/// The values of a weapon (all 0: as the game holds it). Any thread, no waiting.
pub fn of(hash: u32) -> Values {
    slot(hash).map_or([0.0; 6], |s| {
        core::array::from_fn(|i| f32::from_bits(s.v[i].load(Ordering::Relaxed)))
    })
}

fn clean(v: Values) -> Values {
    core::array::from_fn(|i| {
        let most = if i < 3 { MOST_CM } else { MOST_DEG };
        if v[i].is_finite() {
            v[i].clamp(-most, most)
        } else {
            0.0
        }
    })
}

/// Sets a weapon's values (home thread only); `false`: no room left.
pub fn set(hash: u32, v: Values) -> bool {
    let v = clean(v);
    if hash == 0 {
        return false;
    }
    if let Some(s) = slot(hash) {
        for (to, x) in s.v.iter().zip(v) {
            to.store(x.to_bits(), Ordering::Relaxed);
        }
        return true;
    }
    let Some(s) = TABLE.iter().find(|s| s.hash.load(Ordering::Relaxed) == 0) else {
        return false;
    };
    for (to, x) in s.v.iter().zip(v) {
        to.store(x.to_bits(), Ordering::Relaxed);
    }
    s.hash.store(hash, Ordering::Release);
    true
}

/// As kept in the store: six numbers.
pub fn word(v: Values) -> String {
    let v: Vec<String> = v.iter().map(|x| alloc::format!("{x:.2}")).collect();
    v.join(",")
}

pub fn parse(s: &str) -> Option<Values> {
    let mut out = [0.0; 6];
    let mut n = 0;
    for x in s.split(',') {
        *out.get_mut(n)? = x.trim().parse::<f32>().ok().filter(|x| x.is_finite())?;
        n += 1;
    }
    (n == 6).then(|| clean(out))
}

fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    crate::quat_mul(a, b)
}

fn turned(q: [f32; 4], v: Vec3) -> Vec3 {
    let u = Vec3::new(q[0], q[1], q[2]);
    let c = |a: Vec3, b: Vec3| {
        Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    };
    let t = c(u, v) * 2.0;
    v + t * q[3] + c(u, t)
}

/// The hold (the bone's turn and place in the hand's axes) with a weapon's values on it; `None`:
/// it has none, the hold is right as it is.
pub fn on_hold(hash: u32, q: [f32; 4], t: Vec3) -> Option<([f32; 4], Vec3)> {
    let v = of(hash);
    if v == [0.0; 6] {
        return None;
    }
    let (q2, t2) = apply(v, q, t);
    (t2.is_finite() && q2.iter().all(|x| x.is_finite())).then_some((q2, t2))
}

fn apply(v: Values, q: [f32; 4], t: Vec3) -> ([f32; 4], Vec3) {
    let about = |axis: usize, deg: f32| crate::axis_quat(axis, deg.to_radians());
    // Muzzle to the right is x towards z, against the turn about y.
    let a = mul(mul(about(1, -v[4]), about(2, v[3])), about(0, v[5]));
    let moved = Vec3::new(v[0], v[1], v[2]) * 0.01;
    (mul(q, a), t + turned(q, moved))
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: Vec3 = Vec3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    const Y: Vec3 = Vec3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    #[test]
    fn each_value_goes_its_own_way() {
        let q = [0.0, 0.0, 0.0, 1.0];
        let zero = Vec3::new(0.0, 0.0, 0.0);
        let with = |i: usize, v: f32| {
            let mut a = [0.0; 6];
            a[i] = v;
            apply(a, q, zero)
        };
        assert!((with(0, 2.0).1 - X * 0.02).length() < 1e-6);
        assert!((with(1, 2.0).1 - Y * 0.02).length() < 1e-6);
        assert!((with(2, 2.0).1 - Vec3::new(0.0, 0.0, 0.02)).length() < 1e-6);
        // Muzzle up, muzzle right, top to the right.
        assert!(turned(with(3, 10.0).0, X).y > 0.17);
        assert!(turned(with(4, 10.0).0, X).z > 0.17);
        assert!(turned(with(5, 10.0).0, Y).z > 0.17);
        // The turn is about the hand: the place stays.
        assert!(with(4, 30.0).1.length() < 1e-6);
    }

    #[test]
    fn it_moves_along_the_weapon_however_it_is_held() {
        // Held with the barrel along the hand's y.
        let q = crate::axis_quat(2, core::f32::consts::FRAC_PI_2);
        let (q2, t2) = apply([1.0, 0.0, 0.0, 0.0, 0.0, 0.0], q, X);
        assert_eq!(q, q2);
        assert!((t2 - Vec3::new(1.0, 0.01, 0.0)).length() < 1e-6);
    }

    #[test]
    fn values_are_kept_per_weapon_and_within_reach() {
        let (a, b) = (0x1111_0001, 0x1111_0002);
        assert!(on_hold(a, [0.0, 0.0, 0.0, 1.0], X).is_none());
        assert!(set(a, [1.0, 99.0, 0.0, -99.0, f32::NAN, 5.0]) && !set(0, [1.0; 6]));
        assert_eq!(of(a), [1.0, MOST_CM, 0.0, -MOST_DEG, 0.0, 5.0]);
        assert_eq!(of(b), [0.0; 6]);
        assert_eq!(parse(&word(of(a))), Some(of(a)));
        assert!(set(a, [0.0; 6]) && on_hold(a, [0.0, 0.0, 0.0, 1.0], X).is_none());
        assert!(parse("1,2,3").is_none() && parse("1,2,3,4,5,6,7").is_none());
        assert!(parse("1,2,x,4,5,6").is_none());
    }
}
