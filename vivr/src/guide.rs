//! Rings of light where a hand has something to do (`guides`, 0.9.180): with few rounds left,
//! where the magazine is taken and then where it goes into the gun; and the door or the loose
//! thing in reach. The idea (help that glows on the parts to use) is GTAVXR's; none of its code
//! was seen. The host (0.5.42) draws them, each eye its own, over the picture of the same frame:
//! here only their places go out, in the headset's space (`Local\VivrMarks1`, see its marks.rs).

use core::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::math::Vec3;

static ON: AtomicBool = AtomicBool::new(true);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub const NAME: &str = "Local\\VivrMarks1";
const MAGIC: u32 = 0x314B_5256; // "VRK1"
/// So many marks a host takes, from version 6 on and before it.
const MOST: usize = 6;
const MOST_WAS: usize = 4;

static BLOCK: AtomicUsize = AtomicUsize::new(0);
static SHOWN: AtomicU32 = AtomicU32::new(0);

pub fn set_block(base: usize) {
    BLOCK.store(base, Ordering::Release);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// In the headset's space (OpenXR LOCAL, m).
    pub at: [f32; 3],
    pub radius: f32,
    /// 0: go there; 1: the hand is there; 2: what is seen in a scope (scope.rs); 3 to 5: what the
    /// phone points at ([`AIM`], [`AIM_ON`], [`BEAM`]); 6: the gun's dot ([`DOT`]); 7: [`WIRE`]; 8:
    /// [`FACE`]; 9: [`HAND`]; 10: [`AIM_SOON`]. Of 0 and 1, above the low byte, how much there is of it ([`Fade`]).
    pub kind: u32,
}

/// The end of the phone's line (phoneaim.rs), the same on a vehicle, and where its beam starts (the
/// radius: half the beam's width).
pub const AIM: u32 = 3;
pub const AIM_ON: u32 = 4;
pub const BEAM: u32 = 5;
/// The same on a vehicle that cannot be scanned yet ([`soon`]).
pub const AIM_SOON: u32 = 10;
/// The dot where the gun's shot lands (aimdot.rs): above the low byte how solid it is, in hundredths;
/// the radius is for each metre that it is away.
pub const DOT: u32 = 6;

/// A wire in a hotwire (wires.rs): two marks, its two ends, the radius half its width. Above the low byte
/// its colour (bit 8: 0 red, 1 green), bit 9 that its bare end glows (a hand can take it), and from bit 16 on half the side (mm) of the spark at the second one (0: none).
pub const WIRE: u32 = 7;

/// With the end of the phone's line: the way the surface looks that its mark lies on, in the place of a
/// place (headset's space, length 1; the radius says nothing). A host that does not know it turns the
/// mark to the eyes, so it needs no version of its own.
pub const FACE: u32 = 8;

/// Where a hand is that cannot be drawn itself (wires.rs).
pub const HAND: u32 = 9;

/// Once a hook call: the marks for the frame turned with the head pose `pose` (none: all go).
pub fn publish(pose: u32, marks: impl Iterator<Item = Mark>) {
    let b = BLOCK.load(Ordering::Acquire);
    if b == 0 {
        return;
    }
    // SAFETY: the host's block, mapped for the life of the process; every offset below is inside it: 32
    // bytes and 20 for each mark that its version takes.
    unsafe {
        let wr = |off: usize, v: u32| core::ptr::write_volatile((b + off) as *mut u32, v);
        let rd = |off: usize| core::ptr::read_volatile((b + off) as *const u32);
        if rd(0) != MAGIC {
            return;
        }
        let seq = rd(8).wrapping_add(1) | 1;
        wr(8, seq);
        fence(Ordering::SeqCst);
        let most = if rd(4) >= 6 { MOST } else { MOST_WAS };
        let mut n = 0;
        {
            // (Kind 2 is the scope's place, not a ring: scope.rs has its own setting; and so has the
            // phone's aim, kinds 3 to 5, 8 and 10, the gun's dot, 6, the wires, 7, and the hands at them, 9.)
            for m in marks
                .filter(|m| on() || m.kind & 0xff >= crate::scope::KIND)
                .take(most)
            {
                let at = 32 + 20 * n;
                for (k, v) in m.at.iter().chain([&m.radius]).enumerate() {
                    wr(at + 4 * k, v.to_bits());
                }
                wr(at + 16, m.kind);
                n += 1;
            }
        }
        wr(12, pose);
        wr(16, n as u32);
        fence(Ordering::SeqCst);
        wr(8, seq.wrapping_add(1));
        if n > 0 {
            SHOWN.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// What each hand has in reach (the home thread, door.rs and grab.rs): where (world), and when.
static NEAR: [[AtomicU32; 3]; 2] = [const { [const { AtomicU32::new(0) }; 3] }; 2];
static NEAR_US: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
const FRESH_US: u64 = 150_000;
/// The hand is there, or still on its way ([`set_ring`]).
static THERE: [AtomicBool; 2] = [const { AtomicBool::new(true) }; 2];

/// As [`set_near`], for a place that is shown from further off (carhandle.rs): `there`: the hand is at it.
pub fn set_ring(k: usize, at: Vec3, there: bool, now_us: u64) {
    put_near(k, Some(at), there, now_us);
}

pub fn set_near(k: usize, at: Option<Vec3>, now_us: u64) {
    put_near(k, at, true, now_us);
}

fn put_near(k: usize, at: Option<Vec3>, there: bool, now_us: u64) {
    let Some(at) = at.filter(|a| on() && a.is_finite()) else {
        NEAR_US[k].store(0, Ordering::Release);
        return;
    };
    for (to, v) in NEAR[k].iter().zip([at.x, at.y, at.z]) {
        to.store(v.to_bits(), Ordering::Relaxed);
    }
    THERE[k].store(there, Ordering::Relaxed);
    NEAR_US[k].store(now_us, Ordering::Release);
}

/// A ring comes and goes within this long (s).
const FADE_S: f32 = 0.15;
/// Further than this from where it was it is another one (m), and not stepped for so long it is over (us).
const OTHER_M: f32 = 0.30;
const OVER_US: u64 = 300_000;

/// A ring that comes and goes by degrees, where it is in the world: its place (world), radius and kind.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    ring: (Vec3, f32, u32),
    level: f32,
    last_us: u64,
}

impl Fade {
    pub const NEW: Fade = Fade {
        ring: (Vec3::new(0.0, 0.0, 0.0), 0.0, 0),
        level: 0.0,
        last_us: 0,
    };

    /// One hook call: what is there now, and what is shown of it.
    pub fn step(&mut self, now: Option<(Vec3, f32, u32)>, now_us: u64) -> Option<(Vec3, f32, u32)> {
        let gap = now_us.saturating_sub(self.last_us);
        self.last_us = now_us;
        if gap > OVER_US {
            self.level = 0.0;
        }
        let part = gap.min(50_000) as f32 * 1.0e-6 / FADE_S;
        if let Some(ring) = now {
            if (ring.0 - self.ring.0).length() > OTHER_M {
                self.level = 0.0;
            }
            self.ring = ring;
            self.level = (self.level + part).min(1.0);
        } else {
            self.level = (self.level - part).max(0.0);
        }
        let (at, radius, kind) = self.ring;
        match (self.level * 100.0) as u32 {
            0 => None,
            part @ 1..=99 => Some((at, radius, kind | part << 8)),
            _ => Some((at, radius, kind)),
        }
    }
}

/// Whether the host knows how much there is of a ring.
pub fn has_fade() -> bool {
    version_is(7)
}

/// Where, and whether the hand is there.
pub fn near(k: usize, now_us: u64) -> Option<(Vec3, bool)> {
    let at = NEAR_US[k].load(Ordering::Acquire);
    (at != 0 && now_us.saturating_sub(at) < FRESH_US).then(|| {
        let [x, y, z] = [0, 1, 2].map(|i| f32::from_bits(NEAR[k][i].load(Ordering::Relaxed)));
        (Vec3::new(x, y, z), THERE[k].load(Ordering::Relaxed))
    })
}

/// Whether the host can show what a scope sees (0.5.47 on: its block's version).
pub fn has_scope() -> bool {
    version_is(2)
}

/// Whether the host shows what the phone points at, in the world.
pub fn has_aim() -> bool {
    version_is(3)
}

/// The kind of the line's end on a vehicle that cannot be scanned yet: an amber ring; with an older host
/// the dot for anything else, which is no green either.
pub fn soon() -> u32 {
    if version_is(6) {
        AIM_SOON
    } else {
        AIM
    }
}

/// Whether the host shows the gun's dot in the world.
pub fn has_dot() -> bool {
    version_is(4)
}

/// Whether the host shows the wires of a hotwire.
pub fn has_wires() -> bool {
    version_is(5)
}

/// Whether the host shows a hand's place ([`HAND`]).
pub fn has_hands() -> bool {
    version_is(6)
}

/// Whether the host's block is there, of this version or a later one.
fn version_is(least: u32) -> bool {
    let b = BLOCK.load(Ordering::Acquire);
    // SAFETY: as in `publish`.
    b != 0
        && unsafe {
            core::ptr::read_volatile(b as *const u32) == MAGIC
                && core::ptr::read_volatile((b + 4) as *const u32) >= least
        }
}

/// For the log.
pub fn note() -> alloc::string::String {
    alloc::format!(
        " | guides {}: the host's block {}, {} frames with one; {} times at a scope, {} frames",
        if on() { "on" } else { "off" },
        if BLOCK.load(Ordering::Relaxed) != 0 {
            "open"
        } else {
            "not there"
        },
        SHOWN.load(Ordering::Relaxed),
        crate::scope::TIMES.load(Ordering::Relaxed),
        crate::viewport::scoped()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_comes_and_goes_by_degrees_where_it_is() {
        let at = Vec3::new(10.0, 20.0, 3.0);
        let ring = Some((at, 0.04, 1));
        let (mut f, mut now) = (Fade::NEW, 1_000_000);
        let mut step = |f: &mut Fade, ring| {
            now += 10_000;
            f.step(ring, now)
        };
        let part = |m: Option<(Vec3, f32, u32)>| match m.map(|m| m.2 >> 8) {
            None => 0,
            Some(0) => 100,
            Some(part) => part,
        };
        assert_eq!(f.step(None, 1_000_000), None);
        let mut was = 0;
        for _ in 0..16 {
            let m = step(&mut f, ring);
            assert!(m.is_none_or(|m| m.0 == at && m.1 == 0.04 && m.2 & 0xff == 1));
            assert!(part(m) > was || was == 100, "{was}");
            was = part(m);
        }
        assert_eq!(was, 100);
        // Gone: in the same place, less and less of it.
        for _ in 0..14 {
            let m = step(&mut f, None);
            assert!(m.is_some_and(|m| m.0 == at) && part(m) < was);
            was = part(m);
        }
        assert!((0..3).any(|_| step(&mut f, None).is_none()));
        // Another one, elsewhere: it begins anew, and nothing of the one before goes there.
        (0..20).for_each(|_| {
            step(&mut f, ring);
        });
        let there = at + Vec3::new(1.0, 0.0, 0.0);
        assert!(part(step(&mut f, Some((there, 0.04, 0)))) < 10);
        // Not looked at for long: nothing is left.
        (0..20).for_each(|_| {
            step(&mut f, ring);
        });
        assert_eq!(f.step(None, 60_000_000), None);
    }
}
