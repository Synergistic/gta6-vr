//! Shotguns whose barrels tip open, opened and shut by hand (0.9.204, `break_open`). The left hand
//! holds the barrels as ever; with room in the gun and the left grip closed, pulling them down
//! opens it. Open, the gun does not fire (`GAME_NO_FIRE`, action.rs), its barrels hang down and
//! shells go in one by one from the belt (twohand.rs); lifting the barrels with the left hand shuts
//! it. The game's reload control opens and shuts it as well.
//!
//! How far barrels tip and about what (32 degrees, a bone called hinge or pivot, else a little
//! ahead of and under the chambers), and which bones tip, are from **larp-vr** 0.9.43 by
//! egaliTechnology and Rivas1985's **LarpCity VR** 0.9.340 (`gunplay.rs`, `Drum`, `mech` and
//! `find_parts`, GPL-3.0-or-later). The gestures are this mod's own (theirs opens with a button).
//!
//! In a gun's axes, as in action.rs: x along the barrel, y to its left, z up, from its bone.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use viper_rt::math::Vec3;

/// The barrels' whole way down (degrees).
pub const MOST_DEG: f32 = 32.0;
/// Pulled this far down in one go, the gun opens; an empty one sooner.
const PULL_DEG: f32 = 20.0;
const PULL_EMPTY_DEG: f32 = 14.0;
/// Slower than this it is only aiming: the hand's height on the barrels is learnt again (s).
const AIMING_S: f32 = 0.8;
/// Lifted to here, the gun is shut.
const SHUT_DEG: f32 = 8.0;
/// Let go of, the barrels fall open this fast (degrees a second).
const FALL_DEG_S: f32 = 220.0;
/// A hand lifts them from below: no more above them than this (degrees).
const UNDER_DEG: f32 = 6.0;
/// Where along the barrels a hand can move them (m from the hinge, `AHEAD_M` of them ahead of it:
/// the hand that puts a shell in is behind it), and how far to a side.
const AHEAD_M: f32 = 0.04;
const REACH_M: (f32, f32) = (0.10, 0.75);
const ASIDE_M: f32 = 0.14;
/// The hand's height on shut barrels when it was not learnt (degrees from the hinge), and the
/// limits of what is learnt.
const AT_REST_DEG: f32 = -8.0;
const REST_DEG: (f32, f32) = (-30.0, 30.0);
/// Not told for this long, the gun is put away: shut.
const STALE_US: u64 = 1_000_000;
/// A press of the reload control waits this long for the hands' next call.
const PRESS_US: u64 = 200_000;

static ON: AtomicBool = AtomicBool::new(true);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}
pub fn on() -> bool {
    // (Off in Gamepad mode, control.rs.)
    crate::control::gesture(ON.load(Ordering::Relaxed))
}

/// What one pose call sees.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// The left palm on the gun, as its controller is.
    pub palm: Vec3,
    pub hinge: Vec3,
    /// The left grip is closed; that hand holds the gun; it has a shell.
    pub grip: bool,
    pub holds: bool,
    pub carried: bool,
    /// There is room for shells and some to put in; not one is in.
    pub room: bool,
    pub empty: bool,
    /// The reload control was pressed.
    pub button: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    Nothing,
    Opened,
    Shut,
}

/// The barrels of the gun in the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break {
    pub open: bool,
    /// How far down they are.
    pub deg: f32,
    /// The hand's height on them shut, once it holds them with its grip closed.
    rest: Option<f32>,
    /// The hand that opened them has not let go yet.
    pub grasped: bool,
    /// The hand is under them.
    pub under: bool,
    /// Opened by the button: they fall past the hand, which lifts them only afterwards.
    falling: bool,
    gun: u32,
    time_us: u64,
}

impl Break {
    pub const NEW: Break = Break {
        open: false,
        deg: 0.0,
        rest: None,
        grasped: false,
        under: false,
        falling: false,
        gun: 0,
        time_us: 0,
    };

    pub fn step(&mut self, gun: u32, l: &Look, now_us: u64) -> Did {
        let dt = now_us.saturating_sub(self.time_us);
        if self.gun != gun || self.time_us == 0 || dt > STALE_US {
            *self = Break { gun, ..Break::NEW };
        }
        self.time_us = now_us.max(1);
        let dt = (dt as f32 * 1.0e-6).min(0.1);
        let d = l.palm - l.hinge;
        let far = libm::sqrtf(d.x * d.x + d.z * d.z);
        let at_them = d.is_finite()
            && d.x > AHEAD_M
            && (REACH_M.0..REACH_M.1).contains(&far)
            && d.y.abs() < ASIDE_M;
        // How high the hand is, seen from the hinge.
        let high = libm::atan2f(d.z, d.x.max(0.02)).to_degrees();
        if !self.open {
            if l.button && l.room {
                (self.open, self.falling) = (true, true);
                return Did::Opened;
            }
            if !(l.holds && l.grip && l.room && at_them) {
                self.rest = None;
                return Did::Nothing;
            }
            let rest = self.rest.get_or_insert(high);
            let down = *rest - high;
            if down >= if l.empty { PULL_EMPTY_DEG } else { PULL_DEG } {
                self.rest = Some(crate::within(*rest, REST_DEG.0, REST_DEG.1));
                (self.open, self.grasped, self.under) = (true, true, true);
                self.deg = down.min(MOST_DEG);
                return Did::Opened;
            }
            *rest += (high - *rest) * (dt / AIMING_S).min(1.0);
            return Did::Nothing;
        }
        if l.button {
            return self.shut();
        }
        // Where the hand would have them.
        let to = (self.rest.unwrap_or(AT_REST_DEG) - high).clamp(0.0, MOST_DEG);
        self.grasped &= l.grip && at_them;
        if self.grasped {
            self.deg = to;
        } else {
            self.falling &= self.deg < MOST_DEG;
            self.under = at_them
                && !l.carried
                && !self.falling
                && (self.under || to >= self.deg - UNDER_DEG);
            self.deg = (self.deg + FALL_DEG_S * dt).min(MOST_DEG);
            if self.under {
                self.deg = self.deg.min(to);
            }
        }
        if (self.grasped || self.under) && self.deg <= SHUT_DEG && to <= SHUT_DEG {
            return self.shut();
        }
        Did::Nothing
    }

    fn shut(&mut self) -> Did {
        *self = Break {
            gun: self.gun,
            time_us: self.time_us,
            ..Break::NEW
        };
        Did::Shut
    }
}

// --- The gun in the hand -------------------------------------------------------------------------

/// The gun that tips (hash; 0: the one in the hand does not) and its hinge (f32 bits).
static GUN: AtomicU32 = AtomicU32::new(0);
static HINGE: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// How far down they are (f32 bits), and when that was told while open (us; 0: shut).
static DEG: AtomicU32 = AtomicU32::new(0);
static OPEN_US: AtomicU64 = AtomicU64::new(0);
/// When the reload control went down (us; 0: it did not, or that was answered).
static BUTTON: AtomicU64 = AtomicU64::new(0);
/// Opened, shut (for the sounds), and how often for the log.
static DID: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static TIMES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

const FRESH_US: u64 = 200_000;

/// The hinge of the gun in the hand as its model says (home thread); `None`: it does not tip.
pub fn set_gun(hash: u32, hinge: Option<Vec3>) {
    let gun = if hinge.is_some() { hash } else { 0 };
    if GUN.load(Ordering::Acquire) == gun {
        return;
    }
    GUN.store(0, Ordering::Release);
    BUTTON.store(0, Ordering::Relaxed);
    if let Some(h) = hinge {
        for (to, v) in HINGE.iter().zip([h.x, h.y, h.z]) {
            to.store(v.to_bits(), Ordering::Relaxed);
        }
        GUN.store(gun, Ordering::Release);
    }
}

/// The hinge of `hash`, if the hand opens it.
pub fn hinge(hash: u32) -> Option<Vec3> {
    if !on() || hash == 0 || GUN.load(Ordering::Acquire) != hash {
        return None;
    }
    let [x, y, z] = [0, 1, 2].map(|i| f32::from_bits(HINGE[i].load(Ordering::Relaxed)));
    Some(Vec3::new(x, y, z)).filter(|v| v.is_finite())
}

/// The reload control went down (home thread). `false`: this gun has nothing to open.
pub fn press(hash: u32, now_us: u64) -> bool {
    let ours = hinge(hash).is_some();
    if ours {
        BUTTON.store(now_us.max(1), Ordering::Relaxed);
    }
    ours
}

/// Once: the reload control went down just now. (An old press, from before the hands were there to
/// answer it, opens nothing later.)
pub fn take_press(now_us: u64) -> bool {
    let at = BUTTON.swap(0, Ordering::Relaxed);
    at != 0 && now_us.saturating_sub(at) < PRESS_US
}

/// Keeps what a pose call did, for the others.
pub fn keep(b: &Break, did: Did, now_us: u64) {
    DEG.store(b.deg.to_bits(), Ordering::Relaxed);
    OPEN_US.store(if b.open { now_us.max(1) } else { 0 }, Ordering::Release);
    let i = match did {
        Did::Nothing => return,
        Did::Opened => 0,
        Did::Shut => 1,
    };
    DID[i].store(true, Ordering::Relaxed);
    TIMES[i].fetch_add(1, Ordering::Relaxed);
}

/// How far down the barrels of `hash` are to be seen (degrees); `None`: shut.
pub fn shown(hash: u32, now_us: u64) -> Option<f32> {
    let at = OPEN_US.load(Ordering::Acquire);
    (at != 0 && now_us.saturating_sub(at) < FRESH_US && hinge(hash).is_some())
        .then(|| f32::from_bits(DEG.load(Ordering::Relaxed)))
}

/// Whether `hash` is open, or was a moment ago with the hands not told since: it is not to fire.
pub fn open_lately(hash: u32, now_us: u64) -> bool {
    let at = OPEN_US.load(Ordering::Acquire);
    at != 0 && now_us.saturating_sub(at) < STALE_US && hinge(hash).is_some()
}

/// Once each: the gun was opened, was shut (home thread, for the sounds).
pub fn take_did() -> [bool; 2] {
    [0, 1].map(|i| DID[i].swap(false, Ordering::Relaxed))
}

/// For the log.
pub fn note() -> alloc::string::String {
    alloc::format!(
        " | barrels opened by hand ({}): opened {} times, shut {}, the gun's line lifted back {} times",
        if on() { "on" } else { "off" },
        TIMES[0].load(Ordering::Relaxed),
        TIMES[1].load(Ordering::Relaxed),
        crate::pose::R_LIFTED.load(Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 11_000;

    fn look(high: f32) -> Look {
        let a = high.to_radians();
        Look {
            palm: Vec3::new(0.3 * libm::cosf(a), 0.02, 0.3 * libm::sinf(a)),
            hinge: Vec3::new(0.0, 0.0, 0.0),
            grip: true,
            holds: true,
            carried: false,
            room: true,
            empty: false,
            button: false,
        }
    }

    /// The hand goes from `a` to `b` degrees in `ms`: what was done, if anything.
    fn go(b: &mut Break, t: &mut u64, l: Look, (from, to): (f32, f32), ms: u64) -> Did {
        let n = (ms * 1000 / DT).max(1);
        let mut out = Did::Nothing;
        for i in 0..=n {
            *t += DT;
            let palm = look(from + (to - from) * i as f32 / n as f32).palm;
            let did = b.step(7, &Look { palm, ..l }, *t);
            if did != Did::Nothing {
                assert_eq!(out, Did::Nothing);
                out = did;
            }
        }
        out
    }

    #[test]
    fn pulled_down_it_opens_and_lifted_it_shuts() {
        let (mut b, mut t, l) = (Break::NEW, 1, look(0.0));
        assert_eq!(go(&mut b, &mut t, l, (-6.0, -6.0), 300), Did::Nothing);
        assert_eq!(go(&mut b, &mut t, l, (-6.0, -40.0), 300), Did::Opened);
        assert!(b.open && b.grasped && b.deg > 25.0, "{b:?}");
        // Let go of: it hangs open, and a hand from below lifts it shut.
        let free = Look {
            grip: false,
            holds: false,
            ..l
        };
        assert_eq!(go(&mut b, &mut t, free, (-60.0, -60.0), 300), Did::Nothing);
        assert_eq!(b.deg, MOST_DEG);
        assert_eq!(go(&mut b, &mut t, free, (-60.0, -4.0), 400), Did::Shut);
        assert!(!b.open && b.deg == 0.0);
    }

    #[test]
    fn held_on_it_shuts_again_with_the_same_hand() {
        let (mut b, mut t, l) = (Break::NEW, 1, look(0.0));
        go(&mut b, &mut t, l, (0.0, 0.0), 200);
        assert_eq!(go(&mut b, &mut t, l, (0.0, -35.0), 250), Did::Opened);
        let on = Look { holds: false, ..l };
        assert_eq!(go(&mut b, &mut t, on, (-35.0, 0.0), 250), Did::Shut);
    }

    #[test]
    fn aiming_does_not_open_it() {
        let (mut b, mut t, l) = (Break::NEW, 1, look(0.0));
        go(&mut b, &mut t, l, (10.0, 10.0), 200);
        assert_eq!(go(&mut b, &mut t, l, (10.0, -30.0), 2500), Did::Nothing);
        // Nor a pull with the grip open, with the gun full, or with a hand that is not on it.
        for l in [
            Look { grip: false, ..l },
            Look { room: false, ..l },
            Look { holds: false, ..l },
        ] {
            assert_eq!(go(&mut b, &mut t, l, (0.0, -40.0), 300), Did::Nothing);
        }
    }

    #[test]
    fn a_shell_brought_to_it_or_a_hand_from_above_does_not_shut_it() {
        let (mut b, mut t, l) = (Break::NEW, 1, look(0.0));
        t += DT;
        assert_eq!(b.step(7, &Look { button: true, ..l }, t), Did::Opened);
        let free = Look {
            grip: false,
            holds: false,
            ..l
        };
        go(&mut b, &mut t, free, (-80.0, -80.0), 300);
        let shell = Look {
            carried: true,
            grip: true,
            ..free
        };
        assert_eq!(go(&mut b, &mut t, shell, (-80.0, 60.0), 400), Did::Nothing);
        assert_eq!(go(&mut b, &mut t, free, (60.0, 0.0), 300), Did::Nothing);
        assert_eq!(b.deg, MOST_DEG);
        // The reload control shuts it too.
        t += DT;
        assert_eq!(
            b.step(
                7,
                &Look {
                    button: true,
                    ..free
                },
                t
            ),
            Did::Shut
        );
    }

    /// The hand still on the barrels, wherever it holds them, neither stops them nor shuts them.
    #[test]
    fn the_button_opens_it_with_the_hand_on_the_barrels() {
        for high in [-15.0, -8.0, 0.0, 5.0, 15.0] {
            for grip in [true, false] {
                let (mut b, mut t) = (Break::NEW, 1);
                let l = Look { grip, ..look(high) };
                go(&mut b, &mut t, l, (high, high), 200);
                t += DT;
                assert_eq!(b.step(7, &Look { button: true, ..l }, t), Did::Opened);
                assert_eq!(go(&mut b, &mut t, l, (high, high), 1000), Did::Nothing);
                assert!(b.open && b.deg == MOST_DEG, "{high} {b:?}");
                // From below it lifts them shut.
                go(&mut b, &mut t, l, (high, high - 50.0), 300);
                assert_eq!(go(&mut b, &mut t, l, (high - 50.0, high), 400), Did::Shut);
            }
        }
    }

    #[test]
    fn a_hand_behind_the_hinge_does_not_shut_it() {
        for back in [0.06, 0.11, 0.13] {
            let (mut b, mut t, l) = (Break::NEW, 1, look(0.0));
            t += DT;
            b.step(7, &Look { button: true, ..l }, t);
            for i in 0..60 {
                t += DT;
                let palm = Vec3::new(-back, 0.0, -0.2 + 0.2 * i as f32 / 59.0);
                let l = Look {
                    palm,
                    grip: false,
                    holds: false,
                    ..l
                };
                assert_eq!(b.step(7, &l, t), Did::Nothing);
            }
            assert_eq!(b.deg, MOST_DEG);
        }
    }

    #[test]
    fn pulled_from_high_up_it_stays_open() {
        for (empty, from) in [(true, 25.0), (false, 25.0), (true, 16.0)] {
            let (mut b, mut t) = (Break::NEW, 1);
            let l = Look {
                empty,
                ..look(from)
            };
            go(&mut b, &mut t, l, (from, from), 200);
            assert_eq!(go(&mut b, &mut t, l, (from, from - 26.0), 200), Did::Opened);
            assert!(b.open, "{b:?}");
        }
    }

    #[test]
    fn an_old_press_opens_nothing() {
        set_gun(9, Some(Vec3::new(0.1, 0.0, 0.0)));
        assert!(!press(8, 1000) && press(9, 1000));
        assert!(take_press(20_000) && !take_press(20_000));
        press(9, 1000);
        assert!(!take_press(1000 + PRESS_US));
    }

    #[test]
    fn another_gun_or_a_long_pause_starts_shut() {
        let (mut b, mut t, l) = (Break::NEW, 1, look(0.0));
        t += DT;
        b.step(7, &Look { button: true, ..l }, t);
        assert!(b.open);
        b.step(8, &l, t + DT);
        assert!(!b.open);
        b.step(8, &Look { button: true, ..l }, t + 2 * DT);
        assert!(b.open);
        b.step(8, &l, t + 2 * STALE_US);
        assert!(!b.open);
    }
}
